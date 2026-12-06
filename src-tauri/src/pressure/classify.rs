//! Estados de pressão (Definições do PRD): memória e CPU com histerese de 5 pontos, janelas de
//! tempo e episódio. Função pura sobre leituras com horário, sem relógio próprio.
use serde::{Deserialize, Serialize};

/// Histerese fixa no MVP: cada estado sai 5 pontos abaixo de onde entra.
pub const HYSTERESIS_PCT: f64 = 5.0;
/// Emergência de memória: a memória no limiar de emergência por 10 s.
pub const MEMORY_EMERGENCY_HOLD_MS: u64 = 10_000;
/// Emergência de CPU: CPU ≥ 98% por 5 min com o freio aplicado.
pub const CPU_EMERGENCY_PCT: f64 = 98.0;
pub const CPU_EMERGENCY_HOLD_MS: u64 = 5 * 60_000;
/// O episódio termina depois de 60 s com memória e CPU abaixo dos níveis que o abriram.
pub const EPISODE_CALM_MS: u64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemoryState {
    Normal,
    Attention,
    Critical,
    Emergency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CpuState {
    Normal,
    Saturated,
    Emergency,
}

/// Limiares configuráveis (Padrões do PRD).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thresholds {
    pub attention_pct: f64,
    pub critical_pct: f64,
    pub emergency_pct: f64,
    pub cpu_saturated_pct: f64,
    pub cpu_window_secs: u64,
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            attention_pct: 80.0,
            critical_pct: 90.0,
            emergency_pct: 95.0,
            cpu_saturated_pct: 90.0,
            cpu_window_secs: 60,
        }
    }
}

/// Uma leitura para o classificador.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    pub at_ms: u64,
    pub memory_pct: f64,
    /// `None` antes da primeira diferença de tempos da CPU: o estado da CPU não muda.
    pub cpu_pct: Option<f64>,
    /// O freio está aplicado (degrau 1): condição da emergência de CPU.
    pub brake_applied: bool,
    /// Escada esgotada com a memória subindo ≥ 1 ponto em 30 s acima do crítico.
    pub ladder_exhausted_rising: bool,
}

/// Resultado de uma leitura.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Classification {
    pub memory: MemoryState,
    pub cpu: CpuState,
    /// Desde quando a CPU está no limiar de saturação, sem interrupção.
    pub cpu_high_since_ms: Option<u64>,
    /// Início do episódio em andamento; `None` fora de episódio.
    pub episode_started_at_ms: Option<u64>,
}

impl Classification {
    /// Pressão que abre o episódio: memória no crítico ou na emergência, ou CPU saturada.
    pub fn is_pressured(&self) -> bool {
        matches!(self.memory, MemoryState::Critical | MemoryState::Emergency) || self.cpu != CpuState::Normal
    }
}

/// Escada esgotada com a memória subindo: ≥ 1 ponto em 30 s, acima do crítico (Definições).
pub const RISE_WINDOW_MS: u64 = 30_000;
pub const RISE_POINTS: f64 = 1.0;

/// As leituras de memória dos últimos 30 s, para "a memória continua subindo".
#[derive(Debug, Clone, Default)]
pub struct RiseTracker {
    samples: std::collections::VecDeque<(u64, f64)>,
}

impl RiseTracker {
    /// Guarda a leitura e diz se a memória subiu ≥ 1 ponto em 30 s, acima do crítico o tempo todo.
    pub fn push(&mut self, at_ms: u64, memory_pct: f64, critical_pct: f64) -> bool {
        self.samples.push_back((at_ms, memory_pct));
        while self.samples.len() > 1 && self.samples.get(1).is_some_and(|(at, _)| at_ms.saturating_sub(*at) >= RISE_WINDOW_MS) {
            self.samples.pop_front();
        }
        let Some(&(oldest_at, oldest_pct)) = self.samples.front() else { return false };
        let above = self.samples.iter().all(|(_, pct)| *pct >= critical_pct);
        above && at_ms.saturating_sub(oldest_at) >= RISE_WINDOW_MS && memory_pct - oldest_pct >= RISE_POINTS
    }
}

/// Estado entre leituras: o estado atual e há quanto tempo cada condição vale.
#[derive(Debug, Clone, Default)]
pub struct Classifier {
    memory: Option<MemoryState>,
    cpu: Option<CpuState>,
    memory_emergency_since: Option<u64>,
    cpu_high_since: Option<u64>,
    cpu_low_since: Option<u64>,
    cpu_emergency_since: Option<u64>,
    episode_started_at_ms: Option<u64>,
    calm_since: Option<u64>,
}

fn held(since: Option<u64>, at_ms: u64, hold_ms: u64) -> bool {
    since.is_some_and(|start| at_ms.saturating_sub(start) >= hold_ms)
}

fn track(since: &mut Option<u64>, condition: bool, at_ms: u64) {
    if condition {
        since.get_or_insert(at_ms);
    } else {
        *since = None;
    }
}

impl Classifier {
    pub fn observe(&mut self, obs: &Observation, t: &Thresholds) -> Classification {
        let memory = self.next_memory(obs, t);
        let cpu = self.next_cpu(obs, t);
        self.memory = Some(memory);
        self.cpu = Some(cpu);
        let classification = Classification {
            memory,
            cpu,
            cpu_high_since_ms: self.cpu_high_since,
            episode_started_at_ms: None,
        };
        self.update_episode(classification.is_pressured(), obs.at_ms);
        Classification {
            episode_started_at_ms: self.episode_started_at_ms,
            ..classification
        }
    }

    fn next_memory(&mut self, obs: &Observation, t: &Thresholds) -> MemoryState {
        let m = obs.memory_pct;
        let prev = self.memory.unwrap_or(MemoryState::Normal);
        track(&mut self.memory_emergency_since, m >= t.emergency_pct, obs.at_ms);
        let emergency_held = held(self.memory_emergency_since, obs.at_ms, MEMORY_EMERGENCY_HOLD_MS);
        let at_or_above_critical = m >= t.critical_pct;
        // Cada estado sai 5 pontos abaixo de onde entra; da emergência, a saída é abaixo do crítico.
        let stays_critical = matches!(prev, MemoryState::Critical | MemoryState::Emergency) && m >= t.critical_pct - HYSTERESIS_PCT;
        let stays_attention = prev != MemoryState::Normal && m >= t.attention_pct - HYSTERESIS_PCT;
        if at_or_above_critical && (prev == MemoryState::Emergency || emergency_held || obs.ladder_exhausted_rising) {
            MemoryState::Emergency
        } else if at_or_above_critical || stays_critical {
            MemoryState::Critical
        } else if m >= t.attention_pct || stays_attention {
            MemoryState::Attention
        } else {
            MemoryState::Normal
        }
    }

    fn next_cpu(&mut self, obs: &Observation, t: &Thresholds) -> CpuState {
        let prev = self.cpu.unwrap_or(CpuState::Normal);
        let Some(c) = obs.cpu_pct else {
            return prev;
        };
        let window_ms = t.cpu_window_secs.saturating_mul(1000);
        track(&mut self.cpu_high_since, c >= t.cpu_saturated_pct, obs.at_ms);
        track(&mut self.cpu_low_since, c < t.cpu_saturated_pct - HYSTERESIS_PCT, obs.at_ms);
        track(&mut self.cpu_emergency_since, c >= CPU_EMERGENCY_PCT && obs.brake_applied, obs.at_ms);
        let calm = held(self.cpu_low_since, obs.at_ms, window_ms);
        let emergency = held(self.cpu_emergency_since, obs.at_ms, CPU_EMERGENCY_HOLD_MS);
        match prev {
            CpuState::Normal if emergency => CpuState::Emergency,
            CpuState::Normal if held(self.cpu_high_since, obs.at_ms, window_ms) => CpuState::Saturated,
            CpuState::Normal => CpuState::Normal,
            CpuState::Saturated if emergency => CpuState::Emergency,
            CpuState::Saturated | CpuState::Emergency if calm => CpuState::Normal,
            other => other,
        }
    }

    fn update_episode(&mut self, is_pressured: bool, at_ms: u64) {
        if is_pressured {
            self.calm_since = None;
            self.episode_started_at_ms.get_or_insert(at_ms);
            return;
        }
        if self.episode_started_at_ms.is_none() {
            return;
        }
        let since = *self.calm_since.get_or_insert(at_ms);
        if at_ms.saturating_sub(since) >= EPISODE_CALM_MS {
            self.episode_started_at_ms = None;
            self.calm_since = None;
        }
    }
}
