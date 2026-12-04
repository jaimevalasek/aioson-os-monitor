//! Estado compartilhado do processo: pasta de dados, configurações, a última leitura do C:, a
//! varredura, a proposta de lote mostrada no modal e o lote em execução, com uma trava única de
//! operação (RULE-15) e a marca de uma ação da quarentena em andamento.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::ai::{AiReview, AiReviewState};
use crate::batch::{BatchProposal, BatchView};
use crate::history::ReadingLog;
use crate::monitor::DiskReading;
use crate::scan::service::{ScanProgress, ScanSnapshot, ScanStatus};
use crate::scan::{ScanReport, apply_protection};
use crate::settings::{LoadedSettings, Settings, store};

/// O que o app está fazendo agora: uma operação por vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Idle,
    Scanning,
    RunningBatch,
}

pub const SCAN_BUSY: &str = "Uma análise já está em andamento.";
pub const SCAN_BLOCKED_BY_BATCH: &str = "Uma limpeza está em andamento. Analise de novo quando ela terminar.";
pub const BATCH_BLOCKED_BY_SCAN: &str = "Uma análise está em andamento. Confirme o lote quando ela terminar.";
pub const BATCH_BUSY: &str = "Outra limpeza já está em andamento.";
pub const BATCH_BLOCKED_BY_QUARANTINE: &str = "Uma ação da quarentena está em andamento. Confirme o lote quando ela terminar.";
pub const QUARANTINE_BLOCKED_BY_BATCH: &str = "Uma limpeza está em andamento. Restaurar e apagar voltam quando ela terminar.";
pub const QUARANTINE_BUSY: &str = "Outra ação da quarentena já está em andamento.";

pub struct AppState {
    data_dir: PathBuf,
    settings: Mutex<LoadedSettings>,
    reading: Mutex<DiskReading>,
    // Ordem das travas: `operation`, depois `scan`, depois `previous_report`.
    operation: Mutex<Operation>,
    scan: Mutex<ScanSnapshot>,
    /// Relatório anterior: a tela pode continuar nele enquanto a lista nova espera (AC-54).
    previous_report: Mutex<Option<ScanReport>>,
    proposal: Mutex<Option<BatchProposal>>,
    batch: Mutex<Option<BatchView>>,
    cancel: AtomicBool,
    /// Restaurar, apagar agora ou expirar em andamento; lido e trocado sob a trava de `operation`.
    quarantine_busy: AtomicBool,
    readings: ReadingLog,
}

/// Trava um `Mutex`, seguindo mesmo depois de uma thread ter entrado em pânico com ele.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl AppState {
    pub fn new(data_dir: PathBuf, settings: LoadedSettings) -> Self {
        Self {
            data_dir,
            settings: Mutex::new(settings),
            reading: Mutex::new(Err("Ainda sem leitura do C:.".to_string())),
            operation: Mutex::new(Operation::Idle),
            scan: Mutex::new(ScanSnapshot::default()),
            previous_report: Mutex::new(None),
            proposal: Mutex::new(None),
            batch: Mutex::new(None),
            cancel: AtomicBool::new(false),
            quarantine_busy: AtomicBool::new(false),
            readings: ReadingLog::default(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).settings.clone()
    }

    pub fn loaded_settings(&self) -> LoadedSettings {
        lock(&self.settings).clone()
    }

    /// Aplica `change`, grava o arquivo e só então passa a valer.
    pub fn update_settings(&self, change: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
        let mut loaded = lock(&self.settings);
        let mut next = loaded.settings.clone();
        change(&mut next);
        store::save(&self.data_dir, &next, loaded.warning.is_some())
            .map_err(|err| format!("Não foi possível gravar as configurações ({err})."))?;
        *loaded = LoadedSettings { settings: next.clone(), warning: None };
        Ok(next)
    }

    pub fn reading(&self) -> DiskReading {
        lock(&self.reading).clone()
    }

    pub fn set_reading(&self, reading: DiskReading) {
        *lock(&self.reading) = reading;
    }

    pub fn readings(&self) -> &ReadingLog {
        &self.readings
    }

    pub fn operation(&self) -> Operation {
        *lock(&self.operation)
    }

    pub fn scan_snapshot(&self) -> ScanSnapshot {
        lock(&self.scan).clone()
    }

    /// Início da varredura da lista atual, sem copiar o relatório (o monitor pergunta a cada leitura).
    pub fn report_started_at_ms(&self) -> Option<i64> {
        lock(&self.scan).report.as_ref().map(|report| report.started_at_ms)
    }

    /// Marca a varredura como em andamento; recusa durante outra varredura ou um lote (RULE-15).
    pub fn begin_scan(&self) -> Result<(), String> {
        let mut operation = lock(&self.operation);
        match *operation {
            Operation::Scanning => return Err(SCAN_BUSY.to_string()),
            Operation::RunningBatch => return Err(SCAN_BLOCKED_BY_BATCH.to_string()),
            Operation::Idle => {}
        }
        *operation = Operation::Scanning;
        let mut scan = lock(&self.scan);
        scan.status = ScanStatus::Scanning;
        scan.progress = Some(ScanProgress::default());
        scan.error = None;
        Ok(())
    }

    pub fn set_scan_progress(&self, progress: ScanProgress) {
        lock(&self.scan).progress = Some(progress);
    }

    /// Guarda o relatório novo com a proteção das configurações de agora: um "Ignorar sempre"
    /// feito durante a varredura vale também para a lista nova. O anterior fica guardado.
    pub fn finish_scan(&self, mut report: ScanReport) {
        apply_protection(&mut report.candidates, &self.settings().protected_paths);
        let mut operation = lock(&self.operation);
        let mut scan = lock(&self.scan);
        scan.status = ScanStatus::Idle;
        scan.progress = None;
        let previous = scan.report.replace(report);
        *lock(&self.previous_report) = previous;
        *operation = Operation::Idle;
    }

    pub fn fail_scan(&self, error: String) {
        let mut operation = lock(&self.operation);
        let mut scan = lock(&self.scan);
        scan.status = ScanStatus::Idle;
        scan.progress = None;
        scan.error = Some(error);
        *operation = Operation::Idle;
    }

    /// O relatório que a tela mostra, pelo início da varredura (o atual ou o anterior).
    pub fn report_by_started_at(&self, started_at_ms: i64) -> Option<ScanReport> {
        let scan = lock(&self.scan);
        if let Some(report) = scan.report.as_ref().filter(|r| r.started_at_ms == started_at_ms) {
            return Some(report.clone());
        }
        lock(&self.previous_report).as_ref().filter(|r| r.started_at_ms == started_at_ms).cloned()
    }

    fn update_reports(&self, mut change: impl FnMut(&mut ScanReport)) {
        let mut scan = lock(&self.scan);
        if let Some(report) = scan.report.as_mut() {
            change(report);
        }
        if let Some(report) = lock(&self.previous_report).as_mut() {
            change(report);
        }
    }

    /// Recalcula a proteção dos relatórios guardados com os caminhos protegidos atuais.
    pub fn reapply_protection(&self, protected_paths: &[String]) {
        self.update_reports(|report| apply_protection(&mut report.candidates, protected_paths));
    }

    /// Muda o relatório `started_at_ms` (o atual ou o anterior) e devolve uma cópia dele.
    fn update_report(&self, started_at_ms: i64, change: impl FnOnce(&mut ScanReport)) -> Option<ScanReport> {
        let protected_paths = self.settings().protected_paths;
        let mut scan = lock(&self.scan);
        let mut previous = lock(&self.previous_report);
        let report = match scan.report.as_mut().filter(|r| r.started_at_ms == started_at_ms) {
            Some(report) => report,
            None => previous.as_mut().filter(|r| r.started_at_ms == started_at_ms)?,
        };
        change(report);
        apply_protection(&mut report.candidates, &protected_paths);
        Some(report.clone())
    }

    /// Resposta da IA (AC-17, AC-53): a revisão de cada item e o estado da lista. Muda só a lista;
    /// a proposta do modal e o lote em execução foram montados antes e não mudam.
    pub fn apply_ai_review(&self, started_at_ms: i64, ai: AiReviewState, reviews: &HashMap<String, AiReview>) -> Option<ScanReport> {
        self.update_report(started_at_ms, |report| {
            report.ai = ai;
            for candidate in &mut report.candidates {
                candidate.review = reviews.get(&candidate.id).cloned();
            }
        })
    }

    /// "Tentar de novo": a lista volta para "IA analisando", sem as revisões anteriores.
    pub fn restart_ai_review(&self, started_at_ms: i64, ai: AiReviewState) -> Option<ScanReport> {
        self.apply_ai_review(started_at_ms, ai, &HashMap::new())
    }

    /// Tira dos relatórios os itens que o lote removeu (os pulados e falhos continuam).
    pub fn remove_candidates(&self, ids: &[String]) {
        self.update_reports(|report| report.candidates.retain(|c| !ids.contains(&c.id)));
    }

    /// Recusa começar um lote durante uma varredura ou outro lote (RULE-15).
    pub fn check_can_start_batch(&self) -> Result<(), String> {
        let operation = lock(&self.operation);
        self.batch_refusal(*operation).map_or(Ok(()), Err)
    }

    fn batch_refusal(&self, operation: Operation) -> Option<String> {
        match operation {
            Operation::Scanning => Some(BATCH_BLOCKED_BY_SCAN.to_string()),
            Operation::RunningBatch => Some(BATCH_BUSY.to_string()),
            Operation::Idle if self.quarantine_busy.load(Ordering::SeqCst) => Some(BATCH_BLOCKED_BY_QUARANTINE.to_string()),
            Operation::Idle => None,
        }
    }

    pub fn begin_batch(&self) -> Result<(), String> {
        let mut operation = lock(&self.operation);
        if let Some(reason) = self.batch_refusal(*operation) {
            return Err(reason);
        }
        *operation = Operation::RunningBatch;
        self.cancel.store(false, Ordering::SeqCst);
        Ok(())
    }

    pub fn end_batch(&self) {
        let mut operation = lock(&self.operation);
        if *operation == Operation::RunningBatch {
            *operation = Operation::Idle;
        }
    }

    /// Restaurar, apagar agora e expirar ficam desabilitados com um lote em execução (RULE-15).
    pub fn quarantine_blocked_reason(&self) -> Option<String> {
        (*lock(&self.operation) == Operation::RunningBatch).then(|| QUARANTINE_BLOCKED_BY_BATCH.to_string())
    }

    /// Marca uma ação da quarentena; recusa durante um lote ou outra ação da quarentena.
    pub fn begin_quarantine(&self) -> Result<(), String> {
        let operation = lock(&self.operation);
        if *operation == Operation::RunningBatch {
            return Err(QUARANTINE_BLOCKED_BY_BATCH.to_string());
        }
        if self.quarantine_busy.swap(true, Ordering::SeqCst) {
            return Err(QUARANTINE_BUSY.to_string());
        }
        Ok(())
    }

    pub fn end_quarantine(&self) {
        let _operation = lock(&self.operation);
        self.quarantine_busy.store(false, Ordering::SeqCst);
    }

    /// Guarda a proposta mostrada no modal (substitui uma anterior não confirmada).
    pub fn set_proposal(&self, proposal: BatchProposal) {
        *lock(&self.proposal) = Some(proposal);
    }

    pub fn take_proposal(&self) -> Option<BatchProposal> {
        lock(&self.proposal).take()
    }

    /// "Cancelar" no modal: a proposta mostrada deixa de valer.
    pub fn discard_proposal(&self, id: &str) {
        let mut proposal = lock(&self.proposal);
        if proposal.as_ref().is_some_and(|p| p.id() == id) {
            *proposal = None;
        }
    }

    pub fn batch_view(&self) -> Option<BatchView> {
        lock(&self.batch).clone()
    }

    pub fn set_batch_view(&self, view: Option<BatchView>) {
        *lock(&self.batch) = view;
    }

    pub fn cancel_flag(&self) -> &AtomicBool {
        &self.cancel
    }

    /// "Cancelar" na execução: termina o item atual e para (AC-31).
    pub fn request_cancel(&self) -> Result<BatchView, String> {
        if *lock(&self.operation) != Operation::RunningBatch {
            return Err("Nenhuma limpeza em andamento.".to_string());
        }
        self.cancel.store(true, Ordering::SeqCst);
        let mut batch = lock(&self.batch);
        let view = batch.as_mut().ok_or_else(|| "Nenhuma limpeza em andamento.".to_string())?;
        view.cancel_requested = true;
        Ok(view.clone())
    }
}
