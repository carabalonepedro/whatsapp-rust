//! Janela principal: a única janela WebView2, com o WhatsApp Web.
//!
//! Interface: [`show`], [`hibernate`], [`reload`] (+ [`get`] para quem precisa
//! da janela, e [`on_destroyed`], ligado ao loop de eventos em main.rs).
//! Estados (ver CONTEXT.md): Visível, Oculta e Hibernada. Este módulo é dono
//! do label, da configuração do WebView2, da ordem "zerar o Badge antes de
//! destruir" e da recriação da janela quando a página morre.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::{badge, bridge, heap, identity, links};

const LABEL: &str = "main";
const WHATSAPP_URL: &str = "https://web.whatsapp.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

/// Recarregar pedido: a janela será recriada assim que a destruição terminar.
static RELOAD_PENDING: AtomicBool = AtomicBool::new(false);

/// Recuperação em curso: até o WebView2 antigo sair, criar a janela falharia
/// (as flags mudaram), então [`show`] espera a recuperação recriá-la.
static RECOVERING: AtomicBool = AtomicBool::new(false);

/// A Janela principal, se não estiver Hibernada.
pub fn get(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Oculta/Visível → Visível com foco; Hibernada → cria a janela.
pub fn show(app: &AppHandle) {
    if let Some(win) = get(app) {
        #[cfg(windows)]
        memory::prefer_normal(&win);
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }
    if RECOVERING.load(Ordering::SeqCst) {
        return;
    }
    if let Err(e) = build(app, true) {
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

/// Flags do WebView2. `cap_mb` é o Teto de memória do heap JavaScript.
#[cfg(windows)]
fn browser_args(cap_mb: u32) -> String {
    format!("--js-flags=--max-old-space-size={cap_mb} --disk-cache-size=52428800 --media-cache-size=26214400 --renderer-process-limit=1")
}

fn build(app: &AppHandle, visible: bool) -> tauri::Result<WebviewWindow> {
    let url = WebviewUrl::External(WHATSAPP_URL.parse().expect("URL do WhatsApp válida"));
    #[allow(unused_mut)]
    let mut builder = WebviewWindowBuilder::new(app, LABEL, url)
        .title(identity::app_name(app))
        .inner_size(1200.0, 820.0)
        .resizable(true)
        .visible(visible)
        .user_agent(USER_AGENT)
        .initialization_script(bridge::SCRIPT)
        .on_navigation(links::on_navigation)
        .on_new_window(|url, _features| {
            links::on_new_window(&url);
            tauri::webview::NewWindowResponse::Deny
        })
        .on_document_title_changed(|win, title| {
            bridge::on_title_changed(win.app_handle(), &title);
        });

    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(&browser_args(heap::cap_mb()));
    }

    let win = builder.build()?;
    let handle = win.clone();
    win.on_window_event(move |event| match event {
        // Fechar no X só deixa a janela Oculta e reduz a meta de memória do WebView2
        // (mantendo o WebSocket e as notificações 100% ativos).
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = handle.hide();
            #[cfg(windows)]
            memory::prefer_low(&handle);
        }
        WindowEvent::Focused(true) => {
            #[cfg(windows)]
            memory::prefer_normal(&handle);
            let _ = handle.request_user_attention(None);
            let _ = handle.eval("window.__waForceSyncBadge && window.__waForceSyncBadge()");
        }
        WindowEvent::Focused(false) | WindowEvent::Resized(_)
            if handle.is_minimized().unwrap_or(false) || !handle.is_visible().unwrap_or(true) =>
        {
            #[cfg(windows)]
            memory::prefer_low(&handle);
        }
        WindowEvent::Resized(_) if handle.is_visible().unwrap_or(false) => {
            #[cfg(windows)]
            memory::prefer_normal(&handle);
        }
        _ => {}
    });

    #[cfg(windows)]
    recovery::watch(&win)?;

    Ok(win)
}

/// Pede ao WebView2 para reduzir o uso de memória quando a janela está oculta
/// ou minimizada, sem suspender o JS (assim as notificações continuam chegando).
#[cfg(windows)]
mod memory {
    use tauri::WebviewWindow;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    pub fn prefer_low(win: &WebviewWindow) {
        apply(win, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
    }

    pub fn prefer_normal(win: &WebviewWindow) {
        apply(win, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
    }

    fn apply(
        win: &WebviewWindow,
        level: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL,
    ) {
        let _ = win.with_webview(move |webview| unsafe {
            if let Ok(core) = webview.controller().CoreWebView2() {
                if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                    let _ = wv19.SetMemoryUsageTargetLevel(level);
                }
            }
        });
    }
}

/// Recuperação: a página morreu (em geral, por estourar o Teto de memória).
///
/// As flags do WebView2 pertencem ao processo browser, então um teto novo só
/// vale depois que ele sai: destruir a janela, esperar o processo, recriar.
#[cfg(windows)]
mod recovery {
    use super::*;
    use tauri_plugin_notification::NotificationExt;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2ProcessFailedEventArgs2, COREWEBVIEW2_PROCESS_FAILED_KIND,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_REASON,
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY,
    };
    use webview2_com::ProcessFailedEventHandler;
    use windows_core::Interface;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    const EXIT_TIMEOUT_MS: u32 = 15_000;

    /// Passa a ouvir as quedas da página desta janela.
    pub fn watch(win: &WebviewWindow) -> tauri::Result<()> {
        let app = win.app_handle().clone();
        win.with_webview(move |webview| {
            let result = (|| unsafe {
                let core = webview.controller().CoreWebView2()?;
                let mut browser_pid = 0;
                core.BrowserProcessId(&mut browser_pid)?;
                let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    if kind != COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                        return Ok(());
                    }
                    let mut reason = COREWEBVIEW2_PROCESS_FAILED_REASON::default();
                    args.cast::<ICoreWebView2ProcessFailedEventArgs2>()?
                        .Reason(&mut reason)?;
                    let oom = reason == COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY;
                    // Fora do callback: destruir o WebView2 aqui dentro seria reentrante.
                    let app = app.clone();
                    std::thread::spawn(move || recover(&app, oom, browser_pid));
                    Ok(())
                }));
                core.add_ProcessFailed(&handler, &mut 0)
            })();
            if let Err(e) = result {
                eprintln!("sem recuperação automática da página: {e}");
            }
        })
    }

    fn recover(app: &AppHandle, out_of_memory: bool, browser_pid: u32) {
        let Some(win) = get(app) else { return };
        if RECOVERING.swap(true, Ordering::SeqCst) {
            return;
        }
        let outcome = heap::on_renderer_exit(app, out_of_memory);
        if outcome == heap::Recovery::GiveUp {
            RECOVERING.store(false, Ordering::SeqCst);
            return;
        }

        let placement = Placement::of(&win);
        // Abre o processo antes de destruir a janela, senão o PID poderia ser reusado.
        let browser = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, browser_pid) };
        hibernate(app);
        wait_exit(browser);

        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            RECOVERING.store(false, Ordering::SeqCst);
            match build(&handle, placement.visible) {
                Ok(win) => {
                    placement.apply(&win);
                    if !placement.visible || placement.minimized {
                        memory::prefer_low(&win);
                    }
                }
                Err(e) => eprintln!("falha ao recriar a Janela principal: {e}"),
            }
        });
        if let heap::Recovery::Raised(mb) = outcome {
            let _ = app
                .notification()
                .builder()
                .title(identity::app_name(app))
                .body(format!(
                    "Faltou memória e o WhatsApp foi reaberto. Novo limite: {mb} MB."
                ))
                .show();
        }
    }

    fn wait_exit(process: HANDLE) {
        if process.is_null() {
            return;
        }
        unsafe {
            WaitForSingleObject(process, EXIT_TIMEOUT_MS);
            CloseHandle(process);
        }
    }

    /// Onde a janela estava, para a recuperação não a tirar do lugar nem trazer
    /// à frente uma janela Oculta.
    struct Placement {
        visible: bool,
        minimized: bool,
        maximized: bool,
        bounds: Option<(tauri::PhysicalPosition<i32>, tauri::PhysicalSize<u32>)>,
    }

    impl Placement {
        fn of(win: &WebviewWindow) -> Self {
            let minimized = win.is_minimized().unwrap_or(false);
            let maximized = win.is_maximized().unwrap_or(false);
            let bounds = if minimized || maximized {
                None
            } else {
                win.outer_position().ok().zip(win.inner_size().ok())
            };
            Self {
                visible: win.is_visible().unwrap_or(true),
                minimized,
                maximized,
                bounds,
            }
        }

        fn apply(&self, win: &WebviewWindow) {
            if let Some((position, size)) = self.bounds {
                let _ = win.set_position(position);
                let _ = win.set_size(size);
            }
            // Maximizar ou minimizar uma janela Oculta a mostraria.
            if self.visible && self.maximized {
                let _ = win.maximize();
            }
            if self.visible && self.minimized {
                let _ = win.minimize();
            }
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn browser_args_carry_the_current_cap() {
        assert!(browser_args(512).starts_with("--js-flags=--max-old-space-size=512 "));
    }
}
