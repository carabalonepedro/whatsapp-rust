//! Atualização pelo GitHub Releases.
//!
//! Interface: [`check`] (item do tray) e [`cleanup`] (início do app).
//! Por dentro, três partes, cada uma testável sozinha:
//! - [`plan`]: compara a Release com a versão em execução (puro);
//! - [`verify`] + [`swap_exe`]: confere o SHA-256 e faz a Troca do executável;
//! - [`run`]: o fluxo, que fala com o mundo por dois seams:
//!   [`ReleaseFeed`] (GitHub de verdade / Release falsa) e
//!   [`Prompt`] (MessageBox / respostas roteirizadas).

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::AppHandle;

use crate::identity;

const SUMS_ASSET: &str = "SHA256SUMS.txt";

static CHECKING: AtomicBool = AtomicBool::new(false);

/// Apaga sobras `.old`/`.new` de uma Troca do executável anterior.
pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(sibling(&exe, "old"));
        let _ = fs::remove_file(sibling(&exe, "new"));
    }
}

/// Verifica (em segundo plano) se há Release nova e, se o usuário aceitar,
/// troca o executável e reinicia. Cliques repetidos durante a checagem são ignorados.
pub fn check(app: &AppHandle) {
    if CHECKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    let title = format!("{} - Atualização", identity::app_name(&app));
    tauri::async_runtime::spawn(async move {
        let prompt = MessageBoxPrompt { title };
        let result = async {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let current = semver::Version::parse(identity::VERSION).map_err(|e| e.to_string())?;
            let feed = GitHubFeed::new()?;
            run(&feed, &prompt, &current, &identity::release_asset(), &exe).await
        }
        .await;
        CHECKING.store(false, Ordering::SeqCst);
        match result {
            Ok(Outcome::Restart(exe)) => {
                // Solta a trava de instância única antes de abrir a versão nova;
                // senão ela acharia esta ainda rodando e se fecharia. A trava
                // pertence à thread principal.
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    tauri_plugin_single_instance::destroy(&handle);
                    let _ = std::process::Command::new(exe).spawn();
                    handle.exit(0);
                });
            }
            Ok(Outcome::Nothing) => {}
            Err(err) => prompt.error(&format!(
                "Não foi possível verificar ou baixar atualização:\n\n{err}"
            )),
        }
    });
}

// ---------------------------------------------------------------------------
// Seams

#[derive(Debug, Clone, Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// De onde vêm as Releases.
trait ReleaseFeed {
    async fn latest(&self) -> Result<Release, String>;
    async fn download(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// Como o fluxo fala com o usuário.
trait Prompt {
    fn info(&self, body: &str);
    fn error(&self, body: &str);
    fn confirm(&self, body: &str) -> bool;
}

struct GitHubFeed {
    client: reqwest::Client,
    latest_url: String,
}

impl GitHubFeed {
    fn new() -> Result<Self, String> {
        let (owner, repo) = identity::github_repo();
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .user_agent(format!("{repo}/{}", identity::VERSION))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            latest_url: format!("https://api.github.com/repos/{owner}/{repo}/releases/latest"),
        })
    }
}

impl ReleaseFeed for GitHubFeed {
    async fn latest(&self) -> Result<Release, String> {
        let resp = self
            .client
            .get(&self.latest_url)
            .send()
            .await
            .map_err(|e| format!("Erro de rede ao consultar GitHub: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("GitHub retornou HTTP {}", resp.status()));
        }
        resp.json()
            .await
            .map_err(|e| format!("Erro ao ler resposta do GitHub: {e}"))
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        let bytes = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Erro ao baixar {url}: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Falha HTTP no download: {e}"))?
            .bytes()
            .await
            .map_err(|e| format!("Erro ao ler arquivo baixado: {e}"))?;
        Ok(bytes.to_vec())
    }
}

struct MessageBoxPrompt {
    title: String,
}

impl Prompt for MessageBoxPrompt {
    fn info(&self, body: &str) {
        message_box(&self.title, body, MessageKind::Info);
    }
    fn error(&self, body: &str) {
        message_box(&self.title, body, MessageKind::Error);
    }
    fn confirm(&self, body: &str) -> bool {
        message_box(&self.title, body, MessageKind::YesNo)
    }
}

enum MessageKind {
    Info,
    Error,
    YesNo,
}

#[cfg(windows)]
fn message_box(title: &str, body: &str, kind: MessageKind) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_YESNO,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let (t, b) = (wide(title), wide(body));
    let style = match kind {
        MessageKind::Info => MB_OK | MB_ICONINFORMATION,
        MessageKind::Error => MB_OK | MB_ICONERROR,
        MessageKind::YesNo => MB_YESNO | MB_ICONQUESTION,
    };
    unsafe { MessageBoxW(std::ptr::null_mut(), b.as_ptr(), t.as_ptr(), style) == IDYES }
}

#[cfg(not(windows))]
fn message_box(_title: &str, _body: &str, _kind: MessageKind) -> bool {
    false
}

// ---------------------------------------------------------------------------
// Fluxo

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Nothing,
    /// Executável trocado; reinicie a partir deste caminho.
    Restart(PathBuf),
}

async fn run(
    feed: &impl ReleaseFeed,
    prompt: &impl Prompt,
    current: &semver::Version,
    asset: &str,
    exe: &Path,
) -> Result<Outcome, String> {
    let release = feed.latest().await?;
    match plan(&release, current, asset)? {
        Plan::UpToDate => {
            prompt.info(&format!("Você já está na versão mais recente (v{current})."));
            Ok(Outcome::Nothing)
        }
        Plan::MissingAsset => Err(format!(
            "A release {} foi encontrada, mas {asset} e {SUMS_ASSET} ainda não foram publicados.",
            release.tag_name
        )),
        Plan::Available { exe_url, sums_url } => {
            let ask = format!(
                "Nova versão {} disponível (atual: v{current}).\n\nDeseja baixar e atualizar automaticamente agora?",
                release.tag_name
            );
            if !prompt.confirm(&ask) {
                return Ok(Outcome::Nothing);
            }
            let sums = feed.download(&sums_url).await?;
            let bytes = feed.download(&exe_url).await?;
            verify(&bytes, &String::from_utf8_lossy(&sums), asset)?;
            swap_exe(exe, &bytes)?;
            Ok(Outcome::Restart(exe.to_path_buf()))
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Plan {
    UpToDate,
    MissingAsset,
    Available { exe_url: String, sums_url: String },
}

/// Plano de atualização: puro, sem rede nem disco.
fn plan(release: &Release, current: &semver::Version, asset: &str) -> Result<Plan, String> {
    let tag = release.tag_name.trim().trim_start_matches(['v', 'V']);
    let latest = semver::Version::parse(tag)
        .map_err(|e| format!("Tag de release inválida {:?}: {e}", release.tag_name))?;
    if latest <= *current {
        return Ok(Plan::UpToDate);
    }
    let url_of = |name: &str| {
        release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(name))
            .map(|a| a.browser_download_url.clone())
    };
    Ok(match (url_of(asset), url_of(SUMS_ASSET)) {
        (Some(exe_url), Some(sums_url)) => Plan::Available { exe_url, sums_url },
        _ => Plan::MissingAsset,
    })
}

/// Confere `bytes` contra a linha de `asset` no SHA256SUMS.txt
/// (formato `sha256sum`: `<hex>  <nome>`).
fn verify(bytes: &[u8], sums: &str, asset: &str) -> Result<(), String> {
    let expected = sums
        .lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(_, name)| name.trim().trim_start_matches('*').eq_ignore_ascii_case(asset))
        .map(|(hash, _)| hash.trim().to_ascii_lowercase())
        .ok_or_else(|| format!("{SUMS_ASSET} não lista {asset}."))?;
    let actual: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "O arquivo baixado não confere com o {SUMS_ASSET} (download corrompido?)."
        ))
    }
}

/// Troca do executável: grava `.new`, move o atual para `.old`, ativa o novo.
/// Se algum passo falhar, desfaz e deixa `exe` como estava.
fn swap_exe(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let new = sibling(exe, "new");
    let old = sibling(exe, "old");

    fs::write(&new, bytes).map_err(|e| format!("Erro ao gravar novo executável: {e}"))?;
    let _ = fs::remove_file(&old);

    if let Err(e) = fs::rename(exe, &old) {
        let _ = fs::remove_file(&new);
        return Err(format!("Não foi possível substituir o executável atual: {e}"));
    }
    if let Err(e) = fs::rename(&new, exe) {
        let _ = fs::rename(&old, exe);
        let _ = fs::remove_file(&new);
        return Err(format!("Erro ao ativar nova versão: {e}"));
    }
    Ok(())
}

/// `app.exe` → `app.exe.<ext>`.
fn sibling(path: &Path, ext: &str) -> PathBuf {
    let mut s: OsString = path.as_os_str().to_owned();
    s.push(".");
    s.push(ext);
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const ASSET: &str = "whatsapp-rust.exe";

    fn v(s: &str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    fn sha_hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn release(tag: &str, assets: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            assets: assets
                .iter()
                .map(|n| Asset { name: (*n).into(), browser_download_url: format!("https://dl/{n}") })
                .collect(),
        }
    }

    // --- plan -----------------------------------------------------------------

    #[test]
    fn plan_same_or_older_is_up_to_date() {
        let r = release("v1.1.0", &[ASSET, SUMS_ASSET]);
        assert_eq!(plan(&r, &v("1.1.0"), ASSET), Ok(Plan::UpToDate));
        assert_eq!(plan(&r, &v("1.2.0"), ASSET), Ok(Plan::UpToDate));
    }

    #[test]
    fn plan_newer_with_both_assets_is_available() {
        let r = release("v1.2.0", &[ASSET, SUMS_ASSET]);
        assert_eq!(
            plan(&r, &v("1.1.0"), ASSET),
            Ok(Plan::Available {
                exe_url: format!("https://dl/{ASSET}"),
                sums_url: format!("https://dl/{SUMS_ASSET}"),
            })
        );
    }

    #[test]
    fn plan_newer_without_checksum_is_missing_asset() {
        let r = release("v1.2.0", &[ASSET]);
        assert_eq!(plan(&r, &v("1.1.0"), ASSET), Ok(Plan::MissingAsset));
    }

    #[test]
    fn plan_release_beats_its_own_prerelease() {
        let r = release("v1.2.0", &[ASSET, SUMS_ASSET]);
        assert!(matches!(plan(&r, &v("1.2.0-rc.1"), ASSET), Ok(Plan::Available { .. })));
        let pre = release("v1.2.0-rc.1", &[ASSET, SUMS_ASSET]);
        assert_eq!(plan(&pre, &v("1.2.0"), ASSET), Ok(Plan::UpToDate));
    }

    #[test]
    fn plan_rejects_garbage_tag() {
        assert!(plan(&release("latest", &[]), &v("1.0.0"), ASSET).is_err());
    }

    // --- verify ---------------------------------------------------------------

    #[test]
    fn verify_accepts_matching_hash_in_sha256sum_format() {
        let sums = format!("{}  {ASSET}\r\n", sha_hex(b"MZ-new"));
        assert_eq!(verify(b"MZ-new", &sums, ASSET), Ok(()));
    }

    #[test]
    fn verify_rejects_mismatch_and_missing_line() {
        let sums = format!("{}  {ASSET}\n", sha_hex(b"other"));
        assert!(verify(b"MZ-new", &sums, ASSET).is_err());
        assert!(verify(b"MZ-new", "", ASSET).is_err());
    }

    // --- swap_exe -------------------------------------------------------------

    #[test]
    fn swap_replaces_exe_and_keeps_old() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        fs::write(&exe, b"old").unwrap();

        swap_exe(&exe, b"new").unwrap();

        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(fs::read(sibling(&exe, "old")).unwrap(), b"old");
        assert!(!sibling(&exe, "new").exists());
    }

    #[test]
    fn swap_failure_leaves_exe_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        fs::write(&exe, b"old").unwrap();
        // `.old` ocupado por uma pasta não vazia: o rename do atual falha.
        let blocker = sibling(&exe, "old");
        fs::create_dir(&blocker).unwrap();
        fs::write(blocker.join("x"), b"x").unwrap();

        assert!(swap_exe(&exe, b"new").is_err());

        assert_eq!(fs::read(&exe).unwrap(), b"old");
        assert!(!sibling(&exe, "new").exists());
    }

    // --- run (com adapters falsos) --------------------------------------------

    struct FakeFeed {
        release: Release,
        files: Vec<(String, Vec<u8>)>,
    }

    impl ReleaseFeed for FakeFeed {
        async fn latest(&self) -> Result<Release, String> {
            Ok(self.release.clone())
        }
        async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
            self.files
                .iter()
                .find(|(u, _)| u == url)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| format!("404 {url}"))
        }
    }

    #[derive(Default)]
    struct ScriptedPrompt {
        answer: bool,
        seen: RefCell<Vec<String>>,
    }

    impl Prompt for ScriptedPrompt {
        fn info(&self, body: &str) {
            self.seen.borrow_mut().push(format!("info: {body}"));
        }
        fn error(&self, body: &str) {
            self.seen.borrow_mut().push(format!("error: {body}"));
        }
        fn confirm(&self, body: &str) -> bool {
            self.seen.borrow_mut().push(format!("confirm: {body}"));
            self.answer
        }
    }

    fn feed_for(new_exe: &[u8], sums: String) -> FakeFeed {
        FakeFeed {
            release: release("v9.0.0", &[ASSET, SUMS_ASSET]),
            files: vec![
                (format!("https://dl/{ASSET}"), new_exe.to_vec()),
                (format!("https://dl/{SUMS_ASSET}"), sums.into_bytes()),
            ],
        }
    }

    fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tauri::async_runtime::block_on(f)
    }

    #[test]
    fn run_accepted_update_swaps_and_asks_for_restart() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(ASSET);
        fs::write(&exe, b"old").unwrap();
        let feed = feed_for(b"new", format!("{}  {ASSET}", sha_hex(b"new")));
        let prompt = ScriptedPrompt { answer: true, ..Default::default() };

        let out = block_on(run(&feed, &prompt, &v("1.0.0"), ASSET, &exe));

        assert_eq!(out, Ok(Outcome::Restart(exe.clone())));
        assert_eq!(fs::read(&exe).unwrap(), b"new");
    }

    #[test]
    fn run_declined_update_touches_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(ASSET);
        fs::write(&exe, b"old").unwrap();
        let feed = feed_for(b"new", format!("{}  {ASSET}", sha_hex(b"new")));
        let prompt = ScriptedPrompt { answer: false, ..Default::default() };

        let out = block_on(run(&feed, &prompt, &v("1.0.0"), ASSET, &exe));

        assert_eq!(out, Ok(Outcome::Nothing));
        assert_eq!(fs::read(&exe).unwrap(), b"old");
    }

    #[test]
    fn run_tampered_download_is_refused_before_swap() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join(ASSET);
        fs::write(&exe, b"old").unwrap();
        let feed = feed_for(b"evil", format!("{}  {ASSET}", sha_hex(b"new")));
        let prompt = ScriptedPrompt { answer: true, ..Default::default() };

        assert!(block_on(run(&feed, &prompt, &v("1.0.0"), ASSET, &exe)).is_err());
        assert_eq!(fs::read(&exe).unwrap(), b"old");
    }

    #[test]
    fn run_up_to_date_informs_user() {
        let dir = tempfile::tempdir().unwrap();
        let feed = feed_for(b"", String::new());
        let prompt = ScriptedPrompt::default();

        let out = block_on(run(&feed, &prompt, &v("9.0.0"), ASSET, &dir.path().join(ASSET)));

        assert_eq!(out, Ok(Outcome::Nothing));
        assert!(prompt.seen.borrow()[0].starts_with("info: Você já está"));
    }
}
