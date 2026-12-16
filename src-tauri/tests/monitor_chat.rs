use aioson_os_monitor_lib::ai::chat::{Scope, Session};
use std::sync::atomic::Ordering;

// AC-SR-05 AC-SR-13 AC-SR-32
#[test]
fn late_completion_cannot_publish_over_a_replacement() {
    let session = Session::default();
    let a = session.begin(Scope::Review, 1).unwrap();
    assert!(session.begin(Scope::Review, 2).is_err());
    session.cancel(Scope::Review, 1);
    let b = session.begin(Scope::Review, 2).unwrap();
    assert!(a.load(Ordering::SeqCst));
    assert!(!session.finish(Scope::Review, &a));
    assert!(!b.load(Ordering::SeqCst));
    session.emergency(true);
    assert!(b.load(Ordering::SeqCst));
    assert!(session.begin(Scope::Health, 3).is_err());
    session.emergency(false);
    let c = session.begin(Scope::Health, 4).unwrap();
    session.clear(Scope::Health);
    assert!(!session.finish(Scope::Health, &c));
}

// AC-SR-11 AC-SR-17
#[test]
fn validates_question_limits_before_work_starts() {
    use aioson_os_monitor_lib::ai::chat::Question;
    for (text, expected) in [
        (" ".to_owned(), false),
        ("a".repeat(360), true),
        ("a".repeat(361), false),
    ] {
        let q:Question=serde_json::from_value(serde_json::json!({"scope":"review","requestId":1,"revision":1,"stamp":null,"ids":[],"text":text})).unwrap();
        assert_eq!(q.valid(), expected);
    }
}

// AC-SR-14 AC-SR-16 AC-SR-18
#[test]
fn pressure_context_uses_the_displayed_episode_without_process_or_target_names() {
    use aioson_os_monitor_lib::{
        ai::chat_payload::{Context, pressure},
        pressure::{
            environment::FsEnvironment,
            episode::{Episode, Point},
            reading::PressureMonitor,
            sampler::SystemSample,
        },
    };
    let mut monitor = PressureMonitor::new(Box::<FsEnvironment>::default(), None, vec![]);
    let sample = SystemSample {
        at_ms: 5000,
        used_phys_bytes: 60,
        total_phys_bytes: 100,
        commit_used_bytes: 75,
        commit_limit_bytes: 100,
        cpu_pct: Some(30.0),
    };
    let mut view = monitor.tick(5000, Ok(sample), Ok(Default::default()));
    view.processes_error = Some("PRIVATE_COMMAND".into());
    view.recovery.episode = Some(Episode {
        trigger: Point {
            at_ms: 1000,
            sample: view.sample.unwrap(),
            groups: None,
        },
        early_target: Some("PRIVATE_TARGET".into()),
        brake_refused: true,
        status: "normal",
        attempts: vec![],
        concurrent: true,
        incomplete: false,
        ended_at_ms: Some(4000),
    });
    let snapshot = pressure(&view);
    assert_eq!(snapshot["episode"]["trigger"]["atMs"], 1000);
    assert_eq!(snapshot["sample"]["physicalPct"], 60.0);
    assert_eq!(snapshot["sample"]["commitPct"], 75.0);
    let ctx = Context {
        health: true,
        pressure: Some(snapshot),
        ..Default::default()
    };
    view.read_at_ms = 7000;
    let prompt = ctx
        .prompt("follow up", Some(&("first".into(), "earlier".into())), &[])
        .unwrap();
    assert!(!prompt.contains("PRIVATE_"));
    assert!(prompt.contains("earlier"));
    assert_eq!(ctx.pressure.unwrap()["readAt"], 5000);
    assert_eq!(pressure(&view)["readAt"], 7000);
}
