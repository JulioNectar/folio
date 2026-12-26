// As vozes pesam mais do que o resto do Folio, e o programa de computador vem sem elas: cada uma é baixada na primeira vez que
// lê, deste mesmo repositório, conferida byte a byte e guardada em <pasta do acervo>/vozes. Daí em diante não precisa de internet.
// Quem roda o código já tem os arquivos em voz/ e nunca passa por aqui.
import { createHash } from 'node:crypto';
import { createWriteStream, existsSync, mkdirSync, renameSync, rmSync } from 'node:fs';
import * as http from 'node:http';
import * as https from 'node:https';
import { join } from 'node:path';

// (um commit fixo: o que se baixa é sempre o que foi conferido)
const ORIGEM = process.env.FOLIO_VOZES || 'https://raw.githubusercontent.com/JulioNectar/folio/b87f0d261f9830d425235491ff54cd7bd1e9a288/';
const ARQUIVOS = {
  'voz/assets/model.onnx': { lingua: 'pt', bytes: 21370200, sha: '0ac1ffc83e508973513182ed79d4626556e35bcffcccd99ee066dde6d2c77e5b' },
  'voz/en/model.onnx': { lingua: 'en', bytes: 21386372, sha: 'fe6d918791a15b82e37465981d7f27a070e46b46635e5a3482fc8dff87a1ae46' },
  'voz/en/pronunciation.gz': { lingua: 'en', bytes: 2282226, sha: '70415045aa777dfe80d9f5c71fa0e751d429e2e5e60b2d626668c0dffbf0bf89' },
};
const PARADO = 30e3; // sem nada chegando por este tempo, desiste

// (não com fetch: quando o outro lado fecha a conexão numa pausa da leitura, o do Node derruba o servidor inteiro)
const pedir = (url, signal) =>
  new Promise((ok, nao) => (url.startsWith('http:') ? http : https).get(url, { headers: { 'user-agent': 'Folio' }, signal }, ok).on('error', nao));

export const DE_FORA = Object.keys(ARQUIVOS);

export function vozes(PASTA) {
  const pasta = join(PASTA, 'vozes');
  const vindo = new Map(); // o que está sendo baixado agora
  const lugar = (rel) => join(pasta, `${ARQUIVOS[rel].sha.slice(0, 16)}.bin`);

  /** Baixa e guarda; quem pediu vai recebendo junto. O último pedaço só sai depois de conferido. */
  async function baixar(rel, res) {
    const { bytes, sha, lingua } = ARQUIVOS[rel];
    const parte = `${lugar(rel)}.parte`;
    const corta = new AbortController();
    let relogio = null;
    const vivo = () => {
      clearTimeout(relogio);
      relogio = setTimeout(() => corta.abort(new Error('nothing is arriving')), PARADO);
    };
    let sai = null;
    try {
      vivo();
      const r = await pedir(ORIGEM + rel, corta.signal);
      if (r.statusCode !== 200) throw (r.resume(), new Error(`${rel}: ${r.statusCode}`));
      mkdirSync(pasta, { recursive: true });
      sai = createWriteStream(parte);
      const quebra = new Promise((_, nao) => sai.on('error', nao));
      quebra.catch(() => {});
      const total = DE_FORA.filter((f) => ARQUIVOS[f].lingua === lingua).reduce((n, f) => n + ARQUIVOS[f].bytes, 0);
      res.writeHead(200, { 'content-type': 'application/octet-stream', 'content-length': bytes, 'cache-control': 'no-store', 'x-folio-baixando': total });
      const conta = createHash('sha256');
      let n = 0;
      let antes = null;
      for await (const p of r) {
        vivo();
        n += p.length;
        if (n > bytes) throw new Error(`${rel}: too long`);
        conta.update(p);
        if (!sai.write(p)) await Promise.race([new Promise((ok) => sai.once('drain', ok)), quebra]);
        if (antes && !res.destroyed) res.write(antes);
        antes = p;
      }
      if (n !== bytes || conta.digest('hex') !== sha) throw new Error(`${rel}: not the file it should be`);
      await Promise.race([new Promise((ok) => sai.once('close', ok).end()), quebra]); // (fechado: no Windows só assim ele muda de nome)
      renameSync(parte, lugar(rel));
      if (!res.destroyed) res.end(antes);
    } catch (e) {
      if (sai) await new Promise((ok) => (sai.closed ? ok() : sai.once('close', ok).destroy()));
      rmSync(parte, { force: true });
      if (res.headersSent) res.destroy();
      throw e;
    } finally {
      clearTimeout(relogio);
    }
  }

  /** O caminho do arquivo, se já estiver aqui; senão ele é baixado e mandado, e não há o que devolver. */
  return async function voz(rel, req, res, falha) {
    const c = lugar(rel);
    if (existsSync(c)) return c;
    if (req.method === 'HEAD') throw falha(404, 'this voice has not been downloaded');
    try {
      if (vindo.has(rel)) {
        await vindo.get(rel);
        return c;
      }
      const p = baixar(rel, res);
      vindo.set(rel, p);
      await p.finally(() => vindo.delete(rel));
      return null;
    } catch (e) {
      console.error(new Date().toISOString(), 'voz', e.message, e.cause ? e.cause.code || e.cause.message : '');
      if (res.headersSent) return null;
      throw falha(503, 'the voice could not be downloaded');
    }
  };
}
