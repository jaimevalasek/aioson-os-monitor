//! Ícone da bandeja (um por estado, com forma própria além da cor) e popover de resumo. O ícone e o
//! tooltip mostram o pior estado entre o disco e a pressão de memória e CPU (AC-PG-30).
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
use crate::i18n::{decimal, t, t_with};
use crate::pressure::classify::{CpuState, MemoryState};
use crate::pressure::service::{PressureState, PressureView};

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

/// Último ícone e tooltip aplicados: a bandeja só muda quando algo muda.
static APPLIED: Mutex<Option<(DiskState, String)>> = Mutex::new(None);

/// O estado da pressão na escala do disco: atenção é aviso; crítico, emergência e CPU saturada
/// são crítico.
pub fn pressure_level(view: &PressureView) -> DiskState {
    let memory = match view.memory_state {
        Some(MemoryState::Critical | MemoryState::Emergency) => DiskState::Critical,
        Some(MemoryState::Attention) => DiskState::Warning,
        _ => DiskState::Healthy,
    };
    let cpu = match view.cpu_state {
        Some(CpuState::Saturated | CpuState::Emergency) => DiskState::Critical,
        _ => DiskState::Healthy,
    };
    worst(memory, cpu)
}

fn rank(state: DiskState) -> u8 {
    match state {
        DiskState::Healthy => 0,
        DiskState::Warning => 1,
        DiskState::Critical => 2,
    }
}

fn worst(a: DiskState, b: DiskState) -> DiskState {
    if rank(b) > rank(a) { b } else { a }
}

/// O pior estado entre o disco (sem leitura: neutro) e a pressão.
pub fn worst_state(reading: &DiskReading, pressure: Option<&PressureView>) -> DiskState {
    let disk = reading.as_ref().map(|status| status.state).unwrap_or(DiskState::Healthy);
    pressure.map_or(disk, |view| worst(disk, pressure_level(view)))
}

fn icon_for(state: DiskState) -> Image<'static> {
    let bytes = match state {
        DiskState::Healthy => ICON_HEALTHY,
        DiskState::Warning => ICON_WARNING,
        DiskState::Critical => ICON_CRITICAL,
    };
    Image::from_bytes(bytes).expect("embedded tray icon is a valid PNG")
}

pub fn state_label(state: DiskState) -> String {
    match state {
        DiskState::Healthy => t("tray.state.healthy"),
        DiskState::Warning => t("tray.state.warning"),
        DiskState::Critical => t("tray.state.critical"),
    }
}

pub fn tooltip(reading: &DiskReading) -> String {
    match reading {
        Ok(status) => {
            let free_gb = decimal(status.free_bytes as f64 / BYTES_PER_GB, 1);
            t_with("tray.tooltip.disk", &[("gb", &free_gb), ("state", &state_label(status.state))])
        }
        Err(_) => t("tray.tooltip.disk_unreadable"),
    }
}

/// Tooltip com o disco e a pressão: "… · memória 91% (crítico) · CPU 40%".
pub fn combined_tooltip(reading: &DiskReading, pressure: Option<&PressureView>) -> String {
    let disk = tooltip(reading);
    let Some(sample) = pressure.and_then(|view| view.sample) else { return disk };
    let view = pressure.expect("sample comes from the view");
    let in_parens = |key: &str| format!(" ({})", t(key));
    let memory_state = match view.memory_state {
        Some(MemoryState::Attention) => in_parens("tray.memory_state.attention"),
        Some(MemoryState::Critical) => in_parens("tray.memory_state.critical"),
        Some(MemoryState::Emergency) => in_parens("tray.memory_state.emergency"),
        _ => String::new(),
    };
    let cpu_state = if matches!(view.cpu_state, Some(CpuState::Saturated | CpuState::Emergency)) {
        in_parens("tray.cpu_state.saturated")
    } else {
        String::new()
    };
    let cpu = sample
        .cpu_pct
        .map(|cpu| format!(" · {}{cpu_state}", t_with("tray.tooltip.cpu", &[("pct", &(cpu.round() as i64))])))
        .unwrap_or_default();
    let away = if view.away.as_ref().is_some_and(|away| away.on) { format!(" · {}", t("tray.tooltip.away_on")) } else { String::new() };
    let memory = t_with("tray.tooltip.memory", &[("pct", &(sample.memory_pct.round() as i64))]);
    format!("{disk} · {memory}{memory_state}{cpu}{away}")
}

/// O menu do botão direito no idioma em uso.
fn build_menu<M: Manager<tauri::Wry>>(manager: &M) -> tauri::Result<Menu<tauri::Wry>> {
    let open = MenuItem::with_id(manager, "open", t("tray.menu.open"), true, None::<&str>)?;
    let quit = MenuItem::with_id(manager, "quit", t("tray.menu.quit"), true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(manager)?;
    Menu::with_items(manager, &[&open, &separator, &quit])
}

/// Títulos das janelas da bandeja e da emergência no idioma em uso (a principal é só o nome do app).
pub fn apply_window_titles(app: &AppHandle) {
    for (label, key) in [(POPOVER_WINDOW, "window.title.tray"), (crate::pressure::outcomes::ALERT_WINDOW, "window.title.alert")] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.set_title(&t(key));
        }
    }
}

/// O idioma mudou (AC-app-i18n-04): menu novo, dica refeita e títulos das janelas.
pub fn relocalize(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && let Ok(menu) = build_menu(app)
    {
        let _ = tray.set_menu(Some(menu));
    }
    // Esquece a dica aplicada: `refresh` grava a nova mesmo com o mesmo estado.
    *APPLIED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    refresh(app);
    apply_window_titles(app);
}

pub fn create(app: &App) -> tauri::Result<()> {
    let menu = build_menu(app)?;
    let reading = app.state::<AppState>().reading();

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon_for(worst_state(&reading, None)))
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

/// Nova leitura do disco.
pub fn update(app: &AppHandle, _reading: &DiskReading) {
    refresh(app);
}

/// Aplica o pior estado entre o disco e a pressão ao ícone e ao tooltip, se mudou.
pub fn refresh(app: &AppHandle) {
    let reading = app.state::<AppState>().reading();
    let pressure = app.try_state::<PressureState>().and_then(|state| state.view());
    let state = worst_state(&reading, pressure.as_ref());
    let text = combined_tooltip(&reading, pressure.as_ref());
    let mut applied = APPLIED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    if applied.as_ref().is_none_or(|(prev, _)| *prev != state) {
        let _ = tray.set_icon(Some(icon_for(state)));
    }
    if applied.as_ref().is_none_or(|(_, prev)| *prev != text) {
        let _ = tray.set_tooltip(Some(text.as_str()));
    }
    *applied = Some((state, text));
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
