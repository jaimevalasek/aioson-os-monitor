//! Diário das ações de pressão na pasta de dados (RULE-07, AC-PG-17): cada processo freado ou
//! pausado e cada teto de CPU ficam gravados e sincronizados no disco **antes** da ação, com a
//! prioridade que o processo tinha, o teto da pausa ou o nome do job do teto. Se o app morrer à
//! força (`panic = "abort"`, Gerenciador de Tarefas), a próxima abertura retoma as pausas, devolve as
//! prioridades, tira o Efficiency mode e tira os tetos pelo nome; ao sair normalmente, o app faz o
//! mesmo antes de fechar.
//!
//! O arquivo guarda só o que está aplicado agora (uma linha por processo) e é regravado inteiro a
//! cada mudança, por arquivo temporário sincronizado e troca: nunca fica uma linha pela metade.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::control::{ControlError, Priority, ProcessControl, ProcessKey};

pub const JOURNAL_FILE: &str = "pressure-actions.jsonl";

/// Nível do freio num processo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrakeLevel {
    /// Freio preventivo: prioridade abaixo do normal, sem Efficiency mode.
    Preventive,
    /// Degrau 1 ou "Frear": prioridade abaixo do normal e Efficiency mode.
    Brake,
}

/// Um processo com freio aplicado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub key: ProcessKey,
    /// A prioridade que o processo tinha antes do freio, devolvida ao desfazer.
    pub original: Priority,
    pub level: BrakeLevel,
    pub at_ms: u64,
}

/// Um processo pausado (degrau 2 ou "Pausar"): retomado ao fim da pausa, ao iniciar e ao sair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PauseEntry {
    pub key: ProcessKey,
    /// A árvore pausada (`{pid}-{criação}` da raiz).
    pub tree_id: String,
    pub paused_at_ms: u64,
    /// O teto da pausa (RULE-07): retomada no máximo aqui.
    pub until_ms: u64,
}

/// Um teto de CPU (emergência de CPU): tirado ao fim, ao iniciar e ao sair, reaberto pelo nome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapEntry {
    /// A raiz da árvore limitada.
    pub key: ProcessKey,
    pub tree_id: String,
    /// `Local\CleanDev-cpucap-{pid}-{criação}`.
    pub job_name: String,
    pub capped_at_ms: u64,
}

/// Uma linha do arquivo: pausa, teto ou freio. Cada uma tem um campo que só ela tem (`pausedAtMs`,
/// `jobName`, `original`), na ordem em que são tentadas.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
enum Line {
    Pause(PauseEntry),
    Cap(CapEntry),
    Brake(JournalEntry),
}

pub fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join(JOURNAL_FILE)
}

/// O que está aplicado agora, espelhado no disco.
#[derive(Debug)]
pub struct ActionJournal {
    path: PathBuf,
    entries: BTreeMap<ProcessKey, JournalEntry>,
    pauses: BTreeMap<ProcessKey, PauseEntry>,
    caps: BTreeMap<ProcessKey, CapEntry>,
}

fn read_lines(path: &Path) -> Vec<Line> {
    let Ok(file) = File::open(path) else { return Vec::new() };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(&line).ok())
        .collect()
}

/// Os freios legíveis de um diário; o que não dá para ler é ignorado.
pub fn read_entries(path: &Path) -> Vec<JournalEntry> {
    read_lines(path)
        .into_iter()
        .filter_map(|line| match line {
            Line::Brake(entry) => Some(entry),
            _ => None,
        })
        .collect()
}

/// Os tetos de CPU legíveis de um diário.
pub fn read_caps(path: &Path) -> Vec<CapEntry> {
    read_lines(path)
        .into_iter()
        .filter_map(|line| match line {
            Line::Cap(entry) => Some(entry),
            _ => None,
        })
        .collect()
}

/// As pausas legíveis de um diário.
pub fn read_pauses(path: &Path) -> Vec<PauseEntry> {
    read_lines(path)
        .into_iter()
        .filter_map(|line| match line {
            Line::Pause(entry) => Some(entry),
            _ => None,
        })
        .collect()
}

impl ActionJournal {
    /// Diário vazio em memória; o arquivo só é escrito na primeira ação.
    pub fn new(data_dir: &Path) -> Self {
        Self { path: journal_path(data_dir), entries: BTreeMap::new(), pauses: BTreeMap::new(), caps: BTreeMap::new() }
    }

    pub fn entries(&self) -> impl Iterator<Item = &JournalEntry> {
        self.entries.values()
    }

    pub fn get(&self, key: &ProcessKey) -> Option<&JournalEntry> {
        self.entries.get(key)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.pauses.is_empty() && self.caps.is_empty()
    }

    pub fn caps(&self) -> impl Iterator<Item = &CapEntry> {
        self.caps.values()
    }

    /// Grava (e sincroniza) o teto antes de criar o job.
    pub fn record_cap(&mut self, entry: CapEntry) -> io::Result<()> {
        let key = entry.key;
        let previous = self.caps.insert(key, entry);
        if let Err(err) = self.persist() {
            match previous {
                Some(previous) => self.caps.insert(key, previous),
                None => self.caps.remove(&key),
            };
            return Err(err);
        }
        Ok(())
    }

    /// Tira o teto depois que o controle de CPU foi zerado (ou o processo terminou).
    pub fn forget_cap(&mut self, key: &ProcessKey) -> io::Result<()> {
        if self.caps.remove(key).is_some() {
            self.persist()?;
        }
        Ok(())
    }

    pub fn pauses(&self) -> impl Iterator<Item = &PauseEntry> {
        self.pauses.values()
    }

    pub fn pause(&self, key: &ProcessKey) -> Option<&PauseEntry> {
        self.pauses.get(key)
    }

    /// Grava (e sincroniza) a pausa antes de suspender o processo.
    pub fn record_pause(&mut self, entry: PauseEntry) -> io::Result<()> {
        let key = entry.key;
        let previous = self.pauses.insert(key, entry);
        if let Err(err) = self.persist() {
            match previous {
                Some(previous) => self.pauses.insert(key, previous),
                None => self.pauses.remove(&key),
            };
            return Err(err);
        }
        Ok(())
    }

    /// Tira a pausa depois que o processo foi retomado (ou terminou).
    pub fn forget_pause(&mut self, key: &ProcessKey) -> io::Result<()> {
        if self.pauses.remove(key).is_some() {
            self.persist()?;
        }
        Ok(())
    }

    /// Grava (e sincroniza) a entrada antes de a ação acontecer.
    pub fn record(&mut self, entry: JournalEntry) -> io::Result<()> {
        let previous = self.entries.insert(entry.key, entry);
        if let Err(err) = self.persist() {
            // Sem diário no disco, a ação não acontece: volta ao que era.
            match previous {
                Some(previous) => self.entries.insert(entry.key, previous),
                None => self.entries.remove(&entry.key),
            };
            return Err(err);
        }
        Ok(())
    }

    /// Tira a entrada depois que a ação foi desfeita (ou o processo terminou).
    pub fn forget(&mut self, key: &ProcessKey) -> io::Result<()> {
        if self.entries.remove(key).is_some() {
            self.persist()?;
        }
        Ok(())
    }

    fn persist(&self) -> io::Result<()> {
        if self.is_empty() {
            return match fs::remove_file(&self.path) {
                Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
                _ => Ok(()),
            };
        }
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temp = self.path.with_extension("jsonl.tmp");
        let mut file = File::create(&temp)?;
        let pauses = self.pauses.values().cloned().map(Line::Pause);
        let caps = self.caps.values().cloned().map(Line::Cap);
        let brakes = self.entries.values().copied().map(Line::Brake);
        for entry in pauses.chain(caps).chain(brakes) {
            let mut line = serde_json::to_string(&entry).map_err(io::Error::other)?;
            line.push('\n');
            file.write_all(line.as_bytes())?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &self.path)
    }
}

/// O resultado de desfazer uma entrada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restored {
    pub entry: JournalEntry,
    /// `None`: prioridade devolvida. Um alvo que terminou ou mudou também conta como desfeito.
    pub error: Option<ControlError>,
}

/// Devolve a prioridade que o processo tinha e, no freio, devolve o Efficiency mode ao Windows.
pub fn undo(control: &dyn ProcessControl, entry: &JournalEntry) -> Option<ControlError> {
    if entry.level == BrakeLevel::Brake
        && let Err(err) = control.set_efficiency(entry.key, false)
        && err.is_target_lost()
    {
        return None;
    }
    match control.set_priority(entry.key, entry.original) {
        Ok(()) => None,
        Err(err) if err.is_target_lost() => None,
        Err(err) => Some(err),
    }
}

/// Retoma um processo pausado. Um alvo que terminou ou mudou conta como retomado.
pub fn resume(control: &dyn ProcessControl, entry: &PauseEntry) -> Option<ControlError> {
    match control.resume(entry.key) {
        Ok(()) => None,
        Err(err) if err.is_target_lost() => None,
        Err(err) => Some(err),
    }
}

/// O resultado de retomar uma pausa do diário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumed {
    pub entry: PauseEntry,
    pub error: Option<ControlError>,
}

/// Retoma todas as pausas do diário (ao iniciar e ao sair).
pub fn resume_all(control: &dyn ProcessControl, journal: &mut ActionJournal) -> Vec<Resumed> {
    let pauses: Vec<PauseEntry> = journal.pauses().cloned().collect();
    pauses
        .into_iter()
        .map(|entry| {
            let error = resume(control, &entry);
            let _ = journal.forget_pause(&entry.key);
            Resumed { entry, error }
        })
        .collect()
}

/// Desfaz tudo o que o diário tem e esvazia o arquivo: ao iniciar (o que uma queda deixou) e ao
/// sair. As pausas são retomadas antes (ver [`resume_all`]); uma entrada que não dá para desfazer
/// sai do diário assim mesmo e volta no resultado.
pub fn undo_all(control: &dyn ProcessControl, journal: &mut ActionJournal) -> Vec<Restored> {
    let entries: Vec<JournalEntry> = journal.entries().copied().collect();
    entries
        .into_iter()
        .map(|entry| {
            let error = undo(control, &entry);
            let _ = journal.forget(&entry.key);
            Restored { entry, error }
        })
        .collect()
}

/// O resultado de tirar um teto de CPU do diário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uncapped {
    pub entry: CapEntry,
    pub error: Option<ControlError>,
}

/// Tira todos os tetos de CPU do diário pelo nome do job (ao iniciar e ao sair).
pub fn uncap_all(control: &dyn ProcessControl, journal: &mut ActionJournal) -> Vec<Uncapped> {
    let caps: Vec<CapEntry> = journal.caps().cloned().collect();
    caps.into_iter()
        .map(|entry| {
            let error = control.release_cap(&entry.job_name).err().filter(|err| !err.is_target_lost());
            let _ = journal.forget_cap(&entry.key);
            Uncapped { entry, error }
        })
        .collect()
}

/// O que a recuperação fez: pausas retomadas, tetos tirados e freios desfeitos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recovered {
    pub resumed: Vec<Resumed>,
    pub uncapped: Vec<Uncapped>,
    pub restored: Vec<Restored>,
}

/// Retoma as pausas, tira os tetos e desfaz os freios do diário (início e saída do app).
pub fn release_all(control: &dyn ProcessControl, journal: &mut ActionJournal) -> Recovered {
    let resumed = resume_all(control, journal);
    let uncapped = uncap_all(control, journal);
    let restored = undo_all(control, journal);
    Recovered { resumed, uncapped, restored }
}

/// Recuperação ao iniciar (BR-15): retoma e desfaz o que uma parada do app deixou no arquivo.
pub fn recover(control: &dyn ProcessControl, data_dir: &Path) -> Recovered {
    let path = journal_path(data_dir);
    let mut journal = ActionJournal::new(data_dir);
    for line in read_lines(&path) {
        match line {
            Line::Brake(entry) => {
                journal.entries.insert(entry.key, entry);
            }
            Line::Pause(entry) => {
                journal.pauses.insert(entry.key, entry);
            }
            Line::Cap(entry) => {
                journal.caps.insert(entry.key, entry);
            }
        }
    }
    let restored = release_all(control, &mut journal);
    // Um arquivo só com linhas ilegíveis também sai: não há o que desfazer nele.
    let _ = fs::remove_file(&path);
    restored
}
