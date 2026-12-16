use super::config::PressureConfig;
use super::cooperative::eligible;
use super::reading::{PressureView, SampleView};
use super::trees::TreeKind;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryView {
    pub enabled: bool,
    pub physical: Vec<(u64, f64)>,
    pub episode: Option<Episode>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    pub trigger: Point,
    pub early_target: Option<String>,
    pub brake_refused: bool,
    pub status: &'static str,
    pub attempts: Vec<Attempt>,
    pub concurrent: bool,
    pub incomplete: bool,
    pub ended_at_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Groups {
    pub eligible: u64,
    pub protected: u64,
    pub outside: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub at_ms: u64,
    pub sample: SampleView,
    pub groups: Option<Groups>,
}

impl Point {
    pub fn capture(view: &PressureView, cfg: &PressureConfig) -> Option<Self> {
        let sample = view.sample?;
        let groups = view.process_bytes.and_then(|total| {
            let mut groups = Groups {
                eligible: 0,
                protected: 0,
                outside: total,
            };
            // The forest assigns a process to at most one tree. The outside list is truncated.
            for tree in &view.trees {
                groups.outside = groups.outside.checked_sub(tree.memory_bytes)?;
                if eligible(tree, cfg) {
                    groups.eligible += tree.memory_bytes;
                } else {
                    groups.protected += tree.memory_bytes;
                }
            }
            Some(groups)
        });
        Some(Self {
            at_ms: view.read_at_ms,
            sample,
            groups,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub target: Option<String>,
    pub action: &'static str,
    pub before: Point,
    pub first: Option<Point>,
    pub after: Option<Point>,
    pub finished: bool,
    pub changed: bool,
    pub active_after: bool,
    #[serde(skip)]
    pub started: u64,
    #[serde(skip)]
    pub observed: bool,
}

impl Attempt {
    pub fn new(started: u64, before: Point, target: Option<String>, action: &'static str) -> Self {
        Self {
            target,
            action,
            before,
            first: None,
            after: None,
            finished: false,
            changed: false,
            active_after: false,
            started,
            observed: false,
        }
    }

    pub fn measure(&mut self, now: u64, point: Option<Point>, gap: bool) {
        if self.finished {
            return;
        }
        let point = point.filter(|_| !gap);
        if !self.observed {
            self.observed = true;
            self.first = point.clone();
        }
        if now.saturating_sub(self.started) >= 60_000 {
            self.finished = true;
            self.after = point;
        }
    }
}

pub fn work_ids(view: &PressureView) -> Vec<String> {
    view.trees
        .iter()
        .filter(|tree| tree.kind == TreeKind::Work)
        .map(|tree| tree.id.clone())
        .collect()
}
