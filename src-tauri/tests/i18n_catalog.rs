//! CAP-app-i18n-catalog e CAP-app-i18n-choice: os arquivos de idioma entregues são iguais à
//! referência (AC-app-i18n-10), o idioma vem da escolha gravada ou do Windows (AC-app-i18n-01,
//! AC-app-i18n-02), um idioma a mais entra só com o arquivo (AC-app-i18n-09), e um texto faltando
//! ou um arquivo ilegível nunca mostra a chave crua (AC-app-i18n-11).
use aioson_os_monitor_lib::i18n::check::{self, check_all, compare, parse};
use aioson_os_monitor_lib::i18n::{self, Catalog, LanguageOption, t, t_count, t_with, with_language};

const PT_BR: &str = include_str!("../../locales/pt-BR.json");
const EN: &str = include_str!("../../locales/en.json");

fn shipped() -> Vec<(String, String)> {
    vec![("pt-BR".to_string(), PT_BR.to_string()), ("en".to_string(), EN.to_string())]
}

/// Um idioma de teste feito como o README manda: copia `en.json`, troca o nome e um texto.
fn test_language() -> String {
    EN.replacen("\"name\": \"English\"", "\"name\": \"Test language\"", 1)
        .replacen("\"tray.menu.open\": \"Open Aioson OS Monitor\"", "\"tray.menu.open\": \"Abrir test\"", 1)
}

fn catalog_with(extra: &[(&str, &str)]) -> Catalog {
    let mut sources: Vec<(&str, &str)> = vec![("pt-BR", PT_BR), ("en", EN)];
    sources.extend_from_slice(extra);
    Catalog::from_sources(&sources)
}

#[test]
fn ac10_shipped_language_files_match_the_reference() {
    assert_eq!(check_all(&shipped()), Vec::<String>::new());
    assert_eq!(i18n::languages().len(), 2);
}

#[test]
fn ac10_missing_extra_and_renamed_variables_point_at_file_and_key() {
    let reference = parse("pt-BR", PT_BR).unwrap();
    let missing = EN.replacen("  \"tray.menu.quit\": \"Quit Aioson OS Monitor\",\n", "", 1);
    let problems = compare(&reference, &parse("en", &missing).unwrap());
    assert_eq!(problems, vec!["en.json: falta a chave `tray.menu.quit`".to_string()]);

    let extra = EN.replacen("\"_meta\"", "\"tray.menu.extra\": \"Extra\",\n  \"_meta\"", 1);
    let problems = compare(&reference, &parse("en", &extra).unwrap());
    assert_eq!(problems, vec!["en.json: chave a mais `tray.menu.extra` (não existe em pt-BR.json)".to_string()]);

    let renamed = EN.replacen("C: below {gb} GB", "C: below {free} GB", 1);
    let problems = compare(&reference, &parse("en", &renamed).unwrap());
    assert_eq!(
        problems,
        vec!["en.json: `notify.critical.title` tem as variáveis [{free}], mas pt-BR.json tem [{gb}]".to_string()]
    );

    let no_name = EN.replacen("\"name\": \"English\"", "\"label\": \"English\"", 1);
    let problems = check_all(&[("pt-BR".to_string(), PT_BR.to_string()), ("en".to_string(), no_name)]);
    assert_eq!(problems, vec!["en.json: falta `_meta.name`, o nome do idioma".to_string()]);
}

#[test]
fn ac10_a_broken_language_file_blocks_the_build_check() {
    let problems = check_all(&[("pt-BR".to_string(), PT_BR.to_string()), ("en".to_string(), "{ \"_meta\": ".to_string())]);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("en.json: JSON inválido"), "{problems:?}");
}

#[test]
fn ac09_an_extra_language_file_shows_up_by_its_own_name_and_can_be_chosen() {
    let extra = test_language();
    let catalog = catalog_with(&[("xx", &extra)]);
    assert_eq!(
        catalog.languages(),
        vec![
            LanguageOption { tag: "pt-BR".into(), name: "Português (Brasil)".into() },
            LanguageOption { tag: "en".into(), name: "English".into() },
            LanguageOption { tag: "xx".into(), name: "Test language".into() },
        ]
    );
    assert_eq!(catalog.resolve(Some("xx"), Some("pt-BR")), "xx");
    assert_eq!(catalog.text("xx", "tray.menu.open", None, &[]), "Abrir test");
    assert_eq!(check_all(&[("pt-BR".into(), PT_BR.into()), ("en".into(), EN.into()), ("xx".into(), extra)]), Vec::<String>::new());
}

#[test]
fn ac01_ac02_language_follows_the_saved_choice_then_windows_then_english() {
    let catalog = catalog_with(&[]);
    // Sem escolha: o Windows decide (AC-app-i18n-01, AC-app-i18n-02).
    assert_eq!(catalog.resolve(None, Some("pt-BR")), "pt-BR");
    assert_eq!(catalog.resolve(None, Some("pt-PT")), "pt-BR");
    assert_eq!(catalog.resolve(None, Some("en-US")), "en");
    assert_eq!(catalog.resolve(None, Some("es-MX")), "en");
    assert_eq!(catalog.resolve(None, Some("de-DE")), "en");
    assert_eq!(catalog.resolve(None, None), "en");
    // A escolha gravada vale sobre o Windows; uma que não existe mais é ignorada (AC-app-i18n-12).
    assert_eq!(catalog.resolve(Some("en"), Some("pt-BR")), "en");
    assert_eq!(catalog.resolve(Some("pt-BR"), Some("en-US")), "pt-BR");
    assert_eq!(catalog.resolve(Some("fr"), Some("pt-BR")), "pt-BR");
    assert_eq!(catalog.resolve(Some("fr"), Some("en-GB")), "en");
}

#[test]
fn ac09_windows_language_matches_an_added_file_by_primary_language() {
    let spanish = test_language().replacen("Test language", "Español", 1);
    let catalog = catalog_with(&[("es", &spanish)]);
    assert_eq!(catalog.resolve(None, Some("es-MX")), "es");
    assert_eq!(catalog.resolve(None, Some("es")), "es");
}

#[test]
fn ac11_missing_text_falls_back_to_english_never_the_raw_key() {
    let partial = test_language().replacen("  \"tray.menu.quit\": \"Quit Aioson OS Monitor\",\n", "", 1);
    let catalog = catalog_with(&[("xx", &partial)]);
    assert_eq!(catalog.text("xx", "tray.menu.quit", None, &[]), "Quit Aioson OS Monitor");
    assert_eq!(catalog.text("xx", "tray.menu.open", None, &[]), "Abrir test");
}

#[test]
fn ac11_an_unreadable_language_file_leaves_the_list_without_breaking_the_app() {
    let catalog = catalog_with(&[("xx", "{ not json")]);
    let tags: Vec<String> = catalog.languages().into_iter().map(|l| l.tag).collect();
    assert_eq!(tags, vec!["pt-BR", "en"]);
    assert_eq!(catalog.resolve(Some("xx"), Some("pt-BR")), "pt-BR");
}

#[test]
fn ac05_disk_notification_texts_and_plurals_follow_the_language() {
    assert_eq!(t("notify.critical.action_review"), "Revisar");
    assert_eq!(t_count("notify.critical.items", 1, &[]), "1 item");
    assert_eq!(t_count("notify.critical.items", 9, &[]), "9 itens");
    with_language("en", || {
        assert_eq!(t("notify.critical.action_review"), "Review");
        assert_eq!(t("notify.critical.action_later"), "Later");
        assert_eq!(t_count("notify.critical.items", 1, &[]), "1 item");
        assert_eq!(t_count("notify.critical.items", 9, &[]), "9 items");
        assert_eq!(t_with("notify.critical.title", &[("gb", &"5")]), "C: below 5 GB");
    });
    // O override é só da thread: fora dele, o padrão dos testes continua pt-BR.
    assert_eq!(t("notify.critical.action_later"), "Depois");
}

#[test]
fn placeholders_are_read_from_braces_only() {
    assert_eq!(check::placeholders("{gb} GB · {state}").into_iter().collect::<Vec<_>>(), vec!["gb", "state"]);
    assert!(check::placeholders("A variável %{name}% não existe").contains("name"));
    assert!(check::placeholders("sem variáveis").is_empty());
}

#[test]
fn ac05_disk_notification_message_is_written_in_the_active_language() {
    use aioson_os_monitor_lib::monitor::notify::{ListState, auto_clean_message, critical_message};
    let gb = |value: f64| (value * 1024f64.powi(3)) as u64;
    with_language("en", || {
        let (title, body) = critical_message(gb(3.8), 5.0, ListState::Ready { count: 9, bytes: gb(24.6) }, false);
        assert_eq!(title, "C: below 5 GB");
        assert!(body.contains("GB free. The cleanup list is ready: "), "{body}");
        assert!(body.ends_with(" GB in 9 items. Nothing is deleted without you."), "{body}");
        let (_, body) = critical_message(gb(2.0), 5.0, ListState::Missing, true);
        assert!(body.ends_with("Open the review to analyze C:. Only regenerable items nothing is using leave on their own; the rest waits for you."), "{body}");
        let (title, body) = auto_clean_message(gb(1.0), 1);
        assert!(title.starts_with("Automatic cleanup: "), "{title}");
        assert_eq!(body, "1 regenerable item left C: without confirmation. Uncertain and protected items stay with you.");
    });
}

// ---------- AC-app-i18n-08: números e horas no formato do idioma ----------

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

#[test]
fn ac08_decimals_use_a_comma_in_pt_br_and_a_point_in_english() {
    use aioson_os_monitor_lib::i18n::{decimal, threshold};
    assert_eq!(decimal(3.94, 1), "3,9");
    assert_eq!(threshold(5.0), "5");
    assert_eq!(threshold(4.5), "4,5");
    with_language("en", || {
        assert_eq!(decimal(3.94, 1), "3.9");
        assert_eq!(threshold(5.0), "5");
        assert_eq!(threshold(4.5), "4.5");
    });
}

#[test]
fn ac08_clock_is_24_hours_in_pt_br_and_am_pm_in_english() {
    use aioson_os_monitor_lib::i18n::clock;
    assert_eq!(clock(14, 5), "14:05");
    assert_eq!(clock(9, 5), "09:05");
    with_language("en", || {
        assert_eq!(clock(14, 5), "2:05 PM");
        assert_eq!(clock(9, 5), "9:05 AM");
        assert_eq!(clock(0, 30), "12:30 AM");
    });
}

#[test]
fn ac08_tray_tooltip_shows_free_space_in_the_language_format() {
    use aioson_os_monitor_lib::monitor::DiskStatus;
    use aioson_os_monitor_lib::monitor::crossing::DiskState;
    use aioson_os_monitor_lib::monitor::tray::tooltip;
    let status = DiskStatus {
        drive: "C:".into(),
        free_bytes: (3.9 * GB) as u64,
        total_bytes: (476.0 * GB) as u64,
        state: DiskState::Critical,
        read_at_ms: 0,
        warning_gb: 15.0,
        critical_gb: 5.0,
        interval_secs: 60,
    };
    assert_eq!(tooltip(&Ok(status.clone())), "Aioson OS Monitor · C: 3,9 GB livres · crítico");
    with_language("en", || {
        assert_eq!(tooltip(&Ok(status)), "Aioson OS Monitor · C: 3.9 GB free · critical");
    });
}

#[test]
fn ac08_disk_notification_shows_gb_in_the_language_format() {
    use aioson_os_monitor_lib::monitor::notify::{ListState, critical_message};
    let ready = ListState::Ready { count: 9, bytes: (24.6 * GB) as u64 };
    let (title, body) = critical_message((3.9 * GB) as u64, 4.5, ready, false);
    assert_eq!(title, "C: abaixo de 4,5 GB");
    assert!(body.starts_with("3,9 GB livres. A lista de limpeza está pronta: 24,6 GB em 9 itens."), "{body}");
    with_language("en", || {
        let (title, body) = critical_message((3.9 * GB) as u64, 4.5, ready, false);
        assert_eq!(title, "C: below 4.5 GB");
        assert!(body.starts_with("3.9 GB free. The cleanup list is ready: 24.6 GB in 9 items."), "{body}");
    });
}

#[test]
fn ac08_backend_sizes_and_settings_errors_follow_the_language_format() {
    use aioson_os_monitor_lib::quarantine::size_text;
    use aioson_os_monitor_lib::settings::validate::critical_error;
    assert_eq!(size_text((1.2 * GB) as u64), "1,2 GB");
    assert_eq!(size_text(512 * 1024 * 1024), "512 MB");
    assert_eq!(critical_error(12.5, 12.5).as_deref(), Some("O crítico (12,5 GB) precisa ser menor que o aviso (12,5 GB)."));
    with_language("en", || {
        assert_eq!(size_text((1.2 * GB) as u64), "1.2 GB");
        assert_eq!(size_text(512 * 1024 * 1024), "512 MB");
        assert_eq!(critical_error(12.5, 12.5).as_deref(), Some("Critical (12.5 GB) must be lower than the warning (12.5 GB)."));
        assert_eq!(critical_error(0.2, 15.0).as_deref(), Some("Critical must be at least 0.5 GB."));
    });
}
