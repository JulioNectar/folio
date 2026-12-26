// Livros gratuitos do Projeto Gutenberg. O índice oficial (feito para programas, um arquivo de uns 6 MB) fica guardado aqui
// e é renovado uma vez por semana: as buscas acontecem neste computador. De lá só vem o livro que a pessoa tocar.
import { existsSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { gunzipSync } from 'node:zlib';

const ORIGEM = process.env.GUTENBERG || 'https://www.gutenberg.org';
const ARQUIVO = process.env.ARQUIVO || 'https://archive.org';
const CAB = { 'user-agent': 'FolioLeitor/1.0' };
const SEMANA = 7 * 86400e3;
const MAIOR = 150e6;
const MUITOS = 120; // livros por resposta
const POR_TEMA = 200; // e por tema, na parede da biblioteca (o resto se acha pela busca)
const POUCOS = 8; // um tema com menos do que isso vai para "outros"

// (sem acentos; e a grafia de antes de 1911 vale pela de hoje: Posthumas, Braz, Polycarpo, Cannaviaes)
export const dobra = (s) =>
  s
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim()
    .replace(/ph/g, 'f')
    .replace(/([tr])h/g, '$1')
    .replace(/y/g, 'i')
    .replace(/([bcdfglmnpt])\1/g, '$1')
    .replace(/z(?= |$)/g, 's')
    .replace(/aes(?= |$)/g, 'ais');

/** As linhas de um CSV (com aspas e quebras dentro delas). */
export function* linhas(s) {
  let campos = [];
  let i = 0;
  while (i < s.length) {
    let v;
    if (s[i] === '"') {
      let f = i + 1;
      while ((f = s.indexOf('"', f)) >= 0 && s[f + 1] === '"') f += 2;
      if (f < 0) f = s.length;
      v = s.slice(i + 1, f).replace(/""/g, '"');
      i = f + 1;
    } else {
      let f = i;
      while (f < s.length && s[f] !== ',' && s[f] !== '\n') f++;
      v = s.slice(i, f).replace(/\r$/, '');
      i = f;
    }
    if (s[i] === '\r') i++;
    campos.push(v);
    if (s[i] !== ',') {
      yield campos;
      campos = [];
    }
    i++;
  }
  if (campos.length) yield campos;
}

/** "Assis, Machado de, 1839-1908" → "Machado de Assis"; quem só traduziu ou ilustrou fica de fora se houver quem escreveu. */
export function autores(s) {
  const todos = s.split(/;\s*/).filter(Boolean);
  const quem = todos.filter((a) => !/\[[^\]]+\]\s*$/.test(a));
  return (quem.length ? quem : todos)
    .slice(0, 3)
    .map((a) => {
      const p = a.replace(/\s*\[[^\]]+\]\s*$/, '').replace(/\s*\([^)]*\)/g, '').split(/,\s*/).filter((x) => !/^\W*(?:(?:active|approximately|\d|BCE?|CE|-)[\s\S]*)$/.test(x));
      if (p.length < 2) return p[0] || '';
      const nome = p[1].endsWith(p[0]) ? p[1] : `${p[1]} ${p[0]}`; // ("Almeida Garrett, João … de Almeida Garrett")
      return /^(Jr|Sr|[IVX]+)\b/.test(p[2] || '') ? `${nome}, ${p[2]}` : nome;
    })
    .filter(Boolean)
    .join(', ');
}

// O tema de um livro sai das prateleiras do próprio Gutenberg: o primeiro que servir, do mais particular ao mais geral.
const TEMAS = [
  ['criancas', /Children|Infantil/],
  ['teatro', /Plays|PT Teatro/],
  ['poesia', /Poetry|PT Poesia/],
  ['crime', /Crime, Thrillers/],
  ['ficcao', /Science-Fiction/],
  ['lendas', /Mythology/],
  ['contos', /Short Stories|PT Contos/],
  ['aventura', /Category: Adventure/],
  ['viagens', /Travel Writing|Navega/],
  ['romances', /Novels|Romance/],
  ['vidas', /Biograph|PT Biografia/],
  ['humor', /Humour/],
  ['ideias', /Philosophy|Religion|Psychology/],
  ['historia', /History|PT Hist|Archaeology/],
  ['ensaios', /Essays|Politics|Sociology|Economics|Law|Journal|PT Pol|PT Peri/],
  ['artes', /Category: (Art|Music|Architecture)|PT Arte/],
  ['ciencia', /Science|Engineering|Nature|Medicine|Environmental|PT Ci/],
  ['fazer', /How To|Cooking|Sports|Teaching|Encyclopedias|Language/],
];
const temaDe = (s) => (TEMAS.find(([, r]) => r.test(s)) || ['outros'])[0];
/** A ordem em que os temas estão na parede. */
const PAREDE = ['nomes', 'romances', 'contos', 'poesia', 'aventura', 'crime', 'ficcao', 'criancas', 'teatro', 'lendas', 'humor', 'viagens', 'vidas', 'historia', 'ideias', 'ensaios', 'artes', 'ciencia', 'fazer', 'outros'];
// Quem abre a parede: os nomes que quase todo mundo procura.
const NOMES = {
  pt: ['Machado de Assis', 'Queirós Eça', 'Camões Luís', 'Alencar José', 'Castelo Branco Camilo', 'Barreto Lima', 'Dinis Júlio', 'Pessoa Fernando', 'Garrett Almeida', 'Herculano Alexandre', 'Quental Antero', 'Verde Cesário', 'Azevedo Aluísio', 'Espanca Florbela', 'Dias Gonçalves'],
  en: ['Austen Jane', 'Doyle Arthur Conan', 'Shelley Mary', 'Dickens Charles', 'Poe Edgar', 'Carroll Lewis', 'Wells H G', 'Twain Mark', 'Stoker Bram', 'Wilde Oscar', 'Brontë Charlotte', 'Brontë Emily', 'Melville Herman', 'Stevenson Robert Louis', 'Shakespeare William', 'Verne Jules', 'Dostoyevsky Fyodor', 'Tolstoy Leo', 'Homer', 'Swift Jonathan', 'Defoe Daniel', 'Kipling Rudyard', 'Conrad Joseph', 'Dumas Alexandre', 'Hugo Victor', 'Eliot George'],
};

const mostra = ({ id, titulo, autor, lingua }) => ({ id, titulo, autor, lingua });

/** A parede da biblioteca: os livros de um idioma, por tema, cada um numa só estante (os mais antigos do Gutenberg primeiro: são os mais conhecidos). */
export function estante(indice, lingua) {
  const seus = [];
  const visto = new Set();
  for (const b of indice) {
    if (lingua && !b.lingua.split(/;\s*/).includes(lingua)) continue;
    const k = `${b.t}|${b.a}`; // (a mesma obra em várias edições)
    if (visto.has(k)) continue;
    visto.add(k);
    seus.push(b);
  }
  seus.sort((x, y) => x.id - y.id);
  const temas = new Map(PAREDE.map((k) => [k, []]));
  const usado = new Set();
  // alguns de cada nome, um de cada vez
  const filas = (NOMES[lingua] || [...NOMES.pt.slice(0, 6), ...NOMES.en.slice(0, 14)]).map((n) => {
    const ps = dobra(n).split(' ');
    return seus.filter((b) => ps.every((p) => b.a.includes(` ${p}`))).slice(0, 8);
  });
  for (let i = 0; i < 8; i++)
    for (const f of filas)
      if (f[i] && !usado.has(f[i].id) && temas.get('nomes').length < 90) {
        usado.add(f[i].id);
        temas.get('nomes').push(f[i]);
      }
  for (const b of seus) if (!usado.has(b.id)) temas.get(b.tema).push(b);
  for (const [k, l] of temas)
    if (k !== 'outros' && l.length && l.length < POUCOS) {
      temas.get('outros').push(...l);
      l.length = 0;
    }
  return { total: seus.length, temas: [...temas].filter(([, l]) => l.length).map(([chave, l]) => ({ chave, total: l.length, livros: l.slice(0, POR_TEMA).map(mostra) })) };
}

export function lerIndice(csv) {
  const out = [];
  let cab = null;
  for (const c of linhas(csv)) {
    if (!cab) {
      cab = Object.fromEntries(c.map((n, i) => [n.replace(/^\ufeff/, ''), i]));
      continue;
    }
    if (c[cab.Type] !== 'Text' || !/^\d+$/.test(c[0])) continue;
    const titulo = c[cab.Title].replace(/\s*\r?\n\s*/g, ': ').replace(/::+/g, ':').trim();
    const autor = autores(c[cab.Authors] || '');
    out.push({ id: +c[0], titulo, autor, lingua: c[cab.Language], tema: temaDe(c[cab.Bookshelves] || ''), t: ` ${dobra(titulo)}`, a: ` ${dobra(`${autor} ${c[cab.Authors]}`)}` });
  }
  return out;
}

/** Os que têm todas as palavras: primeiro os de título igual, depois os que começam por elas, depois pelo autor. */
export function procurar(indice, q, lingua) {
  const d = dobra(q);
  const ps = d.split(' ').filter(Boolean);
  if (!ps.length) return { total: 0, livros: [] };
  const achados = [];
  for (const b of indice) {
    if (lingua && !b.lingua.split(/;\s*/).includes(lingua)) continue;
    if (!ps.every((p) => b.t.includes(` ${p}`) || b.a.includes(` ${p}`))) continue;
    const n = b.t === ` ${d}` ? 0 : b.t.startsWith(` ${d}`) ? 1 : ps.every((p) => b.a.includes(` ${p}`)) ? 2 : 3;
    achados.push([n, b]);
  }
  achados.sort((x, y) => x[0] - y[0] || (x[0] === 2 ? x[1].t.localeCompare(y[1].t) : x[1].id - y[1].id));
  return { total: achados.length, livros: achados.slice(0, MUITOS).map(([, b]) => mostra(b)) };
}

const CAPA_MAIOR = 12e6;
const VEZES = 4; // capas pedidas ao mesmo tempo

/**
 * As capas, guardadas aqui conforme alguém passa por elas: a pequena (200 px, para a parede) e a grande (para o livro na mão; só
 * tem quem tem capa de verdade: as outras o Gutenberg desenha por computador).
 */
function capas(pasta) {
  const lugar = join(pasta, 'capas-gutenberg');
  const vindo = new Map();
  let livres = VEZES;
  const fila = [];
  const vez = async (f) => {
    if (livres) livres--;
    else await new Promise((ok) => fila.push(ok));
    try {
      return await f();
    } finally {
      const outro = fila.shift();
      outro ? outro() : livres++;
    }
  };
  const pega = async (caminho, op = {}) => {
    const r = await fetch(`${ORIGEM}/cache/epub/${caminho}`, { ...op, headers: { ...CAB, ...op.headers }, signal: AbortSignal.timeout(25e3) });
    if (r.ok && !(+r.headers.get('content-length') > CAPA_MAIOR)) return r;
    await r.body?.cancel();
    if (r.status === 404 || r.ok) return null;
    throw new Error(`o Gutenberg respondeu ${r.status}`);
  };
  const imagem = async (r) => {
    const b = r && /^image\/(jpeg|png)/.test(r.headers.get('content-type') || '') ? Buffer.from(await r.arrayBuffer()) : null;
    return b && b.length <= CAPA_MAIOR ? b : Buffer.alloc(0); // (vazia: não tem; não se pergunta de novo)
  };
  // (a digitalização no Internet Archive: a miniatura da primeira página)
  const doArquivo = async (id) => {
    const r = await fetch(`${ARQUIVO}/services/img/${encodeURIComponent(id)}`, { headers: CAB, signal: AbortSignal.timeout(20e3) });
    if (r.ok && !/notfound/.test(r.url) && !(+r.headers.get('content-length') > CAPA_MAIOR)) return imagem(r);
    await r.body?.cancel();
    if (r.ok || r.status === 404) return Buffer.alloc(0);
    throw new Error(`o Internet Archive respondeu ${r.status}`);
  };
  const buscar = async (id, grande) => {
    if (typeof id === 'string') return doArquivo(id);
    if (!grande) return imagem(await pega(`${id}/pg${id}.cover.medium.jpg`));
    // (o começo da página do livro diz qual das imagens é a capa)
    const r = await pega(`${id}/pg${id}-images.html`, { headers: { range: 'bytes=0-12000' } });
    if (!r) return Buffer.alloc(0);
    let s = '';
    for await (const c of r.body) if ((s += Buffer.from(c).toString('latin1')).length > 12000) break;
    const m = (s.match(/<link\b[^>]*>/g) || []).find((l) => /x-cover/.test(l));
    const src = m && /href="(images\/[\w.-]+\.(?:jpe?g|png))"/i.exec(m);
    return src ? imagem(await pega(`${id}/${src[1]}`)) : Buffer.alloc(0);
  };
  return async (id, grande) => {
    const arq = join(lugar, typeof id === 'string' ? `a-${id}.img` : `${id}${grande ? 'g' : ''}.img`);
    if (existsSync(arq)) return readFileSync(arq);
    if (!vindo.has(arq))
      vindo.set(
        arq,
        vez(() => buscar(id, grande))
          .then((b) => {
            mkdirSync(lugar, { recursive: true });
            writeFileSync(`${arq}.novo`, b);
            renameSync(`${arq}.novo`, arq);
            return b;
          })
          .finally(() => vindo.delete(arq)),
      );
    return vindo.get(arq);
  };
}

export function rotasGratuitas(pasta) {
  const capa = capas(pasta);
  const guardado = join(pasta, 'gutenberg.csv.gz');
  let indice = null;
  let paredes = new Map(); // idioma → o que estante() deu
  let vindo = null;
  let tentado = 0;

  async function baixar() {
    const r = await fetch(`${ORIGEM}/cache/epub/feeds/pg_catalog.csv.gz`, { headers: CAB, signal: AbortSignal.timeout(90e3) });
    if (!r.ok) throw new Error(`o Gutenberg respondeu ${r.status}`);
    const b = Buffer.from(await r.arrayBuffer());
    const novo = lerIndice(gunzipSync(b).toString('utf8'));
    if (!novo.length) throw new Error('o índice do Gutenberg veio vazio');
    writeFileSync(`${guardado}.novo`, b);
    renameSync(`${guardado}.novo`, guardado);
    indice = novo;
    paredes = new Map();
  }
  async function pronto(falha) {
    const tem = existsSync(guardado);
    if (!indice && tem) {
      try {
        indice = lerIndice(gunzipSync(readFileSync(guardado)).toString('utf8'));
      } catch {
        indice = null; // (estragado: baixa-se de novo)
      }
    }
    const velho = !indice || !tem || Date.now() - statSync(guardado).mtimeMs > SEMANA;
    if (velho && !vindo && (!indice || Date.now() - tentado > 3600e3)) {
      tentado = Date.now();
      vindo = baixar().finally(() => (vindo = null));
      vindo.catch((e) => console.error('gutenberg', e.message));
    }
    if (indice) return; // (o de antes serve enquanto vem o novo)
    try {
      await vindo;
    } catch {
      throw falha(502, 'Project Gutenberg did not answer');
    }
  }

  return async (req, res, url, { json, falha }) => {
    const p = url.pathname;
    if (!p.startsWith('/api/gratuitos')) return false;
    if (req.method !== 'GET') throw falha(405, 'this is read only');
    // (também para ler: assim um outro site não faz este computador baixar coisas)
    if (req.headers['x-folio'] !== '1') throw falha(403, 'only Folio may change the library');
    if (p === '/api/gratuitos') {
      await pronto(falha);
      json(res, procurar(indice, (url.searchParams.get('q') || '').slice(0, 200), (url.searchParams.get('lingua') || '').slice(0, 5)));
      return true;
    }
    if (p === '/api/gratuitos/estante') {
      await pronto(falha);
      const l = (url.searchParams.get('lingua') || '').slice(0, 5).replace(/[^a-z]/g, '');
      if (!paredes.has(l)) {
        if (paredes.size > 8) paredes.clear();
        paredes.set(l, estante(indice, l));
      }
      json(res, paredes.get(l));
      return true;
    }
    const c = /^\/api\/gratuitos\/capa\/(?:(\d{1,7})(\/grande)?|arquivo\/([\w-][\w.-]{0,119}))$/.exec(p);
    if (c) {
      let b;
      try {
        b = await capa(c[3] || +c[1], !!c[2]);
      } catch {
        throw falha(502, c[3] ? 'the Internet Archive did not answer' : 'Project Gutenberg did not answer');
      }
      if (!b.length) throw falha(404, 'it does not exist');
      res.writeHead(200, { 'content-type': b[0] === 0x89 ? 'image/png' : 'image/jpeg', 'content-length': b.length, 'cache-control': 'private, max-age=2592000' });
      res.end(b);
      return true;
    }
    const m = /^\/api\/gratuitos\/(\d{1,7})$/.exec(p);
    if (!m) throw falha(404, 'it does not exist');
    let r = null;
    for (const forma of ['epub3.images', 'epub.noimages']) {
      try {
        r = await fetch(`${ORIGEM}/ebooks/${m[1]}.${forma}`, { headers: CAB, signal: AbortSignal.timeout(120e3) });
      } catch {
        throw falha(502, 'Project Gutenberg did not answer');
      }
      if (r.ok && /epub/.test(r.headers.get('content-type') || '')) break;
      await r.body?.cancel();
      r = null;
    }
    if (!r) throw falha(404, 'this book has no version Folio can open');
    const n = +r.headers.get('content-length') || 0;
    if (n > MAIOR) {
      await r.body.cancel();
      throw falha(413, 'too large');
    }
    res.writeHead(200, { 'content-type': 'application/epub+zip', 'cache-control': 'no-store', ...(n && { 'content-length': n }) });
    await pipeline(Readable.fromWeb(r.body), res);
    return true;
  };
}
