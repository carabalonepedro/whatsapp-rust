//! Ícone e menu do tray. Cada item do menu é um [`TrayAction`]: o id e a ação
//! saem do mesmo enum, e o `match` exaustivo impede item sem ação.

use tauri::menu::{IsMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Wry};

use crate::{identity, updater, window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayAction {
    Open,
    Hibernate,
    Reload,
    CheckUpdate,
    Quit,
}

impl TrayAction {
    /// Ordem do menu.
    const ALL: [TrayAction; 5] = [
        TrayAction::Open,
        TrayAction::Hibernate,
        TrayAction::Reload,
        TrayAction::CheckUpdate,
        TrayAction::Quit,
    ];

    fn id(self) -> &'static str {
        match self {
            TrayAction::Open => "open",
            TrayAction::Hibernate => "hibernate",
            TrayAction::Reload => "reload",
            TrayAction::CheckUpdate => "check-update",
            TrayAction::Quit => "quit",
        }
    }

    fn label(self) -> String {
        match self {
            TrayAction::Open => "Abrir WhatsApp".into(),
            TrayAction::Hibernate => "Hibernar (liberar RAM)".into(),
            TrayAction::Reload => "Recarregar (limpar memória)".into(),
            TrayAction::CheckUpdate => format!("Verificar atualizações (v{})", identity::VERSION),
            TrayAction::Quit => "Sair".into(),
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    fn run(self, app: &AppHandle) {
        match self {
            TrayAction::Open => window::show(app),
            TrayAction::Hibernate => window::hibernate(app),
            TrayAction::Reload => window::reload(app),
            TrayAction::CheckUpdate => updater::check(app),
            TrayAction::Quit => app.exit(0),
        }
    }
}

/// Cria o ícone do tray (o Tauri o mantém registrado até o app sair).
pub fn install(app: &App) -> tauri::Result<TrayIcon> {
    let items = TrayAction::ALL
        .iter()
        .map(|a| MenuItem::with_id(app, a.id(), a.label(), true, None::<&str>))
        .collect::<tauri::Result<Vec<_>>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
    let menu = Menu::with_items(app, &refs)?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip(identity::app_name(app.handle()))
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            if let Some(action) = TrayAction::from_id(event.id.as_ref()) {
                action.run(app);
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::show(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder.build(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_round_trips_through_its_id() {
        for action in TrayAction::ALL {
            assert_eq!(TrayAction::from_id(action.id()), Some(action));
        }
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<_> = TrayAction::ALL.iter().map(|a| a.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), TrayAction::ALL.len());
    }

    #[test]
    fn unknown_id_is_ignored() {
        assert_eq!(TrayAction::from_id("nope"), None);
    }
}
