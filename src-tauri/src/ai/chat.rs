use super::{
    catalog::CatalogState,
    chat_payload::{self, Context},
    comparison::Comparison,
    consult::{self, Answer},
    provider::CliRunner,
    selection::Selection,
};
use crate::{
    app_state::{AppState, Operation},
    i18n::t,
    pressure::{processes::ProcessReader, service::PressureState},
    settings::Settings,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tauri::{AppHandle, Manager};

#[derive(Copy, Clone, Deserialize, Hash, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Review,
    Health,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Question {
    scope: Scope,
    request_id: u64,
    revision: u64,
    stamp: Option<i64>,
    ids: Vec<String>,
    text: String,
}
impl Question {
    pub fn valid(&self) -> bool {
        !self.text.trim().is_empty()
            && self.text.chars().count() <= 360
            && self.ids.len() <= 10000
            && self
                .ids
                .iter()
                .all(|id| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            && (self.ids.is_empty() || (self.scope == Scope::Review && self.stamp.is_some()))
    }
}

struct Turn {
    comparison: Option<Arc<Proposal>>,
    stamp: Option<i64>,
    revision: u64,
    ids: Vec<String>,
    dialogue: (String, String),
    offline: bool,
}
struct Proposal {
    request_id: u64,
    revision: u64,
    stamp: i64,
    count: usize,
    observed: Comparison,
    removals: Vec<String>,
}
#[derive(Default)]
struct State {
    emergency: bool,
    running: HashMap<Scope, (u64, Arc<AtomicBool>)>,
    history: HashMap<Scope, Turn>,
    applied: Option<Arc<Proposal>>,
}
#[derive(Default)]
pub struct Session(Mutex<State>);
impl Session {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn begin(&self, scope: Scope, id: u64) -> Result<Arc<AtomicBool>, String> {
        let mut state = self.lock();
        if state.emergency {
            return Err(t("chat.emergency"));
        }
        if state.running.contains_key(&scope) {
            return Err(t("chat.busy"));
        }
        let flag = Arc::new(AtomicBool::new(false));
        state.running.insert(scope, (id, flag.clone()));
        Ok(flag)
    }
    pub fn emergency(&self, active: bool) {
        let mut state = self.lock();
        state.emergency = active;
        if active {
            for (_, (_, flag)) in state.running.drain() {
                flag.store(true, Ordering::SeqCst)
            }
        }
    }
    pub fn cancel(&self, scope: Scope, id: u64) {
        let mut state = self.lock();
        if let Some((running, flag)) = state.running.get(&scope)
            && *running == id
        {
            flag.store(true, Ordering::SeqCst);
            state.running.remove(&scope);
        }
    }
    pub fn clear(&self, scope: Scope) {
        let mut state = self.lock();
        if scope == Scope::Review {
            state.applied = None;
        }
        if let Some((_, flag)) = state.running.remove(&scope) {
            flag.store(true, Ordering::SeqCst)
        }
        state.history.remove(&scope);
    }
    pub fn reset(&self) {
        self.clear(Scope::Review);
        self.clear(Scope::Health)
    }
    fn commit(&self, scope: Scope, flag: &Arc<AtomicBool>, turn: Option<Turn>) -> bool {
        let mut state = self.lock();
        if !state
            .running
            .get(&scope)
            .is_some_and(|(_, current)| Arc::ptr_eq(flag, current))
        {
            return false;
        }
        state.running.remove(&scope);
        if let Some(turn) = turn {
            state.history.insert(scope, turn);
        }
        true
    }
    pub fn finish(&self, scope: Scope, flag: &Arc<AtomicBool>) -> bool {
        self.commit(scope, flag, None)
    }
}

fn requires_offline(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "offline",
        "sem internet",
        "sem rede",
        "sem conexão",
        "sem acesso à internet",
        "without internet",
        "no internet",
        "without network",
        "without a connection",
    ]
    .iter()
    .any(|s| lower.contains(s))
}

fn ask(
    app: &AppHandle,
    q: &Question,
    selection: Selection,
    settings: &Settings,
    flag: &AtomicBool,
    started: Instant,
) -> Result<(Answer, bool, Option<Arc<Proposal>>), String> {
    let session = app.state::<Session>();
    let (previous, was_offline) = session
        .lock()
        .history
        .get(&q.scope)
        .filter(|h| h.stamp == q.stamp && h.revision == q.revision && h.ids == q.ids)
        .map_or((None, false), |h| (Some(h.dialogue.clone()), h.offline));
    let offline = was_offline || requires_offline(&q.text);
    let view = app.state::<PressureState>().view();
    let state = app.state::<AppState>();
    let report;
    let mut ctx = if q.scope == Scope::Health {
        let episode = view.as_ref().and_then(|v| {
            v.recovery
                .episode
                .as_ref()
                .map(|e| e.trigger.at_ms)
                .or(v.episode_started_at_ms)
        });
        if episode.map(|n| n as i64) != q.stamp {
            return Err(t("chat.stale"));
        }
        Context {
            health: true,
            ..Default::default()
        }
    } else if let Some(stamp) = q.stamp {
        report = state
            .report_by_started_at(stamp)
            .ok_or_else(|| t("comparison.listGone"))?;
        let table = if q.ids.is_empty() {
            None
        } else {
            ProcessReader::new()
                .and_then(|mut reader| reader.read())
                .ok()
        };
        Context::review(&report, &q.ids, table.as_ref(), offline)?
    } else {
        Context::default()
    };
    ctx.pressure = view.as_ref().map(chat_payload::pressure);
    let observed = q
        .stamp
        .filter(|_| !ctx.rows.is_empty() && ctx.rows.len() == q.ids.len())
        .map(|stamp| (stamp, Comparison::capture(&ctx, settings)));
    let answer = consult::execute(
        selection,
        &CliRunner::with_schema(consult::SCHEMA),
        started,
        flag,
        &ctx,
        &q.text,
        previous.as_ref(),
    )?;
    let proposal = observed.and_then(|snapshot| prepare_comparison(q, &answer, snapshot));
    Ok((answer, offline, proposal))
}

fn prepare_comparison(
    q: &Question,
    answer: &Answer,
    (stamp, observed): (i64, Comparison),
) -> Option<Arc<Proposal>> {
    if answer.covered != answer.total {
        return None;
    }
    let removals = answer
        .findings
        .iter()
        .filter(|f| f.destination == "keep")
        .map(|f| f.id.clone())
        .collect();
    Some(Arc::new(Proposal {
        request_id: q.request_id,
        revision: q.revision,
        stamp,
        count: answer.total,
        observed,
        removals,
    }))
}

#[tauri::command]
pub async fn ask_monitor(app: AppHandle, question: Question) -> Result<Answer, String> {
    let started = Instant::now();
    let q = question;
    if !q.valid() {
        return Err(t("chat.refused"));
    }
    let session = app.state::<Session>();
    let flag = session.begin(q.scope, q.request_id)?;
    let scope = q.scope;
    let settings = app.state::<AppState>().settings();
    let selection = Selection::from_settings(&settings, &app.state::<CatalogState>());
    let worker = app.clone();
    let signal = flag.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if selection.targets.is_empty() {
            return Err(t("chat.disabled"));
        }
        let (answer, offline, comparison) =
            ask(&worker, &q, selection, &settings, &signal, started)?;
        let turn = Turn {
            comparison,
            stamp: q.stamp,
            revision: q.revision,
            ids: q.ids,
            dialogue: (q.text, answer.answer.chars().take(900).collect()),
            offline,
        };
        Ok((answer, turn))
    })
    .await
    .unwrap_or_else(|_| Err(t("chat.refused")));
    let (response, turn) = match result {
        Ok((answer, turn)) => (Ok(answer), Some(turn)),
        Err(error) => (Err(error), None),
    };
    if session.commit(scope, &flag, turn) {
        response
    } else {
        Err(t("chat.cancelled"))
    }
}

impl State {
    fn proposal(&self, undo: bool) -> Option<&Arc<Proposal>> {
        if self.emergency || self.running.contains_key(&Scope::Review) {
            return None;
        }
        if undo {
            self.applied.as_ref()
        } else {
            self.history.get(&Scope::Review)?.comparison.as_ref()
        }
    }
}

fn check_marks(
    app: AppHandle,
    request_id: u64,
    revision: u64,
    stamp: i64,
    undo: bool,
) -> Result<Vec<String>, String> {
    let stale = || t("comparison.changed");
    let session = app.state::<Session>();
    let proposal = session
        .lock()
        .proposal(undo)
        .filter(|p| p.request_id == request_id && p.revision == revision && p.stamp == stamp)
        .cloned()
        .ok_or_else(stale)?;
    let state = app.state::<AppState>();
    let table = ProcessReader::new()
        .and_then(|mut reader| reader.read())
        .map_err(|_| stale())?;
    let report = state
        .report_by_started_at(stamp)
        .ok_or_else(|| t("comparison.listGone"))?;
    let mut valid = proposal.observed.valid_ids(&report, Some(&table), undo);
    let latest = state
        .report_by_started_at(stamp)
        .ok_or_else(|| t("comparison.listGone"))?;
    proposal.observed.retain_current(&mut valid, &latest);
    if state.operation() == Operation::RunningBatch
        || (!undo
            && (valid.len() != proposal.count
                || !proposal.observed.matches_settings(&state.settings())))
    {
        return Err(stale());
    }
    valid.retain(|id| proposal.removals.contains(id));
    let mut guard = session.lock();
    if !guard
        .proposal(undo)
        .is_some_and(|current| Arc::ptr_eq(current, &proposal))
    {
        return Err(stale());
    }
    if undo {
        guard.applied = None;
    } else {
        if let Some(turn) = guard.history.get_mut(&Scope::Review) {
            turn.comparison = None;
        }
        guard.applied = Some(proposal);
    }
    Ok(valid)
}

#[tauri::command]
pub async fn check_comparison(
    app: AppHandle,
    request_id: u64,
    revision: u64,
    stamp: i64,
    undo: bool,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        check_marks(app, request_id, revision, stamp, undo)
    })
    .await
    .unwrap_or_else(|_| Err(t("comparison.changed")))
}

#[tauri::command]
pub fn cancel_monitor(state: tauri::State<'_, Session>, scope: Scope, request_id: u64) {
    state.cancel(scope, request_id)
}
#[tauri::command]
pub fn clear_monitor(state: tauri::State<'_, Session>, scope: Scope) {
    state.clear(scope)
}
