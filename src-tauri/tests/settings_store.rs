//! AC-44, AC-45, AC-46, RULE-12: faixas das configurações, crítico abaixo do aviso, arquivo com
//! `version`, campos ausentes, valores fora da faixa e arquivo corrompido, e os caminhos protegidos
//! com curinga.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::scan::protect::{pattern_covers, user_protection};
use aioson_os_monitor_lib::settings::store::{self, SETTINGS_VERSION, load, sanitize, save};
use aioson_os_monitor_lib::settings::validate::{
    SettingsDraft, critical_error, days_error, protected_path_error, quarantine_dir_error, root_format_error,
    validate_draft, warning_error,
};
use aioson_os_monitor_lib::settings::{AiProvider, Settings, Theme};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("aioson-os-monitor-settings-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn roots() -> Vec<String> {
    vec![r"C:\dev".to_string()]
}

fn draft() -> SettingsDraft {
    SettingsDraft::from_settings(&Settings::default())
}

#[test]
fn ac44_defaults_match_the_prd() {
    let s = Settings::default();
    assert_eq!((s.warning_gb, s.critical_gb, s.read_interval_secs), (15.0, 5.0, 60));
    assert_eq!((s.ai_provider, s.ai_fallback, s.ai_timeout_secs), (AiProvider::Claude, true, 120));
    assert_eq!((s.quarantine_retention_days, s.active_project_days), (7, 14));
    assert_eq!(s.quarantine_dir, r"D:\CleanDev\quarantine");
    assert!(s.start_with_windows);
    assert_eq!(s.theme, Theme::Dark);
    assert!(validate_draft(&draft(), &roots()).is_empty());
}

#[test]
fn ac44_warning_accepts_1_to_200_gb_with_one_decimal() {
    for ok in [1.0, 12.5, 15.0, 200.0] {
        assert_eq!(warning_error(ok), None, "{ok}");
    }
    assert_eq!(warning_error(0.9).as_deref(), Some("O aviso precisa ficar entre 1 e 200 GB."));
    assert_eq!(warning_error(200.5).as_deref(), Some("O aviso precisa ficar entre 1 e 200 GB."));
    assert_eq!(warning_error(12.55).as_deref(), Some("Use um número em GB, ex.: 15 ou 12,5."));
}

#[test]
fn rule12_critical_must_stay_below_the_warning() {
    assert_eq!(critical_error(5.0, 15.0), None);
    assert_eq!(critical_error(0.5, 1.0), None);
    assert_eq!(
        critical_error(20.0, 15.0).as_deref(),
        Some("O crítico (20 GB) precisa ser menor que o aviso (15 GB).")
    );
    assert_eq!(
        critical_error(12.5, 12.5).as_deref(),
        Some("O crítico (12,5 GB) precisa ser menor que o aviso (12,5 GB).")
    );
    assert_eq!(critical_error(0.4, 15.0).as_deref(), Some("O crítico precisa ser de pelo menos 0,5 GB."));
}

#[test]
fn ac44_integer_ranges_reject_the_edges_outside() {
    let mut d = draft();
    d.read_interval_secs = 9;
    d.ai_timeout_secs = 601;
    d.quarantine_retention_days = 0;
    d.active_project_days = 91;
    let errors = validate_draft(&d, &roots());
    let by_field: Vec<(&str, &str)> = errors.iter().map(|e| (e.field, e.message.as_str())).collect();
    assert_eq!(
        by_field,
        vec![
            ("readIntervalSecs", "Use de 10 a 3600 segundos."),
            ("aiTimeoutSecs", "Use de 30 a 600 segundos."),
            ("quarantineRetentionDays", "Use de 1 a 90 dias."),
            ("activeProjectDays", "Use de 1 a 90 dias."),
        ]
    );
    for (interval, timeout, days) in [(10, 30, 1), (3600, 600, 90)] {
        d.read_interval_secs = interval;
        d.ai_timeout_secs = timeout;
        d.quarantine_retention_days = days;
        d.active_project_days = days;
        assert!(validate_draft(&d, &roots()).is_empty());
    }
    assert_eq!(days_error(45), None);
}

#[test]
fn ac44_quarantine_must_be_absolute_and_off_c_and_off_the_roots() {
    assert_eq!(quarantine_dir_error(r"D:\CleanDev\quarantine", &roots()), None);
    assert_eq!(
        quarantine_dir_error(r"C:\quarentena", &roots()).as_deref(),
        Some(r"A quarentena no C: não libera espaço. Escolha outro drive, ex.: D:\CleanDev\quarantine.")
    );
    assert_eq!(
        quarantine_dir_error(r"quarentena", &roots()).as_deref(),
        Some(r"Use um caminho absoluto, ex.: D:\CleanDev\quarantine.")
    );
    assert!(quarantine_dir_error(r"D:\a|b", &roots()).is_some());
    let d_roots = vec![r"D:\projetos".to_string()];
    assert_eq!(
        quarantine_dir_error(r"D:\projetos\quarentena", &d_roots).as_deref(),
        Some("A quarentena não pode ficar dentro de uma raiz da varredura.")
    );
}

#[test]
fn ac46_roots_and_protected_paths_accept_folders_and_wildcard_patterns() {
    assert_eq!(root_format_error(r"C:\projetos"), None);
    assert!(root_format_error(r"projetos").is_some());
    assert!(root_format_error(r"C:\dev\*").is_some());

    for ok in [r"C:\dev\*\backups", r"**\.git", r"%USERPROFILE%\notas", r"D:\dados"] {
        assert_eq!(protected_path_error(ok), None, "{ok}");
    }
    for bad in [r"backups", r"**", r"*\x", r"C:\a?b", r"%%\x"] {
        assert_eq!(
            protected_path_error(bad).as_deref(),
            Some(r"Use um caminho absoluto ou padrão, ex.: C:\dev\*\backups."),
            "{bad}"
        );
    }
    assert_eq!(
        protected_path_error(r"%AIOSON_OS_MONITOR_NO_SUCH_VAR%\x").as_deref(),
        Some("A variável %AIOSON_OS_MONITOR_NO_SUCH_VAR% não existe nesta máquina.")
    );
}

#[test]
fn ac46_a_wildcard_pattern_protects_what_matches_and_what_is_inside() {
    assert!(pattern_covers(r"**\.git", r"c:\dev\site\dist\.git"));
    assert!(pattern_covers(r"**\.git", r"c:\dev\site\.git\objects"));
    assert!(!pattern_covers(r"**\.git", r"c:\dev\site\dist"));
    assert!(pattern_covers(r"c:\dev\*\backups", r"c:\dev\app\backups\node_modules"));
    assert!(!pattern_covers(r"c:\dev\*\backups", r"c:\dev\app\src\backups"));
    assert!(pattern_covers(r"c:\dev\app-*", r"c:\dev\app-web\target"));
    assert!(!pattern_covers(r"c:\dev\app-*", r"c:\dev\other\target"));

    let user = vec![r"C:\dev\*\backups".to_string()];
    assert!(user_protection(Path::new(r"C:\dev\app\backups\dist"), &user).is_some());
    assert!(user_protection(Path::new(r"C:\dev\app\dist"), &user).is_none());
    // Sem curinga: o candidato que contém o caminho protegido também fica protegido (RULE-04).
    let literal = vec![r"C:\dev\app\target\keep".to_string()];
    let reason = user_protection(Path::new(r"C:\dev\app\target"), &literal).unwrap();
    assert!(reason.starts_with("Contém keep"), "{reason}");
}

#[test]
fn ac45_save_writes_version_and_load_reads_it_back() {
    let dir = TempDir::new("roundtrip");
    let settings = Settings {
        warning_gb: 42.5,
        critical_gb: 4.5,
        protected_paths: vec![r"**\.git".to_string()],
        ..Default::default()
    };
    save(&dir.0, &settings, false).unwrap();
    let text = fs::read_to_string(store::settings_path(&dir.0)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["version"], SETTINGS_VERSION);
    assert_eq!(json["warningGb"], 42.5);
    let loaded = load(&dir.0);
    assert_eq!(loaded.settings, settings);
    assert_eq!(loaded.warning, None);
}

#[test]
fn missing_fields_take_the_defaults_without_a_warning() {
    let dir = TempDir::new("partial");
    fs::write(store::settings_path(&dir.0), r#"{ "warningGb": 40 }"#).unwrap();
    let loaded = load(&dir.0);
    assert_eq!(loaded.settings.warning_gb, 40.0);
    assert_eq!(loaded.settings.critical_gb, 5.0);
    assert_eq!(loaded.settings.read_interval_secs, 60);
    assert_eq!(loaded.warning, None);
}

#[test]
fn rule12_values_out_of_range_in_the_file_fall_back_to_the_defaults_with_a_warning() {
    let dir = TempDir::new("range");
    fs::write(
        store::settings_path(&dir.0),
        r#"{ "warningGb": 10, "criticalGb": 20, "readIntervalSecs": 1, "quarantineDir": "C:\\q" }"#,
    )
    .unwrap();
    let loaded = load(&dir.0);
    assert_eq!((loaded.settings.warning_gb, loaded.settings.critical_gb), (15.0, 5.0));
    assert_eq!(loaded.settings.read_interval_secs, 60);
    assert_eq!(loaded.settings.quarantine_dir, r"D:\CleanDev\quarantine");
    let warning = loaded.warning.unwrap();
    assert!(warning.contains("aviso e crítico, leitura, pasta da quarentena"), "{warning}");

    let mut fine = Settings::default();
    assert!(sanitize(&mut fine).is_empty());
}

#[test]
fn a_corrupted_file_loads_the_defaults_and_is_kept_as_bak_on_the_next_save() {
    let dir = TempDir::new("corrupt");
    let path = store::settings_path(&dir.0);
    fs::write(&path, "{ isto não é json").unwrap();
    let loaded = load(&dir.0);
    assert_eq!(loaded.settings, Settings::default());
    assert!(loaded.warning.unwrap().contains("usando os padrões"));
    // Carregar não reescreve o original.
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ isto não é json");

    save(&dir.0, &Settings::default(), true).unwrap();
    assert_eq!(fs::read_to_string(dir.0.join("settings.json.bak")).unwrap(), "{ isto não é json");
    assert_eq!(load(&dir.0).warning, None);
}

#[test]
fn ac45_a_draft_changes_only_the_form_fields() {
    let mut settings = Settings::default();
    settings.scan_roots.push(r"C:\projetos".to_string());
    settings.protected_paths.push(r"**\.git".to_string());
    settings.theme = Theme::Light;
    let mut d = draft();
    d.warning_gb = 30.0;
    d.ai_provider = AiProvider::None;
    d.quarantine_dir = r"  E:\Q  ".to_string();
    d.apply_to(&mut settings);
    assert_eq!(settings.warning_gb, 30.0);
    assert_eq!(settings.ai_provider, AiProvider::None);
    assert_eq!(settings.quarantine_dir, r"E:\Q");
    assert_eq!(settings.scan_roots, vec![r"C:\dev".to_string(), r"C:\projetos".to_string()]);
    assert_eq!(settings.protected_paths, vec![r"**\.git".to_string()]);
    assert_eq!(settings.theme, Theme::Light);
}

/// AC-app-i18n-12, RULE-app-i18n-08: um arquivo de antes do idioma, um idioma de tipo errado ou
/// vazio carregam sem aviso; o idioma fica sem escolha e as outras configurações continuam iguais.
#[test]
fn ac_i18n_12_old_or_wrong_language_values_load_without_touching_the_rest() {
    let dir = TempDir::new("language");
    let path = store::settings_path(&dir.0);
    for (file, expected) in [
        (r#"{ "version": 1, "warningGb": 40, "theme": "light" }"#, None),
        (r#"{ "version": 1, "warningGb": 40, "theme": "light", "language": 42 }"#, None),
        (r#"{ "version": 1, "warningGb": 40, "theme": "light", "language": { "tag": "en" } }"#, None),
        (r#"{ "version": 1, "warningGb": 40, "theme": "light", "language": "  " }"#, None),
        (r#"{ "version": 1, "warningGb": 40, "theme": "light", "language": "fr" }"#, Some("fr")),
        (r#"{ "version": 1, "warningGb": 40, "theme": "light", "language": "en" }"#, Some("en")),
    ] {
        fs::write(&path, file).unwrap();
        let loaded = load(&dir.0);
        assert_eq!(loaded.settings.language.as_deref(), expected, "{file}");
        assert_eq!((loaded.settings.warning_gb, loaded.settings.theme), (40.0, Theme::Light), "{file}");
        assert_eq!(loaded.warning, None, "{file}");
    }
}

/// RULE-app-i18n-06: "Salvar configurações" e "Voltar aos padrões" (o formulário) não mudam o idioma.
#[test]
fn rule_i18n_06_saving_the_form_keeps_the_chosen_language() {
    let mut settings = Settings { language: Some("en".to_string()), ..Settings::default() };
    let defaults_draft = SettingsDraft::from_settings(&Settings::default());
    defaults_draft.apply_to(&mut settings);
    assert_eq!(settings.language.as_deref(), Some("en"));

    let dir = TempDir::new("language-save");
    save(&dir.0, &settings, false).unwrap();
    assert_eq!(load(&dir.0).settings.language.as_deref(), Some("en"));
}

/// As mensagens de validação seguem o idioma em uso; em pt-BR o texto de sempre.
#[test]
fn ac_i18n_04_settings_validation_messages_follow_the_language() {
    use aioson_os_monitor_lib::i18n::with_language;
    assert_eq!(days_error(0).as_deref(), Some("Use de 1 a 90 dias."));
    with_language("en", || {
        assert_eq!(days_error(0).as_deref(), Some("Use 1 to 90 days."));
        assert_eq!(warning_error(0.9).as_deref(), Some("The warning must be between 1 and 200 GB."));
        assert_eq!(root_format_error("projetos").as_deref(), Some(r"Use an absolute path, e.g. C:\projects."));
    });
}

#[test] // AC-MS-07 AC-MS-08 AC-MS-16
fn model_settings_distinguish_legacy_data_from_invalid_explicit_choices() {
    use aioson_os_monitor_lib::ai::{catalog::CatalogState, selection::Selection};
    let dir = TempDir::new("model-settings");
    let path = store::settings_path(&dir.0);
    fs::write(&path, r#"{"aiProvider":"codex","aiTimeoutSecs":60,"aiFallback":false}"#).unwrap();
    let mut settings = load(&dir.0).settings;
    assert_eq!(settings.ai_provider, AiProvider::Codex);
    assert_eq!(settings.ai_timeout_secs, 60);
    assert!(!settings.ai_fallback);
    assert_eq!(settings.ai_models, Default::default());
    let catalog = CatalogState::default();
    let mut draft = SettingsDraft::from_settings(&settings);
    draft.ai_models.codex.model = Some("--config".into());
    assert_eq!(draft.model_errors(&settings, &catalog)[0].field, "codexModel");
    draft.ai_models.codex.model = Some("sample".into());
    assert!(!draft.model_errors(&settings, &catalog).is_empty());
    let query = catalog.begin(AiProvider::Codex, "settings".into()).unwrap();
    catalog.finish(query, Ok(vec![aioson_os_monitor_lib::ai::catalog::Model {
        id: "sample".into(), name: "Sample".into(), efforts: vec!["low".into()],
    }])).unwrap();
    draft.ai_models.codex.effort = Some("high".into());
    assert!(!draft.model_errors(&settings, &catalog).is_empty());
    draft.ai_models.codex.effort = Some("low".into());
    assert!(draft.model_errors(&settings, &catalog).is_empty());
    draft.apply_to(&mut settings);
    save(&dir.0, &settings, false).unwrap();
    assert_eq!(load(&dir.0).settings, settings);
    assert!(draft.model_errors(&settings, &CatalogState::default()).is_empty());
    for bad in ["null", "42", r#"{"codex":{"model":false},"claude":{"model":null,"effort":null}}"#, r#"{"codex":{}}"#] {
        fs::write(&path, format!(r#"{{"aiProvider":"codex","aiFallback":false,"aiModels":{bad}}}"#)).unwrap();
        let saved = load(&dir.0).settings;
        assert_eq!(saved.ai_provider, AiProvider::Codex);
        assert!(Selection::from_settings(&saved, &catalog).eligible().next().is_none());
    }
}
