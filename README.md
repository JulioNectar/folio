# Folio, extended

A fork of **[proclus381/folio](https://github.com/proclus381/folio)**, the PDF and EPUB reader that shows your books as real 3D books. The reader, its paper, its light and its page turning are the work of its author. This fork adds what is listed below.

[Em português](#em-português)

![The shelf, and a menu on a sheet of paper](docs/shelf.jpg)
![A torn, aged book with a sheet of paper markers beside it](docs/markers.jpg)
![Tools lying on the table](docs/desk.jpg)
![The room of free books](docs/library.jpg)

## Download
**[Windows and Mac programs](https://github.com/JulioNectar/folio/releases/latest)**. Nothing else to install, and they work without internet. The reading voices are not in the download: each one (about 24 MB) comes the first time it reads, and stays.

They are not signed by Microsoft or Apple, so the first time:
- **Windows:** if SmartScreen appears, choose *More info*, then *Run anyway*. A firewall that asks about new programs has to let Folio out for the dictionary, Wikipedia, the AI and the free books.
- **Mac (Apple chip):** drag Folio to Applications and open it. When macOS refuses, go to *System Settings → Privacy & Security* and choose *Open Anyway*.

## What this fork adds

**The book as an object**
- Tears and burns that go through the whole block of pages and stop before the words.
- 25 paper markers in 10 colours, on a sheet you lay on the table. They age with the book.
- Pens, pencils, markers and every other button are things on the table, and come out when the mouse goes to the edge. Menus are sheets of paper.
- A new library opens in a room drawn by lot (wall, board and light), and each new book comes with a little age, wear and burning of its own.
- Many books removed at once, from the wastepaper basket on the wall, with an undo.
- Full screen, from a picture frame on the table or the `F` key.
- A dragged page has weight: it lags, twists and settles. Turning many pages in a row gets faster.

**Reading**
- Reading aloud, in the browser and offline. Click any sentence to carry on from there. Portuguese and English voices, chosen by the book's own language.
- A dictionary and Wikipedia as a second 3D book, which lands beside yours and leafs to the word.
- Notes on any passage; links and QR codes on the page can be clicked.
- Books read from right to left.
- A button (and the `X` key) to go to the facing page when zoomed in.

**Scanned books**
- Double pages are split; the shadow of the spine, dark borders and show-through are cleaned.

**Library**
- A room of free books with their covers: search, leaf through, take one to your shelf. Project Gutenberg, Standard Ebooks, Wikisource, the Internet Archive, and Greek, Latin and German libraries.
- Books, notes and markers in SQLite, shared by your devices, through a small optional server.
- English and Brazilian Portuguese (Settings → Language).

**AI, optional, with your own DeepSeek key**
- A map of the book (chapters, episodes, themes, characters), explanations of a passage, and conversation about it.

## Run it

```
node servidor.mjs
```

Then open http://localhost:8795. It needs Node 22 or newer and installs nothing. Folio also runs as plain files on any static server, without the library on disk, the dictionary, the AI and the free books. See [SERVER.md](SERVER.md) for what is kept where and what leaves your computer.

## As a desktop program
`desktop-rust/` turns the same files into a small program for Windows and Mac. It is written in Rust with [Tauri](https://tauri.app): the window is the system's own (WebView2 on Windows, WebKit on Mac), and the server is part of the program, with the same routes and the same library as `servidor.mjs`.

```
cd desktop-rust
cargo build --release
node montar.mjs target/release/folio <output folder>
```

`desktop/` is the earlier version, on top of Electron: about three times the size.

Without internet, everything that is not a lookup works: your books, notes, markers, reading aloud (once the voice has been downloaded), search and scan clean-up. The dictionary (words already looked up aside), Wikipedia, the AI and the free books need a connection. The library is kept in the user's own data folder, and uninstalling leaves it there.

## Good to know
- Tested in Chromium, on a desktop and in a phone-sized window. Not on real phones, nor in Safari or Firefox.
- The AI has been tested against a simulated service only.
- Comments and some names in the new files are in Portuguese.

## Licence
Folio is free software under the [GNU General Public License, version 3](LICENSE), and so is this fork. [COPYRIGHT](COPYRIGHT) says whose each part is and which parts keep their own licences; the services and voices added here are also credited in [SERVER.md](SERVER.md) and `voz/NOTICE`.

---

## Em português

Um fork do **[Folio, de proclus381](https://github.com/proclus381/folio)**, o leitor de PDF e EPUB que mostra os livros em 3D. O leitor, o papel, a luz e a virada das páginas são obra de quem o criou.

**O que este fork acrescenta:** rasgos e queimaduras, marcadores de papel, ferramentas e menus como objetos sobre a mesa, leitura em voz alta em português e em inglês, dicionário e Wikipédia num segundo livro 3D, notas, links e QR codes clicáveis, limpeza de livros escaneados, leitura da direita para a esquerda, uma biblioteca de livros gratuitos, acervo em SQLite, IA opcional e a interface em português.

**Para baixar:** [programas para Windows e Mac](https://github.com/JulioNectar/folio/releases/latest). As vozes não vêm no instalador: cada uma (uns 24 MB) é baixada na primeira vez que lê, e fica guardada. Como não têm assinatura da Microsoft nem da Apple, o sistema avisa na primeira vez: no Windows, *Mais informações → Executar assim mesmo*; no Mac, *Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim*.

**Para rodar o código:** `node servidor.mjs` (ou `iniciar.cmd` no Windows) e abra http://localhost:8795. Precisa do Node 22 ou mais novo. O português está em Settings → Language.

**Licença:** GPL versão 3, a mesma do Folio original ([LICENSE](LICENSE)).
