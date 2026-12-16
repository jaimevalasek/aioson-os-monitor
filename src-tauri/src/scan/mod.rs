//! Varredura por regras (CAP-scan): percorre as raízes (`C:\dev` por padrão) e os locais do
//! catálogo, e devolve os candidatos com tamanho, idade, regra, categoria, projeto e sinal de ativo.
pub mod catalog;
pub mod catalog_extended;
pub mod evidence;
pub mod locations;
pub mod project;
pub mod protect;
pub mod residues;
pub mod service;
pub mod walker;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::ai::{AiReview, AiReviewState, Recommendation};
use crate::i18n;
use crate::settings::Settings;
use catalog::{Category, DirFacts, RuleInfo};
pub use locations::{DockerDisk, Locations};
use project::{ProjectIndex, ProjectInfo};
use protect::Protector;
use walker::{DirEntry, LinkTracker, Measure, MeasureOptions};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub id: String,
    pub rule: &'static str,
    /// Categoria em vigor: a da regra, ou `protected` quando algum caminho protege o item.
    pub category: Category,
    pub rule_category: Category,
    /// Pasta do item; nos itens agregados, a pasta do local (com `label` dizendo o recorte).
    pub path: String,
    pub label: Option<String>,
    /// Caminhos que a execução do lote vai tratar (só as entradas desta varredura, RULE-05).
    #[serde(skip)]
    pub entries: Vec<PathBuf>,
    #[serde(skip)]
    pub(crate) entry_stamps: Vec<Option<walker::EntryStamp>>,
    pub entry_count: usize,
    pub size_bytes: u64,
    /// Tamanho total do local, quando o item libera só parte dele (store do pnpm).
    pub total_bytes: Option<u64>,
    pub newest_ms: Option<i64>,
    pub older_than_days: Option<u32>,
    pub project: Option<ProjectInfo>,
    pub is_active: bool,
    /// Motivo da proteção em vigor (`None` quando o item pode ser marcado).
    pub protection: Option<String>,
    /// Proteção vinda da própria varredura (regra protegida ou contenção), sem os caminhos do usuário.
    #[serde(skip)]
    pub scan_protection: Option<String>,
    /// A proteção vem só dos caminhos do usuário (removível em Configurações; as embutidas não são).
    pub is_user_protected: bool,
    pub is_recommended: bool,
    pub unread_count: u32,
    pub via: Option<&'static str>,
    /// Revisão da IA (`None` sem IA, antes da resposta ou fora do limite por chamada).
    pub review: Option<AiReview>,
    pub residue: Option<residues::Residue>,
}

/// Id estável do item (FNV-1a de regra e caminho).
fn candidate_id(rule: &str, path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in rule.bytes().chain([0]).chain(path.to_lowercase().bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

impl Candidate {
    pub fn new(rule: &'static str, path: &Path, entries: Vec<PathBuf>, measure: &Measure) -> Self {
        let info = catalog::rule(rule);
        let scan_protection = if info.category == Category::Protected {
            Some(info.explanation())
        } else {
            measure
                .protected_hit
                .as_ref()
                .map(|(hit, why)| protect::containment_reason(path, hit, why))
        };
        let path_text = path.display().to_string();
        Self {
            id: candidate_id(rule, &path_text),
            rule,
            category: info.category,
            rule_category: info.category,
            path: path_text,
            label: None,
            entry_count: entries.len(),
            entry_stamps: entries.iter().map(|path| walker::entry_stamp(path)).collect(),
            entries,
            size_bytes: measure.bytes,
            total_bytes: None,
            newest_ms: measure.newest_ms,
            older_than_days: None,
            project: None,
            is_active: false,
            protection: None,
            scan_protection,
            is_user_protected: false,
            is_recommended: false,
            unread_count: measure.unread,
            via: info.via,
            review: None,
            residue: None,
        }
    }

    /// Itens apagados por comando oficial ou com elevação não têm quarentena (RULE-02: rebaixar vira manter).
    pub fn can_quarantine(&self) -> bool {
        self.via.is_none() && self.rule != catalog::WINDOWS_TEMP
    }

    /// A IA rebaixou o item de apagar de vez para a quarentena (AC-53).
    pub fn is_demoted_by_ai(&self) -> bool {
        self.rule_category == Category::Regenerable
            && self.review.as_ref().is_some_and(|review| review.applied == Recommendation::Quarantine)
    }

    /// A IA recomendou manter: o item sai da pré-seleção e continua marcável (AC-53).
    pub fn is_kept_by_ai(&self) -> bool {
        self.review.as_ref().is_some_and(|review| review.applied == Recommendation::Keep)
    }

    pub fn with_label(mut self, label: String) -> Self {
        self.label = Some(label);
        self
    }
}

/// Aplica a proteção em vigor (varredura + caminhos do usuário), o rebaixamento da IA e a
/// pré-seleção (AC-10, AC-21, AC-53): só vem marcado o regenerável de projeto inativo que não está
/// protegido e que a IA não mandou manter; o rebaixado pela IA vai para a quarentena.
pub fn apply_protection(candidates: &mut [Candidate], user_paths: &[String]) {
    for candidate in candidates {
        let user = if candidate.rule_category == Category::Protected {
            None
        } else {
            protect::user_protection(Path::new(&candidate.path), user_paths)
        };
        candidate.is_user_protected = candidate.scan_protection.is_none() && user.is_some();
        candidate.protection = candidate.scan_protection.clone().or(user);
        candidate.category = if candidate.protection.is_some() {
            Category::Protected
        } else if candidate.is_demoted_by_ai() {
            Category::Uncertain
        } else {
            candidate.rule_category
        };
        candidate.is_recommended = candidate.protection.is_none()
            && candidate.rule_category == Category::Regenerable
            && !residues::is_residue(candidate.rule)
            && !candidate.is_active
            && !candidate.is_kept_by_ai();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnreadLocation {
    pub path: String,
    pub reason: String,
}

impl UnreadLocation {
    fn from_error(path: &Path, err: &io::Error) -> Self {
        let reason = match err.kind() {
            io::ErrorKind::PermissionDenied => i18n::t("scan.unread.permission_denied"),
            io::ErrorKind::NotFound => i18n::t("scan.unread.not_found"),
            _ => i18n::t_with("scan.unread.unreadable", &[("err", err)]),
        };
        Self { path: path.display().to_string(), reason }
    }
}

/// O que pediu a análise: o Histórico mostra o gatilho de cada lote (AC-33).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanTrigger {
    /// "Analisar agora".
    #[default]
    Manual,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub started_at_ms: i64,
    pub trigger: ScanTrigger,
    pub duration_ms: u64,
    pub roots: Vec<String>,
    pub candidates: Vec<Candidate>,
    /// Locais não lidos (sem permissão, inexistentes ou raízes recusadas pela RULE-14).
    pub unread: Vec<UnreadLocation>,
    pub docker_disk: Option<DockerDisk>,
    pub rules: &'static [RuleInfo],
    pub active_project_days: u32,
    /// Revisão por IA da lista: começa depois da varredura e chega depois da lista (AC-17).
    pub ai: AiReviewState,
}

/// Tudo o que a varredura precisa saber, sem ler o ambiente: os testes montam o seu.
#[derive(Debug, Clone)]
pub struct ScanContext {
    pub locations: Locations,
    pub roots: Vec<String>,
    pub protected_paths: Vec<String>,
    pub active_project_days: u32,
    pub now_ms: i64,
}

impl ScanContext {
    pub fn from_settings(settings: &Settings, now_ms: i64) -> Result<Self, String> {
        Ok(Self {
            locations: Locations::from_env()?,
            roots: settings.scan_roots.clone(),
            protected_paths: settings.protected_paths.clone(),
            active_project_days: settings.active_project_days,
            now_ms,
        })
    }
}

/// Recebe o andamento da varredura (a interface mostra o progresso por evento).
pub trait ScanObserver {
    fn unit(&mut self, _done: usize, _total: usize, _label: &str) {}
    fn dir(&mut self, _path: &Path) {}
}

pub struct SilentObserver;
impl ScanObserver for SilentObserver {}

/// Estado de trabalho compartilhado pelos coletores durante uma varredura.
pub struct Work<'a> {
    tracker: LinkTracker,
    protector: Protector,
    unread: Vec<UnreadLocation>,
    observer: &'a mut dyn ScanObserver,
    now_ms: i64,
}

impl Work<'_> {
    pub fn measure(&mut self, path: &Path, is_store: bool) -> Measure {
        let protector = &self.protector;
        let probe = |p: &Path, e: &DirEntry| protector.probe_reason(p, e);
        let options = MeasureOptions { probe: Some(&probe), is_store };
        let observer = &mut *self.observer;
        walker::measure(path, &mut self.tracker, &options, &mut |dir| observer.dir(dir))
    }

    pub fn measure_entry(&mut self, parent: &Path, entry: &DirEntry) -> Measure {
        let protector = &self.protector;
        let probe = |p: &Path, e: &DirEntry| protector.probe_reason(p, e);
        let options = MeasureOptions { probe: Some(&probe), is_store: false };
        let observer = &mut *self.observer;
        walker::measure_entry(parent, entry, &mut self.tracker, &options, &mut |dir| observer.dir(dir))
    }

    /// Lista uma pasta; se não der, registra o local como não lido (AC-13) e segue.
    pub fn list(&mut self, dir: &Path) -> Option<Vec<DirEntry>> {
        match walker::read_dir(dir) {
            Ok(entries) => Some(entries),
            Err(err) => {
                self.unread.push(UnreadLocation::from_error(dir, &err));
                None
            }
        }
    }
}

/// RULE-14: raiz no C:, fora das pastas do Windows, de programas, de dados de apps e dos locais
/// do catálogo, sem sobrepor outra raiz. As recusadas aparecem como não lidas, com o motivo.
pub fn validate_roots(roots: &[String], locations: &Locations) -> (Vec<PathBuf>, Vec<UnreadLocation>) {
    let mut forbidden: Vec<String> = locations
        .forbidden_root_dirs()
        .iter()
        .map(|d| protect::normalize(&d.to_string_lossy()))
        .collect();
    forbidden.extend(locations.forbidden_extended_dirs().iter().map(|d| protect::normalize(&d.to_string_lossy())));
    let mut accepted: Vec<(String, PathBuf)> = Vec::new();
    let mut refused = Vec::new();
    for raw in roots {
        let normalized = protect::normalize(raw);
        if normalized.is_empty() {
            continue;
        }
        let path = PathBuf::from(raw.trim().replace('/', "\\"));
        let overlaps = |a: &str, b: &str| protect::is_within(a, b) || protect::is_within(b, a);
        let reason = if !normalized.starts_with(r"c:\") {
            Some("scan.root.not_on_c")
        } else if forbidden.iter().any(|f| overlaps(&normalized, f)) {
            Some("scan.root.forbidden")
        } else if accepted.iter().any(|(other, _)| overlaps(&normalized, other)) {
            Some("scan.root.overlaps")
        } else if walker::is_link(&path) {
            Some("scan.root.is_link")
        } else if !path.is_dir() {
            Some("scan.root.missing")
        } else {
            None
        };
        match reason {
            Some(key) => refused.push(UnreadLocation { path: path.display().to_string(), reason: i18n::t(key) }),
            None => accepted.push((normalized, path)),
        }
    }
    (accepted.into_iter().map(|(_, path)| path).collect(), refused)
}

/// Candidato de projeto à espera do projeto resolvido no fim da varredura.
struct ProjectCandidate {
    index: usize,
    parent: PathBuf,
    root: PathBuf,
}

/// Percurso das raízes: aplica as regras de projeto, não entra em candidatos (candidato dentro de
/// candidato não aparece), em `.git`, em `node_modules` nem em pastas de extensão (RULE-14).
struct RootWalk<'w, 'o> {
    work: &'w mut Work<'o>,
    index: ProjectIndex,
    candidates: Vec<Candidate>,
    pending: Vec<ProjectCandidate>,
    channels: Vec<String>,
    unit_done: usize,
    unit_total: usize,
}

impl RootWalk<'_, '_> {
    fn visit(&mut self, root: &Path, dir: &Path, entries: &[DirEntry], in_project_above: bool) -> Option<i64> {
        let facts = DirFacts::from_entries(entries);
        self.index.record_dir(dir, &facts);
        if let Some(file) = facts.toolchain_file
            && let Ok(text) = fs::read_to_string(dir.join(file))
            && let Some(channel) = catalog::parse_toolchain_channel(&text)
        {
            self.channels.push(channel);
        }
        let in_project = in_project_above || facts.is_project_root();
        let mut newest = None;
        for entry in entries {
            if entry.is_link() {
                continue;
            }
            if !entry.is_dir() {
                newest = walker::newest(newest, Some(entry.modified_ms));
                continue;
            }
            let child = dir.join(&entry.name);
            if dir == root {
                self.unit_done += 1;
                let label = child.display().to_string();
                self.work.observer.unit(self.unit_done, self.unit_total, &label);
            }
            if let Some(rule) = catalog::match_project_dir(dir, entry, &facts, in_project) {
                let measure = self.work.measure(&child, false);
                self.pending.push(ProjectCandidate { index: self.candidates.len(), parent: dir.to_path_buf(), root: root.to_path_buf() });
                self.candidates.push(Candidate::new(rule, &child, vec![child.clone()], &measure));
                continue;
            }
            let name = entry.name_str().unwrap_or_default();
            if entry.name_is(".git") || entry.name_is("node_modules") || catalog::is_extension_dir(dir, name) {
                continue;
            }
            self.work.observer.dir(&child);
            if let Some(children) = self.work.list(&child) {
                newest = walker::newest(newest, self.visit(root, &child, &children, in_project));
            }
        }
        self.index.record_newest(dir, newest);
        newest
    }
}

fn epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Roda a varredura inteira. Nunca falha: o que não pôde ser lido vai para `unread`.
pub fn run_scan(context: &ScanContext, observer: &mut dyn ScanObserver) -> ScanReport {
    let started = Instant::now();
    let started_at_ms = epoch_ms();
    let locations = &context.locations;
    let mut work = Work {
        tracker: LinkTracker::default(),
        protector: Protector::new(&locations.claude_home, &locations.codex_home, &context.protected_paths),
        unread: Vec::new(),
        observer,
        now_ms: context.now_ms,
    };
    let (roots, refused) = validate_roots(&context.roots, locations);
    work.unread.extend(refused);
    let listings: Vec<(PathBuf, Vec<DirEntry>)> = roots
        .iter()
        .filter_map(|root| work.list(root).map(|entries| (root.clone(), entries)))
        .collect();
    const LOCATION_UNITS: usize = 9;
    let root_units: usize = listings
        .iter()
        .map(|(_, entries)| entries.iter().filter(|e| e.is_dir() && !e.is_link()).count())
        .sum();
    let unit_total = 1 + root_units + LOCATION_UNITS;

    work.observer.unit(0, unit_total, &locations.pnpm_store.display().to_string());
    let mut candidates: Vec<Candidate> = locations::pnpm_store(&mut work, locations).into_iter().collect();

    let mut walk = RootWalk {
        work: &mut work,
        index: ProjectIndex::default(),
        candidates: Vec::new(),
        pending: Vec::new(),
        channels: Vec::new(),
        unit_done: 1,
        unit_total,
    };
    for (root, entries) in &listings {
        walk.visit(root, root, entries, false);
    }
    let RootWalk { mut index, candidates: mut project_candidates, pending, channels, unit_done, .. } = walk;
    for item in pending {
        let info = index.resolve(&item.parent, &item.root, context.now_ms, context.active_project_days);
        let candidate = &mut project_candidates[item.index];
        candidate.is_active = info.is_active;
        candidate.project = Some(info);
    }
    candidates.extend(project_candidates);

    let mut done = unit_done;
    let mut step = |work: &mut Work<'_>, label: &Path| {
        work.observer.unit(done, unit_total, &label.display().to_string());
        done += 1;
    };
    step(&mut work, &locations.playwright_dir);
    candidates.extend(locations::playwright_browsers(&mut work, locations));
    step(&mut work, &locations.cargo_home);
    candidates.extend(locations::cargo_registry(&mut work, locations));
    step(&mut work, &locations.rustup_home);
    candidates.extend(locations::rustup_old_toolchains(&mut work, locations, &channels));
    step(&mut work, &locations.user_temp);
    candidates.extend(locations::user_temp(&mut work, locations));
    step(&mut work, &locations.windows_dir);
    candidates.extend(locations::windows_temp(&mut work, locations));
    step(&mut work, &locations.codex_home);
    candidates.extend(locations::codex_sessions(&mut work, locations));
    step(&mut work, &locations.claude_home);
    candidates.extend(locations::claude_transcripts(&mut work, locations));
    step(&mut work, &locations.local_app_data);
    candidates.extend(catalog_extended::collect(&mut work, locations));
    step(&mut work, &locations.app_data.join("Docker"));
    let docker_disk = locations::docker_disk(locations);
    work.observer.unit(unit_total, unit_total, "");

    // O store só sabe o que é "sem uso" depois que todos os node_modules foram medidos.
    let unreferenced = work.tracker.unreferenced_store_bytes();
    for candidate in candidates.iter_mut().filter(|c| c.rule == catalog::PNPM_STORE) {
        candidate.size_bytes = unreferenced;
    }
    // Item vazio não libera nada; a pasta criada por engano e o protegido aparecem mesmo assim.
    candidates.retain(|c| c.size_bytes > 0 || c.rule_category != Category::Regenerable);
    residues::collect(&mut work, locations, context.active_project_days, &mut candidates);
    apply_protection(&mut candidates, &context.protected_paths);
    candidates.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes).then_with(|| a.path.cmp(&b.path)));

    ScanReport {
        started_at_ms,
        trigger: ScanTrigger::Manual,
        duration_ms: started.elapsed().as_millis() as u64,
        roots: roots.iter().map(|r| r.display().to_string()).collect(),
        candidates,
        unread: work.unread,
        docker_disk,
        rules: catalog::all_rules(),
        active_project_days: context.active_project_days,
        ai: AiReviewState::default(),
    }
}
