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
#[cfg(any(windows, test))]
const TWITTER_EXE: &str = "twitter-rust.exe";

#[derive(Debug, PartialEq, Eq)]
enum Destination {
    /// A própria Janela principal.
    Inside,
    /// O app de Twitter ou o programa padrão do Windows.
    Outside,
    /// Lugar nenhum: o link é descartado.
    Nowhere,
}

/// Navegação da própria janela. `true` = pode seguir dentro do app.
pub fn on_navigation(url: &Url) -> bool {
    let destination = destination(url);
    if destination == Destination::Outside {
        open(url);
    }
    destination == Destination::Inside
}

/// Pedido de nova janela (`target="_blank"`, `window.open`). O app só tem uma
/// janela, então o pedido vai para o navegador ou é descartado.
pub fn on_new_window(url: &Url) {
    if destination(url) == Destination::Outside {
        open(url);
    }
}

fn destination(url: &Url) -> Destination {
    match url.scheme() {
        "https" if is_whatsapp(url) => Destination::Inside,
        "http" | "https" => Destination::Outside,
        "mailto" | "tel" if is_shell_safe(url) => Destination::Outside,
        "blob" if Url::parse(url.path()).is_ok_and(|inner| is_whatsapp(&inner)) => {
            Destination::Inside
        }
        "about" if url.path() == "blank" => Destination::Inside,
        _ => Destination::Nowhere,
    }
}

/// Exatamente a origem `https://web.whatsapp.com`.
fn is_whatsapp(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some(WHATSAPP_HOST) && url.port().is_none()
}

/// `mailto:` e `tel:` chegam ao programa padrão pela linha de comando, e o
/// parser de URL não escapa aspas nem espaços neles (em http, sim).
fn is_shell_safe(url: &Url) -> bool {
    url.as_str()
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c))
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
    let exe = std::ffi::OsString::from_wide(&value[..len]).into_string().ok()?;
    if !is_twitter_app_path(&exe) {
        eprintln!("caminho do app de Twitter no registro recusado; usando o navegador");
        return None;
    }
    let exe = PathBuf::from(exe);
    // O app pode ter sido apagado sem limpar o registro.
    exe.is_file().then_some(exe)
}

/// O valor do registro tem a cara de um twitter-rust.exe local?
///
/// Qualquer programa do mesmo usuário consegue trocar esse valor, então ele não
/// é confiável. Esta checagem não impede quem também pode gravar arquivos na
/// pasta do usuário; ela só evita que o link vá para outro programa
/// (`mshta.exe`, `cmd.exe`...) ou para um caminho de rede. O twitter-rust é um
/// executável avulso que se registra de onde estiver, então não há pasta fixa
/// para conferir.
#[cfg(any(windows, test))]
fn is_twitter_app_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    // Só `X:\...`: sem UNC (`\\servidor`), `\\?\`, `\\.\` nem caminho relativo.
    let local = bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\';
    if !local || path.contains('/') || path[2..].contains(':') {
        return false;
    }
    let mut parts = path[3..].split('\\');
    let name = parts.next_back();
    parts.all(|part| !part.is_empty() && part != "." && part != "..")
        && name.is_some_and(|name| name.eq_ignore_ascii_case(TWITTER_EXE))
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

    fn to(url: &str) -> Destination {
        destination(&url.parse().unwrap())
    }

    fn external(url: &str) -> bool {
        to(url) == Destination::Outside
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
        assert_eq!(to("https://web.whatsapp.com/"), Destination::Inside);
        assert_eq!(to("https://web.whatsapp.com:443/send?phone=1"), Destination::Inside);
        assert_eq!(to("blob:https://web.whatsapp.com/abc"), Destination::Inside);
        assert_eq!(to("about:blank"), Destination::Inside);
    }

    #[test]
    fn lookalike_hosts_are_external() {
        assert!(external("https://web.whatsapp.com.evil.test/"));
        assert!(external("https://web.whatsapp.com@evil.test/"));
        assert!(external("http://web.whatsapp.com/"));
        assert!(external("https://web.whatsapp.com:8443/"));
        assert_eq!(to("blob:https://evil.test/abc"), Destination::Nowhere);
    }

    #[test]
    fn mail_and_phone_links_cannot_inject_arguments() {
        assert!(external("mailto:a@example.com?subject=Oi%20tudo%20bem"));
        for url in ["mailto:a@b.c\" /x", "mailto:a b", "tel:1\" /x", "mailto:a|b", "tel:1^2"] {
            assert_eq!(to(url), Destination::Nowhere, "{url}");
        }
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
    fn twitter_app_path_must_be_a_local_twitter_rust_exe() {
        for ok in [
            r"C:\Users\Ana\Downloads\twitter-rust.exe",
            r"D:\Programas portáteis\X Rust\Twitter-Rust.EXE",
            r"E:\twitter-rust.exe",
        ] {
            assert!(is_twitter_app_path(ok), "{ok}");
        }
        for bad in [
            r"C:\Windows\System32\mshta.exe",
            r"C:\Windows\System32\cmd.exe",
            r"C:\x\twitter-rust.exe.bat",
            r"C:\x\twitter-rust.exe:payload",
            r"C:\x\twitter-rust.exe\",
            r"\\servidor\share\twitter-rust.exe",
            r"\\?\UNC\servidor\share\twitter-rust.exe",
            r"\\?\C:\x\twitter-rust.exe",
            r"\\.\C:\x\twitter-rust.exe",
            r"C:twitter-rust.exe",
            r"twitter-rust.exe",
            r"..\twitter-rust.exe",
            r"C:\x\..\twitter-rust.exe",
            r"C:\x\.\twitter-rust.exe",
            r"C:\x\\twitter-rust.exe",
            r"C:/x/twitter-rust.exe",
            "",
        ] {
            assert!(!is_twitter_app_path(bad), "{bad}");
        }
    }

    #[test]
    fn dangerous_schemes_never_reach_the_shell() {
        for url in ["file:///C:/Windows/System32/calc.exe", "ms-msdt:/id", "javascript:alert(1)"] {
            assert_eq!(to(url), Destination::Nowhere, "{url}");
        }
    }
}
