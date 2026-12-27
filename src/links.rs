//! Links: decide o que fica na Janela principal, o que vai para o app de Twitter
//! e o que vai para o navegador padrão do Windows.
//!
//! Os links chegam em mensagens de terceiros, então só esquemas conhecidos são
//! entregues ao Windows. Qualquer outro (`file:`, `ms-msdt:`...) é descartado,
//! porque o ShellExecute abriria programas.

use std::path::PathBuf;
use tauri::Url;

const WHATSAPP_HOST: &str = "web.whatsapp.com";

/// Hosts que o app de Twitter (twitter-rust) sabe abrir.
const TWITTER_HOSTS: [&str; 6] = [
    "x.com",
    "www.x.com",
    "mobile.x.com",
    "twitter.com",
    "www.twitter.com",
    "mobile.twitter.com",
];
#[cfg(windows)]
const TWITTER_EXE: &str = "twitter-rust.exe";

/// Navegação da própria janela. `true` = pode seguir dentro do app.
pub fn on_navigation(url: &Url) -> bool {
    if !is_external(url) {
        return true;
    }
    open(url);
    false
}

/// Pedido de nova janela (`target="_blank"`, `window.open`). O app só tem uma
/// janela, então o pedido vai para o navegador ou é descartado.
pub fn on_new_window(url: &Url) {
    if is_external(url) {
        open(url);
    }
}

/// Endereço que deve abrir fora do app?
fn is_external(url: &Url) -> bool {
    match url.scheme() {
        "http" | "https" => url.host_str() != Some(WHATSAPP_HOST),
        "mailto" | "tel" => true,
        _ => false,
    }
}

/// Post ou perfil do Twitter/X?
fn is_twitter(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| TWITTER_HOSTS.contains(&host))
}

/// Links do Twitter vão para o app de Twitter; se ele não estiver instalado ou
/// não abrir, vão para o navegador, como todos os outros.
fn open(url: &Url) {
    if is_twitter(url) && open_in(twitter_app(), url) {
        return;
    }
    browse(url);
}

/// Abre `url` no programa `app`. `false` = não há programa ou ele não abriu.
fn open_in(app: Option<PathBuf>, url: &Url) -> bool {
    app.is_some_and(|exe| std::process::Command::new(exe).arg(url.as_str()).spawn().is_ok())
}

/// Onde está o app de Twitter. Ele se registra em "App Paths" (a lista de
/// programas do Windows, por usuário) sempre que abre.
#[cfg(windows)]
fn twitter_app() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

    let key = format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{TWITTER_EXE}");
    let key: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
    let mut value = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&value) as u32;
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if code != 0 {
        return None;
    }
    let len = value.iter().position(|&c| c == 0)?;
    let exe = PathBuf::from(std::ffi::OsString::from_wide(&value[..len]));
    // O app pode ter sido apagado sem limpar o registro.
    (exe.is_absolute() && exe.is_file()).then_some(exe)
}

#[cfg(not(windows))]
fn twitter_app() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
fn browse(url: &Url) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (verb, target) = (wide("open"), wide(url.as_str()));
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    // ShellExecute devolve um valor > 32 quando dá certo.
    if code <= 32 {
        eprintln!("falha ao abrir link no navegador (código {code})");
    }
}

#[cfg(not(windows))]
fn browse(_url: &Url) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn external(url: &str) -> bool {
        is_external(&url.parse().unwrap())
    }

    #[test]
    fn web_links_open_outside() {
        assert!(external("https://example.com/a?b=c"));
        assert!(external("http://example.com"));
        assert!(external("https://faq.whatsapp.com/"));
        assert!(external("mailto:a@example.com"));
        assert!(external("tel:+5561999999999"));
    }

    #[test]
    fn whatsapp_web_stays_inside() {
        assert!(!external("https://web.whatsapp.com/"));
        assert!(!external("https://web.whatsapp.com/send?phone=1"));
        assert!(!external("blob:https://web.whatsapp.com/abc"));
        assert!(!external("about:blank"));
    }

    #[test]
    fn lookalike_hosts_are_external() {
        assert!(external("https://web.whatsapp.com.evil.test/"));
        assert!(external("https://web.whatsapp.com@evil.test/"));
    }

    #[test]
    fn only_the_x_site_goes_to_the_twitter_app() {
        let twitter = |url: &str| is_twitter(&url.parse().unwrap());
        assert!(twitter("https://x.com/jack/status/20?s=20"));
        assert!(twitter("https://twitter.com/jack"));
        assert!(twitter("http://mobile.twitter.com/jack"));
        assert!(!twitter("https://netflix.com/"));
        assert!(!twitter("https://x.com.evil.test/"));
        assert!(!twitter("https://x.com@evil.test/"));
    }

    #[test]
    fn missing_twitter_app_falls_back() {
        let url = "https://x.com/jack".parse().unwrap();
        assert!(!open_in(None, &url));
        assert!(!open_in(Some(PathBuf::from("C:\\nao\\existe\\twitter-rust.exe")), &url));
    }

    #[test]
    fn dangerous_schemes_never_reach_the_shell() {
        assert!(!external("file:///C:/Windows/System32/calc.exe"));
        assert!(!external("ms-msdt:/id"));
        assert!(!external("javascript:alert(1)"));
    }
}
