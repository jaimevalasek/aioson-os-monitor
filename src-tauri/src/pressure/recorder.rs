//! Gravador de voo: os últimos 10 min de amostras (sistema e as 5 árvores mais pesadas) num anel de
//! tamanho fixo em disco, `pressure-recorder.bin`, com a marca de saída normal. Cada leitura grava
//! uma só posição do anel, então uma queda perde no máximo a leitura em curso. Ao abrir depois de
//! uma parada inesperada (sem a marca), os 10 min antes dela viram "Antes da última parada"
//! (`pressure-last-stop.json`, AC-PG-49), que a próxima gravação no anel não apaga.
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const RECORDER_FILE: &str = "pressure-recorder.bin";
pub const LAST_STOP_FILE: &str = "pressure-last-stop.json";
/// 10 min a cada 2 s.
pub const SLOTS: usize = 300;
pub const WINDOW_MS: u64 = 10 * 60_000;
pub const TOP_TREES: usize = 5;
const MAGIC: &[u8; 4] = b"CDFR";
const VERSION: u32 = 1;
const HEADER_BYTES: usize = 16;
const LABEL_BYTES: usize = 63;
const TREE_BYTES: usize = 8 + 1 + LABEL_BYTES;
const SLOT_BYTES: usize = 8 + 4 + 4 + TOP_TREES * TREE_BYTES;
/// Sincroniza com o disco a cada 15 leituras (30 s).
const SYNC_EVERY: u32 = 15;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeSample {
    pub label: String,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderSample {
    pub at_ms: u64,
    pub memory_pct: f32,
    pub cpu_pct: f32,
    pub top: Vec<TreeSample>,
}

/// O que estava no disco ao abrir: as amostras em ordem e se a última execução saiu normalmente.
#[derive(Debug, Clone, PartialEq)]
pub struct RecorderLoad {
    pub samples: Vec<RecorderSample>,
    pub previous_exit_clean: bool,
}

pub struct FlightRecorder {
    file: File,
    next: usize,
    since_sync: u32,
}

fn header(next: usize, clean: bool) -> [u8; HEADER_BYTES] {
    let mut bytes = [0u8; HEADER_BYTES];
    bytes[0..4].copy_from_slice(MAGIC);
    bytes[4..8].copy_from_slice(&VERSION.to_le_bytes());
    bytes[8..12].copy_from_slice(&(next as u32).to_le_bytes());
    bytes[12] = u8::from(clean);
    bytes
}

fn truncate_label(label: &str) -> &str {
    if label.len() <= LABEL_BYTES {
        return label;
    }
    let mut end = LABEL_BYTES;
    while !label.is_char_boundary(end) {
        end -= 1;
    }
    &label[..end]
}

fn encode(sample: &RecorderSample) -> [u8; SLOT_BYTES] {
    let mut bytes = [0u8; SLOT_BYTES];
    bytes[0..8].copy_from_slice(&sample.at_ms.to_le_bytes());
    bytes[8..12].copy_from_slice(&sample.memory_pct.to_le_bytes());
    bytes[12..16].copy_from_slice(&sample.cpu_pct.to_le_bytes());
    for (index, tree) in sample.top.iter().take(TOP_TREES).enumerate() {
        let base = 16 + index * TREE_BYTES;
        let label = truncate_label(&tree.label).as_bytes();
        bytes[base..base + 8].copy_from_slice(&tree.memory_bytes.to_le_bytes());
        bytes[base + 8] = label.len() as u8;
        bytes[base + 9..base + 9 + label.len()].copy_from_slice(label);
    }
    bytes
}

fn decode(bytes: &[u8]) -> Option<RecorderSample> {
    let at_ms = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
    if at_ms == 0 {
        return None;
    }
    let memory_pct = f32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let cpu_pct = f32::from_le_bytes(bytes[12..16].try_into().ok()?);
    let mut top = Vec::new();
    for index in 0..TOP_TREES {
        let base = 16 + index * TREE_BYTES;
        let len = usize::from(bytes[base + 8]).min(LABEL_BYTES);
        if len == 0 {
            continue;
        }
        let memory_bytes = u64::from_le_bytes(bytes[base..base + 8].try_into().ok()?);
        let label = String::from_utf8_lossy(&bytes[base + 9..base + 9 + len]).into_owned();
        top.push(TreeSample { label, memory_bytes });
    }
    Some(RecorderSample {
        at_ms,
        memory_pct,
        cpu_pct,
        top,
    })
}

fn read_existing(file: &mut File) -> Option<(usize, bool, Vec<RecorderSample>)> {
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(0)).ok()?;
    file.read_to_end(&mut bytes).ok()?;
    if bytes.len() != HEADER_BYTES + SLOTS * SLOT_BYTES || &bytes[0..4] != MAGIC {
        return None;
    }
    if u32::from_le_bytes(bytes[4..8].try_into().ok()?) != VERSION {
        return None;
    }
    let next = (u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize) % SLOTS;
    let clean = bytes[12] == 1;
    let mut samples: Vec<RecorderSample> = bytes[HEADER_BYTES..].chunks_exact(SLOT_BYTES).filter_map(decode).collect();
    samples.sort_by_key(|sample| sample.at_ms);
    Some((next, clean, samples))
}

impl FlightRecorder {
    /// Abre (ou cria) o anel. Um arquivo ilegível é recriado vazio. A marca de saída normal é
    /// lida e desfeita: ela só volta a valer quando o app sair normalmente.
    pub fn open(dir: &Path) -> io::Result<(Self, RecorderLoad)> {
        std::fs::create_dir_all(dir)?;
        let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join(RECORDER_FILE))?;
        let (next, previous_exit_clean, samples) = match read_existing(&mut file) {
            Some(found) => found,
            None => {
                file.set_len(0)?;
                file.seek(SeekFrom::Start(0))?;
                file.write_all(&header(0, true))?;
                file.write_all(&vec![0u8; SLOTS * SLOT_BYTES])?;
                (0, true, Vec::new())
            }
        };
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header(next, false))?;
        file.sync_data()?;
        let recorder = Self { file, next, since_sync: 0 };
        Ok((recorder, RecorderLoad { samples, previous_exit_clean }))
    }

    /// Grava uma amostra na próxima posição do anel.
    pub fn record(&mut self, sample: &RecorderSample) -> io::Result<()> {
        let offset = HEADER_BYTES + self.next * SLOT_BYTES;
        self.file.seek(SeekFrom::Start(offset as u64))?;
        self.file.write_all(&encode(sample))?;
        self.next = (self.next + 1) % SLOTS;
        self.file.seek(SeekFrom::Start(8))?;
        self.file.write_all(&(self.next as u32).to_le_bytes())?;
        self.since_sync += 1;
        if self.since_sync >= SYNC_EVERY {
            self.since_sync = 0;
            self.file.sync_data()?;
        }
        Ok(())
    }

    /// Marca de saída normal (`RunEvent::Exit`).
    pub fn mark_clean_exit(&mut self) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header(self.next, true))?;
        self.file.sync_data()
    }
}

/// Amostras dos últimos 10 min antes de `now_ms`, em ordem.
pub fn window(samples: &[RecorderSample], now_ms: u64) -> Vec<RecorderSample> {
    samples
        .iter()
        .filter(|sample| sample.at_ms <= now_ms && now_ms - sample.at_ms <= WINDOW_MS)
        .cloned()
        .collect()
}

/// Quem parou: o app sozinho ou o Windows inteiro (reinício, queda de energia, tela azul).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StopKind {
    App,
    Windows,
}

/// "Antes da última parada": os 10 min antes de uma parada inesperada e a amostra do pico.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastStop {
    /// A última amostra gravada antes da parada.
    pub stopped_at_ms: u64,
    /// Quando o app abriu de novo e encontrou o anel sem a marca de saída normal.
    pub detected_at_ms: u64,
    pub kind: StopKind,
    pub samples: Vec<RecorderSample>,
    /// A amostra com mais memória na janela (o que estava no pico).
    pub peak: RecorderSample,
}

/// A parada inesperada que o anel aberto revela: sem a marca de saída normal e com amostras. O
/// Windows parou quando ele iniciou depois da última amostra (`booted_at_ms`); senão, foi o app.
pub fn last_stop(load: &RecorderLoad, now_ms: u64, booted_at_ms: u64) -> Option<LastStop> {
    if load.previous_exit_clean {
        return None;
    }
    let last = load.samples.iter().max_by_key(|sample| sample.at_ms)?;
    let samples = window(&load.samples, last.at_ms);
    let peak = samples.iter().max_by(|a, b| a.memory_pct.total_cmp(&b.memory_pct))?.clone();
    Some(LastStop {
        stopped_at_ms: last.at_ms,
        detected_at_ms: now_ms,
        kind: if booted_at_ms > last.at_ms { StopKind::Windows } else { StopKind::App },
        samples,
        peak,
    })
}

pub fn save_last_stop(dir: &Path, stop: &LastStop) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{LAST_STOP_FILE}.tmp"));
    fs::write(&temp, serde_json::to_vec(stop).map_err(io::Error::other)?)?;
    fs::rename(&temp, dir.join(LAST_STOP_FILE))
}

/// A última parada gravada; ilegível ou ausente, nenhuma.
pub fn load_last_stop(dir: &Path) -> Option<LastStop> {
    serde_json::from_slice(&fs::read(dir.join(LAST_STOP_FILE)).ok()?).ok()
}
