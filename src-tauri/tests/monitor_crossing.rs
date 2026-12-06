//! AC-01: classificação do estado do C: pelos limites (padrão: aviso 15 GB, crítico 5 GB).
use aioson_os_monitor_lib::monitor::build_status;
use aioson_os_monitor_lib::monitor::crossing::{BYTES_PER_GB, DiskState, classify};
use aioson_os_monitor_lib::monitor::disk::DiskSpace;
use aioson_os_monitor_lib::settings::Settings;

fn gb(value: f64) -> u64 {
    (value * BYTES_PER_GB) as u64
}

#[test]
fn ac01_default_thresholds_are_15_and_5_gb_read_every_60_s() {
    let settings = Settings::default();
    assert_eq!(settings.warning_gb, 15.0);
    assert_eq!(settings.critical_gb, 5.0);
    assert_eq!(settings.read_interval_secs, 60);
}

#[test]
fn ac01_healthy_at_15_gb_or_more() {
    assert_eq!(classify(gb(15.0), 15.0, 5.0), DiskState::Healthy);
    assert_eq!(classify(gb(40.1), 15.0, 5.0), DiskState::Healthy);
}

#[test]
fn ac01_warning_below_15_gb() {
    assert_eq!(classify(gb(15.0) - 1, 15.0, 5.0), DiskState::Warning);
    assert_eq!(classify(gb(12.4), 15.0, 5.0), DiskState::Warning);
    assert_eq!(classify(gb(5.0), 15.0, 5.0), DiskState::Warning);
}

#[test]
fn ac01_critical_below_5_gb() {
    assert_eq!(classify(gb(5.0) - 1, 15.0, 5.0), DiskState::Critical);
    assert_eq!(classify(gb(3.8), 15.0, 5.0), DiskState::Critical);
    assert_eq!(classify(0, 15.0, 5.0), DiskState::Critical);
}

#[test]
fn ac01_configured_thresholds_replace_the_defaults() {
    // Limite de aviso mais alto que o espaço livre: o mesmo disco passa a aviso.
    assert_eq!(classify(gb(39.2), 50.0, 5.0), DiskState::Warning);
    assert_eq!(classify(gb(39.2), 15.0, 5.0), DiskState::Healthy);
    assert_eq!(classify(gb(39.2), 60.0, 40.0), DiskState::Critical);
    assert_eq!(classify(gb(15.5), 15.75, 5.0), DiskState::Warning);
}

#[test]
fn ac01_status_carries_state_thresholds_and_clamped_interval() {
    let mut settings = Settings::default();
    let space = DiskSpace {
        free_bytes: gb(12.4),
        total_bytes: gb(464.8),
    };
    let status = build_status(space, &settings, 1_000);
    assert_eq!(status.state, DiskState::Warning);
    assert_eq!(status.warning_gb, 15.0);
    assert_eq!(status.critical_gb, 5.0);
    assert_eq!(status.interval_secs, 60);

    // Intervalo fora da faixa 10..=3600 s do AC-44 não vira laço apertado nem espera infinita.
    settings.read_interval_secs = 0;
    assert_eq!(build_status(space, &settings, 1_000).interval_secs, 10);
    settings.read_interval_secs = 999_999;
    assert_eq!(build_status(space, &settings, 1_000).interval_secs, 3600);
}

// ---------------------------------------------------------------------------------------------
// RULE-08 (AC-02, AC-03): cruzamentos, análise automática e notificação de crítico, com uma
// sequência simulada de leituras e um relógio simulado.
// ---------------------------------------------------------------------------------------------

use aioson_os_monitor_lib::monitor::crossing::{CrossingTracker, Decision, Reading};
use aioson_os_monitor_lib::monitor::notify::{ListState, critical_message};
use aioson_os_monitor_lib::scan::ScanTrigger;

const MIN_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MIN_MS;

/// Monitor simulado com aviso 15 GB e crítico 5 GB: cada leitura devolve a decisão, e a análise
/// pedida "começa" e vira a lista atual.
struct Sim {
    tracker: CrossingTracker,
    now: i64,
    list_at: Option<i64>,
    warning: f64,
    critical: f64,
    scans: Vec<(i64, ScanTrigger)>,
    notices: Vec<i64>,
}

impl Sim {
    fn new() -> Self {
        Self { tracker: CrossingTracker::default(), now: 0, list_at: None, warning: 15.0, critical: 5.0, scans: vec![], notices: vec![] }
    }

    fn read_at(&mut self, at: i64, free_gb: f64) -> Decision {
        self.now = at;
        let decision = self.tracker.observe(Reading {
            free_bytes: gb(free_gb),
            warning_gb: self.warning,
            critical_gb: self.critical,
            now_ms: at,
            list_started_at_ms: self.list_at,
        });
        if let Some(trigger) = decision.scan {
            self.tracker.scan_started(at);
            self.list_at = Some(at);
            self.scans.push((at, trigger));
        }
        if decision.notify_critical {
            self.notices.push(at);
        }
        decision
    }
}

#[test]
fn ac03_starting_the_app_below_the_warning_counts_as_a_crossing() {
    let mut sim = Sim::new();
    let first = sim.read_at(0, 12.0);
    assert_eq!(first, Decision { scan: Some(ScanTrigger::Warning), notify_critical: false });
    // As leituras seguintes, ainda no aviso, não disparam outra análise.
    for minute in 1..=30 {
        assert_eq!(sim.read_at(minute * MIN_MS, 12.0 - minute as f64 * 0.1), Decision::default());
    }
    assert_eq!(sim.scans.len(), 1);
}

#[test]
fn ac03_oscillating_below_warning_plus_1_gb_does_not_trigger_again() {
    let mut sim = Sim::new();
    sim.read_at(0, 20.0);
    assert!(sim.scans.is_empty(), "saudável na abertura não analisa");
    sim.read_at(MIN_MS, 14.0);
    assert_eq!(sim.scans, vec![(MIN_MS, ScanTrigger::Warning)]);
    // Sobe até 15,9 GB (acima do aviso, abaixo de aviso + 1 GB) e volta: não rearma.
    for (i, free) in [15.9, 14.5, 15.99, 14.0, 15.5, 13.0].into_iter().enumerate() {
        sim.read_at((7 * HOUR_MS) + i as i64 * MIN_MS, free);
    }
    assert_eq!(sim.scans.len(), 1);
    // Acima de 16 GB rearma; o próximo cruzamento, 6 h depois do anterior, analisa.
    sim.read_at(8 * HOUR_MS, 16.0);
    sim.read_at(8 * HOUR_MS + MIN_MS, 14.9);
    assert_eq!(sim.scans, vec![(MIN_MS, ScanTrigger::Warning), (8 * HOUR_MS + MIN_MS, ScanTrigger::Warning)]);
}

#[test]
fn ac03_two_automatic_analyses_stay_6_hours_apart() {
    let mut sim = Sim::new();
    sim.read_at(0, 14.0);
    sim.read_at(HOUR_MS, 17.0);
    // Cruzamento 2 h depois: dentro das 6 h, não analisa.
    assert_eq!(sim.read_at(2 * HOUR_MS, 14.0).scan, None);
    sim.read_at(3 * HOUR_MS, 17.0);
    // 6 h menos 1 ms: ainda não.
    assert_eq!(sim.read_at(6 * HOUR_MS - 1, 14.0).scan, None);
    sim.read_at(6 * HOUR_MS, 17.0);
    // Exatamente 6 h depois da primeira: analisa.
    assert_eq!(sim.read_at(6 * HOUR_MS + 1, 14.0).scan, Some(ScanTrigger::Warning));
    assert_eq!(sim.scans.len(), 2);
}

#[test]
fn ac03_entering_critical_with_a_list_older_than_1_hour_analyzes_inside_the_6_hours() {
    let mut sim = Sim::new();
    sim.read_at(0, 14.0);
    // 30 min depois entra no crítico: a lista tem menos de 1 h, só notifica.
    let fresh = sim.read_at(30 * MIN_MS, 4.0);
    assert_eq!(fresh, Decision { scan: None, notify_critical: true });

    let mut sim = Sim::new();
    sim.read_at(0, 14.0);
    // 2 h depois (dentro das 6 h) entra no crítico com a lista de 2 h: analisa de novo.
    let stale = sim.read_at(2 * HOUR_MS, 4.0);
    assert_eq!(stale, Decision { scan: Some(ScanTrigger::Critical), notify_critical: true });
    assert_eq!(sim.scans.len(), 2);
}

#[test]
fn ac03_a_new_crossing_inside_6_hours_in_critical_with_a_stale_list_analyzes() {
    let mut sim = Sim::new();
    sim.read_at(0, 14.0);
    sim.read_at(HOUR_MS, 20.0);
    // Cruza direto para o crítico 3 h depois: dentro das 6 h, mas a lista tem 3 h.
    assert_eq!(sim.read_at(3 * HOUR_MS, 3.0), Decision { scan: Some(ScanTrigger::Critical), notify_critical: true });
    sim.read_at(3 * HOUR_MS + 10 * MIN_MS, 20.0);
    // Novo cruzamento direto no crítico 20 min depois: lista nova, só notifica.
    assert_eq!(sim.read_at(3 * HOUR_MS + 20 * MIN_MS, 3.0), Decision { scan: None, notify_critical: true });
}

#[test]
fn ac02_the_critical_notification_goes_out_once_per_crossing() {
    let mut sim = Sim::new();
    sim.read_at(0, 14.0);
    for (i, free) in [4.5, 4.0, 6.0, 3.5, 12.0, 4.9].into_iter().enumerate() {
        sim.read_at((i as i64 + 1) * MIN_MS, free);
    }
    assert_eq!(sim.notices, vec![MIN_MS]);
    // Volta acima de aviso + 1 GB e entra de novo no crítico: novo cruzamento, nova notificação.
    sim.read_at(HOUR_MS, 30.0);
    sim.read_at(HOUR_MS + MIN_MS, 4.0);
    assert_eq!(sim.notices, vec![MIN_MS, HOUR_MS + MIN_MS]);
}

#[test]
fn ac03_saving_new_limits_already_below_the_warning_counts_as_a_crossing() {
    let mut sim = Sim::new();
    sim.read_at(0, 20.0);
    sim.read_at(MIN_MS, 20.0);
    assert!(sim.scans.is_empty());
    // O usuário salva aviso de 25 GB: a leitura de agora conta como cruzamento.
    sim.warning = 25.0;
    sim.tracker.rearm();
    assert_eq!(sim.read_at(2 * MIN_MS, 20.0).scan, Some(ScanTrigger::Warning));
    assert_eq!(sim.read_at(3 * MIN_MS, 20.0), Decision::default());
    assert_eq!(sim.scans.len(), 1);
}

#[test]
fn ac03_an_analysis_blocked_by_a_running_batch_goes_out_on_the_next_reading() {
    let mut tracker = CrossingTracker::default();
    let reading = |now_ms, free_gb| Reading { free_bytes: gb(free_gb), warning_gb: 15.0, critical_gb: 5.0, now_ms, list_started_at_ms: None };
    let first = tracker.observe(reading(0, 14.0));
    assert_eq!(first.scan, Some(ScanTrigger::Warning));
    // O lote em andamento recusou a varredura.
    tracker.scan_deferred(ScanTrigger::Warning);
    assert_eq!(tracker.observe(reading(MIN_MS, 14.0)).scan, Some(ScanTrigger::Warning));
    tracker.scan_started(MIN_MS);
    assert_eq!(tracker.observe(reading(2 * MIN_MS, 14.0)).scan, None);
}

#[test]
fn ac02_the_notification_text_says_the_list_state_and_that_nothing_is_deleted() {
    // Limpeza automática desligada: o texto da feature irmã, sem mudança (AC-PG-54).
    let (title, body) = critical_message(gb(3.8), 5.0, ListState::Ready { count: 9, bytes: gb(24.6) }, false);
    assert_eq!(title, "C: abaixo de 5 GB");
    assert_eq!(body, "3,8 GB livres. A lista de limpeza está pronta: 24,6 GB em 9 itens. Nada é apagado sem você.");
    let (title, body) = critical_message(gb(2.0), 4.5, ListState::Scanning, false);
    assert_eq!(title, "C: abaixo de 4,5 GB");
    assert!(body.starts_with("2,0 GB livres. A análise está rodando"), "{body}");
    assert!(body.ends_with("Nada é apagado sem você."));
    let (_, body) = critical_message(gb(2.0), 5.0, ListState::Missing, false);
    assert!(body.contains("Abra a revisão") && body.ends_with("Nada é apagado sem você."), "{body}");
}

/// AC-PG-54
#[test]
fn ac_pg_54_with_auto_clean_on_the_critical_notification_names_the_regenerable_exception() {
    let (title, body) = critical_message(gb(3.8), 5.0, ListState::Ready { count: 9, bytes: gb(24.6) }, true);
    assert_eq!(title, "C: abaixo de 5 GB");
    assert_eq!(
        body,
        "3,8 GB livres. A lista de limpeza está pronta: 24,6 GB em 9 itens. Só o regenerável que nada está usando sai sozinho; o resto espera você."
    );
    assert!(!body.contains("Nada é apagado sem você."));
}
