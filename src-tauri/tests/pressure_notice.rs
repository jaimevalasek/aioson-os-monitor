//! Aviso às sessões dos agentes (AC-PG-26 a AC-PG-28; RULE-09, RULE-12): instalar e remover o hook
//! preservando o arquivo da CLI, o texto do aviso, a entrega só à sessão de origem e uma vez, os
//! estados aguardando, entregue e não entregue, e o hook sem o app.
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::pressure::control::ProcessKey;
use aioson_os_monitor_lib::pressure::hook_install::{self, AgentCli, BACKUP_SUFFIX, HookState, MARKER};
use aioson_os_monitor_lib::pressure::notice::{
    self, NOTICE_TTL_MS, NoticeAction, NoticeCause, NoticeState, NotDeliveredReason, SessionNotice,
};
use aioson_os_monitor_lib::pressure::trees::{OriginKind, TreeKind, WorkTree};
use serde_json::Value;

const GB: u64 = 1 << 30;
const T0: u64 = 1_700_000_000_000;
static NEXT: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("aioson-os-monitor-notice-{name}-{}-{}-{nanos}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

const EXE: &str = r"C:\Users\dono\AppData\Local\Aioson OS Monitor\aioson-os-monitor.exe";
const DATA: &str = r"C:\Users\dono\AppData\Roaming\com.cleandev.app";

/// O `settings.json` de um dono com hooks e chaves de outras ferramentas.
const CLAUDE_SETTINGS: &str = r#"{
  "permissions": { "allow": ["Bash(npm run test)"] },
  "model": "opus",
  "hooks": {
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [ { "type": "command", "command": "aioson hooks:emit \"$PWD\" 2>/dev/null || true" } ] }
    ],
    "Stop": [ { "hooks": [ { "type": "command", "command": "aioson hooks:emit --then=agent:done" } ] } ]
  },
  "enabledPlugins": { "x@y": true }
}"#;

fn json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn ours(groups: &Value) -> Vec<&Value> {
    groups
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["hooks"].as_array().unwrap().iter())
        .filter(|h| h["command"].as_str().unwrap_or_default().contains(MARKER))
        .collect()
}

fn backup(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}{BACKUP_SUFFIX}", file.display()))
}

// ---------- AC-PG-26: instalar e remover ----------

#[test]
fn ac_pg_26_install_merges_into_the_claude_settings_keeping_every_other_key_and_a_backup() {
    let dir = temp_dir("claude-install");
    let file = dir.join(".claude").join("settings.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, CLAUDE_SETTINGS).unwrap();
    let config = dir.join("config.toml");
    assert_eq!(hook_install::status_of(AgentCli::Claude, &file, &config).state, HookState::NotInstalled);

    hook_install::install_into(AgentCli::Claude, &file, Path::new(EXE), Path::new(DATA)).unwrap();
    let after = json(&file);
    let before: Value = serde_json::from_str(CLAUDE_SETTINGS).unwrap();
    assert_eq!(after["permissions"], before["permissions"]);
    assert_eq!(after["model"], "opus");
    assert_eq!(after["enabledPlugins"], before["enabledPlugins"]);
    assert_eq!(after["hooks"]["Stop"], before["hooks"]["Stop"], "other events are untouched");
    // O hook do AIOSON continua antes do nosso, no mesmo evento.
    let post = after["hooks"]["PostToolUse"].as_array().unwrap();
    assert_eq!(post[0], before["hooks"]["PostToolUse"][0]);
    for event in ["PostToolUse", "PostToolUseFailure", "UserPromptSubmit"] {
        let found = ours(&after["hooks"][event]);
        assert_eq!(found.len(), 1, "{event}");
        let command = found[0]["command"].as_str().unwrap();
        assert_eq!(command, hook_install::bash_command(Path::new(EXE), Path::new(DATA)));
        assert!(command.starts_with("'C:/Users/dono/AppData/Local/Aioson OS Monitor/aioson-os-monitor.exe' --session-notice --data-dir '"));
        assert!(command.ends_with(" 2>/dev/null || true"));
    }
    assert_eq!(fs::read_to_string(backup(&file)).unwrap(), CLAUDE_SETTINGS, "the copy is the file before the change");
    assert_eq!(hook_install::status_of(AgentCli::Claude, &file, &config).state, HookState::Installed);

    // Instalar de novo não duplica.
    hook_install::install_into(AgentCli::Claude, &file, Path::new(EXE), Path::new(DATA)).unwrap();
    assert_eq!(ours(&json(&file)["hooks"]["PostToolUse"]).len(), 1);
}

#[test]
fn ac_pg_26_remove_takes_out_only_the_aioson_os_monitor_entries() {
    let dir = temp_dir("claude-remove");
    let file = dir.join("settings.json");
    fs::write(&file, CLAUDE_SETTINGS).unwrap();
    hook_install::install_into(AgentCli::Claude, &file, Path::new(EXE), Path::new(DATA)).unwrap();
    hook_install::remove_from(&file).unwrap();
    let after = json(&file);
    let before: Value = serde_json::from_str(CLAUDE_SETTINGS).unwrap();
    assert_eq!(after, before, "the file is back to the owner's content");
    assert_eq!(hook_install::status_of(AgentCli::Claude, &file, &dir.join("c.toml")).state, HookState::NotInstalled);
}

#[test]
fn ac_pg_26_an_unreadable_file_changes_nothing_and_shows_the_reason() {
    let dir = temp_dir("unreadable");
    let file = dir.join("settings.json");
    let broken = "{ \"hooks\": { \"PostToolUse\": [ ";
    fs::write(&file, broken).unwrap();
    let status = hook_install::status_of(AgentCli::Claude, &file, &dir.join("c.toml"));
    assert_eq!(status.state, HookState::Unreadable);
    assert!(status.reason.unwrap().contains("não é JSON válido"));
    let err = hook_install::install_into(AgentCli::Claude, &file, Path::new(EXE), Path::new(DATA)).unwrap_err();
    assert!(err.contains("Nada mudou."), "{err}");
    assert_eq!(fs::read_to_string(&file).unwrap(), broken);
    assert!(!backup(&file).exists());
    // "hooks" que não é objeto também não muda nada.
    fs::write(&file, r#"{"hooks": []}"#).unwrap();
    assert!(hook_install::install_into(AgentCli::Claude, &file, Path::new(EXE), Path::new(DATA)).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), r#"{"hooks": []}"#);
}

#[test]
fn ac_pg_26_codex_gets_post_tool_use_and_user_prompt_submit_with_a_windows_command_and_asks_for_trust() {
    let dir = temp_dir("codex");
    let file = dir.join("hooks.json");
    let config = dir.join("config.toml");
    hook_install::install_into(AgentCli::Codex, &file, Path::new(EXE), Path::new(DATA)).unwrap();
    let after = json(&file);
    assert!(after["hooks"].get("PostToolUseFailure").is_none(), "Codex has no failure event");
    for event in ["PostToolUse", "UserPromptSubmit"] {
        let hook = ours(&after["hooks"][event])[0];
        assert_eq!(
            hook["commandWindows"],
            format!("cmd /d /c if exist \"{EXE}\" \"{EXE}\" --session-notice --data-dir \"{DATA}\"")
        );
    }
    assert_eq!(hook_install::status_of(AgentCli::Codex, &file, &config).state, HookState::NeedsTrust, "\"confie em /hooks\"");
    let key = file.to_string_lossy().replace('/', "\\");
    fs::write(
        &config,
        format!("[hooks.state.'{key}:post_tool_use:0:0']\ntrusted_hash = \"sha256:1\"\n[hooks.state.'{key}:user_prompt_submit:0:0']\ntrusted_hash = \"sha256:2\"\n"),
    )
    .unwrap();
    assert_eq!(hook_install::status_of(AgentCli::Codex, &file, &config).state, HookState::Installed);
}

#[test]
fn ac_pg_26_without_the_app_the_installed_windows_command_exits_0_silently_in_under_1_s() {
    let dir = temp_dir("no-app");
    let missing = dir.join("Aioson OS Monitor").join("aioson-os-monitor.exe");
    let command = hook_install::windows_command(&missing, &dir.join("data"));
    let started = Instant::now();
    let out = Command::new("cmd").args(["/d", "/c", &command]).output().unwrap();
    assert!(started.elapsed().as_millis() < 1_000);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{:?}", out);
}

#[test]
fn ac_pg_26_without_the_app_the_installed_bash_command_exits_0_silently() {
    let bash = Path::new(r"C:\Program Files\Git\bin\bash.exe");
    if !bash.exists() {
        eprintln!("Git Bash ausente: o teste do comando do Claude Code fica para o e2e");
        return;
    }
    let dir = temp_dir("no-app-bash");
    let command = hook_install::bash_command(&dir.join("Aioson OS Monitor").join("aioson-os-monitor.exe"), &dir);
    let out = Command::new(bash).args(["-c", &command]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout.is_empty() && out.stderr.is_empty(), "{:?}", out);
}

#[test]
fn ac_pg_26_the_hook_mode_without_data_exits_0_and_other_arguments_are_not_hook_mode() {
    let dir = temp_dir("hook-mode");
    let args = |list: &[&str]| list.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
    assert_eq!(notice::run_if_requested(args(&["aioson-os-monitor.exe"])), None);
    assert_eq!(notice::run_if_requested(args(&["aioson-os-monitor.exe", "--elevated", "x"])), None);
    let started = Instant::now();
    let missing = dir.join("nothing-here");
    assert_eq!(notice::run_if_requested(args(&["aioson-os-monitor.exe", "--session-notice", "--data-dir", &missing.to_string_lossy()])), Some(0));
    assert_eq!(notice::run_if_requested(args(&["aioson-os-monitor.exe", "--session-notice", "--data-dir", &dir.to_string_lossy()])), Some(0));
    assert_eq!(notice::run_if_requested(args(&["aioson-os-monitor.exe", "--session-notice"])), Some(0));
    assert!(started.elapsed().as_millis() < 1_000);
}

// ---------- AC-PG-27: texto e entrega à sessão de origem ----------

fn tree(label: &str, project: &str, agent: Option<ProcessKey>) -> WorkTree {
    WorkTree {
        id: "200-1700000200".to_string(),
        root_pid: 200,
        root_started_at_s: 1_700_000_200,
        kind: TreeKind::Work,
        label: label.to_string(),
        project: project.to_string(),
        command: format!("{label} --token=•••"),
        cwd: format!(r"C:\dev\{project}"),
        processes: Vec::new(),
        process_count: 3,
        memory_bytes: 3 * GB,
        cpu_pct: 20.0,
        age_secs: 300,
        growth_mb_per_min: 210.0,
        ports: Vec::new(),
        origin: Some(format!("claude · sessão do {project}")),
        origin_kind: Some(OriginKind::Agent),
        guard: None,
        stale: None,
        is_build_or_test: true,
        is_heavy: true,
        brake: None,
        never_touch: None,
        paused_until_ms: None,
        origin_agent: agent,
        origin_cli: agent.map(|_| "claude".to_string()),
        members: Vec::new(),
    }
}

const AGENT: ProcessKey = ProcessKey { pid: 4242, started_at_s: 1_700_000_100 };
const OTHER_AGENT: ProcessKey = ProcessKey { pid: 4343, started_at_s: 1_700_000_150 };

#[test]
fn ac_pg_27_the_notice_says_what_happened_the_metric_the_threshold_and_the_suggestion_in_pt_br() {
    let other = {
        let mut t = tree("cargo build", "aioson-play", None);
        t.id = "100-1".to_string();
        t
    };
    let text = notice::compose(
        &tree("playwright test", "aioson-os-monitor", Some(AGENT)),
        &NoticeCause::MemoryEmergency { memory_pct: 96.2, emergency_pct: 95.0 },
        "14:32",
        Some(&other),
    );
    assert_eq!(
        text,
        "Aioson OS Monitor: encerrei `playwright test` em aioson-os-monitor às 14:32. A memória da máquina ficou em 96% por 10 s (emergência a partir de 95%). Repita com --workers=2 ou depois que o cargo build em aioson-play terminar."
    );
    let paused = notice::compose(
        &tree("cargo build", "aioson-play", Some(AGENT)),
        &NoticeCause::Paused { memory_pct: Some(91.0), critical_pct: 90.0, max_mins: 5 },
        "09:05",
        None,
    );
    assert!(paused.starts_with("Aioson OS Monitor: pausei `cargo build` em aioson-play às 09:05 por no máximo 5 min"));
    assert!(paused.contains("memória da máquina está em 91% (crítico a partir de 90%)"));
    // RULE-09: o texto usa o rótulo, nunca a linha de comando.
    assert!(!text.contains("--token"));
}

#[test]
fn ac_pg_27_work_that_no_agent_started_gets_no_notice() {
    let cause = NoticeCause::Owner { memory_pct: Some(90.0) };
    assert!(notice::for_tree(&tree("vite", "site", None), NoticeAction::Killed, &cause, T0, None).is_none());
    let made = notice::for_tree(&tree("vite", "site", Some(AGENT)), NoticeAction::Killed, &cause, T0, None).unwrap();
    assert_eq!(made.agent, AGENT);
    assert_eq!(made.cli, "claude");
}

fn queued(dir: &Path, created_at_ms: u64, agent: ProcessKey) -> SessionNotice {
    let cause = NoticeCause::MemoryEmergency { memory_pct: 96.0, emergency_pct: 95.0 };
    let made = notice::for_tree(&tree("playwright test", "aioson-os-monitor", Some(agent)), NoticeAction::Killed, &cause, created_at_ms, None).unwrap();
    notice::push(dir, made.clone()).unwrap();
    made
}

#[test]
fn ac_pg_27_rule_12_only_a_hook_under_the_origin_cli_gets_the_notice_and_only_once() {
    let dir = temp_dir("deliver");
    let made = queued(&dir, T0, AGENT);
    // Outra sessão do mesmo projeto: outra CLI na cadeia.
    let other: HashSet<ProcessKey> = [OTHER_AGENT, ProcessKey { pid: 1, started_at_s: 1 }].into();
    assert!(notice::deliver(&dir, &other, "PostToolUseFailure", T0 + 5_000).unwrap().is_empty());
    // A mesma PID com outro horário de criação não é a CLI de origem.
    let reused: HashSet<ProcessKey> = [ProcessKey { pid: AGENT.pid, started_at_s: AGENT.started_at_s + 60 }].into();
    assert!(notice::deliver(&dir, &reused, "PostToolUseFailure", T0 + 5_000).unwrap().is_empty());
    let origin: HashSet<ProcessKey> = [ProcessKey { pid: 77, started_at_s: 1_700_000_900 }, AGENT].into();
    let texts = notice::deliver(&dir, &origin, "PostToolUseFailure", T0 + 6_000).unwrap();
    assert_eq!(texts, vec![made.text.clone()]);
    assert!(notice::deliver(&dir, &origin, "PostToolUse", T0 + 7_000).unwrap().is_empty(), "never twice");
    let output: Value = serde_json::from_str(&notice::hook_output("PostToolUseFailure", &texts)).unwrap();
    assert_eq!(output["hookSpecificOutput"]["hookEventName"], "PostToolUseFailure");
    assert_eq!(output["hookSpecificOutput"]["additionalContext"], made.text);
}

#[test]
fn ac_pg_27_rule_12_concurrent_hooks_of_the_same_session_deliver_once() {
    let dir = temp_dir("concurrent");
    queued(&dir, T0, AGENT);
    let origin: HashSet<ProcessKey> = [AGENT].into();
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let dir = dir.clone();
            let origin = origin.clone();
            std::thread::spawn(move || notice::deliver(&dir, &origin, "PostToolUse", T0 + 1_000).unwrap().len())
        })
        .collect();
    let total: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();
    assert_eq!(total, 1);
}

#[test]
fn ac_pg_27_br_14_a_notice_older_than_30_min_is_never_delivered() {
    let dir = temp_dir("expired");
    queued(&dir, T0, AGENT);
    let origin: HashSet<ProcessKey> = [AGENT].into();
    assert!(notice::deliver(&dir, &origin, "UserPromptSubmit", T0 + NOTICE_TTL_MS + 1).unwrap().is_empty());
}

#[test]
fn ac_pg_27_the_hook_reads_its_own_process_chain() {
    let ancestors = notice::own_ancestors();
    let me = std::process::id();
    assert!(ancestors.iter().any(|key| key.pid == me), "the chain starts at the hook itself");
    assert!(ancestors.len() >= 2, "and goes up to its parents");
}

// ---------- AC-PG-28: estados ----------

#[test]
fn ac_pg_28_waiting_delivered_and_not_delivered_with_the_reason() {
    let dir = temp_dir("states");
    let delivered = queued(&dir, T0, AGENT);
    let origin: HashSet<ProcessKey> = [AGENT].into();
    notice::deliver(&dir, &origin, "PostToolUseFailure", T0 + 60_000).unwrap();
    let waiting = queued(&dir, T0 + 1_000, OTHER_AGENT);
    let installed = |_: &str| true;
    let views = notice::views(&dir, T0 + 120_000, &installed);
    let state = |id: &str| views.iter().find(|v| v.id == id).unwrap().clone();
    assert_eq!(state(&delivered.id).state, NoticeState::Delivered);
    assert_eq!(state(&delivered.id).delivered_at_ms, Some(T0 + 60_000));
    assert_eq!(state(&waiting.id).state, NoticeState::Waiting, "\"aguardando o próximo comando da sessão\"");
    // Sem o hook instalado para a CLI: "não entregue" na hora.
    let none = |_: &str| false;
    let views = notice::views(&dir, T0 + 120_000, &none);
    let w = views.iter().find(|v| v.id == waiting.id).unwrap();
    assert_eq!((w.state, w.reason), (NoticeState::NotDelivered, Some(NotDeliveredReason::NoHook)));
    // Depois de 30 min: "não entregue".
    let views = notice::views(&dir, T0 + 1_000 + NOTICE_TTL_MS + 1, &installed);
    let w = views.iter().find(|v| v.id == waiting.id).unwrap();
    assert_eq!((w.state, w.reason), (NoticeState::NotDelivered, Some(NotDeliveredReason::Expired)));
    assert_eq!(views[0].id, waiting.id, "newest first");
}

// ---------- AC-app-i18n-06: o aviso sai no idioma em uso quando é criado ----------

#[test]
fn ac_app_i18n_06_the_notice_is_written_in_english_when_english_is_active() {
    use aioson_os_monitor_lib::i18n;
    let other = {
        let mut t = tree("cargo build", "aioson-play", None);
        t.id = "100-1".to_string();
        t
    };
    let text = i18n::with_language("en", || {
        notice::compose(
            &tree("playwright test", "aioson-os-monitor", Some(AGENT)),
            &NoticeCause::MemoryEmergency { memory_pct: 96.2, emergency_pct: 95.0 },
            "2:32 PM",
            Some(&other),
        )
    });
    assert_eq!(
        text,
        "Aioson OS Monitor: ended `playwright test` in aioson-os-monitor at 2:32 PM. The machine's memory stayed at 96% for 10 s (emergency from 95%). Rerun with --workers=2 or after cargo build in aioson-play finishes."
    );
    let paused = i18n::with_language("en", || {
        notice::compose(
            &tree("cargo build", "aioson-play", Some(AGENT)),
            &NoticeCause::Paused { memory_pct: Some(91.0), critical_pct: 90.0, max_mins: 5 },
            "9:05 AM",
            None,
        )
    });
    assert_eq!(
        paused,
        "Aioson OS Monitor: paused `cargo build` in aioson-play at 9:05 AM for at most 5 min, because the machine's memory is at 91% (critical from 90%). The command resumes on its own when memory drops; do not run it again while it is stopped."
    );
    let owner = i18n::with_language("en", || {
        notice::compose(&tree("vitest", "site", Some(AGENT)), &NoticeCause::Owner { memory_pct: Some(88.0) }, "9:05 AM", None)
    });
    assert_eq!(
        owner,
        "Aioson OS Monitor: the PC owner ended `vitest` in site at 9:05 AM from Aioson OS Monitor's Health (machine memory at 88%). Rerun with --maxWorkers=2."
    );
}

#[test]
fn ac_app_i18n_06_a_notice_created_before_the_switch_keeps_its_language_when_delivered() {
    use aioson_os_monitor_lib::i18n;
    let dir = temp_dir("i18n");
    let cause = NoticeCause::Owner { memory_pct: None };
    let before = i18n::with_language("pt-BR", || {
        notice::for_tree(&tree("vite", "site", Some(AGENT)), NoticeAction::Killed, &cause, T0, None).unwrap()
    });
    notice::push(&dir, before.clone()).unwrap();
    let after = i18n::with_language("en", || {
        notice::for_tree(&tree("vite", "blog", Some(AGENT)), NoticeAction::Killed, &cause, T0 + 1_000, None).unwrap()
    });
    notice::push(&dir, after.clone()).unwrap();
    let origin: HashSet<ProcessKey> = [AGENT].into();
    let texts = i18n::with_language("en", || notice::deliver(&dir, &origin, "PostToolUse", T0 + 2_000).unwrap());
    assert_eq!(texts.len(), 2);
    assert!(texts[0].starts_with("Aioson OS Monitor: o dono do PC encerrou `vite` em site às "), "{}", texts[0]);
    assert!(texts[1].starts_with("Aioson OS Monitor: the PC owner ended `vite` in blog at "), "{}", texts[1]);
    assert!(texts[1].ends_with("from Aioson OS Monitor's Health. Rerun when memory drops."), "{}", texts[1]);
    let _ = fs::remove_dir_all(&dir);
}
