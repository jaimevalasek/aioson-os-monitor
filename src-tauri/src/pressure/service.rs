//! Laço de pressão: a cada 2 s lê memória, CPU e processos, classifica, monta as árvores do Play,
//! passa a leitura à escada (degraus 1 a 3) e à emergência (degrau 4), grava o gravador de voo, a
//! auditoria e os avisos às sessões, notifica uma vez por episódio, mostra a janela de aviso da
//! contagem, consulta a IA conselheira uma vez por episódio, abre o portão da limpeza automática do
//! regenerável e avisa as janelas (`pressure://status`).
//! Roda numa thread própria com prioridade acima
//! do normal, independente da janela. Os comandos do dono ("Frear", "Soltar freio", "Desfazer",
//! "Pausar", "Retomar", "Encerrar", "Cancelar") entram no laço por um canal e agem sobre a última
//! leitura; "Encerrar agora" pede uma leitura nova antes de conferir e encerrar (RULE-13).
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};

use super::advice::ADVICE_SCHEMA;
use super::advisor::{AdviceHands, Advisor, AdvisorInput, AiChoice};
use super::alerts::{self, AuditTrail};
use super::autoclean;
use super::autoclean_service;
use super::away_service;
use super::config::{self, PressureConfig};
use super::control::ProcessKey;
use super::control::WindowsControl;
use super::emergency::{Emergency, EmergencyEvent, EmergencyInput};
use super::journal::{self, ActionJournal, Recovered};
use super::ladder::{Decider, Ladder, LadderEvent, TickInput};
use super::outcomes;
use super::processes::ProcessReader;
use super::recorder::{self, FlightRecorder};
use super::relief::KillReport;
use super::sampler::Sampler;
use super::trees::{FsEnvironment, WorkTree};
use super::{PLAY_ROOT_PID_ENV, SAMPLE_INTERVAL_MS};
use crate::ai::provider::CliRunner;
use crate::app_state::{AppState, lock};
use crate::history::{self, AuditEvent, PressureAudit, PressureAuditKind};
use crate::i18n::{t, t_with};
use crate::monitor::{now_ms, tray};

pub use super::reading::{HistoryPoint, PressureMonitor, PressureSnapshot, PressureView, SampleView, recorder_sample};

pub const STATUS_EVENT: &str = "pressure://status";
pub const ERROR_EVENT: &str = "pressure://error";

/// Um comando do dono para a escada.
#[derive(Debug, Clone)]
pub enum LadderCommand {
    Brake(String),
    Release(String),
    /// "Desfazer" da notificação: tira o freio do degrau 1 de agora.
    UndoAuto,
    /// "Pausar" confirmado no modal (degrau 2 ou detalhe).
    Pause(String),
    /// "Retomar agora" e "Retomar".
    Resume(String),
    /// "Encerrar" confirmado no modal; `from_ladder` é o degrau 3 ("Encerrar os N").
    Kill { tree_ids: Vec<String>, from_ladder: bool },
    /// "Cancelar" na contagem da emergência.
    CancelEmergency,
    /// "Encerrar agora" na contagem: confere numa leitura nova e encerra.
    KillEmergencyNow,
    /// "Desfazer" do teto de CPU.
    Uncap(String),
}

/// O que um comando devolve à tela.
#[derive(Debug, Clone, PartialEq)]
pub enum CommandOutcome {
    Done,
    Killed(KillReport),
}

enum Wake {
    Refresh,
    Command(LadderCommand, Sender<Result<CommandOutcome, String>>),
}

/// Estado da pressão no processo do app.
pub struct PressureState {
    view: Mutex<Option<PressureView>>,
    history: Mutex<VecDeque<HistoryPoint>>,
    recorder: Mutex<Option<FlightRecorder>>,
    wake: Mutex<Option<Sender<Wake>>>,
    config: Mutex<PressureConfig>,
    config_warning: Mutex<Option<String>>,
    journal: Arc<Mutex<ActionJournal>>,
    halted: Arc<AtomicBool>,
    /// O sinal da chamada da IA conselheira em curso: a saída do app cancela a CLI.
    advisor_cancel: Mutex<Option<Arc<AtomicBool>>>,
}

impl PressureState {
    pub fn new(data_dir: &std::path::Path) -> Self {
        let loaded = config::load(data_dir);
        Self {
            view: Mutex::new(None),
            history: Mutex::new(VecDeque::new()),
            recorder: Mutex::new(None),
            wake: Mutex::new(None),
            config: Mutex::new(loaded.config),
            config_warning: Mutex::new(loaded.warning),
            journal: Arc::new(Mutex::new(ActionJournal::new(data_dir))),
            halted: Arc::new(AtomicBool::new(false)),
            advisor_cancel: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> PressureSnapshot {
        PressureSnapshot {
            view: lock(&self.view).clone(),
            history: lock(&self.history).iter().copied().collect(),
            last_stop: None,
        }
    }

    /// A última leitura, sem o gravador.
    pub fn view(&self) -> Option<PressureView> {
        lock(&self.view).clone()
    }

    pub fn config(&self) -> PressureConfig {
        lock(&self.config).clone()
    }

    pub fn config_warning(&self) -> Option<String> {
        lock(&self.config_warning).clone()
    }

    /// Troca as configurações em memória (já gravadas) e tira o aviso de arquivo ilegível.
    pub fn set_config(&self, config: PressureConfig) {
        *lock(&self.config) = config;
        *lock(&self.config_warning) = None;
    }

    /// A árvore da última leitura, para "Nunca tocar" a partir da Saúde.
    pub fn tree(&self, id: &str) -> Option<WorkTree> {
        lock(&self.view).as_ref().and_then(|view| view.trees.iter().find(|tree| tree.id == id).cloned())
    }

    fn push(&self, view: &PressureView) {
        if let Some(sample) = recorder_sample(view) {
            let mut history = lock(&self.history);
            history.push_back(HistoryPoint::from(&sample));
            while history.front().is_some_and(|p| view.read_at_ms.saturating_sub(p.at_ms) > recorder::WINDOW_MS) {
                history.pop_front();
            }
            if let Some(recorder) = lock(&self.recorder).as_mut() {
                let _ = recorder.record(&sample);
            }
        }
        *lock(&self.view) = Some(view.clone());
    }
}

fn play_root_from_env() -> Option<u32> {
    std::env::var(PLAY_ROOT_PID_ENV).ok().and_then(|value| value.trim().parse().ok())
}

fn restored_audit(key: ProcessKey, error: Option<&str>, what: &str, kind: PressureAuditKind) -> PressureAudit {
    PressureAudit {
        action: kind,
        tree: format!("PID {}", key.pid),
        project: String::new(),
        tree_id: format!("{}-{}", key.pid, key.started_at_s),
        metric: None,
        threshold_pct: None,
        mode: alerts::MODE_PRESENT.to_string(),
        decided_by: "rule".to_string(),
        memory_before_pct: None,
        cpu_before_pct: None,
        memory_after_pct: None,
        cpu_after_pct: None,
        reason: Some(match error {
            Some(error) => t_with("pressure_be.recovered.failed", &[("what", &t(what)), ("error", &error)]),
            None => t(what),
        }),
        freed_bytes: None,
        stale_kind: None,
    }
}

/// Uma linha por pausa retomada e por freio desfeito ao iniciar ou ao sair (RULE-07).
fn recovered_audits(recovered: &Recovered, kind: PressureAuditKind) -> Vec<PressureAudit> {
    let resumed = recovered
        .resumed
        .iter()
        .map(|r| restored_audit(r.entry.key, r.error.as_ref().map(|e| e.reason.as_str()), "pressure_be.recovered.resumed", kind));
    let uncapped = recovered
        .uncapped
        .iter()
        .map(|r| restored_audit(r.entry.key, r.error.as_ref().map(|e| e.reason.as_str()), "pressure_be.recovered.uncapped", kind));
    let restored = recovered
        .restored
        .iter()
        .map(|r| restored_audit(r.entry.key, r.error.as_ref().map(|e| e.reason.as_str()), "pressure_be.recovered.restored", kind));
    resumed.chain(uncapped).chain(restored).collect()
}

fn write_audits(app: &AppHandle, records: &[PressureAudit]) {
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    let at_ms = now_ms() as i64;
    for record in records {
        history::audit(&data_dir, at_ms, &AuditEvent::PressureAction(record));
    }
}

/// Ao iniciar: desfaz o que uma parada deixou no diário (BR-15), abre o gravador de voo com os
/// últimos 10 min para o gráfico (AC-PG-48), guarda "Antes da última parada" quando a última saída
/// não foi normal (AC-PG-49) e devolve o modo ausente ligado (AC-PG-37).
pub fn start(app: &AppHandle) {
    let state = app.state::<PressureState>();
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    let recovered = journal::recover(&WindowsControl, &data_dir);
    write_audits(app, &recovered_audits(&recovered, PressureAuditKind::RestoredOnStart));
    let mut stop = None;
    if let Ok((recorder, load)) = FlightRecorder::open(&data_dir) {
        let now = now_ms();
        stop = recorder::last_stop(&load, now, super::away::booted_at_ms(now));
        if let Some(stop) = &stop {
            let _ = recorder::save_last_stop(&data_dir, stop);
        }
        let mut history = lock(&state.history);
        history.extend(recorder::window(&load.samples, now).iter().map(HistoryPoint::from));
        *lock(&state.recorder) = Some(recorder);
    }
    away_service::start(app, stop);
}

/// Saída normal do app: retoma as pausas, tira os tetos de CPU e desfaz freios e preventivos antes
/// de fechar (RULE-07) e grava a marca no gravador de voo.
pub fn on_exit(app: &AppHandle) {
    let Some(state) = app.try_state::<PressureState>() else { return };
    if let Some(cancel) = lock(&state.advisor_cancel).take() {
        cancel.store(true, Ordering::SeqCst);
    }
    let recovered = {
        let mut journal = lock(&state.journal);
        // Sob o lock do diário: a escada não age de novo depois daqui.
        state.halted.store(true, Ordering::SeqCst);
        journal::release_all(&WindowsControl, &mut journal)
    };
    write_audits(app, &recovered_audits(&recovered, PressureAuditKind::RestoredOnExit));
    if let Some(recorder) = lock(&state.recorder).as_mut() {
        let _ = recorder.mark_clean_exit();
    }
}

pub fn cancel_advisor(app: &AppHandle) {
    if let Some(cancel) = lock(&app.state::<PressureState>().advisor_cancel).take() {
        cancel.store(true, Ordering::SeqCst);
    }
    refresh(app);
}

/// "Tentar de novo" e configurações novas: a próxima leitura sai agora.
pub fn refresh(app: &AppHandle) {
    if let Some(wake) = lock(&app.state::<PressureState>().wake).as_ref() {
        let _ = wake.send(Wake::Refresh);
    }
}

/// Manda um comando à escada e espera o resultado (no máximo alguns segundos).
pub fn command(app: &AppHandle, command: LadderCommand) -> Result<CommandOutcome, String> {
    let (reply, answer) = mpsc::channel();
    {
        let state = app.state::<PressureState>();
        let wake = lock(&state.wake);
        let wake = wake.as_ref().ok_or_else(|| t("pressure_be.monitor.not_started"))?;
        wake.send(Wake::Command(command, reply)).map_err(|_| t("pressure_be.monitor.stopped"))?;
    }
    answer
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| t("pressure_be.monitor.timed_out"))?
}

#[cfg(windows)]
fn raise_thread_priority() {
    /// `THREAD_PRIORITY_ABOVE_NORMAL`.
    const ABOVE_NORMAL: i32 = 1;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    // SAFETY: o pseudo-handle da thread atual é sempre válido.
    unsafe {
        SetThreadPriority(GetCurrentThread(), ABOVE_NORMAL);
    }
}

#[cfg(not(windows))]
fn raise_thread_priority() {}

fn emit(app: &AppHandle, view: &PressureView) {
    let _ = app.emit(STATUS_EVENT, view);
    if let Some(error) = view.sample_error.as_ref().or(view.processes_error.as_ref()) {
        let _ = app.emit(ERROR_EVENT, error);
    }
}

/// O que o laço guarda entre leituras além do monitor.
struct LoopState {
    started: Instant,
    recovery: super::recovery::Recovery,
    ladder: Ladder,
    emergency: Emergency,
    advisor: Advisor,
    audits: AuditTrail,
    last: Option<PressureView>,
    data_dir: PathBuf,
    /// "Encerrar agora" espera a leitura nova para conferir e responder.
    kill_now: Option<Sender<Result<CommandOutcome, String>>>,
}

impl LoopState {
    fn run_command(&mut self, app: &AppHandle, command: LadderCommand) -> Result<CommandOutcome, String> {
        let config = app.state::<PressureState>().config();
        let now = now_ms();
        let mut outcome = CommandOutcome::Done;
        let before_trees: Vec<WorkTree> = self.last.as_ref().map(|view| view.trees.clone()).unwrap_or_default();
        let mut emergency_events: Vec<EmergencyEvent> = Vec::new();
        let events: Vec<LadderEvent> = match command {
            LadderCommand::Brake(id) => self.ladder.brake(&id, now, &config)?,
            LadderCommand::Release(id) => self.ladder.release(&id, now, &config)?,
            LadderCommand::UndoAuto => {
                let target = self.ladder.auto_target().map(|tree| tree.id.clone()).ok_or_else(|| t("ladder_be.brake_gone"))?;
                self.ladder.release(&target, now, &config)?
            }
            LadderCommand::Pause(id) => self.ladder.pause(&id, now)?,
            LadderCommand::Resume(id) => self.ladder.resume(&id, now)?,
            LadderCommand::Kill { tree_ids, from_ladder } => {
                let (report, events) = self.ladder.kill(&tree_ids, from_ladder, now)?;
                // As árvores encerradas saem da tela agora, sem esperar a próxima leitura.
                if let Some(view) = self.last.as_mut() {
                    view.trees.retain(|tree| !report.killed.iter().any(|killed| killed.id == tree.id));
                }
                outcome = CommandOutcome::Killed(report);
                events
            }
            LadderCommand::CancelEmergency => {
                emergency_events = self.emergency.cancel(now)?;
                Vec::new()
            }
            LadderCommand::Uncap(id) => {
                emergency_events = self.emergency.uncap(&id)?;
                Vec::new()
            }
            // Tratado no laço, depois de uma leitura nova.
            LadderCommand::KillEmergencyNow => Vec::new(),
        };
        let before = self.last.as_ref().map(PressureView::reading).unwrap_or_default();
        let away = self.last.as_ref().is_some_and(|view| view.away_mode);
        self.audits.collect(&events, before, away);
        self.audits.collect_emergency(&emergency_events, before, away);
        outcomes::queue(&self.data_dir, outcomes::session_notices(&events, &[], &before_trees, before, &config, now));
        if let Some(view) = self.last.as_mut() {
            self.ladder.refresh_marks(&mut view.trees, &config);
            view.apply_ladder(&self.ladder);
            view.emergency = self.emergency.view();
            view.notices = outcomes::notice_views(&self.data_dir, now);
            *lock(&app.state::<PressureState>().view) = Some(view.clone());
            emit(app, view);
            outcomes::sync_alert_window(app, view.emergency.countdown.is_some());
        }
        Ok(outcome)
    }
}

/// Uma leitura completa: classificar, escada, emergência, auditoria, avisos, notificação, bandeja e
/// janelas.
fn tick(app: &AppHandle, monitor: &mut PressureMonitor, sampler: &mut Sampler, reader: &mut Option<ProcessReader>, run: &mut LoopState) {
    let now = now_ms();
    let sample = sampler.read(now).map_err(|err| t_with("pressure_be.sample_failed", &[("err", &err)]));
    if reader.is_none() {
        *reader = ProcessReader::new().ok();
    }
    let table = match reader.as_mut() {
        Some(reader) => reader.read(),
        None => Err(t("pressure_be.processes.reader_failed")),
    };
    let tools = table.as_ref().ok().map(autoclean::running_tools);
    let state = app.state::<PressureState>();
    let config = state.config();
    monitor.thresholds = config.thresholds();
    monitor.brake_applied = run.ladder.has_brake();
    // Modo ausente: fim pela duração, volta do dono e a autoridade da escada e da emergência.
    let away_mode = away_service::follow(app, now);
    monitor.ladder_exhausted = run.ladder.is_exhausted(away_mode);
    let mut view = monitor.tick(now, sample, table);
    if let Some(memory) = view.memory_state {
        app.state::<crate::ai::chat::Session>().emergency(memory == super::classify::MemoryState::Emergency);
    }
    view.away_mode = away_mode;
    view.away = away_service::view(app, now);
    let reading = view.reading();
    if view.sample.is_some() {
        write_audits(app, &run.audits.finish(reading));
    }
    let input = TickInput {
        now_ms: now,
        classification: monitor.classification,
        processes_ok: view.processes_error.is_none(),
        config: &config,
        away_mode,
    };
    let elapsed = run.started.elapsed().as_millis() as u64;
    run.recovery.prepare(elapsed, &view, &input, &mut run.ladder);
    let mut events = run.ladder.tick(&input, &mut view.trees);
    let handle = app.clone();
    run.recovery.finish(elapsed, &mut view, &config, &run.ladder, &mut events, move || {
        let state = handle.try_state::<PressureState>()?;
        (!state.halted.load(Ordering::SeqCst)).then(|| state.config())
    });
    let advised = follow_advisor(app, run, &view, monitor.classification, &config, now);
    if !advised.is_empty() {
        run.ladder.refresh_marks(&mut view.trees, &config);
        events.extend(advised);
    }
    // O que o modo ausente encerrou sai da tela agora, sem esperar a próxima leitura.
    view.trees.retain(|tree| !events.iter().any(|e| matches!(e, LadderEvent::Killed { tree: killed, .. } if killed.id == tree.id)));
    away_service::note_episodes(app, &events, now);
    view.apply_ladder(&run.ladder);
    run.audits.collect(&events, reading, away_mode);
    for notice in alerts::notices(&events, monitor.classification.as_ref(), reading, &monitor.thresholds, &view.trees) {
        alerts::show(app, &notice);
    }

    let trees_before = view.trees.clone();
    let emergency_events = follow_emergency(app, run, &mut view, monitor.classification, &config, now);
    outcomes::queue(&run.data_dir, outcomes::session_notices(&events, &emergency_events, &trees_before, reading, &config, now));
    view.emergency = run.emergency.view();
    view.notices = outcomes::notice_views(&run.data_dir, now);
    view.advisor = run.advisor.view();
    view.auto_clean = autoclean_service::follow(app, &view, tools);

    state.push(&view);
    emit(app, &view);
    outcomes::sync_alert_window(app, view.emergency.countdown.is_some());
    tray::refresh(app);
    run.last = Some(view);
}

/// A escada como as mãos da IA conselheira: o que ela escolheu e o app validou roda como
/// "sugerido pela IA" (RULE-04).
struct LadderHands<'a> {
    ladder: &'a mut Ladder,
    now_ms: u64,
    config: &'a PressureConfig,
}

impl AdviceHands for LadderHands<'_> {
    fn brake(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        self.ladder.brake_as(tree_id, self.now_ms, self.config, Decider::Ai)
    }

    fn pause(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        self.ladder.pause_as(tree_id, self.now_ms, Decider::Ai)
    }

    fn kill_stale(&mut self, tree_id: &str) -> Result<Vec<LadderEvent>, String> {
        self.ladder.kill_stale_as_ai(&[tree_id.to_string()], self.now_ms).map(|(_, events)| events)
    }
}

/// A IA conselheira sobre a mesma leitura (AC-PG-40 a AC-PG-43): o provedor, a reserva e o prazo
/// vêm das Configurações; o interruptor, de `pressure.json`. Devolve os eventos da escada que a
/// IA disparou (auditados com os da escada); as linhas próprias da IA entram no rastro com o
/// "depois" da próxima leitura.
fn follow_advisor(
    app: &AppHandle,
    run: &mut LoopState,
    view: &PressureView,
    classification: Option<super::classify::Classification>,
    config: &PressureConfig,
    now: u64,
) -> Vec<LadderEvent> {
    // Publish the new cancellation flag before a concurrent disable can finish.
    let state = app.state::<PressureState>();
    let mut cancellation = lock(&state.advisor_cancel);
    let settings = app.state::<AppState>().settings();
    let mut current = config.clone();
    current.ai_advisor &= lock(&state.config).ai_advisor;
    let input = AdvisorInput {
        now_ms: now,
        classification,
        trees: view.processes_error.is_none().then_some(view.trees.as_slice()),
        outside: &view.outside,
        reading: view.reading(),
        config: &current,
        ai: AiChoice::from_settings(&settings, &app.state::<crate::ai::catalog::CatalogState>()),
        away_mode: view.away_mode,
        step1_at_ms: run.ladder.step1_at_ms(),
    };
    let mut hands = LadderHands { ladder: &mut run.ladder, now_ms: now, config };
    let output = run.advisor.follow(&input, &mut hands);
    *cancellation = run.advisor.cancel_flag();
    run.audits.push(output.audits);
    output.events
}

/// Degrau 4 sobre a mesma leitura: a emergência, o "Encerrar agora" pendente (que confere nesta
/// leitura nova), a árvore encerrada fora da tela, a auditoria e as notificações.
fn follow_emergency(
    app: &AppHandle,
    run: &mut LoopState,
    view: &mut PressureView,
    classification: Option<super::classify::Classification>,
    config: &PressureConfig,
    now: u64,
) -> Vec<EmergencyEvent> {
    let reading = view.reading();
    let away_mode = view.away_mode;
    let trees_before = view.trees.clone();
    let mut emergency_events = run.emergency.follow(&EmergencyInput {
        now_ms: now,
        classification,
        reading,
        trees: view.processes_error.is_none().then_some(trees_before.as_slice()),
        outside: &view.outside,
        config,
        away_mode,
    });
    if let Some(reply) = run.kill_now.take() {
        let result = run.emergency.kill_now(now);
        if let Ok(more) = &result {
            emergency_events.extend(more.iter().cloned());
        }
        let answer = match result {
            Ok(more) => match more.iter().find_map(|event| match event {
                EmergencyEvent::Skipped { reason, .. } | EmergencyEvent::Refused { reason, .. } => Some(reason.clone()),
                _ => None,
            }) {
                Some(reason) => Err(t_with("emergency_be.kill_now_skipped", &[("reason", &reason)])),
                None => Ok(CommandOutcome::Done),
            },
            Err(err) => Err(err),
        };
        let _ = reply.send(answer);
    }
    for event in &emergency_events {
        if let EmergencyEvent::Killed { target, .. } = event
            && target.process.is_none()
        {
            view.trees.retain(|tree| tree.id != target.tree.id);
        }
    }
    run.audits.collect_emergency(&emergency_events, reading, away_mode);
    for notice in alerts::emergency_notices(&emergency_events, reading) {
        alerts::show(app, &notice);
    }
    emergency_events
}

/// Até quando o laço espera: a próxima leitura (2 s) ou o fim da contagem, o que vier antes.
fn wait_until(started: Instant, run: &LoopState) -> Instant {
    let next = started + Duration::from_millis(SAMPLE_INTERVAL_MS);
    match run.emergency.deadline_ms() {
        Some(due) => next.min(Instant::now() + Duration::from_millis(due.saturating_sub(now_ms()))),
        None => next,
    }
}

/// Laço de 2 s numa thread acima do normal (AC-PG-01, AC-PG-04).
pub fn spawn_loop(app: AppHandle) {
    let (wake, woken) = mpsc::channel::<Wake>();
    let state = app.state::<PressureState>();
    *lock(&state.wake) = Some(wake);
    let journal = Arc::clone(&state.journal);
    let halted = Arc::clone(&state.halted);
    thread::Builder::new()
        .name("pressure-monitor".into())
        .spawn(move || {
            raise_thread_priority();
            let dev_roots = app.state::<AppState>().settings().scan_roots.iter().map(PathBuf::from).collect();
            let data_dir = app.state::<AppState>().data_dir().to_path_buf();
            let logical_cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
            let mut monitor = PressureMonitor::new(Box::new(FsEnvironment::default()), play_root_from_env(), dev_roots);
            let mut sampler = Sampler::new();
            let mut reader: Option<ProcessReader> = None;
            let mut run = LoopState {
                recovery: Default::default(),
                started: Instant::now(),
                ladder: Ladder::new(Box::new(WindowsControl), Arc::clone(&journal), Arc::clone(&halted)),
                emergency: Emergency::new(Box::new(WindowsControl), journal, halted, logical_cpus),
                advisor: Advisor::new(Arc::new(CliRunner::with_schema(ADVICE_SCHEMA))),
                audits: AuditTrail::default(),
                last: None,
                data_dir,
                kill_now: None,
            };
            loop {
                let started = Instant::now();
                tick(&app, &mut monitor, &mut sampler, &mut reader, &mut run);
                loop {
                    let deadline = wait_until(started, &run);
                    match woken.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                        Ok(Wake::Command(LadderCommand::KillEmergencyNow, reply)) => {
                            // A conferência usa uma leitura nova, feita agora.
                            run.kill_now = Some(reply);
                            break;
                        }
                        Ok(Wake::Command(command, reply)) => {
                            let _ = reply.send(run.run_command(&app, command));
                        }
                        Ok(Wake::Refresh) | Err(RecvTimeoutError::Timeout) => break,
                        Err(RecvTimeoutError::Disconnected) => {
                            write_audits(&app, &run.audits.drain());
                            return;
                        }
                    }
                }
            }
        })
        .expect("failed to start the pressure monitor thread");
}
