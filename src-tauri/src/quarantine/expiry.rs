//! Saída do destino (AC-36): a expiração remove os itens cuja data fixada na confirmação do lote já
//! passou — a única remoção sem novo clique (RULE-01) —, e "Apagar agora" remove um item na hora.
//! Item preso por falha nunca expira; com o destino indisponível, a expiração espera.
use std::path::Path;

use super::index::{self, QuarantineRecord, RecordState};
use super::restore::NOT_IN_QUARANTINE;
use super::unavailable_reason;
use crate::batch::actions;
use crate::history::{self, QuarantineEvent, QuarantineEventKind};

#[derive(Debug, Default)]
pub struct ExpiryReport {
    pub expired: Vec<QuarantineRecord>,
    /// Vencidos que não saíram por inteiro; tentam de novo na próxima leitura.
    pub failed: Vec<(QuarantineRecord, String)>,
    /// Vencidos esperando o destino voltar.
    pub paused: usize,
}

impl ExpiryReport {
    pub fn changed(&self) -> bool {
        !self.expired.is_empty() || !self.failed.is_empty()
    }
}

fn remove_from_destination(record: &QuarantineRecord) -> Option<String> {
    actions::remove_entries(std::slice::from_ref(&record.dir)).reason()
}

/// Remove os itens vencidos em `now_ms` (inclusive os que venceram com o app fechado).
pub fn run(data_dir: &Path, now_ms: i64) -> ExpiryReport {
    let mut report = ExpiryReport::default();
    let due = index::read(data_dir)
        .into_iter()
        .filter(|record| record.state == RecordState::Active && record.expires_at_ms <= now_ms);
    for record in due {
        if unavailable_reason(&record.root).is_some() {
            report.paused += 1;
            continue;
        }
        match remove_from_destination(&record) {
            None => report.expired.push(record),
            Some(reason) => report.failed.push((record, reason)),
        }
    }
    if report.expired.is_empty() {
        return report;
    }
    let ids: Vec<&str> = report.expired.iter().map(|r| r.id.as_str()).collect();
    if index::update(data_dir, |records| records.retain(|r| !ids.contains(&r.id.as_str()))).is_ok() {
        for record in &report.expired {
            history::record_quarantine(data_dir, &QuarantineEvent::new(now_ms, QuarantineEventKind::Expired, record, 0, 0));
        }
    }
    report
}

/// "Apagar agora" confirmado no modal: o item sai do destino na hora.
pub fn purge_now(data_dir: &Path, id: &str, now_ms: i64) -> Result<QuarantineRecord, String> {
    let record = index::find(data_dir, id).ok_or_else(|| NOT_IN_QUARANTINE.to_string())?;
    if let Some(reason) = unavailable_reason(&record.root) {
        return Err(format!("Apagar está pausado: {reason}."));
    }
    if let Some(reason) = remove_from_destination(&record) {
        return Err(format!("Não deu para apagar tudo do destino ({reason}). O item continua na quarentena."));
    }
    index::update(data_dir, |records| records.retain(|r| r.id != record.id))
        .map_err(|err| format!("O item saiu do destino, mas o índice da quarentena não pôde ser gravado ({err})."))?;
    history::record_quarantine(data_dir, &QuarantineEvent::new(now_ms, QuarantineEventKind::Purged, &record, 0, 0));
    Ok(record)
}
