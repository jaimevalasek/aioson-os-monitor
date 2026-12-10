//! Modo ausente (CAP-away-mode): AC-PG-35 (ligar com a duração), AC-PG-37 (fim, "Desligar" e
//! reinício), AC-PG-38 (volta depois de 10 min ociosos) e AC-PG-39 (relatório da ausência). A
//! autoridade da escada no modo ausente (AC-PG-36) está em `pressure_ladder.rs`, e a da emergência
//! (AC-PG-23) em `pressure_emergency.rs`.
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::history::{self, AuditEvent, PressureAudit, PressureAuditKind};
use aioson_os_monitor_lib::pressure::away::{
    AWAY_FILE, AwayChange, AwayDuration, AwayEnd, AwayMode, RETURN_IDLE_MS, ReturnDetector, away_path, load,
};
use aioson_os_monitor_lib::pressure::away_report::{self, UncertainItems};
use aioson_os_monitor_lib::pressure::notice::{NoticeAction, NoticeState, NoticeView};
use aioson_os_monitor_lib::pressure::trees::StaleKind;
use aioson_os_monitor_lib::pressure::recorder::{LastStop, RecorderSample, StopKind, save_last_stop};

const T0: u64 = 1_700_000_000_000;
const HOUR: u64 = 3_600_000;
const GB: u64 = 1 << 30;
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aioson-os-monitor-away-{name}-{}-{}-{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn ac_pg_35_each_duration_marks_its_end_and_until_return_has_none() {
    let cases = [
        (AwayDuration::Hours2, Some(T0 + 2 * HOUR)),
        (AwayDuration::Hours4, Some(T0 + 4 * HOUR)),
        (AwayDuration::Hours8, Some(T0 + 8 * HOUR)),
        (AwayDuration::UntilReturn, None),
    ];
    for (duration, until) in cases {
        let dir = temp_dir("durations");
        let mut mode = AwayMode::load(&dir);
        assert!(!mode.is_on(T0), "off before 'Ligar modo ausente'");
        assert_eq!(mode.turn_on(duration, T0).unwrap(), AwayChange::TurnedOn { duration, until_ms: until });
        let view = mode.view(T0 + 1).unwrap();
        assert!(view.on);
        assert_eq!((view.started_at_ms, view.duration, view.until_ms), (T0, duration, until));
    }
}

#[test]
fn ac_pg_37_the_mode_is_on_disk_before_it_counts_and_comes_back_on_after_an_app_restart() {
    let dir = temp_dir("restart");
    let mut mode = AwayMode::load(&dir);
    mode.turn_on(AwayDuration::Hours2, T0).unwrap();
    assert!(dir.join(AWAY_FILE).exists());
    drop(mode);

    // O app reinicia 30 min depois: o modo volta ligado com o mesmo fim.
    let mut again = AwayMode::load(&dir);
    assert!(again.is_on(T0 + HOUR / 2));
    assert_eq!(again.note_start(None, T0 + HOUR / 2), Some(AwayChange::Resumed { until_ms: Some(T0 + 2 * HOUR) }));
    assert_eq!(again.view(T0 + HOUR / 2).unwrap().until_ms, Some(T0 + 2 * HOUR));
}

#[test]
fn ac_pg_37_the_mode_ends_at_its_marked_time_even_when_the_app_was_closed() {
    let dir = temp_dir("expire");
    AwayMode::load(&dir).turn_on(AwayDuration::Hours2, T0).unwrap();
    // O app só abre 3 h depois: o fim conta no horário marcado.
    let mut mode = AwayMode::load(&dir);
    assert!(!mode.is_on(T0 + 3 * HOUR));
    assert_eq!(mode.follow(T0 + 3 * HOUR, None), vec![AwayChange::TurnedOff { by: AwayEnd::Duration }]);
    let session = load(&dir).unwrap();
    assert_eq!((session.ended_at_ms, session.ended_by), (Some(T0 + 2 * HOUR), Some(AwayEnd::Duration)));
    assert_eq!(mode.note_start(None, T0 + 3 * HOUR), None, "not resumed after its end");
    assert!(mode.follow(T0 + 3 * HOUR + 2_000, None).is_empty(), "the end is recorded once");

    // Durante o modo, a leitura a 1 ms do fim ainda vale.
    let dir = temp_dir("expire-edge");
    let mut mode = AwayMode::load(&dir);
    mode.turn_on(AwayDuration::Hours4, T0).unwrap();
    assert!(mode.follow(T0 + 4 * HOUR - 1, None).is_empty());
    assert!(mode.is_on(T0 + 4 * HOUR - 1));
    assert!(!mode.is_on(T0 + 4 * HOUR));
}

#[test]
fn ac_pg_37_turn_off_ends_the_mode_on_disk_and_twice_is_refused() {
    let dir = temp_dir("off");
    let mut mode = AwayMode::load(&dir);
    mode.turn_on(AwayDuration::UntilReturn, T0).unwrap();
    assert_eq!(mode.turn_off(T0 + HOUR).unwrap(), AwayChange::TurnedOff { by: AwayEnd::Owner });
    assert!(!mode.is_on(T0 + HOUR));
    let session = load(&dir).unwrap();
    assert_eq!((session.ended_at_ms, session.ended_by), (Some(T0 + HOUR), Some(AwayEnd::Owner)));
    assert_eq!(mode.turn_off(T0 + HOUR + 1).unwrap_err(), "O modo ausente já está desligado.");
    assert!(!AwayMode::load(&dir).is_on(T0 + 2 * HOUR), "still off after a restart");
}

#[test]
fn ac_pg_37_without_writing_the_file_the_mode_stays_off() {
    let dir = temp_dir("unwritable");
    // A pasta de dados é um arquivo: nada pode ser gravado nela.
    let blocked = dir.join("data");
    fs::write(&blocked, b"not a folder").unwrap();
    let mut mode = AwayMode::load(&blocked);
    let err = mode.turn_on(AwayDuration::Hours8, T0).unwrap_err();
    assert!(err.starts_with("Não deu para gravar o modo ausente"), "{err}");
    assert!(!mode.is_on(T0 + 1));
}

#[test]
fn ac_pg_37_an_unreadable_file_counts_as_off() {
    let dir = temp_dir("unreadable");
    fs::write(away_path(&dir), b"{ not json").unwrap();
    assert!(!AwayMode::load(&dir).is_on(T0));
    assert!(load(&dir).is_none());
}

#[test]
fn ac_pg_38_br_16_input_after_10_idle_minutes_is_the_return_and_shorter_breaks_are_not() {
    let mut detector = ReturnDetector::default();
    assert!(!detector.observe(0));
    assert!(!detector.observe(RETURN_IDLE_MS - 2_000), "9 min 58 s idle");
    assert!(!detector.observe(1_000), "input after less than 10 min is not a return");
    assert!(!detector.observe(RETURN_IDLE_MS), "10 min idle: waiting");
    assert!(!detector.observe(RETURN_IDLE_MS + 2_000));
    assert!(detector.observe(500), "keyboard or mouse after 10 min idle");
    assert!(!detector.observe(2_500), "only once");
}

#[test]
fn ac_pg_38_the_return_opens_the_summary_once_until_keep_or_turn_off() {
    let dir = temp_dir("return");
    let mut mode = AwayMode::load(&dir);
    // Desligado, a ociosidade não abre nada.
    assert!(mode.follow(T0, Some(RETURN_IDLE_MS + 1)).is_empty());
    assert!(mode.follow(T0 + 2_000, Some(100)).is_empty());

    mode.turn_on(AwayDuration::Hours8, T0).unwrap();
    assert!(mode.follow(T0 + 20 * 60_000, Some(RETURN_IDLE_MS + 60_000)).is_empty());
    assert_eq!(mode.follow(T0 + 20 * 60_000 + 2_000, Some(300)), vec![AwayChange::Returned]);
    assert_eq!(mode.view(T0 + 20 * 60_000 + 2_000).unwrap().returned_at_ms, Some(T0 + 20 * 60_000 + 2_000));

    // "Manter ligado": o resumo fecha e o modo segue.
    mode.keep();
    let view = mode.view(T0 + 21 * 60_000).unwrap();
    assert!(view.on && view.returned_at_ms.is_none());

    // Outra ausência longa abre de novo; "Desligar" fecha tudo.
    mode.follow(T0 + 40 * 60_000, Some(RETURN_IDLE_MS));
    assert_eq!(mode.follow(T0 + 40 * 60_000 + 2_000, Some(10)), vec![AwayChange::Returned]);
    mode.turn_off(T0 + 41 * 60_000).unwrap();
    let view = mode.view(T0 + 41 * 60_000).unwrap();
    assert!(!view.on && view.returned_at_ms.is_none());
}

fn stop(stopped_at_ms: u64, peak_pct: f32, kind: StopKind) -> LastStop {
    let peak = RecorderSample { at_ms: stopped_at_ms - 60_000, memory_pct: peak_pct, cpu_pct: 50.0, top: Vec::new() };
    LastStop { stopped_at_ms, detected_at_ms: stopped_at_ms + 120_000, kind, samples: vec![peak.clone()], peak }
}

#[test]
fn ac_pg_37_ac_pg_49_a_stop_while_away_enters_the_absence_and_the_mode_resumes() {
    let dir = temp_dir("stop");
    let mut mode = AwayMode::load(&dir);
    mode.turn_on(AwayDuration::Hours8, T0).unwrap();
    mode.note_episode(T0 + HOUR);
    let windows = stop(T0 + 3 * HOUR, 82.0, StopKind::Windows);
    assert_eq!(mode.note_start(Some(&windows), T0 + 3 * HOUR + 120_000), Some(AwayChange::Resumed { until_ms: Some(T0 + 8 * HOUR) }));
    let session = load(&dir).unwrap();
    assert_eq!(session.episodes, 1);
    assert_eq!(session.stops.len(), 1);
    assert_eq!((session.stops[0].kind, session.stops[0].resumed_at_ms), (StopKind::Windows, T0 + 3 * HOUR + 120_000));

    // Uma parada antes do modo não entra na ausência.
    let mut fresh = AwayMode::load(&temp_dir("stop-before"));
    fresh.turn_on(AwayDuration::Hours2, T0).unwrap();
    fresh.note_start(Some(&stop(T0 - HOUR, 97.0, StopKind::App)), T0 + 1);
    assert!(fresh.session().unwrap().stops.is_empty());
}

fn audit_line(dir: &std::path::Path, at_ms: u64, action: PressureAuditKind, tree: &str, reason: &str, freed: Option<u64>) {
    let record = PressureAudit {
        action,
        tree: tree.to_string(),
        project: "aioson-play".to_string(),
        tree_id: format!("{tree}-1"),
        metric: Some("memory".to_string()),
        threshold_pct: Some(90.0),
        mode: "away".to_string(),
        decided_by: "rule".to_string(),
        memory_before_pct: Some(93.0),
        cpu_before_pct: Some(60.0),
        memory_after_pct: Some(80.0),
        cpu_after_pct: Some(40.0),
        reason: Some(reason.to_string()),
        freed_bytes: freed,
        stale_kind: None,
    };
    history::audit(dir, at_ms as i64, &AuditEvent::PressureAction(&record));
}

fn notice(at_ms: u64, state: NoticeState) -> NoticeView {
    NoticeView {
        id: format!("n{at_ms}"),
        created_at_ms: at_ms,
        cli: "claude".to_string(),
        tree_id: "playwright test-1".to_string(),
        tree: "playwright test".to_string(),
        project: "aioson-os-monitor".to_string(),
        action: NoticeAction::Killed,
        text: "O Aioson OS Monitor encerrou playwright test".to_string(),
        state,
        delivered_at_ms: None,
        reason: None,
    }
}

#[test]
fn ac_pg_39_the_report_lists_the_period_timeline_freed_memory_crashes_notices_and_pending() {
    let dir = temp_dir("report");
    let mut mode = AwayMode::load(&dir);
    mode.turn_on(AwayDuration::Hours8, T0).unwrap();
    mode.note_episode(T0 + HOUR);
    mode.note_episode(T0 + 4 * HOUR);
    let windows = stop(T0 + 3 * HOUR, 96.0, StopKind::Windows);
    save_last_stop(&dir, &windows).unwrap();
    mode.note_start(Some(&windows), T0 + 3 * HOUR + 120_000);

    audit_line(&dir, T0 - 60_000, PressureAuditKind::Brake, "antes", "fora do período", None);
    audit_line(&dir, T0 + HOUR, PressureAuditKind::Brake, "cargo build", "memória em 91%", None);
    audit_line(&dir, T0 + HOUR + 1, PressureAuditKind::PreventiveOn, "cargo build", "preventivo", None);
    audit_line(&dir, T0 + 2 * HOUR, PressureAuditKind::Pause, "cargo test", "até cargo build em aioson-play terminar", None);
    audit_line(&dir, T0 + 2 * HOUR + 10, PressureAuditKind::Kill, "npm run dev", "órfão: o pai terminou", Some(GB / 2));
    audit_line(&dir, T0 + 4 * HOUR, PressureAuditKind::EmergencyKill, "playwright test", "5,0 GB devolvidos", Some(5 * GB));
    audit_line(&dir, T0 + 4 * HOUR + 10, PressureAuditKind::KillRefused, "vite", "acesso negado", None);
    audit_line(&dir, T0 + 9 * HOUR, PressureAuditKind::Brake, "depois", "fora do período", None);

    let notices = vec![notice(T0 + 4 * HOUR, NoticeState::Delivered), notice(T0 + 5 * HOUR, NoticeState::NotDelivered), notice(T0 - HOUR, NoticeState::NotDelivered)];
    let uncertain = Some(UncertainItems { count: 3, bytes: 2 * GB });
    let report = away_report::build(&dir, mode.session(), T0 + 10 * HOUR, 95.0, notices, uncertain);

    assert_eq!(report.period_end_ms, Some(T0 + 8 * HOUR), "the period ends at the marked end");
    let kinds: Vec<_> = report.rows.iter().map(|r| (r.audit.action, r.audit.tree.as_str())).collect();
    assert_eq!(
        kinds,
        [
            (PressureAuditKind::Brake, "cargo build"),
            (PressureAuditKind::Pause, "cargo test"),
            (PressureAuditKind::Kill, "npm run dev"),
            (PressureAuditKind::EmergencyKill, "playwright test"),
            (PressureAuditKind::KillRefused, "vite"),
        ],
        "in order, inside the period, without the preventive brake"
    );
    assert_eq!(report.rows[0].at_ms, (T0 + HOUR) as i64);
    assert_eq!(report.rows[1].audit.reason.as_deref(), Some("até cargo build em aioson-play terminar"));
    assert_eq!(report.memory_freed_bytes, GB / 2 + 5 * GB);
    assert_eq!(report.session.as_ref().unwrap().episodes, 2);
    assert_eq!(report.stops.len(), 1);
    assert_eq!(report.crashes, 1, "the stop came with memory in the emergency");
    assert_eq!(report.notices.len(), 2, "only the notices of the period");
    assert_eq!(report.pending_count, 2, "the refused kill and the undelivered notice");
    assert_eq!(report.uncertain, uncertain);
    assert_eq!(report.last_stop.as_ref().map(|s| s.stopped_at_ms), Some(T0 + 3 * HOUR));
}

#[test]
fn ac_pg_39_an_absence_without_actions_has_an_empty_timeline_and_no_ever_away_has_no_session() {
    let dir = temp_dir("report-empty");
    let mut mode = AwayMode::load(&dir);
    let never = away_report::build(&dir, mode.session(), T0, 95.0, Vec::new(), None);
    assert!(never.session.is_none() && never.rows.is_empty());

    mode.turn_on(AwayDuration::Hours2, T0).unwrap();
    audit_line(&dir, T0 + 60_000, PressureAuditKind::PreventiveOn, "cargo build", "preventivo", None);
    mode.turn_off(T0 + HOUR).unwrap();
    let report = away_report::build(&dir, mode.session(), T0 + 2 * HOUR, 95.0, Vec::new(), None);
    assert_eq!(report.period_end_ms, Some(T0 + HOUR), "ends when the owner turned it off");
    assert!(report.rows.is_empty(), "'Nada aconteceu enquanto você estava fora.'");
    assert_eq!((report.memory_freed_bytes, report.crashes, report.pending_count), (0, 0, 0));
    assert!(report.last_stop.is_none());
}

// ---------- app-i18n: o rótulo do encerramento sai do código (AC-app-i18n-17, RULE-app-i18n-07) ----------

fn kill_line(dir: &std::path::Path, at_ms: u64, reason: &str, stale_kind: Option<StaleKind>) {
    let record = PressureAudit {
        action: PressureAuditKind::Kill,
        tree: "vite".to_string(),
        project: "site".to_string(),
        tree_id: format!("vite-{at_ms}"),
        metric: None,
        threshold_pct: None,
        mode: "away".to_string(),
        decided_by: "rule".to_string(),
        memory_before_pct: Some(93.0),
        cpu_before_pct: None,
        memory_after_pct: None,
        cpu_after_pct: None,
        reason: Some(reason.to_string()),
        freed_bytes: Some(GB / 4),
        stale_kind,
    };
    history::audit(dir, at_ms as i64, &AuditEvent::PressureAction(&record));
}

#[test]
fn ac_app_i18n_17_the_report_reads_the_stale_kind_of_english_lines_and_old_portuguese_lines() {
    let dir = temp_dir("stale-kind");
    let mut mode = AwayMode::load(&dir);
    mode.turn_on(AwayDuration::Hours8, T0).unwrap();
    kill_line(&dir, T0 + HOUR, "orphan: the parent process died 2 h ago", Some(StaleKind::Orphan));
    kill_line(&dir, T0 + HOUR + 1, "forgotten: port 5173 open, no Play terminal for 46 min", Some(StaleKind::Forgotten));
    kill_line(&dir, T0 + HOUR + 2, "duplicate: the same command runs 2 times in this folder", Some(StaleKind::Duplicate));
    kill_line(&dir, T0 + HOUR + 3, "killed by you", None);
    // Linhas gravadas antes do código: só o motivo em português.
    kill_line(&dir, T0 + HOUR + 4, "órfão: o processo pai morreu há 2 h", None);
    kill_line(&dir, T0 + HOUR + 5, "esquecido: porta 5173 aberta, sem terminal do Play há 46 min", None);
    kill_line(&dir, T0 + HOUR + 6, "duplicado: o mesmo comando roda 2 vezes nesta pasta", None);
    kill_line(&dir, T0 + HOUR + 7, "encerrado por você", None);

    let report = away_report::build(&dir, mode.session(), T0 + 2 * HOUR, 95.0, Vec::new(), None);
    let kinds: Vec<_> = report.rows.iter().map(|r| r.audit.stale_kind).collect();
    assert_eq!(
        kinds,
        [
            Some(StaleKind::Orphan),
            Some(StaleKind::Forgotten),
            Some(StaleKind::Duplicate),
            None,
            Some(StaleKind::Orphan),
            Some(StaleKind::Forgotten),
            Some(StaleKind::Duplicate),
            None,
        ]
    );
    let row = serde_json::to_value(&report.rows[4]).unwrap();
    assert_eq!(row["staleKind"], "orphan", "the screen gets the code even for an old line");
}
