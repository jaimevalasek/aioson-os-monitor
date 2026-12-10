//! Aviso à sessão de origem (CAP-session-notice; AC-PG-27, AC-PG-28; RULE-09, RULE-12).
//!
//! Depois de encerrar ou pausar um trabalho que uma CLI de agente iniciou, o app grava um aviso em
//! `session-notices.jsonl` com a CLI de origem (PID e horário de criação). O hook de usuário que o
//! dono instalou (`hook_install`) roda `aioson-os-monitor.exe --session-notice --data-dir <pasta>` a cada
//! resultado de ferramenta e a cada prompt; o exe sobe a própria cadeia de processos e entrega, como
//! `additionalContext`, só os avisos cuja CLI de origem é ancestral dele: outra sessão do mesmo
//! projeto não recebe, e cada aviso sai uma vez. Sem entrega em 30 min, o aviso fica "não entregue".
//!
//! Spike de 2026-12-05 (`researchs/agent-session-notice-hooks-2026/summary.md`): numa sessão real
//! do Claude Code, um comando encerrado à força voltou como `PostToolUseFailure`, e o hook rodou sob
//! o mesmo `claude.exe` que era ancestral do comando.
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::alerts::pct;
use super::control::ProcessKey;
use super::trees::WorkTree;
use crate::i18n::{t, t_with};

pub const NOTICES_FILE: &str = "session-notices.jsonl";
/// Sem entrega em 30 min, o aviso fica "não entregue" (BR-14).
pub const NOTICE_TTL_MS: u64 = 30 * 60_000;
/// A Saúde mostra os avisos da última hora (inclusive os que expiraram).
pub const SHOWN_MS: u64 = 60 * 60_000;
/// Linhas com mais de um dia saem do arquivo quando o app grava.
const KEEP_MS: u64 = 24 * 60 * 60_000;
/// Eventos dos hooks que entregam o aviso (Claude Code e Codex).
pub const DELIVERY_EVENTS: &[&str] = &["PostToolUse", "PostToolUseFailure", "UserPromptSubmit"];
/// A cadeia de processos acima do hook (hook → shell → shell → CLI → ...).
const MAX_ANCESTORS: usize = 16;
/// Quanto o hook espera a entrada da CLI antes de seguir sem ela.
const STDIN_WAIT: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeAction {
    Killed,
    Paused,
}

/// Um aviso para a sessão de origem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionNotice {
    pub id: String,
    pub created_at_ms: u64,
    /// "claude" ou "codex".
    pub cli: String,
    /// A CLI de agente que iniciou o trabalho: só um hook que descende dela recebe (RULE-12).
    pub agent: ProcessKey,
    pub tree_id: String,
    pub tree: String,
    pub project: String,
    pub action: NoticeAction,
    /// O texto entregue, no idioma em uso quando o aviso foi criado, já sem segredos (RULE-09).
    pub text: String,
}

/// A entrega de um aviso por um hook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub id: String,
    pub at_ms: u64,
    pub event: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Line {
    Notice(SessionNotice),
    Delivered(Delivery),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeState {
    /// "aguardando o próximo comando da sessão".
    Waiting,
    /// "entregue a {CLI} às HH:MM".
    Delivered,
    /// "não entregue": sem o aviso instalado para a CLI, ou 30 min sem entrega.
    NotDelivered,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotDeliveredReason {
    NoHook,
    Expired,
}

/// Um aviso como a Saúde e o relatório o mostram.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeView {
    pub id: String,
    pub created_at_ms: u64,
    pub cli: String,
    pub tree_id: String,
    pub tree: String,
    pub project: String,
    pub action: NoticeAction,
    pub text: String,
    pub state: NoticeState,
    pub delivered_at_ms: Option<u64>,
    pub reason: Option<NotDeliveredReason>,
}

pub fn notices_path(data_dir: &Path) -> PathBuf {
    data_dir.join(NOTICES_FILE)
}

/// Abre o arquivo sem compartilhar: o app e os hooks de várias sessões nunca gravam ao mesmo tempo.
/// Ocupado, tenta de novo por até 1 s.
fn open_locked(path: &Path) -> io::Result<File> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        match options.open(path) {
            Ok(file) => return Ok(file),
            // ERROR_SHARING_VIOLATION: outro processo está com o arquivo.
            Err(err) if err.raw_os_error() == Some(32) && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Err(err) => return Err(err),
        }
    }
}

fn parse(text: &str) -> Vec<Line> {
    text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn read_lines(file: &mut File) -> io::Result<Vec<Line>> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_string(&mut text)?;
    Ok(parse(&text))
}

fn write_lines(file: &mut File, lines: &[Line]) -> io::Result<()> {
    let mut text = String::new();
    for line in lines {
        text.push_str(&serde_json::to_string(line).map_err(io::Error::other)?);
        text.push('\n');
    }
    file.seek(SeekFrom::Start(0))?;
    file.set_len(0)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

/// Lê o arquivo; com um hook gravando nele agora (acesso exclusivo), tenta de novo por até 1 s.
fn read_text(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match fs::read_to_string(path) {
            Ok(text) => return text,
            Err(err) if err.raw_os_error() == Some(32) && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return String::new(),
        }
    }
}

/// Os avisos e as entregas do arquivo.
pub fn read_all(data_dir: &Path) -> (Vec<SessionNotice>, HashMap<String, Delivery>) {
    split(parse(&read_text(&notices_path(data_dir))))
}

fn split(lines: Vec<Line>) -> (Vec<SessionNotice>, HashMap<String, Delivery>) {
    let mut notices = Vec::new();
    let mut deliveries = HashMap::new();
    for line in lines {
        match line {
            Line::Notice(notice) => notices.push(notice),
            Line::Delivered(delivery) => {
                deliveries.entry(delivery.id.clone()).or_insert(delivery);
            }
        }
    }
    (notices, deliveries)
}

/// Grava um aviso novo e tira do arquivo o que tem mais de um dia.
pub fn push(data_dir: &Path, notice: SessionNotice) -> io::Result<()> {
    fs::create_dir_all(data_dir)?;
    let mut file = open_locked(&notices_path(data_dir))?;
    let now = notice.created_at_ms;
    let (notices, deliveries) = split(read_lines(&mut file)?);
    let kept: HashSet<String> = notices.iter().filter(|n| now.saturating_sub(n.created_at_ms) <= KEEP_MS).map(|n| n.id.clone()).collect();
    let mut lines: Vec<Line> = notices.into_iter().filter(|n| kept.contains(&n.id)).map(Line::Notice).collect();
    lines.extend(deliveries.into_values().filter(|d| kept.contains(&d.id)).map(Line::Delivered));
    lines.push(Line::Notice(notice));
    write_lines(&mut file, &lines)
}

/// O estado de cada aviso da última hora, do mais novo ao mais antigo. `hook_installed` diz se a
/// CLI tem o aviso instalado.
pub fn views(data_dir: &Path, now_ms: u64, hook_installed: &dyn Fn(&str) -> bool) -> Vec<NoticeView> {
    views_since(data_dir, now_ms.saturating_sub(SHOWN_MS), now_ms, hook_installed)
}

/// O estado de cada aviso criado desde `from_ms` (o relatório da ausência), do mais novo ao mais
/// antigo.
pub fn views_since(data_dir: &Path, from_ms: u64, now_ms: u64, hook_installed: &dyn Fn(&str) -> bool) -> Vec<NoticeView> {
    let (notices, deliveries) = read_all(data_dir);
    let mut list: Vec<NoticeView> = notices
        .into_iter()
        .filter(|n| n.created_at_ms >= from_ms)
        .map(|n| {
            let delivery = deliveries.get(&n.id);
            let (state, reason) = match delivery {
                Some(_) => (NoticeState::Delivered, None),
                None if now_ms.saturating_sub(n.created_at_ms) > NOTICE_TTL_MS => (NoticeState::NotDelivered, Some(NotDeliveredReason::Expired)),
                None if !hook_installed(&n.cli) => (NoticeState::NotDelivered, Some(NotDeliveredReason::NoHook)),
                None => (NoticeState::Waiting, None),
            };
            NoticeView {
                id: n.id,
                created_at_ms: n.created_at_ms,
                cli: n.cli,
                tree_id: n.tree_id,
                tree: n.tree,
                project: n.project,
                action: n.action,
                text: n.text,
                state,
                delivered_at_ms: delivery.map(|d| d.at_ms),
                reason,
            }
        })
        .collect();
    list.sort_by_key(|view| std::cmp::Reverse(view.created_at_ms));
    list
}

// ---------- textos (AC-PG-27) ----------

/// Por que o trabalho foi encerrado ou pausado.
#[derive(Debug, Clone, PartialEq)]
pub enum NoticeCause {
    /// Emergência de memória (degrau 4).
    MemoryEmergency { memory_pct: f64, emergency_pct: f64 },
    /// Emergência de CPU: um processo descontrolado da árvore (`process`).
    CpuRunaway { process: String, cpu_pct: f64, emergency_pct: f64 },
    /// Degrau 3: órfão, esquecido ou duplicado (`reason`).
    Stale { reason: String, memory_pct: Option<f64> },
    /// "Encerrar" do dono na Saúde.
    Owner { memory_pct: Option<f64> },
    /// Degrau 2 ou "Pausar": até o teto da pausa.
    Paused { memory_pct: Option<f64>, critical_pct: f64, max_mins: u32 },
}

/// "Repita com --workers=2 ou depois que o cargo build em aioson-play terminar."
pub fn suggestion(label: &str, other: Option<&WorkTree>) -> String {
    let first = label.split_whitespace().next().unwrap_or_default();
    let base = t(match first {
        "playwright" | "npx" if label.contains("playwright") => "session_notice.suggest.playwright",
        "vitest" | "jest" => "session_notice.suggest.vitest",
        "cargo" => "session_notice.suggest.cargo",
        _ => "session_notice.suggest.later",
    });
    match other {
        Some(other) => t_with(
            "session_notice.suggest.after_other",
            &[("base", &base), ("tree", &other.label), ("project", &other.project)],
        ),
        None => t_with("session_notice.suggest.alone", &[("base", &base)]),
    }
}

/// O texto do aviso no idioma em uso na hora em que é criado: o que aconteceu, a métrica, o
/// limiar e a sugestão (AC-app-i18n-06).
pub fn compose(tree: &WorkTree, cause: &NoticeCause, clock: &str, other: Option<&WorkTree>) -> String {
    let what = t_with("session_notice.what", &[("tree", &tree.label), ("project", &tree.project)]);
    let memory = |value: &Option<f64>| {
        value.map(|m| format!(" {}", t_with("session_notice.machine_memory", &[("pct", &pct(m))]))).unwrap_or_default()
    };
    match cause {
        NoticeCause::MemoryEmergency { memory_pct, emergency_pct } => t_with(
            "session_notice.memory_emergency",
            &[
                ("what", &what),
                ("clock", &clock),
                ("memory", &pct(*memory_pct)),
                ("emergency", &pct(*emergency_pct)),
                ("suggestion", &suggestion(&tree.label, other)),
            ],
        ),
        NoticeCause::CpuRunaway { process, cpu_pct, emergency_pct } => t_with(
            "session_notice.cpu_runaway",
            &[("process", process), ("what", &what), ("clock", &clock), ("cpu", &pct(*cpu_pct)), ("emergency", &pct(*emergency_pct))],
        ),
        NoticeCause::Stale { reason, memory_pct } => t_with(
            "session_notice.stale",
            &[("what", &what), ("clock", &clock), ("memory", &memory(memory_pct)), ("reason", reason)],
        ),
        NoticeCause::Owner { memory_pct } => t_with(
            "session_notice.owner",
            &[("what", &what), ("clock", &clock), ("memory", &memory(memory_pct)), ("suggestion", &suggestion(&tree.label, other))],
        ),
        NoticeCause::Paused { memory_pct, critical_pct, max_mins } => {
            let until = match other {
                Some(other) => t_with("session_notice.until_other", &[("tree", &other.label), ("project", &other.project)]),
                None => t("session_notice.until_memory"),
            };
            let now = memory_pct
                .map(|m| t_with("session_notice.paused_now", &[("memory", &pct(m)), ("critical", &pct(*critical_pct))]))
                .unwrap_or_default();
            t_with(
                "session_notice.paused",
                &[("what", &what), ("clock", &clock), ("max_mins", max_mins), ("now", &now), ("until", &until)],
            )
        }
    }
}

/// O aviso para a sessão que iniciou a árvore, ou nada quando ela não veio de uma CLI de agente.
pub fn for_tree(tree: &WorkTree, action: NoticeAction, cause: &NoticeCause, now_ms: u64, other: Option<&WorkTree>) -> Option<SessionNotice> {
    let agent = tree.origin_agent?;
    let cli = tree.origin_cli.clone()?;
    Some(SessionNotice {
        id: format!("{now_ms}-{}", tree.id),
        created_at_ms: now_ms,
        cli,
        agent,
        tree_id: tree.id.clone(),
        tree: tree.label.clone(),
        project: tree.project.clone(),
        action,
        text: compose(tree, cause, &local_clock(), other),
    })
}

/// A hora local do Windows no formato do idioma em uso: `14:05` (pt-BR), `2:05 PM` (en).
#[cfg(windows)]
pub fn local_clock() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut time = SystemTime::default();
    // SAFETY: `time` é um SYSTEMTIME na pilha.
    unsafe { GetLocalTime(&mut time) };
    crate::i18n::clock(time.hour, time.minute)
}

#[cfg(not(windows))]
pub fn local_clock() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    crate::i18n::clock(((secs / 3600) % 24) as u16, ((secs / 60) % 60) as u16)
}

// ---------- o modo do hook: `aioson-os-monitor.exe --session-notice --data-dir <pasta>` ----------

/// A entrada que a CLI manda ao hook (os campos que importam).
#[derive(Debug, Default, Deserialize)]
struct HookInput {
    hook_event_name: Option<String>,
}

/// O que o hook devolve à CLI: o aviso como contexto do modelo.
pub fn hook_output(event: &str, texts: &[String]) -> String {
    serde_json::json!({
        "hookSpecificOutput": { "hookEventName": event, "additionalContext": texts.join("\n\n") }
    })
    .to_string()
}

/// Os avisos que este hook entrega: dentro dos 30 min, ainda não entregues e com a CLI de origem
/// entre os ancestrais (RULE-12). Grava a entrega no mesmo acesso exclusivo, para sair uma vez só.
pub fn deliver(data_dir: &Path, ancestors: &HashSet<ProcessKey>, event: &str, now_ms: u64) -> io::Result<Vec<String>> {
    let mut file = open_locked(&notices_path(data_dir))?;
    let mut lines = read_lines(&mut file)?;
    let (notices, deliveries) = split(lines.clone());
    let due: Vec<SessionNotice> = notices
        .into_iter()
        .filter(|n| !deliveries.contains_key(&n.id))
        .filter(|n| now_ms.saturating_sub(n.created_at_ms) <= NOTICE_TTL_MS)
        .filter(|n| ancestors.contains(&n.agent))
        .collect();
    if due.is_empty() {
        return Ok(Vec::new());
    }
    lines.extend(due.iter().map(|n| Line::Delivered(Delivery { id: n.id.clone(), at_ms: now_ms, event: event.to_string() })));
    write_lines(&mut file, &lines)?;
    Ok(due.into_iter().map(|n| n.text).collect())
}

/// Há aviso esperando entrega? Sem nenhum, o hook sai na hora, sem ler processos.
fn has_waiting(data_dir: &Path, now_ms: u64) -> bool {
    let (notices, deliveries) = read_all(data_dir);
    notices.iter().any(|n| !deliveries.contains_key(&n.id) && now_ms.saturating_sub(n.created_at_ms) <= NOTICE_TTL_MS)
}

/// A cadeia de processos acima deste (PID e horário de criação), conferida pelo horário: um pai
/// criado depois do filho é um PID reaproveitado, e a cadeia para ali.
pub fn own_ancestors() -> HashSet<ProcessKey> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let mut found = HashSet::new();
    let Ok(mut system) = System::new() else { return found };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let Ok(mut pid) = sysinfo::get_current_pid() else { return found };
    let mut child_started = u64::MAX;
    for _ in 0..MAX_ANCESTORS {
        let Some(process) = system.process(pid) else { break };
        let started = process.start_time();
        if started > child_started {
            break;
        }
        found.insert(ProcessKey { pid: pid.as_u32(), started_at_s: started });
        child_started = started;
        match process.parent() {
            Some(parent) if parent != pid && parent != Pid::from_u32(0) => pid = parent,
            _ => break,
        }
    }
    found
}

fn read_stdin() -> HookInput {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = io::stdin().take(4 * 1024 * 1024).read_to_string(&mut text);
        let _ = send.send(text);
    });
    let text = receive.recv_timeout(STDIN_WAIT).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// O hook: sem o app, sem a pasta de dados ou sem aviso, sai 0 sem texto e na hora (AC-PG-26).
fn run_hook(data_dir: Option<PathBuf>) -> i32 {
    let Some(data_dir) = data_dir.filter(|dir| dir.is_dir()) else { return 0 };
    let now = now_ms();
    if !has_waiting(&data_dir, now) {
        return 0;
    }
    let input = read_stdin();
    let event = input.hook_event_name.unwrap_or_else(|| "PostToolUse".to_string());
    if !DELIVERY_EVENTS.contains(&event.as_str()) {
        return 0;
    }
    let ancestors = own_ancestors();
    if let Ok(texts) = deliver(&data_dir, &ancestors, &event, now)
        && !texts.is_empty()
    {
        let mut out = io::stdout();
        let _ = writeln!(out, "{}", hook_output(&event, &texts));
        let _ = out.flush();
    }
    0
}

/// `aioson-os-monitor.exe --session-notice --data-dir <pasta>`: roda o hook e devolve o código de saída,
/// antes de qualquer janela ou instância única (`main.rs`).
pub fn run_if_requested(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<i32> {
    let args: Vec<std::ffi::OsString> = args.into_iter().collect();
    if !args.iter().any(|arg| arg == "--session-notice") {
        return None;
    }
    let data_dir = args.iter().position(|arg| arg == "--data-dir").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    Some(run_hook(data_dir))
}
