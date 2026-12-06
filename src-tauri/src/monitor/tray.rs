//! Ícone da bandeja (um por estado, com forma própria além da cor) e popover de resumo.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager};
use tauri_plugin_positioner::{Position, WindowExt};

use super::DiskReading;
use super::crossing::{BYTES_PER_GB, DiskState};
use crate::app_state::AppState;

pub const TRAY_ID: &str = "aioson-os-monitor";
pub const MAIN_WINDOW: &str = "main";
pub const POPOVER_WINDOW: &str = "tray";
pub const NAVIGATE_EVENT: &str = "navigate";

const ICON_HEALTHY: &[u8] = include_bytes!("../../icons/tray-healthy.png");
const ICON_WARNING: &[u8] = include_bytes!("../../icons/tray-warning.png");
const ICON_CRITICAL: &[u8] = include_bytes!("../../icons/tray-critical.png");

/// Momento em que o popover se escondeu por perder o foco: o clique no ícone que causou
/// essa perda não deve reabri-lo.
static POPOVER_HIDDEN_AT: Mutex<Option<Instant>> = Mutex::new(None);
const REOPEN_GUARD: Duration = Duration::from_millis(300);

fn icon_for(reading: &DiskReading) -> Image<'static> {
    let bytes = match reading {
        Ok(status) => match status.state {
            DiskState::Healthy => ICON_HEALTHY,
            DiskState::Warning => ICON_WARNING,
            DiskState::Critical => ICON_CRITICAL,
        },
        // Sem leitura: o ícone neutro, sem selo; o tooltip explica.
        Err(_) => ICON_HEALTHY,
    };
    Image::from_bytes(bytes).expect("embedded tray icon is a valid PNG")
}

pub fn state_label(state: DiskState) -> &'static str {
    match state {
        DiskState::Healthy => "saudável",
        DiskState::Warning => "aviso",
        DiskState::Critical => "crítico",
    }
}

pub fn tooltip(reading: &DiskReading) -> String {
    match reading {
        Ok(status) => {
            let free_gb =
                format!("{:.1}", status.free_bytes as f64 / BYTES_PER_GB).replace('.', ",");
            format!(
                "Aioson OS Monitor · C: {free_gb} GB livres · {}",
                state_label(status.state)
            )
        }
        Err(_) => "Aioson OS Monitor · não foi possível ler o C:".to_string(),
    }
}

pub fn create(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Abrir o Aioson OS Monitor", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Sair do Aioson OS Monitor", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &separator, &quit])?;
    let reading = app.state::<AppState>().reading();

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon_for(&reading))
        .tooltip(tooltip(&reading))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app, None),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let app = tray.app_handle();
            tauri_plugin_positioner::on_tray_event(app, &event);
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_popover(app);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn update(app: &AppHandle, reading: &DiskReading) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(icon_for(reading)));
        let _ = tray.set_tooltip(Some(tooltip(reading)));
    }
}

#[derive(Clone, Serialize)]
struct NavigatePayload<'a> {
    route: &'a str,
}

/// Mostra a janela principal; com `route`, leva a ela.
pub fn show_main(app: &AppHandle, route: Option<&str>) {
    hide_popover(app);
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if let Some(route) = route {
            let _ = app.emit_to(MAIN_WINDOW, NAVIGATE_EVENT, NavigatePayload { route });
        }
    }
}

pub fn hide_popover(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPOVER_WINDOW)
        && window.is_visible().unwrap_or(false)
    {
        let _ = window.hide();
        *POPOVER_HIDDEN_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}

fn toggle_popover(app: &AppHandle) {
    let Some(window) = app.get_webview_window(POPOVER_WINDOW) else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        hide_popover(app);
        return;
    }
    let hidden_at = *POPOVER_HIDDEN_AT.lock().unwrap_or_else(|e| e.into_inner());
    if hidden_at.is_some_and(|at| at.elapsed() < REOPEN_GUARD) {
        return;
    }
    let _ = window.move_window_constrained(Position::TrayCenter);
    let _ = window.show();
    let _ = window.set_focus();
}
