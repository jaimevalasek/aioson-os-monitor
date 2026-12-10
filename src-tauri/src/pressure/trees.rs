//! Árvores de trabalho do AIOSON Play (Definições do PRD).
//!
//! - É do Play o que descende do `aioson-play.exe`, conferido pelo horário de criação: um processo
//!   criado antes do suposto pai não é filho dele (PID reaproveitado).
//! - O processo de trabalho é o primeiro abaixo de um terminal do Play ou de uma CLI de agente que
//!   não é shell nem CLI de agente; a árvore é ele e os seus descendentes.
//! - Cada CLI de agente é uma árvore só dela; a interface do Play e os bancos são árvores protegidas.
//! - Órfão, esquecido e duplicado seguem as Definições; o resto da máquina fica em "Fora do Play".
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use super::environment::{Environment, FsEnvironment, ProjectRef};
use super::process_kind::{
    COMPILERS, DEV_TOOLS, RUNNER_LABELS, Role, agent_dir, agent_tool, database_service, joined_cmd, role_of,
};
pub use super::process_kind::command_label;
use super::control::ProcessKey as MemberKey;
use super::journal::BrakeLevel;
use super::processes::{ProcessInfo, ProcessTable};
use super::redact;
use crate::i18n::{t, t_with};

pub const PLAY_EXE: &str = "aioson-play.exe";
/// Ociosidade fixa no MVP: 30 min.
pub const IDLE_MS: u64 = 30 * 60_000;
/// Trabalho pesado: compilador ou test runner usando ≥ 1 GB.
pub const HEAVY_BYTES: u64 = 1 << 30;
/// Crescimento medido sobre o último minuto.
pub const GROWTH_WINDOW_MS: u64 = 60_000;
/// Abaixo disso de CPU (da máquina) e de E/S, o processo está ocioso naquela leitura.
const ACTIVE_CPU_PCT: f64 = 0.1;
const ACTIVE_DISK_BYTES: u64 = 64 * 1024;
const OUTSIDE_GROUPS: usize = 6;
const MIB: f64 = 1024.0 * 1024.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TreeKind {
    Work,
    Agent,
    Database,
    Play,
}

/// O tipo da marca é o código que as decisões leem; o motivo é só texto e segue o idioma
/// (RULE-app-i18n-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StaleKind {
    Orphan,
    Forgotten,
    Duplicate,
}

/// De onde veio a árvore, como código: o aviso à sessão (modal, alerta e notificação) decide por
/// isto, nunca pelo texto de `origin`, que segue o idioma (RULE-app-i18n-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OriginKind {
    /// Sessão de uma CLI de agente: recebe o aviso.
    Agent,
    Terminal,
    ClosedTerminal,
    /// Iniciado direto pela interface do Play.
    Play,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleMark {
    pub kind: StaleKind,
    /// Motivo para a tela: "esquecido: porta 5173 aberta, sem terminal do Play há 46 min".
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkTree {
    /// `{pid}-{criação}` da raiz: muda se o PID for reaproveitado.
    pub id: String,
    pub root_pid: u32,
    pub root_started_at_s: u64,
    pub kind: TreeKind,
    /// "cargo build".
    pub label: String,
    /// "aioson-play".
    pub project: String,
    /// Linha de comando da raiz, já sem segredos.
    pub command: String,
    pub cwd: String,
    /// "rustc.exe ×12", do mais frequente ao menos.
    pub processes: Vec<String>,
    pub process_count: usize,
    pub memory_bytes: u64,
    pub cpu_pct: f64,
    pub age_secs: u64,
    pub growth_mb_per_min: f64,
    pub ports: Vec<u16>,
    /// Sessão de origem: "claude · sessão do aioson-play" ou "terminal do Play".
    pub origin: Option<String>,
    pub origin_kind: Option<OriginKind>,
    /// Proteção por padrão: "o próprio Play", "CLI de agente" ou "banco".
    pub guard: Option<String>,
    pub stale: Option<StaleMark>,
    pub is_build_or_test: bool,
    pub is_heavy: bool,
    /// Freio aplicado agora; a escada preenche a cada leitura.
    pub brake: Option<BrakeLevel>,
    /// Item do "nunca tocar" do dono que protege a raiz; a escada preenche.
    pub never_touch: Option<String>,
    /// Pausada (degrau 2 ou "Pausar") até este horário, o teto; a escada preenche.
    pub paused_until_ms: Option<u64>,
    /// A CLI de agente mais próxima acima da raiz (`claude.exe`): o aviso à sessão de origem casa
    /// por ela, pelo PID e pelo horário de criação (RULE-12).
    #[serde(skip)]
    pub origin_agent: Option<MemberKey>,
    /// "claude" ou "codex": a CLI que recebe o aviso.
    #[serde(skip)]
    pub origin_cli: Option<String>,
    /// Processos da árvore, para as ações.
    #[serde(skip)]
    pub members: Vec<TreeMember>,
}

/// Um processo da árvore como as ações o veem.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeMember {
    pub key: MemberKey,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub exe: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    /// "node", "playwright test": como a contagem da emergência nomeia um processo só.
    pub label: String,
    /// CPU da máquina (0 a 100) e bytes de disco desde a leitura anterior: o processo descontrolado.
    pub cpu_pct: f64,
    pub disk_bytes: u64,
}

impl From<&ProcessInfo> for TreeMember {
    fn from(p: &ProcessInfo) -> Self {
        Self {
            key: MemberKey { pid: p.pid, started_at_s: p.started_at_s },
            parent_pid: p.parent_pid,
            name: p.name.clone(),
            exe: p.exe.clone(),
            cwd: p.cwd.clone(),
            label: command_label(p),
            cpu_pct: p.cpu_pct,
            disk_bytes: p.disk_bytes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutsideGroup {
    pub name: String,
    pub memory_bytes: u64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreesView {
    pub play_open: bool,
    pub trees: Vec<WorkTree>,
    pub outside: Vec<OutsideGroup>,
}

pub struct TreeContext<'a> {
    pub now_ms: u64,
    /// `AIOSON_OS_MONITOR_PLAY_ROOT_PID`: fixa a raiz do Play (testes); sem ela, todo `aioson-play.exe`.
    pub play_root_pid: Option<u32>,
    /// Pastas de desenvolvimento (padrão `C:\dev`), para a definição de órfão.
    pub dev_roots: &'a [PathBuf],
}

type ProcessKey = (u32, u64);

/// O que as árvores lembram entre leituras.
#[derive(Debug, Default)]
pub struct TreeMemory {
    /// Processos já vistos como descendentes do Play.
    seen_in_play: HashSet<ProcessKey>,
    /// Quando o app notou que o pai de um processo do Play morreu.
    parent_lost_at: HashMap<ProcessKey, u64>,
    /// Última leitura com CPU ou disco acima do ocioso.
    last_active: HashMap<ProcessKey, u64>,
    /// Memória de cada árvore no último minuto, para o crescimento.
    growth: HashMap<String, VecDeque<(u64, u64)>>,
}

fn key(p: &ProcessInfo) -> ProcessKey {
    (p.pid, p.started_at_s)
}

fn dir_of(p: &ProcessInfo) -> Option<PathBuf> {
    p.cwd.clone().or_else(|| p.exe.as_ref().and_then(|exe| exe.parent().map(Path::to_path_buf)))
}

fn path_under(path: &str, roots: &[PathBuf]) -> bool {
    let lower = path.to_ascii_lowercase().replace('/', "\\");
    roots.iter().any(|root| {
        let root = root.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
        let root = root.trim_end_matches('\\');
        !root.is_empty() && (lower == root || lower.starts_with(&format!("{root}\\")))
    })
}

fn format_duration(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes >= 60 {
        let hours = minutes / 60;
        let rest = minutes % 60;
        if rest == 0 { format!("{hours} h") } else { format!("{hours} h {rest} min") }
    } else {
        format!("{} min", minutes.max(1))
    }
}

#[derive(Debug, Clone)]
enum Walk {
    Play,
    Terminal,
    /// `agent`: o processo da CLI mais próximo acima (o `claude.exe` sob o `node ... live:start`).
    Agent { tree: usize, session: String, agent: u32, cli: String },
}

struct Builder {
    kind: TreeKind,
    root: u32,
    origin: Option<(OriginKind, String)>,
    /// PID da CLI de agente mais próxima e o nome da CLI, para o aviso à sessão.
    origin_agent: Option<(u32, String)>,
    guard: Option<String>,
    members: Vec<u32>,
    lost: bool,
}

struct Forest<'a> {
    by_pid: HashMap<u32, &'a ProcessInfo>,
    children: HashMap<u32, Vec<u32>>,
    assigned: HashMap<u32, usize>,
    builders: Vec<Builder>,
    play_dir: Option<PathBuf>,
}

impl<'a> Forest<'a> {
    fn new(table: &'a ProcessTable) -> (Self, HashSet<u32>) {
        let by_pid: HashMap<u32, &ProcessInfo> = table.processes.iter().map(|p| (p.pid, p)).collect();
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut with_parent = HashSet::new();
        for p in &table.processes {
            let Some(parent_pid) = p.parent_pid.filter(|pid| *pid != p.pid) else { continue };
            let Some(parent) = by_pid.get(&parent_pid) else { continue };
            // Um processo criado antes do suposto pai não é filho dele: o PID foi reaproveitado.
            if p.started_at_s >= parent.started_at_s {
                children.entry(parent_pid).or_default().push(p.pid);
                with_parent.insert(p.pid);
            }
        }
        for list in children.values_mut() {
            list.sort_unstable();
        }
        let forest = Self {
            by_pid,
            children,
            assigned: HashMap::new(),
            builders: Vec::new(),
            play_dir: None,
        };
        (forest, with_parent)
    }

    fn kids(&self, pid: u32) -> Vec<u32> {
        self.children.get(&pid).cloned().unwrap_or_default()
    }

    fn start(&mut self, kind: TreeKind, root: u32, origin: Option<(OriginKind, String)>, guard: Option<&str>, lost: bool) -> usize {
        self.builders.push(Builder {
            kind,
            root,
            origin,
            origin_agent: None,
            guard: guard.map(str::to_string),
            members: Vec::new(),
            lost,
        });
        self.builders.len() - 1
    }

    fn add(&mut self, tree: usize, pid: u32) {
        if self.assigned.contains_key(&pid) {
            return;
        }
        self.assigned.insert(pid, tree);
        self.builders[tree].members.push(pid);
    }

    fn add_subtree(&mut self, tree: usize, pid: u32) {
        let mut stack = vec![pid];
        while let Some(current) = stack.pop() {
            if self.assigned.contains_key(&current) {
                continue;
            }
            self.add(tree, current);
            stack.extend(self.kids(current));
        }
    }

    fn role(&self, pid: u32) -> Role {
        role_of(self.by_pid[&pid], self.play_dir.as_deref())
    }

    fn visit(&mut self, pid: u32, walk: Walk, env: &mut dyn Environment) {
        if self.assigned.contains_key(&pid) {
            return;
        }
        let role = self.role(pid);
        match (&walk, role) {
            (Walk::Play, Role::PlayInternal) => {
                let play = self.assigned[&self.by_pid[&pid].parent_pid.unwrap_or(pid)];
                self.add_subtree(play, pid);
            }
            (_, Role::Shell) => {
                // Shells não formam árvore: o trabalho abaixo deles forma.
                let next = if matches!(walk, Walk::Play) { Walk::Terminal } else { walk.clone() };
                for child in self.kids(pid) {
                    self.visit(child, next.clone(), env);
                }
            }
            (Walk::Agent { tree, session, cli, .. }, Role::Agent)
                if self.by_pid[&pid].parent_pid.and_then(|parent| self.assigned.get(&parent)) == Some(tree) =>
            {
                // `node aioson.js live:start` → `claude.exe`: a mesma CLI; o aviso casa pelo mais próximo.
                let tree = *tree;
                self.add(tree, pid);
                let next = Walk::Agent { tree, session: session.clone(), agent: pid, cli: cli.clone() };
                for child in self.kids(pid) {
                    self.visit(child, next.clone(), env);
                }
            }
            (_, Role::Agent) => {
                let p = self.by_pid[&pid];
                let dir = agent_dir(p).or_else(|| dir_of(p));
                let project = dir.map(|dir| env.project_of(&dir).name).unwrap_or_else(|| "?".to_string());
                let cli = agent_tool(p);
                let session = t_with("trees_be.origin.agent_session", &[("cli", &cli), ("project", &project)]);
                let tree = self.start(TreeKind::Agent, pid, None, Some(&t("trees_be.guard.agent_cli")), false);
                self.add(tree, pid);
                for child in self.kids(pid) {
                    self.visit(child, Walk::Agent { tree, session: session.clone(), agent: pid, cli: cli.clone() }, env);
                }
            }
            (_, Role::Database) => {
                let tree = self.start(TreeKind::Database, pid, None, Some(&t("trees_be.guard.database")), false);
                self.add_subtree(tree, pid);
            }
            _ => {
                let origin = match &walk {
                    Walk::Agent { session, .. } => (OriginKind::Agent, session.clone()),
                    Walk::Terminal => (OriginKind::Terminal, t("trees_be.origin.terminal")),
                    Walk::Play => (OriginKind::Play, "AIOSON Play".to_string()),
                };
                let tree = self.start(TreeKind::Work, pid, Some(origin), None, false);
                if let Walk::Agent { agent, cli, .. } = &walk {
                    self.builders[tree].origin_agent = Some((*agent, cli.clone()));
                }
                self.add_subtree(tree, pid);
            }
        }
    }
}

fn play_roots(table: &ProcessTable, forced: Option<u32>, with_parent: &HashSet<u32>, by_pid: &HashMap<u32, &ProcessInfo>) -> Vec<u32> {
    if let Some(pid) = forced {
        return if by_pid.contains_key(&pid) { vec![pid] } else { Vec::new() };
    }
    let mut roots: Vec<u32> = table
        .processes
        .iter()
        .filter(|p| p.name == PLAY_EXE)
        .filter(|p| {
            let parent_is_play = with_parent.contains(&p.pid)
                && p.parent_pid.and_then(|pid| by_pid.get(&pid)).is_some_and(|parent| parent.name == PLAY_EXE);
            !parent_is_play
        })
        .map(|p| p.pid)
        .collect();
    roots.sort_unstable();
    roots
}

/// Agrupa nomes: "rustc.exe ×12", do mais frequente ao menos.
fn process_summary(names: &[&str]) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for name in names {
        *counts.entry(name).or_default() += 1;
    }
    let mut list: Vec<(&str, usize)> = counts.into_iter().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    list.into_iter()
        .map(|(name, count)| if count > 1 { format!("{name} ×{count}") } else { name.to_string() })
        .collect()
}

fn growth_mb_per_min(history: &mut VecDeque<(u64, u64)>, now_ms: u64, bytes: u64) -> f64 {
    history.push_back((now_ms, bytes));
    while history.front().is_some_and(|(at, _)| now_ms.saturating_sub(*at) > GROWTH_WINDOW_MS + 10_000) {
        history.pop_front();
    }
    let Some(&(base_at, base_bytes)) = history.iter().find(|(at, _)| now_ms.saturating_sub(*at) <= GROWTH_WINDOW_MS) else {
        return 0.0;
    };
    let elapsed = now_ms.saturating_sub(base_at);
    if elapsed < 10_000 {
        return 0.0;
    }
    (bytes as f64 - base_bytes as f64) / MIB / (elapsed as f64 / 60_000.0)
}

/// Monta as árvores de uma leitura e atualiza o que elas lembram.
pub fn build(table: &ProcessTable, ctx: &TreeContext<'_>, env: &mut dyn Environment, memory: &mut TreeMemory) -> TreesView {
    let now = ctx.now_ms;
    let (mut forest, with_parent) = Forest::new(table);

    // Atividade de cada processo (para ociosidade).
    for p in &table.processes {
        let active = p.cpu_pct >= ACTIVE_CPU_PCT || p.disk_bytes >= ACTIVE_DISK_BYTES;
        if active {
            memory.last_active.insert(key(p), now);
        } else {
            memory.last_active.entry(key(p)).or_insert(now);
        }
    }

    let roots = play_roots(table, ctx.play_root_pid, &with_parent, &forest.by_pid);
    for &root in &roots {
        forest.play_dir = forest.by_pid[&root].exe.as_ref().and_then(|exe| exe.parent().map(Path::to_path_buf));
        let play = forest.start(TreeKind::Play, root, None, Some(&t("trees_be.guard.play_itself")), false);
        forest.add(play, root);
        for child in forest.kids(root) {
            forest.visit(child, Walk::Play, env);
        }
    }
    forest.play_dir = None;
    for &pid in forest.assigned.keys() {
        memory.seen_in_play.insert(key(forest.by_pid[&pid]));
    }

    // Processos do Play cujo pai morreu: árvores sem terminal vivo.
    let mut lost_roots: Vec<u32> = table
        .processes
        .iter()
        .filter(|p| !forest.assigned.contains_key(&p.pid) && !with_parent.contains(&p.pid))
        .filter(|p| memory.seen_in_play.contains(&key(p)))
        .map(|p| p.pid)
        .collect();
    lost_roots.sort_unstable();
    for pid in lost_roots {
        let p = forest.by_pid[&pid];
        memory.parent_lost_at.entry(key(p)).or_insert(now);
        let (kind, guard) = match role_of(p, None) {
            Role::Agent => (TreeKind::Agent, Some(t("trees_be.guard.agent_cli"))),
            Role::Database => (TreeKind::Database, Some(t("trees_be.guard.database"))),
            _ => (TreeKind::Work, None),
        };
        let origin = (OriginKind::ClosedTerminal, t("trees_be.origin.closed_terminal"));
        let tree = forest.start(kind, pid, Some(origin), guard.as_deref(), true);
        forest.add_subtree(tree, pid);
    }

    let mut trees: Vec<WorkTree> = Vec::new();
    for builder in &forest.builders {
        if builder.members.is_empty() {
            continue;
        }
        trees.push(finish_tree(builder, &forest, table, ctx, env, memory));
    }
    mark_duplicates(&mut trees, &forest, memory, now);

    // O que a memória guarda só vale para processos e árvores que ainda existem.
    let alive: HashSet<ProcessKey> = table.processes.iter().map(key).collect();
    memory.seen_in_play.retain(|k| alive.contains(k));
    memory.parent_lost_at.retain(|k, _| alive.contains(k));
    memory.last_active.retain(|k, _| alive.contains(k));
    let tree_ids: HashSet<&str> = trees.iter().map(|t| t.id.as_str()).collect();
    memory.growth.retain(|id, _| tree_ids.contains(id.as_str()));

    trees.sort_by(|a, b| {
        let rank = |kind: TreeKind| match kind {
            TreeKind::Work => 0,
            TreeKind::Agent => 1,
            TreeKind::Database => 2,
            TreeKind::Play => 3,
        };
        rank(a.kind).cmp(&rank(b.kind)).then(b.memory_bytes.cmp(&a.memory_bytes))
    });

    TreesView {
        play_open: !roots.is_empty(),
        outside: outside_groups(table, &forest.assigned),
        trees,
    }
}

fn is_build_or_test(members: &[&ProcessInfo]) -> bool {
    members.iter().any(|p| {
        COMPILERS.contains(&p.name.as_str()) || {
            let label = command_label(p);
            RUNNER_LABELS.iter().any(|runner| label == *runner || label.starts_with(&format!("{runner} ")))
        }
    })
}

/// Projeto mostrado: a interface do Play, o serviço do banco ou o projeto da pasta da raiz.
fn tree_project(kind: TreeKind, root: &ProcessInfo, dir: Option<&PathBuf>, env: &mut dyn Environment) -> ProjectRef {
    let root_dir = dir.cloned().unwrap_or_default();
    match kind {
        TreeKind::Play => ProjectRef {
            root: root_dir,
            name: t("trees_be.project.play_interface"),
        },
        // Um banco se reconhece pelo serviço: `...\aioson-postgresql\bin\postgres.exe`.
        TreeKind::Database => ProjectRef {
            root: root_dir,
            name: database_service(root).unwrap_or_else(|| t("trees_be.guard.database")),
        },
        _ => dir.map(|dir| env.project_of(dir)).unwrap_or(ProjectRef {
            root: PathBuf::new(),
            name: "?".to_string(),
        }),
    }
}

fn tree_label(kind: TreeKind, root: &ProcessInfo) -> String {
    match kind {
        TreeKind::Play => "AIOSON Play".to_string(),
        TreeKind::Agent => agent_tool(root),
        _ => command_label(root),
    }
}

/// O que uma árvore sem terminal vivo do Play precisa para virar esquecida ou órfã.
struct LostFacts<'a> {
    root: &'a ProcessInfo,
    dir: Option<&'a PathBuf>,
    ports: &'a [u16],
    lost_ms: u64,
    idle_ms: u64,
    preview: Option<u16>,
}

/// Esquecido: porta aberta e sem terminal do Play há 30 min (o preview declarado nunca é).
/// Órfão: ferramenta de dev sob `C:\dev`, ociosa há 30 min.
fn lost_tree_mark(facts: &LostFacts<'_>, dev_roots: &[PathBuf]) -> Option<StaleMark> {
    let is_preview = facts.preview.is_some_and(|preview| facts.ports.contains(&preview));
    if is_preview {
        return None;
    }
    if let Some(port) = facts.ports.first().filter(|_| facts.lost_ms >= IDLE_MS) {
        return Some(StaleMark {
            kind: StaleKind::Forgotten,
            reason: t_with(
                "trees_be.stale.forgotten",
                &[("port", &port), ("duration", &format_duration(facts.lost_ms))],
            ),
        });
    }
    let mentions_dev_root = facts.dir.is_some_and(|d| path_under(&d.to_string_lossy(), dev_roots))
        || facts.root.cmd.iter().any(|arg| path_under(arg, dev_roots));
    let is_orphan = DEV_TOOLS.contains(&facts.root.name.as_str()) && mentions_dev_root && facts.idle_ms >= IDLE_MS;
    is_orphan.then(|| StaleMark {
        kind: StaleKind::Orphan,
        reason: t_with("trees_be.stale.orphan", &[("duration", &format_duration(facts.lost_ms))]),
    })
}

/// A CLI de agente de origem pelo PID e pelo horário de criação (o aviso à sessão casa por ela).
fn origin_agent_key(builder: &Builder, forest: &Forest<'_>) -> Option<MemberKey> {
    let (pid, _) = builder.origin_agent.as_ref()?;
    forest.by_pid.get(pid).map(|agent| MemberKey { pid: agent.pid, started_at_s: agent.started_at_s })
}

/// As portas abertas pelos processos da árvore, sem repetição.
fn tree_ports(members: &[&ProcessInfo], table: &ProcessTable) -> Vec<u16> {
    let mut ports: Vec<u16> = members.iter().filter_map(|p| table.ports.get(&p.pid)).flatten().copied().collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

fn finish_tree(
    builder: &Builder,
    forest: &Forest<'_>,
    table: &ProcessTable,
    ctx: &TreeContext<'_>,
    env: &mut dyn Environment,
    memory: &mut TreeMemory,
) -> WorkTree {
    let now = ctx.now_ms;
    let root = forest.by_pid[&builder.root];
    let members: Vec<&ProcessInfo> = builder.members.iter().map(|pid| forest.by_pid[pid]).collect();
    let id = format!("{}-{}", root.pid, root.started_at_s);
    let memory_bytes: u64 = members.iter().map(|p| p.memory_bytes).sum();
    let ports = tree_ports(&members, table);
    let names: Vec<&str> = members.iter().map(|p| p.name.as_str()).collect();
    let is_build_or_test = is_build_or_test(&members);
    let dir = dir_of(root);
    let project = tree_project(builder.kind, root, dir.as_ref(), env);
    let growth = growth_mb_per_min(memory.growth.entry(id.clone()).or_default(), now, memory_bytes);
    let last_active = members.iter().filter_map(|p| memory.last_active.get(&key(p))).copied().max().unwrap_or(now);
    let stale = if builder.lost && builder.kind == TreeKind::Work {
        let facts = LostFacts {
            root,
            dir: dir.as_ref(),
            ports: &ports,
            lost_ms: now.saturating_sub(memory.parent_lost_at.get(&key(root)).copied().unwrap_or(now)),
            idle_ms: now.saturating_sub(last_active),
            preview: env.preview_port(&project.root),
        };
        lost_tree_mark(&facts, ctx.dev_roots)
    } else {
        None
    };

    WorkTree {
        id,
        root_pid: root.pid,
        root_started_at_s: root.started_at_s,
        kind: builder.kind,
        label: tree_label(builder.kind, root),
        project: project.name,
        command: redact::redact_command(&root.cmd),
        cwd: dir.map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(),
        processes: process_summary(&names),
        process_count: members.len(),
        memory_bytes,
        cpu_pct: members.iter().map(|p| p.cpu_pct).sum(),
        age_secs: (now / 1000).saturating_sub(root.started_at_s),
        growth_mb_per_min: growth,
        ports,
        origin: builder.origin.as_ref().map(|(_, text)| text.clone()),
        origin_kind: builder.origin.as_ref().map(|(kind, _)| *kind),
        guard: builder.guard.clone(),
        stale,
        is_build_or_test,
        is_heavy: is_build_or_test && memory_bytes >= HEAVY_BYTES,
        brake: None,
        never_touch: None,
        paused_until_ms: None,
        origin_agent: origin_agent_key(builder, forest),
        origin_cli: builder.origin_agent.as_ref().map(|(_, cli)| cli.clone()),
        members: members.iter().map(|p| TreeMember::from(*p)).collect(),
    }
}

/// Duplicado: mesmo executável, comando e pasta mais de uma vez; o alvo é a cópia mais antiga e
/// ociosa. Builds do Cargo no mesmo target não contam.
fn mark_duplicates(trees: &mut [WorkTree], forest: &Forest<'_>, memory: &TreeMemory, now: u64) {
    let mut groups: HashMap<(String, String, String), Vec<usize>> = HashMap::new();
    for (index, tree) in trees.iter().enumerate() {
        if tree.kind != TreeKind::Work || tree.stale.is_some() {
            continue;
        }
        let root = forest.by_pid[&tree.root_pid];
        if matches!(root.name.as_str(), "cargo.exe" | "rustc.exe") {
            continue;
        }
        let exe = root.exe.as_ref().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_else(|| root.name.clone());
        groups.entry((exe, joined_cmd(root), tree.cwd.to_ascii_lowercase())).or_default().push(index);
    }
    for copies in groups.values().filter(|copies| copies.len() > 1) {
        let idle_oldest = copies
            .iter()
            .copied()
            .filter(|&index| {
                let tree = &trees[index];
                let last = tree
                    .members
                    .iter()
                    .filter_map(|m| forest.by_pid.get(&m.key.pid))
                    .filter_map(|p| memory.last_active.get(&key(p)))
                    .copied()
                    .max()
                    .unwrap_or(now);
                now.saturating_sub(last) >= IDLE_MS
            })
            .min_by_key(|&index| (trees[index].root_started_at_s, trees[index].root_pid));
        if let Some(index) = idle_oldest {
            let count = copies.len();
            trees[index].stale = Some(StaleMark {
                kind: StaleKind::Duplicate,
                reason: t_with("trees_be.stale.duplicate", &[("count", &count)]),
            });
        }
    }
}

/// Fora do Play: nome e memória dos maiores grupos, só como informação (RULE-03).
fn outside_groups(table: &ProcessTable, assigned: &HashMap<u32, usize>) -> Vec<OutsideGroup> {
    let mut groups: HashMap<&str, (u64, usize)> = HashMap::new();
    for p in &table.processes {
        if p.pid == 0 || assigned.contains_key(&p.pid) {
            continue;
        }
        let entry = groups.entry(p.name.as_str()).or_default();
        entry.0 += p.memory_bytes;
        entry.1 += 1;
    }
    let mut list: Vec<OutsideGroup> = groups
        .into_iter()
        .map(|(name, (memory_bytes, count))| OutsideGroup {
            name: name.to_string(),
            memory_bytes,
            count,
        })
        .collect();
    list.sort_by(|a, b| b.memory_bytes.cmp(&a.memory_bytes).then(a.name.cmp(&b.name)));
    list.truncate(OUTSIDE_GROUPS);
    list
}
