mod common;

use aioson_os_monitor_lib::scan::{SilentObserver, run_scan};
use common::{Fixture, junction, set_age};
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

const LOG: &str = r"Users\dev\AppData\Local\npm-cache\_logs\2026-01-02T03_04_05_000Z-debug-0.log";
const PART: &str = r"Users\dev\.rustup\downloads\0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.partial";
const UPDATE: &str = r"Program Files\Mozilla Firefox\updates\backup-update.log";
const MARKER: &str = r"Program Files\Mozilla Firefox\firefox.exe";

fn samples(fx: &Fixture) {
    fx.dir(r"Users\dev\AppData\Local\npm-cache\_cacache");
    fx.file(r"Users\dev\.rustup\settings.toml", 20);
    fx.file(MARKER, 50);
    for path in [LOG, PART, UPDATE] {
        set_age(&fx.file(path, 42), 30);
    }
}

// AC-SR-08, AC-SR-09
#[test]
fn discovers_three_additional_files_at_the_inclusive_cutoff() {
    let fx = Fixture::new("cutoff");
    samples(&fx);
    fx.file(r"Program Files\Mozilla Firefox\updates\update.log", 100);
    set_age(&fx.file(r"Users\dev\Documents\backup-update.log", 500), 60);
    let mut ctx = fx.context();
    let cutoff = ctx.now_ms as u64 - 14 * 86400000;
    fs::File::options()
        .write(true)
        .open(fx.path(LOG))
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_millis(cutoff))
        .unwrap();
    let report = run_scan(&ctx, &mut SilentObserver);
    for (path, rule) in [
        (LOG, "npm-debug-log"),
        (PART, "rustup-partial"),
        (UPDATE, "firefox-update-log"),
    ] {
        let item = report
            .candidates
            .iter()
            .find(|c| c.rule == rule)
            .expect(rule);
        assert_eq!(item.entries, vec![fx.path(path)]);
        assert_eq!(item.size_bytes, 42);
        assert!(!item.is_recommended);
    }
    assert_eq!(report.candidates.len(), 3);
    ctx.now_ms -= 1;
    assert_eq!(run_scan(&ctx, &mut SilentObserver).candidates.len(), 2);
}

// AC-SR-09
#[test]
fn skips_redirected_components_and_preserves_other_areas() {
    let fx = Fixture::new("junction");
    samples(&fx);
    let dir = fx.path(r"Program Files\Mozilla Firefox");
    let outside = fx.path("outside");
    fs::rename(&dir, &outside).unwrap();
    junction(&dir, &outside);
    let report = fx.scan();
    assert_eq!(report.candidates.len(), 2);
    assert!(report.unread.iter().any(|u| u.path.contains("Firefox")));
}

// AC-SR-10
#[test]
fn refuses_unverified_and_automatic_batches_and_rechecks_the_marker() {
    use aioson_os_monitor_lib::batch::{
        BatchProposal, ConfirmedBatch, ItemAction,
        revalidate::{Revalidation, RevalidationContext, revalidate},
    };
    use aioson_os_monitor_lib::scan::{catalog::Category, protect::Protector};
    let fx = Fixture::new("batch");
    samples(&fx);
    let mut report = fx.scan();
    let now = report.started_at_ms;
    let item = report
        .candidates
        .iter_mut()
        .find(|c| c.rule == "firefox-update-log")
        .unwrap();
    let ids = [item.id.clone()];
    let proposal = BatchProposal::from_report(&report, &ids, fx.quarantine_target()).unwrap();
    let id = proposal.id().to_owned();
    let batch = proposal.confirm(&id, now).unwrap();
    let entry = &batch.items()[0];
    assert_eq!(entry.action, ItemAction::Quarantine);
    let loc = fx.locations();
    let ctx = RevalidationContext {
        protector: &Protector::new(&loc.claude_home, &loc.codex_home, &[]),
        user_paths: &[],
        scan_started_at_ms: now,
        now_ms: now,
        active_project_days: 14,
    };
    assert!(matches!(
        revalidate(entry, &ctx),
        Revalidation::Proceed { .. }
    ));
    fs::rename(fx.path(MARKER), fx.path("backup")).unwrap();
    assert!(matches!(revalidate(entry, &ctx), Revalidation::Skip(_)));
    let unknown = fx.scan();
    let signal = unknown.candidates.iter().find(|c| c.id == ids[0]).unwrap();
    assert_eq!(signal.category, Category::Protected);
    assert!(BatchProposal::from_report(&unknown, &ids, fx.quarantine_target()).is_err());
    let item = report
        .candidates
        .iter_mut()
        .find(|c| c.id == ids[0])
        .unwrap();
    item.residue = None;
    assert!(BatchProposal::from_report(&report, &ids, fx.quarantine_target()).is_err());
    report
        .candidates
        .iter_mut()
        .find(|c| c.id == ids[0])
        .unwrap()
        .category = Category::Regenerable;
    assert!(ConfirmedBatch::automatic(&report, &ids, fx.quarantine_target(), now).is_err());
    fs::rename(fx.path("backup"), fx.path(MARKER)).unwrap();
    let modified = fs::metadata(fx.path(UPDATE)).unwrap().modified().unwrap();
    fs::rename(fx.path(UPDATE), fx.path("original")).unwrap();
    fs::File::options()
        .write(true)
        .open(fx.file(UPDATE, 42))
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert!(matches!(revalidate(entry, &ctx), Revalidation::Skip(_)));
}

// AC-SR-09, AC-SR-10
#[test]
fn existing_catalog_owns_shared_bytes_and_keeps_the_same_critical_selection() {
    use aioson_os_monitor_lib::pressure::autoclean::{self, ProcessUsage};
    use aioson_os_monitor_lib::scan::ScanTrigger;
    let fx = Fixture::new("priority");
    set_age(&fx.file(r"dev\app\package.json", 2), 40);
    let shared = fx.file(r"dev\app\node_modules\a\index.js", 42);
    set_age(&shared, 40);
    let usage = ProcessUsage::default();
    let before = fx.scan();
    let expected = autoclean::select(&before, &usage).ids;
    assert_eq!(expected.len(), 1);
    samples(&fx);
    fs::remove_file(fx.path(LOG)).unwrap();
    fs::hard_link(shared, fx.path(LOG)).unwrap();
    let mut ctx = fx.context();
    ctx.roots
        .push(ctx.locations.local_app_data.display().to_string());
    ctx.locations.program_files.push(fx.path("Program Files"));
    let mut report = run_scan(&ctx, &mut SilentObserver);
    report.trigger = ScanTrigger::Critical;
    assert_eq!(report.unread.len(), 1);
    assert_eq!(
        report.candidates.iter().map(|c| c.size_bytes).sum::<u64>(),
        126
    );
    assert_eq!(report.candidates.len(), 3);
    assert!(!report.candidates.iter().any(|c| c.rule == "npm-debug-log"));
    assert_eq!(autoclean::select(&report, &usage).ids, expected);
    assert_eq!(
        report
            .candidates
            .iter()
            .filter(|c| c.is_recommended)
            .map(|c| c.id.clone())
            .collect::<Vec<_>>(),
        expected
    );
}

// AC-SR-08, AC-SR-09
#[test]
fn ignores_future_invalid_and_recent_dates_and_reports_access_denied() {
    use std::process::Command;
    let fx = Fixture::new("dates");
    samples(&fx);
    for (name, time) in [
        (LOG, UNIX_EPOCH),
        (
            PART,
            std::time::SystemTime::now() + Duration::from_secs(86400),
        ),
        (UPDATE, std::time::SystemTime::now()),
    ] {
        fs::File::options()
            .write(true)
            .open(fx.path(name))
            .unwrap()
            .set_modified(time)
            .unwrap();
    }
    assert!(fx.scan().candidates.is_empty());
    set_age(&fx.path(LOG), 30);
    set_age(&fx.path(PART), 30);
    let dir = fx.path(r"Users\dev\.rustup\downloads");
    let acl = |args: &[&str]| {
        Command::new("icacls")
            .arg(&dir)
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(acl(&["/deny", "*S-1-1-0:(RD)"]));
    let report = fx.scan();
    assert!(acl(&["/remove:d", common::EVERYONE_SID]));
    assert_eq!(report.candidates.len(), 1);
    assert_eq!(report.candidates[0].rule, "npm-debug-log");
    assert!(
        report
            .unread
            .iter()
            .any(|u| u.path == dir.display().to_string())
    );
}

// AC-SR-09
#[test]
fn never_counts_the_child_of_an_existing_aggregate_twice() {
    use aioson_os_monitor_lib::scan::catalog;
    let fx = Fixture::new("aggregate");
    samples(&fx);
    let mut ctx = fx.context();
    ctx.locations.user_temp = fx.path(r"Users\dev\AppData\Local\npm-cache");
    common::age_tree(&ctx.locations.user_temp, 30);
    let report = run_scan(&ctx, &mut SilentObserver);
    assert_eq!(report.candidates.len(), 3);
    assert_eq!(
        report
            .candidates
            .iter()
            .find(|c| c.rule == catalog::USER_TEMP)
            .unwrap()
            .size_bytes,
        42
    );
    assert!(!report.candidates.iter().any(|c| c.rule == "npm-debug-log"));
}

// AC-SR-10
#[test]
fn critical_pressure_never_promotes_a_residue_with_either_preference() {
    use aioson_os_monitor_lib::ai::AiStatus;
    use aioson_os_monitor_lib::pressure::{
        autoclean::{Gate, GateInput, ProcessUsage, ReportFacts, gate, select},
        classify::{CpuState, MemoryState},
    };
    let fx = Fixture::new("pressure");
    set_age(&fx.file(r"dev\app\package.json", 2), 40);
    fx.file(r"dev\app\node_modules\a\index.js", 10);
    let before = fx.scan();
    let prior = before.candidates[0].id.clone();
    samples(&fx);
    let after = fx.scan();
    assert_eq!(after.candidates.len(), 4);
    for report in [&before, &after] {
        for enabled in [false, true] {
            let input = GateInput {
                enabled,
                pending_since_ms: Some(1),
                report: Some(ReportFacts {
                    started_at_ms: report.started_at_ms,
                    ai: AiStatus::Off,
                }),
                is_scanning: false,
                is_batch_running: false,
                memory: Some(MemoryState::Critical),
                cpu: Some(CpuState::Normal),
                processes_ok: true,
                disk_below_warning: true,
                disk_critical: true,
            };
            assert_eq!(gate(&input), if enabled { Gate::Run } else { Gate::Off });
            assert_eq!(
                select(report, &ProcessUsage::default()).ids,
                std::slice::from_ref(&prior)
            );
        }
    }
}
