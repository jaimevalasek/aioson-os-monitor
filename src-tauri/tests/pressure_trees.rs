//! AC-PG-05 a AC-PG-09: árvores de trabalho do Play sobre uma tabela de processos falsa, sessão de
//! origem, órfão, esquecido e duplicado pelas Definições, "Fora do Play" e segredos fora da tela.
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use aioson_os_monitor_lib::pressure::processes::{ProcessInfo, ProcessTable};
use aioson_os_monitor_lib::pressure::redact::{redact_command, redact_text};
use aioson_os_monitor_lib::pressure::trees::{
    Environment, ProjectRef, StaleKind, TreeContext, TreeKind, TreeMemory, TreesView, WorkTree, build, command_label,
};

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;
const MIN_MS: u64 = 60_000;
/// Horário de criação do Play (s) e o relógio da primeira leitura (ms), dez minutos depois.
const PLAY_START: u64 = 1_700_000_000;
const T0: u64 = (PLAY_START + 600) * 1000;

/// Projetos em `C:\dev\<nome>`; o preview declarado por projeto.
#[derive(Default)]
struct FakeEnv {
    previews: HashMap<String, u16>,
}

impl Environment for FakeEnv {
    fn project_of(&mut self, dir: &Path) -> ProjectRef {
        let text = dir.to_string_lossy().to_string();
        let parts: Vec<&str> = text.split('\\').collect();
        let (root, name) = if parts.len() >= 3 && parts[1].eq_ignore_ascii_case("dev") {
            (parts[..3].join("\\"), parts[2].to_string())
        } else {
            (text.clone(), parts.last().copied().unwrap_or("").to_string())
        };
        ProjectRef { root: PathBuf::from(root), name }
    }

    fn preview_port(&mut self, project_root: &Path) -> Option<u16> {
        self.previews.get(&project_root.to_string_lossy().to_string()).copied()
    }
}

fn proc(pid: u32, parent: u32, name: &str, started_after_play_s: u64, cmd: &[&str], cwd: &str, memory: u64) -> ProcessInfo {
    ProcessInfo {
        pid,
        parent_pid: Some(parent),
        started_at_s: PLAY_START + started_after_play_s,
        name: name.to_string(),
        exe: Some(PathBuf::from(format!(r"C:\tools\{name}"))),
        cmd: cmd.iter().map(|s| s.to_string()).collect(),
        cwd: if cwd.is_empty() { None } else { Some(PathBuf::from(cwd)) },
        memory_bytes: memory,
        cpu_pct: 0.0,
        disk_bytes: 0,
    }
}

fn busy(mut p: ProcessInfo) -> ProcessInfo {
    p.cpu_pct = 5.0;
    p
}

fn play_root() -> ProcessInfo {
    let mut root = proc(100, 4, "aioson-play.exe", 0, &[r"C:\Program Files\AIOSON Play\aioson-play.exe"], "", 300 * MB);
    root.exe = Some(PathBuf::from(r"C:\Program Files\AIOSON Play\aioson-play.exe"));
    root
}

/// Uma máquina com o Play, uma sessão do Claude compilando, um vite num terminal, um banco e
/// processos de fora.
fn machine() -> Vec<ProcessInfo> {
    vec![
        play_root(),
        proc(101, 100, "msedgewebview2.exe", 1, &["msedgewebview2.exe"], "", 500 * MB),
        // Sessão do agente: `node aioson.js live:start` → `claude.exe` → `bash` → `cargo build`.
        proc(110, 100, "node.exe", 60, &["node.exe", r"C:\aioson\bin\aioson.js", "live:start", r"C:\dev\aioson-play", "--tool=claude"], r"C:\dev\aioson-play", 50 * MB),
        proc(111, 110, "claude.exe", 61, &["claude.exe", "--dangerously-skip-permissions"], r"C:\dev\aioson-play", 300 * MB),
        proc(112, 111, "bash.exe", 120, &["bash.exe"], r"C:\dev\aioson-play", 10 * MB),
        busy(proc(113, 112, "cargo.exe", 130, &["cargo", "build", "--release"], r"C:\dev\aioson-play\src-tauri", 100 * MB)),
        busy(proc(114, 113, "rustc.exe", 131, &["rustc"], r"C:\dev\aioson-play\src-tauri", 2 * GB)),
        busy(proc(115, 113, "rustc.exe", 132, &["rustc"], r"C:\dev\aioson-play\src-tauri", 2 * GB)),
        busy(proc(116, 113, "rustc.exe", 133, &["rustc"], r"C:\dev\aioson-play\src-tauri", GB)),
        // Banco que o Play abriu.
        proc(120, 100, "postgres.exe", 5, &["postgres.exe", "-D", r"D:\pg"], r"D:\pg", 30 * MB)
            .with_exe(r"D:\dbs\aioson-postgresql\bin\postgres.exe"),
        proc(121, 120, "postgres.exe", 6, &["postgres.exe"], r"D:\pg", 10 * MB),
        // Terminal do Play com um vite.
        proc(130, 100, "cmd.exe", 200, &["cmd.exe"], r"C:\dev\aioson-play-online", 5 * MB),
        proc(131, 130, "node.exe", 210, &["node", r"node_modules\vite\bin\vite.js", "--port", "5173"], r"C:\dev\aioson-play-online\apps\web", 400 * MB),
        // Pai com PID reaproveitado: criado antes do Play, não é filho dele.
        proc(140, 100, "node.exe", 0, &["node", "server.js"], r"C:\dev\velho", 70 * MB).with_start(PLAY_START - 50),
        // Fora do Play.
        proc(200, 4, "chrome.exe", 0, &["chrome.exe"], "", 700 * MB),
        proc(201, 200, "chrome.exe", 1, &["chrome.exe"], "", 600 * MB),
        proc(210, 4, "vmmemwsl", 0, &["vmmemWSL"], "", 6 * GB),
    ]
}

trait With {
    fn with_start(self, started_at_s: u64) -> Self;
    fn with_exe(self, exe: &str) -> Self;
}

impl With for ProcessInfo {
    fn with_start(mut self, started_at_s: u64) -> Self {
        self.started_at_s = started_at_s;
        self
    }

    fn with_exe(mut self, exe: &str) -> Self {
        self.exe = Some(PathBuf::from(exe));
        self
    }
}

fn table(processes: Vec<ProcessInfo>, ports: &[(u32, u16)]) -> ProcessTable {
    let mut map: HashMap<u32, Vec<u16>> = HashMap::new();
    for (pid, port) in ports {
        map.entry(*pid).or_default().push(*port);
    }
    ProcessTable { processes, ports: map }
}

fn roots() -> Vec<PathBuf> {
    vec![PathBuf::from(r"C:\dev")]
}

fn read(processes: Vec<ProcessInfo>, ports: &[(u32, u16)], now_ms: u64, env: &mut FakeEnv, memory: &mut TreeMemory) -> TreesView {
    let dev_roots = roots();
    let ctx = TreeContext {
        now_ms,
        play_root_pid: None,
        dev_roots: &dev_roots,
    };
    build(&table(processes, ports), &ctx, env, memory)
}

fn once(processes: Vec<ProcessInfo>) -> TreesView {
    read(processes, &[], T0, &mut FakeEnv::default(), &mut TreeMemory::default())
}

fn find<'a>(view: &'a TreesView, label: &str) -> &'a WorkTree {
    view.trees
        .iter()
        .find(|tree| tree.label == label)
        .unwrap_or_else(|| panic!("árvore {label} ausente em {:?}", view.trees.iter().map(|t| &t.label).collect::<Vec<_>>()))
}

#[test]
fn ac_pg_05_a_work_tree_reads_as_command_and_project_with_its_totals() {
    let view = once(machine());
    let build = find(&view, "cargo build");
    assert_eq!(build.kind, TreeKind::Work);
    assert_eq!(build.project, "aioson-play");
    assert_eq!(build.process_count, 4);
    assert_eq!(build.memory_bytes, 100 * MB + 5 * GB);
    assert_eq!(build.processes, vec!["rustc.exe ×3".to_string(), "cargo.exe".to_string()]);
    assert_eq!(build.age_secs, 600 - 130);
    assert!((build.cpu_pct - 20.0).abs() < 1e-9);
    assert!(build.is_build_or_test);
    assert!(build.is_heavy);
    assert_eq!(build.id, format!("113-{}", PLAY_START + 130));
}

#[test]
fn ac_pg_05_each_agent_cli_is_its_own_protected_tree() {
    let view = once(machine());
    let agent = find(&view, "claude");
    assert_eq!(agent.kind, TreeKind::Agent);
    assert_eq!(agent.guard.as_deref(), Some("CLI de agente"));
    // O wrapper `live:start` e o `claude.exe` são a mesma CLI; o shell e o trabalho ficam de fora.
    assert_eq!(agent.process_count, 2);
    assert_eq!(agent.project, "aioson-play");
}

#[test]
fn ac_pg_05_the_play_interface_and_databases_are_protected_trees() {
    let view = once(machine());
    let play = find(&view, "AIOSON Play");
    assert_eq!(play.kind, TreeKind::Play);
    assert_eq!(play.guard.as_deref(), Some("o próprio Play"));
    assert_eq!(play.process_count, 2);
    let db = find(&view, "postgres");
    assert_eq!(db.kind, TreeKind::Database);
    assert_eq!(db.guard.as_deref(), Some("banco"));
    assert_eq!(db.project, "aioson-postgresql");
    assert_eq!(db.processes, vec!["postgres.exe ×2".to_string()]);
}

#[test]
fn ac_pg_05_a_process_created_before_its_supposed_parent_is_not_in_the_play() {
    let view = once(machine());
    assert!(view.trees.iter().all(|tree| tree.root_pid != 140 && !tree.label.contains("server")));
    assert!(view.outside.iter().any(|group| group.name == "node.exe" && group.memory_bytes == 70 * MB));
}

#[test]
fn ac_pg_05_work_trees_come_first_heaviest_first() {
    let view = once(machine());
    let kinds: Vec<TreeKind> = view.trees.iter().map(|t| t.kind).collect();
    assert_eq!(kinds, vec![TreeKind::Work, TreeKind::Work, TreeKind::Agent, TreeKind::Database, TreeKind::Play]);
    assert_eq!(view.trees[0].label, "cargo build");
    assert!(view.play_open);
}

#[test]
fn ac_pg_06_the_detail_shows_the_session_of_origin() {
    let view = once(machine());
    assert_eq!(find(&view, "cargo build").origin.as_deref(), Some("claude · sessão do aioson-play"));
    assert_eq!(find(&view, "vite").origin.as_deref(), Some("terminal do Play"));
}

#[test]
fn ac_pg_05_labels_read_like_what_the_owner_typed() {
    let p = |cmd: &[&str]| ProcessInfo {
        name: "x.exe".into(),
        cmd: cmd.iter().map(|s| s.to_string()).collect(),
        ..ProcessInfo::default()
    };
    assert_eq!(command_label(&p(&["cargo", "build", "--release"])), "cargo build");
    assert_eq!(command_label(&p(&[r"C:\Program Files\nodejs\node.exe", r"C:\nodejs\node_modules\npm\bin\npm-cli.js", "run", "dev"])), "npm run dev");
    assert_eq!(command_label(&p(&["node", r"node_modules\vite\bin\vite.js", "--port", "5173"])), "vite");
    assert_eq!(command_label(&p(&["node", r"C:\nodejs\node_modules\npm\bin\npx-cli.js", "playwright", "test", "--workers=8"])), "playwright test");
    assert_eq!(command_label(&p(&["node", r"C:\p\node_modules\@playwright\test\cli.js", "test"])), "playwright test");
    assert_eq!(command_label(&p(&[r"C:\tmp\cargo.exe", "fake-build", "--token=abc"])), "cargo fake-build");
}

/// Um `npm run dev` num terminal do Play que depois é fechado.
fn with_dev_server(terminal_alive: bool, busy_server: bool) -> Vec<ProcessInfo> {
    let mut list = vec![play_root()];
    if terminal_alive {
        list.push(proc(300, 100, "cmd.exe", 10, &["cmd.exe"], r"C:\dev\site", 5 * MB));
    }
    let server = proc(301, 300, "node.exe", 20, &["node", r"C:\nodejs\node_modules\npm\bin\npm-cli.js", "run", "dev"], r"C:\dev\site", 500 * MB);
    list.push(if busy_server { busy(server) } else { server });
    list
}

#[test]
fn ac_pg_07_an_idle_play_process_whose_parent_died_is_an_orphan_after_30_minutes() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    read(with_dev_server(true, false), &[], T0, &mut env, &mut memory);
    // O terminal fecha; o servidor fica ocioso.
    let view = read(with_dev_server(false, false), &[], T0 + 2_000, &mut env, &mut memory);
    assert_eq!(find(&view, "npm run dev").stale, None, "ainda não ficou 30 min ocioso");
    assert_eq!(find(&view, "npm run dev").origin.as_deref(), Some("terminal do Play já fechado"));
    let view = read(with_dev_server(false, false), &[], T0 + 2_000 + 31 * MIN_MS, &mut env, &mut memory);
    let stale = find(&view, "npm run dev").stale.clone().expect("órfão");
    assert_eq!(stale.kind, StaleKind::Orphan);
    assert_eq!(stale.reason, "órfão: o processo pai morreu há 31 min");
}

#[test]
fn ac_pg_07_a_busy_orphan_candidate_is_not_marked() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    read(with_dev_server(true, true), &[], T0, &mut env, &mut memory);
    read(with_dev_server(false, true), &[], T0 + 2_000, &mut env, &mut memory);
    let view = read(with_dev_server(false, true), &[], T0 + 2_000 + 40 * MIN_MS, &mut env, &mut memory);
    assert_eq!(find(&view, "npm run dev").stale, None);
}

#[test]
fn ac_pg_07_a_dead_parent_process_never_seen_in_the_play_stays_outside() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    // O app abre com o terminal já fechado: nunca viu o servidor no Play.
    read(with_dev_server(false, false), &[], T0, &mut env, &mut memory);
    let view = read(with_dev_server(false, false), &[], T0 + 40 * MIN_MS, &mut env, &mut memory);
    assert!(view.trees.iter().all(|tree| tree.root_pid != 301));
    assert!(view.outside.iter().any(|group| group.name == "node.exe"));
}

fn with_vite(terminal_alive: bool) -> Vec<ProcessInfo> {
    let mut list = vec![play_root()];
    if terminal_alive {
        list.push(proc(400, 100, "cmd.exe", 10, &["cmd.exe"], r"C:\dev\aioson-play-online", 5 * MB));
    }
    list.push(busy(proc(401, 400, "node.exe", 20, &["node", r"node_modules\vite\bin\vite.js", "--port", "5173"], r"C:\dev\aioson-play-online\apps\web", 900 * MB)));
    list
}

#[test]
fn ac_pg_07_a_dev_server_with_an_open_port_and_no_play_terminal_for_46_minutes_is_forgotten() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    let ports = [(401, 5173)];
    read(with_vite(true), &ports, T0, &mut env, &mut memory);
    read(with_vite(false), &ports, T0 + 2_000, &mut env, &mut memory);
    let view = read(with_vite(false), &ports, T0 + 2_000 + 29 * MIN_MS, &mut env, &mut memory);
    assert_eq!(find(&view, "vite").stale, None);
    let view = read(with_vite(false), &ports, T0 + 2_000 + 46 * MIN_MS, &mut env, &mut memory);
    let stale = find(&view, "vite").stale.clone().expect("esquecido");
    assert_eq!(stale.kind, StaleKind::Forgotten);
    assert_eq!(stale.reason, "esquecido: porta 5173 aberta, sem terminal do Play há 46 min");
    assert_eq!(find(&view, "vite").ports, vec![5173]);
}

#[test]
fn ac_pg_07_the_preview_declared_in_preview_json_is_never_forgotten() {
    let mut env = FakeEnv::default();
    env.previews.insert(r"C:\dev\aioson-play-online".to_string(), 5173);
    let mut memory = TreeMemory::default();
    let ports = [(401, 5173)];
    read(with_vite(true), &ports, T0, &mut env, &mut memory);
    read(with_vite(false), &ports, T0 + 2_000, &mut env, &mut memory);
    let view = read(with_vite(false), &ports, T0 + 2_000 + 90 * MIN_MS, &mut env, &mut memory);
    assert_eq!(find(&view, "vite").stale, None);
}

fn copies(name: &str, cmd: &[&str]) -> Vec<ProcessInfo> {
    vec![
        play_root(),
        proc(500, 100, "cmd.exe", 10, &["cmd.exe"], r"C:\dev\api", 5 * MB),
        proc(501, 500, name, 20, cmd, r"C:\dev\api", 200 * MB),
        proc(510, 100, "cmd.exe", 30, &["cmd.exe"], r"C:\dev\api", 5 * MB),
        proc(511, 510, name, 40, cmd, r"C:\dev\api", 200 * MB),
    ]
}

#[test]
fn ac_pg_07_the_oldest_idle_copy_of_a_duplicate_is_marked() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    let processes = copies("node.exe", &["node", "server.js"]);
    read(processes.clone(), &[], T0, &mut env, &mut memory);
    let view = read(processes, &[], T0 + 31 * MIN_MS, &mut env, &mut memory);
    let marked: Vec<&WorkTree> = view.trees.iter().filter(|t| t.stale.is_some()).collect();
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0].root_pid, 501);
    let stale = marked[0].stale.clone().unwrap();
    assert_eq!(stale.kind, StaleKind::Duplicate);
    assert_eq!(stale.reason, "duplicado: o mesmo comando roda 2 vezes nesta pasta");
}

#[test]
fn ac_pg_07_two_cargo_builds_on_the_same_target_are_not_duplicates() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    let processes = copies("cargo.exe", &["cargo", "build"]);
    read(processes.clone(), &[], T0, &mut env, &mut memory);
    let view = read(processes, &[], T0 + 31 * MIN_MS, &mut env, &mut memory);
    assert!(view.trees.iter().all(|t| t.stale.is_none()));
}

#[test]
fn ac_pg_08_outside_the_play_lists_name_and_memory_only() {
    let view = once(machine());
    let chrome = view.outside.iter().find(|g| g.name == "chrome.exe").expect("chrome");
    assert_eq!((chrome.memory_bytes, chrome.count), (1300 * MB, 2));
    assert_eq!(view.outside[0].name, "vmmemwsl");
    assert!(view.outside.len() <= 6);
}

#[test]
fn ac_pg_08_without_the_play_there_are_no_trees() {
    let view = once(vec![proc(200, 4, "chrome.exe", 0, &["chrome.exe"], "", 700 * MB)]);
    assert!(!view.play_open);
    assert!(view.trees.is_empty());
}

#[test]
fn ac_pg_05_a_forced_play_root_ignores_other_play_instances() {
    let mut list = machine();
    let mut fake = proc(900, 4, "aioson-play.exe", 0, &["aioson-play.exe"], "", 50 * MB);
    fake.exe = Some(PathBuf::from(r"C:\Temp\fake\aioson-play.exe"));
    list.push(fake);
    list.push(proc(901, 900, "cmd.exe", 1, &["cmd.exe"], r"C:\dev\fake", MB));
    list.push(proc(902, 901, "cargo.exe", 2, &["cargo", "fake-build"], r"C:\dev\fake", 10 * MB));
    let dev_roots = roots();
    let ctx = TreeContext {
        now_ms: T0,
        play_root_pid: Some(900),
        dev_roots: &dev_roots,
    };
    let view = build(&table(list, &[]), &ctx, &mut FakeEnv::default(), &mut TreeMemory::default());
    let labels: Vec<&str> = view.trees.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(labels, vec!["cargo fake-build", "AIOSON Play"]);
}

#[test]
fn ac_pg_09_secrets_never_reach_the_screen() {
    let cmd: Vec<String> = [
        "node",
        "server.js",
        "--password=hunter2",
        "--token",
        "abc123def",
        "GITHUB_TOKEN=ghp_0123456789abcdefghij",
        "OPENAI_API_KEY=sk-live-0123456789abcdef",
        "AWS_SECRET=xyz",
        "DATABASE_URL=postgres://app:s3cr3t@localhost:54329/app",
        "sk-ant-api03-abcdefghijklmnopqrstuvwxyz",
        "--port",
        "5173",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let shown = redact_command(&cmd);
    for secret in ["hunter2", "abc123def", "ghp_0123456789abcdefghij", "sk-live-0123456789abcdef", "xyz", "s3cr3t", "sk-ant-api03"] {
        assert!(!shown.contains(secret), "{secret} vazou em {shown}");
    }
    assert_eq!(
        shown,
        "node server.js --password=••• --token ••• GITHUB_TOKEN=••• OPENAI_API_KEY=••• AWS_SECRET=••• \
         DATABASE_URL=postgres://app:•••@localhost:54329/app ••• --port 5173"
    );
}

#[test]
fn ac_pg_09_text_keeps_what_is_not_a_secret() {
    assert_eq!(redact_text("cargo build --release --manifest-path C:\\dev\\x\\Cargo.toml"), "cargo build --release --manifest-path C:\\dev\\x\\Cargo.toml");
    assert_eq!(redact_text("git clone https://user:pw@github.com/o/r.git"), "git clone https://user:•••@github.com/o/r.git");
    assert_eq!(redact_text("curl https://example.com/a:b@c"), "curl https://example.com/a:b@c");
}

#[test]
fn ac_pg_09_the_tree_command_is_redacted() {
    let mut list = vec![play_root()];
    list.push(proc(600, 100, "cmd.exe", 1, &["cmd.exe"], r"C:\dev\app", MB));
    list.push(proc(601, 600, "node.exe", 2, &["node", "next", "dev", "--api-key=abcdef123"], r"C:\dev\app", 10 * MB));
    let view = once(list);
    let tree = find(&view, "next dev");
    assert_eq!(tree.command, "node next dev --api-key=•••");
}

#[test]
fn growth_is_megabytes_per_minute_over_the_last_minute() {
    let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
    let grow = |extra: u64| {
        let mut list = machine();
        for p in list.iter_mut().filter(|p| p.pid == 114) {
            p.memory_bytes = 2 * GB + extra;
        }
        list
    };
    read(grow(0), &[], T0, &mut env, &mut memory);
    let view = read(grow(120 * MB), &[], T0 + 30_000, &mut env, &mut memory);
    assert!((find(&view, "cargo build").growth_mb_per_min - 240.0).abs() < 0.5);
    let view = read(grow(120 * MB), &[], T0 + 60_000, &mut env, &mut memory);
    assert!((find(&view, "cargo build").growth_mb_per_min - 120.0).abs() < 0.5);
}

// ---------- app-i18n: motivos, origem e proteção no idioma em uso (AC-app-i18n-06) ----------

#[test]
fn ac_app_i18n_06_in_english_origins_and_guards_read_in_english() {
    aioson_os_monitor_lib::i18n::with_language("en", || {
        let view = once(machine());
        assert_eq!(find(&view, "cargo build").origin.as_deref(), Some("claude · aioson-play session"));
        assert_eq!(find(&view, "vite").origin.as_deref(), Some("Play terminal"));
        assert_eq!(find(&view, "claude").guard.as_deref(), Some("agent CLI"));
        assert_eq!(find(&view, "AIOSON Play").guard.as_deref(), Some("Play itself"));
        assert_eq!(find(&view, "AIOSON Play").project, "Play interface");
        assert_eq!(find(&view, "postgres").guard.as_deref(), Some("database"));
    });
}

#[test]
fn ac_app_i18n_06_in_english_orphan_forgotten_and_duplicate_reasons_read_in_english() {
    aioson_os_monitor_lib::i18n::with_language("en", || {
        let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
        read(with_dev_server(true, false), &[], T0, &mut env, &mut memory);
        let view = read(with_dev_server(false, false), &[], T0 + 2_000, &mut env, &mut memory);
        assert_eq!(find(&view, "npm run dev").origin.as_deref(), Some("Play terminal already closed"));
        let view = read(with_dev_server(false, false), &[], T0 + 2_000 + 31 * MIN_MS, &mut env, &mut memory);
        let stale = find(&view, "npm run dev").stale.clone().expect("orphan");
        assert_eq!((stale.kind, stale.reason.as_str()), (StaleKind::Orphan, "orphan: the parent process died 31 min ago"));

        let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
        let ports = [(401, 5173)];
        read(with_vite(true), &ports, T0, &mut env, &mut memory);
        read(with_vite(false), &ports, T0 + 2_000, &mut env, &mut memory);
        let view = read(with_vite(false), &ports, T0 + 2_000 + 46 * MIN_MS, &mut env, &mut memory);
        let stale = find(&view, "vite").stale.clone().expect("forgotten");
        assert_eq!(stale.reason, "forgotten: port 5173 open, no Play terminal for 46 min");

        let (mut env, mut memory) = (FakeEnv::default(), TreeMemory::default());
        let processes = copies("node.exe", &["node", "server.js"]);
        read(processes.clone(), &[], T0, &mut env, &mut memory);
        let view = read(processes, &[], T0 + 31 * MIN_MS, &mut env, &mut memory);
        let stale = view.trees.iter().find_map(|t| t.stale.clone()).expect("duplicate");
        assert_eq!(stale.reason, "duplicate: the same command runs 2 times in this folder");
    });
}
