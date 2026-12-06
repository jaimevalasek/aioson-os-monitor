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
use crate::pressure::service::PressureState;
use crate::scan::ScanReport;

const ACTION_TYPE: &str = "critical-crossing";
pub const REVIEW_ACTION: &str = "review";
pub const LATER_ACTION: &str = "later";
const AUTO_CLEAN_TYPE: &str = "auto-clean";
pub const HISTORY_ACTION: &str = "history";
const HISTORY_ROUTE: &str = "/history";
/// O fim da frase da notificação de crítico, com a limpeza automática desligada e ligada.
pub const NOTHING_WITHOUT_YOU: &str = "Nada é apagado sem você.";
pub const ONLY_REGENERABLE_ALONE: &str = "Só o regenerável que nada está usando sai sozinho; o resto espera você.";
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

/// GB com uma casa e vírgula decimal ("3,8"); limites inteiros sem casa ("5").
pub fn gb_text(value_gb: f64) -> String {
    if value_gb.fract() == 0.0 {
        format!("{value_gb:.0}")
    } else {
        format!("{value_gb:.1}").replace('.', ",")
    }
}

/// Título e texto da notificação (AC-02); `auto_clean` é a limpeza automática ligada (AC-PG-54).
pub fn critical_message(free_bytes: u64, critical_gb: f64, list: ListState, auto_clean: bool) -> (String, String) {
    let title = format!("C: abaixo de {} GB", gb_text(critical_gb));
    let free = format!("{:.1}", free_bytes as f64 / BYTES_PER_GB).replace('.', ",");
    let list_line = match list {
        ListState::Scanning => "A análise está rodando e a lista de limpeza fica pronta em instantes.".to_string(),
        ListState::Ready { count: 0, .. } => "A lista de limpeza está pronta, sem itens pré-marcados.".to_string(),
        ListState::Ready { count, bytes } => {
            let items = if count == 1 { "1 item".to_string() } else { format!("{count} itens") };
            let gb = format!("{:.1}", bytes as f64 / BYTES_PER_GB).replace('.', ",");
            format!("A lista de limpeza está pronta: {gb} GB em {items}.")
        }
        ListState::Missing => "Abra a revisão para analisar o C:.".to_string(),
    };
    let safety = if auto_clean { ONLY_REGENERABLE_ALONE } else { NOTHING_WITHOUT_YOU };
    (title, format!("{free} GB livres. {list_line} {safety}"))
}

/// Título e texto do fim de um lote automático (AC-PG-45).
pub fn auto_clean_message(freed_bytes: u64, done_count: usize) -> (String, String) {
    let gb = format!("{:.1}", freed_bytes as f64 / BYTES_PER_GB).replace('.', ",");
    let items = if done_count == 1 { "1 item regenerável saiu".to_string() } else { format!("{done_count} itens regeneráveis saíram") };
    (
        format!("Limpeza automática: {gb} GB liberados"),
        format!("{items} do C: sem confirmação. Incertos e protegidos continuam com você."),
    )
}

/// A rota do Histórico filtrada no último lote automático (o "Ver no Histórico" da notificação).
pub fn last_auto_clean_route(batches: &[crate::batch::BatchView]) -> String {
    match batches.iter().find(|batch| batch.origin == BatchOrigin::Automatic) {
        Some(batch) => format!("{HISTORY_ROUTE}?batch={}", batch.id),
        None => HISTORY_ROUTE.to_string(),
    }
}

/// Registra os botões e o que cada um faz. Precisa rodar antes da primeira notificação.
pub fn init(app: &AppHandle) -> tauri_plugin_notification::Result<()> {
    let notification = app.notification();
    notification.register_action_types(vec![
        ActionType::builder(ACTION_TYPE)
            .actions(vec![
                Action::builder(REVIEW_ACTION, "Revisar").build(),
                Action::builder(LATER_ACTION, "Depois").build(),
            ])
            .build(),
        ActionType::builder(AUTO_CLEAN_TYPE)
            .actions(vec![Action::builder(HISTORY_ACTION, "Ver no Histórico").build()])
            .build(),
    ])?;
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
