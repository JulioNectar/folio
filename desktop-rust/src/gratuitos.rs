// Livros gratuitos do Projeto Gutenberg. O índice oficial (feito para programas, um arquivo de uns 6 MB) fica guardado aqui
// e é renovado uma vez por semana: as buscas acontecem neste computador. De lá só vem o livro que a pessoa tocar.
use crate::http::{agente, agora, bytes, chamar, falha, fora, json, para, pegar, Falha, Fora, Pedido, Sai, R};
use crate::re;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

const SEMANA: i64 = 7 * 86_400_000;
const MAIOR: u64 = 150_000_000;
const MUITOS: usize = 120; // livros por resposta
const POR_TEMA: usize = 200; // e por tema, na parede da biblioteca (o resto se acha pela busca)
const POUCOS: usize = 8; // um tema com menos do que isso vai para "outros"
const CAPA_MAIOR: u64 = 12_000_000;
const VEZES: usize = 4; // capas pedidas ao mesmo tempo

fn origem() -> String {
    std::env::var("GUTENBERG").unwrap_or("https://www.gutenberg.org".into())
}
fn arquivo() -> String {
    std::env::var("ARQUIVO").unwrap_or("https://archive.org".into())
}

/** (Sem acentos; e a grafia de antes de 1911 vale pela de hoje: Posthumas, Braz, Polycarpo, Cannaviaes.) */
pub fn dobra(s: &str) -> String {
    let mut t = String::with_capacity(s.len());
    let mut vao = false;
    for c in s.nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            if vao && !t.is_empty() {
                t.push(' ');
            }
            vao = false;
            t.push(c);
        } else {
            vao = true;
        }
    }
    let t = t.replace("ph", "f").replace("th", "t").replace("rh", "r").replace('y', "i");
    let mut u = String::with_capacity(t.len());
    let mut dobrada = false;
    for c in t.chars() {
        if !dobrada && u.ends_with(c) && "bcdfglmnpt".contains(c) {
            dobrada = true; // (três iguais: ficam duas, como antes)
            continue;
        }
        dobrada = false;
        u.push(c);
    }
    let fim = |w: &str| {
        let w = w.strip_suffix('z').map_or(w.to_string(), |x| format!("{x}s"));
        w.strip_suffix("aes").map_or(w.clone(), |x| format!("{x}ais"))
    };
    u.split(' ').map(fim).collect::<Vec<_>>().join(" ")
}

/** As linhas de um CSV (com aspas e quebras dentro delas). */
pub fn linhas(s: &str) -> Vec<Vec<String>> {
    let b = s.as_bytes();
    let (mut out, mut campos, mut i) = (vec![], vec![], 0);
    while i < b.len() {
        let v;
        if b[i] == b'"' {
            let mut f = i + 1;
            while f < b.len() && (b[f] != b'"' || b.get(f + 1) == Some(&b'"')) {
                f += if b[f] == b'"' { 2 } else { 1 };
            }
            let f = f.min(b.len());
            v = s[i + 1..f].replace("\"\"", "\"");
            i = f + 1;
        } else {
            let f = b[i..].iter().position(|c| *c == b',' || *c == b'\n').map_or(b.len(), |x| i + x);
            v = s[i..f].strip_suffix('\r').unwrap_or(&s[i..f]).to_string();
            i = f;
        }
        if b.get(i) == Some(&b'\r') {
            i += 1;
        }
        campos.push(v);
        if b.get(i) != Some(&b',') {
            out.push(std::mem::take(&mut campos));
        }
        i += 1;
    }
    if !campos.is_empty() {
        out.push(campos);
    }
    out
}

/** "Assis, Machado de, 1839-1908" → "Machado de Assis"; quem só traduziu ou ilustrou fica de fora se houver quem escreveu. */
pub fn autores(s: &str) -> String {
    let todos: Vec<&str> = re!(r";\s*").split(s).filter(|a| !a.is_empty()).collect();
    let quem: Vec<&str> = todos.iter().filter(|a| !re!(r"\[[^\]]+\]\s*$").is_match(a)).copied().collect();
    (if quem.is_empty() { todos } else { quem })
        .into_iter()
        .take(3)
        .map(|a| {
            let a = re!(r"\s*\[[^\]]+\]\s*$").replace(a, "");
            let a = re!(r"\s*\([^)]*\)").replace_all(&a, "");
            let p: Vec<&str> = re!(r",\s*").split(&a).filter(|x| !re!(r"^\W*(?:active|approximately|\d|BCE?|CE|-)").is_match(x)).collect();
            if p.len() < 2 {
                return p.first().unwrap_or(&"").to_string();
            }
            let nome = if p[1].ends_with(p[0]) { p[1].to_string() } else { format!("{} {}", p[1], p[0]) }; // ("Almeida Garrett, João … de Almeida Garrett")
            match p.get(2) {
                Some(x) if re!(r"^(?:Jr|Sr|[IVX]+)\b").is_match(x) => format!("{nome}, {x}"),
                _ => nome,
            }
        })
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

// O tema de um livro sai das prateleiras do próprio Gutenberg: o primeiro que servir, do mais particular ao mais geral.
const TEMAS: [(&str, &str); 18] = [
    ("criancas", "Children|Infantil"),
    ("teatro", "Plays|PT Teatro"),
    ("poesia", "Poetry|PT Poesia"),
    ("crime", "Crime, Thrillers"),
    ("ficcao", "Science-Fiction"),
    ("lendas", "Mythology"),
    ("contos", "Short Stories|PT Contos"),
    ("aventura", "Category: Adventure"),
    ("viagens", "Travel Writing|Navega"),
    ("romances", "Novels|Romance"),
    ("vidas", "Biograph|PT Biografia"),
    ("humor", "Humour"),
    ("ideias", "Philosophy|Religion|Psychology"),
    ("historia", "History|PT Hist|Archaeology"),
    ("ensaios", "Essays|Politics|Sociology|Economics|Law|Journal|PT Pol|PT Peri"),
    ("artes", "Category: Art|Category: Music|Category: Architecture|PT Arte"),
    ("ciencia", "Science|Engineering|Nature|Medicine|Environmental|PT Ci"),
    ("fazer", "How To|Cooking|Sports|Teaching|Encyclopedias|Language"),
];
fn tema_de(s: &str) -> &'static str {
    TEMAS.iter().find(|(_, r)| r.split('|').any(|x| s.contains(x))).map_or("outros", |(k, _)| k)
}
/** A ordem em que os temas estão na parede. */
const PAREDE: [&str; 20] = ["nomes", "romances", "contos", "poesia", "aventura", "crime", "ficcao", "criancas", "teatro", "lendas", "humor", "viagens", "vidas", "historia", "ideias", "ensaios", "artes", "ciencia", "fazer", "outros"];
// Quem abre a parede: os nomes que quase todo mundo procura.
const NOMES_PT: [&str; 15] = ["Machado de Assis", "Queirós Eça", "Camões Luís", "Alencar José", "Castelo Branco Camilo", "Barreto Lima", "Dinis Júlio", "Pessoa Fernando", "Garrett Almeida", "Herculano Alexandre", "Quental Antero", "Verde Cesário", "Azevedo Aluísio", "Espanca Florbela", "Dias Gonçalves"];
const NOMES_EN: [&str; 26] = ["Austen Jane", "Doyle Arthur Conan", "Shelley Mary", "Dickens Charles", "Poe Edgar", "Carroll Lewis", "Wells H G", "Twain Mark", "Stoker Bram", "Wilde Oscar", "Brontë Charlotte", "Brontë Emily", "Melville Herman", "Stevenson Robert Louis", "Shakespeare William", "Verne Jules", "Dostoyevsky Fyodor", "Tolstoy Leo", "Homer", "Swift Jonathan", "Defoe Daniel", "Kipling Rudyard", "Conrad Joseph", "Dumas Alexandre", "Hugo Victor", "Eliot George"];

pub struct Obra { id: u32, titulo: String, autor: String, lingua: String, tema: &'static str, t: String, a: String }
impl Obra {
    fn mostra(&self) -> Value {
        json!({ "id": self.id, "titulo": self.titulo, "autor": self.autor, "lingua": self.lingua })
    }
    fn fala(&self, l: &str) -> bool {
        l.is_empty() || self.lingua.split(';').any(|x| x.trim_start() == l)
    }
}

/** A parede da biblioteca: os livros de um idioma, por tema, cada um numa só estante (os mais antigos do Gutenberg primeiro: são os mais conhecidos). */
pub fn estante(indice: &[Obra], lingua: &str) -> Value {
    let mut visto = HashSet::new(); // (a mesma obra em várias edições)
    let mut seus: Vec<&Obra> = indice.iter().filter(|b| b.fala(lingua) && visto.insert((&b.t, &b.a))).collect();
    seus.sort_by_key(|b| b.id);
    let mut temas: Vec<(&str, Vec<&Obra>)> = PAREDE.iter().map(|k| (*k, vec![])).collect();
    let mut usado = HashSet::new();
    let nomes: Vec<&str> = match lingua {
        "pt" => NOMES_PT.to_vec(),
        "en" => NOMES_EN.to_vec(),
        _ => NOMES_PT[..6].iter().chain(&NOMES_EN[..14]).copied().collect(),
    };
    // alguns de cada nome, um de cada vez
    let filas: Vec<Vec<&Obra>> = nomes
        .iter()
        .map(|n| {
            let ps: Vec<String> = dobra(n).split(' ').map(|p| format!(" {p}")).collect();
            seus.iter().filter(|b| ps.iter().all(|p| b.a.contains(p))).take(8).copied().collect()
        })
        .collect();
    for i in 0..8 {
        for b in filas.iter().filter_map(|f| f.get(i)) {
            if temas[0].1.len() < 90 && usado.insert(b.id) {
                temas[0].1.push(b);
            }
        }
    }
    for b in &seus {
        if !usado.contains(&b.id) {
            temas.iter_mut().find(|(k, _)| *k == b.tema).unwrap().1.push(b);
        }
    }
    let (ultimo, antes) = temas.split_last_mut().unwrap();
    for (_, l) in antes.iter_mut().filter(|(_, l)| l.len() < POUCOS) {
        ultimo.1.append(l);
    }
    let ts: Vec<Value> = temas.iter().filter(|(_, l)| !l.is_empty()).map(|(k, l)| json!({ "chave": k, "total": l.len(), "livros": l.iter().take(POR_TEMA).map(|b| b.mostra()).collect::<Vec<_>>() })).collect();
    json!({ "total": seus.len(), "temas": ts })
}

pub fn ler_indice(csv: &str) -> Vec<Obra> {
    let ls = linhas(csv);
    let Some(cab) = ls.first() else { return vec![] };
    let qual = |n: &str| cab.iter().position(|c| c.trim_start_matches('\u{feff}') == n).unwrap_or(usize::MAX);
    let (tipo, tit, aut, lin, est) = (qual("Type"), qual("Title"), qual("Authors"), qual("Language"), qual("Bookshelves"));
    let ler = |c: &Vec<String>| -> Option<Obra> {
        let k = |i: usize| c.get(i).map(String::as_str).unwrap_or("");
        if k(tipo) != "Text" || !k(0).bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let id = k(0).parse().ok()?;
        let titulo = re!(r"\s*\r?\n\s*").replace_all(k(tit), ": ");
        let titulo = re!(r"::+").replace_all(&titulo, ":").trim().to_string();
        let autor = autores(k(aut));
        Some(Obra { id, t: format!(" {}", dobra(&titulo)), a: format!(" {}", dobra(&format!("{autor} {}", k(aut)))), titulo, autor, lingua: k(lin).into(), tema: tema_de(k(est)) })
    };
    // (são uns oitenta mil: repartidos, ficam prontos num instante)
    let parte = ls.len().div_ceil(6).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = ls.chunks(parte).enumerate().map(|(n, l)| s.spawn(move || l.iter().skip((n == 0) as usize).filter_map(ler).collect::<Vec<_>>())).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

/** Os que têm todas as palavras: primeiro os de título igual, depois os que começam por elas, depois pelo autor. */
pub fn procurar(indice: &[Obra], q: &str, lingua: &str) -> Value {
    let d = format!(" {}", dobra(q));
    let ps: Vec<String> = d.split(' ').filter(|p| !p.is_empty()).map(|p| format!(" {p}")).collect();
    if ps.is_empty() {
        return json!({ "total": 0, "livros": [] });
    }
    let mut achados: Vec<(u8, &Obra)> = indice
        .iter()
        .filter(|b| b.fala(lingua) && ps.iter().all(|p| b.t.contains(p) || b.a.contains(p)))
        .map(|b| (if b.t == d { 0 } else if b.t.starts_with(&d) { 1 } else if ps.iter().all(|p| b.a.contains(p)) { 2 } else { 3 }, b))
        .collect();
    achados.sort_by(|x, y| x.0.cmp(&y.0).then_with(|| if x.0 == 2 { x.1.t.cmp(&y.1.t) } else { x.1.id.cmp(&y.1.id) }));
    json!({ "total": achados.len(), "livros": achados.iter().take(MUITOS).map(|(_, b)| b.mostra()).collect::<Vec<_>>() })
}

// ------------------------------------------------------------------ as capas
/** Guardadas aqui conforme alguém passa por elas: a pequena (200 px, para a parede) e a grande (para o livro na mão). */
#[derive(Default)]
struct Capas { lugar: PathBuf, vindo: Mutex<HashSet<PathBuf>>, muda: Condvar }
enum Qual<'a> { Gutenberg(u32, bool), Arquivo(&'a str) }

impl Capas {
    fn pega(caminho: &str, faixa: bool) -> Result<Option<ureq::Response>, Fora> {
        let mut r = agente().get(&para(&format!("{}/cache/epub/{caminho}", origem()))).timeout(Duration::from_secs(25));
        if faixa {
            r = r.set("range", "bytes=0-12000");
        }
        let r = chamar(r.call())?;
        let ok = (200..300).contains(&r.status());
        let grande = r.header("content-length").and_then(|x| x.parse::<u64>().ok()).is_some_and(|n| n > CAPA_MAIOR);
        match r.status() {
            _ if ok && !grande => Ok(Some(r)),
            s if ok || s == 404 => Ok(None),
            s => Err(fora(format!("o Gutenberg respondeu {s}"))),
        }
    }
    /** (vazia: não tem; não se pergunta de novo) */
    fn imagem(r: Option<ureq::Response>) -> Result<Vec<u8>, Fora> {
        match r {
            Some(r) if ["image/jpeg", "image/png"].contains(&r.content_type()) => {
                let mut b = vec![];
                r.into_reader().take(CAPA_MAIOR + 1).read_to_end(&mut b).map_err(fora)?;
                Ok(if b.len() as u64 > CAPA_MAIOR { vec![] } else { b })
            }
            _ => Ok(vec![]),
        }
    }
    fn buscar(q: &Qual) -> Result<Vec<u8>, Fora> {
        match q {
            // (a digitalização no Internet Archive: a miniatura da primeira página)
            Qual::Arquivo(id) => {
                let r = pegar(&format!("{}/services/img/{}", arquivo(), crate::http::codifica(id)), 20)?;
                match r.status() {
                    200..=299 if r.get_url().contains("notfound") => Ok(vec![]),
                    200..=299 => Self::imagem(Some(r)),
                    404 => Ok(vec![]),
                    s => Err(fora(format!("o Internet Archive respondeu {s}"))),
                }
            }
            Qual::Gutenberg(id, false) => Self::imagem(Self::pega(&format!("{id}/pg{id}.cover.medium.jpg"), false)?),
            // (o começo da página do livro diz qual das imagens é a capa)
            Qual::Gutenberg(id, true) => {
                let Some(r) = Self::pega(&format!("{id}/pg{id}-images.html"), true)? else { return Ok(vec![]) };
                let mut b = vec![];
                r.into_reader().take(16_000).read_to_end(&mut b).map_err(fora)?;
                let s: String = b.iter().map(|c| *c as char).collect();
                let src = re!(r"<link\b[^>]*>").find_iter(&s).find(|l| l.as_str().contains("x-cover")).and_then(|l| re!(r#"(?i)href="(images/[\w.-]+\.(?:jpe?g|png))""#).captures(l.as_str()).map(|m| m[1].to_string()));
                match src {
                    Some(src) => Self::imagem(Self::pega(&format!("{id}/{src}"), false)?),
                    None => Ok(vec![]),
                }
            }
        }
    }
    fn capa(&self, q: Qual) -> Result<Vec<u8>, Fora> {
        let arq = self.lugar.join(match &q {
            Qual::Arquivo(id) => format!("a-{id}.img"),
            Qual::Gutenberg(id, grande) => format!("{id}{}.img", if *grande { "g" } else { "" }),
        });
        {
            // a mesma capa uma vez só, e poucas ao mesmo tempo
            let mut v = self.muda.wait_while(self.vindo.lock().unwrap_or_else(|e| e.into_inner()), |v| !arq.exists() && (v.contains(&arq) || v.len() >= VEZES)).unwrap_or_else(|e| e.into_inner());
            if arq.exists() {
                return std::fs::read(&arq).map_err(fora);
            }
            v.insert(arq.clone());
        }
        let r = Self::buscar(&q).and_then(|b| {
            let novo = arq.with_extension("img.novo");
            std::fs::create_dir_all(&self.lugar).and_then(|_| std::fs::write(&novo, &b)).and_then(|_| std::fs::rename(&novo, &arq)).map_err(fora)?;
            Ok(b)
        });
        self.vindo.lock().unwrap_or_else(|e| e.into_inner()).remove(&arq);
        self.muda.notify_all();
        r
    }
}

// ------------------------------------------------------------------ as rotas
#[derive(Default)]
struct Indice { obras: Option<Arc<Vec<Obra>>>, paredes: HashMap<String, Arc<Value>> }
pub struct Gratuitos { guardado: PathBuf, capas: Capas, indice: RwLock<Indice>, baixando: Mutex<i64> }

fn abrir_gz(b: &[u8]) -> Option<Vec<Obra>> {
    let mut s = String::new();
    flate2::read::MultiGzDecoder::new(b).read_to_string(&mut s).ok()?;
    Some(ler_indice(&s)).filter(|l| !l.is_empty())
}

impl Gratuitos {
    pub fn novo(pasta: &Path) -> Arc<Self> {
        Arc::new(Gratuitos { guardado: pasta.join("gutenberg.csv.gz"), capas: Capas { lugar: pasta.join("capas-gutenberg"), ..Default::default() }, indice: Default::default(), baixando: Mutex::new(0) })
    }
    fn por(&self, l: Vec<Obra>) -> Arc<Vec<Obra>> {
        let l = Arc::new(l);
        *self.indice.write().unwrap_or_else(|e| e.into_inner()) = Indice { obras: Some(l.clone()), paredes: HashMap::new() };
        l
    }
    /** Um de cada vez, e no máximo uma tentativa por hora se já há um índice. */
    fn baixar(&self) -> Result<Arc<Vec<Obra>>, Fora> {
        let mut tentado = self.baixando.lock().unwrap_or_else(|e| e.into_inner());
        let tem = self.indice.read().unwrap_or_else(|e| e.into_inner()).obras.clone();
        if let Some(l) = tem.filter(|_| !self.velho() || agora() - *tentado < 3_600_000) {
            return Ok(l);
        }
        *tentado = agora();
        let r = pegar(&format!("{}/cache/epub/feeds/pg_catalog.csv.gz", origem()), 90)?;
        if r.status() != 200 {
            return Err(fora(format!("o Gutenberg respondeu {}", r.status())));
        }
        let b = bytes(r, 80_000_000)?;
        let l = abrir_gz(&b).ok_or_else(|| fora("o índice do Gutenberg veio vazio"))?;
        let novo = self.guardado.with_extension("gz.novo");
        std::fs::write(&novo, &b).and_then(|_| std::fs::rename(&novo, &self.guardado)).map_err(fora)?;
        Ok(self.por(l))
    }
    fn velho(&self) -> bool {
        std::fs::metadata(&self.guardado).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|d| d.as_millis() as i64 > SEMANA)
    }
    fn pronto(self: &Arc<Self>) -> R<Arc<Vec<Obra>>> {
        let mut l = self.indice.read().unwrap_or_else(|e| e.into_inner()).obras.clone();
        if l.is_none() {
            // (estragado: baixa-se de novo)
            l = std::fs::read(&self.guardado).ok().and_then(|b| abrir_gz(&b)).map(|l| self.por(l));
        }
        if let Some(l) = l {
            if self.velho() && self.baixando.try_lock().is_ok_and(|t| agora() - *t > 3_600_000) {
                let eu = self.clone(); // (o de antes serve enquanto vem o novo)
                std::thread::spawn(move || eu.baixar().map_err(|e| eprintln!("gutenberg {}", e.msg)));
            }
            return Ok(l);
        }
        self.baixar().map_err(|e| { eprintln!("gutenberg {}", e.msg); Falha(502, "Project Gutenberg did not answer".into()) })
    }

    pub fn rota(self: &Arc<Self>, p: &Pedido) -> R<Option<Sai>> {
        let c = p.caminho.as_str();
        if !c.starts_with("/api/gratuitos") {
            return Ok(None);
        }
        if !p.e(tiny_http::Method::Get) {
            return falha(405, "this is read only");
        }
        // (também para ler: assim um outro site não faz este computador baixar coisas)
        if p.cab("x-folio") != Some("1") {
            return falha(403, "only Folio may change the library");
        }
        let lingua: String = p.param("lingua").chars().take(5).filter(|c| c.is_ascii_lowercase()).collect();
        if c == "/api/gratuitos" {
            return json(&procurar(&self.pronto()?, crate::texto::corta(p.param("q"), 200), &lingua)).map(Some);
        }
        if c == "/api/gratuitos/estante" {
            let l = self.pronto()?;
            if let Some(e) = self.indice.read().unwrap_or_else(|e| e.into_inner()).paredes.get(&lingua) {
                return json(&**e).map(Some);
            }
            let e = Arc::new(estante(&l, &lingua));
            let mut i = self.indice.write().unwrap_or_else(|e| e.into_inner());
            if i.paredes.len() > 8 {
                i.paredes.clear();
            }
            i.paredes.insert(lingua, e.clone());
            return json(&*e).map(Some);
        }
        if let Some(m) = re!(r"^/api/gratuitos/capa/(?:(\d{1,7})(/grande)?|arquivo/([\w-][\w.-]{0,119}))$").captures(c) {
            let q = match m.get(3) {
                Some(id) => Qual::Arquivo(id.as_str()),
                None => Qual::Gutenberg(m[1].parse().unwrap(), m.get(2).is_some()),
            };
            let quem = if m.get(3).is_some() { "the Internet Archive did not answer" } else { "Project Gutenberg did not answer" };
            let b = self.capas.capa(q).or_else(|_| falha(502, quem))?;
            if b.is_empty() {
                return falha(404, "it does not exist");
            }
            return Ok(Some(Sai::Bytes { tipo: if b[0] == 0x89 { "image/png" } else { "image/jpeg" }.into(), cache: "private, max-age=2592000", b }));
        }
        let Some(m) = re!(r"^/api/gratuitos/(\d{1,7})$").captures(c) else { return falha(404, "it does not exist") };
        for forma in ["epub3.images", "epub.noimages"] {
            let r = pegar(&format!("{}/ebooks/{}.{forma}", origem(), &m[1]), 600).or_else(|_| falha(502, "Project Gutenberg did not answer"))?;
            if r.status() != 200 || !r.content_type().contains("epub") {
                continue;
            }
            let n = r.header("content-length").and_then(|x| x.parse().ok());
            if n.is_some_and(|n: u64| n > MAIOR) {
                return falha(413, "too large");
            }
            return Ok(Some(Sai::Corre { tipo: "application/epub+zip", cabs: vec![], de: Box::new(r.into_reader()), n }));
        }
        falha(404, "this book has no version Folio can open")
    }
}
