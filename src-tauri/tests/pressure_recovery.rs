use aioson_os_monitor_lib::pressure::{
    classify::MemoryState,
    config::PressureConfig,
    episode::{Attempt, Point},
    reading::SampleView,
    recovery::Window,
};

// AC-SR-06 AC-SR-07
#[test]
fn missing_observations_are_never_replaced_by_later_points() {
    fn point(at_ms: u64) -> Point {
        Point {
            at_ms,
            groups: None,
            sample: SampleView {
                used_phys_bytes: 60,
                total_phys_bytes: 100,
                commit_used_bytes: 90,
                commit_limit_bytes: 100,
                physical_pct: 60.0,
                commit_pct: 90.0,
                memory_pct: 90.0,
                cpu_pct: Some(20.0),
            },
        }
    }
    let mut attempt = Attempt::new(1000, point(1000), None, "unsupported");
    attempt.measure(3000, None, true);
    attempt.measure(5000, Some(point(5000)), false);
    assert!(attempt.first.is_none());
    attempt.measure(60999, Some(point(60999)), false);
    assert!(!attempt.finished);
    attempt.measure(62000, Some(point(62000)), false);
    assert!(attempt.finished);
    assert_eq!(attempt.after, Some(point(62000)));
    let mut missing = Attempt::new(0, point(0), None, "noTarget");
    missing.measure(2000, Some(point(2000)), false);
    missing.measure(60000, None, true);
    missing.measure(62000, Some(point(62000)), false);
    assert_eq!(missing.first, Some(point(2000)));
    assert!(missing.finished && missing.after.is_none());
}

// AC-SR-01 AC-SR-05
#[test]
fn isolated_spikes_and_threshold_changes_do_not_trigger() {
    let mut window = Window::default();
    let mut limits = PressureConfig::default().thresholds();
    for t in (0..=32000).step_by(2000) {
        let pct = if t == 14000 {
            79.9
        } else if t == 32000 {
            84.0
        } else {
            82.0
        };
        assert!(!window.observe(t, MemoryState::Attention, pct, &limits));
    }
    limits.attention_pct = 81.0;
    for t in (34000..=64000).step_by(2000) {
        assert!(!window.observe(t, MemoryState::Attention, 84.0, &limits));
    }
    assert!(window.observe(66000, MemoryState::Attention, 85.0, &limits));
}

// AC-SR-01 AC-SR-31
#[test]
fn requires_continuous_attention_and_a_full_point() {
    let mut w = Window::default();
    let limits = PressureConfig::default().thresholds();
    for t in (0..30_000).step_by(2000) {
        assert!(!w.observe(t, MemoryState::Attention, 82.0, &limits));
    }
    assert!(w.observe(30_000, MemoryState::Attention, 83.0, &limits));
    assert!(!w.observe(36_000, MemoryState::Attention, 84.0, &limits));
    assert!(!w.observe(38_000, MemoryState::Critical, 90.0, &limits));
    assert!(!w.observe(40_000, MemoryState::Attention, 89.0, &limits));
}

// AC-SR-04
#[test]
fn legacy_disabled_brake_stays_disabled_after_upgrade() {
    let mut cfg: PressureConfig =
        serde_json::from_str(r#"{"preventiveBrake":false,"neverTouch":[{"exe":"python.exe"}]}"#).unwrap();
    assert!(!cfg.extra_enabled());
    cfg.resolve_extra();
    cfg.preventive_brake = true;
    let saved: PressureConfig = serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
    assert!(!saved.extra_enabled());
    assert_eq!(saved.never_touch[0].exe.as_deref(), Some("python.exe"));
}
