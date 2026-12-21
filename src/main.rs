#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! WhatsApp Lite: monta os módulos. Vocabulário do domínio em CONTEXT.md.

mod badge;
mod bridge;
mod identity;
mod tray;
mod updater;
mod window;

use tauri::{RunEvent, WindowEvent};
use tauri_plugin_notification::NotificationExt;

fn main() {
    updater::cleanup();

    let test_notification = std::env::args().any(|a| a == "--test-notification");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            bridge::send_whatsapp_notification,
            bridge::set_whatsapp_badge
        ])
        .setup(move |app| {
            if test_notification {
                smoke_test_notification(app.handle());
                return Ok(());
            }
            tray::install(app)?;
            window::show(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app, event| match event {
        // Fechar a última janela não encerra o app: ele continua no tray.
        RunEvent::ExitRequested { api, code, .. } if code.is_none() => api.prevent_exit(),
        RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } => {
            window::on_destroyed(app, &label);
        }
        _ => {}
    });
}

/// `--test-notification`: mostra uma notificação e sai com 0/1.
fn smoke_test_notification(app: &tauri::AppHandle) {
    let res = app
        .notification()
        .builder()
        .title(identity::app_name(app))
        .body("Notificações nativas do Windows ativas!")
        .show();
    match res {
        Ok(()) => {
            println!("NOTIFICATION_OK");
            app.exit(0);
        }
        Err(e) => {
            eprintln!("NOTIFICATION_ERR: {e}");
            app.exit(1);
        }
    }
}
