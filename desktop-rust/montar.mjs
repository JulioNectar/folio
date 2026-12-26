// Junta o programa em Rust (já compilado) e os arquivos do Folio num pacote:
//   cargo build --release && node desktop-rust/montar.mjs <o executável> <pasta de saída>
// No Windows sai uma pasta Folio com o Folio.exe e, com MAKENSIS=caminho, o instalador. No Mac (rodar lá), o Folio.app.
import { execFileSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { DE_FORA } from '../servidor/vozes.mjs';

const AQUI = dirname(fileURLToPath(import.meta.url)), RAIZ = resolve(AQUI, '..');
const [exe, saida] = process.argv.slice(2).map((p) => resolve(p));
if (!exe || !saida) throw new Error('uso: node desktop-rust/montar.mjs <executável> <saída>');
const mac = process.platform === 'darwin';
const VERSAO = JSON.parse(readFileSync(join(AQUI, 'tauri.conf.json'), 'utf8')).version;
const VAI = ['index.html', 'manifest.webmanifest', 'sw.js', 'css', 'js', 'fonts', 'icons', 'assets', 'vendor', 'voz', 'README.md', 'LICENSE', 'COPYRIGHT'];
const FORA = new Set(DE_FORA.map((f) => join(RAIZ, f))); // as vozes: o programa baixa cada uma quando precisa (src/vozes.rs)

const base = join(saida, mac ? 'Folio.app' : 'Folio');
if (existsSync(base)) throw new Error(`${base} já existe: apague ou escolha outra saída`);
const dentro = mac ? join(base, 'Contents', 'Resources', 'folio') : join(base, 'folio');
mkdirSync(dentro, { recursive: true });
for (const f of VAI) cpSync(join(RAIZ, f), join(dentro, f), { recursive: true, preserveTimestamps: true, filter: (de) => !FORA.has(resolve(de)) });

if (!mac) {
  cpSync(exe, join(base, 'Folio.exe'));
  if (process.env.MAKENSIS) execFileSync(process.env.MAKENSIS, ['/V2', '/INPUTCHARSET', 'UTF8', `/DVERSAO=${VERSAO}`, `/DORIGEM=${base}`, `/DDESTINO=${join(saida, `Folio-${VERSAO}-windows.exe`)}`, join(AQUI, 'instalador.nsi')], { stdio: 'inherit' });
} else {
  mkdirSync(join(base, 'Contents', 'MacOS'));
  cpSync(exe, join(base, 'Contents', 'MacOS', 'Folio'));
  writeFileSync(join(base, 'Contents', 'Info.plist'), `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Folio</string>
<key>CFBundleDisplayName</key><string>Folio</string>
<key>CFBundleIdentifier</key><string>app.folio.desktop</string>
<key>CFBundleExecutable</key><string>Folio</string>
<key>CFBundleIconFile</key><string>folio</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>${VERSAO}</string>
<key>CFBundleShortVersionString</key><string>${VERSAO}</string>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleLocalizations</key><array><string>en</string><string>pt-BR</string></array>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
`);
  // o ícone, dos tamanhos que o Mac pede
  const set = join(saida, 'folio.iconset');
  mkdirSync(set);
  for (const n of [16, 32, 128, 256, 512]) for (const k of [1, 2]) if (n * k <= 512) execFileSync('/usr/bin/sips', ['-z', String(n * k), String(n * k), join(RAIZ, 'icons', 'icon-512.png'), '--out', join(set, `icon_${n}x${n}${k > 1 ? '@2x' : ''}.png`)], { stdio: 'ignore' });
  execFileSync('/usr/bin/iconutil', ['-c', 'icns', set, '-o', join(base, 'Contents', 'Resources', 'folio.icns')]);
  // (esta assinatura vale neste Mac, não é a da Apple)
  execFileSync('/usr/bin/codesign', ['--force', '--sign', '-', base]);
}
console.log(base);
