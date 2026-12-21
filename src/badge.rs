//! Badge: a forma como o Contador de não lidas aparece fora da página.
//!
//! Interface: [`report`] e [`clear`]. Por dentro, este módulo lembra o último
//! contador (repetições não fazem nada), decide os efeitos com [`transition`],
//! desenha o overlay 32×32 da barra de tarefas, pede atenção da janela e
//! publica `WinRustBadge` para o WinRust.

use std::sync::atomic::{AtomicU32, Ordering};
use tauri::AppHandle;

/// Valor de LAST antes de qualquer report.
const NEVER_REPORTED: u32 = u32::MAX;
static LAST: AtomicU32 = AtomicU32::new(NEVER_REPORTED);

/// Atualiza o Badge para `count`. Pode ser chamado de qualquer canal e
/// quantas vezes for: só uma mudança real produz efeito.
pub fn report(app: &AppHandle, count: u32) {
    let prev = LAST.swap(count, Ordering::SeqCst);
    let last = (prev != NEVER_REPORTED).then_some(prev);
    if let Some(effect) = transition(last, count) {
        apply(app, effect);
    }
}

/// Zera o Badge, por exemplo antes de Hibernar.
pub fn clear(app: &AppHandle) {
    report(app, 0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Effect {
    /// Desenha o overlay com `count` e publica para o WinRust. Com `flash`,
    /// pede atenção na barra de tarefas (só se a janela não estiver focada).
    Show { count: u32, flash: bool },
    /// Remove o overlay, cancela o pedido de atenção e zera o WinRust.
    Clear,
}

/// Regra do Badge: dado o último contador (`None` = nunca houve report) e o
/// novo, que efeito aplicar? `None` = nada a fazer.
///
/// - repetição → nada;
/// - zero → Clear (inclusive no primeiro report, para apagar um overlay que
///   tenha sobrado na barra de tarefas);
/// - pisca só quando o contador sobe: descer (leu no celular) não é novidade.
fn transition(last: Option<u32>, new: u32) -> Option<Effect> {
    if last == Some(new) {
        return None;
    }
    if new == 0 {
        return Some(Effect::Clear);
    }
    let flash = last.is_none_or(|prev| new > prev);
    Some(Effect::Show { count: new, flash })
}

fn apply(app: &AppHandle, effect: Effect) {
    #[cfg(windows)]
    {
        let Some(win) = crate::window::get(app) else {
            return;
        };
        let count = match effect {
            Effect::Show { count, flash } => {
                let _ = win.set_overlay_icon(Some(overlay_icon(count)));
                if flash && !win.is_focused().unwrap_or(false) {
                    let _ = win.request_user_attention(Some(tauri::UserAttentionType::Informational));
                }
                count
            }
            Effect::Clear => {
                let _ = win.set_overlay_icon(None);
                let _ = win.request_user_attention(None);
                0
            }
        };
        if let Ok(hwnd) = win.hwnd() {
            publish_winrust(hwnd.0, count);
        }
    }
    #[cfg(not(windows))]
    let _ = (app, effect);
}

#[cfg(windows)]
fn publish_winrust(hwnd: *mut std::ffi::c_void, count: u32) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostMessageW, RegisterWindowMessageW, RemovePropW, SetPropW, HWND_BROADCAST,
    };

    static PROP: OnceLock<Vec<u16>> = OnceLock::new();
    static MSG: OnceLock<u32> = OnceLock::new();

    let prop = PROP.get_or_init(|| "WinRustBadge\0".encode_utf16().collect());
    let msg = *MSG.get_or_init(|| {
        let name: Vec<u16> = "WinRustBadgeChanged\0".encode_utf16().collect();
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    });

    unsafe {
        if count > 0 {
            let _ = SetPropW(hwnd, prop.as_ptr(), count as usize as HANDLE);
        } else {
            let _ = RemovePropW(hwnd, prop.as_ptr());
        }
        if msg != 0 {
            let _ = PostMessageW(HWND_BROADCAST, msg, 0, 0);
        }
    }
}

// ---------------------------------------------------------------------------
// Overlay 32×32: círculo vermelho com anel branco e o contador em fonte 5×7.

const ICON: usize = 32;

#[cfg(windows)]
fn overlay_icon(count: u32) -> tauri::image::Image<'static> {
    tauri::image::Image::new_owned(overlay_rgba(count), ICON as u32, ICON as u32)
}

/// Texto do overlay: 1 a 9 como número, acima disso "9+".
fn overlay_label(count: u32) -> String {
    if count > 9 {
        "9+".to_string()
    } else {
        count.to_string()
    }
}

fn overlay_rgba(count: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; ICON * ICON * 4];
    let (cx, cy) = (15.5f32, 15.5f32);
    let (outer_r, inner_r) = (15.0f32, 12.6f32);

    for y in 0..ICON {
        for x in 0..ICON {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let dist = (dx * dx + dy * dy).sqrt();
            let px = &mut rgba[(y * ICON + x) * 4..][..4];
            if dist <= inner_r {
                px.copy_from_slice(&[229, 57, 53, 255]); // #E53935
            } else if dist <= outer_r {
                let edge = ((outer_r - dist).clamp(0.0, 1.0) * 255.0) as u8;
                let alpha = if dist < outer_r - 0.8 { 255 } else { edge };
                px.copy_from_slice(&[255, 255, 255, alpha]);
            }
        }
    }

    let chars: Vec<char> = overlay_label(count).chars().collect();
    let scale = if chars.len() == 1 { 2 } else { 1 };
    let (char_w, char_h) = (5 * scale, 7 * scale);
    let spacing = if chars.len() == 1 { 0 } else { 2 };
    let total_w = chars.len() * char_w + chars.len().saturating_sub(1) * spacing;
    let (start_x, start_y) = ((ICON - total_w) / 2, (ICON - char_h) / 2);

    for (ci, ch) in chars.iter().enumerate() {
        let ox = start_x + ci * (char_w + spacing);
        for (ry, row) in glyph(*ch).iter().enumerate() {
            for rx in 0..5 {
                if (row >> (4 - rx)) & 1 == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let (px, py) = (ox + rx * scale + sx, start_y + ry * scale + sy);
                        if px < ICON && py < ICON {
                            rgba[(py * ICON + px) * 4..][..4].copy_from_slice(&[255; 4]);
                        }
                    }
                }
            }
        }
    }
    rgba
}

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

#[cfg(test)]
mod tests {
    use super::*;

    // --- regra do Badge -----------------------------------------------------

    #[test]
    fn repeated_count_does_nothing() {
        assert_eq!(transition(Some(5), 5), None);
        assert_eq!(transition(Some(0), 0), None);
    }

    #[test]
    fn zero_clears() {
        assert_eq!(transition(Some(5), 0), Some(Effect::Clear));
    }

    #[test]
    fn first_report_shows_and_flashes() {
        assert_eq!(transition(None, 3), Some(Effect::Show { count: 3, flash: true }));
    }

    #[test]
    fn increase_flashes() {
        assert_eq!(transition(Some(2), 4), Some(Effect::Show { count: 4, flash: true }));
    }

    #[test]
    fn decrease_updates_without_flashing() {
        assert_eq!(transition(Some(5), 3), Some(Effect::Show { count: 3, flash: false }));
    }

    #[test]
    fn first_report_of_zero_clears_leftovers() {
        assert_eq!(transition(None, 0), Some(Effect::Clear));
    }

    // --- overlay ----------------------------------------------------------------

    #[test]
    fn label_caps_at_nine_plus() {
        assert_eq!(overlay_label(1), "1");
        assert_eq!(overlay_label(9), "9");
        assert_eq!(overlay_label(10), "9+");
        assert_eq!(overlay_label(4000), "9+");
    }

    #[test]
    fn overlay_is_red_disc_with_white_ring_and_transparent_corners() {
        let px = |rgba: &[u8], x: usize, y: usize| -> [u8; 4] {
            rgba[(y * ICON + x) * 4..][..4].try_into().unwrap()
        };
        let rgba = overlay_rgba(1);
        assert_eq!(rgba.len(), ICON * ICON * 4);
        assert_eq!(px(&rgba, 0, 0), [0, 0, 0, 0]);
        assert_eq!(px(&rgba, 16, 2), [255, 255, 255, 255]); // anel
        assert_eq!(px(&rgba, 6, 16), [229, 57, 53, 255]); // disco, fora do dígito
    }

    #[test]
    fn different_labels_render_different_pixels() {
        assert_ne!(overlay_rgba(1), overlay_rgba(7));
        assert_eq!(overlay_rgba(10), overlay_rgba(99)); // ambos "9+"
    }
}
