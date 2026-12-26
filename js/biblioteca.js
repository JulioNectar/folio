// The library: another room, where the free books stand (Project Gutenberg's, servidor/gratuitos.mjs). A wall of
// wooden bookcases, a theme after another, with the search in a brass holder that runs along the cornice on a rail
// and keeps in front of you. The books are the same models as on your own shelf. Everything in centimetres; the
// front of the boards lies on z = 0, the top of the first shelf's opening on y = 0.
//
// It has its own scene and its own light: while it is drawn, the room's light (roomlight.js) is lent to it.

import * as THREE from 'three';
import { clamp, easeInOutCubic, easeOutCubic, hash01, smoothDamp, smoothstep } from './anim.js';
import { makeSkin, setBindingArt } from './binding.js';
import { BookModel, ageBookMaterials, bookDims, makeBookMaterials } from './book3d.js';
import { Capas, encaixa } from './capas.js';
import { tr } from './i18n.js';
import { GATES, roomLight } from './roomlight.js';
import { roomUniforms } from './room.js';
import { FRAME, holderGeometry, makeLabel, oakPicture } from './shelfdeco.js';
import { coverArt, spineArt } from './stamping.js';
import { chooseLook, coverPicture, printedTexture } from './textures.js';
import { seedOf } from './years.js';

const FOV = 18;
const TAN = Math.tan((FOV * Math.PI) / 360);
const VAO = 25.8; // a shelf's clear height
const TABUA = 2.1; // a board's thickness
const PASSO = VAO + TABUA;
const FUNDO = 19.5; // how deep the case is
const MONTANTE = 3.4; // an upright's width
const FRISO = 9.6; // the frieze, where the search hangs
const ARQUI = 3.6; // the moulding under it, with the theme's name
const COROA = 5.4; // the cornice
const TOPO = FRISO + ARQUI + COROA + 2.2; // (and a little over it)
const RODAPE = 9;
const LOMBADA = -1.3; // where the spines stand
const NA_MAO = 26; // how near a book comes that you take out

/** The themes' names (the server sends their keys). */
export const TEMAS = {
  nomes: tr('Great names'),
  romances: tr('Novels'),
  contos: tr('Short stories'),
  poesia: tr('Poetry'),
  aventura: tr('Adventure'),
  crime: tr('Crime and mystery'),
  ficcao: tr('Science fiction and fantasy'),
  criancas: tr('For children'),
  teatro: tr('Plays'),
  lendas: tr('Myths and legends'),
  humor: tr('Humour'),
  viagens: tr('Travel'),
  vidas: tr('Lives'),
  historia: tr('History'),
  ideias: tr('Ideas and beliefs'),
  ensaios: tr('Essays and society'),
  artes: tr('Arts and music'),
  ciencia: tr('Science and nature'),
  fazer: tr('How things are done'),
  outros: tr('Everything else'),
  achados: tr('Found'),
};

const calmo = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

// ------------------------------------------------------------------ the woodwork
/** A profile drawn along x (or up along y): pts [[depth, height] …] seen from the left, each stretch flat or, with `liso`, rounded. */
function moldura(pts, L, { deitada = true, de = 0, liso = false } = {}) {
  const pos = [];
  const nor = [];
  const uv = [];
  const idx = [];
  let v = 0.14 + 0.5 * hash01(`${pts.length}|${pts[1]}`);
  const u0 = hash01(`${pts.length}|${pts[0]}`);
  const ns = pts.slice(1).map((p, i) => {
    const [z0, y0] = pts[i];
    const l = Math.hypot(p[0] - z0, p[1] - y0) || 1;
    return [-(p[1] - y0) / l, (p[0] - z0) / l]; // (going down along the front, this points outward)
  });
  for (let i = 0; i + 1 < pts.length; i++) {
    const [a, b] = [pts[i], pts[i + 1]];
    const dv = Math.hypot(b[0] - a[0], b[1] - a[1]) / 26;
    if (v + dv > 0.98) v = 0.13;
    const at = (p, j, vv) => {
      const m = liso && j > 0 && j < ns.length ? [ns[j - 1][0] + ns[Math.min(j, ns.length - 1)][0], ns[j - 1][1] + ns[Math.min(j, ns.length - 1)][1]] : ns[i];
      const l = Math.hypot(...m) || 1;
      for (const x of [de, de + L]) {
        if (deitada) pos.push(x, p[1], p[0]);
        else pos.push(p[1], -x, p[0]);
        if (deitada) nor.push(0, m[1] / l, m[0] / l);
        else nor.push(m[1] / l, 0, m[0] / l);
        uv.push(u0 + x / 44, vv);
      }
    };
    const o = pos.length / 3;
    at(a, i, v);
    at(b, i + 1, v + dv);
    v += dv;
    idx.push(o, o + 2, o + 1, o + 1, o + 2, o + 3);
  }
  return { pos, nor, uv, idx };
}

/** A box, its grain along its longest side. */
function caixa(x0, y0, z0, x1, y1, z1) {
  const pos = [];
  const nor = [];
  const uv = [];
  const idx = [];
  const d = [x1 - x0, y1 - y0, z1 - z0];
  const fio = d.indexOf(Math.max(...d));
  const s = hash01(`${x0}${y0}${z0}${x1}`);
  const lo = [x0, y0, z0];
  for (let ax = 0; ax < 3; ax++)
    for (const lado of [0, 1]) {
      const [a, b] = [(ax + 1) % 3, (ax + 2) % 3];
      const o = pos.length / 3;
      for (const [i, j] of [[0, 0], [1, 0], [1, 1], [0, 1]]) {
        const p = [0, 0, 0];
        p[ax] = lo[ax] + lado * d[ax];
        p[a] = lo[a] + i * d[a];
        p[b] = lo[b] + j * d[b];
        pos.push(...p);
        const n = [0, 0, 0];
        n[ax] = lado ? 1 : -1;
        nor.push(...n);
        const across = a === fio ? b : a;
        const f = fio === ax ? a : fio;
        const c = fio === ax ? b : across;
        uv.push(s + p[f] / 44, 0.2 + 0.76 * Math.min(1, ((p[c] - lo[c]) / Math.max(d[c], 1e-3)) * Math.min(1, d[c] / 24)));
      }
      if (lado) idx.push(o, o + 1, o + 2, o, o + 2, o + 3);
      else idx.push(o, o + 2, o + 1, o, o + 3, o + 2);
    }
  return { pos, nor, uv, idx };
}

function junta(partes) {
  const pos = [];
  const nor = [];
  const uv = [];
  const idx = [];
  for (const p of partes) {
    const o = pos.length / 3;
    for (const v of p.pos) pos.push(v);
    for (const v of p.nor) nor.push(v);
    for (const v of p.uv) uv.push(v);
    for (const i of p.idx) idx.push(o + i);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
  g.setIndex(idx);
  return g;
}

/** Shade that lies in the shelves: quads [x0, y0, x1, y1, z, how dark at each corner (bottom left, bottom right, top right, top left)]. */
function sombras(quads) {
  const pos = [];
  const a = [];
  const idx = [];
  for (const [x0, y0, x1, y1, z, bl, br, tr1, tl] of quads) {
    const o = pos.length / 3;
    pos.push(x0, y0, z, x1, y0, z, x1, y1, z, x0, y1, z);
    a.push(bl, br, tr1, tl);
    idx.push(o, o + 1, o + 2, o, o + 2, o + 3);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('a', new THREE.Float32BufferAttribute(a, 1));
  g.setIndex(idx);
  return g;
}

const escuro = (extra = {}) =>
  new THREE.ShaderMaterial({
    uniforms: { k: { value: 1 } },
    vertexShader: 'attribute float a;\nvarying float vA;\nvoid main() { vA = a; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
    fragmentShader: 'uniform float k;\nvarying float vA;\nvoid main() { float s = clamp(vA, 0.0, 1.0); gl_FragColor = vec4(0.045, 0.026, 0.014, k * s * s * (3.0 - 2.0 * s)); }',
    transparent: true,
    depthWrite: false,
    side: THREE.DoubleSide,
    ...extra,
  });

// ------------------------------------------------------------------ the room
export class Biblioteca {
  constructor(app) {
    this.app = app;
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(FOV, 1, 5, 1500);
    this.aberta = false; // it takes the input
    this.noAr = false; // it is what's drawn
    this.livros = [];
    this.vaos = [];
    this.casas = []; // the cases that are built, one for each opening you can see
    this.x = 0;
    this.vx = 0;
    this.alvo = null; // where it glides to
    this.luz = 0;
    this.luzPara = 0;
    this.chegada = 1; // the way in: 0 … 1
    this.tempo = 0;
    this.sobre = null; // the book under the pointer
    this.mao = null; // the book you took out
    this.volta = []; // the ones on their way back
    this.vira = { x: 0, y: 0 };
    this.porId = new Map(); // (the book's number → its place on the wall)
    // near you first, and the ones that show their faces before the spines
    this.capas = new Capas((id) => {
      const e = this.porId.get(id);
      if (!e) return 1e6;
      const d = Math.abs(e.x - this.x);
      return e === this.mao ? -1e6 : d > this.L / 2 + 6 ? d + 1000 : e.capa ? -1000 : d;
    });
    this.materiais();
  }

  materiais() {
    const redraw = () => this.app.invalidate();
    const map = oakPicture(redraw);
    this.mat = {
      madeira: makeSkin({ map, color: 0x93694a, rough: 0.42, gloss: 0.8 }),
      costas: makeSkin({ map, color: 0x6e4c36, rough: 0.7, gloss: 0.3 }),
      parede: makeSkin({ color: 0x2b3a33, rough: 0.9, gloss: 0.15 }),
      latao: makeSkin({ color: 0xb0843f, metal: 1, rough: 0.36 }),
      cartao: makeSkin({ color: 0xf1ebdc, rough: 0.8, gloss: 0.4 }),
      sombra: escuro(),
      veu: escuro({ depthTest: true }),
      lampada: new THREE.MeshBasicMaterial({ color: 0xffe2ad }),
    };
    for (const k of ['madeira', 'costas', 'parede']) this.mat[k].side = THREE.DoubleSide;
    this.mat.latao.side = THREE.DoubleSide;
    this.grupo = new THREE.Group();
    this.pilha = new THREE.Group();
    this.carro = new THREE.Group();
    this.scene.add(this.grupo, this.pilha, this.carro);
    const parede = new THREE.Mesh(new THREE.PlaneGeometry(3000, 700), this.mat.parede);
    parede.position.set(0, 0, -FUNDO - 1);
    this.scene.add(parede);
    this.parede = parede;
    // what's behind the book in your hand steps back
    const v = new THREE.Mesh(sombras([[-600, -400, 600, 400, 0, 1, 1, 1, 1]]), this.mat.veu);
    v.position.z = 9;
    v.renderOrder = 8;
    v.visible = false;
    this.veu = v;
    this.scene.add(v);
  }

  // ---------------------------------------------------------------- measures
  /** How many shelves, how wide, how far off: from the window's size. */
  medir() {
    const { app } = this;
    const w = app.width;
    const h = app.height;
    const seguro = document.getElementById('bib-topo');
    const alto = seguro ? parseFloat(getComputedStyle(seguro).paddingTop) || 0 : 0; // (a phone's own bar)
    let n = h * Math.min(window.devicePixelRatio || 1, 2) >= 1150 ? 3 : 2;
    const inteira = (k) => ((TOPO + k * PASSO + RODAPE) * h) / (h - alto);
    while (n < 5 && (inteira(n) * w) / h < 44) n++;
    const H = inteira(n);
    const L = (H * w) / h;
    const vao = L > 120 ? 72 : L > 80 ? 56 : L - MONTANTE - 1.5;
    const mudou = n !== this.n || Math.abs(vao - (this.vao || 0)) > 0.5;
    this.n = n;
    this.vao = vao;
    this.H = H;
    this.L = L;
    this.pxcm = h / H;
    this.dist = H / 2 / TAN;
    this.y0 = TOPO + (alto * H) / h - H / 2; // the eye's height
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    return mudou;
  }

  resize() {
    if (!this.aberta) return;
    const onde = this.livros[this.indiceEm(this.x)];
    if (this.medir() && this.temas) {
      this.desmonta();
      this.dispor(this.temas);
      const e = onde && this.livros.find((x) => x.meta.id === onde.meta.id);
      if (e) this.x = this.prende(e.x);
    }
    this.montaCarro();
    this.poe();
    this.app.invalidate();
  }

  // ---------------------------------------------------------------- laying it out
  /** Give every book its place. temas: [{ chave, nome, total, livros }] */
  dispor(temas) {
    this.temas = temas;
    this.livros = [];
    this.vaos = [];
    const { n, vao } = this;
    const larg = (e) => (e.capa ? e.d.closedW : e.d.T) * e.e + (e.capa ? 2.4 : 0.14);
    let x = MONTANTE;
    const paraEncher = Math.ceil((this.L - MONTANTE) / (vao + MONTANTE)); // (cases, from one side of the window to the other)
    for (const t of temas) {
      const todos = t.livros.map((m) => this.novo(m, t));
      // a few that were looked for: all with their faces to you
      const largura = todos.reduce((s, e) => s + e.d.closedW * e.e + 2.6, 0);
      const poucos = t.chave === 'achados' && largura < vao * n * paraEncher * 0.95;
      const porLinha = poucos ? largura / Math.min(n * paraEncher, Math.max(1, Math.ceil(largura / (vao * 0.8)))) : 0;
      const primeiro = this.livros.length;
      let i = 0;
      do {
        const v = { x0: x, x1: x + vao, tema: t, linhas: [], i: this.vaos.length };
        // the last case of a theme: what is left, shared out among its shelves
        const resto = todos.slice(i).reduce((s, e) => s + larg(e), 0);
        // (or the last two, or one book would be left all alone; the ones that will face you take more room)
        const comFaces = resto + Math.min(todos.length - i, n * Math.max(1, Math.round(vao / 30))) * 9;
        const meia = !poucos && comFaces > vao * n * 0.94 && comFaces < vao * n * 1.5;
        const cota = poucos ? Math.min(vao, porLinha + 12) : meia ? comFaces / 2 / n + 6 : comFaces < vao * n * 0.94 ? Math.min(vao, comFaces / n + 4) : vao;
        // … and if that is only a handful, they all face you, a few on every shelf
        const sobra = todos.slice(i);
        const vitrine = !poucos && sobra.reduce((s, e) => s + e.d.closedW * e.e + 3, 0) < vao * n * 0.85 && sobra.length <= n * Math.floor(vao / 19);
        const cada = Math.ceil(sobra.length / n);
        for (let r = 0; r < n; r++) {
          if (vitrine) {
            const linha = todos.slice(i, i + cada);
            i += linha.length;
            for (const e of linha) e.capa = true;
            this.enfileira(linha, v, r, vao - linha.reduce((s, e) => s + larg(e), 0), true);
            for (const e of linha) this.livros.push(e);
            v.linhas.push(linha);
            v.vitrine = true;
            continue;
          }
          let cabe = r === n - 1 && !poucos && !meia ? vao : cota;
          const linha = [];
          while (i < todos.length) {
            const e = todos[i];
            // two or three on every shelf show their faces (which ones, `mostraCapas` settles when their covers are known)
            const faces = linha.filter((y) => y.capa).length;
            e.capa = poucos || (faces < Math.max(1, Math.round(vao / 30)) && linha.length >= 1 + 5 * faces && !linha[linha.length - 1].capa && hash01(e.meta.id + 'capa') < 0.45 && cabe > e.d.closedW * e.e + 8);
            if (larg(e) > cabe) {
              if (poucos) break;
              e.capa = false;
              if (larg(e) > cabe) break;
            }
            cabe -= larg(e);
            linha.push(e);
            i++;
          }
          let livre = vao - linha.reduce((s, e) => s + larg(e), 0);
          // room to spare: the last one turns to face you
          const u = linha[linha.length - 1];
          if (u && !u.capa && livre > u.d.closedW * u.e + 4) {
            livre += larg(u);
            u.capa = true;
            livre -= larg(u);
          }
          this.enfileira(linha, v, r, livre, poucos);
          for (const e of linha) this.livros.push(e);
          v.linhas.push(linha);
        }
        this.vaos.push(v);
        x += vao + MONTANTE;
      } while (i < todos.length);
      t.de = this.vaos[this.vaos.length - 1].i;
      t.primeiro = primeiro;
      t.x = this.livros[primeiro] ? this.vaos[this.livros[primeiro].vao].x0 : x - vao - MONTANTE;
    }
    // (never a case alone against the wall)
    const ultimo = temas[temas.length - 1];
    while (this.vaos.length < paraEncher) {
      this.vaos.push({ x0: x, x1: x + vao, tema: ultimo, linhas: [], i: this.vaos.length });
      x += vao + MONTANTE;
    }
    this.fim = x;
    this.livros.sort((a, b) => a.vao - b.vao || a.linha - b.linha || a.x - b.x);
    this.livros.forEach((e, i) => (e.i = i));
    this.porId = new Map(this.livros.map((e) => [e.meta.livro.id, e]));
  }

  novo(m, t) {
    const id = `gut${m.id}`;
    const h = (s) => hash01(id, s);
    const meta = { id, titulo: m.titulo, title: m.titulo, author: m.autor, livro: m };
    const paginas = Math.round(150 + 430 * h(1) ** 1.4);
    const d = bookDims(paginas, 0.63 + 0.1 * h(2), 1 + 0.25 * h(3));
    const e = { meta, tema: t, d, e: 0.84 + 0.24 * h(6), capa: false, sai: 0, para: 0, v: { v: 0 }, entra: 1 };
    this.veste(e);
    return e;
  }

  /** Its binding: in the colours of its cover, if it has one of its own. */
  veste(e) {
    const { id, titulo, livro } = e.meta;
    const h = (s) => hash01(id, s);
    const c = this.capas.de(livro.id);
    e.arte = c;
    e.look = { ...chooseLook(id, titulo, c ? c.analise : null), material: h(4) < 0.45 && !c ? 'leather' : 'cloth', spineStyle: ['serif', 'serif', 'sans', 'mono'][Math.floor(h(5) * 4)] };
  }

  /**
   * The covers of the cases near you: asked for before you get there, so that the books that show their faces are ones with a
   * face to show. A row that is in sight already keeps its order; only its bindings change.
   */
  pedeCapas() {
    const { x, L } = this;
    for (const v of this.vaos) {
      if (v.pedido || v.x1 < x - 1.2 * L || v.x0 > x + 1.6 * L) continue;
      v.pedido = true;
      v.linhas.forEach((linha, r) => {
        if (!linha.length) return;
        Promise.all(linha.map((e) => this.capas.traz(e.meta.livro.id))).then(() => this.vaos.includes(v) && this.chegaram(linha, v, r));
        for (const e of linha) if (e.capa) this.capas.traz(e.meta.livro.id).then(() => this.livros[e.i] === e && this.reveste(e));
      });
    }
  }

  /** All the covers of a row are here. */
  chegaram(linha, v, r) {
    const visivel = this.luz > 0.05 && v.x1 > this.x - this.L / 2 - 4 && v.x0 < this.x + this.L / 2 + 4;
    if (!visivel && !linha.some((e) => e === this.mao || e.pega || e === this.sobre)) this.mostraCapas(linha, v, r);
    for (const e of linha) this.reveste(e);
  }

  /** The places at the front of a row go to the books with a cover of their own. */
  mostraCapas(linha, v, r) {
    if (v.tema.chave === 'achados' || v.vitrine) return;
    const larg = (e) => (e.capa ? e.d.closedW : e.d.T) * e.e + (e.capa ? 2.4 : 0.14);
    const tem = (e) => !!this.capas.de(e.meta.livro.id);
    let mudou = false;
    for (const a of linha.filter((e) => e.capa && !tem(e))) {
      const vizinho = (e) => [linha.indexOf(e) - 1, linha.indexOf(e) + 1].some((i) => linha[i] && linha[i] !== a && linha[i].capa);
      const b = linha.filter((e) => !e.capa && tem(e) && !vizinho(e)).sort((p, q) => Math.abs(p.x - a.x) - Math.abs(q.x - a.x))[0];
      if (!b) continue;
      a.capa = false;
      b.capa = true;
      if (linha.reduce((s, e) => s + larg(e), 0) > v.x1 - v.x0) (a.capa = true), (b.capa = false);
      else mudou = true;
    }
    if (!mudou) return;
    this.enfileira(linha, v, r, v.x1 - v.x0 - linha.reduce((s, e) => s + larg(e), 0));
    for (const e of linha) if (e.model) this.solta(e);
    this.app.invalidate();
  }

  /** Its cover came: bind it anew. */
  reveste(e) {
    const c = this.capas.de(e.meta.livro.id);
    if (c === undefined || (e.arte || null) === c) return;
    this.veste(e);
    if (!e.model) return;
    const { sai, pega } = e;
    this.solta(e);
    this.monta(e);
    Object.assign(e, { sai, pega });
    if (e === this.mao) this.naMao(e);
    this.assenta(e);
    this.app.invalidate();
  }

  enfileira(linha, v, r, livre, meio = false) {
    const chao = -(r + 1) * PASSO + TABUA;
    const folga = meio ? livre / (linha.length + 1) : 0;
    let x = v.x0 + 0.25 + folga;
    linha.forEach((e, i) => {
      const c = e.capa;
      const w = (c ? e.d.closedW : e.d.T) * e.e;
      const Hc = e.d.Hc * e.e;
      const antes = linha[i - 1];
      e.linha = r;
      e.vao = v.i;
      e.tomba = 0;
      e.yaw = c ? 0 : Math.PI / 2;
      e.larg = w;
      e.x = x + (c ? 1.2 : 0) + w / 2;
      e.y = chao + Hc / 2;
      const fundo = (c ? e.d.T : e.d.closedW) * e.e;
      e.z = LOMBADA - fundo / 2 - 0.7 * hash01(e.meta.id, 9) - (c ? 1.2 : 0);
      // the last of an unfinished row leans on its neighbour
      if (!c && antes && !antes.capa && i === linha.length - 1 && livre > Hc * 0.16 + 2) {
        const a = 0.13;
        const alto = Math.min(antes.d.Hc * antes.e, Hc) / Math.cos(a);
        e.tomba = a;
        e.x = x + alto * Math.sin(a) + (Math.cos(a) * w) / 2 - (Math.sin(a) * Hc) / 2;
        e.y = chao + (Math.cos(a) * Hc) / 2 + (Math.sin(a) * w) / 2;
      }
      x += w + (c ? 2.4 : 0.14) + folga;
    });
    // each one's corners, for the shade its neighbours give (as shelf.js, layBoxes)
    for (const e of linha) {
      const c = Math.cos(e.yaw);
      const s = Math.sin(e.yaw);
      const w = (e.d.closedW * e.e) / 2;
      const t = (e.d.T * e.e) / 2;
      e.cantos = [e.x - w * c - t * s, e.z + w * s - t * c, e.x + w * c - t * s, e.z - w * s - t * c, e.x + w * c + t * s, e.z - w * s + t * c, e.x - w * c + t * s, e.z + w * s + t * c];
      e.alto = e.y + (e.d.Hc * e.e) / 2;
    }
    linha.forEach((e, i) => (e.perto = [linha[i - 1], linha[i + 1]]));
  }

  /** Which book stands nearest to x, in the first row there. */
  indiceEm(x) {
    let melhor = 0;
    let d = Infinity;
    for (const e of this.livros) {
      const k = Math.abs(e.x - x) + e.linha * 0.01;
      if (k < d) (d = k), (melhor = e.i);
    }
    return melhor;
  }

  /** How far you can go to either side. */
  prende(x) {
    const m = this.L / 2;
    const [a, b] = [m - 1, this.fim - m + 1];
    return a > b ? this.fim / 2 : clamp(x, a, b);
  }

  // ---------------------------------------------------------------- the cases
  geometrias() {
    if (this.geo && this.geo.n === this.n && this.geo.vao === this.vao) return this.geo;
    if (this.geo) for (const g of this.geo.todas) g.dispose();
    const { n, vao } = this;
    const L = vao + MONTANTE;
    const base = -n * PASSO;
    const [a, b] = [-MONTANTE, vao];
    const m = MONTANTE / 2;
    let partes = [];
    // the upright to its left: a fluted front, straight sides
    const montante = (x) => {
      const h = n * PASSO + 0.4;
      const perfil = [[-FUNDO, -m], [-0.25, -m], [0, -m + 0.25], [0, -m + 0.8]];
      for (const c of [-0.55, 0.55]) perfil.push([0, c - 0.34], [-0.26, c - 0.17], [-0.34, c], [-0.26, c + 0.17], [0, c + 0.34]);
      perfil.push([0, m - 0.8], [0, m - 0.25], [-0.25, m], [-FUNDO, m]);
      const g = moldura(perfil.reverse(), h, { deitada: false, de: 0 });
      for (let i = 0; i < g.pos.length; i += 3) g.pos[i] += x;
      return g;
    };
    partes.push(montante(-m));
    // the shelves, their front edge a soft round
    const borda = (y) => moldura([[-FUNDO, y], [-0.7, y], [-0.32, y - 0.14], [-0.12, y - 0.5], [-0.12, y - TABUA + 0.5], [-0.32, y - TABUA + 0.14], [-0.7, y - TABUA], [-FUNDO, y - TABUA]], vao, { de: 0, liso: true });
    for (let r = 1; r <= n; r++) partes.push(borda(-r * PASSO + TABUA));
    // under the cornice: the moulding with the theme's name, the frieze, the crown with its dentils
    // (the last case gets a short piece more, over its second upright)
    const pontas = [];
    const reto = (perfil, liso) => {
      pontas.push(moldura(perfil, MONTANTE, { de: b, liso }));
      return moldura(perfil, b - a, { de: a, liso });
    };
    partes.push(reto([[0.9, ARQUI], [1.5, ARQUI - 0.1], [1.7, ARQUI - 0.4], [1.5, ARQUI - 0.75], [0.8, ARQUI - 0.9], [0.8, 0.35], [0.55, 0], [-FUNDO, 0]], false));
    partes.push(reto([[0.2, ARQUI + FRISO], [0.2, ARQUI], [0.9, ARQUI]], false));
    const y = ARQUI + FRISO;
    const coroa = [[-2, y + COROA], [6.4, y + COROA], [6.4, y + COROA - 0.7]];
    for (let i = 0; i <= 8; i++) {
      const t = i / 8;
      coroa.push([5.9 - 4.1 * t - 0.75 * Math.sin(t * 2 * Math.PI), y + COROA - 0.9 - 2.9 * t]);
    }
    coroa.push([1.6, y + 1.5], [0.7, y + 1.5], [0.7, y + 0.15], [0.2, y]);
    partes.push(reto(coroa, true));
    const passos = Math.round(L / 2.05);
    for (let i = 0; i < passos + 1; i++) {
      const x = a + ((i + 0.5) * L) / passos;
      (i < passos ? partes : pontas).push(caixa(x - 0.58, y + 0.3, 0.6, x + 0.58, y + 1.45, 1.5));
    }
    // the plinth
    partes.push(reto([[0.1, base + TABUA], [0.9, base + TABUA - 0.3], [1.2, base + TABUA - 1], [1.2, base - 30]], false));
    // the back, of upright planks
    const costas = [];
    const k = Math.round(vao / 9);
    for (let i = 0; i < k; i++) {
      const x0 = (i * vao) / k;
      const x1 = x0 + vao / k;
      costas.push(caixa(x0 + 0.08, base, -FUNDO - 0.4, x1 - 0.08, 0, -FUNDO));
    }
    // the shade in the shelves: deep under each board, in the corners, and along the foot of the books
    const q = [];
    for (let r = 0; r < n; r++) {
      const t = -r * PASSO;
      const c = t - VAO;
      for (const [z, f] of [[-FUNDO + 0.2, 1], [LOMBADA + 0.35, 0.8]]) {
        q.push([0, t - 11, vao, t, z, 0, 0, f * 0.74, f * 0.74]);
        q.push([0, c, 5, t, z, f * 0.62, 0, 0, f * 0.62], [vao - 5, c, vao, t, z, 0, f * 0.62, f * 0.62, 0]);
        q.push([0, c, vao, c + 2.6, z, f * 0.5, f * 0.5, 0, 0]);
      }
      q.push([0, c, vao, t, -FUNDO + 0.3, 0.4, 0.4, 0.4, 0.4]);
    }
    // and what the crown throws on the frieze
    q.push([a, ARQUI + FRISO - 3.4, b, ARQUI + FRISO, 0.35, 0, 0, 0.62, 0.62], [a, ARQUI - 2.6, b, ARQUI - 0.9, 0.9, 0, 0, 0.4, 0.4]);
    const q2 = [[b, ARQUI + FRISO - 3.4, b + MONTANTE, ARQUI + FRISO, 0.35, 0, 0, 0.62, 0.62], [b, ARQUI - 2.6, b + MONTANTE, ARQUI - 0.9, 0.9, 0, 0, 0.4, 0.4]];
    const geo = { n, vao, pontaSombra: sombras(q2), madeira: junta(partes), costas: junta(costas), sombra: sombras(q), ponta: junta([montante(vao + m), ...pontas]) };
    const trilho = new THREE.CylinderGeometry(0.3, 0.3, L, 10, 1, true).rotateZ(Math.PI / 2).translate((vao - MONTANTE) / 2, 0, 0);
    geo.trilho = trilho;
    geo.suporte = new THREE.SphereGeometry(0.62, 14, 10);
    geo.todas = [geo.pontaSombra, geo.madeira, geo.costas, geo.sombra, geo.ponta, trilho, geo.suporte];
    this.geo = geo;
    return geo;
  }

  montaCasa(v) {
    const g = this.geometrias();
    const c = new THREE.Group();
    c.add(new THREE.Mesh(g.madeira, this.mat.madeira), new THREE.Mesh(g.costas, this.mat.costas));
    if (v === this.vaos[this.vaos.length - 1]) {
      const p = new THREE.Mesh(g.pontaSombra, this.mat.sombra);
      p.renderOrder = 5;
      c.add(new THREE.Mesh(g.ponta, this.mat.madeira), p);
    }
    const s = new THREE.Mesh(g.sombra, this.mat.sombra);
    s.renderOrder = 5;
    const t = new THREE.Mesh(g.trilho, this.mat.latao);
    t.position.set(0, this.yTrilho, 2.6);
    c.add(s, t);
    const sup = new THREE.Mesh(g.suporte, this.mat.latao);
    sup.position.set(-MONTANTE / 2, this.yTrilho, 2.6);
    c.add(sup);
    const nome = v.tema.nome || TEMAS[v.tema.chave] || '';
    if (nome) {
      const l = makeLabel(nome, 2.3);
      const larg = l.userData.width;
      if (larg > this.vao - 6) l.scale.setScalar((this.vao - 6) / larg);
      l.position.set(this.vao / 2, (ARQUI - 0.9) / 2 + 0.05, 0.82);
      c.add(l);
      c.userData.rotulo = l;
    }
    c.position.x = v.x0;
    c.userData.v = v;
    this.grupo.add(c);
    return c;
  }

  desmontaCasa(c) {
    if (c.userData.rotulo) c.userData.rotulo.userData.dispose();
    this.grupo.remove(c);
  }

  /** The carriage on the rail: the holder for the search, and a brass lamp at either end. */
  montaCarro() {
    const c = this.carro;
    for (const m of [...c.children]) {
      if (m.geometry) m.geometry.dispose();
      c.remove(m);
    }
    const ph = Math.min(6.4, 58 / this.pxcm);
    const lado = 64 / this.pxcm; // (the room for a button at either side)
    const pw = Math.min(this.L - 2 * lado - 0.84 * ph, 66);
    const y = ARQUI + 0.7 + ph / 2;
    this.placa = { w: pw, h: ph, y, z: 3.1 };
    const furo = new THREE.Mesh(new THREE.PlaneGeometry(pw - FRAME * ph, ph - FRAME * ph * 1.4), this.mat.cartao);
    furo.position.set(0, y, 3.1 + 0.05 * ph);
    const aro = new THREE.Mesh(holderGeometry(pw, ph), this.mat.latao);
    aro.position.set(0, y, 3.1);
    c.add(furo, aro);
    // hung on the rail by two hooks
    for (const s of [-1, 1]) {
      const g = new THREE.Mesh(new THREE.TorusGeometry(0.55, 0.16, 8, 20), this.mat.latao);
      g.rotation.y = Math.PI / 2;
      g.position.set(s * pw * 0.36, this.yTrilho, 2.75);
      const h = new THREE.Mesh(new THREE.CylinderGeometry(0.16, 0.16, Math.max(0.4, this.yTrilho - y - ph / 2), 8), this.mat.latao);
      h.position.set(s * pw * 0.36, (this.yTrilho + y + ph / 2) / 2, 3.2);
      c.add(g, h);
    }
    // two lamps reach out over the books
    this.focos = [];
    const lx = Math.min(this.L * 0.3, 44);
    const topo = ARQUI + FRISO + COROA;
    for (const s of [-1, 1]) {
      const braco = new THREE.CatmullRomCurve3([new THREE.Vector3(s * lx, topo - 3.6, 3), new THREE.Vector3(s * lx, topo - 2.4, 7), new THREE.Vector3(s * lx, topo - 1.6, 11), new THREE.Vector3(s * lx, topo - 2.6, 14)]);
      const b = new THREE.Mesh(new THREE.TubeGeometry(braco, 24, 0.3, 8), this.mat.latao);
      const cupula = new THREE.Mesh(new THREE.CylinderGeometry(1.15, 1.15, 13, 24, 1, true, Math.PI * 0.5, Math.PI * 1.15).rotateZ(Math.PI / 2), this.mat.latao);
      cupula.position.set(s * lx, topo - 3.4, 14);
      cupula.rotation.x = 0.35;
      const tubo = new THREE.Mesh(new THREE.CylinderGeometry(0.5, 0.5, 11.6, 12).rotateZ(Math.PI / 2), this.mat.lampada);
      tubo.position.set(s * lx, topo - 3.6, 14);
      c.add(b, cupula, tubo);
      this.focos.push(new THREE.Vector3(s * lx, topo + 3, 40));
    }
  }

  get yTrilho() {
    return ARQUI + FRISO - 1.25;
  }

  // ---------------------------------------------------------------- the books you can see
  monta(e) {
    const { app } = this;
    const pr = (this.papeis ||= [0.12, 0.28, 0.45].map((age, i) => app.paperFor({ paper: { type: 'wove', age, wear: 0.2 + 0.15 * i } })))[Math.floor(hash01(e.meta.id, 11) * 3)];
    const res = clamp(this.pxcm * app.renderer.getPixelRatio() * 1.15, 18, 40);
    e.tex = { spine: spineArt(e.meta, e.look, e.d.arc, e.d.Hc, e.d.T + 0.35, app.maxAniso, res) };
    e.mats = makeBookMaterials(e.look, e.tex, app.shared, e.d, pr);
    e.mats.endpaper.visible = e.capa; // (between the others nobody sees it)
    const seed = seedOf(e.meta);
    ageBookMaterials(e.mats, pr, seed, e.d);
    e.model = new BookModel(e.d, e.mats);
    e.model.setHurt({ wear: pr.worn * 0.6, seed });
    e.model.group.position.copy(e.d.center).negate();
    e.slot = new THREE.Group();
    e.slot.rotation.order = 'ZYX';
    e.slot.add(e.model.group);
    this.pilha.add(e.slot);
    this.portas(e);
    if (e.capa) this.capa(e, Math.min(res, 34));
    this.assenta(e);
  }

  portas(e, abertas = true) {
    const { gateC, gateT, foot } = e.mats.gates;
    for (let k = 0; k < GATES; k++) {
      const f = abertas && e.perto[k];
      if (!f) {
        gateT.value[k].set(0, 0);
        continue;
      }
      gateC.value[2 * k].set(...f.cantos.slice(0, 4));
      gateC.value[2 * k + 1].set(...f.cantos.slice(4));
      gateT.value[k].set(f.x < e.x ? -1 : 1, f.alto);
    }
    foot.value = abertas ? e.y - (e.d.Hc * e.e) / 2 : -1e4;
  }

  capa(e, res) {
    if (e.capaTex) e.capaTex.dispose();
    const figura = e.figura || (e.arte && e.arte.tela);
    e.capaTex = figura ? printedTexture(coverPicture(encaixa(figura, e.d.Wc / e.d.Hc), e.d.Wc / e.d.Hc), this.app.maxAniso) : coverArt(e.meta, e.look, e.d.Wc, e.d.Hc, this.app.maxAniso, res);
    e.capaRes = res;
    setBindingArt(e.mats.cover, e.capaTex);
    e.mats.cover.color.set(0xffffff);
  }

  solta(e) {
    if (!e.model) return;
    this.pilha.remove(e.slot);
    e.model.dispose();
    const band = e.mats.headband.uniforms.art.value;
    if (band && band.dispose) band.dispose();
    for (const k of ['cover', 'back', 'cloth', 'endpaper', 'spine', 'headband', 'edge']) e.mats[k].dispose();
    e.tex.spine.dispose();
    if (e.capaTex) e.capaTex.dispose();
    e.capaTex = e.model = e.mats = e.tex = e.slot = e.figura = null;
  }

  desmonta() {
    this.mao = this.sobre = null;
    this.volta = [];
    this.veu.visible = false;
    for (const e of this.livros) this.solta(e);
    for (const c of this.casas) this.desmontaCasa(c);
    this.casas = [];
  }

  /** Where a book is: in its row, drawn out a little, or in your hand. */
  assenta(e) {
    if (!e.slot) return;
    const k = e.pega || 0;
    const p = e.slot.position;
    const vem = (1 - e.entra) * 13;
    p.set(e.x, e.y, e.z + (e.capa ? 1.2 : 2.6) * e.sai + vem);
    let [yaw, tomba, esc, pitch] = [e.yaw, e.tomba, e.e, 0];
    if (k > 0 || e === this.mao) {
      const a = this.lugarDaMao(e);
      // first out of the row, then round to face you
      const fora = smoothstep(0, 0.4, k);
      const t = smoothstep(0.12, 1, k);
      p.z += (18 + e.d.closedW * 0.5 - p.z) * fora * (1 - t);
      p.x += (a.x - p.x) * t;
      p.y += (a.y - p.y) * t;
      p.z += (a.z - p.z) * t;
      esc += (a.e - esc) * t;
      yaw += (this.vira.x - yaw) * t;
      pitch = this.vira.y * t;
      tomba *= 1 - fora;
    }
    e.slot.scale.setScalar(esc);
    e.slot.rotation.set(pitch, yaw, tomba);
  }

  lugarDaMao(e) {
    const D = this.dist - NA_MAO;
    const H = 2 * TAN * D;
    const L = H * this.camera.aspect;
    const lado = L > H * 0.95; // the card beside it, or under it
    const alto = Math.min(H * (lado ? 0.62 : 0.43), (L * (lado ? 0.36 : 0.62)) / (e.d.closedW / e.d.Hc));
    return { x: this.camera.position.x - (lado ? L * 0.17 : 0), y: this.camera.position.y + H * (lado ? -0.03 : 0.1), z: NA_MAO, e: alto / e.d.Hc, lado };
  }

  /** Build what comes into sight (a few milliseconds a frame), let go of what is long gone. */
  cuida(ms) {
    const { x } = this;
    this.pedeCapas();
    const perto = this.L / 2 + 6;
    const longe = this.L * 1.3 + 20;
    const cria = this.L / 2 + 34;
    this.casas = this.casas.filter((c) => {
      const v = c.userData.v;
      const fora = v.x1 < x - cria - 30 || v.x0 > x + cria + 30;
      if (fora) this.desmontaCasa(c);
      return !fora;
    });
    const tem = new Set(this.casas.map((c) => c.userData.v));
    for (const v of this.vaos) if (!tem.has(v) && v.x1 > x - cria && v.x0 < x + cria) this.casas.push(this.montaCasa(v));
    const falta = [];
    for (const e of this.livros) {
      const d = Math.abs(e.x - x);
      if (e.model) {
        if (d > longe && e !== this.mao && !e.pega) this.solta(e);
        else e.slot.visible = d < perto + e.larg || e === this.mao || !!e.pega;
      } else if (d < cria) falta.push([d, e]);
    }
    if (!falta.length) return false;
    falta.sort((a, b) => a[0] - b[0]);
    const t0 = performance.now();
    for (const [, e] of falta) {
      this.monta(e);
      if (performance.now() - t0 > ms) return true;
    }
    return false;
  }

  /** Everything within sight is built (behind the dark, before the lamps come on). */
  async prepara() {
    const t0 = performance.now();
    // (the covers of what you'll see first: they are here at once, but for the very first visit)
    this.pedeCapas();
    const vista = this.livros.filter((e) => Math.abs(e.x - this.x) < this.L / 2 + 6);
    await Promise.race([Promise.all(vista.map((e) => this.capas.traz(e.meta.livro.id))), new Promise((r) => setTimeout(r, 2200))]);
    await new Promise((r) => setTimeout(r));
    while (this.cuida(24) && performance.now() - t0 < 6000) await new Promise((r) => setTimeout(r));
    const { renderer } = this.app;
    this.durou = performance.now() - t0;
    this.cede(() => renderer.compile(this.scene, this.camera));
  }

  // ---------------------------------------------------------------- moving about
  poe() {
    const c = this.camera;
    const k = easeOutCubic(clamp(this.chegada, 0, 1));
    const perto = 1 - 0.36 * (1 - k);
    c.position.set(this.x + (1 - k) * this.L * 0.3, this.y0, this.dist * perto);
    this.carro.position.x = c.position.x;
    this.parede.position.x = this.veu.position.x = c.position.x;
    this.veu.position.y = c.position.y;
    c.updateMatrixWorld();
  }

  irPara(x) {
    this.vx = 0;
    this.alvo = { de: this.x, para: this.prende(x), t: 0, dur: calmo() ? 0.01 : clamp(0.55 + Math.abs(x - this.x) / 900, 0.6, 1.7) };
    this.app.invalidate();
  }

  /** Bring a book into sight if it isn't. */
  mostra(e) {
    const m = this.L / 2 - 14;
    if (Math.abs(e.x - (this.alvo ? this.alvo.para : this.x)) > m) this.irPara(e.x);
  }

  aponta(e) {
    if (e === this.sobre) return;
    if (this.sobre) this.sobre.para = 0;
    this.sobre = e;
    if (e) e.para = 1;
    this.app.invalidate();
    if (this.quandoAponta) this.quandoAponta(e);
  }

  /** From the pointed one: to the left, the right, or the row above or below. */
  passo(dx, dy) {
    const L = this.livros;
    if (!L.length) return;
    let e = this.sobre;
    if (!e || Math.abs(e.x - this.x) > this.L) e = L[this.indiceEm(this.x)];
    else if (dy) {
      const r = e.linha + dy;
      if (r < 0 || r >= this.n) return;
      let d = Infinity;
      let m = null;
      for (const f of L) if (f.linha === r && Math.abs(f.x - e.x) < d) (d = Math.abs(f.x - e.x)), (m = f);
      e = m || e;
    } else {
      // on along the same row, into the next case
      let m = null;
      for (const f of L) if (f.linha === e.linha && (f.x - e.x) * dx > 0.01 && (!m || Math.abs(f.x - e.x) < Math.abs(m.x - e.x))) m = f;
      e = m || e;
    }
    this.aponta(e);
    this.mostra(e);
  }

  /** The book at a point of the screen. */
  em(px, py) {
    const { app } = this;
    const v = new THREE.Vector3((px / app.width) * 2 - 1, 1 - (py / app.height) * 2, 0.5).unproject(this.camera).sub(this.camera.position);
    const o = this.camera.position;
    const no = (z) => ({ x: o.x + (v.x * (z - o.z)) / v.z, y: o.y + (v.y * (z - o.z)) / v.z });
    const p = no(LOMBADA - 0.4);
    let r = Math.floor(-p.y / PASSO);
    if (r < 0 || r >= this.n) return null;
    let quase = null;
    for (const e of this.livros) {
      if (e.linha !== r || Math.abs(e.x - p.x) > 14) continue;
      const alto = (e.d.Hc * e.e) / 2;
      const inclina = e.tomba ? Math.tan(e.tomba) * (p.y - e.y) : 0;
      if (Math.abs(p.x - e.x + inclina) <= e.larg / 2 + 0.1 && p.y < e.y + alto + 0.4 && p.y > e.y - alto - 0.6) quase = e;
    }
    return quase;
  }

  /** Where a book stands on the screen: the middle of its head, in pixels. */
  naTela(e) {
    const v = new THREE.Vector3(e.x, e.alto, LOMBADA + 2).project(this.camera);
    return { x: ((v.x + 1) / 2) * this.app.width, y: ((1 - v.y) / 2) * this.app.height };
  }

  /** The search's card on the screen. */
  retangulo() {
    const { w, h, y, z } = this.placa;
    const k = this.app.height / (2 * TAN * (this.camera.position.z - z));
    return { x: this.app.width / 2 - (w * k) / 2, y: this.app.height / 2 - (y + h / 2 - this.y0) * k, w: w * k, h: h * k };
  }

  /** Take a book out of its row (null: put it back). */
  pegar(e) {
    if (this.mao === e) return;
    if (this.mao) {
      this.volta.push(this.mao);
      this.mao = null;
    }
    if (e) {
      if (!e.model) this.monta(e);
      this.volta = this.volta.filter((f) => f !== e);
      this.mao = e;
      this.aponta(null);
      this.vx = 0;
      this.alvo = null;
      this.vira = { x: 0, y: 0, px: -0.22, py: 0.03, v: { v: 0 }, w: { v: 0 } };
      this.vira.x = this.vira.px;
      this.capas.traz(e.meta.livro.id).then(() => this.mao === e && this.reveste(e));
      this.naMao(e);
    }
    this.app.invalidate();
  }

  /** Seen from near: its cover drawn finer, or its large picture fetched. */
  naMao(e) {
    this.portas(e, false);
    e.mats.endpaper.visible = true;
    const res = Math.min(72, (this.app.height * 0.62 * this.app.renderer.getPixelRatio()) / e.d.Hc);
    if (!e.capaTex || (!e.arte && e.capaRes < res - 1)) this.capa(e, res);
    if (!e.figura && this.capas.temGrande(e.meta.livro.id))
      this.capas.grande(e.meta.livro.id).then((c) => {
        if (!c || !e.model || this.mao !== e) return;
        e.figura = c;
        this.capa(e, res);
        this.app.invalidate();
      });
  }

  // ---------------------------------------------------------------- frames
  update(dt) {
    this.tempo += dt;
    let mexe = false;
    if (this.chegada < 1) {
      this.chegada = Math.min(1, this.chegada + dt / (calmo() ? 0.01 : 1.9));
      mexe = true;
    }
    if (this.luz !== this.luzPara) {
      const d = this.luzPara - this.luz;
      this.luz = Math.abs(d) < 0.004 ? this.luzPara : this.luz + d * Math.min(1, dt * (d > 0 ? 3.4 : 11));
      mexe = true;
    }
    if (this.alvo) {
      const a = this.alvo;
      a.t = Math.min(1, a.t + dt / a.dur);
      this.x = a.de + (a.para - a.de) * easeInOutCubic(a.t);
      if (a.t >= 1) this.alvo = null;
      mexe = true;
    } else if (!this.arrasta && Math.abs(this.vx) > 0.3) {
      const x = this.x + this.vx * dt;
      this.x = this.prende(x);
      this.vx = this.x === x ? this.vx * Math.exp(-dt * 3.1) : 0;
      mexe = true;
    }
    for (const e of this.livros) {
      if (e.entra < 1 && (e.espera -= dt) <= 0) {
        e.entra = Math.min(1, e.entra + dt / 0.55);
        if (e.entra > 0.999) e.entra = 1;
        this.assenta(e);
      }
      if (e.entra < 1) mexe = true;
      if (Math.abs(e.sai - e.para) > 0.002) {
        e.sai = smoothDamp(e.sai, e.para, e.v, 0.09, dt);
        if (Math.abs(e.sai - e.para) <= 0.002) e.sai = e.para;
        this.assenta(e);
        mexe = true;
      }
    }
    const passo = dt / (calmo() ? 0.01 : 0.75);
    if (this.mao) {
      const e = this.mao;
      if (e.pega !== 1) {
        e.pega = Math.min(1, (e.pega || 0) + passo);
        mexe = true;
      }
      const V = this.vira;
      if (Math.abs(V.x - V.px) + Math.abs(V.y - V.py) > 0.001) {
        V.x = smoothDamp(V.x, V.px, V.v, 0.16, dt);
        V.y = smoothDamp(V.y, V.py, V.w, 0.16, dt);
        mexe = true;
      }
      if (mexe) this.assenta(e);
    }
    this.volta = this.volta.filter((e) => {
      e.pega = Math.max(0, (e.pega || 0) - passo * 1.15);
      mexe = true;
      if (e.pega === 0 && e.model) {
        this.portas(e);
        e.figura = null;
        e.mats.endpaper.visible = e.capa;
        if (!e.capa && e.capaTex) {
          e.capaTex.dispose();
          e.capaTex = null;
          setBindingArt(e.mats.cover, null);
          e.mats.cover.color.set(e.look.cloth);
        }
      }
      this.assenta(e);
      return e.pega > 0;
    });
    const k = Math.max(this.mao ? this.mao.pega || 0 : 0, ...this.volta.map((e) => e.pega));
    this.veu.visible = k > 0;
    this.mat.veu.uniforms.k.value = 0.68 * k;
    if (this.cuida(6)) mexe = true;
    if (mexe) {
      this.poe();
      if (this.quandoMexe) this.quandoMexe();
    }
    return mexe;
  }

  /** Lend it the room's light while `f` draws, then give that back. */
  cede(f) {
    const R = roomLight;
    const guarda = [];
    const troca = (u, ...v) => {
      guarda.push([u, u.value.clone()]);
      u.value.set(...v);
    };
    const k = this.luz;
    const x = this.camera.position.x;
    troca(R.dome, 0.05 + 0.2 * k, 0.047 + 0.172 * k, 0.05 + 0.135 * k);
    troca(R.keyDir, -0.32, 0.5, 0.8);
    R.keyDir.value.normalize();
    troca(R.key, 0.012 + 0.32 * k, 0.012 + 0.265 * k, 0.014 + 0.185 * k);
    troca(roomUniforms.roomGlow, 0.05 * k, 0.034 * k, 0.018 * k);
    troca(R.shadeCone, -3, -2);
    troca(R.there, 0, 0);
    const fs = [R.flameP.value.map((v) => v.clone()), R.flameC.value.map((v) => v.clone()), R.beamOn.value];
    this.focos?.forEach((p, i) => {
      R.flameP.value[i].set(p.x + x, p.y, p.z, 9);
      const c = 3300 * k * (this.L < 80 ? 0.62 : 1);
      R.flameC.value[i].set(c, c * 0.76, c * 0.47);
    });
    R.beamOn.value = 0;
    try {
      f();
    } finally {
      for (const [u, v] of guarda) u.value.copy(v);
      fs[0].forEach((v, i) => R.flameP.value[i].copy(v));
      fs[1].forEach((v, i) => R.flameC.value[i].copy(v));
      R.beamOn.value = fs[2];
    }
  }

  draw(renderer) {
    this.mat.lampada.color.setRGB(0.12 + 0.95 * this.luz, 0.1 + 0.78 * this.luz, 0.07 + 0.5 * this.luz);
    renderer.setClearColor(0x0b0806, 1);
    this.cede(() => renderer.render(this.scene, this.camera));
    renderer.setClearColor(0x000000, 0);
  }

  // ---------------------------------------------------------------- coming and going
  /** Stand these themes on the wall. */
  async traz(temas, { x = null, entra = false } = {}) {
    this.capas.desiste();
    this.desmonta();
    this.medir();
    this.dispor(temas);
    this.x = this.prende(x ?? 0);
    this.vx = 0;
    this.alvo = null;
    this.montaCarro();
    this.poe();
    await this.prepara();
    if (entra && !calmo())
      for (const e of this.livros)
        if (e.model) {
          e.entra = 0;
          e.espera = 0.05 + (Math.max(0, e.x - this.x + this.L / 2) / this.L) * 0.5 + 0.06 * e.linha;
          this.assenta(e);
        }
    this.app.invalidate();
  }

  sair() {
    this.capas.desiste();
    this.desmonta();
    this.livros = [];
    this.vaos = [];
    this.noAr = this.aberta = false;
    this.luz = this.luzPara = 0;
  }
}
