mod common;

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use aioson_os_monitor_lib::app_state::AppState;
use aioson_os_monitor_lib::batch::actions::SystemTools;
use aioson_os_monitor_lib::batch::executor::{self, ExecEnv, SilentBatchObserver};
use aioson_os_monitor_lib::batch::journal::{self, Journal};
use aioson_os_monitor_lib::batch::{BatchProposal, BatchStatus, BatchView, ItemStatus, ItemStep};
use aioson_os_monitor_lib::elevated::SystemElevation;
use aioson_os_monitor_lib::history;
use aioson_os_monitor_lib::quarantine::transfer::SystemCopier;
use aioson_os_monitor_lib::quarantine::{expiry, index};
use aioson_os_monitor_lib::scan::catalog;
use aioson_os_monitor_lib::scan::protect::Protector;
use aioson_os_monitor_lib::scan::service::now_ms;
use aioson_os_monitor_lib::settings::{LoadedSettings, Settings};
use common::{Fixture, age_tree};

fn prepare(fx: &Fixture, rules: &[&str]) -> BatchProposal {
    let report = fx.scan();
    let ids = report
        .candidates
        .iter()
        .filter(|c| rules.contains(&c.rule))
        .map(|c| c.id.clone())
        .collect::<Vec<_>>();
    assert!(!ids.is_empty());
    BatchProposal::from_report(&report, &ids, fx.quarantine_target()).unwrap()
}

fn execute(
    fx: &Fixture,
    proposal: BatchProposal,
    space: &dyn Fn(&Path) -> Option<u64>,
    interrupt: bool,
) -> BatchView {
    execute_guarded(fx, proposal, space, interrupt, &|_| None)
}

fn execute_guarded(
    fx: &Fixture,
    proposal: BatchProposal,
    space: &dyn Fn(&Path) -> Option<u64>,
    interrupt: bool,
    guard: executor::ItemGuard<'_>,
) -> BatchView {
    let data = fx.path("data");
    let loc = fx.locations();
    let env = ExecEnv {
        data_dir: &data,
        protector: &Protector::new(&loc.claude_home, &loc.codex_home, &[]),
        user_paths: &[],
        clock: &now_ms,
        free_space: &|| Some(1024),
        dest_free_space: space,
        cancel: &AtomicBool::new(false),
        tools: &SystemTools,
        elevation: &SystemElevation {
            data_dir: data.clone(),
        },
        copier: &SystemCopier,
    };
    let id = proposal.id().to_string();
    let batch = proposal.confirm(&id, now_ms()).unwrap();
    let view = if interrupt {
        let mut journal = Journal::start(&data, &batch, Some(4096)).unwrap();
        journal.step(0, ItemStep::Deleting, now_ms()).unwrap();
        drop(journal);
        executor::recover_guarded(
            journal::read(&data).unwrap(),
            &env,
            guard,
            &mut SilentBatchObserver,
        )
        .unwrap()
    } else {
        executor::run_guarded(batch, &env, guard, &mut SilentBatchObserver)
    };
    assert_eq!(
        history::read_batches(&data).as_slice(),
        std::slice::from_ref(&view)
    );
    view
}

// AC-SR-27
#[test]
fn discarded_or_consumed_proposal_cannot_authorize_a_second_submission() {
    let fx = Fixture::new("one-shot");
    fx.text(r"dev\p\package.json", "{}");
    let file = fx.text(r"dev\p\node_modules\app.js", "ok");
    let state = AppState::new(
        fx.path("data"),
        LoadedSettings {
            settings: Settings::default(),
            warning: None,
        },
    );
    let first = prepare(&fx, &[catalog::NODE_MODULES]);
    let id = first.id().to_string();
    state.set_proposal(first);
    state.discard_proposal(&id);
    assert!(state.take_proposal().is_none());
    let next = prepare(&fx, &[catalog::NODE_MODULES]);
    let shown = next.view();
    assert_ne!(shown.id, id);
    state.set_proposal(next);
    state.discard_proposal(&id);
    assert!(state.take_shown_proposal(&id).is_none());
    assert!(
        state
            .take_shown_proposal(&shown.id)
            .unwrap()
            .confirm(&shown.id, now_ms())
            .is_ok()
    );
    assert!(state.take_shown_proposal(&shown.id).is_none());
    assert_eq!(fs::read_to_string(file).unwrap(), "ok");
}

// AC-SR-28
#[test]
fn replaced_and_open_files_stay_even_with_old_timestamps_and_the_group_continues() {
    let fx = Fixture::new("changed");
    let temp = fx.dir(r"Users\dev\AppData\Local\Temp");
    for name in ["swap.log", "busy.log", "old.log"] {
        fs::write(temp.join(name), "first").unwrap();
    }
    age_tree(&temp, 40);
    let proposal = prepare(&fx, &[catalog::USER_TEMP]);
    let swap = temp.join("swap.log");
    let time = swap.metadata().unwrap().modified().unwrap();
    fs::rename(&swap, fx.path("saved.log")).unwrap();
    fs::write(&swap, "other").unwrap();
    OpenOptions::new()
        .write(true)
        .open(&swap)
        .unwrap()
        .set_modified(time)
        .unwrap();
    let lock = OpenOptions::new()
        .read(true)
        .share_mode(7)
        .open(temp.join("busy.log"))
        .unwrap();
    let view = execute(&fx, proposal, &|_| None, false);
    drop(lock);
    assert_eq!(fs::read_to_string(swap).unwrap(), "other");
    assert!(temp.join("busy.log").exists());
    assert!(!temp.join("old.log").exists());
    assert_eq!(view.items[0].status, ItemStatus::Done);
    assert!(view.items[0].reason.as_ref().unwrap().contains("2 de 3"));
}

// AC-SR-28 AC-SR-29
#[test]
fn restart_never_deletes_a_replacement_or_starts_the_next_item() {
    let fx = Fixture::new("reopen");
    fx.text(r"dev\p\package.json", "{}");
    let original = fx.text(r"dev\p\node_modules\x.js", "old");
    let pending = fx.text(r"dev\p\Program Files\x.txt", "pending");
    let proposal = prepare(&fx, &[catalog::NODE_MODULES, catalog::STRAY_PATH_DIRS]);
    fs::rename(original.parent().unwrap(), fx.path("previous")).unwrap();
    fx.text(r"dev\p\node_modules\x.js", "new");
    let view = execute(&fx, proposal, &|_| None, true);
    assert_eq!(view.status, BatchStatus::Interrupted);
    assert_eq!(view.items[1].status, ItemStatus::NotProcessed);
    assert!(pending.exists());
    assert_eq!(fs::read_to_string(original).unwrap(), "new");
    assert_ne!(view.items[0].status, ItemStatus::Done);
}

// AC-SR-28 AC-SR-34
#[test]
fn process_reopened_during_copy_or_before_recovery_keeps_the_original() {
    for interrupted in [false, true] {
        let fx = Fixture::new("in-use");
        fx.text(r"dev\p\package.json", "{}");
        let (source, rule) = if interrupted {
            (r"dev\p\node_modules\lib.js", catalog::NODE_MODULES)
        } else {
            (r"dev\p\Program Files\log.txt", catalog::STRAY_PATH_DIRS)
        };
        let kept = fx.text(source, "unique");
        let proposal = prepare(&fx, &[rule]);
        let busy = std::cell::Cell::new(interrupted);
        let view = execute_guarded(&fx, proposal, &|_| Some(1_000_000), interrupted, &|_| {
            busy.replace(true).then(|| "in use".to_string())
        });
        assert_eq!(view.items[0].status, ItemStatus::Skipped);
        assert_eq!(view.items[0].reason.as_deref(), Some("in use"));
        assert_eq!(fs::read_to_string(kept).unwrap(), "unique");
        assert_eq!(view.quarantined_bytes, 0);
        assert!(index::read(&fx.path("data")).is_empty());
    }
}

// AC-SR-34 AC-SR-30
#[test]
fn space_lost_after_confirmation_preserves_the_source_and_creates_no_recoverable_record() {
    let fx = Fixture::new("no-space");
    fx.text(r"dev\p\package.json", "{}");
    let direct = fx.text(r"dev\p\node_modules\lib.js", "old");
    let kept = fx.text(r"dev\p\Program Files\log.txt", "unique");
    let proposal = prepare(&fx, &[catalog::NODE_MODULES, catalog::STRAY_PATH_DIRS]);
    assert_eq!(proposal.view().quarantine_bytes, 6);
    let view = execute(&fx, proposal, &|_| Some(0), false);
    assert!(!direct.exists());
    assert_eq!(fs::read_to_string(kept).unwrap(), "unique");
    assert_eq!(view.items[1].status, ItemStatus::Skipped);
    assert!(view.items[1].freed_bytes.is_none());
    assert_eq!(view.quarantined_bytes, 0);
    assert!(index::read(&fx.path("data")).is_empty());
    assert!(expiry::run(&fx.path("data"), i64::MAX).expired.is_empty());
}

// AC-SR-28
#[test]
fn a_recent_project_is_not_a_lock_but_current_use_or_a_new_edit_blocks_removal() {
    let fx = Fixture::new("activity");
    for name in ["recent", "busy", "reopened"] {
        fx.text(&format!(r"dev\{name}\package.json"), "{}");
        fx.text(&format!(r"dev\{name}\node_modules\x.js"), "dependency");
        fx.text(&format!(r"dev\{name}\node_modules\another.js"), "keep both");
    }
    let proposal = prepare(&fx, &[catalog::NODE_MODULES]);
    let busy = fx.path(r"dev\busy\node_modules\x.js");
    let held = OpenOptions::new()
        .read(true)
        .share_mode(7)
        .open(&busy)
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fx.text(r"dev\reopened\index.js", "new work");
    let view = execute(&fx, proposal, &|_| None, false);
    drop(held);
    let result = |name: &str| {
        view.items
            .iter()
            .find(|item| item.path.contains(name))
            .unwrap()
    };
    assert_eq!(result("recent").status, ItemStatus::Done);
    assert_eq!(result("busy").status, ItemStatus::Skipped);
    assert!(result("busy").reason.as_deref().unwrap().contains("em uso"));
    assert_eq!(result("reopened").status, ItemStatus::Skipped);
    assert!(busy.with_file_name("another.js").exists());
    assert!(fx.path(r"dev\reopened\node_modules\x.js").exists());
}

// AC-SR-28 AC-SR-29
#[test]
fn a_new_file_in_a_partially_deleted_tree_survives_restart() {
    let fx = Fixture::new("resume-child");
    fx.text(r"dev\p\package.json", "{}");
    let original = fx.text(r"dev\p\node_modules\x.js", "old");
    let proposal = prepare(&fx, &[catalog::NODE_MODULES]);
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::remove_file(original).unwrap();
    let child = fx.text(r"dev\p\node_modules\y.js", "new");
    let view = execute(&fx, proposal, &|_| None, true);
    assert_eq!(fs::read_to_string(child).unwrap(), "new");
    assert_ne!(view.items[0].status, ItemStatus::Done);
    assert_eq!(view.free_before_bytes, Some(4096));
    assert_eq!(view.free_after_bytes, Some(1024));
}

// AC-SR-29 AC-SR-34
#[test]
fn failure_to_copy_never_turns_unrelated_disk_activity_into_a_success() {
    use aioson_os_monitor_lib::quarantine::transfer::FileCopier;
    struct Offline;
    impl FileCopier for Offline {
        fn copy_new(&self, _: &Path, _: &Path) -> std::io::Result<u64> {
            Err(std::io::Error::from_raw_os_error(1167))
        }
    }
    let fx = Fixture::new("offline");
    fx.text(r"dev\p\package.json", "{}");
    let source = fx.text(r"dev\p\Program Files\a.txt", "only copy");
    let direct = fx.text(r"dev\p\node_modules\x.js", "remove");
    let proposal = prepare(&fx, &[catalog::NODE_MODULES, catalog::STRAY_PATH_DIRS]);
    let data = fx.path("data");
    let loc = fx.locations();
    let readings = std::cell::Cell::new(0);
    let env = ExecEnv {
        data_dir: &data,
        protector: &Protector::new(&loc.claude_home, &loc.codex_home, &[]),
        user_paths: &[],
        clock: &now_ms,
        free_space: &|| {
            let next = readings.get() + 1;
            readings.set(next);
            (next > 1).then_some(next * 1024)
        },
        dest_free_space: &|_| Some(10000),
        cancel: &AtomicBool::new(false),
        tools: &SystemTools,
        elevation: &SystemElevation {
            data_dir: data.clone(),
        },
        copier: &Offline,
    };
    let id = proposal.id().to_string();
    let batch = proposal.confirm(&id, now_ms()).unwrap();
    let view = executor::run(batch, &env, &mut SilentBatchObserver);
    assert_eq!(view.items[1].status, ItemStatus::Failed);
    assert_eq!(view.items[1].freed_bytes, None);
    assert_eq!(view.quarantined_bytes, 0);
    assert_eq!(view.freed_bytes, 0);
    assert_eq!(view.free_before_bytes, None);
    assert_eq!(history::read_batches(&data), [view]);
    assert!(!direct.exists());
    assert_eq!(fs::read_to_string(source).unwrap(), "only copy");
}

// AC-SR-28
#[test]
fn a_process_using_the_project_blocks_the_target_but_a_similarly_named_project_does_not() {
    use aioson_os_monitor_lib::pressure::processes::{ProcessInfo, ProcessTable};
    use aioson_os_monitor_lib::scan::evidence::in_use_now;
    let table = ProcessTable {
        processes: vec![ProcessInfo {
            cwd: Some(r"C:\dev\store-old".into()),
            cmd: vec![r"node.exe".into(), r"C:\dev\store-old\test.js".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(!in_use_now(catalog::NODE_MODULES, r"C:\dev\store", &table));
    assert!(in_use_now(
        catalog::NODE_MODULES,
        r"C:\dev\STORE-old",
        &table
    ));
}
