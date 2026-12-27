//! Teto de memória: o limite do heap JavaScript do WebView2 e o que fazer
//! quando ele estoura.
//!
//! Interface: [`load`] (início do app), [`cap_mb`] (teto em vigor) e
//! [`on_renderer_exit`] (decide a recuperação). O teto começa baixo para poupar
//! RAM; se a página morrer por falta de memória, sobe um degrau e o novo valor
//! fica salvo, para a mesma queda não se repetir na próxima abertura.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Degraus do teto, em MB. É um limite, não uma reserva: subir só custa RAM
/// quando a página realmente precisa dela.
const STEPS_MB: [u32; 4] = [256, 512, 1024, 2048];

/// Reinícios sem subir o teto tolerados dentro de [`RESTART_WINDOW`].
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(5 * 60);

static CAP_MB: AtomicU32 = AtomicU32::new(STEPS_MB[0]);
static RESTARTS: Mutex<Vec<Instant>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    /// Recriar a janela com o teto novo (já em vigor), em MB.
    Raised(u32),
    /// Recriar a janela com o mesmo teto.
    Restart,
    /// Quedas demais em pouco tempo: deixar a página de erro na tela.
    GiveUp,
}

/// Teto em vigor, em MB.
pub fn cap_mb() -> u32 {
    CAP_MB.load(Ordering::SeqCst)
}

/// Lê o teto aprendido em execuções anteriores.
pub fn load(app: &AppHandle) {
    let saved = file(app).and_then(|p| fs::read_to_string(p).ok());
    CAP_MB.store(parse(saved.as_deref()), Ordering::SeqCst);
}

/// A página morreu. Decide como recuperar e, se for o caso, sobe e salva o teto.
pub fn on_renderer_exit(app: &AppHandle, out_of_memory: bool) -> Recovery {
    let mut restarts = RESTARTS.lock().unwrap_or_else(|e| e.into_inner());
    restarts.retain(|t| t.elapsed() < RESTART_WINDOW);
    let recovery = decide(cap_mb(), out_of_memory, restarts.len());
    match recovery {
        Recovery::Raised(mb) => {
            CAP_MB.store(mb, Ordering::SeqCst);
            if let Err(e) = save(app, mb) {
                eprintln!("falha ao salvar o Teto de memória: {e}");
            }
        }
        Recovery::Restart => restarts.push(Instant::now()),
        Recovery::GiveUp => {}
    }
    recovery
}

fn decide(cap: u32, out_of_memory: bool, recent_restarts: usize) -> Recovery {
    if out_of_memory {
        if let Some(next) = STEPS_MB.into_iter().find(|&step| step > cap) {
            return Recovery::Raised(next);
        }
    }
    if recent_restarts < MAX_RESTARTS {
        Recovery::Restart
    } else {
        Recovery::GiveUp
    }
}

/// Só aceita um dos degraus: arquivo ausente ou inválido volta ao primeiro.
fn parse(saved: Option<&str>) -> u32 {
    saved
        .and_then(|s| s.trim().parse().ok())
        .filter(|mb| STEPS_MB.contains(mb))
        .unwrap_or(STEPS_MB[0])
}

fn file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("heap-cap-mb.txt"))
}

fn save(app: &AppHandle, mb: u32) -> std::io::Result<()> {
    let path = file(app).ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, mb.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_memory_climbs_one_step_at_a_time() {
        assert_eq!(decide(256, true, 0), Recovery::Raised(512));
        assert_eq!(decide(512, true, 0), Recovery::Raised(1024));
        assert_eq!(decide(1024, true, 0), Recovery::Raised(2048));
    }

    #[test]
    fn climbing_does_not_depend_on_recent_restarts() {
        assert_eq!(decide(256, true, MAX_RESTARTS), Recovery::Raised(512));
    }

    #[test]
    fn top_step_restarts_and_then_gives_up() {
        assert_eq!(decide(2048, true, 0), Recovery::Restart);
        assert_eq!(decide(2048, true, MAX_RESTARTS), Recovery::GiveUp);
    }

    #[test]
    fn other_crashes_keep_the_cap() {
        assert_eq!(decide(256, false, 0), Recovery::Restart);
        assert_eq!(decide(256, false, MAX_RESTARTS), Recovery::GiveUp);
    }

    #[test]
    fn saved_cap_must_be_a_known_step() {
        assert_eq!(parse(Some("1024\n")), 1024);
        assert_eq!(parse(Some("7")), 256);
        assert_eq!(parse(Some("lixo")), 256);
        assert_eq!(parse(None), 256);
    }
}
