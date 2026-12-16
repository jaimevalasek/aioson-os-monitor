use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::SAMPLE_INTERVAL_MS;
use super::classify::{CpuState, EPISODE_CALM_MS, MemoryState, RiseTracker, Thresholds};
use super::config::PressureConfig;
use super::cooperative::{Offer, candidate, eligible};
use super::episode::{Attempt, Episode, Point, RecoveryView, work_ids};
use super::ladder::{Decider, Ladder, LadderEvent, Metric, TickInput};
use super::reading::PressureView;
use super::sampler::Sampler;

#[derive(Default)]
pub struct Window {
    rise: RiseTracker,
    last: Option<(u64, f64, f64)>,
}

fn continuous(now: u64, last: u64) -> bool {
    now >= last && now - last < SAMPLE_INTERVAL_MS * 2
}

impl Window {
    pub fn observe(&mut self, now: u64, state: MemoryState, pct: f64, limits: &Thresholds) -> bool {
        if state != MemoryState::Attention || !(limits.attention_pct..limits.critical_pct).contains(&pct) {
            *self = Self::default();
            return false;
        }
        if self
            .last
            .is_some_and(|(t, a, c)| !continuous(now, t) || a != limits.attention_pct || c != limits.critical_pct)
        {
            self.rise = RiseTracker::default();
        }
        self.last = Some((now, limits.attention_pct, limits.critical_pct));
        self.rise.push(now, pct, limits.attention_pct)
    }
}

#[derive(Default)]
pub struct Recovery {
    window: Window,
    physical: Vec<(u64, f64)>,
    last: Option<u64>,
    calm: Option<u64>,
    episode: Option<Episode>,
    attempted: HashSet<String>,
    previous: Vec<String>,
    previous_eligible: HashSet<String>,
    pending: Option<Receiver<bool>>,
    triggered: bool,
    can_request: bool,
    gap: bool,
}

impl Recovery {
    pub fn prepare(&mut self, now: u64, view: &PressureView, input: &TickInput<'_>, ladder: &mut Ladder) {
        self.triggered = false;
        self.physical
            .retain(|(at, _)| view.read_at_ms.saturating_sub(*at) <= 120_000 && *at < view.read_at_ms);
        if let Some(sample) = view.sample {
            self.physical.push((view.read_at_ms, sample.physical_pct));
        }
        self.can_request = false;
        let sample = view
            .sample
            .filter(|s| s.cpu_pct.is_some() && s.total_phys_bytes > 0 && s.commit_limit_bytes > 0);
        self.gap = self.last.is_some_and(|t| !continuous(now, t)) || sample.is_none();
        self.last = Some(now);
        if self.gap || !input.processes_ok {
            self.calm = None;
            self.window = Window::default();
        }
        let active = self.episode.as_ref().is_some_and(|e| e.ended_at_ms.is_none());
        let normal = sample.is_some()
            && view.memory_state == Some(MemoryState::Normal)
            && view.cpu_state == Some(CpuState::Normal);
        if !normal {
            self.calm = None;
        }
        if active && normal && now.saturating_sub(*self.calm.get_or_insert(now)) >= EPISODE_CALM_MS {
            ladder.prepare_early(None, input, true);
            if let Some(e) = self.episode.as_mut() {
                e.ended_at_ms = Some(view.read_at_ms);
                e.status = "normal";
            }
            self.attempted.clear();
            return;
        }
        let emergency =
            view.memory_state == Some(MemoryState::Emergency) || view.cpu_state == Some(CpuState::Emergency);
        let blocked = if !input.config.extra_enabled() {
            Some("paused")
        } else if emergency {
            Some("emergency")
        } else if ladder.early_undo().is_some() {
            Some("undone")
        } else if sample.is_none() || !input.processes_ok || self.gap {
            Some("gap")
        } else if sample.is_some_and(|s| s.memory_pct < view.thresholds.attention_pct) {
            Some("relieved")
        } else {
            None
        };
        if let Some(reason) = blocked {
            self.window = Window::default();
            ladder.prepare_early(None, input, false);
            if let Some(e) = self.episode.as_mut().filter(|_| active) {
                e.status = reason;
                e.incomplete |= reason == "gap";
            }
            return;
        }
        let Some(sample) = sample else { return };
        let state = view.memory_state.unwrap_or(MemoryState::Normal);
        let rising = self.window.observe(now, state, sample.memory_pct, &view.thresholds);
        if active {
            self.can_request = true;
            if let Some(e) = &mut self.episode
                && matches!(e.status, "gap" | "emergency" | "paused" | "relieved")
            {
                e.status = e
                    .attempts
                    .last()
                    .map_or("watching", |a| if a.finished { "noTarget" } else { "watching" });
            }
            return;
        }
        let critical = state == MemoryState::Critical && sample.memory_pct >= view.thresholds.critical_pct;
        if !critical && !rising {
            return;
        }
        let Some(trigger) = Point::capture(view, input.config) else {
            return;
        };
        if rising && view.cpu_state == Some(CpuState::Normal) {
            let target = view
                .trees
                .iter()
                .filter(|t| ladder.can_anticipate(t, input.config))
                .max_by_key(|t| t.memory_bytes);
            ladder.prepare_early(target, input, false);
        }
        self.triggered = true;
        self.episode = Some(Episode {
            trigger,
            early_target: None,
            brake_refused: false,
            status: if critical { "critical" } else { "rising" },
            attempts: Vec::new(),
            concurrent: false,
            incomplete: false,
            ended_at_ms: None,
        });
    }

    pub fn finish(
        &mut self,
        now: u64,
        view: &mut PressureView,
        cfg: &PressureConfig,
        ladder: &Ladder,
        events: &mut Vec<LadderEvent>,
        current_config: impl FnOnce() -> Option<PressureConfig> + Send + 'static,
    ) {
        let current = work_ids(view);
        let point = Point::capture(view, cfg);
        if let Some(e) = self.episode.as_mut() {
            if self.triggered {
                if let Some(target) = ladder.early_target() {
                    e.early_target = Some(target.label.clone());
                    events.push(LadderEvent::Braked {
                        tree: target.clone(),
                        decided_by: Decider::Rule,
                        metric: Some(Metric::Memory),
                        threshold_pct: Some(view.thresholds.attention_pct),
                    });
                } else if events
                    .iter()
                    .any(|event| matches!(event, LadderEvent::BrakeRefused { .. }))
                {
                    e.brake_refused = true;
                }
            } else if e.ended_at_ms.is_none() && view.processes_error.is_none() {
                e.concurrent |= self.previous.iter().any(|id| !current.contains(id));
            }
            if let Some(attempt) = e.attempts.last_mut().filter(|a| !a.finished) {
                if let Some(receiver) = &self.pending {
                    match receiver.try_recv() {
                        Ok(ok) => {
                            attempt.action = if ok { "returned" } else { "refused" };
                            self.pending = None;
                        }
                        Err(TryRecvError::Disconnected) => {
                            attempt.action = "refused";
                            self.pending = None;
                        }
                        Err(TryRecvError::Empty) => {}
                    }
                }
                if !attempt.observed
                    && let Some(id) = &attempt.target
                {
                    let live = view.trees.iter().find(|t| &t.id == id && eligible(t, cfg));
                    attempt.changed = live.is_none();
                    attempt.active_after = live.is_some_and(|t| candidate(t, cfg).is_none());
                }
                attempt.measure(now, point.clone(), self.gap);
            }
        }
        if self.can_request
            && self.pending.is_none()
            && let Some(before) = point
        {
            self.request(now, view, cfg, before, current_config);
        }
        self.previous = current;
        self.previous_eligible = view
            .trees
            .iter()
            .filter(|t| eligible(t, cfg))
            .map(|t| t.id.clone())
            .collect();
        view.recovery = RecoveryView {
            enabled: cfg.extra_enabled(),
            physical: self.physical.clone(),
            episode: self.episode.clone(),
        };
    }

    fn request(
        &mut self,
        now: u64,
        view: &PressureView,
        cfg: &PressureConfig,
        before: Point,
        current_config: impl FnOnce() -> Option<PressureConfig> + Send + 'static,
    ) {
        let Some(e) = self.episode.as_mut() else { return };
        if e.attempts.last().is_some_and(|a| !a.finished || a.target.is_none()) {
            return;
        }
        let mut trees: Vec<_> = view
            .trees
            .iter()
            .filter(|t| !self.attempted.contains(&t.id) && self.previous_eligible.contains(&t.id) && eligible(t, cfg))
            .collect();
        trees.sort_by_key(|t| std::cmp::Reverse(t.memory_bytes));
        let supported = trees.iter().find_map(|tree| {
            let key = candidate(tree, cfg)?;
            Some((*tree, Offer::open(key)?))
        });
        let Some((tree, offer)) = supported else {
            let reason = if !trees.is_empty() {
                "unsupported"
            } else if self.previous_eligible.iter().any(|id| !self.attempted.contains(id)) {
                "changed"
            } else {
                "noTarget"
            };
            e.status = reason;
            if e.attempts.is_empty() {
                e.attempts.push(Attempt::new(now, before, None, reason));
            }
            return;
        };
        self.attempted.insert(tree.id.clone());
        e.status = "watching";
        e.attempts
            .push(Attempt::new(now, before, Some(tree.id.clone()), "requested"));
        let work = tree.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let _ = std::thread::Builder::new().name("idle-cache".into()).spawn(move || {
            let mut sampler = Sampler::new();
            let allowed = current_config().is_some_and(|config| {
                config.extra_enabled()
                    && candidate(&work, &config).is_some()
                    && sampler.read(0).is_ok_and(|s| {
                        s.memory_pct() >= f64::from(config.attention_pct)
                            && s.memory_pct() < f64::from(config.emergency_pct)
                    })
            });
            let _ = tx.send(allowed && offer.request());
        });
    }
}
