//! O modo ausente no app: o estado gerenciado, os comandos ("Ligar modo ausente", "Desligar",
//! "Manter ligado"), a volta detectada que traz a janela com "Enquanto você estava fora", a
//! auditoria de cada mudança (RULE-08) e o relatório da ausência.
use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use super::away::{self, AwayChange, AwayDuration, AwayEnd, AwayMode, AwayView};
use super::away_report::{self, AwayReport, UncertainItems};
use super::ladder::LadderEvent;
use super::outcomes;
use super::recorder::LastStop;
use super::service::{self, PressureState};
use crate::app_state::{AppState, lock};
use crate::history::{self, AuditEvent};
use crate::monitor::{now_ms, tray};
use crate::scan::catalog::Category;

pub struct AwayState {
    mode: Mutex<AwayMode>,
    /// A parada inesperada encontrada ao abrir o app desta vez ("Antes da última parada" na Saúde).
    last_stop: Mutex<Option<LastStop>>,
}

impl AwayState {
    pub fn new(data_dir: &std::path::Path) -> Self {
        Self { mode: Mutex::new(AwayMode::load(data_dir)), last_stop: Mutex::new(None) }
    }

    pub fn last_stop(&self) -> Option<LastStop> {
        lock(&self.last_stop).clone()
    }
}

fn audit(app: &AppHandle, change: AwayChange, at_ms: u64) {
    let (event, duration, until_ms) = match change {
        AwayChange::TurnedOn { duration, until_ms } => ("on", Some(duration), until_ms),
        AwayChange::TurnedOff { by: AwayEnd::Owner } => ("off", None, None),
        AwayChange::TurnedOff { by: AwayEnd::Duration } => ("expired", None, None),
        AwayChange::Resumed { until_ms } => ("resumed", None, until_ms),
        AwayChange::Returned => ("returned", None, None),
    };
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    history::audit(&data_dir, at_ms as i64, &AuditEvent::AwayMode { event, duration, until_ms });
}

/// Ao iniciar, depois do gravador: o fim que passou com o app fechado, a parada inesperada que
/// entra na ausência e o modo que volta ligado (AC-PG-37).
pub fn start(app: &AppHandle, stop: Option<LastStop>) {
    let state = app.state::<AwayState>();
    let now = now_ms();
    let changes: Vec<AwayChange> = {
        let mut mode = lock(&state.mode);
        let mut changes = mode.follow(now, None);
        changes.extend(mode.note_start(stop.as_ref(), now));
        changes
    };
    *lock(&state.last_stop) = stop;
    for change in changes {
        audit(app, change, now);
    }
}

/// A cada leitura: o fim pela duração e a volta pela ociosidade, que traz a janela principal com o
/// resumo (AC-PG-38). Devolve se o modo vale agora.
pub fn follow(app: &AppHandle, now: u64) -> bool {
    let state = app.state::<AwayState>();
    let (changes, on) = {
        let mut mode = lock(&state.mode);
        let changes = mode.follow(now, away::idle_ms());
        (changes, mode.is_on(now))
    };
    for change in changes {
        audit(app, change, now);
        if change == AwayChange::Returned {
            tray::show_main(app, None);
        }
    }
    on
}

/// Um episódio que começou com o modo ligado conta para o resumo da volta.
pub fn note_episodes(app: &AppHandle, events: &[LadderEvent], now: u64) {
    if events.iter().any(|event| matches!(event, LadderEvent::EpisodeStarted { .. })) {
        lock(&app.state::<AwayState>().mode).note_episode(now);
    }
}

pub fn view(app: &AppHandle, now: u64) -> Option<AwayView> {
    lock(&app.state::<AwayState>().mode).view(now)
}

/// Depois de uma mudança: a próxima leitura sai agora com o modo novo, e a bandeja acompanha.
fn changed(app: &AppHandle, change: AwayChange, now: u64) -> Option<AwayView> {
    audit(app, change, now);
    service::refresh(app);
    view(app, now)
}

/// "Ligar modo ausente" (AC-PG-35): grava antes de valer.
pub fn turn_on(app: &AppHandle, duration: AwayDuration) -> Result<Option<AwayView>, String> {
    let now = now_ms();
    let change = lock(&app.state::<AwayState>().mode).turn_on(duration, now)?;
    Ok(changed(app, change, now))
}

/// "Desligar" na faixa, na Saúde, na bandeja ou na volta (AC-PG-37).
pub fn turn_off(app: &AppHandle) -> Result<Option<AwayView>, String> {
    let now = now_ms();
    let change = lock(&app.state::<AwayState>().mode).turn_off(now)?;
    Ok(changed(app, change, now))
}

/// "Manter ligado" e "Ver relatório": o resumo da volta fecha, e o modo segue até o fim.
pub fn keep(app: &AppHandle) -> Option<AwayView> {
    let now = now_ms();
    lock(&app.state::<AwayState>().mode).keep();
    service::refresh(app);
    view(app, now)
}

/// Itens incertos da última análise do C:, que o app nunca apaga sozinho.
fn uncertain(app: &AppHandle) -> Option<UncertainItems> {
    let report = app.state::<AppState>().scan_snapshot().report?;
    let items: Vec<_> = report.candidates.iter().filter(|c| c.category == Category::Uncertain).collect();
    Some(UncertainItems { count: items.len(), bytes: items.iter().map(|c| c.size_bytes).sum() })
}

/// O relatório da última ausência (AC-PG-39).
pub fn report(app: &AppHandle) -> AwayReport {
    let now = now_ms();
    let session = lock(&app.state::<AwayState>().mode).session().cloned();
    let data_dir = app.state::<AppState>().data_dir().to_path_buf();
    let emergency_pct = app.state::<PressureState>().config().emergency_pct as f32;
    let notices = session
        .as_ref()
        .map(|s| outcomes::notice_views_between(&data_dir, s.started_at_ms, s.period_end_ms(now), now))
        .unwrap_or_default();
    away_report::build(&data_dir, session.as_ref(), now, emergency_pct, notices, uncertain(app))
}
