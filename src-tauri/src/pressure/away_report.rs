//! Relatório da ausência (AC-PG-39): o período, a linha do tempo das ações de pressão (log de
//! auditoria), a memória devolvida e o espaço liberado no C:, as paradas e os travamentos, os
//! avisos às sessões, as pendências e o gravador antes de uma parada (AC-PG-49). Função sobre a
//! pasta de dados e a sessão, sem Tauri.
use std::path::Path;

use serde::Serialize;

use super::away::{AwaySession, AwayStop};
use super::notice::{NoticeState, NoticeView};
use super::recorder::{self, LastStop};
use super::trees::StaleKind;
use crate::history::{self, PressureAuditKind, PressureAuditLine};

/// Itens incertos do C: que esperam o dono (o app nunca os apaga sozinho, RULE-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UncertainItems {
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwayReport {
    /// A última ausência; `None` quando o modo nunca foi ligado.
    pub session: Option<AwaySession>,
    pub period_end_ms: Option<u64>,
    /// As ações do período, em ordem, como o log as gravou.
    pub rows: Vec<PressureAuditLine>,
    pub memory_freed_bytes: u64,
    pub disk_freed_bytes: u64,
    pub stops: Vec<AwayStop>,
    /// Paradas com a memória na emergência nos 10 min antes (métrica de sucesso do PRD).
    pub crashes: usize,
    pub notices: Vec<NoticeView>,
    /// Ações recusadas ou limitadas, e avisos não entregues.
    pub pending_count: usize,
    pub uncertain: Option<UncertainItems>,
    /// O gravador antes da última parada, quando ela caiu no período.
    pub last_stop: Option<LastStop>,
}

/// O que entra na linha do tempo: as ações e as recusas. O freio preventivo, a contagem e o
/// "Cancelar" (só com o dono presente), as restaurações ao abrir e ao sair e o registro da IA
/// conselheira (chamada, cancelamento, descarte e proposta) ficam de fora; o que a IA fez entra
/// como a ação da escada, marcada "sugerido pela IA".
pub fn on_timeline(kind: PressureAuditKind) -> bool {
    !matches!(
        kind,
        PressureAuditKind::PreventiveOn
            | PressureAuditKind::PreventiveOff
            | PressureAuditKind::EmergencyCountdown
            | PressureAuditKind::EmergencyCancel
            | PressureAuditKind::RestoredOnStart
            | PressureAuditKind::RestoredOnExit
            | PressureAuditKind::AiCall
            | PressureAuditKind::AiCancelled
            | PressureAuditKind::AiDiscarded
            | PressureAuditKind::AiProposal
    )
}

/// O tipo da marca de uma linha gravada antes do código existir, pelo prefixo português do
/// motivo (RULE-app-i18n-07). As linhas novas já trazem `stale_kind`.
pub fn legacy_stale_kind(reason: &str) -> Option<StaleKind> {
    [("órfão", StaleKind::Orphan), ("esquecido", StaleKind::Forgotten), ("duplicado", StaleKind::Duplicate)]
        .into_iter()
        .find(|(prefix, _)| reason.starts_with(prefix))
        .map(|(_, kind)| kind)
}

/// Completa o tipo da marca de um encerramento antigo, para a tela decidir só pelo código.
fn with_stale_kind(mut line: PressureAuditLine) -> PressureAuditLine {
    if line.audit.action == PressureAuditKind::Kill && line.audit.stale_kind.is_none() {
        line.audit.stale_kind = line.audit.reason.as_deref().and_then(legacy_stale_kind);
    }
    line
}

/// Uma ação que não aconteceu e espera o dono.
pub fn is_pending(kind: PressureAuditKind) -> bool {
    matches!(
        kind,
        PressureAuditKind::BrakeRefused
            | PressureAuditKind::KillRefused
            | PressureAuditKind::EmergencyRefused
            | PressureAuditKind::EmergencyLimit
            | PressureAuditKind::CpuCapRefused
    )
}

pub fn build(
    data_dir: &Path,
    session: Option<&AwaySession>,
    now_ms: u64,
    emergency_pct: f32,
    notices: Vec<NoticeView>,
    uncertain: Option<UncertainItems>,
) -> AwayReport {
    let Some(session) = session else {
        return AwayReport {
            session: None,
            period_end_ms: None,
            rows: Vec::new(),
            memory_freed_bytes: 0,
            disk_freed_bytes: 0,
            stops: Vec::new(),
            crashes: 0,
            notices: Vec::new(),
            pending_count: 0,
            uncertain,
            last_stop: None,
        };
    };
    let from = session.started_at_ms;
    let to = session.period_end_ms(now_ms);
    let rows: Vec<PressureAuditLine> = history::read_pressure_audits(data_dir, from as i64, to as i64)
        .into_iter()
        .filter(|line| on_timeline(line.audit.action))
        .map(with_stale_kind)
        .collect();
    let memory_freed_bytes = rows
        .iter()
        .filter(|line| matches!(line.audit.action, PressureAuditKind::Kill | PressureAuditKind::EmergencyKill))
        .filter_map(|line| line.audit.freed_bytes)
        .sum();
    let disk_freed_bytes = history::read_batches(data_dir)
        .iter()
        .filter(|batch| batch.finished_at_ms.is_some_and(|at| at >= from as i64 && at <= to as i64))
        .map(|batch| batch.freed_bytes)
        .sum();
    let crashes = session.stops.iter().filter(|stop| stop.peak_memory_pct >= emergency_pct).count();
    let notices: Vec<NoticeView> = notices.into_iter().filter(|n| n.created_at_ms >= from && n.created_at_ms <= to).collect();
    let pending_count = rows.iter().filter(|line| is_pending(line.audit.action)).count()
        + notices.iter().filter(|n| n.state == NoticeState::NotDelivered).count();
    let last_stop = recorder::load_last_stop(data_dir).filter(|stop| session.is_on_at(stop.stopped_at_ms));
    AwayReport {
        session: Some(session.clone()),
        period_end_ms: Some(to),
        rows,
        memory_freed_bytes,
        disk_freed_bytes,
        stops: session.stops.clone(),
        crashes,
        notices,
        pending_count,
        uncertain,
        last_stop,
    }
}
