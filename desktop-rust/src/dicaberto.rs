// O Dicionário Aberto: o Novo Dicionário da Língua Portuguesa de Cândido de Figueiredo (1913, em domínio público), transcrito e
// posto na rede com uma API livre (CC BY-SA). É o que conhece as palavras dos livros antigos.
use crate::http::{codifica, em_json, fora, pegar, Fora};
use crate::re;
use crate::texto::{entidades, espacos, sem_tags};
use serde_json::{json, Value};
use std::sync::Mutex;

const API: &str = "https://api.dicionario-aberto.net/word/";
const JUNTOS: usize = 4;

const CLASSES: [(&str, &str); 17] = [
    (r"(?i)^m\. e f\.?$", "Substantivo de dois gêneros"),
    (r"(?i)^m\. pl\.?$", "Substantivo masculino plural"),
    (r"(?i)^f\. pl\.?$", "Substantivo feminino plural"),
    (r"(?i)^m\.?$", "Substantivo masculino"),
    (r"(?i)^f\.?$", "Substantivo feminino"),
    (r"(?i)^adj\. m\. e f\.?$", "Adjetivo"),
    (r"(?i)^adj\.?$", "Adjetivo"),
    (r"(?i)^adv\.?$", "Advérbio"),
    (r"(?i)^prep\.?$", "Preposição"),
    (r"(?i)^conj\.?$", "Conjunção"),
    (r"(?i)^interj\.?$", "Interjeição"),
    (r"(?i)^pron\.?", "Pronome"),
    (r"(?i)^v\. t\. e i\.?$", "Verbo transitivo e intransitivo"),
    (r"(?i)^v\. i\. e p\.?$", "Verbo intransitivo e pronominal"),
    (r"(?i)^v\. t\.?$", "Verbo transitivo"),
    (r"(?i)^v\. i\.?$", "Verbo intransitivo"),
    (r"(?i)^v\. p\.?$", "Verbo pronominal"),
];
const USOS: [(&str, &str); 17] = [("prov.", "provincianismo"), ("ant.", "antigo"), ("bras.", "Brasil"), ("des.", "desusado"), ("fig.", "figurado"), ("ext.", "por extensão"), ("pop.", "popular"), ("gír.", "gíria"), ("poét.", "poético"), ("fam.", "familiar"), ("náut.", "náutica"), ("mil.", "militar"), ("bot.", "botânica"), ("zool.", "zoologia"), ("med.", "medicina"), ("jur.", "direito"), ("mús.", "música")];

fn classe_de(g: &str) -> String {
    static R: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();
    let rs = R.get_or_init(|| CLASSES.iter().map(|(r, _)| crate::texto::como_js(r)).collect());
    rs.iter().position(|r| r.is_match(g)).map_or(g.to_string(), |i| CLASSES[i].1.to_string())
}
fn limpo(s: &str) -> String {
    espacos(&entidades(&sem_tags(s), false).replace('_', "")).trim().to_string()
}
fn dentro<'a>(x: &'a str, re: &regex::Regex) -> Vec<&'a str> {
    re.captures_iter(x).map(|m| m.get(1).unwrap().as_str()).collect()
}
fn sem_parenteses(s: &str) -> String {
    re!(r"^\(|\)$").replace_all(s, "").into_owned()
}

/** O XML de uma ou mais entradas (homônimos) → { palavra, classes: [{ classe, cab, sentidos }], origem }, ou null. */
pub fn ler_aberto(palavra: &str, entradas: &[&str]) -> Value {
    let (mut classes, mut origem): (Vec<(String, Vec<Value>)>, String) = (vec![], String::new());
    for xml in entradas {
        let mut classe = String::new();
        for s in dentro(xml, re!(r"(?s)<sense\b[^>]*>(.*?)</sense>")) {
            let g = limpo(dentro(s, re!(r"(?s)<gramGrp\b[^>]*>(.*?)</gramGrp>")).first().unwrap_or(&""));
            if !g.is_empty() {
                classe = classe_de(&g);
            }
            let usos: Vec<String> = dentro(s, re!(r"(?s)<usg\b[^>]*>(.*?)</usg>")).into_iter().map(limpo).map(|u| USOS.iter().find(|(k, _)| *k == u.to_lowercase()).map_or(u, |(_, v)| v.to_string())).collect();
            let mut sentidos: Vec<Value> = vec![];
            for linha in dentro(s, re!(r"(?s)<def\b[^>]*>(.*?)</def>")).first().unwrap_or(&"").split('\n') {
                let linha = linha.trim();
                let t = limpo(linha);
                if t.is_empty() {
                    continue;
                }
                if re!(r"^\((?:Cast|Do |Da |De |Lat|Fr|It|Cp|Cf|Or|Por |B\. ?lat)").is_match(&t) {
                    if origem.is_empty() {
                        origem = sem_parenteses(&t);
                    }
                    continue;
                }
                sentidos.push(match re!(r"^([^_]{2,}?):\s*(?:<[^>]+>|«)*_(.+)_").captures(linha) {
                    Some(ex) => json!({ "texto": limpo(&ex[1]), "exemplo": re!(r"[.»]+$").replace(&limpo(&ex[2]), "") }),
                    None => json!({ "texto": t }),
                });
            }
            if sentidos.is_empty() {
                continue;
            }
            if !usos.is_empty() {
                sentidos[0]["texto"] = json!(format!("({}) {}", usos.join(", "), sentidos[0]["texto"].as_str().unwrap()));
            }
            match classes.last_mut() {
                Some((c, l)) if *c == classe => l.extend(sentidos),
                _ => classes.push((classe.clone(), sentidos)),
            }
        }
        let et = sem_parenteses(&limpo(dentro(xml, re!(r"(?s)<etym\b[^>]*>(.*?)</etym>")).first().unwrap_or(&"")));
        if origem.is_empty() {
            origem = et;
        }
    }
    if classes.is_empty() {
        return Value::Null;
    }
    let classes: Vec<Value> = classes.into_iter().map(|(c, mut s)| { s.truncate(14); json!({ "classe": c, "cab": "", "sentidos": s }) }).collect();
    json!({ "palavra": palavra, "classes": classes, "origem": origem })
}

fn uma(w: &str) -> Result<Value, Fora> {
    let r = pegar(&format!("{API}{}", codifica(w)), 8)?;
    if !(200..300).contains(&r.status()) {
        return Err(fora(format!("Dicionário Aberto: {}", r.status())));
    }
    let l = em_json(r)?;
    let xs: Vec<&str> = l.as_array().into_iter().flatten().filter(|x| matches!(&x["deleted"], Value::Null | Value::Bool(false)) || x["deleted"] == 0).filter_map(|x| x["xml"].as_str()).filter(|x| !x.is_empty()).collect();
    Ok(ler_aberto(w, &xs))
}

/** [(palavra, formas a tentar, pela ordem)] → [(palavra, verbete ou null)], ou None no lugar dele se não respondeu. */
pub fn abertos(candidatas: Vec<(String, Vec<String>)>) -> Vec<(String, Option<Value>)> {
    let fila = Mutex::new(candidatas.into_iter());
    let out = Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..JUNTOS {
            s.spawn(|| loop {
                let Some((palavra, formas)) = fila.lock().unwrap_or_else(|e| e.into_inner()).next() else { break };
                let mut v = Some(Value::Null);
                for f in &formas {
                    match uma(f) {
                        Ok(Value::Null) => continue,
                        Ok(x) => v = Some(x),
                        Err(e) => {
                            eprintln!("{}", e.msg);
                            v = None;
                        }
                    }
                    break;
                }
                out.lock().unwrap_or_else(|e| e.into_inner()).push((palavra, v));
            });
        }
    });
    out.into_inner().unwrap()
}
