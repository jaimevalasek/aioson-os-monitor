//! AC-PG-01, AC-PG-02, AC-PG-03: leitura a cada 2 s com relógio falso, estados de memória pela
//! tabela de Definições (entrada, saída e histerese) e estados de CPU por janelas de tempo.
use std::path::{Path, PathBuf};

use aioson_os_monitor_lib::pressure::SAMPLE_INTERVAL_MS;
use aioson_os_monitor_lib::pressure::classify::{Classifier, CpuState, MemoryState, Observation, Thresholds};
use aioson_os_monitor_lib::pressure::processes::{ProcessInfo, ProcessTable};
use aioson_os_monitor_lib::pressure::sampler::{CpuTimes, SystemSample, cpu_pct_between};
use aioson_os_monitor_lib::pressure::service::PressureMonitor;
use aioson_os_monitor_lib::pressure::trees::{Environment, ProjectRef};

const GB: u64 = 1 << 30;

fn mem(at_ms: u64, memory_pct: f64) -> Observation {
    Observation {
        at_ms,
        memory_pct,
        cpu_pct: Some(10.0),
        brake_applied: false,
        ladder_exhausted_rising: false,
    }
}

fn cpu(at_ms: u64, cpu_pct: f64, brake_applied: bool) -> Observation {
    Observation {
        at_ms,
        memory_pct: 50.0,
        cpu_pct: Some(cpu_pct),
        brake_applied,
        ladder_exhausted_rising: false,
    }
}

/// Passa uma série de memórias, uma a cada 2 s, e devolve o estado de cada uma.
fn memory_series(values: &[f64]) -> Vec<MemoryState> {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    values
        .iter()
        .enumerate()
        .map(|(i, value)| classifier.observe(&mem(i as u64 * 2_000, *value), &t).memory)
        .collect()
}

#[test]
fn ac_pg_02_default_thresholds_match_the_prd() {
    let t = Thresholds::default();
    assert_eq!((t.attention_pct, t.critical_pct, t.emergency_pct), (80.0, 90.0, 95.0));
    assert_eq!((t.cpu_saturated_pct, t.cpu_window_secs), (90.0, 60));
}

#[test]
fn ac_pg_02_memory_enters_each_state_at_its_level() {
    use MemoryState::*;
    assert_eq!(memory_series(&[79.0]), vec![Normal]);
    assert_eq!(memory_series(&[80.0]), vec![Attention]);
    assert_eq!(memory_series(&[89.9]), vec![Attention]);
    assert_eq!(memory_series(&[90.0]), vec![Critical]);
}

#[test]
fn ac_pg_02_critical_exits_only_below_85() {
    use MemoryState::*;
    assert_eq!(memory_series(&[91.0, 86.0, 85.0, 84.9]), vec![Critical, Critical, Critical, Attention]);
}

#[test]
fn ac_pg_02_attention_exits_only_below_75() {
    use MemoryState::*;
    assert_eq!(memory_series(&[80.0, 76.0, 75.0, 74.9]), vec![Attention, Attention, Attention, Normal]);
}

#[test]
fn ac_pg_02_emergency_needs_95_percent_for_10_seconds() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    // 95% em 0 s, 2 s, ..., 8 s: ainda crítico; em 10 s, emergência.
    for at in (0..=8_000).step_by(2_000) {
        assert_eq!(classifier.observe(&mem(at, 95.0), &t).memory, MemoryState::Critical, "em {at} ms");
    }
    assert_eq!(classifier.observe(&mem(10_000, 96.0), &t).memory, MemoryState::Emergency);
}

#[test]
fn ac_pg_02_a_dip_below_95_restarts_the_10_seconds() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    classifier.observe(&mem(0, 95.0), &t);
    classifier.observe(&mem(6_000, 94.9), &t);
    assert_eq!(classifier.observe(&mem(10_000, 95.0), &t).memory, MemoryState::Critical);
    assert_eq!(classifier.observe(&mem(20_000, 95.0), &t).memory, MemoryState::Emergency);
}

#[test]
fn ac_pg_02_emergency_exits_below_90_into_critical() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    classifier.observe(&mem(0, 96.0), &t);
    assert_eq!(classifier.observe(&mem(10_000, 96.0), &t).memory, MemoryState::Emergency);
    assert_eq!(classifier.observe(&mem(12_000, 90.0), &t).memory, MemoryState::Emergency);
    assert_eq!(classifier.observe(&mem(14_000, 89.9), &t).memory, MemoryState::Critical);
}

#[test]
fn ac_pg_02_exhausted_ladder_with_rising_memory_is_an_emergency_above_critical() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    let mut obs = mem(0, 92.0);
    obs.ladder_exhausted_rising = true;
    assert_eq!(classifier.observe(&obs, &t).memory, MemoryState::Emergency);
}

#[test]
fn ac_pg_02_configured_thresholds_replace_the_defaults() {
    let mut classifier = Classifier::default();
    let t = Thresholds {
        attention_pct: 70.0,
        critical_pct: 85.0,
        emergency_pct: 92.0,
        ..Thresholds::default()
    };
    assert_eq!(classifier.observe(&mem(0, 70.0), &t).memory, MemoryState::Attention);
    assert_eq!(classifier.observe(&mem(2_000, 85.0), &t).memory, MemoryState::Critical);
    assert_eq!(classifier.observe(&mem(4_000, 80.0), &t).memory, MemoryState::Critical);
    assert_eq!(classifier.observe(&mem(6_000, 79.9), &t).memory, MemoryState::Attention);
}

/// CPU a `pct` de `from_s` a `to_s` (inclusive), uma leitura a cada 2 s.
fn cpu_run(classifier: &mut Classifier, from_s: u64, to_s: u64, pct: f64, brake: bool) -> CpuState {
    let t = Thresholds::default();
    let mut state = CpuState::Normal;
    for at in (from_s..=to_s).step_by(2) {
        state = classifier.observe(&cpu(at * 1_000, pct, brake), &t).cpu;
    }
    state
}

#[test]
fn ac_pg_03_cpu_at_100_percent_for_59_seconds_does_not_change_the_state() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    for at in [0, 2_000, 30_000, 58_000, 59_000] {
        assert_eq!(classifier.observe(&cpu(at, 100.0, false), &t).cpu, CpuState::Normal, "em {at} ms");
    }
}

#[test]
fn ac_pg_03_cpu_at_90_percent_for_60_seconds_is_saturated() {
    let mut classifier = Classifier::default();
    assert_eq!(cpu_run(&mut classifier, 0, 58, 90.0, false), CpuState::Normal);
    assert_eq!(cpu_run(&mut classifier, 60, 60, 90.0, false), CpuState::Saturated);
}

#[test]
fn ac_pg_03_saturation_exits_after_60_seconds_below_85() {
    let mut classifier = Classifier::default();
    cpu_run(&mut classifier, 0, 60, 95.0, false);
    // 87% não está abaixo de 85: continua saturada.
    assert_eq!(cpu_run(&mut classifier, 62, 200, 87.0, false), CpuState::Saturated);
    assert_eq!(cpu_run(&mut classifier, 202, 260, 84.0, false), CpuState::Saturated);
    assert_eq!(cpu_run(&mut classifier, 262, 262, 84.0, false), CpuState::Normal);
}

#[test]
fn ac_pg_03_cpu_emergency_needs_98_percent_for_5_minutes_with_the_brake() {
    let mut classifier = Classifier::default();
    assert_eq!(cpu_run(&mut classifier, 0, 298, 99.0, true), CpuState::Saturated);
    assert_eq!(cpu_run(&mut classifier, 300, 300, 99.0, true), CpuState::Emergency);
    assert_eq!(cpu_run(&mut classifier, 302, 360, 80.0, true), CpuState::Emergency);
    assert_eq!(cpu_run(&mut classifier, 362, 362, 80.0, true), CpuState::Normal);
}

#[test]
fn ac_pg_03_without_the_brake_there_is_no_cpu_emergency() {
    let mut classifier = Classifier::default();
    assert_eq!(cpu_run(&mut classifier, 0, 600, 100.0, false), CpuState::Saturated);
}

#[test]
fn ac_pg_03_an_unknown_cpu_keeps_the_state() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    let mut obs = cpu(0, 0.0, false);
    obs.cpu_pct = None;
    assert_eq!(classifier.observe(&obs, &t).cpu, CpuState::Normal);
}

#[test]
fn episode_starts_at_critical_and_ends_after_60_calm_seconds() {
    let mut classifier = Classifier::default();
    let t = Thresholds::default();
    assert_eq!(classifier.observe(&mem(0, 80.0), &t).episode_started_at_ms, None);
    assert_eq!(classifier.observe(&mem(2_000, 91.0), &t).episode_started_at_ms, Some(2_000));
    assert_eq!(classifier.observe(&mem(4_000, 84.0), &t).episode_started_at_ms, Some(2_000));
    assert_eq!(classifier.observe(&mem(62_000, 84.0), &t).episode_started_at_ms, Some(2_000));
    assert_eq!(classifier.observe(&mem(64_000, 84.0), &t).episode_started_at_ms, None);
}

#[test]
fn cpu_percent_comes_from_the_busy_share_of_system_times() {
    let prev = CpuTimes { idle: 1_000, kernel: 2_000, user: 1_000 };
    // 400 de kernel (300 ocioso) + 200 de usuário: 300 de 600 ocupados = 50%.
    let cur = CpuTimes { idle: 1_300, kernel: 2_400, user: 1_200 };
    assert_eq!(cpu_pct_between(prev, cur), 50.0);
    assert_eq!(cpu_pct_between(cur, cur), 0.0);
}

#[test]
fn memory_is_the_larger_of_physical_load_and_commit() {
    let sample = SystemSample {
        at_ms: 1,
        used_phys_bytes: 16 * GB,
        total_phys_bytes: 32 * GB,
        commit_used_bytes: 35 * GB,
        commit_limit_bytes: 50 * GB,
        cpu_pct: Some(10.0),
    };
    assert_eq!(sample.physical_pct(), 50.0);
    assert_eq!(sample.commit_pct(), 70.0);
    assert_eq!(sample.memory_pct(), 70.0);
}

struct NoProjects;

impl Environment for NoProjects {
    fn project_of(&mut self, dir: &Path) -> ProjectRef {
        ProjectRef {
            root: dir.to_path_buf(),
            name: dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }

    fn preview_port(&mut self, _project_root: &Path) -> Option<u16> {
        None
    }
}

fn sample(at_ms: u64, phys_pct: u64) -> SystemSample {
    SystemSample {
        at_ms,
        used_phys_bytes: 32 * GB * phys_pct / 100,
        total_phys_bytes: 32 * GB,
        commit_used_bytes: 10 * GB,
        commit_limit_bytes: 50 * GB,
        cpu_pct: Some(25.0),
    }
}

fn table() -> ProcessTable {
    ProcessTable {
        processes: vec![ProcessInfo {
            pid: 10,
            name: "aioson-play.exe".into(),
            started_at_s: 100,
            memory_bytes: GB,
            ..ProcessInfo::default()
        }],
        ports: Default::default(),
    }
}

fn monitor() -> PressureMonitor {
    PressureMonitor::new(Box::new(NoProjects), None, vec![PathBuf::from(r"C:\dev")])
}

#[test]
fn ac_pg_01_a_reading_every_2_seconds_shows_the_latest_values() {
    assert_eq!(SAMPLE_INTERVAL_MS, 2_000);
    let mut monitor = monitor();
    // Relógio falso: três leituras, a 2 s uma da outra.
    let readings = [(1_000_000, 50), (1_002_000, 82), (1_004_000, 91)];
    let views: Vec<_> = readings.iter().map(|&(at, pct)| monitor.tick(at, Ok(sample(at, pct)), Ok(table()))).collect();
    assert_eq!(views[2].read_at_ms, 1_004_000);
    let shown = views[2].sample.expect("leitura");
    assert!((shown.memory_pct - 91.0).abs() < 0.01);
    assert_eq!(shown.cpu_pct, Some(25.0));
    assert_eq!(views.iter().map(|v| v.memory_state).collect::<Vec<_>>(), vec![
        Some(MemoryState::Normal),
        Some(MemoryState::Attention),
        Some(MemoryState::Critical)
    ]);
    assert_eq!(views[2].episode_started_at_ms, Some(1_004_000));
    assert!(views[2].play_open);
}

#[test]
fn ac_pg_33_a_failed_memory_read_leaves_no_state_but_keeps_the_trees() {
    let mut monitor = monitor();
    let view = monitor.tick(5_000, Err("negado".into()), Ok(table()));
    assert_eq!(view.sample, None);
    assert_eq!(view.memory_state, None);
    assert_eq!(view.sample_error.as_deref(), Some("negado"));
    assert!(view.play_open);
}

#[test]
fn ac_pg_33_a_failed_process_read_keeps_memory_and_cpu() {
    let mut monitor = monitor();
    let view = monitor.tick(5_000, Ok(sample(5_000, 60)), Err("negado".into()));
    assert!(view.sample.is_some());
    assert_eq!(view.memory_state, Some(MemoryState::Normal));
    assert_eq!(view.processes_error.as_deref(), Some("negado"));
    assert!(view.trees.is_empty());
}
