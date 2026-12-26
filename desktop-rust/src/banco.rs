// O acervo em disco: um SQLite com os livros, as marcações, as notas, os mapas e as conversas, e ao lado dele os arquivos (PDF,
// capa e, nos livros feitos aqui, o texto ou EPUB de origem). É o mesmo de servidor/banco.mjs, e um abre o que o outro deixou.
//
// Cada coisa que o leitor guarda é um registro { tipo, chave, livro, dados }. Toda mudança ganha um número (`seq`), e um
// aparelho pede só o que veio depois do último número que viu. Entre duas versões vale a mais nova; mas quem já tinha
// visto a versão guardada sempre pode trocá-la, mesmo com o relógio atrasado.
use crate::http::{agora, falha, R};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, value::RawValue, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const TIPOS: [&str; 5] = ["livro", "marca", "nota", "mapa", "ajuste"];
const PARTES: [(&str, &str); 5] = [("pdf", ".pdf"), ("capa", ".jpg"), ("origem", ".origem"), ("linhas", ".linhas.json"), ("texto", ".texto.json")];
const ESQUEMA: &str = include_str!("esquema.sql");
const POR: &str = "INSERT INTO registros (tipo, chave, livro, dados, em, apagado, aparelho, seq) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
  ON CONFLICT (tipo, chave) DO UPDATE SET livro = excluded.livro, dados = excluded.dados, em = excluded.em,
  apagado = excluded.apagado, aparelho = excluded.aparelho, seq = excluded.seq";

pub struct Banco {
    db: Mutex<Connection>,
    arquivos: PathBuf,
    lixeira: PathBuf,
}

#[derive(Serialize)]
pub struct Registro {
    tipo: String,
    chave: String,
    livro: Option<String>,
    em: i64,
    apagado: bool,
    dados: Option<Box<RawValue>>,
    #[serde(skip)]
    seq: i64,
    #[serde(skip)]
    aparelho: Option<String>,
}
#[derive(Deserialize)]
struct Item {
    tipo: String,
    chave: String,
    #[serde(default)]
    livro: Value,
    #[serde(default)]
    em: Value,
    #[serde(default)]
    apagado: Value,
    #[serde(default)]
    dados: Option<Box<RawValue>>,
}
#[derive(Serialize)]
pub struct Mudancas {
    seq: i64,
    mais: bool,
    itens: Vec<Registro>,
}
#[derive(Serialize)]
pub struct Recebido {
    seq: i64,
    recusados: Vec<Registro>,
}

fn registro(r: &Row) -> rusqlite::Result<Registro> {
    let apagado: bool = r.get("apagado")?;
    let dados: Option<String> = r.get("dados")?;
    Ok(Registro {
        tipo: r.get("tipo")?,
        chave: r.get("chave")?,
        livro: r.get("livro")?,
        em: r.get("em")?,
        apagado,
        dados: if apagado { None } else { dados.and_then(|d| RawValue::from_string(d).ok()) },
        seq: r.get("seq")?,
        aparelho: r.get("aparelho")?,
    })
}
fn seq_de(db: &Connection) -> rusqlite::Result<i64> {
    db.prepare_cached("SELECT valor FROM conta WHERE nome = 'seq'")?.query_row([], |r| r.get(0))
}
#[allow(clippy::too_many_arguments)]
fn por(db: &Connection, tipo: &str, chave: &str, livro: Option<&str>, dados: Option<&str>, em: i64, aparelho: Option<&str>) -> rusqlite::Result<()> {
    let seq: i64 = db.prepare_cached("UPDATE conta SET valor = valor + 1 WHERE nome = 'seq' RETURNING valor")?.query_row([], |r| r.get(0))?;
    db.prepare_cached(POR)?.execute(params![tipo, chave, livro, dados, em, dados.is_none(), aparelho, seq])?;
    Ok(())
}
fn nome_seguro(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c } else { '_' }).collect()
}
fn verdade(v: &Value) -> bool {
    !matches!(v, Value::Null | Value::Bool(false)) && v.as_f64() != Some(0.0) && v.as_str() != Some("")
}

impl Banco {
    pub fn abrir(pasta: &Path) -> Result<Self, String> {
        let (arquivos, lixeira) = (pasta.join("arquivos"), pasta.join("lixeira"));
        for p in [&arquivos, &lixeira] {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
        let db = Connection::open(pasta.join("folio.db")).map_err(|e| e.to_string())?;
        db.execute_batch(ESQUEMA).map_err(|e| e.to_string())?;
        Ok(Banco { db: Mutex::new(db), arquivos, lixeira })
    }
    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn estado(&self) -> R<(i64, Value)> {
        let db = self.db();
        let mut s = db.prepare_cached("SELECT tipo, count(*) AS n FROM registros WHERE apagado = 0 GROUP BY tipo")?;
        let n = s.query_map([], |r| Ok((r.get::<_, String>(0)?, json!(r.get::<_, i64>(1)?))))?.collect::<Result<_, _>>()?;
        Ok((seq_de(&db)?, Value::Object(n)))
    }
    pub fn ler(&self, tipo: &str, chave: &str) -> R<Option<Box<RawValue>>> {
        Ok(self.db().prepare_cached("SELECT * FROM registros WHERE tipo = ? AND chave = ?")?.query_row([tipo, chave], registro).optional()?.and_then(|r| r.dados))
    }
    pub fn por(&self, tipo: &str, chave: &str, livro: &str, dados: &Value) -> R<()> {
        Ok(por(&self.db(), tipo, chave, Some(livro), Some(&dados.to_string()), agora(), None)?)
    }

    /** O que mudou depois de `desde`, menos o que este mesmo aparelho mandou. */
    pub fn mudancas(&self, desde: i64, aparelho: &str) -> R<Mudancas> {
        let db = self.db();
        let mut s = db.prepare_cached("SELECT * FROM registros WHERE seq > ? AND (aparelho IS NULL OR aparelho <> ?) ORDER BY seq LIMIT 2000")?;
        let itens = s.query_map(params![desde, aparelho], registro)?.collect::<Result<Vec<_>, _>>()?;
        let mais = itens.len() == 2000;
        Ok(Mudancas { seq: if mais { itens[1999].seq } else { seq_de(&db)? }, mais, itens })
    }

    /** Um aparelho manda o que mudou nele. visto: o último número que ele conhecia. → o que foi recusado, como está aqui. */
    pub fn receber(&self, itens: Vec<Box<RawValue>>, aparelho: &str, visto: i64) -> R<Recebido> {
        let mut db = self.db();
        let tr = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut recusados = Vec::new();
        let mut livros = Vec::new();
        for it in itens {
            let Ok(it) = serde_json::from_str::<Item>(it.get()) else {
                eprintln!("um item que não se entende");
                continue;
            };
            if !TIPOS.contains(&it.tipo.as_str()) || it.chave.encode_utf16().count() > 300 {
                continue;
            }
            let cur = tr.prepare_cached("SELECT * FROM registros WHERE tipo = ? AND chave = ?")?.query_row([&it.tipo, &it.chave], registro).optional()?;
            let em = (crate::texto::num(&it.em, f64::MIN, f64::MAX) as i64).min(agora() + 60_000);
            if let Some(cur) = cur.filter(|c| c.seq > visto && c.em > em && c.aparelho.as_deref() != Some(aparelho)) {
                recusados.push(cur);
                continue;
            }
            let apagado = verdade(&it.apagado);
            if it.tipo == "livro" && apagado {
                let seus = tr.prepare_cached("SELECT tipo, chave FROM registros WHERE livro = ? AND tipo <> 'livro' AND apagado = 0")?.query_map([&it.chave], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Vec<_>, _>>()?;
                for (t, c) in seus {
                    por(&tr, &t, &c, Some(&it.chave), None, em, Some(aparelho))?;
                }
                por(&tr, "livro", &it.chave, Some(&it.chave), None, em, Some(aparelho))?;
                tr.execute("DELETE FROM conversas WHERE livro = ?", [&it.chave])?;
                livros.push(it.chave);
            } else {
                let dados = if apagado { None } else { Some(it.dados.as_ref().map_or("null", |d| d.get())) };
                por(&tr, &it.tipo, &it.chave, it.livro.as_str(), dados, em, Some(aparelho))?;
            }
        }
        tr.commit()?;
        // (os arquivos vão para a lixeira, não somem)
        for id in livros {
            for (parte, fim) in PARTES {
                let Ok(de) = self.caminho(&id, parte) else { break };
                if !de.exists() {
                    continue;
                }
                let r = if parte == "texto" { std::fs::remove_file(&de) } else { std::fs::rename(&de, self.lixeira.join(format!("{}-{}{fim}", agora(), nome_seguro(&id)))) };
                if let Err(e) = r {
                    eprintln!("lixeira {}: {e}", de.display());
                }
            }
        }
        Ok(Recebido { seq: seq_de(&db)?, recusados })
    }

    pub fn caminho(&self, id: &str, parte: &str) -> R<PathBuf> {
        let certo = (1..=120).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.:~-".contains(&b));
        match PARTES.iter().find(|(p, _)| *p == parte) {
            Some((_, fim)) if certo => Ok(self.arquivos.join(nome_seguro(id) + fim)),
            _ => falha(400, "unknown file"),
        }
    }
    /** Grava um arquivo inteiro ou nada. n: o tamanho que ele disse ter. */
    pub fn guardar(&self, id: &str, parte: &str, entrada: &mut dyn Read, n: Option<u64>) -> R<u64> {
        static VEZ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let fim = self.caminho(id, parte)?;
        let meio = PathBuf::from(format!("{}.{}.{}.parte", fim.display(), std::process::id(), VEZ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let r = (|| {
            let mut f = std::fs::File::create(&meio)?;
            let k = std::io::copy(entrada, &mut f)?;
            if n.is_some_and(|n| n != k) {
                return Err(std::io::Error::other("the file came cut short"));
            }
            drop(f);
            trocar(&meio, &fim)?;
            Ok(k)
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&meio);
        }
        Ok(r?)
    }

    // ---------------------------------------------------------------- conversas
    pub fn conversas(&self, livro: &str) -> R<Value> {
        let db = self.db();
        let mut s = db.prepare_cached("SELECT c.*, (SELECT count(*) FROM mensagens m WHERE m.conversa = c.id) AS n FROM conversas c WHERE livro = ? ORDER BY em DESC LIMIT 100")?;
        let l = s.query_map([livro], |r| { let mut c = conversa(r)?; c["n"] = json!(r.get::<_, i64>("n")?); Ok(c) })?.collect::<Result<Vec<_>, _>>()?;
        Ok(Value::Array(l))
    }
    pub fn conversa(&self, id: &str) -> R<Option<Value>> {
        let db = self.db();
        let Some(mut c) = db.prepare_cached("SELECT * FROM conversas WHERE id = ?")?.query_row([id], conversa).optional()? else { return Ok(None) };
        let mut s = db.prepare_cached("SELECT quem, texto, em FROM mensagens WHERE conversa = ? ORDER BY id")?;
        c["mensagens"] = Value::Array(s.query_map([id], |r| Ok(json!({ "quem": r.get::<_, String>(0)?, "texto": r.get::<_, String>(1)?, "em": r.get::<_, Option<i64>>(2)? })))?.collect::<Result<_, _>>()?);
        Ok(Some(c))
    }
    pub fn abrir_conversa(&self, id: &str, livro: &str, titulo: &str, trecho: &str, pagina: i64) -> R<()> {
        let t = agora();
        self.db().execute("INSERT OR IGNORE INTO conversas VALUES (?, ?, ?, ?, ?, ?, ?)", params![id, livro, titulo, Some(trecho).filter(|t| !t.is_empty()), Some(pagina).filter(|p| *p != 0), t, t])?;
        Ok(())
    }
    pub fn dizer(&self, conversa: &str, quem: &str, texto: &str) -> R<()> {
        let (t, db) = (agora(), self.db());
        db.execute("INSERT INTO mensagens (conversa, quem, texto, em) VALUES (?, ?, ?, ?)", params![conversa, quem, texto, t])?;
        db.execute("UPDATE conversas SET em = ? WHERE id = ?", params![t, conversa])?;
        Ok(())
    }
    pub fn apagar_conversa(&self, id: &str) -> R<()> {
        self.db().execute("DELETE FROM conversas WHERE id = ?", [id])?;
        Ok(())
    }

    // ---------------------------------------------------------------- dicionário (o que já foi procurado)
    pub fn palavra(&self, p: &str) -> Option<Value> {
        let (d, em) = self.db().prepare_cached("SELECT dados, em FROM dicionario WHERE palavra = ?").ok()?.query_row([p], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).optional().ok()??;
        let mut v: Value = serde_json::from_str(&d).ok()?;
        v.as_object_mut()?.insert("em".into(), json!(em));
        Some(v)
    }
    pub fn guardar_palavra(&self, p: &str, dados: &Value) {
        if let Err(e) = self.db().execute("INSERT OR REPLACE INTO dicionario VALUES (?, ?, ?)", params![p, dados.to_string(), agora()]) {
            eprintln!("dicionario: {e}");
        }
    }
}

fn conversa(r: &Row) -> rusqlite::Result<Value> {
    let s = |k: &str| r.get::<_, Option<String>>(k);
    let n = |k: &str| r.get::<_, Option<i64>>(k);
    Ok(json!({ "id": s("id")?, "livro": s("livro")?, "titulo": s("titulo")?, "trecho": s("trecho")?, "pagina": n("pagina")?, "criada": n("criada")?, "em": n("em")? }))
}

/** (No Windows, trocar um arquivo que alguém está lendo pode falhar: espera-se um pouco.) */
pub fn trocar(de: &Path, para: &Path) -> std::io::Result<()> {
    let mut vez = 0;
    loop {
        match std::fs::rename(de, para) {
            Err(e) if vez < 12 && matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ResourceBusy) => std::thread::sleep(std::time::Duration::from_millis(250)),
            r => return r,
        }
        vez += 1;
    }
}
