// Um artigo da Wikipédia em parágrafos, para ser impresso nas páginas do segundo livro (js/dicpaginas.js): o texto, os títulos
// das partes, as listas e as ligações para outros artigos. Tabelas, notas e referências ficam lá.
use crate::http::{agente, agora, bytes, chamar, codifica, em_json, fora, para, pausa, pegar, Fora};
use crate::re;
use crate::texto::{entidades, espacos, sem_tags, tam, unicos};
use crate::wikcionario::{espera_de, segue};
use serde_json::{json, Map, Value};
use std::sync::Mutex;
use std::time::Duration;

const MAX: usize = 60000; // letras de um artigo
const TIRA: [&str; 9] = ["table", "style", "script", "figure", "math", "svg", "audio", "video", "noscript"];
const VAZIAS: [&str; 9] = ["br", "img", "hr", "link", "meta", "input", "wbr", "source", "track"];
fn e_fora(classe: &str) -> bool {
    re!(r"\b(?:reference|reflist|mw-references-wrap|references|navbox|metadata|infobox|sidebar|gallery|noprint|mw-editsection|mw-empty-elt|toc|thumb|printfooter|catlinks|stub|ambox|coordinates|geo-nondefault|sistersitebox|portal|mw-cite-backlink|haudio|IPA-audio)\b").is_match(classe)
}
fn e_fim(s: &str) -> bool {
    re!(r"(?i)^(?:Referências|Referência|Notas|Notas e referências|Bibliografia|Ligações externas|Ver também|Leitura adicional|Leituras? recomendadas?|Fontes|References|Notes|Footnotes|Notes and references|Bibliography|Sources|Citations|External links|See also|Further reading|Works cited)$").is_match(s)
}
fn solto(s: &str) -> String {
    entidades(s, true).replace(['\u{200b}', '\u{200e}', '\u{200f}', '\u{2060}'], "").replace('\u{a0}', " ")
}
fn atr(t: &str, re: &regex::Regex) -> String {
    solto(re.captures(t).map_or("", |m| m.get(1).unwrap().as_str()))
}

#[derive(Default, Clone)]
struct Trecho { s: String, l: Option<String>, i: Option<bool>, b: Option<bool> }
#[derive(Default)]
struct Aberta { tag: String, pula: bool, lista: bool, l: Option<String>, i: bool, b: bool, nota: bool }

#[derive(Default)]
struct Folha { out: Vec<Value>, trechos: Vec<Trecho>, calado: bool, cortado: bool, li: u32, nota: u32, total: usize }
impl Folha {
    fn larga(&mut self) {
        let mut r: Vec<Trecho> = vec![];
        for t in self.trechos.drain(..) {
            match r.last_mut() {
                Some(u) if u.l == t.l && u.i == t.i && u.b == t.b => u.s += &t.s,
                _ => r.push(t),
            }
        }
        for t in &mut r {
            t.s = espacos(&t.s);
        }
        if let Some(t) = r.first_mut() {
            t.s = t.s.trim_start().to_string();
        }
        let inteiro = r.iter().map(|t| t.s.as_str()).collect::<String>();
        let inteiro = inteiro.trim();
        if inteiro.is_empty() || self.calado || self.cortado {
            return;
        }
        if self.total > MAX {
            self.cortado = true;
            return;
        }
        self.total += tam(inteiro);
        let mut p = Map::new();
        if self.li > 0 {
            p.insert("li".into(), json!(self.li));
        }
        if self.nota > 0 {
            p.insert("nota".into(), json!(1));
        }
        let ts: Vec<Value> = r
            .into_iter()
            .filter(|t| !t.s.is_empty())
            .map(|t| {
                let mut x = Map::from_iter([("s".to_string(), json!(t.s))]);
                if let Some(l) = t.l {
                    x.insert("l".into(), json!(l));
                }
                if t.i == Some(true) {
                    x.insert("i".into(), json!(1));
                }
                if t.b == Some(true) {
                    x.insert("b".into(), json!(1));
                }
                Value::Object(x)
            })
            .collect();
        p.insert("r".into(), json!(ts));
        self.out.push(Value::Object(p));
    }
}

/** HTML → [{ h, s }] (título de uma parte) e [{ li, r: [{ s, l, i, b }] }] (parágrafo ou item, em trechos), e se foi cortado. */
pub fn ler_artigo(html: &str) -> (Vec<Value>, bool) {
    let html = re!(r"(?s)<!--.*?-->").replace_all(html, "");
    let mut f = Folha::default();
    let mut abertos: Vec<Aberta> = vec![];
    let (mut pula, mut titulo) = (0u32, 0u64); // pula: fundo, dentro do que fica de fora
    for c in re!(r"<(/?)([a-zA-Z][\w-]*)[^>]*>|[^<]+|<").captures_iter(&html) {
        let t = &c[0];
        let Some(tag) = c.get(2).map(|x| x.as_str().to_lowercase()) else {
            if pula == 0 {
                f.trechos.push(Trecho { s: solto(t), l: abertos.iter().rev().find_map(|x| x.l.clone()), i: Some(abertos.iter().any(|x| x.i)), b: Some(abertos.iter().any(|x| x.b)) });
            }
            continue;
        };
        let tag = tag.as_str();
        if VAZIAS.contains(&tag) {
            if tag == "img" && t.contains("mwe-math-fallback") && pula <= 1 {
                let alt = atr(t, re!(r#"\salt="([^"]*)""#));
                f.trechos.push(Trecho { s: re!(r"^\{\\(?:displaystyle|textstyle)\s*|\}$").replace_all(&alt, "").into_owned(), ..Default::default() });
            }
            if tag == "br" && pula == 0 {
                f.trechos.push(Trecho { s: " ".into(), ..Default::default() });
            }
            continue;
        }
        let bloco = matches!(tag, "p" | "div" | "blockquote" | "dl" | "dd" | "dt");
        let lista = matches!(tag, "ul" | "ol");
        let e_titulo = re!(r"^h[1-6]$").is_match(tag);
        if c.get(1).unwrap().is_empty() {
            if t.ends_with("/>") {
                continue;
            }
            let classe = atr(t, re!(r#"\sclass="([^"]*)""#));
            let mut x = Aberta { tag: tag.into(), ..Default::default() };
            if pula > 0 || TIRA.contains(&tag) || e_fora(&classe) || re!(r"display:\s*none").is_match(&atr(t, re!(r#"\sstyle="([^"]*)""#))) {
                x.pula = true;
                pula += 1;
            } else if e_titulo {
                f.larga();
                titulo = tag[1..].parse().unwrap();
            } else if bloco || tag == "li" {
                f.larga();
            } else if lista {
                f.larga();
                x.lista = true;
                f.li += 1;
            } else if tag == "a" {
                let alvo = atr(t, re!(r#"\stitle="([^"]*)""#));
                if re!(r#"href="/wiki/[^":]+""#).is_match(t) && !alvo.is_empty() && !re!(r"\bnew\b").is_match(&classe) {
                    x.l = Some(alvo);
                }
            } else if matches!(tag, "i" | "em") {
                x.i = true;
            } else if matches!(tag, "b" | "strong") {
                x.b = true;
            }
            if !x.pula && re!(r"\bhatnote\b").is_match(&classe) {
                f.larga();
                x.nota = true;
                f.nota += 1;
            }
            abertos.push(x);
            continue;
        }
        // fecha a última destas que está aberta (e o que ficou aberto dentro dela)
        let Some(k) = abertos.iter().rposition(|x| x.tag == tag) else { continue };
        if pula == 0 && (bloco || lista || tag == "li") {
            f.larga();
        }
        if pula == 0 && e_titulo {
            let s = espacos(&f.trechos.drain(..).map(|x| x.s).collect::<String>()).trim().to_string();
            if titulo <= 2 {
                f.calado = e_fim(&s);
            }
            if !s.is_empty() && !f.calado && !f.cortado && !e_fim(&s) {
                f.out.push(json!({ "h": titulo, "s": s }));
            }
            titulo = 0;
        }
        for x in abertos.drain(k..) {
            pula -= x.pula as u32;
            f.li -= x.lista as u32;
            f.nota -= x.nota as u32;
        }
    }
    f.larga();
    // (um título sem nada debaixo, porque era uma tabela)
    let h = |x: &Value| x["h"].as_u64().unwrap_or(0);
    let fica: Vec<bool> = (0..f.out.len()).map(|n| h(&f.out[n]) == 0 || f.out.get(n + 1).is_some_and(|p| h(p) == 0 || h(p) > h(&f.out[n]))).collect();
    let mut it = fica.into_iter();
    f.out.retain(|_| it.next().unwrap());
    (f.out, f.cortado)
}

static LIVRE_EM: Mutex<i64> = Mutex::new(0);
fn api(lingua: &str, dados: &[(&str, &str)]) -> Result<Value, Fora> {
    let falta = *LIVRE_EM.lock().unwrap_or_else(|e| e.into_inner()) - agora();
    if falta > 0 {
        return Err(pausa((falta as u64).div_ceil(1000), "a Wikipédia"));
    }
    let q: String = dados.iter().map(|(k, v)| format!("&{k}={}", codifica(v))).collect();
    let r = pegar(&format!("https://{lingua}.wikipedia.org/w/api.php?format=json&formatversion=2{q}"), 20)?;
    if r.status() == 429 || r.status() == 503 {
        let s = espera_de(&r);
        *LIVRE_EM.lock().unwrap_or_else(|e| e.into_inner()) = agora() + s as i64 * 1000;
        return Err(pausa(s, "a Wikipédia"));
    }
    let j = em_json(r)?;
    match j["error"]["info"].as_str() {
        Some(e) => Err(fora(e)),
        None => Ok(j),
    }
}

/** Como um artigo sobre isto pode chamar-se. */
pub fn nomes(t: &str) -> Vec<String> {
    let cap = |s: &str| { let mut c = s.chars(); c.next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + c.as_str()) };
    let baixo = t.to_lowercase();
    // cada palavra de quatro letras ou mais, e as de duas, com maiúscula: "machado de assis" → "Machado de Assis"
    let cs: Vec<char> = baixo.chars().collect();
    let letra = |k: usize| cs.get(k).is_some_and(|c| c.is_alphabetic());
    let palavra = |k: usize| cs.get(k).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_');
    let cada: String = (0..cs.len())
        .map(|k| {
            let comeca = k == 0 || cs[k - 1].is_whitespace() || cs[k - 1] == '-';
            let longa = letra(k + 1) && letra(k + 2) && letra(k + 3);
            let curta = letra(k + 1) && palavra(k + 1) != palavra(k + 2) && !cs.get(k + 2).is_some_and(|c| c.is_whitespace());
            if comeca && letra(k) && (longa || curta) { cs[k].to_uppercase().collect::<String>() } else { cs[k].to_string() }
        })
        .collect();
    unicos([cap(t), cap(&baixo), cap(&cada)])
}

/** O artigo com este nome ou, se não há, os que falam disto: { achou, titulo, url, partes, figura } ou { achou: false, parecidas }. */
pub fn artigo(termo: &str, lingua: &str, exato: bool) -> Result<Value, Fora> {
    let tenta = if exato { vec![termo.to_string()] } else { nomes(termo) };
    let j = api(lingua, &[("action", "query"), ("titles", &tenta.join("|")), ("redirects", "1"), ("prop", "info|pageimages"), ("inprop", "url"), ("piprop", "thumbnail"), ("pithumbsize", "640")])?;
    let q = &j["query"];
    let ha = |t: &str| q["pages"].as_array()?.iter().find(|p| p["title"] == t && p["missing"] != true && p["invalid"] != true && p["ns"] == 0);
    let Some(p) = tenta.iter().find_map(|t| ha(segue(q, t))) else {
        let r = api(lingua, &[("action", "query"), ("list", "search"), ("srsearch", termo), ("srlimit", "8"), ("srprop", "snippet")])?;
        let l: Vec<Value> = r["query"]["search"].as_array().into_iter().flatten().map(|x| json!({ "titulo": x["title"], "trecho": espacos(&solto(&sem_tags(x["snippet"].as_str().unwrap_or("")))).trim() })).collect();
        return Ok(json!({ "achou": false, "parecidas": l }));
    };
    let r = api(lingua, &[("action", "parse"), ("pageid", &p["pageid"].to_string()), ("prop", "text"), ("disableeditsection", "1"), ("disabletoc", "1"), ("disablelimitreport", "1")])?;
    let (partes, cortado) = ler_artigo(r["parse"]["text"].as_str().ok_or_else(|| fora("o artigo veio vazio"))?);
    let mut a = json!({ "achou": true, "lingua": lingua, "titulo": p["title"], "url": p["canonicalurl"], "partes": partes, "cortado": cortado });
    let f = &p["thumbnail"];
    if f["width"].as_f64().unwrap_or(0.0) > 90.0 {
        a["figura"] = json!({ "url": f["source"], "w": f["width"], "h": f["height"] });
    }
    Ok(a)
}

/** A figura de um artigo, só de onde a Wikimedia as guarda. */
pub fn figura(url: &str) -> Result<(String, Vec<u8>), Fora> {
    if !re!(r"^https://(?:upload|thumb)\.wikimedia\.org/").is_match(url) {
        return Err(fora("not a Wikimedia picture"));
    }
    static SEM_DESVIO: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let _ = agente();
    let a = SEM_DESVIO.get_or_init(|| ureq::AgentBuilder::new().user_agent("FolioLeitor/1.0").redirects(0).build());
    let r = chamar(a.get(&para(url)).timeout(Duration::from_secs(20)).call())?;
    let tipo = r.content_type().to_string();
    if r.status() != 200 || !["image/jpeg", "image/png", "image/webp", "image/gif"].contains(&tipo.as_str()) {
        return Err(fora(format!("picture: {} {tipo}", r.status())));
    }
    Ok((tipo, bytes(r, 12_000_000)?))
}
