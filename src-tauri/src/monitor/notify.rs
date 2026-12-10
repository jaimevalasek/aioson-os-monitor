//! Notificação nativa do Windows ao entrar no crítico (AC-02): "Revisar" abre a Revisão, com a
//! lista pronta ou no estado varrendo; "Depois" só fecha. Um clique no corpo vale "Revisar". Com a
//! limpeza automática ligada, o texto nomeia a exceção do regenerável (AC-PG-54). O fim de um lote
//! automático tem a própria notificação, com "Ver no Histórico" (AC-PG-45).
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::{Action, ActionType, NotificationExt};

use super::crossing::BYTES_PER_GB;
use super::tray;
use crate::app_state::AppState;
use crate::batch::BatchOrigin;
use crate::history;
use crate::i18n::{decimal, t, t_count, t_with, threshold};
use crate::pressure::service::PressureState;
use crate::scan::ScanReport;

const ACTION_TYPE: &str = "critical-crossing";
pub const REVIEW_ACTION: &str = "review";
pub const LATER_ACTION: &str = "later";
const AUTO_CLEAN_TYPE: &str = "auto-clean";
pub const HISTORY_ACTION: &str = "history";
const HISTORY_ROUTE: &str = "/history";
/// Clique no corpo da notificação, como o plugin informa.
const TAP_ACTION: &str = "tap";
const REVIEW_ROUTE: &str = "/review";

/// O que a notificação diz sobre a lista.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListState {
    Scanning,
    Ready { count: usize, bytes: u64 },
    Missing,
}

impl ListState {
    /// A lista mostrada: os itens pré-marcados (recomendados) somam o que a limpeza libera.
    pub fn from_report(is_scanning: bool, report: Option<&ScanReport>) -> Self {
        match (is_scanning, report) {
            (true, _) => Self::Scanning,
            (false, Some(report)) => {
                let recommended = report.candidates.iter().filter(|c| c.is_recommended);
                let (count, bytes) = recommended.fold((0, 0), |(n, b), c| (n + 1, b + c.size_bytes));
                Self::Ready { count, bytes }
            }
            (false, None) => Self::Missing,
        }
    }
}

/// GB com uma casa no formato do idioma ("3,8" / "3.8").
fn gb_of_bytes(bytes: u64) -> String {
    decimal(bytes as f64 / BYTES_PER_GB, 1)
}

/// Título e texto da notificação (AC-02); `auto_clean` é a limpeza automática ligada (AC-PG-54).
pub fn critical_message(free_bytes: u64, critical_gb: f64, list: ListState, auto_clean: bool) -> (String, String) {
    let title = t_with("notify.critical.title", &[("gb", &threshold(critical_gb))]);
    let free = gb_of_bytes(free_bytes);
    let list_line = match list {
        ListState::Scanning => t("notify.critical.list_scanning"),
        ListState::Ready { count: 0, .. } => t("notify.critical.list_empty"),
        ListState::Ready { count, bytes } => {
            let items = t_count("notify.critical.items", count as u64, &[]);
            let gb = gb_of_bytes(bytes);
            t_with("notify.critical.list_ready", &[("gb", &gb), ("items", &items)])
        }
        ListState::Missing => t("notify.critical.list_missing"),
    };
    let safety =
        t(if auto_clean { "notify.critical.only_regenerable_alone" } else { "notify.critical.nothing_without_you" });
    (title, t_with("notify.critical.body", &[("free", &free), ("list", &list_line), ("safety", &safety)]))
}

/// Título e texto do fim de um lote automático (AC-PG-45).
pub fn auto_clean_message(freed_bytes: u64, done_count: usize) -> (String, String) {
    let gb = gb_of_bytes(freed_bytes);
    let items = t_count("notify.auto_clean.items", done_count as u64, &[]);
    (t_with("notify.auto_clean.title", &[("gb", &gb)]), t_with("notify.auto_clean.body", &[("items", &items)]))
}

/// A rota do Histórico filtrada no último lote automático (o "Ver no Histórico" da notificação).
pub fn last_auto_clean_route(batches: &[crate::batch::BatchView]) -> String {
    match batches.iter().find(|batch| batch.origin == BatchOrigin::Automatic) {
        Some(batch) => format!("{HISTORY_ROUTE}?batch={}", batch.id),
        None => HISTORY_ROUTE.to_string(),
    }
}

/// Os botões no idioma em uso. Registrar de novo substitui os anteriores: as notificações novas saem
/// com os rótulos novos e os ids (o que cada botão faz) não mudam (AC-app-i18n-05).
pub fn register_actions(app: &AppHandle) {
    let _ = app.notification().register_action_types(vec![
        ActionType::builder(ACTION_TYPE)
            .actions(vec![
                Action::builder(REVIEW_ACTION, t("notify.critical.action_review")).build(),
                Action::builder(LATER_ACTION, t("notify.critical.action_later")).build(),
            ])
            .build(),
        ActionType::builder(AUTO_CLEAN_TYPE)
            .actions(vec![Action::builder(HISTORY_ACTION, t("notify.auto_clean.action_history")).build()])
            .build(),
    ]);
}

/// Registra os botões e o que cada um faz. Precisa rodar antes da primeira notificação.
pub fn init(app: &AppHandle) -> tauri_plugin_notification::Result<()> {
    register_actions(app);
    let notification = app.notification();
    let handle = app.clone();
    notification.on_action(move |performed| {
        // "Depois" só fecha: o Windows já tirou a notificação da tela. Um clique no corpo só vale
        // "Revisar" na notificação de disco (as de pressão abrem a Saúde).
        let type_id = performed.notification().and_then(|n| n.action_type_id()).map(str::to_string);
        let is_other_type = type_id.as_deref().is_some_and(|id| id != ACTION_TYPE);
        let is_auto_clean = type_id.as_deref() == Some(AUTO_CLEAN_TYPE);
        if performed.action_id() == HISTORY_ACTION || (performed.action_id() == TAP_ACTION && is_auto_clean) {
            let batches = history::read_batches(handle.state::<AppState>().data_dir());
            tray::show_main(&handle, Some(&last_auto_clean_route(&batches)));
            return;
        }
        let is_review = performed.action_id() == REVIEW_ACTION || (performed.action_id() == TAP_ACTION && !is_other_type);
        if is_review {
            tray::show_main(&handle, Some(REVIEW_ROUTE));
        }
    })
}

/// Mostra a notificação de crítico. Falhar em mostrá-la não interrompe o monitor.
pub fn show_critical(app: &AppHandle, free_bytes: u64, critical_gb: f64, list: ListState) {
    let auto_clean = app.try_state::<PressureState>().is_none_or(|state| state.config().auto_clean);
    let (title, body) = critical_message(free_bytes, critical_gb, list, auto_clean);
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .action_type_id(ACTION_TYPE)
        .show();
}

/// O fim de um lote automático. Falhar em mostrá-la não muda o lote nem o Histórico.
pub fn show_auto_clean(app: &AppHandle, freed_bytes: u64, done_count: usize) {
    let (title, body) = auto_clean_message(freed_bytes, done_count);
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .action_type_id(AUTO_CLEAN_TYPE)
        .show();
}
