#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const WHATSAPP_URL: &str = "https://web.whatsapp.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
const BROWSER_ARGS: &str = "--js-flags=--max-old-space-size=256 --disk-cache-size=52428800 --media-cache-size=26214400 --renderer-process-limit=1";

fn open_or_focus_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
        return;
    }

    let url = WebviewUrl::External(WHATSAPP_URL.parse().expect("valid whatsapp url"));
    let mut builder = WebviewWindowBuilder::new(app, "main", url)
        .title("WhatsApp Lite")
        .inner_size(1200.0, 820.0)
        .resizable(true)
        .user_agent(USER_AGENT);

    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(BROWSER_ARGS);
    }

    if let Ok(win) = builder.build() {
        let win_clone = win.clone();
        win.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = win_clone.hide();
            }
        });
    }
}

fn hibernate_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.destroy();
    }
}

fn main() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let open_i = MenuItem::with_id(app, "open", "Abrir WhatsApp", true, None::<&str>)?;
            let hibernate_i = MenuItem::with_id(
                app,
                "hibernate",
                "Hibernar (liberar RAM)",
                true,
                None::<&str>,
            )?;
            let reload_i = MenuItem::with_id(
                app,
                "reload",
                "Recarregar (limpar memoria)",
                true,
                None::<&str>,
            )?;
            let quit_i = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &hibernate_i, &reload_i, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("WhatsApp Lite (Tauri)")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => open_or_focus_window(app),
                    "hibernate" => hibernate_window(app),
                    "reload" => {
                        hibernate_window(app);
                        let handle = app.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(300));
                            let h = handle.clone();
                            let _ = handle.run_on_main_thread(move || {
                                open_or_focus_window(&h);
                            });
                        });
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        open_or_focus_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }

            let _tray = tray_builder.build(app)?;

            open_or_focus_window(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|_app_handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
