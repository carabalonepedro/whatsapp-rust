#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Manager, RunEvent, UserAttentionType, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;

const WHATSAPP_URL: &str = "https://web.whatsapp.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
const BROWSER_ARGS: &str = "--js-flags=--max-old-space-size=256 --disk-cache-size=52428800 --media-cache-size=26214400 --renderer-process-limit=1";

// Bridge Web Notifications API + unread badge observer (from document.title "(N) WhatsApp") to Windows native APIs
const WHATSAPP_BRIDGE_JS: &str = r#"(function() {
  if (window.__waNotifBridged) return;
  window.__waNotifBridged = true;

  function tauriInvoke(cmd, args) {
    try {
      if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === 'function') {
        return window.__TAURI_INTERNALS__.invoke(cmd, args || {}).catch(() => {});
      }
    } catch (_) {}
  }

  // 1. Native Windows Toast notifications bridge
  class NativeWhatsAppNotification extends EventTarget {
    constructor(title, options = {}) {
      super();
      this.title = String(title || 'WhatsApp');
      this.body = String(options.body || '');
      this.icon = options.icon || '';
      this.tag = options.tag || '';
      this.data = options.data;
      this.onclick = null;
      this.onclose = null;
      this.onerror = null;
      this.onshow = null;

      tauriInvoke('send_whatsapp_notification', {
        title: this.title,
        body: this.body
      });

      setTimeout(() => {
        if (typeof this.onshow === 'function') this.onshow(new Event('show'));
      }, 0);
    }

    close() {
      if (typeof this.onclose === 'function') this.onclose(new Event('close'));
    }

    static get permission() {
      return 'granted';
    }

    static requestPermission(cb) {
      if (typeof cb === 'function') cb('granted');
      return Promise.resolve('granted');
    }
  }

  try {
    Object.defineProperty(window, 'Notification', {
      value: NativeWhatsAppNotification,
      writable: true,
      configurable: true
    });
  } catch (_) {
    window.Notification = NativeWhatsAppNotification;
  }

  // 2. Windows Taskbar unread count badge synced with WhatsApp Web title "(3) WhatsApp"
  let lastCount = -1;
  function syncUnreadBadge() {
    const m = (document.title || '').match(/^\((\d+)\)/);
    const count = m ? parseInt(m[1], 10) : 0;
    if (count !== lastCount) {
      lastCount = count;
      tauriInvoke('set_whatsapp_badge', { count });
    }
  }

  function startTitleObserver() {
    syncUnreadBadge();
    const titleEl = document.querySelector('title');
    if (titleEl) {
      new MutationObserver(syncUnreadBadge).observe(titleEl, {
        subtree: true,
        characterData: true,
        childList: true
      });
    }
    setInterval(syncUnreadBadge, 1500);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', startTitleObserver, { once: true });
  } else {
    startTitleObserver();
  }
})();"#;

// Render a crisp 32x32 red circular badge with white border and unread count for Windows Taskbar overlay
fn render_badge_icon(count: u32) -> Image<'static> {
    const SIZE: usize = 32;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let cx = 15.5f32;
    let cy = 15.5f32;
    let outer_r = 15.0f32;
    let inner_r = 12.6f32;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = (y * SIZE + x) * 4;

            if dist <= inner_r {
                // Vivid red badge (#E53935)
                rgba[idx] = 229;
                rgba[idx + 1] = 57;
                rgba[idx + 2] = 53;
                rgba[idx + 3] = 255;
            } else if dist <= outer_r {
                // Crisp white ring so red pops against green WhatsApp icon
                let alpha = ((outer_r - dist).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[idx] = 255;
                rgba[idx + 1] = 255;
                rgba[idx + 2] = 255;
                rgba[idx + 3] = if dist < outer_r - 0.8 { 255 } else { alpha };
            }
        }
    }

    // 5x7 pixel font for digits 0-9 and '+'
    fn glyph(ch: char) -> [u8; 7] {
        match ch {
            '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
            '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
            '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
            '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
            '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
            '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
            '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
            '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
            '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
            '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
            '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
            _ => [0; 7],
        }
    }

    let label = if count > 9 {
        "9+".to_string()
    } else {
        count.to_string()
    };
    let chars: Vec<char> = label.chars().collect();
    let scale = if chars.len() == 1 { 2 } else { 1 };
    let char_w = 5 * scale;
    let char_h = 7 * scale;
    let spacing = if chars.len() == 1 { 0 } else { 2 };
    let total_w = chars.len() * char_w + (chars.len().saturating_sub(1)) * spacing;
    let start_x = (SIZE - total_w) / 2;
    let start_y = (SIZE - char_h) / 2;

    for (ci, ch) in chars.iter().enumerate() {
        let rows = glyph(*ch);
        let ox = start_x + ci * (char_w + spacing);
        for (ry, row) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (row >> (4 - rx)) & 1 == 1 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = ox + rx * scale + sx;
                            let py = start_y + ry * scale + sy;
                            if px < SIZE && py < SIZE {
                                let idx = (py * SIZE + px) * 4;
                                rgba[idx] = 255;
                                rgba[idx + 1] = 255;
                                rgba[idx + 2] = 255;
                                rgba[idx + 3] = 255;
                            }
                        }
                    }
                }
            }
        }
    }

    Image::new_owned(rgba, SIZE as u32, SIZE as u32)
}

#[cfg(windows)]
fn sync_winrust_badge(hwnd: *mut std::ffi::c_void, count: u32) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, RegisterWindowMessageW, RemovePropW, SetPropW, HWND_BROADCAST,
    };

    static WINRUST_PROP: OnceLock<Vec<u16>> = OnceLock::new();
    static WINRUST_MSG: OnceLock<u32> = OnceLock::new();

    let prop_name = WINRUST_PROP.get_or_init(|| "WinRustBadge\0".encode_utf16().collect());
    let msg = *WINRUST_MSG.get_or_init(|| {
        let msg_name: Vec<u16> = "WinRustBadgeChanged\0".encode_utf16().collect();
        unsafe { RegisterWindowMessageW(msg_name.as_ptr()) }
    });

    unsafe {
        if count > 0 {
            let _ = SetPropW(hwnd, prop_name.as_ptr(), count as usize as HANDLE);
        } else {
            let _ = RemovePropW(hwnd, prop_name.as_ptr());
        }
        if msg != 0 {
            let _ = PostMessageW(HWND_BROADCAST, msg, 0, 0);
        }
    }
}

fn apply_taskbar_badge(app: &AppHandle, count: u32) {
    if let Some(win) = app.get_webview_window("main") {
        #[cfg(windows)]
        {
            if count > 0 {
                let _ = win.set_overlay_icon(Some(render_badge_icon(count)));
                if !win.is_focused().unwrap_or(false) {
                    let _ = win.request_user_attention(Some(UserAttentionType::Informational));
                }
            } else {
                let _ = win.set_overlay_icon(None);
                let _ = win.request_user_attention(None);
            }

            if let Ok(hwnd) = win.hwnd() {
                sync_winrust_badge(hwnd.0, count);
            }
        }
    }
}

#[tauri::command]
fn set_whatsapp_badge(app: AppHandle, count: u32) {
    apply_taskbar_badge(&app, count);
}

#[tauri::command]
fn send_whatsapp_notification(app: AppHandle, title: String, body: String) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        if !win.is_focused().unwrap_or(false) {
            let _ = win.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
    let mut builder = app.notification().builder().title(title);
    if !body.is_empty() {
        builder = builder.body(body);
    }
    builder.show().map_err(|e| e.to_string())
}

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
        .user_agent(USER_AGENT)
        .initialization_script(WHATSAPP_BRIDGE_JS);

    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(BROWSER_ARGS);
    }

    if let Ok(win) = builder.build() {
        let win_clone = win.clone();
        win.on_window_event(move |event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = win_clone.hide();
            }
            WindowEvent::Focused(true) => {
                let _ = win_clone.request_user_attention(None);
            }
            _ => {}
        });
    }
}

fn hibernate_window(app: &AppHandle) {
    apply_taskbar_badge(app, 0);
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.destroy();
    }
}

fn main() {
    let test_notif = std::env::args().any(|a| a == "--test-notification");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            send_whatsapp_notification,
            set_whatsapp_badge
        ])
        .setup(move |app| {
            if test_notif {
                let res = app
                    .notification()
                    .builder()
                    .title("WhatsApp Lite")
                    .body("Notificações nativas do Windows ativas!")
                    .show();
                match res {
                    Ok(()) => {
                        println!("NOTIFICATION_OK");
                        app.handle().exit(0);
                    }
                    Err(e) => {
                        eprintln!("NOTIFICATION_ERR: {}", e);
                        app.handle().exit(1);
                    }
                }
                return Ok(());
            }

            let open_i = MenuItem::with_id(app, "open", "Abrir WhatsApp", true, None::<&str>)?;
            let test_i = MenuItem::with_id(
                app,
                "test-notif",
                "Testar notificação + badge",
                true,
                None::<&str>,
            )?;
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
            let menu = Menu::with_items(
                app,
                &[&open_i, &test_i, &hibernate_i, &reload_i, &quit_i],
            )?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("WhatsApp Lite")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => open_or_focus_window(app),
                    "test-notif" => {
                        apply_taskbar_badge(app, 3);
                        let _ = app
                            .notification()
                            .builder()
                            .title("WhatsApp Lite")
                            .body("Notificação nativa + badge na barra de tarefas ativos!")
                            .show();
                    }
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
