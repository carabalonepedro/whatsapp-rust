//! Identidade do app: nome, versão, repositório e artefato da Release.
//!
//! Tudo vem do Cargo.toml (e do `productName` do tauri.conf.json via
//! `package_info`), para nunca existir uma segunda cópia desses valores no código.

use tauri::{AppHandle, Runtime};

/// Versão em execução, a mesma do Cargo.toml (o tauri.conf.json herda dela).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Nome exibido ao usuário (`productName` do tauri.conf.json).
pub fn app_name<R: Runtime>(app: &AppHandle<R>) -> String {
    app.package_info().name.clone()
}

/// `(owner, repo)` no GitHub, derivado do campo `repository` do Cargo.toml.
pub fn github_repo() -> (&'static str, &'static str) {
    parse_github_repo(REPOSITORY)
        .expect("Cargo.toml precisa de repository = \"https://github.com/<owner>/<repo>\"")
}

/// Nome do executável publicado em cada Release.
pub fn release_asset() -> String {
    format!("{}.exe", env!("CARGO_PKG_NAME"))
}

fn parse_github_repo(url: &str) -> Option<(&str, &str)> {
    let path = url.strip_prefix("https://github.com/")?;
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = path.split_once('/')?;
    (!owner.is_empty() && !repo.is_empty() && !repo.contains('/')).then_some((owner, repo))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_repository_is_a_github_repo() {
        assert_eq!(github_repo(), ("carabalonepedro", "whatsapp-rust"));
    }

    #[test]
    fn parses_common_url_shapes() {
        assert_eq!(parse_github_repo("https://github.com/a/b"), Some(("a", "b")));
        assert_eq!(parse_github_repo("https://github.com/a/b/"), Some(("a", "b")));
        assert_eq!(parse_github_repo("https://github.com/a/b.git"), Some(("a", "b")));
    }

    #[test]
    fn rejects_non_repo_urls() {
        assert_eq!(parse_github_repo("https://gitlab.com/a/b"), None);
        assert_eq!(parse_github_repo("https://github.com/a"), None);
        assert_eq!(parse_github_repo("https://github.com/a/b/tree/main"), None);
    }

    #[test]
    fn release_asset_matches_the_release_workflow() {
        assert_eq!(release_asset(), "whatsapp-rust.exe");
    }
}
