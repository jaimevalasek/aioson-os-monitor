//! O que as ações de pressão causam fora do núcleo: o aviso à sessão de origem de cada trabalho
//! encerrado ou pausado (AC-PG-27) e a janela de aviso da emergência, por cima das outras, enquanto a
//! contagem roda (AC-PG-21).
use std::path::Path;

use tauri::{AppHandle, Manager};

use super::alerts::Reading;
use super::config::PressureConfig;
use super::emergency::{EmergencyEvent, EmergencyKind};
use super::hook_install;
use super::ladder::LadderEvent;
use super::notice::{self, NoticeAction, NoticeCause, NoticeView, SessionNotice};
use super::trees::{TreeKind, WorkTree};

/// A janela de aviso da emergência (`/alert`).
pub const ALERT_WINDOW: &str = "alert";

/// O outro trabalho pesado, o mais antigo: a sugestão manda repetir depois que ele terminar.
fn other_heavy<'a>(trees: &'a [WorkTree], except: &str) -> Option<&'a WorkTree> {
    trees
        .iter()
        .filter(|tree| tree.kind == TreeKind::Work && tree.is_heavy && tree.id != except)
        .min_by_key(|tree| (tree.root_started_at_s, tree.root_pid))
}

/// Os avisos às sessões das ações de uma leitura ou de um comando. `trees` é a leitura de antes da
/// ação (a árvore encerrada já saiu da de agora).
pub fn session_notices(
    ladder: &[LadderEvent],
    emergency: &[EmergencyEvent],
    trees: &[WorkTree],
    reading: Reading,
    config: &PressureConfig,
    now_ms: u64,
) -> Vec<SessionNotice> {
    let find = |id: &str| trees.iter().find(|tree| tree.id == id);
    let mut out = Vec::new();
    for event in ladder {
        let made = match event {
            LadderEvent::Killed { tree, .. } => find(&tree.id).and_then(|tree| {
                let cause = match &tree.stale {
                    Some(mark) => NoticeCause::Stale { reason: mark.reason.clone(), memory_pct: reading.memory_pct },
                    None => NoticeCause::Owner { memory_pct: reading.memory_pct },
                };
                notice::for_tree(tree, NoticeAction::Killed, &cause, now_ms, other_heavy(trees, &tree.id))
            }),
            LadderEvent::Paused { tree, .. } => find(&tree.id).and_then(|tree| {
                let cause = NoticeCause::Paused {
                    memory_pct: reading.memory_pct,
                    critical_pct: f64::from(config.critical_pct),
                    max_mins: config.pause_max_mins,
                };
                notice::for_tree(tree, NoticeAction::Paused, &cause, now_ms, other_heavy(trees, &tree.id))
            }),
            _ => None,
        };
        out.extend(made);
    }
    for event in emergency {
        let EmergencyEvent::Killed { kind, target, threshold_pct, before, .. } = event else { continue };
        let Some(tree) = find(&target.tree.id) else { continue };
        let cause = match (kind, &target.process) {
            (EmergencyKind::Cpu, Some(process)) => NoticeCause::CpuRunaway {
                process: process.clone(),
                cpu_pct: before.cpu_pct.unwrap_or(*threshold_pct),
                emergency_pct: *threshold_pct,
            },
            _ => NoticeCause::MemoryEmergency { memory_pct: before.memory_pct.unwrap_or(*threshold_pct), emergency_pct: *threshold_pct },
        };
        out.extend(notice::for_tree(tree, NoticeAction::Killed, &cause, now_ms, other_heavy(trees, &tree.id)));
    }
    out
}

/// Grava os avisos novos. Falhar aqui não interrompe a escada: o aviso fica sem entrega.
pub fn queue(data_dir: &Path, notices: Vec<SessionNotice>) {
    for item in notices {
        let _ = notice::push(data_dir, item);
    }
}

/// Os avisos da última hora com o estado de cada um; o arquivo da CLI só é lido se houver aviso.
pub fn notice_views(data_dir: &Path, now_ms: u64) -> Vec<NoticeView> {
    notice_views_between(data_dir, now_ms.saturating_sub(notice::SHOWN_MS), now_ms, now_ms)
}

/// Os avisos criados entre `from_ms` e `to_ms`, com o estado de agora.
pub fn notice_views_between(data_dir: &Path, from_ms: u64, to_ms: u64, now_ms: u64) -> Vec<NoticeView> {
    if !notice::notices_path(data_dir).exists() {
        return Vec::new();
    }
    let installed = std::cell::RefCell::new(std::collections::HashMap::<String, bool>::new());
    let mut views = notice::views_since(data_dir, from_ms, now_ms, &|cli: &str| {
        *installed.borrow_mut().entry(cli.to_string()).or_insert_with(|| hook_install::is_installed(cli))
    });
    views.retain(|view| view.created_at_ms <= to_ms);
    views
}

/// Mostra a janela de aviso no canto, por cima das outras, enquanto a contagem roda; esconde depois.
pub fn sync_alert_window(app: &AppHandle, countdown: bool) {
    use tauri_plugin_positioner::{Position, WindowExt};
    let Some(window) = app.get_webview_window(ALERT_WINDOW) else { return };
    let visible = window.is_visible().unwrap_or(false);
    if countdown && !visible {
        let _ = window.move_window_constrained(Position::BottomRight);
        let _ = window.set_always_on_top(true);
        let _ = window.show();
    } else if !countdown && visible {
        let _ = window.hide();
    }
}
