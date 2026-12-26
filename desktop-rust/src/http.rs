// O que as rotas têm em comum: o pedido, a resposta, as falhas e os pedidos para fora.
use serde_json::Value;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, StatusCode};

/** Uma falha que se conta a quem pediu: o número HTTP e uma frase em inglês (js/i18n.js a traduz). */
#[derive(Debug, Clone)]
pub struct Falha(pub u16, pub String);
pub type R<T> = Result<T, Falha>;
pub fn falha<T>(status: u16, msg: &str) -> R<T> {
    Err(Falha(status, msg.into()))
}
/** O que não se esperava: fica escrito aqui, e para fora vai só que tropeçou. */
pub fn tropeco(e: impl std::fmt::Display) -> Falha {
    eprintln!("{e}");
    Falha(500, "the server stumbled".into())
}
impl From<std::io::Error> for Falha {
    fn from(e: std::io::Error) -> Self {
        tropeco(e)
    }
}
impl From<rusqlite::Error> for Falha {
    fn from(e: rusqlite::Error) -> Self {
        tropeco(e)
    }
}
impl From<serde_json::Error> for Falha {
    fn from(e: serde_json::Error) -> Self {
        tropeco(e)
    }
}

pub enum Sai {
    Json(String),
    Bytes { tipo: String, cache: &'static str, b: Vec<u8> },
    Arquivo { c: PathBuf, tipo: &'static str },
    /** Vai saindo conforme chega. */
    Corre { tipo: &'static str, cabs: Vec<(&'static str, String)>, de: Box<dyn Read + Send>, n: Option<u64> },
    /** A rota já respondeu. */
    Feito,
}
pub fn json(v: &impl serde::Serialize) -> R<Sai> {
    Ok(Sai::Json(serde_json::to_string(v)?))
}

pub struct Pedido {
    pub q: Option<Request>,
    pub metodo: Method,
    pub caminho: String,
    pub params: Vec<(String, String)>,
}

pub fn decodifica(s: &str, mais: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
                i += 2;
            }
            b'+' if mais => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/** Como encodeURIComponent. */
pub fn codifica(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Pedido {
    pub fn novo(q: Request) -> Self {
        let url = q.url().to_string();
        let (c, p) = url.split_once('?').unwrap_or((&url, ""));
        let params = p.split('&').filter(|x| !x.is_empty()).map(|x| x.split_once('=').unwrap_or((x, ""))).map(|(a, b)| (decodifica(a, true), decodifica(b, true))).collect();
        Pedido { metodo: q.method().clone(), caminho: c.to_string(), params, q: Some(q) }
    }
    pub fn param(&self, n: &str) -> &str {
        self.params.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str()).unwrap_or("")
    }
    pub fn cab(&self, n: &str) -> Option<&str> {
        self.q.as_ref()?.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(n)).map(|h| h.value.as_str())
    }
    pub fn e(&self, m: Method) -> bool {
        self.metodo == m
    }
    pub fn entrada(&mut self) -> &mut dyn Read {
        self.q.as_mut().unwrap().as_reader()
    }
    pub fn corpo<T: serde::de::DeserializeOwned>(&mut self, max: u64) -> R<T> {
        let mut b = Vec::new();
        self.entrada().take(max + 1).read_to_end(&mut b)?;
        if b.len() as u64 > max {
            return falha(413, "too large");
        }
        serde_json::from_slice(if b.is_empty() { b"{}" } else { &b }).or_else(|_| falha(400, "this is not JSON"))
    }

    pub fn responder(mut self, r: R<Sai>) -> std::io::Result<()> {
        let Some(q) = self.q.take() else { return Ok(()) };
        match r {
            Ok(Sai::Feito) => Ok(()),
            Ok(Sai::Json(s)) => q.respond(inteiro(200, "application/json; charset=utf-8", "no-store", s.into_bytes())),
            Ok(Sai::Bytes { tipo, cache, b }) => q.respond(inteiro(200, &tipo, cache, b)),
            Ok(Sai::Arquivo { c, tipo }) => mandar(q, &c, tipo),
            Ok(Sai::Corre { tipo, cabs, de, n }) => {
                let mut hs = vec![cab("content-type", tipo), cab("cache-control", "no-store")];
                hs.extend(cabs.iter().map(|(k, v)| cab(k, v)));
                q.respond(Response::new(StatusCode(200), hs, de, n.map(|n| n as usize), None).with_chunked_threshold(usize::MAX))
            }
            Err(Falha(s, m)) => q.respond(inteiro(s, "application/json; charset=utf-8", "no-store", serde_json::json!({ "erro": m }).to_string().into_bytes())),
        }
    }
}

pub fn cab(n: &str, v: &str) -> Header {
    Header::from_bytes(n, v).unwrap_or_else(|_| Header::from_bytes("x-folio", "?").unwrap())
}
fn inteiro(status: u16, tipo: &str, cache: &str, b: Vec<u8>) -> Response<std::io::Cursor<Vec<u8>>> {
    let n = b.len();
    Response::new(StatusCode(status), vec![cab("content-type", tipo), cab("cache-control", cache)], std::io::Cursor::new(b), Some(n), None).with_chunked_threshold(usize::MAX)
}

pub fn tipo_de(c: &std::path::Path) -> &'static str {
    match c.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" | "tsv" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/** Um arquivo, inteiro ou um pedaço. */
fn mandar(q: Request, c: &std::path::Path, tipo: &str) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(c)?;
    let m = f.metadata()?;
    let n = m.len();
    let quando = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
    let etag = format!("\"{n:x}-{quando:x}\"");
    let pega = |k: &str| q.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(k)).map(|h| h.value.as_str().to_string());
    let mut hs = vec![cab("content-type", tipo), cab("cache-control", "no-cache"), cab("etag", &etag), cab("accept-ranges", "bytes")];
    if pega("if-none-match").as_deref() == Some(&etag) {
        return q.respond(Response::new(StatusCode(304), hs, std::io::empty(), Some(0), None));
    }
    let (mut de, mut ate, mut status) = (0, n.saturating_sub(1), 200);
    if let Some((a, b)) = pega("range").as_deref().and_then(|v| v.strip_prefix("bytes=")).and_then(|v| v.split_once('-')).map(|(a, b)| (a.parse::<u64>().ok(), b.parse::<u64>().ok())) {
        if a.is_some() || b.is_some() {
            de = a.unwrap_or_else(|| n.saturating_sub(b.unwrap()));
            ate = if a.is_some() { b.unwrap_or(ate).min(ate) } else { ate };
            if de > ate || n == 0 {
                return q.respond(Response::new(StatusCode(416), vec![cab("content-range", &format!("bytes */{n}"))], std::io::empty(), Some(0), None));
            }
            hs.push(cab("content-range", &format!("bytes {de}-{ate}/{n}")));
            status = 206;
        }
    }
    f.seek(SeekFrom::Start(de))?;
    let k = if n == 0 { 0 } else { ate - de + 1 };
    q.respond(Response::new(StatusCode(status), hs, f.take(k), Some(k as usize), None).with_chunked_threshold(usize::MAX))
}

/** Uma resposta que se escreve aos poucos, e chega na hora (a conversa com a IA). */
pub struct Aos(Box<dyn Write + Send>);
impl Aos {
    pub fn abrir(q: Request, tipo: &str) -> std::io::Result<Self> {
        let mut w = q.into_writer();
        write!(w, "HTTP/1.1 200 OK\r\ncontent-type: {tipo}\r\ncache-control: no-store\r\nconnection: close\r\ntransfer-encoding: chunked\r\n\r\n")?;
        w.flush()?;
        Ok(Aos(w))
    }
    pub fn diz(&mut self, v: &Value) -> std::io::Result<()> {
        let s = format!("data: {v}\n\n");
        write!(self.0, "{:x}\r\n{s}\r\n", s.len())?;
        self.0.flush()
    }
    pub fn fim(mut self) -> std::io::Result<()> {
        write!(self.0, "0\r\n\r\n")?;
        self.0.flush()
    }
}

// ------------------------------------------------------------------ para fora
/** Uma consulta que não deu certo; espera: quantos segundos o outro lado pediu de pausa. */
#[derive(Debug, Clone)]
pub struct Fora {
    pub msg: String,
    pub espera: u64,
}
pub fn fora(msg: impl std::fmt::Display) -> Fora {
    Fora { msg: msg.to_string(), espera: 0 }
}
pub fn pausa(s: u64, quem: &str) -> Fora {
    Fora { msg: format!("{quem} pediu {s} s de pausa"), espera: s }
}

pub fn agente() -> &'static ureq::Agent {
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    A.get_or_init(|| ureq::AgentBuilder::new().user_agent("FolioLeitor/1.0").timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(60)).max_idle_connections_per_host(6).build())
}
/** A resposta, seja qual for o número; Err só se não houve resposta. */
pub fn chamar(r: Result<ureq::Response, ureq::Error>) -> Result<ureq::Response, Fora> {
    match r {
        Ok(r) | Err(ureq::Error::Status(_, r)) => Ok(r),
        Err(e) => Err(fora(e)),
    }
}
/** (Numa versão de testes, FOLIO_FORA põe um intermediário no caminho.) */
pub fn para(url: &str) -> String {
    let por = if cfg!(debug_assertions) { std::env::var("FOLIO_FORA").unwrap_or_default() } else { String::new() };
    format!("{por}{url}")
}
pub fn pegar(url: &str, segundos: u64) -> Result<ureq::Response, Fora> {
    chamar(agente().get(&para(url)).timeout(Duration::from_secs(segundos)).call())
}
pub fn bytes(r: ureq::Response, max: u64) -> Result<Vec<u8>, Fora> {
    let mut b = Vec::new();
    r.into_reader().take(max + 1).read_to_end(&mut b).map_err(fora)?;
    if b.len() as u64 > max { Err(fora("too large")) } else { Ok(b) }
}
pub fn em_json(r: ureq::Response) -> Result<Value, Fora> {
    serde_json::from_slice(&bytes(r, 80_000_000)?).map_err(fora)
}
pub fn agora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}
