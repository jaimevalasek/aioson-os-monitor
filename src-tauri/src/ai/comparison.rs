use super::chat_payload::Context;
use crate::{
    pressure::processes::ProcessTable,
    scan::{
        Candidate, ScanReport,
        evidence::{self, Signals},
    },
    settings::Settings,
};
use std::{path::Path, time::SystemTime};

struct Observed {
    item: Candidate,
    signals: Signals,
    modified: Option<SystemTime>,
}

impl Observed {
    fn resolve<'a>(&self, report: &'a ScanReport) -> Option<&'a Candidate> {
        let old = &self.item;
        let item = report.candidates.iter().find(|c| c.id == old.id)?;
        (item.category == old.category
            && item.review == old.review
            && item.is_active == old.is_active
            && item.protection.is_none()
            && item.size_bytes == old.size_bytes
            && item.entries == old.entries)
            .then_some(item)
    }
}

fn modified(item: &Candidate) -> Option<SystemTime> {
    Path::new(&item.path)
        .symlink_metadata()
        .ok()?
        .modified()
        .ok()
}

pub struct Comparison {
    rows: Vec<Observed>,
    settings: Settings,
}

impl Comparison {
    pub fn capture(context: &Context<'_>, settings: &Settings) -> Self {
        let rows = context
            .rows
            .iter()
            .map(|row| Observed {
                item: row.local.clone(),
                signals: row.signals.clone(),
                modified: modified(row.local),
            })
            .collect();
        Self {
            rows,
            settings: settings.clone(),
        }
    }

    pub fn matches_settings(&self, current: &Settings) -> bool {
        let old = &self.settings;
        old.ai_provider == current.ai_provider
            && old.ai_models == current.ai_models
            && old.ai_fallback == current.ai_fallback
            && old.ai_timeout_secs == current.ai_timeout_secs
            && old.active_project_days == current.active_project_days
            && old.protected_paths == current.protected_paths
            && old.scan_roots == current.scan_roots
            && old.quarantine_dir == current.quarantine_dir
    }

    pub fn retain_current(&self, ids: &mut Vec<String>, report: &ScanReport) {
        ids.retain(|id| {
            self.rows
                .iter()
                .find(|row| &row.item.id == id)
                .is_some_and(|row| row.resolve(report).is_some())
        });
    }

    pub fn valid_ids(
        &self,
        report: &ScanReport,
        table: Option<&ProcessTable>,
        undo: bool,
    ) -> Vec<String> {
        self.rows
            .iter()
            .filter_map(|row| {
                let item = row.resolve(report)?;
                if row.modified.is_none()
                    || modified(item) != row.modified
                    || item.entries.iter().any(|p| !p.exists())
                {
                    return None;
                }
                let current = evidence::inspect(
                    item,
                    table,
                    report.started_at_ms,
                    report.active_project_days,
                );
                if current != row.signals
                    || !current.usage_known
                    || (undo && (current.active || current.changed || item.is_kept_by_ai()))
                {
                    return None;
                }
                Some(item.id.clone())
            })
            .collect()
    }
}
