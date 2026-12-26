// O servidor de dentro: entrega o Folio à janela e guarda o acervo. As rotas são as mesmas de servidor.mjs, para que o resto do
// Folio não saiba com qual dos dois fala. Atende só este computador.
use crate::banco::Banco;
use crate::gratuitos::Gratuitos;
use crate::http::{falha, json, tipo_de, Pedido, Sai, R};
use crate::ia::IA;
use crate::re;
use crate::vozes::{Achada, Vozes};
use serde_json::{json, value::RawValue};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_http::{Method, Server};

const PORTAS: [u16; 5] = [48895, 48896, 48897, 48898, 48899]; // (a primeira livre: quase sempre a mesma, e a janela lembra-se dos ajustes)

struct Folio {
    raiz: PathBuf,
    pasta: PathBuf,
    banco: Arc<Banco>,
    ia: Arc<IA>,
    gratuitos: Arc<Gratuitos>,
    vozes: Vozes,
}

/** Liga o servidor num processo que segue com a janela; → a porta. */
pub fn ligar(raiz: PathBuf, pasta: PathBuf) -> Result<u16, String> {
    let banco = Arc::new(Banco::abrir(&pasta)?);
    let f = Arc::new(Folio { ia: IA::novo(banco.clone(), &pasta), gratuitos: Gratuitos::novo(&pasta), vozes: Vozes::novo(&pasta), banco, raiz, pasta });
    let pedida = std::env::var("PORTA").ok().and_then(|p| p.parse().ok());
    let (servidor, porta) = pedida.map_or(PORTAS.to_vec(), |p| vec![p]).into_iter().find_map(|p| Server::http(("127.0.0.1", p)).ok().map(|s| (s, p))).ok_or("every port is taken")?;
    std::thread::spawn(move || {
        while let Ok(q) = servidor.recv() {
            let f = f.clone();
            std::thread::spawn(move || {
                let mut p = Pedido::novo(q);
                // (um tropeço num pedido não leva os outros)
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.atender(&mut p))).unwrap_or_else(|_| falha(500, "the server stumbled"));
                let _ = p.responder(r); // (quem pediu pode ter ido embora)
            });
        }
    });
    Ok(porta)
}

impl Folio {
    fn atender(&self, p: &mut Pedido) -> R<Sai> {
        // (só atende pelo nome que tem: assim um endereço de fora apontado para cá não lê o acervo)
        let nome = re!(r":\d+$").replace(p.cab("host").unwrap_or(""), "").to_lowercase();
        if !matches!(nome.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
            return falha(421, "unknown address");
        }
        if p.caminho.starts_with("/api/") {
            return self.api(p);
        }
        if p.caminho == "/prova" {
            return prova(p);
        }
        if !p.e(Method::Get) && !p.e(Method::Head) {
            return falha(405, "this is read only");
        }
        if p.caminho == "/sw.js" {
            return Ok(Sai::Bytes { tipo: "text/javascript; charset=utf-8".into(), cache: "no-cache", b: self.service_worker()?.into_bytes() });
        }
        let pede = crate::http::decodifica(&p.caminho, false);
        let rel = Some(pede.trim_start_matches('/')).filter(|r| !r.is_empty()).unwrap_or("index.html");
        // só isto sai daqui: o acervo não é um arquivo do site
        let publico = re!(r"^(?:index\.html|manifest\.webmanifest|(?:css|js|fonts|icons|assets|vendor|voz)/.+)$").is_match(rel);
        if !publico || rel.contains("..") || rel.contains(['\\', ':', '\0']) {
            return falha(404, "it does not exist");
        }
        let c = self.raiz.join(rel);
        if c.is_file() {
            return Ok(Sai::Arquivo { tipo: tipo_de(&c), c });
        }
        match self.vozes.pedir(rel) {
            _ if p.e(Method::Head) => falha(404, "it does not exist"),
            None => falha(404, "it does not exist"),
            Some(v) => Ok(match v? {
                Achada::Aqui(c) => Sai::Arquivo { c, tipo: "application/octet-stream" },
                Achada::Vindo { de, n, total } => Sai::Corre { tipo: "application/octet-stream", cabs: vec![("x-folio-baixando", total.to_string())], de, n: Some(n) },
            }),
        }
    }

    fn api(&self, p: &mut Pedido) -> R<Sai> {
        // (um site qualquer aberto no navegador não consegue mandar este cabeçalho para cá: só o próprio Folio muda o acervo)
        if !p.e(Method::Get) && !p.e(Method::Head) && p.cab("x-folio") != Some("1") {
            return falha(403, "only Folio may change the library");
        }
        let c = p.caminho.clone();
        if c == "/api/estado" {
            let (seq, quantos) = self.banco.estado()?;
            return json(&json!({ "ok": true, "seq": seq, "pasta": self.pasta, "quantos": quantos, "ia": self.ia.estado() }));
        }
        if c == "/api/mudancas" && p.e(Method::Get) {
            return json(&self.banco.mudancas(p.param("desde").parse().unwrap_or(0), p.param("aparelho"))?);
        }
        if c == "/api/mudancas" && p.e(Method::Post) {
            #[derive(serde::Deserialize)]
            struct Vem { itens: Option<Vec<Box<RawValue>>>, aparelho: Option<String>, visto: Option<f64> }
            let v: Vem = p.corpo(64_000_000)?;
            let (Some(itens), Some(aparelho)) = (v.itens, v.aparelho) else { return falha(400, "the items are missing") };
            return json(&self.banco.receber(itens, &aparelho, v.visto.unwrap_or(0.0) as i64)?);
        }
        if let Some(m) = re!(r"^/api/arquivos/([^/]+)/(pdf|capa|origem|linhas)$").captures(&c) {
            let id = crate::http::decodifica(&m[1], false);
            if p.e(Method::Put) {
                let n = p.cab("content-length").and_then(|n| n.parse().ok());
                let bytes = self.banco.guardar(&id, &m[2], p.entrada(), n)?;
                return json(&json!({ "ok": true, "bytes": bytes }));
            }
            let c = self.banco.caminho(&id, &m[2])?;
            if !c.exists() {
                return falha(404, "it is not here");
            }
            let tipo = match &m[2] {
                "pdf" => "application/pdf",
                "capa" => "image/jpeg",
                "linhas" => "application/json; charset=utf-8",
                _ => "application/octet-stream",
            };
            return Ok(Sai::Arquivo { c, tipo });
        }
        if let Some(s) = self.gratuitos.rota(p)? {
            return Ok(s);
        }
        if let Some(s) = self.ia.rota(p)? {
            return Ok(s);
        }
        falha(404, "it does not exist")
    }

    /** O service worker sai com a lista e a versão do que está na pasta agora: mudou um arquivo, o Folio se atualiza. */
    fn service_worker(&self) -> R<String> {
        let cru = std::fs::read_to_string(self.raiz.join("sw.js"))?;
        let Some(m) = re!(r"(?s)const FILES = (\[.*?\]);").captures(&cru) else { return Ok(cru) };
        let velhos: Vec<String> = serde_json::from_str(&m[1])?;
        let mut l: Vec<String> = velhos.into_iter().filter(|f| f == "./" || self.raiz.join(f).exists()).collect();
        let mut achados = vec!["voz/worker.js".to_string(), "voz/tokens.js".into(), "voz/en/voice.js".into()];
        anda(&self.raiz, "js", &mut achados)?;
        for f in achados {
            if !l.contains(&f) && self.raiz.join(&f).exists() {
                l.push(f);
            }
        }
        let mut h = Sha1::new_with_prefix(&cru);
        for f in l.iter().filter(|f| *f != "./") {
            let m = std::fs::metadata(self.raiz.join(f))?;
            h.update(format!("{f}{}.{:?}", m.len(), m.modified().ok()));
        }
        let v: String = h.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect();
        let s = re!(r"const VERSION = '.*?';").replace(&cru, regex::NoExpand(&format!("const VERSION = '{v}';"))).into_owned();
        Ok(re!(r"(?s)const FILES = \[.*?\];").replace(&s, regex::NoExpand(&format!("const FILES = {};", serde_json::to_string(&l)?))).into_owned())
    }
}

fn anda(raiz: &Path, p: &str, l: &mut Vec<String>) -> std::io::Result<()> {
    for e in std::fs::read_dir(raiz.join(p))? {
        let e = e?;
        let n = format!("{p}/{}", e.file_name().to_string_lossy());
        if e.file_type()?.is_dir() { anda(raiz, &n, l)? } else { l.push(n) }
    }
    Ok(())
}

/** O que uma prova de dentro da janela conta (FOLIO_PROVA, main.rs); fora dos testes isto não existe. */
fn prova(p: &mut Pedido) -> R<Sai> {
    use std::io::Read;
    if std::env::var_os("FOLIO_PROVA").is_none() {
        return falha(404, "it does not exist");
    }
    let mut t = String::new();
    p.entrada().take(20_000_000).read_to_string(&mut t)?;
    anota(&t);
    json(&json!({}))
}
pub fn anota(t: &str) {
    use std::io::Write;
    let Some(f) = std::env::var_os("FOLIO_PROVA_SAIDA") else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(f, "{} {t}", crate::http::agora() % 1_000_000);
    }
}
