//! Notificação nativa do Windows ao entrar no crítico (AC-02): "Revisar" abre a Revisão, com a
//! lista pronta ou no estado varrendo; "Depois" só fecha. Um clique no corpo vale "Revisar".
use tauri::AppHandle;
use tauri_plugin_notification::{Action, ActionType, NotificationExt};

use super::crossing::BYTES_PER_GB;
use super::tray;
use crate::scan::ScanReport;

const ACTION_TYPE: &str = "critical-crossing";
pub const REVIEW_ACTION: &str = "review";
pub const LATER_ACTION: &str = "later";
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

/// Título e texto da notificação (AC-02).
pub fn critical_message(free_bytes: u64, critical_gb: f64, list: ListState) -> (String, String) {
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
    (title, format!("{free} GB livres. {list_line} Nada é apagado sem você."))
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
    ])?;
    let handle = app.clone();
    notification.on_action(move |performed| {
        // "Depois" só fecha: o Windows já tirou a notificação da tela.
        if matches!(performed.action_id(), REVIEW_ACTION | TAP_ACTION) {
            tray::show_main(&handle, Some(REVIEW_ROUTE));
        }
    })
}

/// Mostra a notificação de crítico. Falhar em mostrá-la não interrompe o monitor.
pub fn show_critical(app: &AppHandle, free_bytes: u64, critical_gb: f64, list: ListState) {
    let (title, body) = critical_message(free_bytes, critical_gb, list);
    let _ = app
        .notification()
        .builder()
        .title(title)
        .body(body)
        .action_type_id(ACTION_TYPE)
        .show();
}
