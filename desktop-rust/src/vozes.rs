// As vozes não vêm no programa: cada uma é baixada na primeira vez que lê, conferida e guardada em <pasta do acervo>/vozes.
use crate::http::{falha, fora, pegar, Fora, R};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

// (um commit fixo: o que se baixa é sempre o que foi conferido)
const ORIGEM: &str = "https://raw.githubusercontent.com/JulioNectar/folio/b87f0d261f9830d425235491ff54cd7bd1e9a288/";
struct Voz { rel: &'static str, lingua: &'static str, bytes: u64, sha: &'static str }
const ARQUIVOS: [Voz; 3] = [
    Voz { rel: "voz/assets/model.onnx", lingua: "pt", bytes: 21370200, sha: "0ac1ffc83e508973513182ed79d4626556e35bcffcccd99ee066dde6d2c77e5b" },
    Voz { rel: "voz/en/model.onnx", lingua: "en", bytes: 21386372, sha: "fe6d918791a15b82e37465981d7f27a070e46b46635e5a3482fc8dff87a1ae46" },
    Voz { rel: "voz/en/pronunciation.gz", lingua: "en", bytes: 2282226, sha: "70415045aa777dfe80d9f5c71fa0e751d429e2e5e60b2d626668c0dffbf0bf89" },
];

#[derive(Clone)]
enum Vai { Vindo(u64), Pronto, Falhou }
struct Baixa { como: Mutex<Vai>, muda: Condvar }
impl Baixa {
    fn diz(&self, v: Vai) { *self.como.lock().unwrap_or_else(|e| e.into_inner()) = v; self.muda.notify_all(); }
    /** Espera haver mais do que `n` bytes, ou o fim. */
    fn depois(&self, n: u64) -> Vai {
        let g = self.muda.wait_while(self.como.lock().unwrap_or_else(|e| e.into_inner()), |v| matches!(v, Vai::Vindo(k) if *k <= n)).unwrap();
        g.clone()
    }
}

pub struct Vozes { pasta: PathBuf, vindo: Arc<Mutex<HashMap<&'static str, Arc<Baixa>>>> }
pub enum Achada { Aqui(PathBuf), Vindo { de: Box<dyn Read + Send>, n: u64, total: u64 } }

/** Lê o arquivo enquanto ele ainda está chegando. O último pedaço só sai depois de conferido. */
struct Seguindo { f: File, lido: u64, b: Arc<Baixa>, certo: bool }
impl Read for Seguindo {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let pode = if self.certo { buf.len() } else {
            match self.b.depois(self.lido) {
                Vai::Falhou => return Err(std::io::Error::other("the download stopped")),
                Vai::Pronto => { self.certo = true; buf.len() }
                Vai::Vindo(k) => buf.len().min((k - self.lido) as usize),
            }
        };
        let n = self.f.read(&mut buf[..pode])?;
        self.lido += n as u64;
        Ok(n)
    }
}

impl Vozes {
    pub fn novo(pasta: &Path) -> Self { Vozes { pasta: pasta.join("vozes"), vindo: Default::default() } }

    pub fn pedir(&self, rel: &str) -> Option<R<Achada>> {
        let v = ARQUIVOS.iter().find(|v| v.rel == rel)?;
        Some(self.achar(v))
    }
    fn achar(&self, v: &'static Voz) -> R<Achada> {
        let c = self.pasta.join(format!("{}.bin", &v.sha[..16]));
        let parte = c.with_extension("bin.parte");
        let mut vindo = self.vindo.lock().unwrap_or_else(|e| e.into_inner());
        if c.exists() { return Ok(Achada::Aqui(c)); }
        let b = if let Some(b) = vindo.get(v.rel) { b.clone() } else {
            std::fs::create_dir_all(&self.pasta)?;
            let url = std::env::var("FOLIO_VOZES").unwrap_or(ORIGEM.into()) + v.rel;
            let r = pegar(&url, 1800).and_then(|r| if r.status() == 200 { Ok(r) } else { Err(fora(format!("{}: {}", v.rel, r.status()))) });
            let r = match r { Ok(r) => r, Err(e) => { eprintln!("voz {}", e.msg); return falha(503, "the voice could not be downloaded"); } };
            let f = File::create(&parte)?;
            let b = Arc::new(Baixa { como: Mutex::new(Vai::Vindo(0)), muda: Condvar::new() });
            vindo.insert(v.rel, b.clone());
            let (todos, meu, c, p) = (self.vindo.clone(), b.clone(), c.clone(), parte.clone());
            std::thread::spawn(move || {
                let deu = receber(r, f, v, &meu);
                let mut t = todos.lock().unwrap_or_else(|e| e.into_inner()); // (quem chega agora ou acha o arquivo pronto, ou ainda o .parte)
                let deu = deu.and_then(|_| crate::banco::trocar(&p, &c).map_err(fora));
                t.remove(v.rel);
                if let Err(e) = &deu { eprintln!("voz {}", e.msg); let _ = std::fs::remove_file(&p); }
                meu.diz(if deu.is_ok() { Vai::Pronto } else { Vai::Falhou });
            });
            b
        };
        let f = File::open(&parte)?;
        let total = ARQUIVOS.iter().filter(|x| x.lingua == v.lingua).map(|x| x.bytes).sum();
        Ok(Achada::Vindo { de: Box::new(Seguindo { f, lido: 0, b, certo: false }), n: v.bytes, total })
    }
}

fn receber(r: ureq::Response, mut f: File, v: &Voz, b: &Baixa) -> Result<(), Fora> {
    let (mut de, mut conta, mut n, mut buf) = (r.into_reader(), Sha256::new(), 0u64, vec![0u8; 65536]);
    loop {
        let k = de.read(&mut buf).map_err(fora)?;
        if k == 0 { break; }
        n += k as u64;
        if n > v.bytes { return Err(fora(format!("{}: too long", v.rel))); }
        conta.update(&buf[..k]);
        f.write_all(&buf[..k]).map_err(fora)?;
        b.diz(Vai::Vindo((n).min(v.bytes - 1)));
    }
    let sha: String = conta.finalize().iter().map(|x| format!("{x:02x}")).collect();
    if n != v.bytes || sha != v.sha { return Err(fora(format!("{}: not the file it should be", v.rel))); }
    Ok(())
}
