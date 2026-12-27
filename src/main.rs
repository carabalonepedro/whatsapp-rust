#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! WhatsApp Lite: monta os módulos. Vocabulário do domínio em CONTEXT.md.

mod badge;
mod bridge;
mod heap;
mod identity;
mod links;
mod tray;
mod updater;
mod window;

use tauri::{RunEvent, WindowEvent};
use tauri_plugin_notification::NotificationExt;

fn main() {
    let test_notification = std::env::args().any(|a| a == "--test-notification");

    let mut builder = tauri::Builder::default();
    if !test_notification {
        // Precisa ser o primeiro plugin: numa segunda instância, ele avisa a que
        // já está rodando e encerra o processo antes do resto do setup.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_from_another_instance(app);
        }));
    }

    let app = builder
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
            // Depois da trava de instância única: uma segunda instância não pode
            // apagar o `.new` de uma atualização em curso na primeira.
            updater::cleanup();
            heap::load(app.handle());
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

/// O usuário abriu o app de novo: traz a Janela principal de volta.
///
/// O aviso chega dentro de um `SendMessage` da outra instância, onde o Windows
/// recusa chamadas COM; criar o WebView2 ali (Hibernada) falharia. A thread
/// devolve a chamada ao loop de eventos, fora desse contexto.
fn show_from_another_instance(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || window::show(&handle));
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
