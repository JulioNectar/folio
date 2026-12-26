// O Wikcionário em português: verbetes de várias palavras em dois ou três pedidos (a API limita os pedidos por minuto).
// Primeiro o texto cru das páginas, todas juntas; dele fica só o que é da língua portuguesa e do verbete em si (sem as
// traduções, que são o grosso), e esse resto vai de uma vez para virar HTML, cada palavra no seu <div>.
use crate::http::{agente, agora, chamar, em_json, fora, para, pausa, Fora};
use crate::re;
use crate::texto::{corta, entidades, espacos, sem_tags, tam, unicos};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

const API: &str = "https://pt.wiktionary.org/w/api.php";
const JUNTAS: usize = 50; // páginas por pedido
fn e_classe(s: &str) -> bool {
    re!(r"(?i)^(?:Substantivo|Adjetivo|Verbo|Advérbio|Pronome|Preposição|Conjunção|Interjeição|Numeral|Artigo|Contração|Locução|Expressão|Forma|Prefixo|Sufixo|Abreviatura|Sigla|Acrônimo)").is_match(s)
}

fn texto(h: &str) -> String {
    let t = entidades(&sem_tags(h), true).replace(['\u{200b}', '\u{200e}', '\u{200f}'], "");
    re!(r" ([,.;:)])").replace_all(&espacos(&t), "$1").trim().to_string()
}
fn curto(s: &str, n: usize) -> String {
    if tam(s) > n { format!("{} …", re!(r"\s+\S*$").replace(corta(s, n), "")) } else { s.to_string() }
}

/** O que há de fora: estilos, tabelas (também umas dentro das outras), figuras, notas. */
fn limpar(h: &str) -> String {
    let mut h = re!(r#"(?s)<style.*?</style>|<link[^>]*>|<!--.*?-->|<figure.*?</figure>|<sup[^>]*class="[^"]*reference.*?</sup>|<sup[^>]*>[\s\d]*</sup>"#).replace_all(h, "").into_owned();
    let mut de = 0;
    while let Some(f) = h[de..].find("</table>").map(|x| x + de) {
        match h[..f].rfind("<table") {
            Some(a) => {
                h.replace_range(a..f + 8, "");
                de = 0;
            }
            None => de = f + 8,
        }
    }
    h
}

struct Linha { ol: bool, texto: String, dentro: Vec<String> }
/** As listas e os parágrafos de um trecho. */
fn ler(h: &str) -> (Vec<String>, Vec<Linha>) {
    let (mut paras, mut itens): (Vec<String>, Vec<Linha>) = (vec![], vec![]);
    let (mut fundo, mut ol, mut buf, mut item) = (0u32, false, String::new(), false);
    let mut larga = |buf: &mut String, fundo: u32, ol: bool, item: &mut bool| {
        let t = texto(buf);
        buf.clear();
        if t.is_empty() {
        } else if fundo == 0 {
            paras.push(t);
        } else if fundo == 1 || !*item {
            itens.push(Linha { ol, texto: t, dentro: vec![] });
            *item = true;
        } else {
            itens.last_mut().unwrap().dentro.push(t);
        }
    };
    for c in re!(r"<(/?)(\w+)[^>]*>|[^<]+").captures_iter(h) {
        let (fim, tag) = (c.get(1).is_some_and(|x| !x.is_empty()), c.get(2).map_or("", |x| x.as_str()));
        match tag {
            "ol" | "ul" | "dl" => {
                larga(&mut buf, fundo, ol, &mut item);
                if !fim && fundo == 0 {
                    ol = tag == "ol";
                }
                fundo = if fim { fundo.saturating_sub(1) } else { fundo + 1 };
                if fundo == 0 {
                    item = false;
                }
            }
            "li" | "dd" | "dt" | "p" | "div" | "br" => {
                larga(&mut buf, fundo, ol, &mut item);
                if tag == "li" && !fim && fundo == 1 {
                    item = false;
                }
            }
            _ => buf.push_str(&c[0]),
        }
    }
    larga(&mut buf, fundo, ol, &mut item);
    (paras, itens)
}

pub fn ler_verbete(palavra: &str, html: &str) -> Value {
    let html = limpar(html);
    let cabs: Vec<_> = re!(r#"(?s)<div class="mw-heading mw-heading(\d)"><h\d[^>]*>(.*?)</h\d>\s*</div>"#).captures_iter(&html).collect();
    let (mut classes, mut origem, mut pt) = (vec![], String::new(), false);
    for (i, c) in cabs.iter().enumerate() {
        let (nivel, nome) = (&c[1], texto(&c[2]));
        if nivel == "1" {
            pt = re!(r"(?i)^Português").is_match(&nome);
            continue;
        }
        if !pt {
            continue;
        }
        let ate = cabs.get(i + 1).map_or(html.len(), |x| x.get(0).unwrap().start());
        let (mut paras, itens) = ler(&html[c.get(0).unwrap().end()..ate]);
        if re!(r"(?i)^Etimologia").is_match(&nome) && origem.is_empty() {
            let j = paras.iter().chain(itens.iter().map(|x| &x.texto)).cloned().collect::<Vec<_>>().join(" ");
            origem = curto(&re!(r"^[:*]\s*").replace(&j, ""), 400);
        }
        if nivel != "2" || !e_classe(&nome) {
            continue;
        }
        let cab = if !paras.is_empty() && tam(&paras[0]) < 110 && (!itens.is_empty() || paras.len() > 1) { paras.remove(0) } else { String::new() };
        let tem_ol = itens.iter().any(|x| x.ol);
        let mut lidos: Vec<Linha> = itens.into_iter().filter(|x| !tem_ol || x.ol).collect();
        if lidos.is_empty() {
            lidos = paras.into_iter().map(|t| Linha { ol: false, texto: t, dentro: vec![] }).collect();
        }
        let sentidos: Vec<Value> = lidos
            .iter()
            .filter_map(|x| {
                let t = curto(re!(r"[;:]$").replace(&x.texto, "").as_ref(), 1500);
                if tam(&t) < 2 || t.to_lowercase() == palavra.to_lowercase() {
                    return None;
                }
                let mut s = json!({ "texto": t });
                if let Some(e) = x.dentro.first() {
                    s["exemplo"] = json!(curto(&re!(r"(?i)\s*\((?:notícia|trecho|do livro|de )[^)]*\)\s*$").replace(e, ""), 240));
                }
                Some(s)
            })
            .take(8)
            .collect();
        if !sentidos.is_empty() {
            classes.push(json!({ "classe": re!(r"[¹²³\d]").replace_all(&nome, "").trim(), "cab": cab, "sentidos": sentidos }));
        }
    }
    if classes.is_empty() { Value::Null } else { json!({ "palavra": palavra, "classes": classes, "origem": origem }) }
}

/** De que palavra esta pode ser o plural ou o feminino, da mais para a menos provável. */
pub fn formas(p: &str) -> Vec<String> {
    let w = p.to_lowercase();
    let mut out: Vec<String> = vec![];
    let mut troca = |re: &regex::Regex, por: &[&str]| {
        if re.is_match(&w) {
            out.extend(por.iter().map(|x| re.replace(&w, *x).into_owned()));
        }
    };
    troca(re!(r"(?:ões|ães|ãos)$"), &["ão"]);
    troca(re!(r"ns$"), &["m"]);
    troca(re!(r"([aou])is$"), &["${1}l"]);
    troca(re!(r"éis$"), &["el"]);
    troca(re!(r"eis$"), &["il", "el"]);
    troca(re!(r"is$"), &["il"]);
    troca(re!(r"([rzs])es$"), &["${1}", "${1}e"]);
    troca(re!(r"s$"), &[""]);
    if re!(r"oras?$").is_match(&w) {
        troca(re!(r"as?$"), &[""]);
    }
    troca(re!(r"as?$"), &["o"]);
    unicos(out).into_iter().filter(|x| tam(x) > 1 && *x != w).take(4).collect()
}

static LIVRE_EM: Mutex<i64> = Mutex::new(0); // até quando ele pediu que se espere
static VEZ: Mutex<()> = Mutex::new(()); // uma procura de cada vez

pub fn espera_de(r: &ureq::Response) -> u64 {
    (r.header("retry-after").and_then(|x| x.trim().parse::<u64>().ok()).filter(|x| *x > 0).unwrap_or(30)).clamp(5, 120)
}
fn pedido(dados: &[(&str, &str)]) -> Result<Value, Fora> {
    let falta = *LIVRE_EM.lock().unwrap_or_else(|e| e.into_inner()) - agora();
    if falta > 0 {
        return Err(pausa((falta as u64).div_ceil(1000), "o Wikcionário"));
    }
    let form: Vec<(&str, &str)> = [("format", "json"), ("formatversion", "2")].iter().chain(dados).copied().collect();
    let r = chamar(agente().post(&para(API)).timeout(Duration::from_secs(20)).send_form(&form))?;
    if r.status() == 429 || r.status() == 503 {
        let s = espera_de(&r);
        *LIVRE_EM.lock().unwrap_or_else(|e| e.into_inner()) = agora() + s as i64 * 1000;
        return Err(pausa(s, "o Wikcionário"));
    }
    let j = em_json(r)?;
    match j["error"]["info"].as_str() {
        Some(e) => Err(fora(e)),
        None => Ok(j),
    }
}

/** Onde o texto se parte: antes de cada "\n" + marca. */
fn partir<'a>(s: &'a str, re: &regex::Regex) -> Vec<&'a str> {
    let (mut out, mut de) = (vec![], 0);
    for m in re.find_iter(s) {
        out.push(&s[de..m.start()]);
        de = m.start() + 1;
    }
    out.push(&s[de..]);
    out
}

#[derive(Clone, Debug)]
pub struct Cru { pub texto: String, pub de: Option<String> }
/** Só o que interessa do texto de uma página; de: a palavra de que esta é uma forma. */
pub fn cortar(cru: &str, titulo: &str) -> Option<Cru> {
    let m = re!(r"(?i)(?:^|\n)=\s*(?:\{\{-pt-\}\}|Português)\s*=[^\n]*\n").find(cru)?;
    let resto = &cru[m.end()..];
    let pt = &resto[..re!(r"\n=[^=]").find(resto).map_or(resto.len(), |x| x.start())];
    let fica: Vec<&str> = partir(pt, re!(r"\n==[^=]"))
        .into_iter()
        .map(|p| p.trim_start_matches('\n').split("\n===").next().unwrap().trim())
        .filter(|p| re!(r"^==\s*(.+?)\s*==").captures(p).is_some_and(|m| e_classe(&re!(r"^\{\{|['\[]").replace_all(&m[1], "")) || re!(r"(?i)etimologia").is_match(&m[1])))
        .collect();
    if fica.is_empty() {
        return None;
    }
    let texto = fica.join("\n\n");
    let texto = re!(r"(?i)\[\[(?:Imagem|Ficheiro|Arquivo|File|Image|Categoria|Category):(?:[^\[\]]|\[\[[^\]]*\]\])*\]\]").replace_all(&texto, "");
    let texto = re!(r"\{\{\s*PAGENAME\s*\}\}").replace_all(&texto, regex::NoExpand(titulo)).into_owned();
    // (é forma de outra, se todas as classes o disserem, ou uma de adjetivo, ou o único sentido)
    let classes: Vec<_> = fica.iter().filter(|p| !re!(r"(?i)^==\s*(?:\{\{)?etim").is_match(p)).collect();
    let forma = classes.iter().all(|p| re!(r"(?i)^==\s*Forma").is_match(p))
        || classes.iter().any(|p| re!(r"(?i)^==\s*Forma de adjetivo").is_match(p))
        || (classes.len() == 1 && re!(r"(?m)^#[^*:#]").find_iter(&texto).count() == 1 && re!(r"(?im)^#\s*(?:plural|feminino)").is_match(&texto));
    let de = forma
        .then(|| re!(r"\{\{aviso\.flexão\|([\p{L}-]+)").captures(&texto).or_else(|| re!(r"(?i)(?:\bverbo|(?:plural|feminino|masculino|diminutivo|aumentativo|superlativo|particípio|gerúndio|infinitivo)(?: \p{L}+)* d[eo])\W*(?:verbo\W*)?\[\[([\p{L}-]+)").captures(&texto)).map(|m| m[1].to_string()))
        .flatten();
    Some(Cru { texto, de })
}

/** Nomes que mudaram no caminho (maiúsculas, redireções): o que vale no fim. */
pub fn segue<'a>(query: &'a Value, t: &'a str) -> &'a str {
    let vai = |t: &str| ["redirects", "normalized"].iter().find_map(|k| query[k].as_array()?.iter().rev().find(|x| x["from"] == t)?["to"].as_str());
    let mut t = t;
    for _ in 0..3 {
        match vai(t) {
            Some(x) => t = x,
            None => break,
        }
    }
    t
}

type Tem = HashMap<String, Option<Cru>>;
/** O texto cru destas palavras, em `tem`. */
fn buscar(palavras: Vec<String>, tem: &mut Tem) -> Result<(), Fora> {
    let falta: Vec<String> = unicos(palavras).into_iter().filter(|p| !tem.contains_key(p)).collect();
    for lote in falta.chunks(JUNTAS) {
        let j = pedido(&[("action", "query"), ("prop", "revisions"), ("rvprop", "content"), ("rvslots", "main"), ("redirects", "1"), ("titles", &lote.join("|"))])?;
        let q = &j["query"];
        let paginas: HashMap<&str, &str> = q["pages"].as_array().into_iter().flatten().filter_map(|p| Some((p["title"].as_str()?, p["revisions"][0]["slots"]["main"]["content"].as_str()?))).collect();
        for p in lote {
            let t = segue(q, p);
            tem.insert(p.clone(), paginas.get(t).and_then(|c| cortar(c, t)));
        }
    }
    Ok(())
}

/** Os verbetes destas palavras: { achou, verbete, base } para cada uma. */
pub fn verbetes(palavras: &[String]) -> Result<Vec<(String, Value)>, Fora> {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut tem = Tem::new();
    let alts: Vec<Vec<String>> = palavras.iter().map(|p| unicos(std::iter::once(p.to_lowercase()).chain(formas(p))).into_iter().filter(|x| x != p).collect()).collect();
    buscar(palavras.iter().cloned().chain(alts.iter().flatten().cloned()).collect(), &mut tem)?;
    // cada palavra: ela mesma, ou a primeira das que podem ser a sua; e, se é uma forma, a palavra de origem
    let ha = |tem: &Tem, w: &str| tem.get(w).is_some_and(|x| x.is_some());
    let quem: Vec<Option<String>> = palavras.iter().zip(&alts).map(|(p, a)| std::iter::once(p).chain(a).find(|x| ha(&tem, x)).cloned()).collect();
    let base: Vec<Option<String>> = quem.iter().map(|w| w.as_ref().and_then(|w| tem[w].as_ref()?.de.clone().filter(|d| d != w))).collect();
    buscar(base.iter().flatten().cloned().collect(), &mut tem)?;
    let usa: Vec<String> = unicos(quem.iter().zip(&base).flat_map(|(w, d)| [w.clone(), d.clone()]).flatten()).into_iter().filter(|w| ha(&tem, w)).collect();
    let mut lidos: HashMap<String, Value> = HashMap::new();
    for lote in usa.chunks(25) {
        let text = lote.iter().enumerate().map(|(k, w)| format!("<div class=\"folio-{k}\">\n=Português=\n{}\n</div>", tem[w].as_ref().unwrap().texto)).collect::<Vec<_>>().join("\n");
        let j = pedido(&[("action", "parse"), ("contentmodel", "wikitext"), ("prop", "text"), ("disableeditsection", "1"), ("disablelimitreport", "1"), ("disabletoc", "1"), ("title", "Folio"), ("text", &text)])?;
        let h = j["parse"]["text"].as_str().unwrap_or("");
        let ms: Vec<_> = re!(r#"<div class="folio-(\d+)">"#).captures_iter(h).collect();
        for (i, m) in ms.iter().enumerate() {
            let Some(w) = m[1].parse::<usize>().ok().and_then(|k| lote.get(k)) else { continue };
            let ate = ms.get(i + 1).map_or(h.len(), |x| x.get(0).unwrap().start());
            lidos.insert(w.clone(), ler_verbete(w, &h[m.get(0).unwrap().end()..ate]));
        }
    }
    let lido = |w: &Option<String>| w.as_ref().and_then(|w| lidos.get(w)).cloned().unwrap_or(Value::Null);
    Ok(palavras
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let v = lido(&quem[i]);
            let b = if v.is_null() { Value::Null } else { lido(&base[i]) };
            (p.clone(), json!({ "achou": !v.is_null(), "verbete": v, "base": b }))
        })
        .collect())
}
