//! AC-PG-48: os últimos 10 min de amostras do sistema e das 5 árvores mais pesadas ficam em disco,
//! num anel que guarda só a janela, e alimentam o gráfico da régua; a marca de saída normal separa
//! um reinício de uma parada inesperada.
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::pressure::recorder::{
    FlightRecorder, LAST_STOP_FILE, RECORDER_FILE, RecorderSample, SLOTS, StopKind, TreeSample, WINDOW_MS, last_stop, load_last_stop,
    save_last_stop, window,
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aioson-os-monitor-recorder-{name}-{}-{}-{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample(at_ms: u64) -> RecorderSample {
    RecorderSample {
        at_ms,
        memory_pct: 60.0 + (at_ms % 30) as f32,
        cpu_pct: 20.0,
        top: (0..6)
            .map(|i| TreeSample {
                label: format!("árvore {i} · projeto"),
                memory_bytes: (6 - i) * 1_000_000,
            })
            .collect(),
    }
}

#[test]
fn ac_pg_48_ten_minutes_at_2_seconds_fit_the_ring() {
    assert_eq!(SLOTS, 300);
    assert_eq!(WINDOW_MS, 600_000);
}

#[test]
fn ac_pg_48_samples_survive_a_reopen_in_order_with_the_5_heaviest_trees() {
    let dir = temp_dir("reopen");
    {
        let (mut recorder, load) = FlightRecorder::open(&dir).unwrap();
        assert!(load.samples.is_empty());
        for i in 1..=10u64 {
            recorder.record(&sample(i * 2_000)).unwrap();
        }
    }
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert_eq!(load.samples.len(), 10);
    assert_eq!(load.samples.first().unwrap().at_ms, 2_000);
    assert_eq!(load.samples.last().unwrap().at_ms, 20_000);
    let last = load.samples.last().unwrap();
    assert_eq!(last.memory_pct, sample(20_000).memory_pct);
    assert_eq!(last.top.len(), 5);
    assert_eq!(last.top[0], TreeSample { label: "árvore 0 · projeto".into(), memory_bytes: 6_000_000 });
}

#[test]
fn ac_pg_48_the_ring_keeps_only_the_latest_300_samples() {
    let dir = temp_dir("ring");
    {
        let (mut recorder, _) = FlightRecorder::open(&dir).unwrap();
        for i in 1..=350u64 {
            recorder.record(&sample(i * 2_000)).unwrap();
        }
    }
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert_eq!(load.samples.len(), 300);
    assert_eq!(load.samples.first().unwrap().at_ms, 51 * 2_000);
    assert_eq!(load.samples.last().unwrap().at_ms, 350 * 2_000);
    // Continuar gravando depois de reabrir não sobrescreve o mais novo.
    drop(_recorder);
    let (mut recorder, _) = FlightRecorder::open(&dir).unwrap();
    recorder.record(&sample(351 * 2_000)).unwrap();
    drop(recorder);
    let (_r, load) = FlightRecorder::open(&dir).unwrap();
    assert_eq!(load.samples.first().unwrap().at_ms, 52 * 2_000);
    assert_eq!(load.samples.last().unwrap().at_ms, 351 * 2_000);
}

#[test]
fn ac_pg_48_the_chart_window_is_the_last_10_minutes() {
    let samples: Vec<RecorderSample> = (0..=400u64).map(|i| sample(1_000_000 + i * 2_000)).collect();
    let now = 1_000_000 + 400 * 2_000;
    let shown = window(&samples, now);
    assert_eq!(shown.first().unwrap().at_ms, now - WINDOW_MS);
    assert_eq!(shown.last().unwrap().at_ms, now);
    assert_eq!(shown.len(), 301);
}

#[test]
fn ac_pg_48_a_normal_exit_is_marked_and_a_crash_is_not() {
    let dir = temp_dir("exit");
    {
        let (mut recorder, _) = FlightRecorder::open(&dir).unwrap();
        recorder.record(&sample(2_000)).unwrap();
        recorder.mark_clean_exit().unwrap();
    }
    let (mut recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert!(load.previous_exit_clean);
    recorder.record(&sample(4_000)).unwrap();
    // Queda: sai sem a marca.
    drop(recorder);
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert!(!load.previous_exit_clean);
    assert_eq!(load.samples.len(), 2);
}

#[test]
fn ac_pg_48_an_unreadable_file_starts_a_fresh_ring() {
    let dir = temp_dir("corrupt");
    fs::write(dir.join(RECORDER_FILE), b"lixo").unwrap();
    let (mut recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert!(load.samples.is_empty());
    recorder.record(&sample(2_000)).unwrap();
    drop(recorder);
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert_eq!(load.samples.len(), 1);
}

#[test]
fn ac_pg_48_long_labels_are_cut_at_a_character_boundary() {
    let dir = temp_dir("label");
    let long = "ç".repeat(40);
    {
        let (mut recorder, _) = FlightRecorder::open(&dir).unwrap();
        recorder
            .record(&RecorderSample {
                at_ms: 2_000,
                memory_pct: 50.0,
                cpu_pct: 10.0,
                top: vec![TreeSample { label: long.clone(), memory_bytes: 1 }],
            })
            .unwrap();
    }
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    let label = &load.samples[0].top[0].label;
    assert!(long.starts_with(label.as_str()));
    assert!(label.len() <= 63);
}

// ---------- "Antes da última parada" (AC-PG-49) ----------

fn peaked(at_ms: u64, memory_pct: f32) -> RecorderSample {
    RecorderSample { at_ms, memory_pct, cpu_pct: 40.0, top: vec![TreeSample { label: format!("cargo build · aioson-play {at_ms}"), memory_bytes: 9 << 30 }] }
}

/// Um app que gravou 12 min de amostras (a 2 s) com o pico de 94% aos 8 min e parou sem a marca.
fn crashed_run(dir: &std::path::Path) -> u64 {
    let (mut recorder, _) = FlightRecorder::open(dir).unwrap();
    let start = 1_700_000_000_000u64;
    let mut last = start;
    for i in 0..360u64 {
        last = start + i * 2_000;
        let memory = if i == 240 { 94.0 } else { 70.0 };
        recorder.record(&peaked(last, memory)).unwrap();
    }
    last
}

#[test]
fn ac_pg_49_an_app_stop_without_the_clean_mark_keeps_the_10_minutes_before_it_and_the_peak() {
    let dir = temp_dir("stop-app");
    let stopped_at = crashed_run(&dir);
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert!(!load.previous_exit_clean);
    let now = stopped_at + 30_000;
    // O Windows está de pé desde antes da última amostra: foi o app que parou.
    let stop = last_stop(&load, now, stopped_at - 3_600_000).expect("an unexpected stop");
    assert_eq!(stop.kind, StopKind::App);
    assert_eq!(stop.stopped_at_ms, stopped_at);
    assert_eq!(stop.detected_at_ms, now);
    assert!(stop.samples.iter().all(|s| stopped_at - s.at_ms <= WINDOW_MS), "only the 10 min before the stop");
    assert_eq!(stop.samples.last().unwrap().at_ms, stopped_at);
    assert_eq!(stop.peak.memory_pct, 94.0);
    assert!(stop.peak.top[0].label.starts_with("cargo build · aioson-play"));

    // Gravado à parte: as gravações novas no anel não apagam o que havia antes da parada.
    save_last_stop(&dir, &stop).unwrap();
    assert!(dir.join(LAST_STOP_FILE).exists());
    assert_eq!(load_last_stop(&dir), Some(stop));
}

#[test]
fn ac_pg_49_a_windows_boot_after_the_last_sample_is_a_windows_stop() {
    let dir = temp_dir("stop-windows");
    let stopped_at = crashed_run(&dir);
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    let stop = last_stop(&load, stopped_at + 600_000, stopped_at + 120_000).unwrap();
    assert_eq!(stop.kind, StopKind::Windows);
}

#[test]
fn ac_pg_49_a_clean_exit_or_an_empty_ring_is_not_a_stop() {
    let dir = temp_dir("stop-clean");
    {
        let (mut recorder, _) = FlightRecorder::open(&dir).unwrap();
        recorder.record(&peaked(1_000, 80.0)).unwrap();
        recorder.mark_clean_exit().unwrap();
    }
    let (_recorder, load) = FlightRecorder::open(&dir).unwrap();
    assert!(load.previous_exit_clean);
    assert_eq!(last_stop(&load, 10_000, 0), None);

    let empty = temp_dir("stop-empty");
    drop(FlightRecorder::open(&empty).unwrap());
    let (_recorder, load) = FlightRecorder::open(&empty).unwrap();
    assert!(!load.previous_exit_clean, "the first run never marked a clean exit");
    assert_eq!(last_stop(&load, 10_000, 0), None, "nothing recorded, nothing to show");
    assert_eq!(load_last_stop(&empty), None);
}
