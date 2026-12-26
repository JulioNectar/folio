// Folio como programa de computador, com a janela do próprio sistema (WebView2 no Windows, WebKit no Mac) em vez de um navegador
// inteiro dentro. O acervo fica na pasta de dados da pessoa, a mesma do programa de antes. Sem internet funciona tudo o que não é
// consulta (SERVER.md).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod banco;
mod dicaberto;
mod gratuitos;
mod http;
mod ia;
mod instrucoes;
mod servidor;
mod texto;
mod vozes;
mod wikcionario;
mod wikipedia;

use std::path::PathBuf;
use tauri::{webview::DownloadEvent, webview::NewWindowResponse, Manager, Url, WebviewUrl, WebviewWindowBuilder};

/** Os arquivos do Folio: FOLIO_RAIZ, a pasta `folio` ao lado do programa, ou Resources/folio no Mac. */
fn raiz() -> PathBuf {
    if let Some(p) = std::env::var_os("FOLIO_RAIZ") {
        return p.into();
    }
    let ao_lado = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)).unwrap_or_default();
    let mac = ao_lado.join("../Resources/folio");
    if mac.exists() { mac } else { ao_lado.join("folio") }
}

/** Só sai para o navegador o que é endereço de verdade. */
fn la_fora(url: &Url) {
    if !matches!(url.scheme(), "http" | "https" | "mailto") {
        return;
    }
    if std::env::var_os("FOLIO_PROVA").is_some() {
        return servidor::anota(&format!("LA FORA {url}")); // (numa prova só se anota)
    }
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url.as_str()]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("/usr/bin/open").arg(url.as_str()).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url.as_str()).spawn();
    if let Err(e) = r {
        eprintln!("{e}");
    }
}

/** Um nome livre na pasta de downloads. */
fn vaga(pasta: PathBuf, nome: &str) -> PathBuf {
    let c = pasta.join(nome);
    let (base, fim) = nome.rsplit_once('.').map_or((nome, String::new()), |(a, b)| (a, format!(".{b}")));
    std::iter::once(c).chain((2..).map(|n| pasta.join(format!("{base} ({n}){fim}")))).find(|c| !c.exists()).unwrap()
}

fn main() {
    let dados = std::env::var_os("FOLIO_DADOS").map(PathBuf::from);
    // (só o servidor, sem janela: para comparar com o servidor.mjs)
    if std::env::var_os("FOLIO_SO_SERVIDOR").is_some() {
        let porta = servidor::ligar(raiz(), dados.expect("FOLIO_DADOS").join("dados")).unwrap();
        println!("{porta}");
        loop {
            std::thread::park();
        }
    }
    let mut b = tauri::Builder::default();
    if dados.is_none() {
        b = b.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(j) = app.get_webview_window("main") {
                let _ = j.unminimize();
                let _ = j.set_focus();
            }
        }));
    }
    b.plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(move |app| {
            // a mesma pasta do programa de antes (Electron): quem atualiza encontra o acervo no lugar
            let pasta = match &dados {
                Some(d) => d.clone(),
                None => app.path().config_dir()?.join("Folio"),
            };
            let porta = servidor::ligar(raiz(), pasta.join("dados"))?;
            let casa: Url = format!("http://localhost:{porta}/").parse()?;
            let (c, a) = (casa.clone(), app.handle().clone());
            let mut j = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(casa))
                .title("Folio")
                .inner_size(1360.0, 860.0)
                .min_inner_size(380.0, 480.0)
                .disable_drag_drop_handler() // (os livros arrastados são da página)
                .on_navigation(move |u| {
                    let daqui = u.origin() == c.origin() || matches!(u.scheme(), "blob" | "about" | "data");
                    if !daqui {
                        la_fora(u);
                    }
                    daqui
                })
                .on_new_window(|u, _| {
                    la_fora(&u);
                    NewWindowResponse::Deny
                })
                .on_download(move |_, e| {
                    // (no Mac não há quem pergunte onde guardar)
                    if let DownloadEvent::Requested { destination, .. } = e {
                        let nome = destination.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or("Folio".into());
                        if let Ok(p) = a.path().download_dir() {
                            *destination = vaga(p, &nome);
                        }
                    }
                    true
                });
            if let Some(d) = &dados {
                j = j.data_directory(d.join("janela"));
            }
            // (para testar por dentro, também no Mac, onde não há como ligar um navegador de testes)
            if let Some(f) = std::env::var_os("FOLIO_PROVA") {
                j = j.initialization_script(std::fs::read_to_string(f)?).inner_size(900.0, 620.0).focused(false);
                #[cfg(target_os = "macos")]
                {
                    j = j.inner_size(620.0, 420.0).position(800.0, 430.0).always_on_top(true); // (coberta, o Mac pausa o desenho)
                }
                #[cfg(windows)]
                if let Ok(p) = std::env::var("FOLIO_PROVA_PORTA") {
                    j = j.additional_browser_args(&format!("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --remote-debugging-port={p}"));
                }
            }
            j.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Folio could not open its window");
}
