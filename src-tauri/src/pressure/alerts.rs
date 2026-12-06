//! O que o dono fica sabendo das ações de pressão:
//!
//! - **Notificações por episódio** (RULE-10, AC-PG-29): uma no início (o que cruzou, a árvore que
//!   mais pesa e a ação) e uma no fim quando a regra agiu; nunca uma por leitura. "Desfazer" só
//!   aparece para ação reversível, e "Ver detalhes" abre a Saúde.
//! - **Auditoria** (RULE-08, AC-PG-18): cada ação com métrica, limiar, árvore, modo, quem decidiu e
//!   a memória e a CPU antes e depois. O "depois" é a leitura seguinte.
use super::classify::{Classification, MemoryState, Thresholds};
use super::emergency::{EmergencyEvent, EmergencyKind, EmergencyTarget};
use super::ladder::{Decider, LadderEvent, Metric, ReleaseCause, TreeRef};
use super::relief::ResumeCause;
use super::trees::{TreeKind, WorkTree};
use crate::history::{PressureAudit, PressureAuditKind};

pub const NOTIFY_SOURCE: &str = "pressure";
pub const UNDO_ACTION: &str = "pressure-undo";
pub const DETAILS_ACTION: &str = "pressure-details";
/// Notificação com "Desfazer" e "Ver detalhes".
pub const REVERSIBLE_TYPE: &str = "pressure-reversible";
/// Notificação só com "Ver detalhes".
pub const INFO_TYPE: &str = "pressure-info";
pub const HEALTH_ROUTE: &str = "/health";
/// O modo de quem decidiu, na auditoria.
pub const MODE_PRESENT: &str = "present";
pub const MODE_AWAY: &str = "away";

/// Uma notificação pronta para o Windows.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    /// A ação é reversível: a notificação traz "Desfazer" para essa árvore.
    pub undo_tree: Option<String>,
}

/// Memória e CPU de uma leitura (as duas faltam quando a leitura falhou).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reading {
    pub memory_pct: Option<f64>,
    pub cpu_pct: Option<f64>,
}

/// "96%": a porcentagem arredondada dos avisos e das notificações.
pub(crate) fn pct(value: f64) -> String {
    format!("{}%", value.round() as i64)
}

fn gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / (1024.0 * 1024.0 * 1024.0)).replace('.', ",")
}

fn crossing(classification: &Classification, reading: Reading, t: &Thresholds) -> String {
    let memory_pressed = matches!(classification.memory, MemoryState::Critical | MemoryState::Emergency);
    match (memory_pressed, reading.memory_pct, reading.cpu_pct) {
        (true, Some(memory), _) => format!("Memória em {}", pct(memory)),
        (_, _, Some(cpu)) => format!("CPU em {} há {} s", pct(cpu), t.cpu_window_secs),
        _ => "Pressão alta".to_string(),
    }
}

fn heaviest(trees: &[WorkTree]) -> Option<&WorkTree> {
    trees.iter().filter(|tree| tree.kind != TreeKind::Play).max_by_key(|tree| tree.memory_bytes)
}

/// As notificações de uma leitura. A escada emite o início e o fim uma vez por episódio.
pub fn notices(
    events: &[LadderEvent],
    classification: Option<&Classification>,
    reading: Reading,
    thresholds: &Thresholds,
    trees: &[WorkTree],
) -> Vec<Notice> {
    let mut out = Vec::new();
    let started = events.iter().any(|e| matches!(e, LadderEvent::EpisodeStarted { .. }));
    if started && let Some(classification) = classification {
        let title = crossing(classification, reading, thresholds);
        let action = events.iter().find_map(|event| match event {
            LadderEvent::Braked { tree, decided_by: Decider::Rule, .. } => Some(Ok(tree)),
            LadderEvent::BrakeRefused { tree, decided_by: Decider::Rule, reason, .. } => Some(Err((tree, reason))),
            _ => None,
        });
        let notice = match action {
            Some(Ok(tree)) => Notice {
                title,
                body: format!(
                    "Freei {} em {}: prioridade abaixo do normal e Efficiency mode. Nada se perde.",
                    tree.label, tree.project
                ),
                undo_tree: Some(tree.id.clone()),
            },
            Some(Err((tree, reason))) => Notice {
                title,
                body: format!("Não deu para frear {} em {}: {reason}.", tree.label, tree.project),
                undo_tree: None,
            },
            None => Notice {
                title,
                body: match heaviest(trees) {
                    Some(tree) => format!(
                        "O que mais pesa no Play: {} em {} ({} GB). Nenhum trabalho para frear agora.",
                        tree.label,
                        tree.project,
                        gb(tree.memory_bytes)
                    ),
                    None => "Nenhum processo do Play para frear agora.".to_string(),
                },
                undo_tree: None,
            },
        };
        out.push(notice);
    }
    for event in events {
        if let LadderEvent::EpisodeEnded { rule_acted: true, last_brake } = event {
            let now = match (reading.memory_pct, reading.cpu_pct) {
                (Some(memory), Some(cpu)) => format!("Memória em {} e CPU em {}.", pct(memory), pct(cpu)),
                (Some(memory), None) => format!("Memória em {}.", pct(memory)),
                _ => String::new(),
            };
            let released = last_brake
                .as_ref()
                .map(|tree| format!(" O freio saiu de {} em {}.", tree.label, tree.project))
                .unwrap_or_default();
            out.push(Notice { title: "Pressão aliviada".to_string(), body: format!("{now}{released}").trim().to_string(), undo_tree: None });
        }
    }
    out
}

/// As notificações da emergência: o encerramento, a recusa, o limite do episódio e o teto de CPU.
/// A contagem em si aparece na janela de aviso por cima das outras, não numa notificação.
pub fn emergency_notices(events: &[EmergencyEvent], reading: Reading) -> Vec<Notice> {
    let now = reading.memory_pct.map(|m| format!("A memória está em {}.", pct(m))).unwrap_or_default();
    events
        .iter()
        .filter_map(|event| match event {
            EmergencyEvent::Killed { kind, target, before, .. } => {
                let why = match (kind, before.memory_pct, before.cpu_pct) {
                    (EmergencyKind::Memory, Some(memory), _) => format!("Emergência de memória em {}", pct(memory)),
                    (EmergencyKind::Cpu, _, Some(cpu)) => format!("Emergência de CPU em {}", pct(cpu)),
                    _ => "Emergência".to_string(),
                };
                let freed = if target.memory_bytes > 0 { format!("; {} GB devolvidos", gb(target.memory_bytes)) } else { String::new() };
                let session = target
                    .origin
                    .as_ref()
                    .filter(|origin| origin.contains("sessão"))
                    .map(|origin| format!(" {origin} recebe o aviso no próximo comando."))
                    .unwrap_or_default();
                Some(Notice {
                    title: format!("{} encerrado", target.name()),
                    body: format!("{why}: encerrei {} em {}{freed}.{session}", target.name(), target.tree.project),
                    undo_tree: None,
                })
            }
            EmergencyEvent::Refused { target, reason, .. } => Some(Notice {
                title: "Emergência: não deu para encerrar".to_string(),
                body: format!("{} em {}: {reason}. O app não troca de alvo.", target.name(), target.tree.project),
                undo_tree: None,
            }),
            EmergencyEvent::LimitReached { kills } => Some(Notice {
                title: "Parei de encerrar".to_string(),
                body: format!("{kills} encerramentos de emergência neste episódio. {now} Veja a Saúde.").replace("  ", " "),
                undo_tree: None,
            }),
            EmergencyEvent::Capped { tree, .. } => Some(Notice {
                title: "CPU em emergência".to_string(),
                body: format!("Limitei {} em {} a 50% da CPU até a CPU sair da saturação.", tree.label, tree.project),
                undo_tree: None,
            }),
            _ => None,
        })
        .collect()
}

fn decider_text(decided_by: Decider) -> String {
    match decided_by {
        Decider::Rule => "rule",
        Decider::Owner => "owner",
        Decider::Ai => "ai",
    }
    .to_string()
}

fn target_audit(kind: PressureAuditKind, target: &EmergencyTarget, emergency: EmergencyKind, decided_by: Decider, before: Reading) -> PressureAudit {
    PressureAudit {
        action: kind,
        tree: target.process.as_ref().map(|p| format!("{p} ({})", target.tree.label)).unwrap_or_else(|| target.tree.label.clone()),
        project: target.tree.project.clone(),
        tree_id: target.tree.id.clone(),
        metric: Some(
            match emergency {
                EmergencyKind::Memory => "memory",
                EmergencyKind::Cpu => "cpu",
            }
            .to_string(),
        ),
        threshold_pct: None,
        mode: MODE_PRESENT.to_string(),
        decided_by: decider_text(decided_by),
        memory_before_pct: before.memory_pct,
        cpu_before_pct: before.cpu_pct,
        memory_after_pct: None,
        cpu_after_pct: None,
        reason: None,
        freed_bytes: None,
    }
}

/// Uma linha de auditoria por evento da emergência (RULE-08).
fn emergency_audit(event: &EmergencyEvent, before: Reading, mode: &str) -> Option<PressureAudit> {
    let mut audit = match event {
        EmergencyEvent::CountdownStarted { kind, target, .. } => {
            PressureAudit { reason: Some("contagem de 15 s".to_string()), ..target_audit(PressureAuditKind::EmergencyCountdown, target, *kind, Decider::Rule, before) }
        }
        EmergencyEvent::Cancelled { kind, target, .. } => PressureAudit {
            reason: Some("cancelada pelo dono; arma de novo em 2 min".to_string()),
            ..target_audit(PressureAuditKind::EmergencyCancel, target, *kind, Decider::Owner, before)
        },
        EmergencyEvent::Killed { kind, target, decided_by, threshold_pct, before: at_kill } => PressureAudit {
            threshold_pct: Some(*threshold_pct),
            reason: (target.memory_bytes > 0).then(|| format!("{} GB devolvidos", gb(target.memory_bytes))),
            freed_bytes: Some(target.memory_bytes),
            ..target_audit(PressureAuditKind::EmergencyKill, target, *kind, *decided_by, *at_kill)
        },
        EmergencyEvent::Skipped { kind, target, decided_by, reason } => {
            PressureAudit { reason: Some(reason.clone()), ..target_audit(PressureAuditKind::EmergencySkip, target, *kind, *decided_by, before) }
        }
        EmergencyEvent::Refused { kind, target, reason, attempt } => PressureAudit {
            reason: Some(format!("{reason} (tentativa {attempt})")),
            ..target_audit(PressureAuditKind::EmergencyRefused, target, *kind, Decider::Rule, before)
        },
        EmergencyEvent::LimitReached { kills } => PressureAudit {
            action: PressureAuditKind::EmergencyLimit,
            tree: String::new(),
            project: String::new(),
            tree_id: String::new(),
            metric: None,
            threshold_pct: None,
            mode: MODE_PRESENT.to_string(),
            decided_by: decider_text(Decider::Rule),
            memory_before_pct: before.memory_pct,
            cpu_before_pct: before.cpu_pct,
            memory_after_pct: None,
            cpu_after_pct: None,
            reason: Some(format!("{kills} encerramentos de emergência no episódio")),
            freed_bytes: None,
        },
        EmergencyEvent::Capped { tree, threshold_pct } => PressureAudit {
            metric: Some("cpu".to_string()),
            threshold_pct: Some(*threshold_pct),
            reason: Some("teto de 50% da CPU".to_string()),
            ..tree_audit(PressureAuditKind::CpuCap, tree, Decider::Rule, before)
        },
        EmergencyEvent::CapRefused { tree, reason } => {
            PressureAudit { reason: Some(reason.clone()), ..tree_audit(PressureAuditKind::CpuCapRefused, tree, Decider::Rule, before) }
        }
        EmergencyEvent::Uncapped { tree, decided_by } => PressureAudit {
            reason: Some(
                match decided_by {
                    Decider::Owner => "desfeito pelo dono",
                    Decider::Rule | Decider::Ai => "60 s fora da saturação",
                }
                .to_string(),
            ),
            ..tree_audit(PressureAuditKind::CpuUncap, tree, *decided_by, before)
        },
    };
    audit.mode = mode.to_string();
    Some(audit)
}

fn tree_audit(kind: PressureAuditKind, tree: &TreeRef, decided_by: Decider, before: Reading) -> PressureAudit {
    PressureAudit {
        action: kind,
        tree: tree.label.clone(),
        project: tree.project.clone(),
        tree_id: tree.id.clone(),
        metric: None,
        threshold_pct: None,
        mode: MODE_PRESENT.to_string(),
        decided_by: decider_text(decided_by),
        memory_before_pct: before.memory_pct,
        cpu_before_pct: before.cpu_pct,
        memory_after_pct: None,
        cpu_after_pct: None,
        reason: None,
        freed_bytes: None,
    }
}

fn audit_from(event: &LadderEvent, before: Reading, mode: &str) -> Option<PressureAudit> {
    let record = |kind: PressureAuditKind, tree: &TreeRef, decided_by: Decider| PressureAudit {
        mode: mode.to_string(),
        ..tree_audit(kind, tree, decided_by, before)
    };
    match event {
        LadderEvent::Braked { tree, decided_by, metric, threshold_pct } => Some(PressureAudit {
            metric: metric.map(|m| match m {
                Metric::Memory => "memory".to_string(),
                Metric::Cpu => "cpu".to_string(),
            }),
            threshold_pct: *threshold_pct,
            ..record(PressureAuditKind::Brake, tree, *decided_by)
        }),
        LadderEvent::BrakeRefused { tree, decided_by, reason, .. } => Some(PressureAudit {
            reason: Some(reason.clone()),
            ..record(PressureAuditKind::BrakeRefused, tree, *decided_by)
        }),
        LadderEvent::Released { tree, decided_by, cause } => Some(PressureAudit {
            reason: Some(
                match cause {
                    ReleaseCause::Undo => "desfeito pelo dono",
                    ReleaseCause::PressureGone => "60 s fora da pressão",
                }
                .to_string(),
            ),
            ..record(PressureAuditKind::Release, tree, *decided_by)
        }),
        LadderEvent::Preventive { tree, on } => Some(record(
            if *on { PressureAuditKind::PreventiveOn } else { PressureAuditKind::PreventiveOff },
            tree,
            Decider::Rule,
        )),
        LadderEvent::Paused { tree, decided_by, other, .. } => Some(PressureAudit {
            reason: other.as_ref().map(|other| format!("até {} em {} terminar", other.label, other.project)),
            ..record(PressureAuditKind::Pause, tree, *decided_by)
        }),
        LadderEvent::Resumed { tree, decided_by, cause, reason } => {
            let why = match cause {
                ResumeCause::OtherFinished => "o outro trabalho terminou",
                ResumeCause::MemoryCalm => "memória abaixo da atenção",
                ResumeCause::Owner => "retomado pelo dono",
                ResumeCause::Ceiling => "pausa máxima",
            };
            let reason = match reason {
                Some(failure) => format!("{why}; falhou em algum processo: {failure}"),
                None => why.to_string(),
            };
            Some(PressureAudit { reason: Some(reason), ..record(PressureAuditKind::Resume, tree, *decided_by) })
        }
        LadderEvent::Killed { tree, decided_by, reason, freed_bytes } => Some(PressureAudit {
            reason: Some(reason.clone()),
            freed_bytes: Some(*freed_bytes),
            ..record(PressureAuditKind::Kill, tree, *decided_by)
        }),
        LadderEvent::KillRefused { tree, decided_by, reason } => Some(PressureAudit {
            reason: Some(reason.clone()),
            ..record(PressureAuditKind::KillRefused, tree, *decided_by)
        }),
        LadderEvent::EpisodeStarted { .. } | LadderEvent::EpisodeEnded { .. } => None,
    }
}

/// Linhas de auditoria esperando a leitura seguinte para o "depois".
#[derive(Debug, Default)]
pub struct AuditTrail {
    pending: Vec<PressureAudit>,
}

impl AuditTrail {
    /// A escada: `away_mode` marca o modo em que a ação aconteceu.
    pub fn collect(&mut self, events: &[LadderEvent], before: Reading, away_mode: bool) {
        let mode = if away_mode { MODE_AWAY } else { MODE_PRESENT };
        self.pending.extend(events.iter().filter_map(|event| audit_from(event, before, mode)));
    }

    /// A emergência: `away_mode` marca o modo de quem decidiu.
    pub fn collect_emergency(&mut self, events: &[EmergencyEvent], before: Reading, away_mode: bool) {
        let mode = if away_mode { MODE_AWAY } else { MODE_PRESENT };
        self.pending.extend(events.iter().filter_map(|event| emergency_audit(event, before, mode)));
    }

    /// Linhas prontas de outra origem (a IA conselheira), esperando o "depois" como as outras.
    pub fn push(&mut self, records: Vec<PressureAudit>) {
        self.pending.extend(records);
    }

    /// Completa as linhas pendentes com a leitura de agora e as entrega para gravar.
    pub fn finish(&mut self, after: Reading) -> Vec<PressureAudit> {
        let mut done = std::mem::take(&mut self.pending);
        for record in &mut done {
            record.memory_after_pct = after.memory_pct;
            record.cpu_after_pct = after.cpu_pct;
        }
        done
    }

    /// Na saída: grava o que restou sem o "depois".
    pub fn drain(&mut self) -> Vec<PressureAudit> {
        std::mem::take(&mut self.pending)
    }
}

/// Registra os botões das notificações de pressão e o que cada um faz. Roda antes da primeira.
pub fn init(app: &tauri::AppHandle) -> tauri_plugin_notification::Result<()> {
    use tauri_plugin_notification::{Action, ActionType, NotificationExt};
    let notification = app.notification();
    notification.register_action_types(vec![
        ActionType::builder(REVERSIBLE_TYPE)
            .actions(vec![
                Action::builder(UNDO_ACTION, "Desfazer").build(),
                Action::builder(DETAILS_ACTION, "Ver detalhes").build(),
            ])
            .build(),
        ActionType::builder(INFO_TYPE).actions(vec![Action::builder(DETAILS_ACTION, "Ver detalhes").build()]).build(),
    ])?;
    let handle = app.clone();
    notification.on_action(move |performed| {
        let is_pressure = performed
            .notification()
            .and_then(|n| n.action_type_id())
            .is_some_and(|id| id == REVERSIBLE_TYPE || id == INFO_TYPE);
        match performed.action_id() {
            UNDO_ACTION => {
                let _ = super::service::command(&handle, super::service::LadderCommand::UndoAuto);
            }
            DETAILS_ACTION => crate::monitor::tray::show_main(&handle, Some(HEALTH_ROUTE)),
            // Clique no corpo de uma notificação de pressão: abre a Saúde.
            "tap" if is_pressure => crate::monitor::tray::show_main(&handle, Some(HEALTH_ROUTE)),
            _ => {}
        }
    })
}

/// Mostra a notificação. Falhar em mostrá-la não interrompe o laço.
pub fn show(app: &tauri::AppHandle, notice: &Notice) {
    use tauri_plugin_notification::NotificationExt;
    let action_type = if notice.undo_tree.is_some() { REVERSIBLE_TYPE } else { INFO_TYPE };
    let _ = app
        .notification()
        .builder()
        .title(&notice.title)
        .body(&notice.body)
        .action_type_id(action_type)
        .show();
}
