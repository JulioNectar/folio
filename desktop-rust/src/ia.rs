// O que depende de um modelo de linguagem (DeepSeek, ou outro que fale o mesmo protocolo) e o dicionário (Wikcionário).
//   · o mapa de um livro: episódios em cada trecho, depois capítulos, temas, personagens e o material que combina com ele;
//   · o sentido de uma palavra na frase; a explicação de um trecho e a conversa sobre o livro.
// A chave fica só aqui, em dados/config.json (ou na variável DEEPSEEK_API_KEY): a janela nunca a recebe de volta.
use crate::banco::Banco;
use crate::http::{agente, agora, chamar, em_json, falha, json, para, Aos, Falha, Pedido, Sai, R};
use crate::texto::{corta, lista, num, redondo, tam, txt, unicos};
use crate::{dicaberto, instrucoes as diz, re, wikcionario, wikipedia};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tiny_http::Method;
use unicode_normalization::UnicodeNormalization;

const PRECO: (f64, f64, f64) = (0.15, 0.003, 0.6); // US$ por milhão de tokens (entra, do cache, sai), fora do horário de pico (nele, o dobro)
const TRECHO: usize = 38000; // letras de livro por pedido, na primeira passada
const JUNTOS: usize = 6;
const DIA: i64 = 86_400_000;

fn idioma(l: &Value) -> &'static str {
    if l == "en" { "inglês" } else { "português do Brasil" }
}
fn de_autor(a: &str) -> String {
    if a.is_empty() { String::new() } else { format!(", de {a}") }
}

#[derive(Clone)]
struct Andamento { feito: usize, total: usize, fase: &'static str, erro: Option<String>, pronto: bool }
impl Andamento {
    fn json(&self) -> Value {
        let mut v = json!({ "feito": self.feito, "total": self.total, "fase": self.fase });
        if let Some(e) = &self.erro {
            v["erro"] = json!(e);
        }
        if self.pronto {
            v["pronto"] = json!(true);
        }
        v
    }
}

pub struct IA {
    banco: Arc<Banco>,
    arquivo: PathBuf,
    salvo: Mutex<Value>,
    andando: Mutex<HashMap<String, Andamento>>,
}

impl IA {
    pub fn novo(banco: Arc<Banco>, pasta: &Path) -> Arc<Self> {
        let arquivo = pasta.join("config.json");
        let salvo = std::fs::read(&arquivo).ok().and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|e| eprintln!("config.json {e}")).ok()).filter(Value::is_object).unwrap_or(json!({}));
        Arc::new(IA { banco, arquivo, salvo: Mutex::new(salvo), andando: Default::default() })
    }
    /** (endereço, modelo, chave) */
    fn conf(&self) -> (String, String, String) {
        let s = self.salvo.lock().unwrap_or_else(|e| e.into_inner());
        let v = |k: &str| s[k].as_str().filter(|x| !x.is_empty()).map(String::from);
        (v("url").unwrap_or("https://api.deepseek.com".into()), v("modelo").unwrap_or("deepseek-flash".into()), v("chave").or(std::env::var("DEEPSEEK_API_KEY").ok()).unwrap_or_default())
    }
    pub fn estado(&self) -> Value {
        let (url, modelo, chave) = self.conf();
        let servico = re!(r"^https?://([^/:?#]+)").captures(&url).map_or(String::new(), |m| m[1].to_lowercase());
        json!({ "pronta": !chave.is_empty(), "modelo": modelo, "servico": servico, "preco": { "entra": PRECO.0, "cache": PRECO.1, "sai": PRECO.2 } })
    }

    // ---------------------------------------------------------------- falar com o modelo
    fn pedir(&self, corpo: Value) -> R<ureq::Response> {
        let (url, modelo, chave) = self.conf();
        if chave.is_empty() {
            return falha(409, "The AI key is missing. Put yours in Settings.");
        }
        let mut c = json!({ "model": modelo, "thinking": { "type": "disabled" } });
        c.as_object_mut().unwrap().extend(corpo.as_object().unwrap().clone());
        let c = c.to_string();
        let mut ult = Falha(502, "Could not reach the AI service".into());
        for t in 0..4u32 {
            if t > 0 {
                std::thread::sleep(Duration::from_millis(800 * 3u64.pow(t - 1) + agora() as u64 % 400));
            }
            let r = agente().post(&para(&format!("{}/chat/completions", url.trim_end_matches('/')))).timeout(Duration::from_secs(240)).set("content-type", "application/json").set("authorization", &format!("Bearer {chave}")).send_string(&c);
            let Ok(r) = chamar(r) else { continue };
            match r.status() {
                200..=299 => return Ok(r),
                401 => return falha(409, "The AI service refused the key. Check it in Settings."),
                402 => return falha(402, "The account at the AI service is out of credit."),
                s => {
                    ult = Falha(502, format!("The AI service answered {s}"));
                    if s != 429 && s < 500 {
                        eprintln!("IA {s} {}", corta(&r.into_string().unwrap_or_default(), 400));
                        return Err(ult);
                    }
                }
            }
        }
        Err(ult)
    }
    fn pedir_json(&self, sistema: &str, usuario: &str, max: u32, gasto: Option<&Mutex<[f64; 3]>>) -> R<Value> {
        for _ in 0..3 {
            let r = self.pedir(json!({ "messages": [{ "role": "system", "content": sistema }, { "role": "user", "content": usuario }], "response_format": { "type": "json_object" }, "max_tokens": max, "temperature": 0.3 }))?;
            let Ok(r) = em_json(r) else { continue };
            if let Some(g) = gasto {
                let u = |k: &str| r["usage"][k].as_f64().unwrap_or(0.0);
                let c = u("prompt_cache_hit_tokens");
                let mut g = g.lock().unwrap_or_else(|e| e.into_inner());
                g[0] += u("prompt_tokens") - c;
                g[1] += c;
                g[2] += u("completion_tokens");
            }
            // (veio vazio ou cortado: outra vez)
            let s = r["choices"][0]["message"]["content"].as_str().unwrap_or("");
            if let (Some(a), Some(b)) = (s.find('{'), s.rfind('}')) {
                if let Some(v) = s.get(a..=b).and_then(|x| serde_json::from_str(x).ok()) {
                    return Ok(v);
                }
            }
        }
        falha(502, "The AI did not answer in the expected format")
    }

    // ---------------------------------------------------------------- o mapa do livro
    fn muda(&self, id: &str, f: impl FnOnce(&mut Andamento)) {
        if let Some(a) = self.andando.lock().unwrap_or_else(|e| e.into_inner()).get_mut(id) {
            f(a);
        }
    }
    fn analisar(self: &Arc<Self>, id: &str, d: Value) -> Value {
        let mut an = self.andando.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(a) = an.get(id).filter(|a| a.erro.is_none() && !a.pronto) {
            return a.json();
        }
        let a = Andamento { feito: 0, total: 1, fase: "lendo", erro: None, pronto: false };
        an.insert(id.into(), a.clone());
        let (eu, id) = (self.clone(), id.to_string());
        std::thread::spawn(move || {
            let r = eu.mapear(&id, &d).and_then(|m| eu.banco.por("mapa", &id, &id, &m));
            eu.muda(&id, |a| match r {
                Ok(()) => a.pronto = true,
                Err(Falha(s, m)) => {
                    eprintln!("mapa {id} {m}");
                    a.erro = Some(if s == 500 { "The analysis stopped halfway".into() } else { m });
                }
            });
        });
        a.json()
    }

    fn mapear(&self, id: &str, d: &Value) -> R<Value> {
        let (titulo, autor) = (txt(&d["titulo"], 300), txt(&d["autor"], 200));
        let paginas = lista(&d["paginas"]);
        let n = paginas.len() as f64;
        let mut partes: Vec<String> = vec![];
        let (mut s, mut tem) = (String::new(), 0);
        for (i, p) in paginas.iter().enumerate() {
            let Some(p) = p.as_str().filter(|p| !p.trim().is_empty()) else { continue };
            let t = format!("\n[[p. {}]]\n{p}", i + 1);
            let k = tam(&t);
            if !s.is_empty() && tem + k > TRECHO {
                partes.push(std::mem::take(&mut s));
                tem = 0;
            }
            s += &t;
            tem += k;
        }
        if !s.is_empty() {
            partes.push(s);
        }
        if partes.is_empty() {
            return falha(422, "This book has no text to analyse");
        }
        let total = partes.len() + 1;
        self.muda(id, |a| a.total = total);
        let gasto = Mutex::new([0.0; 3]);
        let sis = diz::EPISODIOS.replace("@IDIOMA", idioma(&d["lingua"]));
        let livro = format!("Livro: {titulo}{}", de_autor(&autor));
        let pagina = |v: &Value| redondo(num(v, 1.0, n));
        let prox = AtomicUsize::new(0);
        let achados = Mutex::new((vec![], vec![]));
        let deu = Mutex::new(Ok(()));
        std::thread::scope(|sc| {
            for _ in 0..JUNTOS.min(partes.len()) {
                sc.spawn(|| loop {
                    let k = prox.fetch_add(1, Ordering::Relaxed);
                    let Some(parte) = partes.get(k).filter(|_| deu.lock().unwrap_or_else(|e| e.into_inner()).is_ok()) else { break };
                    match self.pedir_json(&sis, &format!("{livro}\n\n{parte}"), 6000, Some(&gasto)) {
                        Err(e) => *deu.lock().unwrap_or_else(|e| e.into_inner()) = Err(e),
                        Ok(r) => {
                            let nomes = |v: &Value, max, quantos| lista(v).iter().map(|x| txt(x, max)).filter(|x| !x.is_empty()).take(quantos).collect::<Vec<_>>();
                            let mut a = achados.lock().unwrap_or_else(|e| e.into_inner());
                            for e in lista(&r["episodios"]).iter().filter(|e| !txt(&e["titulo"], 120).is_empty()) {
                                let temas: Vec<String> = nomes(&e["temas"], 40, 4).iter().map(|x| x.to_lowercase()).collect();
                                a.0.push((k, json!({ "pagina": pagina(&e["pagina"]), "inicio": txt(&e["inicio"], 120), "titulo": txt(&e["titulo"], 120), "resumo": txt(&e["resumo"], 420), "temas": temas, "personagens": nomes(&e["personagens"], 60, 12) })));
                            }
                            for c in lista(&r["capitulos"]).iter().filter(|c| !txt(&c["titulo"], 160).is_empty()) {
                                a.1.push((k, json!({ "pagina": pagina(&c["pagina"]), "titulo": txt(&c["titulo"], 160) })));
                            }
                            drop(a);
                            self.muda(id, |a| a.feito += 1);
                        }
                    }
                });
            }
        });
        deu.into_inner().unwrap()?;
        let ordem = |mut l: Vec<(usize, Value)>| {
            l.sort_by_key(|(k, e)| (e["pagina"].as_i64(), *k));
            l.into_iter().map(|(_, e)| e).collect::<Vec<_>>()
        };
        let (eps, caps) = achados.into_inner().unwrap();
        let (eps, caps) = (ordem(eps), ordem(caps));
        self.muda(id, |a| a.fase = "organizando");
        let sumario: Vec<(i64, String, usize)> = lista(&d["sumario"]).iter().filter(|o| num(&o["page"], 0.0, f64::MAX) != 0.0 && !txt(&o["title"], 160).is_empty()).map(|o| (pagina(&o["page"]), txt(&o["title"], 160), num(&o["depth"], 0.0, 20.0) as usize)).collect();
        let junta = |l: Vec<String>, se: &str| if l.is_empty() { se.to_string() } else { l.join("\n") };
        let s = |v: &Value| v.as_str().unwrap_or("").to_string();
        let nomes = |v: &Value| lista(v).iter().map(s).collect::<Vec<_>>().join(", ");
        let lidos = eps.iter().enumerate().map(|(i, e)| format!("{i}. (p. {}) {}: {} [{}] {{{}}}", e["pagina"], s(&e["titulo"]), s(&e["resumo"]), nomes(&e["temas"]), nomes(&e["personagens"]))).collect::<Vec<_>>().join("\n");
        let r = self.pedir_json(
            &diz::MAPA.replace("@IDIOMA", idioma(&d["lingua"])),
            &format!(
                "{livro} ({} páginas)\n\nSumário do arquivo: {}\n\nTítulos impressos: {}\n\nEpisódios:\n{}",
                paginas.len(),
                junta(sumario.iter().take(150).map(|(p, t, k)| format!("{}p. {p} {t}", "  ".repeat(*k))).collect(), "não tem"),
                junta(caps.iter().take(200).map(|c| format!("p. {} {}", c["pagina"], s(&c["titulo"]))).collect(), "nenhum"),
                corta(&lidos, 400_000)
            ),
            12000,
            Some(&gasto),
        )?;
        let mut capitulos: Vec<Value> = lista(&r["capitulos"]).iter().map(|c| json!({ "pagina": pagina(&c["pagina"]), "titulo": txt(&c["titulo"], 160), "resumo": txt(&c["resumo"], 300) })).filter(|c| c["titulo"] != "").collect();
        if capitulos.is_empty() {
            let de: Vec<(i64, String)> = if sumario.is_empty() { caps.iter().map(|c| (c["pagina"].as_i64().unwrap_or(1), s(&c["titulo"]))).collect() } else { sumario.into_iter().map(|(p, t, _)| (p, t)).collect() };
            capitulos = de.into_iter().map(|(p, t)| json!({ "pagina": p, "titulo": t, "resumo": "" })).collect();
        }
        capitulos.sort_by_key(|c| c["pagina"].as_i64());
        // os temas e os personagens, cada um com os episódios onde aparece
        let com = |l: &Value, k: &str, max: usize| -> Vec<Value> {
            lista(l)
                .iter()
                .filter_map(|t| {
                    let mut e = unicos(lista(&t["episodios"]).iter().filter_map(|x| x.as_f64().or(x.as_str().and_then(|x| x.trim().parse().ok()))).filter(|x| x.fract() == 0.0 && *x >= 0.0 && (*x as usize) < eps.len()).map(|x| x as usize));
                    e.sort_unstable();
                    let nome = txt(&t["nome"], 60);
                    (!nome.is_empty() && !e.is_empty()).then(|| Value::Object([("nome".to_string(), json!(nome)), (k.to_string(), json!(txt(&t[k], 300))), ("episodios".to_string(), json!(e))].into_iter().collect()))
                })
                .take(max)
                .collect()
        };
        let m = &r["material"];
        let um = |v: &Value, de: &[&str]| de.iter().find(|x| *v == **x).unwrap_or(&de[0]).to_string();
        let cem = |k: &str| (num(&m[k], 0.0, 1.0) * 100.0 + 0.5).floor() / 100.0;
        let cor = m["cor"].as_str().filter(|c| re!(r"(?i)^#[0-9a-f]{6}$").is_match(c)).map(str::to_lowercase);
        let g = gasto.into_inner().unwrap();
        self.muda(id, |a| a.feito = a.total);
        Ok(json!({
            "id": id, "v": 1, "por": self.conf().1, "em": agora(), "paginas": paginas.len(),
            "sinopse": txt(&r["sinopse"], 1200), "genero": txt(&r["genero"], 60), "epoca": txt(&r["epoca"], 160),
            "capitulos": capitulos, "episodios": eps,
            "temas": com(&r["temas"], "descricao", 12),
            "personagens": com(&r["personagens"], "quem", 20),
            "material": {
                "papel": um(&m["papel"], &["comum", "branco", "antigo", "linho", "biblia", "jornal", "brilhante", "pergaminho", "papiro"]),
                "capa": um(&m["capa"], &["tecido", "couro", "papel"]),
                "cor": cor, "idade": cem("idade"), "uso": cem("uso"), "rasgos": cem("rasgos"), "queimado": cem("queimado"),
                "motivo": txt(&m["motivo"], 300),
            },
            "custo": ((g[0] * PRECO.0 + g[1] * PRECO.1 + g[2] * PRECO.2) / 1e6 * 1e5 + 0.5).floor() / 1e5,
        }))
    }

    // ---------------------------------------------------------------- o dicionário
    /** Várias palavras de uma vez: [{ achou, verbete, base }], ou { achou: false, fora, espera } se ele não responde agora. */
    fn procurar(&self, palavras: &[String]) -> Value {
        let unicas = unicos(palavras.iter().cloned());
        let recente = |v: &Value, dias: i64| agora() - v["em"].as_i64().unwrap_or(0) < dias * DIA;
        let mut feitas: HashMap<String, Value> = HashMap::new();
        let mut novas = vec![];
        for p in &unicas {
            match self.banco.palavra(&format!("w6|{p}")).filter(|t| t["achou"] == true || recente(t, 7)) {
                Some(t) => drop(feitas.insert(p.clone(), t)),
                None => novas.push(p.clone()),
            }
        }
        if !novas.is_empty() {
            match wikcionario::verbetes(&novas) {
                Ok(l) => {
                    for (p, r) in l {
                        self.banco.guardar_palavra(&format!("w6|{p}"), &r);
                        feitas.insert(p, r);
                    }
                }
                Err(e) => {
                    eprintln!("dicionário {}", e.msg);
                    for p in novas {
                        feitas.insert(p, json!({ "achou": false, "fora": true, "espera": e.espera }));
                    }
                }
            }
        }
        // o dicionário de 1913: para o que o Wikcionário não tem; e, para uma palavra só, sempre
        let mut ditos: HashMap<String, Value> = HashMap::new();
        let mut pergunta = vec![];
        for p in unicas.iter().filter(|p| palavras.len() == 1 || feitas[*p]["achou"] != true) {
            match self.banco.palavra(&format!("da1|{p}")).filter(|t| !t["verbete"].is_null() || recente(t, 30)) {
                Some(t) => drop(ditos.insert(p.clone(), t["verbete"].clone())),
                None => {
                    let base = feitas[p]["base"]["palavra"].as_str().map(str::to_lowercase);
                    pergunta.push((p.clone(), unicos(std::iter::once(p.to_lowercase()).chain(base).chain(wikcionario::formas(p))).into_iter().take(5).collect()));
                }
            }
        }
        if !pergunta.is_empty() {
            for (p, v) in dicaberto::abertos(pergunta) {
                if let Some(v) = &v {
                    self.banco.guardar_palavra(&format!("da1|{p}"), &json!({ "verbete": v }));
                }
                ditos.insert(p, v.unwrap_or(Value::Null));
            }
        }
        palavras
            .iter()
            .map(|p| {
                let mut v = feitas[p].clone();
                if let Some(d) = ditos.get(p).filter(|d| !d.is_null()) {
                    v["aberto"] = d.clone();
                }
                v
            })
            .collect()
    }

    /** Um artigo da Wikipédia, guardado por um mês. */
    fn enciclopedia(&self, termo: &str, lingua: &str, exato: bool) -> Value {
        let chave = format!("wp1|{lingua}|{}{termo}", if exato { "=" } else { "" });
        let tem = self.banco.palavra(&chave);
        if let Some(t) = tem.as_ref().filter(|t| agora() - t["em"].as_i64().unwrap_or(0) < if t["achou"] == true { 30 } else { 7 } * DIA) {
            return t.clone();
        }
        match wikipedia::artigo(termo, lingua, exato) {
            Ok(r) => {
                self.banco.guardar_palavra(&chave, &r);
                r
            }
            Err(e) => {
                eprintln!("wikipedia {}", e.msg);
                tem.unwrap_or(json!({ "achou": false, "fora": true, "espera": e.espera }))
            }
        }
    }

    // ---------------------------------------------------------------- a conversa
    fn conversar(&self, p: &mut Pedido, d: Value) -> R<Sai> {
        let pergunta = txt(&d["pergunta"], 4000);
        let id = d["id"].as_str().unwrap_or("");
        let livro_id = d["livro"].as_str().unwrap_or("");
        if pergunta.is_empty() || livro_id.is_empty() || !re!(r"^[\w-]{6,60}$").is_match(id) {
            return falha(400, "the question is missing");
        }
        let trecho = txt(&d["trecho"], 4000);
        let antes = self.banco.conversa(id)?.map(|c| lista(&c["mensagens"]).to_vec()).unwrap_or_default();
        let antes = &antes[antes.len().saturating_sub(16)..];
        let (mut livro, mut n) = (String::new(), 0);
        for x in lista(&d["contexto"]) {
            let Some(t) = x[1].as_str().filter(|t| !t.is_empty()) else { continue };
            let s = format!("[[p. {}]]\n{t}\n", x[0].as_str().map_or(x[0].to_string(), String::from));
            n += tam(&s);
            if n > 1_600_000 {
                break;
            }
            livro += &s;
        }
        let sistema = format!(
            "{}\n\nLIVRO: {}{}\n\n{livro}",
            diz::CONVERSA.replace("@IDIOMA", idioma(&d["lingua"])).replace("@ATE", if d["alcance"] == "livro" { "" } else { "O leitor ainda não leu o resto: não conte o que vem depois." }),
            txt(&d["titulo"], 300),
            de_autor(&txt(&d["autor"], 200))
        );
        let pagina = redondo(num(&d["pagina"], 0.0, 1e6));
        let sobre = if trecho.is_empty() || !antes.is_empty() { String::new() } else { format!("Sobre este trecho{}: “{trecho}”\n\n", if pagina > 0 { format!(" da página {pagina}") } else { String::new() }) };
        let mut mensagens = vec![json!({ "role": "system", "content": sistema })];
        mensagens.extend(antes.iter().map(|m| json!({ "role": if m["quem"] == "voce" { "user" } else { "assistant" }, "content": m["texto"] })));
        mensagens.push(json!({ "role": "user", "content": format!("{sobre}{pergunta}") }));
        let r = self.pedir(json!({ "messages": mensagens, "stream": true, "max_tokens": 3000, "temperature": 0.6 }))?;
        let nome = Some(txt(&d["nome"], 120)).filter(|n| !n.is_empty()).unwrap_or(corta(&pergunta, 80).to_string());
        self.banco.abrir_conversa(id, livro_id, &nome, &trecho, pagina)?;
        self.banco.dizer(id, "voce", &pergunta)?;
        let mut sai = Aos::abrir(p.q.take().unwrap(), "text/event-stream; charset=utf-8")?;
        let mut tudo = String::new();
        let mut inteira = true;
        for l in BufReader::new(r.into_reader()).lines() {
            let Ok(l) = l else { inteira = false; break };
            let Some(l) = l.strip_prefix("data:").filter(|l| !l.contains("[DONE]")) else { continue };
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            let Some(t) = v["choices"][0]["delta"]["content"].as_str().filter(|t| !t.is_empty()) else { continue };
            tudo += t;
            if sai.diz(&json!({ "t": t })).is_err() {
                break; // (quem perguntou foi embora: fica o que já veio)
            }
        }
        let _ = sai.diz(&if inteira { json!({ "fim": true }) } else { json!({ "erro": "The answer was cut short" }) });
        if !tudo.is_empty() {
            self.banco.dizer(id, "ia", &tudo)?;
        }
        let _ = sai.fim();
        Ok(Sai::Feito)
    }

    // ---------------------------------------------------------------- as rotas
    pub fn rota(self: &Arc<Self>, p: &mut Pedido) -> R<Option<Sai>> {
        let c = p.caminho.clone();
        match c.as_str() {
            "/api/ia" if p.e(Method::Put) => {
                let d: Value = p.corpo(10_000)?;
                let mut novo = self.salvo.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(k) = d["chave"].as_str() {
                    if !k.is_empty() && !re!(r"^[\x21-\x7e]{8,300}$").is_match(k.trim()) {
                        return falha(400, "That does not look like a key");
                    }
                    novo["chave"] = json!(k.trim());
                }
                guardar_so_para_mim(&self.arquivo, &serde_json::to_string_pretty(&novo)?)?;
                *self.salvo.lock().unwrap_or_else(|e| e.into_inner()) = novo;
                return json(&self.estado()).map(Some);
            }
            "/api/dicionario" => {
                let ps: Vec<String> = p.param("p").nfc().collect::<String>().split('|').map(|w| w.trim().to_string()).take(60).collect();
                if !ps.iter().all(|w| re!(r"^[\p{L}\p{M}][\p{L}\p{M}'’ -]{0,50}$").is_match(w)) {
                    return falha(400, "this is not a word");
                }
                return json(&self.procurar(&ps)).map(Some);
            }
            "/api/wikipedia" | "/api/wikipedia/figura" => {
                let q = txt(&json!(p.param("p")), 200).nfc().collect::<String>().replace(['|', '#', '<', '>', '[', ']', '{', '}'], " ").trim().to_string();
                if q.is_empty() {
                    return falha(400, "the word is missing");
                }
                let r = self.enciclopedia(&q, if p.param("lingua") == "en" { "en" } else { "pt" }, p.param("exato") == "1");
                if c == "/api/wikipedia" {
                    return json(&r).map(Some);
                }
                let Some(u) = r["figura"]["url"].as_str() else { return falha(404, "it does not exist") };
                let (tipo, b) = wikipedia::figura(u).or_else(|e| { eprintln!("{}", e.msg); falha(502, "the picture did not come") })?;
                return Ok(Some(Sai::Bytes { tipo, cache: "private, max-age=604800", b }));
            }
            "/api/palavra" if p.e(Method::Post) => {
                let d: Value = p.corpo(100_000)?;
                let (palavra, frase) = (txt(&d["palavra"], 80), txt(&d["frase"], 900));
                if palavra.is_empty() {
                    return falha(400, "the word is missing");
                }
                let k = Sha1::digest(format!("{}{palavra}|{frase}", if d["lingua"] == "en" { "en|" } else { "" }));
                let k = format!("ia|{}", k.iter().map(|b| format!("{b:02x}")).collect::<String>());
                if let Some(v) = self.banco.palavra(&k) {
                    return json(&v).map(Some);
                }
                let r = self.pedir_json(&diz::PALAVRA.replace("@IDIOMA", idioma(&d["lingua"])), &format!("Livro: {}\nFrase: {frase}\nPalavra: {palavra}", txt(&d["titulo"], 200)), 500, None)?;
                let sin: Vec<String> = lista(&r["sinonimos"]).iter().map(|x| txt(x, 50)).filter(|x| !x.is_empty()).take(5).collect();
                let v = json!({ "sentido": txt(&r["sentido"], 500), "classe": txt(&r["classe"], 60), "sinonimos": sin, "nota": txt(&r["nota"], 400) });
                self.banco.guardar_palavra(&k, &v);
                return json(&v).map(Some);
            }
            "/api/conversa" if p.e(Method::Post) => {
                let d = p.corpo(64_000_000)?;
                return self.conversar(p, d).map(Some);
            }
            "/api/conversas" => return json(&self.banco.conversas(p.param("livro"))?).map(Some),
            _ => {}
        }
        if let Some(m) = re!(r"^/api/livros/([^/]+)/(analisar|andamento)$").captures(&c) {
            let id = crate::http::decodifica(&m[1], false);
            if &m[2] == "analisar" && p.e(Method::Post) {
                let d: Value = p.corpo(64_000_000)?;
                let certo = d["paginas"].as_array().is_some_and(|l| l.len() <= 20000 && l.iter().all(|x| x.is_null() || x.is_string()));
                if !certo {
                    return falha(400, "the pages are missing");
                }
                if self.conf().2.is_empty() {
                    return falha(409, "The AI key is missing. Put yours in Settings.");
                }
                return json(&self.analisar(&id, d)).map(Some);
            }
            let a = self.andando.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
            let mapa = if a.as_ref().is_none_or(|a| a.pronto) { self.banco.ler("mapa", &id)? } else { None };
            #[derive(serde::Serialize)]
            struct Resposta { andamento: Option<Value>, mapa: Option<Box<serde_json::value::RawValue>> }
            return json(&Resposta { andamento: a.map(|a| a.json()), mapa }).map(Some);
        }
        if let Some(m) = re!(r"^/api/conversas/([\w-]{6,60})$").captures(&c) {
            if p.e(Method::Delete) {
                self.banco.apagar_conversa(&m[1])?;
                return json(&json!({ "ok": true })).map(Some);
            }
            return match self.banco.conversa(&m[1])? {
                Some(x) => json(&x).map(Some),
                None => falha(404, "this conversation does not exist"),
            };
        }
        Ok(None)
    }
}

fn guardar_so_para_mim(c: &Path, s: &str) -> std::io::Result<()> {
    std::fs::write(c, s)?;
    #[cfg(unix)]
    std::fs::set_permissions(c, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(())
}
