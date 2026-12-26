// The library of free books: the way there and back, its search, and the card of the book in your hand. The room itself is
// js/biblioteca.js; Project Gutenberg's books come from servidor/gratuitos.mjs, the other libraries' from js/acervos.js.
import { LANG, tr } from './i18n.js';
import { pedir } from './acervo.js';
import { arquivoDe, folheavel, naParede, nasListas, nomeDe, pelaRede } from './acervos.js';
import { Biblioteca, TEMAS } from './biblioteca.js';
import { $, esc } from './ui-common.js';
import * as store from './store.js';

const CHAVE = 'folio.gratis';
const espera = (ms) => new Promise((r) => setTimeout(r, ms));
const calmo = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export class GratisUI {
  initGratis() {
    this.bib = { q: '', vindo: new Map(), paredes: new Map(), x: null, vez: 0 };
    $('add-free').addEventListener('click', () => (this.toggleAddMenu(false), this.openGratis()));
    $('bib-voltar').addEventListener('click', () => (this.app.biblioteca.mao ? this.devolver() : this.sairDaBiblioteca()));
    const q = $('f-free');
    let t = 0;
    $('bib-busca').addEventListener('submit', (e) => {
      e.preventDefault();
      clearTimeout(t);
      this.buscaGratis();
      q.blur();
    });
    q.addEventListener('input', () => {
      clearTimeout(t);
      t = setTimeout(() => this.buscaGratis(), q.value.trim() ? 380 : 0);
    });
    q.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') {
        if (q.value) {
          q.value = '';
          this.buscaGratis();
        } else q.blur();
      }
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        q.blur();
        this.app.biblioteca.passo(1, 0);
      }
    });
    $('bib-lingua').addEventListener('change', (e) => {
      localStorage.setItem(CHAVE, e.target.value);
      this.bib.x = null;
      this.buscaGratis(true);
      e.target.blur();
    });
    $('bib-temas').addEventListener('click', (e) => {
      const b = e.target.closest('[data-tema]');
      if (!b) return;
      const B = this.app.biblioteca;
      const tema = B.temas[+b.dataset.tema];
      B.irPara(tema.x + B.L / 2 - 2.6);
      b.blur();
    });
    $('bib-limpa').addEventListener('click', () => {
      q.value = '';
      this.buscaGratis();
      q.focus();
    });
    // (a wheel over the themes moves them sideways)
    $('bib-temas').addEventListener('wheel', (e) => ($('bib-temas').scrollLeft += e.deltaY || e.deltaX), { passive: true });
    $('leva').addEventListener('click', async () => {
      const { meta } = this.app.reader;
      $('leva').hidden = true;
      await this.app.ficar(meta);
      this.toast(tr('It is on your shelf now'), 2600);
    });
    $('bib-ficha').addEventListener('click', (e) => {
      const a = e.target.closest('[data-faz]')?.dataset.faz;
      if (a === 'traz') this.trazerGratis(this.app.biblioteca.mao);
      if (a === 'abre') this.abrirGratis(this.app.biblioteca.mao);
      if (a === 'folheia') this.folhearGratis(this.app.biblioteca.mao);
      if (a === 'volta') this.devolver();
    });
  }

  /** The reader opens or closes: a book from the library, only looked at, can still be taken; and it goes back there. */
  visitando(on) {
    const { reader, pending } = this.app;
    const v = !!(reader.meta && reader.meta.visita);
    $('leva').hidden = !(on && v);
    // (nothing written in it: straight back, without a look at the shelf)
    if (!on && v && !pending && !(reader.meta.bookmarks || []).length && !(reader.ink && [...reader.ink.marks.values()].some((l) => l.length)) && !reader.notas.length) $('bib-veu').classList.add('on');
  }

  /** … it is closed. volta: the library again, with it in your hand. */
  visitou(volta) {
    if (volta) this.openGratis(this.bib.volta);
    else $('bib-veu').classList.remove('on');
  }

  get naBiblioteca() {
    return !!(this.app.biblioteca && this.app.biblioteca.aberta);
  }

  /** The languages there are on the wall: '' is every one. */
  get linguaGratis() {
    return localStorage.getItem(CHAVE) ?? (/^pt/.test(LANG) || /^pt/.test(navigator.language) ? 'pt' : 'en');
  }

  // ---------------------------------------------------------------- the way there and back
  /** volta: { q, x, id }, where you were before you leafed through a book. */
  async openGratis(volta = null) {
    const { app } = this;
    if (this.naBiblioteca || app.reader.isOpen) return;
    this.closePanel();
    this.closePopovers();
    const B = (app.biblioteca ||= new Biblioteca(app));
    B.aberta = true;
    const n = ++this.bib.vez;
    const veu = $('bib-veu');
    veu.classList.add('on');
    app.canvas.classList.add('entra');
    app.canvas.style.cursor = 'default';
    const lista = this.paredeGratis(this.linguaGratis);
    lista.catch(() => {});
    await espera(calmo() ? 30 : 430);
    try {
      const temas = await lista;
      if (n !== this.bib.vez) return;
      this.body.dataset.mode = 'library';
      $('bib').hidden = false;
      $('bib-lingua').value = this.linguaGratis;
      $('bib-ficha').hidden = $('bib-aviso').hidden = true;
      $('f-free').value = this.bib.q = '';
      $('bib-busca').querySelector('.n').textContent = '';
      B.quandoMexe = () => this.segueBiblioteca();
      B.quandoAponta = (e) => this.nomeGratis(e);
      B.medir();
      await B.traz(temas, { x: this.bib.x });
      this.temasGratis();
      this.poeBiblioteca();
      B.chegada = calmo() ? 1 : 0;
      B.luz = 0;
      B.luzPara = 1;
      B.noAr = true;
      B.poe();
      app.draw(); // (what is slow about a first picture happens in the dark)
      if (volta) {
        if (volta.q) {
          $('f-free').value = volta.q;
          await this.buscaGratis();
          if (volta.x != null) B.x = B.prende(volta.x);
        }
        const e = B.livros.find((x) => x.meta.livro.id === volta.id);
        if (e) this.pegarGratis(e);
        B.poe();
      }
    } catch (e) {
      console.warn('library', e);
      this.toast(e.status ? e.message : tr('The Folio server is not answering'), 5000);
      this.fechaSala();
    }
    app.canvas.style.transition = 'none';
    app.canvas.classList.remove('entra');
    void app.canvas.offsetWidth;
    app.canvas.style.transition = '';
    veu.classList.remove('on');
    app.invalidate();
  }

  /** antes: what is still to be done in the dark. */
  async sairDaBiblioteca(antes = null) {
    const B = this.app.biblioteca;
    if (!B || !B.noAr) return;
    const n = ++this.bib.vez;
    $('bib-veu').classList.add('on');
    B.luzPara = 0;
    await espera(calmo() ? 30 : 420);
    if (n !== this.bib.vez) return;
    if (B.temas[0]?.chave !== 'achados') this.bib.x = B.x;
    this.fechaSala();
    this.app.resize();
    if (antes) await antes();
    $('bib-veu').classList.remove('on');
  }

  fechaSala() {
    const B = this.app.biblioteca;
    B.sair();
    delete this.body.dataset.mao;
    this.nomeGratis(null);
    $('bib').hidden = true;
    this.body.dataset.mode = 'shelf';
    this.app.invalidate();
  }

  // ---------------------------------------------------------------- what stands there
  async paredeGratis(lingua) {
    const P = this.bib.paredes;
    if (!P.has(lingua)) {
      const [d, fora] = await Promise.allSettled([pedir(`gratuitos/estante?${new URLSearchParams({ lingua })}`).then((r) => r.json()), naParede(lingua)]);
      const mais = fora.value || [];
      if (d.status === 'rejected' && !mais.length) throw d.reason;
      const temas = d.value ? d.value.temas : [];
      temas.splice(1, 0, ...mais); // (after the great names)
      if (d.status === 'rejected') return temas; // (asked again the next time)
      P.set(lingua, temas);
    }
    return P.get(lingua);
  }

  /** What you wrote, on the shelves; nothing written: the whole wall again. */
  async buscaGratis(mudou = false) {
    const B = this.app.biblioteca;
    const g = this.bib;
    const q = $('f-free').value.trim();
    if (!this.naBiblioteca || (!mudou && q === g.q && B.temas)) return;
    if (!g.q && q) g.x = B.x;
    g.q = q;
    const n = ++g.vez;
    const conta = $('bib-busca').querySelector('.n');
    const aviso = $('bib-aviso');
    const lingua = this.linguaGratis;
    if (B.mao) this.devolver();
    if (g.rede) g.rede.abort();
    let tarde = null; // (libraries that take their time)
    try {
      let temas;
      let total = '';
      let dito = '';
      if (!q) temas = await this.paredeGratis(lingua);
      else {
        const busca = async (l) => (await pedir(`gratuitos?${new URLSearchParams({ q, lingua: l })}`)).json();
        g.rede = new AbortController();
        const rede = pelaRede(q, lingua, g.rede.signal);
        const [gut, listas] = await Promise.allSettled([busca(lingua), nasListas(q, lingua)]);
        // (the others have a moment to answer; what comes later joins them)
        const vindos = new Map();
        rede.forEach((p, i) => p.then((t) => vindos.set(i, t)));
        await Promise.race([Promise.all(rede), espera(1100)]);
        let d = gut.value || { total: 0, livros: [] };
        let nome = 'Project Gutenberg';
        temas = [...(listas.value || []), ...[...vindos.values()].filter(Boolean)];
        if (vindos.size < rede.length) tarde = rede.filter((_, i) => !vindos.has(i));
        if (gut.status === 'rejected' && !temas.length && !tarde) throw gut.reason;
        if (lingua && !d.total && !temas.length && gut.value) {
          d = await busca('');
          if (d.total) nome = tr('In other languages');
        }
        if (d.total) temas.unshift({ chave: 'achados', nome, total: d.total, livros: d.livros });
        total = temas.reduce((s, t) => s + t.total, 0);
        if (!temas.length) {
          if (tarde) {
            temas = (await Promise.all(tarde)).filter(Boolean);
            tarde = null;
            total = temas.reduce((s, t) => s + t.total, 0);
          }
          if (!total) temas = [{ chave: 'achados', nome: '', total: 0, livros: [] }];
        }
        if (!total) dito = tr('Nothing found.');
        else if (temas.length === 1 && total > temas[0].livros.length) dito = tr('The first {0}: write more to narrow it down.', temas[0].livros.length);
      }
      if (n !== g.vez || !this.naBiblioteca) return;
      // the lamps go down for a moment, and the shelves are others
      B.luzPara = 0.12;
      await espera(calmo() ? 0 : 190);
      if (n !== g.vez || !this.naBiblioteca) return;
      conta.textContent = total === '' ? '' : total.toLocaleString(LANG);
      aviso.hidden = !!total || total === '';
      aviso.textContent = total === 0 ? dito : '';
      if (total && dito) this.toast(dito, 3200);
      this.nomeGratis(null);
      await B.traz(temas, { x: q ? 0 : g.x, entra: true });
      B.luzPara = 1;
      this.temasGratis();
      this.poeBiblioteca();
      if (tarde) this.juntaGratis(n, tarde, temas);
    } catch (e) {
      B.luzPara = 1;
      if (n === g.vez) this.toast(e.status ? e.message : tr('The Folio server is not answering'), 4000);
    }
    this.app.invalidate();
  }

  /** What came late goes on at the end of the shelves, once your hands are empty. */
  async juntaGratis(n, tarde, temas) {
    const B = this.app.biblioteca;
    const g = this.bib;
    const mais = (await Promise.all(tarde)).filter(Boolean);
    const aqui = () => n === g.vez && this.naBiblioteca && B.noAr;
    while (aqui() && (B.mao || g.ponto || g.vindo.size)) await espera(300);
    if (!mais.length || !aqui()) return;
    const todos = [...temas, ...mais];
    await B.traz(todos, { x: B.x });
    if (!aqui()) return;
    $('bib-busca').querySelector('.n').textContent = todos.reduce((s, t) => s + t.total, 0).toLocaleString(LANG);
    this.temasGratis();
    this.app.invalidate();
  }

  temasGratis() {
    const B = this.app.biblioteca;
    const T = B.temas;
    $('bib-temas').innerHTML = T.length > 1 ? T.map((t, i) => `<button type="button" data-tema="${i}">${esc(t.nome || TEMAS[t.chave] || t.chave)}</button>`).join('') : '';
    this.bib.tema = null;
    this.segueBiblioteca();
  }

  /** After the room moved: the theme you are at, and the name over the book. */
  segueBiblioteca() {
    const B = this.app.biblioteca;
    if (!B.temas) return;
    let k = 0;
    B.temas.forEach((t, i) => t.x <= B.x - B.L * 0.12 && (k = i));
    if (k !== this.bib.tema) {
      this.bib.tema = k;
      const box = $('bib-temas');
      box.querySelectorAll('button').forEach((b, i) => {
        b.setAttribute('aria-current', String(i === k));
        if (i === k) box.scrollTo({ left: b.offsetLeft - (box.clientWidth - b.offsetWidth) / 2, behavior: calmo() ? 'auto' : 'smooth' });
      });
    }
    if (B.sobre) this.nomeGratis(B.sobre);
    if (B.camera.position.z !== this.bib.longe) this.poeBiblioteca();
  }

  /** The search's field over its card, the buttons beside it. */
  poeBiblioteca() {
    const B = this.app.biblioteca;
    if (!B || !B.aberta || !B.placa) return;
    this.bib.longe = B.camera.position.z;
    const r = B.retangulo();
    const f = $('bib-busca');
    f.style.cssText = `left:${r.x}px;top:${r.y}px;width:${r.w}px;height:${r.h}px;--f:${(r.h * 0.4).toFixed(1)}px`;
    for (const id of ['bib-voltar', 'bib-lingua']) $(id).style.top = `${r.y + r.h / 2 - 22}px`;
  }

  nomeGratis(e) {
    const el = $('bib-nome');
    const B = this.app.biblioteca;
    el.classList.toggle('on', !!e && !B.mao);
    if (!e || B.mao) return;
    if (el.dataset.id !== e.meta.id) {
      el.dataset.id = e.meta.id;
      el.innerHTML = `${esc(e.meta.title.length > 110 ? `${e.meta.title.slice(0, 108)}…` : e.meta.title)}${e.meta.author ? `<small>${esc(e.meta.author)}</small>` : ''}`;
    }
    const p = B.naTela(e);
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    const x = Math.max(8, Math.min(this.app.width - w - 8, p.x - w / 2));
    el.style.transform = `translate(${x.toFixed(1)}px, ${Math.max(8, p.y - h - 8).toFixed(1)}px)`;
  }

  // ---------------------------------------------------------------- the book in your hand
  pegarGratis(e) {
    this.app.biblioteca.pegar(e);
    this.nomeGratis(null);
    this.body.dataset.mao = '';
    this.fichaGratis();
  }

  devolver() {
    this.app.biblioteca.pegar(null);
    delete this.body.dataset.mao;
    $('bib-ficha').hidden = true;
  }

  /** Your own copy of it, if you have one. */
  minhaCopia(id) {
    const { metas } = this.app;
    return metas.find((m) => m.gutenberg === id || m.source === id);
  }

  fichaGratis() {
    const e = this.app.biblioteca.mao;
    if (!e) return;
    const b = e.meta.livro;
    const vem = this.bib.vindo.get(b.id);
    const tem = this.minhaCopia(b.id);
    let lingua = b.lingua;
    const de = b.row ? nomeDe(b.row.lib) : 'Project Gutenberg';
    const mais = b.row ? [b.row.more, b.row.volume, b.row.year].filter(Boolean).join(' · ') : '';
    try {
      const nomes = new Intl.DisplayNames([LANG], { type: 'language' });
      lingua = b.lingua.split(/;\s*/).map((l) => nomes.of(l)).join(', ');
    } catch {
      /* (its code will do) */
    }
    const f = $('bib-ficha');
    const folheia = !tem && folheavel(b) && `<button type="button" data-faz="folheia"${vem ? ' disabled' : ''}>${vem === 'folheia' ? tr('Opening…') : tr('Leaf through it')}</button>`;
    f.innerHTML = `<h2>${esc(b.titulo)}</h2>${b.autor ? `<p>${esc(b.autor)}</p>` : ''}${mais ? `<p class="origem">${esc(mais)}</p>` : ''}<p class="origem">${[lingua && lingua[0].toUpperCase() + lingua.slice(1), de].filter(Boolean).map(esc).join(' · ')}</p>
      <div class="faz">${tem ? `<button type="button" class="sim" data-faz="abre">${tr('Open it')}</button>` : `<button type="button" class="sim" data-faz="traz"${vem ? ' disabled' : ''}>${vem === 'traz' ? tr('Coming…') : tr('Take it to my shelf')}</button>`}${folheia || ''}<button type="button" data-faz="volta">${tr('Put it back')}</button></div>`;
    f.hidden = false;
  }

  async arquivoGratis(b) {
    if (b.row) return arquivoDe(b, { step: (p) => this.quantoVeio(b, p) });
    const blob = await (await pedir(`gratuitos/${b.id}`)).blob();
    const nome = `${b.titulo.replace(/[\\/:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 90) || b.id}.epub`;
    return new File([blob], nome, { type: 'application/epub+zip' });
  }

  /** How much of it is here, on its button. */
  quantoVeio(b, p) {
    const mao = this.naBiblioteca && this.app.biblioteca.mao;
    const como = this.bib.vindo.get(b.id);
    const el = mao && como && mao.meta.livro === b && $('bib-ficha').querySelector(`[data-faz="${como}"]`);
    if (el) el.textContent = `${como === 'traz' ? tr('Coming…') : tr('Opening…')} ${Math.round(100 * p)}%`;
  }

  /** Open it here and now, without taking it: closed again, it is back in its row. */
  async folhearGratis(e) {
    const { app } = this;
    const g = this.bib;
    const b = e && e.meta.livro;
    if (!b || g.vindo.size) return;
    g.vindo.set(b.id, 'folheia');
    this.fichaGratis();
    const B = app.biblioteca;
    try {
      const meta = await app.visitar(await this.arquivoGratis(b), b.row ? { source: b.id } : { gutenberg: b.id });
      g.vindo.delete(b.id);
      if (!B.noAr || B.mao !== e) {
        // (put back in the meantime)
        await app.largar(meta);
        return;
      }
      g.volta = { q: g.q, x: B.x, id: b.id };
      app.antesDaVisita = app.shelf.entries[app.shelf.selected]?.meta.id;
      await this.sairDaBiblioteca(async () => {
        await app.loadLibrary(meta.id);
        app.openBookById(meta.id);
        await espera(60);
      });
    } catch (err) {
      console.warn('gutenberg', err);
      this.toast(tr('can’t bring {0}: {1}', b.titulo.slice(0, 60), this.porqueNao(err, b)), 6000);
    }
    g.vindo.delete(b.id);
    if (this.naBiblioteca) this.fichaGratis();
  }

  async trazerGratis(e) {
    const { app } = this;
    const g = this.bib;
    const b = e && e.meta.livro;
    if (!b || g.vindo.has(b.id)) return;
    g.vindo.set(b.id, 'traz');
    this.fichaGratis();
    try {
      if (b.row) {
        await app.fetchBook(b.row, { step: (p) => this.quantoVeio(b, p) });
        g.vindo.delete(b.id);
        if (this.naBiblioteca) this.fichaGratis();
        return;
      }
      const arquivo = await this.arquivoGratis(b);
      const antes = new Set(app.metas.map((m) => m.id));
      await app.addFiles([arquivo]);
      // (it was already here: the same book by its name)
      const igual = (s) => String(s || '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '');
      const novo = app.metas.find((m) => !antes.has(m.id)) || app.metas.find((m) => m.title && igual(b.titulo).startsWith(igual(m.title)));
      if (novo) {
        novo.gutenberg = b.id;
        store.putBooks([novo]).catch((err) => console.warn('gutenberg', err));
      }
    } catch (err) {
      this.toast(tr('can’t bring {0}: {1}', b.titulo.slice(0, 60), this.porqueNao(err, b)), 6000);
    }
    g.vindo.delete(b.id);
    if (this.naBiblioteca) this.fichaGratis();
  }

  porqueNao(err, b) {
    if (!b.row) return err.status ? err.message : tr('The Folio server is not answering');
    if (typeof err.status === 'string') return tr('Folio cannot read it');
    return err.status === 404 ? tr('it is not there any more') : typeof err.status === 'number' ? `${nomeDe(b.row.lib)}: ${err.status}` : tr('no connection to {0}', nomeDe(b.row.lib));
  }

  async abrirGratis(e) {
    const m = e && this.minhaCopia(e.meta.livro.id);
    if (!m) return;
    await this.sairDaBiblioteca();
    this.app.openBookById(m.id);
  }

  // ---------------------------------------------------------------- hands
  bibPointerDown(e) {
    const B = this.app.biblioteca;
    if (!B.noAr) return;
    if (document.activeElement && document.activeElement !== document.body) document.activeElement.blur();
    try {
      this.app.canvas.setPointerCapture?.(e.pointerId);
    } catch {
      /* (carry on without) */
    }
    if (this.bib.ponto) return;
    this.bib.ponto = { id: e.pointerId, x0: e.clientX, y0: e.clientY, x: B.x, lx: e.clientX, lt: performance.now(), v: 0, moveu: false };
    if (!B.mao) {
      B.vx = 0;
      B.alvo = null;
    }
  }

  bibPointerMove(e) {
    const B = this.app.biblioteca;
    if (!B.noAr) return;
    const p = this.bib.ponto;
    if (B.mao && (!p || p.id === e.pointerId)) {
      // the book turns a little with your hand
      const k = p ? 2.2 : 0.8;
      B.vira.px = Math.max(-1.45, Math.min(1.45, ((e.clientX / this.app.width) * 2 - 1) * 0.5 * k));
      B.vira.py = ((e.clientY / this.app.height) * 2 - 1) * 0.16;
      this.app.invalidate();
      if (p && Math.hypot(e.clientX - p.x0, e.clientY - p.y0) > 6) p.moveu = true;
      return;
    }
    if (p && p.id === e.pointerId) {
      const dx = e.clientX - p.x0;
      if (!p.moveu && Math.abs(dx) + Math.abs(e.clientY - p.y0) > 6) {
        p.moveu = B.arrasta = true;
        B.aponta(null);
        this.app.canvas.style.cursor = 'grabbing';
      }
      if (p.moveu) {
        const now = performance.now();
        const dt = Math.max(1, now - p.lt);
        p.v = p.v * 0.5 + (((e.clientX - p.lx) / dt) * 1000) * 0.5;
        p.lx = e.clientX;
        p.lt = now;
        const quer = p.x - dx / B.pxcm;
        const pode = B.prende(quer);
        B.x = pode + (quer - pode) * 0.25;
        B.poe();
        this.segueBiblioteca();
        this.app.invalidate();
      }
      return;
    }
    if (e.pointerType === 'mouse' && !e.buttons && e.target === this.app.canvas) {
      const h = B.em(e.clientX, e.clientY);
      B.aponta(h);
      this.app.canvas.style.cursor = h ? 'pointer' : 'grab';
    }
  }

  bibPointerUp(e) {
    const B = this.app.biblioteca;
    const p = this.bib.ponto;
    if (!p || p.id !== e.pointerId) return;
    this.bib.ponto = null;
    B.arrasta = false;
    this.app.canvas.style.cursor = 'grab';
    if (p.moveu) {
      if (B.mao) return;
      const quieto = performance.now() - p.lt > 80;
      B.vx = quieto ? 0 : -p.v / B.pxcm;
      if (B.x !== B.prende(B.x)) B.irPara(B.x);
      this.app.invalidate();
      return;
    }
    if (e.type === 'pointercancel') return;
    if (B.mao) return this.devolver();
    const h = B.em(e.clientX, e.clientY);
    if (h) this.pegarGratis(h);
  }

  bibWheel(e) {
    const B = this.app.biblioteca;
    if (!B.noAr || B.mao) return;
    const d = (Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY) * (e.deltaMode === 1 ? 30 : 1);
    B.alvo = null;
    B.vx = Math.max(-900, Math.min(900, B.vx + (d / B.pxcm) * 3.1));
    if (e.pointerType !== 'touch') B.aponta(null);
    this.app.invalidate();
  }

  bibKey(e) {
    const B = this.app.biblioteca;
    if (!B.noAr) return;
    const no = e.target && e.target.closest && e.target.closest('button, select');
    if (e.key === 'Escape') {
      if (B.mao) this.devolver();
      else if (this.bib.q) {
        $('f-free').value = '';
        this.buscaGratis();
      } else this.sairDaBiblioteca();
      return;
    }
    if (no && (e.key === 'Enter' || e.key === ' ' || no.tagName === 'SELECT')) return;
    if (e.key === '/' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f')) {
      e.preventDefault();
      if (!B.mao) $('f-free').focus();
      return;
    }
    if (B.mao) {
      if (e.key === 'Enter') $('bib-ficha').querySelector('.sim')?.click();
      return;
    }
    const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (d) {
      e.preventDefault();
      B.passo(...d);
    } else if ((e.key === 'Enter' || e.key === ' ') && B.sobre) {
      e.preventDefault();
      this.pegarGratis(B.sobre);
    } else if (e.key === 'PageDown' || e.key === 'PageUp') {
      e.preventDefault();
      B.irPara(B.x + (e.key === 'PageDown' ? 1 : -1) * B.L * 0.8);
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      B.irPara(e.key === 'Home' ? 0 : B.fim);
    }
  }
}
