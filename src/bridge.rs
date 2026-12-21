//! Bridge: o script injetado no WhatsApp Web e o lado Rust do contrato com ele.
//!
//! O JS fica em `src/bridge/*.js` (lint e testes próprios, `bun test`). Aqui
//! ficam os dois comandos IPC que ele chama e a leitura do título que ele
//! escreve: tudo que cruza entre a página e o app passa por este módulo.

use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

use crate::{badge, window};

/// Script completo do Bridge: `unread.js` + `whatsapp.js` num mesmo escopo,
/// para `readUnreadCount` não vazar como global da página.
pub const SCRIPT: &str = concat!(
    "(() => {\n",
    include_str!("bridge/unread.js"),
    "\n",
    include_str!("bridge/whatsapp.js"),
    "\n})();\n"
);

/// Marca o fim do título escrito pelo Bridge (U+2063, invisível).
/// Título sem esse marcador foi escrito pelo próprio WhatsApp e é ignorado.
const TITLE_MARKER: char = '\u{2063}';

/// Canal (b): `on_document_title_changed` da Janela principal.
pub fn on_title_changed(app: &AppHandle, title: &str) {
    if let Some(count) = parse_bridge_title(title) {
        badge::report(app, count);
    }
}

/// Canal (a): IPC.
#[tauri::command]
pub fn set_whatsapp_badge(app: AppHandle, count: u32) {
    badge::report(&app, count);
}

#[tauri::command]
pub fn send_whatsapp_notification(app: AppHandle, title: String, body: String) -> Result<(), String> {
    if let Some(win) = window::get(&app) {
        if !win.is_focused().unwrap_or(false) {
            let _ = win.request_user_attention(Some(tauri::UserAttentionType::Informational));
        }
    }
    let mut builder = app.notification().builder().title(title);
    if !body.is_empty() {
        builder = builder.body(body);
    }
    builder.show().map_err(|e| e.to_string())
}

/// Lê o Contador de não lidas de um título escrito pelo Bridge:
/// `"(5) WhatsApp\u{2063}"` → `Some(5)`, `"WhatsApp\u{2063}"` → `Some(0)`,
/// título sem marcador → `None`.
fn parse_bridge_title(title: &str) -> Option<u32> {
    let text = title.strip_suffix(TITLE_MARKER)?.trim_start();
    let count = text
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(')'))
        .and_then(|(n, _)| n.parse().ok())
        .unwrap_or(0);
    Some(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_count_from_bridge_title() {
        assert_eq!(parse_bridge_title("(5) WhatsApp\u{2063}"), Some(5));
        assert_eq!(parse_bridge_title("(120) WhatsApp Business\u{2063}"), Some(120));
    }

    #[test]
    fn bridge_title_without_count_means_zero() {
        assert_eq!(parse_bridge_title("WhatsApp\u{2063}"), Some(0));
    }

    #[test]
    fn native_title_is_ignored() {
        assert_eq!(parse_bridge_title("(3) WhatsApp"), None);
        assert_eq!(parse_bridge_title("WhatsApp"), None);
    }

    #[test]
    fn marker_matches_the_js_side() {
        assert!(SCRIPT.contains("const TITLE_MARKER = '\\u2063';"));
        assert_eq!(TITLE_MARKER, '\u{2063}');
    }

    #[test]
    fn script_defines_reader_before_bridge_uses_it() {
        let def = SCRIPT.find("function readUnreadCount(doc)").unwrap();
        let usage = SCRIPT.find("readUnreadCount(document)").unwrap();
        assert!(def < usage);
    }
}
