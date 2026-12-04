//! Estado do drive pelos limites (AC-01) e a RULE-08: quando uma leitura conta como cruzamento,
//! quando ela dispara a análise automática e quando sai a notificação de crítico.
//!
//! Máquina de estados pura: o relógio e a idade da lista chegam em cada leitura, e quem chama
//! conta se a análise pedida começou.
use serde::Serialize;

use crate::scan::ScanTrigger;

/// GB como o Windows exibe (1024³ bytes).
pub const BYTES_PER_GB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Só volta a contar cruzamento depois de uma leitura acima de aviso + 1 GB.
pub const REARM_MARGIN_GB: f64 = 1.0;
/// Intervalo mínimo entre duas análises automáticas.
pub const AUTO_SCAN_SPACING_MS: i64 = 6 * 60 * 60 * 1000;
/// Ao entrar no crítico, uma lista mais velha que isto é refeita mesmo dentro das 6 h.
pub const STALE_LIST_MS: i64 = 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DiskState {
    Healthy,
    Warning,
    Critical,
}

/// Saudável com `warning_gb` ou mais, aviso abaixo de `warning_gb`, crítico abaixo de `critical_gb`.
pub fn classify(free_bytes: u64, warning_gb: f64, critical_gb: f64) -> DiskState {
    let free = free_bytes as f64;
    if free < critical_gb * BYTES_PER_GB {
        DiskState::Critical
    } else if free < warning_gb * BYTES_PER_GB {
        DiskState::Warning
    } else {
        DiskState::Healthy
    }
}

/// Uma leitura do C: com os limites em vigor e a lista atual.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub free_bytes: u64,
    pub warning_gb: f64,
    pub critical_gb: f64,
    pub now_ms: i64,
    /// Início da varredura da lista mostrada; `None` sem lista.
    pub list_started_at_ms: Option<i64>,
}

/// O que a leitura pede: a análise automática (com o gatilho) e a notificação de crítico.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Decision {
    pub scan: Option<ScanTrigger>,
    pub notify_critical: bool,
}

#[derive(Debug, Clone)]
pub struct CrossingTracker {
    /// A próxima leitura abaixo do aviso conta como cruzamento.
    armed: bool,
    /// Dentro do cruzamento atual, uma leitura já foi crítica (a notificação já saiu).
    critical_entered: bool,
    /// Análise pedida que não pôde começar (um lote em andamento): sai na próxima leitura.
    pending: Option<ScanTrigger>,
    last_auto_scan_ms: Option<i64>,
}

impl Default for CrossingTracker {
    /// A primeira leitura depois de abrir o app conta como cruzamento.
    fn default() -> Self {
        Self { armed: true, critical_entered: false, pending: None, last_auto_scan_ms: None }
    }
}

impl CrossingTracker {
    /// Limites novos salvos: a próxima leitura abaixo do aviso conta como cruzamento.
    pub fn rearm(&mut self) {
        self.armed = true;
    }

    pub fn observe(&mut self, reading: Reading) -> Decision {
        let free = reading.free_bytes as f64;
        if free >= (reading.warning_gb + REARM_MARGIN_GB) * BYTES_PER_GB {
            self.armed = true;
            self.pending = None;
        }
        let state = classify(reading.free_bytes, reading.warning_gb, reading.critical_gb);
        if state == DiskState::Healthy {
            return Decision::default();
        }
        let is_critical = state == DiskState::Critical;
        let is_list_stale = reading
            .list_started_at_ms
            .is_none_or(|started| reading.now_ms - started > STALE_LIST_MS);
        let mut decision = Decision::default();
        if self.armed {
            // Cruzamento novo: no máximo uma análise, a 6 h da anterior, salvo no crítico com lista velha.
            self.armed = false;
            self.critical_entered = is_critical;
            self.pending = None;
            let is_spaced = self
                .last_auto_scan_ms
                .is_none_or(|last| reading.now_ms - last >= AUTO_SCAN_SPACING_MS);
            if is_spaced || (is_critical && is_list_stale) {
                decision.scan = Some(if is_critical { ScanTrigger::Critical } else { ScanTrigger::Warning });
            }
            decision.notify_critical = is_critical;
        } else if is_critical && !self.critical_entered {
            // Entrou no crítico dentro do mesmo cruzamento: notifica uma vez e refaz só lista velha.
            self.critical_entered = true;
            decision.notify_critical = true;
            if is_list_stale {
                decision.scan = Some(ScanTrigger::Critical);
            }
        }
        if decision.scan.is_some() {
            self.pending = None;
        } else {
            decision.scan = self.pending.take();
        }
        decision
    }

    /// A análise automática pedida começou.
    pub fn scan_started(&mut self, now_ms: i64) {
        self.last_auto_scan_ms = Some(now_ms);
    }

    /// A análise pedida esperou um lote: a próxima leitura abaixo do aviso pede de novo.
    pub fn scan_deferred(&mut self, trigger: ScanTrigger) {
        self.pending = Some(trigger);
    }
}
