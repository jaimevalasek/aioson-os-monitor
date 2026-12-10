//! Monitor do C:: leitura periódica do espaço livre, estado pelos limites, ícone da bandeja e,
//! ao cruzar os limites (RULE-08), a análise automática e a notificação de crítico.
pub mod crossing;
pub mod disk;
pub mod notify;
pub mod tray;

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::app_state::{AppState, Operation, lock};
use crate::i18n;
use crate::pressure::autoclean_service;
use crate::quarantine::service as quarantine_service;
use crate::scan::service as scan_service;
use crate::settings::Settings;
use crossing::{CrossingTracker, DiskState, Reading};
use disk::DiskSpace;
use notify::ListState;

pub const MONITORED_DRIVE: &str = r"C:\";
pub const STATUS_EVENT: &str = "disk-status";
pub const STATUS_ERROR_EVENT: &str = "disk-status-error";
/// Faixa aceita para o intervalo de leitura (AC-44).
pub const MIN_INTERVAL_SECS: u64 = 10;
pub const MAX_INTERVAL_SECS: u64 = 3600;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskStatus {
    pub drive: String,
    pub free_bytes: u64,
    pub total_bytes: u64,
    pub state: DiskState,
    pub read_at_ms: u64,
    pub warning_gb: f64,
    pub critical_gb: f64,
    pub interval_secs: u64,
}

/// Última leitura: o estado do drive ou a mensagem de erro para a tela.
pub type DiskReading = Result<DiskStatus, String>;

/// Estado do monitor no processo: os cruzamentos da RULE-08 e o sinal que acorda o laço de leitura.
#[derive(Default)]
pub struct MonitorState {
    tracker: Mutex<CrossingTracker>,
    wake: Mutex<Option<Sender<()>>>,
}

pub fn interval_secs(settings: &Settings) -> u64 {
    settings
        .read_interval_secs
        .clamp(MIN_INTERVAL_SECS, MAX_INTERVAL_SECS)
}

pub fn build_status(space: DiskSpace, settings: &Settings, read_at_ms: u64) -> DiskStatus {
    DiskStatus {
        drive: "C:".to_string(),
        free_bytes: space.free_bytes,
        total_bytes: space.total_bytes,
        state: crossing::classify(space.free_bytes, settings.warning_gb, settings.critical_gb),
        read_at_ms,
        warning_gb: settings.warning_gb,
        critical_gb: settings.critical_gb,
        interval_secs: interval_secs(settings),
    }
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Cruzamentos (RULE-08): a análise automática por regras, seguida da revisão por IA em segundo
/// plano (AC-03, `scan::service`), e a notificação de crítico. A análise e a IA só leem metadados;
/// nada aqui remove arquivos (RULE-01). A análise do cruzamento marca a limpeza automática do
/// regenerável, que roda depois dela, da IA e da pressão, no laço de pressão (RULE-06, AC-PG-44).
fn react_to_crossing(app: &AppHandle, status: &DiskStatus) {
    let monitor = app.state::<MonitorState>();
    let state = app.state::<AppState>();
    let now = status.read_at_ms as i64;
    let decision = lock(&monitor.tracker).observe(Reading {
        free_bytes: status.free_bytes,
        warning_gb: status.warning_gb,
        critical_gb: status.critical_gb,
        now_ms: now,
        list_started_at_ms: state.report_started_at_ms(),
    });
    if let Some(trigger) = decision.scan {
        match scan_service::start_with_trigger(app, trigger) {
            Ok(_) => {
                lock(&monitor.tracker).scan_started(now);
                autoclean_service::mark_pending(app, now);
            }
            // Um lote em andamento: a análise sai na próxima leitura. Uma análise já rodando basta.
            Err(_) if state.operation() == Operation::RunningBatch => lock(&monitor.tracker).scan_deferred(trigger),
            Err(_) => {}
        }
    }
    if decision.notify_critical {
        let snapshot = state.scan_snapshot();
        let is_scanning = snapshot.status == scan_service::ScanStatus::Scanning;
        let list = ListState::from_report(is_scanning, snapshot.report.as_ref());
        notify::show_critical(app, status.free_bytes, status.critical_gb, list);
    }
}

/// Configurações salvas: limites novos contam como cruzamento na leitura de agora, e o laço
/// passa a esperar o intervalo novo.
pub fn apply_settings(app: &AppHandle, thresholds_changed: bool) {
    let monitor = app.state::<MonitorState>();
    if thresholds_changed {
        lock(&monitor.tracker).rearm();
    }
    if let Some(wake) = lock(&monitor.wake).as_ref() {
        let _ = wake.send(());
    }
    let _ = read_now(app);
}

/// Lê o C: agora, guarda a leitura, atualiza a bandeja e avisa as janelas.
pub fn read_now(app: &AppHandle) -> DiskReading {
    let state = app.state::<AppState>();
    let settings = state.settings();
    let reading = disk::read_space(MONITORED_DRIVE)
        .map(|space| build_status(space, &settings, now_ms()))
        .map_err(|err| i18n::t_with("monitor.read_failed", &[("err", &err)]));
    state.set_reading(reading.clone());
    if let Ok(status) = &reading {
        state.readings().record(state.data_dir(), status);
    }
    tray::update(app, &reading);
    let _ = match &reading {
        Ok(status) => app.emit(STATUS_EVENT, status),
        Err(message) => app.emit(STATUS_ERROR_EVENT, message),
    };
    if let Ok(status) = &reading {
        react_to_crossing(app, status);
    }
    reading
}

/// Leitura periódica em thread própria, no intervalo das configurações; a cada leitura, a
/// quarentena tira o que venceu (AC-36). Salvar configurações acorda o laço, que recomeça a
/// espera com o intervalo novo (quem salvou já leu o C:).
pub fn spawn_loop(app: AppHandle) {
    let (wake, woken) = mpsc::channel::<()>();
    *lock(&app.state::<MonitorState>().wake) = Some(wake);
    thread::Builder::new()
        .name("disk-monitor".into())
        .spawn(move || {
            loop {
                let wait = interval_secs(&app.state::<AppState>().settings());
                match woken.recv_timeout(Duration::from_secs(wait)) {
                    Ok(()) => continue,
                    Err(RecvTimeoutError::Timeout) => {
                        let _ = read_now(&app);
                        quarantine_service::expire_due(&app);
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .expect("failed to start the disk monitor thread");
}
