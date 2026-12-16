mod common;
use aioson_os_monitor_lib::ai::consult::Reply;
use serde_json::json;

// AC-SR-17
#[test]
fn rejects_write_operations_and_extra_arguments() {
    for call in [
        json!({"op":"delete","ids":[]}),
        json!({"op":"selection","ids":[],"path":"C:/private"}),
    ] {
        assert!(
            serde_json::from_value::<Reply>(json!({"calls":[call],"answer":"","items":[]}))
                .is_err()
        );
    }
}

use aioson_os_monitor_lib::{
    ai::{
        assessment::{Reason, assess, destination},
        chat_payload::Context,
        consult::{SCHEMA, execute},
        provider::{AiRunner, ProviderFailure},
        selection::{Selection, Target},
    },
    pressure::processes::{ProcessInfo, ProcessTable},
    scan::{
        catalog::{self, Category},
        evidence::{Signals, inspect},
    },
    settings::AiProvider,
};
use common::{Fixture, age_tree};
use serde_json::Value;
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

struct Script {
    replies: RefCell<Vec<Value>>,
    calls: RefCell<Vec<(AiProvider, String, Instant)>>,
}
impl Script {
    fn new(mut replies: Vec<Value>) -> Self {
        replies.reverse();
        Self {
            replies: RefCell::new(replies),
            calls: RefCell::new(vec![]),
        }
    }
}
impl AiRunner for Script {
    fn run(
        &self,
        target: &Target,
        prompt: &str,
        deadline: Instant,
        cancel: &AtomicBool,
    ) -> Result<String, ProviderFailure> {
        self.calls
            .borrow_mut()
            .push((target.provider, prompt.to_owned(), deadline));
        let reply = self
            .replies
            .borrow_mut()
            .pop()
            .expect("unexpected provider call");
        if reply.is_null() {
            return Err(ProviderFailure::NotInstalled);
        }
        if reply == "cancel" {
            cancel.store(true, Ordering::SeqCst);
            return Err(ProviderFailure::NotInstalled);
        }
        Ok(if target.provider==AiProvider::Claude {json!({"structured_output":reply})}
    else {json!({"type":"item.completed","item":{"type":"agent_message","text":reply.to_string()}})}.to_string())
    }
}
fn choice() -> Selection {
    Selection::new(
        AiProvider::Claude,
        true,
        Duration::from_secs(10),
        &Default::default(),
        &Default::default(),
    )
}
fn query(op: &str, ids: Value) -> Value {
    json!({"answer":"","calls":[{"op":op,"ids":ids}],"items":[]})
}
fn final_reply(items: Value) -> Value {
    json!({"answer":"plain text <script>test</script>","calls":[],"items":items})
}

fn project() -> Fixture {
    let fx = Fixture::new("chat");
    fx.text(
        r"dev\PRIVATE_PROJECT\package.json",
        r#"{"name":"PRIVATE_CONTENT"}"#,
    );
    fx.text(r"dev\PRIVATE_PROJECT\package-lock.json", "{}");
    fx.file(r"dev\PRIVATE_PROJECT\node_modules\PRIVATE_FILE", 245);
    age_tree(&fx.path(r"dev\PRIVATE_PROJECT"), 40);
    fx
}

// AC-SR-25 AC-SR-33
#[test]
fn comparison_rechecks_activity_protection_and_consumption_before_restoring_marks() {
    use aioson_os_monitor_lib::{ai::comparison::Comparison, settings::Settings};
    let fx = project();
    let mut report = fx.scan();
    let ids = vec![report.candidates[0].id.clone()];
    let table = ProcessTable::default();
    let settings = Settings::default();
    let ctx = Context::review(&report, &ids, Some(&table), false).unwrap();
    let saved = Comparison::capture(&ctx, &settings);
    assert_eq!(saved.valid_ids(&report, Some(&table), true), ids);
    let active = ProcessTable {
        processes: vec![ProcessInfo {
            cwd: Some(fx.path(r"dev\PRIVATE_PROJECT")),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert!(saved.valid_ids(&report, Some(&active), false).is_empty());
    assert!(saved.valid_ids(&report, None, true).is_empty());
    report.candidates[0].protection = Some("blocked".into());
    assert!(saved.valid_ids(&report, Some(&table), true).is_empty());
    report.candidates.clear();
    assert!(saved.valid_ids(&report, Some(&table), false).is_empty());
}

// AC-SR-23 AC-SR-26
#[test]
fn chat_and_preview_exclude_live_store_links_from_direct_removal() {
    use aioson_os_monitor_lib::batch::BatchProposal;
    let fx = project();
    let shared = fx.file(
        r"Users\dev\AppData\Local\pnpm\store\v11\files\00\shared",
        1024,
    );
    fx.file(
        r"Users\dev\AppData\Local\pnpm\store\v11\files\01\unused",
        4096,
    );
    std::fs::hard_link(shared, fx.path(r"dev\PRIVATE_PROJECT\node_modules\shared")).unwrap();
    let report = fx.scan();
    let ids: Vec<_> = report.candidates.iter().map(|c| c.id.clone()).collect();
    let ctx = Context::review(&report, &ids, Some(&ProcessTable::default()), false).unwrap();
    let preview = BatchProposal::from_report(&report, &ids, fx.quarantine_target())
        .unwrap()
        .view();
    assert_eq!(ctx.rows.len(), 2);
    assert_eq!(ctx.rows.iter().map(|r| r.bytes).sum::<u64>(), 4096 + 245);
    assert_eq!(preview.delete_bytes, 4096 + 245);
    assert_eq!(preview.quarantine_bytes, 0);
}

// AC-SR-12 AC-SR-14 AC-SR-16 AC-SR-18 AC-SR-19 AC-SR-32
#[test]
fn two_rounds_share_one_deadline_and_never_replay_private_fields_or_retry_the_failed_target() {
    let _: Value = serde_json::from_str(SCHEMA).unwrap();
    let fx = project();
    let mut report = fx.scan();
    report.candidates[0].label = Some("PRIVATE_SECRET".into());
    let ids = [report.candidates[0].id.clone()];
    let table = ProcessTable {
        processes: vec![ProcessInfo {
            cmd: vec!["PRIVATE_COMMAND".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let ctx = Context::review(&report, &ids, Some(&table), false).unwrap();
    let token = &ctx.rows[0].id;
    let script = Script::new(vec![
        Value::Null,
        query("activity", json!([token])),
        query("simulate", json!([token])),
        final_reply(json!([{"id":token,"decision":"review","why":"rebuild"}])),
    ]);
    let start = Instant::now();
    let result = execute(
        choice(),
        &script,
        start,
        &AtomicBool::new(false),
        &ctx,
        "offline?",
        Some(&("prior question".into(), "prior answer".into())),
    )
    .unwrap();
    assert_eq!(result.provider, AiProvider::Codex);
    assert!(result.fallback.is_some());
    assert_eq!(result.trace.len(), 2);
    assert_eq!(result.trace[1].split, Some((245, 0)));
    assert_eq!(result.covered, 1);
    assert_eq!(result.findings[0].id, ids[0]);
    let calls = script.calls.borrow();
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        vec![
            AiProvider::Claude,
            AiProvider::Codex,
            AiProvider::Codex,
            AiProvider::Codex
        ]
    );
    assert_eq!(calls[0].1, calls[1].1);
    assert!(calls[2].1.contains("\"active\":[]"));
    assert!(calls[3].1.contains("immediateAndQuarantine"));
    for (_, text, deadline) in calls.iter() {
        assert_eq!(*deadline, start + Duration::from_secs(10));
        assert!(!text.contains("PRIVATE_") && !text.contains(&ids[0]) && !text.contains(r"C:\"));
        assert!(text.contains("prior answer") && text.contains(token));
    }
    assert_eq!(fx.scan().candidates[0].size_bytes, 245);
}

// AC-SR-17 AC-SR-18 AC-SR-19
#[test]
fn refuses_stale_ids_protections_and_an_excess_round() {
    let fx = project();
    let mut report = fx.scan();
    let ids = [report.candidates[0].id.clone()];
    let first = Context::review(&report, &ids, None, false).unwrap();
    let ctx = Context::review(&report, &ids, None, false).unwrap();
    for replies in [
        vec![query("rebuild", json!([first.rows[0].id]))],
        vec![query("selection", json!([])); 3],
        vec![query("write", json!([]))],
        vec![query("pressure", json!([ctx.rows[0].id]))],
        vec![final_reply(
            json!([{"id":"other","decision":"review","why":"x"}]),
        )],
    ] {
        let script = Script::new(replies);
        assert!(
            execute(
                choice(),
                &script,
                Instant::now(),
                &AtomicBool::new(false),
                &ctx,
                "test",
                None
            )
            .is_err()
        );
    }
    report.candidates[0].protection = Some("PRIVATE_PROTECTED".into());
    assert!(Context::review(&report, &ids, None, false).is_err());
    assert!(Context::review(&report, &["foreign".into()], None, false).is_err());
}

// AC-SR-12 AC-SR-13 AC-SR-19
#[test]
fn cancellation_and_timeout_block_the_backup() {
    let script = Script::new(vec![json!("cancel")]);
    let context = Context::default();
    assert!(
        execute(
            choice(),
            &script,
            Instant::now(),
            &AtomicBool::new(false),
            &context,
            "test",
            None
        )
        .is_err()
    );
    assert_eq!(script.calls.borrow().len(), 1);
    let mut expired = choice();
    expired.timeout = Duration::ZERO;
    assert!(
        execute(
            expired,
            &script,
            Instant::now(),
            &AtomicBool::new(false),
            &context,
            "test",
            None
        )
        .is_err()
    );
    assert_eq!(script.calls.borrow().len(), 1);
}

// AC-SR-19 AC-SR-20
#[test]
fn caps_the_selection_and_counts_unanswered_items() {
    let fx = project();
    let mut report = fx.scan();
    let sample = report.candidates[0].clone();
    report.candidates = (0..151)
        .map(|i| {
            let mut c = sample.clone();
            c.id = format!("{i:016x}");
            c
        })
        .collect();
    let ids: Vec<_> = report.candidates.iter().map(|c| c.id.clone()).collect();
    let ctx = Context::review(&report, &ids, None, false).unwrap();
    assert_eq!(ctx.rows.len(), 150);
    assert!(
        ctx.prompt("test", None, &[json!("a".repeat(40000))])
            .is_err()
    );
    let script = Script::new(vec![final_reply(json!([]))]);
    let result = execute(
        choice(),
        &script,
        Instant::now(),
        &AtomicBool::new(false),
        &ctx,
        "test",
        None,
    )
    .unwrap();
    assert_eq!((result.covered, result.total), (0, 151));
    assert!(result.findings.is_empty());
}

// AC-SR-20 AC-SR-21
#[test]
fn dependencies_need_versions_and_idle_usage_and_connectivity() {
    let fx = project();
    let report = fx.scan();
    let item = &report.candidates[0];
    let idle = ProcessTable::default();
    let facts = inspect(item, Some(&idle), report.started_at_ms, 14);
    assert_eq!(facts.locked_by, Some("npm"));
    assert_eq!(assess(item, &facts, false), Reason::Dependency);
    assert_eq!(assess(item, &facts, true), Reason::Offline);
    let running = ProcessTable {
        processes: vec![ProcessInfo {
            cwd: Some(fx.path(r"dev\PRIVATE_PROJECT")),
            ..Default::default()
        }],
        ..Default::default()
    };
    let active = inspect(item, Some(&running), report.started_at_ms, 14);
    assert_eq!(assess(item, &active, false), Reason::Active);
    assert_eq!(destination(item, Reason::Active, true), "keep");
    std::fs::remove_file(fx.path(r"dev\PRIVATE_PROJECT\package-lock.json")).unwrap();
    let unknown = inspect(item, Some(&idle), report.started_at_ms, 14);
    assert_eq!(assess(item, &unknown, false), Reason::Unknown);
}

// AC-SR-20 AC-SR-22
#[test]
fn local_signals_override_favorable_answers_and_preserve_quarantine() {
    let fx = project();
    let mut item = fx.scan().candidates.remove(0);
    let mut signals = Signals {
        usage_known: true,
        ..Default::default()
    };
    item.rule = "firefox-update-log";
    item.category = Category::Uncertain;
    assert_eq!(assess(&item, &signals, false), Reason::UniqueLog);
    signals.rotated = true;
    assert_eq!(
        destination(&item, assess(&item, &signals, false), true),
        "quarantine"
    );
    item.rule = catalog::CARGO_TARGET;
    item.category = Category::Regenerable;
    assert_eq!(assess(&item, &signals, false), Reason::Output);
    item.rule = catalog::PNPM_STORE;
    signals.shared = true;
    signals.active = true;
    assert_eq!(
        destination(&item, assess(&item, &signals, false), true),
        "keep"
    );
}

// AC-SR-16 AC-SR-20 AC-SR-32
#[test]
fn simulation_leaves_manual_proposal_untouched_and_distinguishes_matching_folder_names() {
    use aioson_os_monitor_lib::{app_state::AppState, batch::BatchProposal, settings::store};
    let fx = project();
    fx.file(r"dev\other\package.json", 7);
    fx.file(r"dev\other\node_modules\sample", 31);
    let report = fx.scan();
    let ids: Vec<_> = report.candidates.iter().map(|c| c.id.clone()).collect();
    assert_eq!(ids.len(), 2);
    let state = AppState::new(fx.base.clone(), store::load(&fx.base));
    let proposal = BatchProposal::from_report(&report, &ids[..1], fx.quarantine_target()).unwrap();
    let manual_id = proposal.id().to_owned();
    state.set_proposal(proposal);
    let ctx = Context::review(&report, &ids, Some(&ProcessTable::default()), false).unwrap();
    let items: Vec<_> = ctx
        .rows
        .iter()
        .map(|row| json!({"id":row.id,"decision":"review","why":"ok"}))
        .collect();
    let runner = Script::new(vec![
        query("simulate", json!([])),
        final_reply(json!(items)),
    ]);
    let answer = execute(
        choice(),
        &runner,
        Instant::now(),
        &AtomicBool::new(false),
        &ctx,
        "test",
        None,
    )
    .unwrap();
    assert_eq!(answer.trace[0].split, Some((276, 0)));
    assert_eq!(answer.findings[0].destination, "delete");
    assert_eq!(answer.findings[1].destination, "keep");
    assert_ne!(answer.findings[0].token, answer.findings[1].token);
    assert_eq!(state.take_proposal().unwrap().id(), manual_id);
}

// AC-SR-16 AC-SR-17
#[test]
fn general_vendor_question_needs_no_files_and_health_refuses_file_operations() {
    let mut ctx = Context::default();
    let runner = Script::new(vec![query("selection", json!([])), final_reply(json!([]))]);
    let answer = execute(
        choice(),
        &runner,
        Instant::now(),
        &AtomicBool::new(false),
        &ctx,
        "vendor?",
        None,
    )
    .unwrap();
    assert_eq!(answer.trace[0].count, 0);
    assert!(runner.calls.borrow()[1].1.contains("no rule; keep"));
    ctx.health = true;
    let runner = Script::new(vec![query("simulate", json!([]))]);
    assert!(
        execute(
            choice(),
            &runner,
            Instant::now(),
            &AtomicBool::new(false),
            &ctx,
            "test",
            None
        )
        .is_err()
    );
}
