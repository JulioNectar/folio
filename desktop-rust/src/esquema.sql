PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 4000;
CREATE TABLE IF NOT EXISTS registros (
  tipo TEXT NOT NULL, chave TEXT NOT NULL, livro TEXT, dados TEXT,
  em INTEGER NOT NULL, apagado INTEGER NOT NULL DEFAULT 0, aparelho TEXT, seq INTEGER NOT NULL,
  PRIMARY KEY (tipo, chave)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS registros_seq ON registros (seq);
CREATE INDEX IF NOT EXISTS registros_livro ON registros (livro, tipo);
CREATE TABLE IF NOT EXISTS conta (nome TEXT PRIMARY KEY, valor INTEGER NOT NULL);
INSERT OR IGNORE INTO conta VALUES ('seq', 0);
CREATE TABLE IF NOT EXISTS conversas (
  id TEXT PRIMARY KEY, livro TEXT NOT NULL, titulo TEXT, trecho TEXT, pagina INTEGER, criada INTEGER, em INTEGER
);
CREATE TABLE IF NOT EXISTS mensagens (
  id INTEGER PRIMARY KEY, conversa TEXT NOT NULL REFERENCES conversas (id) ON DELETE CASCADE,
  quem TEXT NOT NULL, texto TEXT NOT NULL, em INTEGER
);
CREATE INDEX IF NOT EXISTS mensagens_conversa ON mensagens (conversa, id);
CREATE TABLE IF NOT EXISTS dicionario (palavra TEXT PRIMARY KEY, dados TEXT, em INTEGER);
-- para olhar o acervo com qualquer programa de SQLite
CREATE VIEW IF NOT EXISTS livros AS
  SELECT chave AS id, json_extract(dados, '$.title') AS titulo, json_extract(dados, '$.author') AS autor,
         json_extract(dados, '$.pages') AS paginas, json_extract(dados, '$.shelfName') AS estante,
         datetime(em / 1000, 'unixepoch', 'localtime') AS mudou
  FROM registros WHERE tipo = 'livro' AND apagado = 0;
CREATE VIEW IF NOT EXISTS notas AS
  SELECT r.chave AS id, l.titulo AS livro, json_extract(r.dados, '$.page') AS pagina,
         json_extract(r.dados, '$.trecho') AS trecho, json_extract(r.dados, '$.texto') AS nota,
         datetime(r.em / 1000, 'unixepoch', 'localtime') AS mudou
  FROM registros r LEFT JOIN livros l ON l.id = r.livro WHERE r.tipo = 'nota' AND r.apagado = 0;
CREATE VIEW IF NOT EXISTS destaques AS
  SELECT l.titulo AS livro, json_extract(r.dados, '$.page') AS pagina, json_extract(s.value, '$.t') AS trecho
  FROM registros r JOIN json_each(r.dados, '$.strokes') s LEFT JOIN livros l ON l.id = r.livro
  WHERE r.tipo = 'marca' AND r.apagado = 0 AND json_extract(s.value, '$.t') IS NOT NULL;
PRAGMA foreign_keys = ON;
