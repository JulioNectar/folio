// The other libraries of the catalogue (catalogue.js: Standard Ebooks, the Internet Archive, Wikisource, Perseus …), as books for
// the shelves of the library room (biblioteca.js). Project Gutenberg's come from our own server, with their covers
// (servidor/gratuitos.mjs), so its list here isn't used.
import * as C from './catalogue.js';

const POR_ACERVO = 60; // of each, for what was looked for
const NA_PAREDE = 160;
const ANTIGOS = 1930; // the Archive holds what anybody uploads: only what is old enough to be everybody's
// whose books stand on the wall before anything is looked for, by the language chosen ('' is every one)
const PAREDE = { '': ['standard'], en: ['standard'], de: ['idealism'], grc: ['perseus', 'greeklibrary', 'eulogikon'], la: ['perseus'] };

export const nomeDe = (chave) => (C.LIBRARIES.find((l) => l.key === chave) || {}).name || chave;

/** A row of the catalogue as a book of the room: { id, titulo, autor, lingua, row }. */
const livro = (row) => ({ id: C.sourceOf(row), titulo: row.title, autor: row.author || '', lingua: row.lang || '', row });
const tema = (chave, total, rows, de) => ({ chave, nome: nomeDe(de), total, livros: rows.map(livro) });

/** What the lists that came with Folio have for these words, a section for each library; nothing of it leaves the device. */
export async function nasListas(q, lingua) {
  const { groups = [] } = await C.search({ words: q, lib: null, lang: lingua || null, many: POR_ACERVO });
  return groups.filter((g) => g.lib !== 'gutenberg' && g.rows.length).map((g) => tema('achados', g.total, g.rows, g.lib));
}

/** The same from those that are asked over the net: one promise each, of a section or null. */
export const pelaRede = (q, lingua, signal) =>
  [['wikisource', C.searchWiki, 24], ['archive', C.searchArchive, 50]].map(([lib, busca, many]) =>
    busca({ words: q, lang: lingua || null, from: 0, many, until: ANTIGOS, signal })
      .then((r) => (r.rows.length ? tema('achados', r.total, r.rows, lib) : null))
      .catch((e) => (e.name !== 'AbortError' && console.warn(lib, e.message), null)),
  );

/** Sections for the wall in this language. */
export async function naParede(lingua) {
  const vem = await Promise.allSettled((PAREDE[lingua] || []).map((lib) => C.search({ words: '', lib, lang: lingua || null, from: 0, many: NA_PAREDE }).then((r) => (r.rows && r.rows.length ? tema(lib, r.total, r.rows, lib) : null))));
  return vem.map((v) => v.value).filter(Boolean);
}

export const arquivoDe = (b, op) => C.fetchRow(b.row, op);
/** Can it be opened here and now? (A scan is a PDF, and large: that one is taken.) */
export const folheavel = (b) => !b.row || b.row.lib !== 'archive';
