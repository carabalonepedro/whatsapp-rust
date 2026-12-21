//! Janela principal: a única janela WebView2, com o WhatsApp Web.
//!
//! Interface: [`show`], [`hibernate`], [`reload`] (+ [`get`] para quem precisa
//! da janela, e [`on_destroyed`], ligado ao loop de eventos em main.rs).
//! Estados (ver CONTEXT.md): Visível, Oculta e Hibernada. Este módulo é dono
//! do label, da configuração do WebView2 e da ordem "zerar o Badge antes de
//! destruir".

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::{badge, bridge, identity};

const LABEL: &str = "main";
const WHATSAPP_URL: &str = "https://web.whatsapp.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
#[cfg(windows)]
const BROWSER_ARGS: &str = "--js-flags=--max-old-space-size=256 --disk-cache-size=52428800 --media-cache-size=26214400 --renderer-process-limit=1";

/// Recarregar pedido: a janela será recriada assim que a destruição terminar.
static RELOAD_PENDING: AtomicBool = AtomicBool::new(false);

/// A Janela principal, se não estiver Hibernada.
pub fn get(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Oculta/Visível → Visível com foco; Hibernada → cria a janela.
pub fn show(app: &AppHandle) {
    if let Some(win) = get(app) {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }
    if let Err(e) = build(app) {
        eprintln!("falha ao criar a Janela principal: {e}");
    }
}

/// → Hibernada: zera o Badge e destrói o WebView2 (a sessão fica no disco).
pub fn hibernate(app: &AppHandle) {
    badge::clear(app);
    if let Some(win) = get(app) {
        let _ = win.destroy();
    }
}

/// Hibernar e mostrar de novo, quando a destruição for confirmada.
pub fn reload(app: &AppHandle) {
    if get(app).is_none() {
        show(app);
        return;
    }
    RELOAD_PENDING.store(true, Ordering::SeqCst);
    hibernate(app);
}

/// Chamado pelo loop de eventos em `RunEvent::WindowEvent { Destroyed }`.
/// Nesse ponto o Tauri já tirou a janela do registro, então o label está livre.
pub fn on_destroyed(app: &AppHandle, label: &str) {
    if label == LABEL && RELOAD_PENDING.swap(false, Ordering::SeqCst) {
        show(app);
    }
}

fn build(app: &AppHandle) -> tauri::Result<()> {
    let url = WebviewUrl::External(WHATSAPP_URL.parse().expect("URL do WhatsApp válida"));
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, LABEL, url)
        .title(identity::app_name(app))
        .inner_size(1200.0, 820.0)
        .resizable(true)
        .user_agent(USER_AGENT)
        .initialization_script(bridge::SCRIPT)
        .on_document_title_changed(|win, title| {
            bridge::on_title_changed(win.app_handle(), &title);
        });

    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(BROWSER_ARGS);
    }

    let win = builder.build()?;
    let handle = win.clone();
    win.on_window_event(move |event| match event {
        // Fechar no X só deixa a janela Oculta
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = handle.hide();
        }
        WindowEvent::Focused(true) => {
            let _ = handle.request_user_attention(None);
            let _ = handle.eval("window.__waForceSyncBadge && window.__waForceSyncBadge()");
        }
        _ => {}
    });
    Ok(())
}
