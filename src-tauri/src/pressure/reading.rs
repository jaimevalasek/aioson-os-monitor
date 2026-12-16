//! Uma leitura de pressão: memória e CPU classificadas, árvores do Play e o que a tela recebe
//! (`pressure://status`). Função sobre as leituras e o horário, sem Windows nem relógio próprio; o
//! laço (`service`) junta a escada, a emergência e os avisos.
use std::path::PathBuf;

use serde::Serialize;

use super::advisor::AdvisorView;
use super::autoclean::AutoCleanView;
use super::alerts::Reading;
use super::away::AwayView;
use super::classify::{Classification, Classifier, CpuState, MemoryState, Observation, RiseTracker, Thresholds};
use super::emergency::EmergencyView;
use super::journal::BrakeLevel;
use super::ladder::{Ladder, LadderView};
use super::notice::NoticeView;
use super::processes::ProcessTable;
use super::recorder::{self, LastStop, RecorderSample, TreeSample};
use super::sampler::SystemSample;
use super::trees::{self, Environment, OutsideGroup, TreeContext, TreeMemory, WorkTree};

/// Leitura do sistema para a tela.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleView {
    pub memory_pct: f64,
    pub physical_pct: f64,
    pub commit_pct: f64,
    pub used_phys_bytes: u64,
    pub total_phys_bytes: u64,
    pub commit_used_bytes: u64,
    pub commit_limit_bytes: u64,
    pub cpu_pct: Option<f64>,
}

impl From<&SystemSample> for SampleView {
    fn from(sample: &SystemSample) -> Self {
        Self {
            memory_pct: sample.memory_pct(),
            physical_pct: sample.physical_pct(),
            commit_pct: sample.commit_pct(),
            used_phys_bytes: sample.used_phys_bytes,
            total_phys_bytes: sample.total_phys_bytes,
            commit_used_bytes: sample.commit_used_bytes,
            commit_limit_bytes: sample.commit_limit_bytes,
            cpu_pct: sample.cpu_pct,
        }
    }
}

/// Estado de pressão de uma leitura, como a Saúde, o Painel e a bandeja o mostram.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureView {
    pub read_at_ms: u64,
    pub sample: Option<SampleView>,
    /// "Não deu para ler a memória e a CPU.": sem estado e sem ação até a próxima leitura boa.
    pub sample_error: Option<String>,
    pub memory_state: Option<MemoryState>,
    pub cpu_state: Option<CpuState>,
    /// Desde quando a CPU está no limiar de saturação ("CPU ≥ 90% há 2 min").
    pub cpu_high_since_ms: Option<u64>,
    pub episode_started_at_ms: Option<u64>,
    pub play_open: bool,
    pub trees: Vec<WorkTree>,
    pub outside: Vec<OutsideGroup>,
    /// "Não deu para ler os processos.": memória e CPU seguem, a escada fica parada.
    pub processes_error: Option<String>,
    pub thresholds: Thresholds,
    /// Árvores com o freio do degrau 1 ou do dono (o preventivo não conta).
    pub braked_count: usize,
    pub away_mode: bool,
    /// O modo ausente (ligado ou a última ausência), com a volta detectada.
    pub away: Option<AwayView>,
    pub ladder: LadderView,
    /// O degrau 4: contagem, culpado, encerramentos, limites e teto de CPU.
    pub emergency: EmergencyView,
    /// Os avisos às sessões da última hora, com o estado de cada um (AC-PG-28).
    pub notices: Vec<NoticeView>,
    /// A IA conselheira: "só regras", analisando ou o que sugeriu (AC-PG-40 a AC-PG-43).
    pub advisor: AdvisorView,
    /// A limpeza automática do regenerável: ligada ou não e o que ela está esperando (AC-PG-54).
    pub auto_clean: AutoCleanView,
    pub recovery: super::episode::RecoveryView,
    #[serde(skip)]
    pub process_bytes: Option<u64>,
}

impl PressureView {
    pub fn reading(&self) -> Reading {
        Reading { memory_pct: self.sample.map(|s| s.memory_pct), cpu_pct: self.sample.and_then(|s| s.cpu_pct) }
    }

    /// Junta o estado da escada à leitura.
    pub fn apply_ladder(&mut self, ladder: &Ladder) {
        self.ladder = ladder.view();
        self.braked_count = self.trees.iter().filter(|tree| tree.brake == Some(BrakeLevel::Brake)).count();
    }
}

/// Um ponto do gravador para o gráfico da régua.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub at_ms: u64,
    pub memory_pct: f32,
    pub cpu_pct: f32,
}

impl From<&RecorderSample> for HistoryPoint {
    fn from(sample: &RecorderSample) -> Self {
        Self {
            at_ms: sample.at_ms,
            memory_pct: sample.memory_pct,
            cpu_pct: sample.cpu_pct,
        }
    }
}

/// Resposta de `get_pressure_snapshot`: a última leitura e os últimos 10 min do gravador.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureSnapshot {
    pub view: Option<PressureView>,
    pub history: Vec<HistoryPoint>,
    /// "Antes da última parada": a parada inesperada encontrada ao abrir o app (AC-PG-49).
    pub last_stop: Option<LastStop>,
}

/// Decisões de uma leitura, sem relógio nem Windows: o laço entrega as leituras e o horário.
pub struct PressureMonitor {
    classifier: Classifier,
    tree_memory: TreeMemory,
    env: Box<dyn Environment + Send>,
    pub thresholds: Thresholds,
    pub play_root_pid: Option<u32>,
    pub dev_roots: Vec<PathBuf>,
    /// O freio está aplicado: condição da emergência de CPU.
    pub brake_applied: bool,
    /// A escada está esgotada no modo atual: com a memória subindo acima do crítico, vira emergência.
    pub ladder_exhausted: bool,
    rise: RiseTracker,
    /// A classificação da última leitura; `None` quando a leitura de memória e CPU falhou.
    pub classification: Option<Classification>,
}

impl PressureMonitor {
    pub fn new(env: Box<dyn Environment + Send>, play_root_pid: Option<u32>, dev_roots: Vec<PathBuf>) -> Self {
        Self {
            classifier: Classifier::default(),
            tree_memory: TreeMemory::default(),
            env,
            thresholds: Thresholds::default(),
            play_root_pid,
            dev_roots,
            brake_applied: false,
            ladder_exhausted: false,
            rise: RiseTracker::default(),
            classification: None,
        }
    }

    pub fn tick(&mut self, now_ms: u64, sample: Result<SystemSample, String>, table: Result<ProcessTable, String>) -> PressureView {
        let (sample_view, sample_error, classification) = match &sample {
            Ok(sample) => {
                let rising = self.rise.push(now_ms, sample.memory_pct(), self.thresholds.critical_pct);
                let classification: Classification = self.classifier.observe(
                    &Observation {
                        at_ms: now_ms,
                        memory_pct: sample.memory_pct(),
                        cpu_pct: sample.cpu_pct,
                        brake_applied: self.brake_applied,
                        ladder_exhausted_rising: self.ladder_exhausted && rising,
                    },
                    &self.thresholds,
                );
                (Some(SampleView::from(sample)), None, Some(classification))
            }
            Err(err) => (None, Some(err.clone()), None),
        };
        self.classification = classification;
        let (trees_view, processes_error) = match &table {
            Ok(table) => {
                let ctx = TreeContext {
                    now_ms,
                    play_root_pid: self.play_root_pid,
                    dev_roots: &self.dev_roots,
                };
                (trees::build(table, &ctx, self.env.as_mut(), &mut self.tree_memory), None)
            }
            Err(err) => (trees::TreesView::default(), Some(err.clone())),
        };
        PressureView {
            read_at_ms: now_ms,
            sample: sample_view,
            sample_error,
            memory_state: classification.map(|c| c.memory),
            cpu_state: classification.map(|c| c.cpu),
            cpu_high_since_ms: classification.and_then(|c| c.cpu_high_since_ms),
            episode_started_at_ms: classification.and_then(|c| c.episode_started_at_ms),
            play_open: trees_view.play_open,
            trees: trees_view.trees,
            outside: trees_view.outside,
            processes_error,
            thresholds: self.thresholds,
            braked_count: 0,
            away_mode: false,
            away: None,
            ladder: LadderView::default(),
            emergency: EmergencyView::default(),
            notices: Vec::new(),
            advisor: AdvisorView::default(),
            auto_clean: AutoCleanView::default(),
            recovery: Default::default(),
            process_bytes: table.as_ref().ok().map(|table| {
                table.processes.iter().filter(|p| p.pid != 0).map(|p| p.memory_bytes).sum()
            }),
        }
    }
}

/// A amostra do gravador: o sistema e as 5 árvores mais pesadas.
pub fn recorder_sample(view: &PressureView) -> Option<RecorderSample> {
    let sample = view.sample?;
    let mut heaviest: Vec<&WorkTree> = view.trees.iter().collect();
    heaviest.sort_by_key(|tree| std::cmp::Reverse(tree.memory_bytes));
    Some(RecorderSample {
        at_ms: view.read_at_ms,
        memory_pct: sample.memory_pct as f32,
        cpu_pct: sample.cpu_pct.unwrap_or(0.0) as f32,
        top: heaviest
            .into_iter()
            .take(recorder::TOP_TREES)
            .map(|tree| TreeSample {
                label: format!("{} · {}", tree.label, tree.project),
                memory_bytes: tree.memory_bytes,
            })
            .collect(),
    })
}
