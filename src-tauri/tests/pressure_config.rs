//! Configurações de pressão em `pressure.json` (AC-PG-50, AC-PG-51, AC-PG-52): padrões, faixas e
//! ordem dos limiares com as mesmas mensagens da tela, leitura de arquivo ausente, ilegível ou
//! fora da faixa, e a lista "nunca tocar".
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::i18n;
use aioson_os_monitor_lib::pressure::config::{self, CONFIG_FILE, NeverTouchItem, PressureConfig, PressureDraft};

const NEVER_TOUCH_FORMAT: &str = r"Use o nome do executável (ex.: redis-server.exe) ou uma pasta (ex.: C:\dev\meu-projeto).";
const NEVER_TOUCH_DUPLICATE: &str = "Esse item já está na lista.";

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aioson-os-monitor-pressure-config-{name}-{}-{}-{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn draft() -> PressureDraft {
    PressureDraft::from_config(&PressureConfig::default())
}

fn errors(draft: &PressureDraft) -> Vec<(&'static str, String)> {
    config::validate_draft(draft).into_iter().map(|e| (e.field, e.message)).collect()
}

#[test]
fn ac_pg_50_defaults_follow_the_prd() {
    let defaults = PressureConfig::default();
    assert_eq!((defaults.attention_pct, defaults.critical_pct, defaults.emergency_pct), (80, 90, 95));
    assert_eq!((defaults.cpu_saturated_pct, defaults.cpu_window_secs, defaults.pause_max_mins), (90, 60, 5));
    assert!(defaults.never_touch.is_empty());
    let t = defaults.thresholds();
    assert_eq!((t.attention_pct, t.critical_pct, t.emergency_pct, t.cpu_saturated_pct, t.cpu_window_secs), (80.0, 90.0, 95.0, 90.0, 60));
    assert!(errors(&draft()).is_empty());
}

#[test]
fn ac_pg_50_emergency_must_stay_above_critical_next_to_the_field() {
    let d = PressureDraft { emergency_pct: 90, ..draft() };
    assert_eq!(errors(&d), vec![("emergencyPct", "A emergência precisa ficar acima do crítico (90%).".to_string())]);
    let d = PressureDraft { attention_pct: 92, ..draft() };
    assert_eq!(errors(&d), vec![("attentionPct", "A atenção precisa ficar abaixo do crítico (90%).".to_string())]);
}

#[test]
fn ac_pg_50_ranges_reject_values_outside_each_field() {
    let d = PressureDraft { attention_pct: 49, critical_pct: 100, emergency_pct: 0, ..draft() };
    let found = errors(&d);
    for field in ["attentionPct", "criticalPct", "emergencyPct"] {
        assert!(found.contains(&(field, "Use um número de 50 a 99.".to_string())), "{field}: {found:?}");
    }
    assert_eq!(errors(&PressureDraft { cpu_saturated_pct: 101, ..draft() }), vec![("cpuSaturatedPct", "Use um número de 50 a 100.".to_string())]);
    assert_eq!(errors(&PressureDraft { cpu_saturated_pct: 49, ..draft() }).len(), 1);
    assert_eq!(errors(&PressureDraft { cpu_window_secs: 9, ..draft() }), vec![("cpuWindowSecs", "Use de 10 a 600 segundos.".to_string())]);
    assert_eq!(errors(&PressureDraft { cpu_window_secs: 601, ..draft() }).len(), 1);
    assert_eq!(errors(&PressureDraft { pause_max_mins: 0, ..draft() }), vec![("pauseMaxMins", "Use de 1 a 15 minutos.".to_string())]);
    assert_eq!(errors(&PressureDraft { pause_max_mins: 16, ..draft() }).len(), 1);
    // Os limites das faixas valem.
    let edges = PressureDraft { attention_pct: 50, critical_pct: 55, emergency_pct: 99, cpu_saturated_pct: 100, cpu_window_secs: 600, pause_max_mins: 15 };
    assert!(errors(&edges).is_empty());
}

#[test]
fn ac_pg_51_switches_and_thresholds_survive_a_reopen() {
    let dir = temp_dir("persist");
    // Freio preventivo, limpeza automática e IA conselheira vêm ligados.
    let defaults = PressureConfig::default();
    assert!(defaults.preventive_brake && defaults.auto_clean && defaults.ai_advisor);
    let mut saved = PressureConfig { preventive_brake: false, ai_advisor: false, ..PressureConfig::default() };
    PressureDraft { attention_pct: 50, critical_pct: 55, emergency_pct: 99, ..draft() }.apply_to(&mut saved);
    config::save(&dir, &saved).unwrap();
    let loaded = config::load(&dir);
    assert_eq!(loaded.config, saved);
    assert_eq!(loaded.warning, None);
    assert!(!dir.join(format!("{CONFIG_FILE}.tmp")).exists());
}

#[test]
fn a_missing_file_means_defaults_and_an_unreadable_one_is_left_untouched() {
    let dir = temp_dir("missing");
    assert_eq!(config::load(&dir).config, PressureConfig::default());

    fs::write(dir.join(CONFIG_FILE), "{ not json").unwrap();
    let loaded = config::load(&dir);
    assert_eq!(loaded.config, PressureConfig::default());
    assert!(loaded.warning.unwrap().contains("não pôde ser lido"));
    assert_eq!(fs::read_to_string(dir.join(CONFIG_FILE)).unwrap(), "{ not json");
}

#[test]
fn out_of_range_values_in_the_file_go_back_to_defaults_with_a_warning() {
    let dir = temp_dir("sanitize");
    fs::write(dir.join(CONFIG_FILE), r#"{"criticalPct": 97, "emergencyPct": 96, "cpuWindowSecs": 5, "preventiveBrake": false}"#).unwrap();
    let loaded = config::load(&dir);
    let defaults = PressureConfig::default();
    assert_eq!((loaded.config.critical_pct, loaded.config.emergency_pct), (defaults.critical_pct, defaults.emergency_pct));
    assert_eq!(loaded.config.cpu_window_secs, defaults.cpu_window_secs);
    assert!(!loaded.config.preventive_brake, "a valid field is kept");
    let warning = loaded.warning.unwrap();
    assert!(warning.contains("limiares de memória") && warning.contains("CPU"), "{warning}");
}

#[test]
fn ac_pg_52_add_accepts_an_exe_or_a_folder_and_refuses_empty_bad_format_and_duplicates() {
    assert_eq!(config::parse_never_touch("   ").unwrap_err(), "Digite um executável ou uma pasta.");
    for bad in ["redis-server", r"dev\meu-projeto", "c:\\dev", "C:/dev", ".exe", r"C:\dev\a?b"] {
        assert_eq!(config::parse_never_touch(bad).unwrap_err(), NEVER_TOUCH_FORMAT, "{bad}");
    }
    assert_eq!(
        config::parse_never_touch("redis-server.exe").unwrap(),
        NeverTouchItem { exe: Some("redis-server.exe".to_string()), folder: None }
    );
    assert_eq!(
        config::parse_never_touch(r"C:\dev\meu-projeto\").unwrap(),
        NeverTouchItem { exe: None, folder: Some(r"C:\dev\meu-projeto".to_string()) }
    );

    let mut cfg = PressureConfig::default();
    config::add_never_touch(&mut cfg, config::parse_never_touch("redis-server.exe").unwrap()).unwrap();
    let dup = config::add_never_touch(&mut cfg, config::parse_never_touch("REDIS-SERVER.EXE").unwrap()).unwrap_err();
    assert_eq!(dup, NEVER_TOUCH_DUPLICATE);
    assert_eq!(dup, "Esse item já está na lista.");
    config::add_never_touch(&mut cfg, config::parse_never_touch(r"C:\dev\meu-projeto").unwrap()).unwrap();
    // A mesma pasta com outra caixa e barra no fim é a mesma.
    let same_folder = NeverTouchItem { exe: None, folder: Some(r"C:\DEV\Meu-Projeto\".to_string()) };
    assert_eq!(config::add_never_touch(&mut cfg, same_folder).unwrap_err(), NEVER_TOUCH_DUPLICATE);
    assert_eq!(cfg.never_touch.len(), 2);
}

#[test]
fn ac_pg_52_a_tree_pair_is_stored_as_exe_in_folder_and_removed_by_its_label() {
    let pair = NeverTouchItem { exe: Some("node.exe".to_string()), folder: Some(r"C:\dev\aioson-play-online\demo".to_string()) };
    assert_eq!(pair.label(), r"node.exe em C:\dev\aioson-play-online\demo");
    let mut cfg = PressureConfig::default();
    config::add_never_touch(&mut cfg, pair.clone()).unwrap();
    assert!(config::remove_never_touch(&mut cfg, r"node.exe em C:\dev\aioson-play-online\demo"));
    assert!(cfg.never_touch.is_empty());
    assert!(!config::remove_never_touch(&mut cfg, "node.exe"));
}

#[test]
fn ac_pg_52_exe_matches_by_name_folder_by_cwd_or_path_and_the_pair_by_both() {
    let exe = NeverTouchItem { exe: Some("Redis-Server.exe".to_string()), folder: None };
    assert!(exe.matches("redis-server.exe", None, None));
    assert!(!exe.matches("node.exe", None, None));

    let folder = NeverTouchItem { exe: None, folder: Some(r"C:\dev\demo".to_string()) };
    assert!(folder.matches("node.exe", None, Some(Path::new(r"C:\dev\demo\web"))));
    assert!(folder.matches("demo.exe", Some(Path::new(r"C:\dev\demo\bin\demo.exe")), Some(Path::new(r"C:\Users\x"))));
    assert!(!folder.matches("node.exe", None, Some(Path::new(r"C:\dev\demo-2"))), "a sibling folder with the same prefix does not match");

    let pair = NeverTouchItem { exe: Some("node.exe".to_string()), folder: Some(r"C:\dev\demo".to_string()) };
    assert!(pair.matches("node.exe", None, Some(Path::new(r"C:\dev\demo"))));
    assert!(!pair.matches("node.exe", None, Some(Path::new(r"C:\dev\other"))));
    assert!(!pair.matches("cargo.exe", None, Some(Path::new(r"C:\dev\demo"))));
}

// ---------- app-i18n: as mensagens seguem o idioma em uso (AC-app-i18n-06) ----------

#[test]
fn ac_app_i18n_06_in_english_validation_and_never_touch_messages_are_english() {
    i18n::with_language("en", || {
        let d = PressureDraft { emergency_pct: 90, ..draft() };
        assert_eq!(errors(&d), vec![("emergencyPct", "Emergency must stay above critical (90%).".to_string())]);
        let d = PressureDraft { attention_pct: 92, ..draft() };
        assert_eq!(errors(&d), vec![("attentionPct", "Attention must stay below critical (90%).".to_string())]);
        assert_eq!(errors(&PressureDraft { cpu_saturated_pct: 101, ..draft() }), vec![("cpuSaturatedPct", "Use a number from 50 to 100.".to_string())]);
        assert_eq!(errors(&PressureDraft { cpu_window_secs: 9, ..draft() }), vec![("cpuWindowSecs", "Use 10 to 600 seconds.".to_string())]);
        assert_eq!(errors(&PressureDraft { pause_max_mins: 0, ..draft() }), vec![("pauseMaxMins", "Use 1 to 15 minutes.".to_string())]);

        assert_eq!(config::parse_never_touch("   ").unwrap_err(), "Type an executable or a folder.");
        let mut cfg = PressureConfig::default();
        config::add_never_touch(&mut cfg, config::parse_never_touch("redis-server.exe").unwrap()).unwrap();
        let dup = config::add_never_touch(&mut cfg, config::parse_never_touch("redis-server.exe").unwrap()).unwrap_err();
        assert_eq!(dup, "That item is already on the list.");
    });
}

#[test]
fn ac_app_i18n_06_a_pair_label_follows_the_language_and_removes_by_a_label_shown_before_a_switch() {
    let pair = NeverTouchItem { exe: Some("node.exe".to_string()), folder: Some(r"C:\dev\demo".to_string()) };
    let english = i18n::with_language("en", || pair.label());
    assert_eq!(english, r"node.exe in C:\dev\demo");
    let mut cfg = PressureConfig::default();
    config::add_never_touch(&mut cfg, pair.clone()).unwrap();
    // A tela em pt-BR ainda mostrava o rótulo em inglês: o item sai do mesmo jeito (RULE-app-i18n-07).
    assert!(config::remove_never_touch(&mut cfg, &english));
    assert!(cfg.never_touch.is_empty());
}

#[test]
fn ac_app_i18n_06_in_english_an_unreadable_or_out_of_range_file_warns_in_english() {
    i18n::with_language("en", || {
        let dir = temp_dir("i18n-unreadable");
        fs::write(dir.join(CONFIG_FILE), "{ not json").unwrap();
        let warning = config::load(&dir).warning.unwrap();
        assert!(warning.starts_with("pressure.json could not be read."), "{warning}");

        let dir = temp_dir("i18n-sanitize");
        fs::write(dir.join(CONFIG_FILE), r#"{"criticalPct": 97, "emergencyPct": 96, "cpuWindowSecs": 5}"#).unwrap();
        let warning = config::load(&dir).warning.unwrap();
        assert!(warning.contains("memory thresholds, CPU"), "{warning}");
    });
}
