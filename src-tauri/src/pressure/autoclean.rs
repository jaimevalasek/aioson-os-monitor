//! Limpeza automática do regenerável (CAP-auto-clean, RULE-06, RULE-11, RULE-13, AC-PG-44 a
//! AC-PG-47): decisões puras, sem relógio nem Windows.
//!
//! - `gate`: com a opção ligada e o cruzamento do aviso marcado, espera a análise feita depois do
//!   cruzamento e a revisão da IA; com memória ou CPU acima do normal, espera, salvo com o disco no
//!   crítico (BR-11); sem leitura de memória, CPU ou processos, espera (RULE-13).
//! - `select`: só o regenerável depois da IA, sem proteção, de projeto inativo, apagado de vez ou
//!   pelo comando oficial, sem elevação (BR-13), fora do catálogo estendido da
//!   `c-drive-space-guard`; fora o item de projeto com processo do Play (BR-12) e o cache
//!   compartilhado com a ferramenta rodando.
//! - `guard`: as mesmas exclusões conferidas de novo em cada item, na hora de sair, com a leitura
//!   de processos mais recente (AC-PG-45).
use serde::Serialize;

use super::SAMPLE_INTERVAL_MS;
use super::classify::{CpuState, MemoryState};
use super::processes::ProcessTable;
use super::trees::WorkTree;
use crate::ai::AiStatus;
use crate::i18n::{t, t_with};
use crate::scan::catalog::{self, Category};
use crate::scan::catalog_extended;
use crate::scan::{Candidate, ScanReport, protect};

/// A leitura de processos usada na hora de sair vale por até 3 leituras do laço.
pub const USAGE_MAX_AGE_MS: u64 = 3 * SAMPLE_INTERVAL_MS;

// Chaves do catálogo: quem mostra o texto chama `i18n::t` (AC-app-i18n-06).
pub const WAIT_SCAN: &str = "autoclean_be.wait.scan";
pub const WAIT_AI: &str = "autoclean_be.wait.ai";
pub const WAIT_BATCH: &str = "autoclean_be.wait.batch";
pub const WAIT_READING: &str = "autoclean_be.wait.reading";
pub const WAIT_PRESSURE: &str = "autoclean_be.wait.pressure";

pub const HELD_PLAY: &str = "autoclean_be.held.play";
pub const HELD_NO_READING: &str = "autoclean_be.held.no_reading";
pub const HELD_TURNED_OFF: &str = "autoclean_be.held.turned_off";

/// Ferramenta dona de um cache compartilhado: o cache só sai sem processo dela rodando.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SharedTool {
    Pnpm,
    Cargo,
    Playwright,
}

impl SharedTool {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pnpm => "pnpm",
            Self::Cargo => "cargo",
            Self::Playwright => "Playwright",
        }
    }

    /// "pnpm está rodando".
    pub fn running_reason(self) -> String {
        t_with("autoclean_be.tool_running", &[("tool", &self.name())])
    }
}

/// O cache compartilhado que a regra limpa e a ferramenta que o usa.
pub fn tool_for_rule(rule: &str) -> Option<SharedTool> {
    match rule {
        catalog::PNPM_STORE => Some(SharedTool::Pnpm),
        catalog::CARGO_REGISTRY => Some(SharedTool::Cargo),
        catalog::PLAYWRIGHT_BROWSERS => Some(SharedTool::Playwright),
        _ => None,
    }
}

fn file_name_lower(arg: &str) -> String {
    arg.rsplit(['\\', '/']).next().unwrap_or(arg).to_ascii_lowercase()
}

/// As ferramentas de cache compartilhado com algum processo rodando na máquina (dentro ou fora do
/// Play): `pnpm` (o exe ou o script do Node), `cargo` e `rustc`, e o Playwright (o test runner ou
/// um navegador da pasta `ms-playwright`).
pub fn running_tools(table: &ProcessTable) -> Vec<SharedTool> {
    let mut tools = Vec::new();
    let mut add = |tool| {
        if !tools.contains(&tool) {
            tools.push(tool);
        }
    };
    for process in &table.processes {
        let name = process.name.to_ascii_lowercase();
        let args: Vec<String> = process.cmd.iter().map(|arg| file_name_lower(arg)).collect();
        if name == "pnpm.exe" || args.iter().any(|arg| arg.starts_with("pnpm")) {
            add(SharedTool::Pnpm);
        }
        if name == "cargo.exe" || name == "rustc.exe" {
            add(SharedTool::Cargo);
        }
        let exe = process.exe.as_ref().map(|exe| exe.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let joined = process.cmd.join(" ").to_ascii_lowercase();
        if exe.contains("ms-playwright") || joined.contains("playwright") {
            add(SharedTool::Playwright);
        }
    }
    tools
}

/// O que a limpeza automática sabe dos processos numa leitura: as pastas dos processos do Play e
/// as ferramentas de cache rodando.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProcessUsage {
    pub read_at_ms: u64,
    /// Pastas de trabalho (cwd) dos processos das árvores do Play, normalizadas.
    pub play_dirs: Vec<String>,
    pub tools: Vec<SharedTool>,
}

impl ProcessUsage {
    pub fn new(read_at_ms: u64, trees: &[WorkTree], tools: Vec<SharedTool>) -> Self {
        let mut play_dirs: Vec<String> = Vec::new();
        let tree_dirs = trees.iter().filter(|tree| !tree.cwd.is_empty()).map(|tree| tree.cwd.clone());
        let member_dirs = trees
            .iter()
            .flat_map(|tree| tree.members.iter())
            .filter_map(|member| member.cwd.as_ref().map(|cwd| cwd.to_string_lossy().into_owned()));
        for dir in tree_dirs.chain(member_dirs) {
            let normalized = protect::normalize(&dir);
            if !normalized.is_empty() && !play_dirs.contains(&normalized) {
                play_dirs.push(normalized);
            }
        }
        Self { read_at_ms, play_dirs, tools }
    }

    /// Algum processo do Play trabalha dentro de `project_root`.
    pub fn has_play_process_in(&self, project_root: &str) -> bool {
        let root = protect::normalize(project_root);
        !root.is_empty() && self.play_dirs.iter().any(|dir| protect::is_within(dir, &root))
    }
}

/// Por que um item fica fora da limpeza automática agora (BR-12 e o cache em uso); `None` quando
/// pode sair.
pub fn exclusion(rule: &str, project_root: Option<&str>, usage: &ProcessUsage) -> Option<String> {
    if project_root.is_some_and(|root| usage.has_play_process_in(root)) {
        return Some(t(HELD_PLAY));
    }
    tool_for_rule(rule)
        .filter(|tool| usage.tools.contains(tool))
        .map(SharedTool::running_reason)
}

/// A conferência na hora de sair (AC-PG-45, RULE-13): a opção continua ligada e a leitura de
/// processos é recente; depois, as mesmas exclusões da seleção.
pub fn guard(rule: &str, project_root: Option<&str>, enabled: bool, usage: Option<&ProcessUsage>, now_ms: u64) -> Option<String> {
    if !enabled {
        return Some(t(HELD_TURNED_OFF));
    }
    match usage {
        Some(usage) if now_ms.saturating_sub(usage.read_at_ms) <= USAGE_MAX_AGE_MS => exclusion(rule, project_root, usage),
        _ => Some(t(HELD_NO_READING)),
    }
}

/// O item entra na RULE-06 antes das exclusões por processo: regenerável depois da IA (o
/// rebaixado virou incerto), sem proteção, de projeto inativo, que a IA não mandou manter, sem
/// elevação (o temp do Windows pede administrador, RULE-11) e fora do catálogo estendido (caches
/// de programas que podem estar abertos; só saem confirmados na Revisão).
pub fn is_eligible(candidate: &Candidate) -> bool {
    candidate.category == Category::Regenerable
        && candidate.rule_category == Category::Regenerable
        && candidate.protection.is_none()
        && !candidate.is_active
        && !candidate.is_kept_by_ai()
        && candidate.rule != catalog::WINDOWS_TEMP
        && !catalog_extended::is_extended(candidate.rule)
        && candidate.size_bytes > 0
}

/// Um item elegível que ficou para o dono, com o motivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    pub id: String,
    pub path: String,
    pub reason: String,
}

/// A seleção da RULE-06 sobre o relatório.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub ids: Vec<String>,
    pub held: Vec<HeldItem>,
}

pub fn select(report: &ScanReport, usage: &ProcessUsage) -> Selection {
    let mut selection = Selection::default();
    for candidate in report.candidates.iter().filter(|c| is_eligible(c)) {
        let project_root = candidate.project.as_ref().map(|project| project.root.as_str());
        match exclusion(candidate.rule, project_root, usage) {
            Some(reason) => selection.held.push(HeldItem { id: candidate.id.clone(), path: candidate.path.clone(), reason }),
            None => selection.ids.push(candidate.id.clone()),
        }
    }
    selection
}

/// O relatório da lista atual, como o portão o vê.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportFacts {
    pub started_at_ms: i64,
    pub ai: AiStatus,
}

/// O que o portão olha a cada leitura do laço de pressão.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateInput {
    pub enabled: bool,
    /// O cruzamento do aviso que pediu a análise (ou o app aberto já abaixo dele).
    pub pending_since_ms: Option<i64>,
    pub report: Option<ReportFacts>,
    pub is_scanning: bool,
    pub is_batch_running: bool,
    pub memory: Option<MemoryState>,
    pub cpu: Option<CpuState>,
    pub processes_ok: bool,
    /// O C: ainda abaixo do aviso.
    pub disk_below_warning: bool,
    pub disk_critical: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    /// Nada marcado.
    Idle,
    /// Desligada: a marca sai e nada roda sem a confirmação do lote (AC-PG-47).
    Off,
    /// O C: voltou acima do aviso antes de a limpeza rodar: a marca sai.
    Dropped,
    Wait(&'static str),
    Run,
}

pub fn gate(input: &GateInput) -> Gate {
    let Some(since) = input.pending_since_ms else { return Gate::Idle };
    if !input.enabled {
        return Gate::Off;
    }
    if !input.disk_below_warning {
        return Gate::Dropped;
    }
    let Some(report) = input.report.filter(|report| report.started_at_ms >= since) else {
        return Gate::Wait(WAIT_SCAN);
    };
    if input.is_scanning {
        return Gate::Wait(WAIT_SCAN);
    }
    if report.ai == AiStatus::Pending {
        return Gate::Wait(WAIT_AI);
    }
    if input.is_batch_running {
        return Gate::Wait(WAIT_BATCH);
    }
    let (Some(memory), Some(cpu)) = (input.memory, input.cpu) else {
        return Gate::Wait(WAIT_READING);
    };
    if !input.processes_ok {
        return Gate::Wait(WAIT_READING);
    }
    let is_calm = memory == MemoryState::Normal && cpu == CpuState::Normal;
    if !is_calm && !input.disk_critical {
        return Gate::Wait(WAIT_PRESSURE);
    }
    Gate::Run
}

/// O estado da limpeza automática na leitura de pressão: a tela mostra a opção e a espera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCleanView {
    pub enabled: bool,
    /// "esperando a pressão de memória e CPU passar", enquanto o cruzamento espera.
    pub waiting: Option<String>,
}

impl Default for AutoCleanView {
    fn default() -> Self {
        Self { enabled: true, waiting: None }
    }
}
