//! Modo ausente (CAP-away-mode): "Estou saindo…" liga o modo por 2, 4 ou 8 h ou até a volta do dono.
//!
//! - **Persistência:** `away.json` é gravado (temporário + renomear) antes de o modo valer, e o fim
//!   vem do horário gravado; reiniciar o app ou o Windows antes do fim volta com o modo ligado
//!   (AC-PG-37). Arquivo ilegível vale como desligado.
//! - **Fim:** pela duração (o fim é o horário marcado, mesmo com o app fechado) ou por "Desligar".
//! - **Volta:** teclado ou mouse depois de 10 min ociosos (`GetLastInputInfo`) marcam a volta, e a
//!   interface abre "Enquanto você estava fora" (BR-16, AC-PG-38).
//! - **Autoridade:** quem lê [`AwayMode::is_on`] é a escada e a emergência (AC-PG-36, RULE-05); este
//!   módulo só guarda o modo e o que aconteceu na ausência (episódios e paradas).
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::recorder::{LastStop, StopKind};

pub const AWAY_FILE: &str = "away.json";
pub const AWAY_VERSION: u32 = 1;
/// Teclado ou mouse depois de 10 min ociosos contam como volta (BR-16).
pub const RETURN_IDLE_MS: u64 = 10 * 60_000;
const HOUR_MS: u64 = 60 * 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AwayDuration {
    Hours2,
    Hours4,
    Hours8,
    UntilReturn,
}

impl AwayDuration {
    /// A duração; "até eu voltar" não tem fim marcado.
    pub fn length_ms(self) -> Option<u64> {
        match self {
            Self::Hours2 => Some(2 * HOUR_MS),
            Self::Hours4 => Some(4 * HOUR_MS),
            Self::Hours8 => Some(8 * HOUR_MS),
            Self::UntilReturn => None,
        }
    }
}

/// Como o modo terminou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AwayEnd {
    /// "Desligar" (faixa, Saúde, bandeja ou a volta).
    Owner,
    /// Chegou o fim da duração.
    Duration,
}

/// Uma parada inesperada do app ou do Windows com o modo ligado.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AwayStop {
    pub stopped_at_ms: u64,
    /// Quando o app voltou (e o modo com ele).
    pub resumed_at_ms: u64,
    pub kind: StopKind,
    /// A memória mais alta nos 10 min antes da parada.
    pub peak_memory_pct: f32,
}

/// A ausência mais recente, ligada ou terminada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AwaySession {
    pub started_at_ms: u64,
    pub duration: AwayDuration,
    /// O fim marcado; `None` em "até eu voltar".
    pub until_ms: Option<u64>,
    #[serde(default)]
    pub ended_at_ms: Option<u64>,
    #[serde(default)]
    pub ended_by: Option<AwayEnd>,
    /// Episódios de pressão que começaram com o modo ligado.
    #[serde(default)]
    pub episodes: u32,
    #[serde(default)]
    pub stops: Vec<AwayStop>,
}

impl AwaySession {
    /// O modo vale em `at_ms`: começou, não foi desligado e o fim marcado não chegou.
    pub fn is_on_at(&self, at_ms: u64) -> bool {
        at_ms >= self.started_at_ms && self.ended_at_ms.is_none_or(|end| at_ms < end) && self.until_ms.is_none_or(|until| at_ms < until)
    }

    /// O fim do período do relatório: o fim registrado, o fim marcado que já passou, ou agora.
    pub fn period_end_ms(&self, now_ms: u64) -> u64 {
        match (self.ended_at_ms, self.until_ms) {
            (Some(end), _) => end,
            (None, Some(until)) if now_ms >= until => until,
            _ => now_ms,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct AwayFile {
    version: u32,
    session: Option<AwaySession>,
}

pub fn away_path(dir: &Path) -> PathBuf {
    dir.join(AWAY_FILE)
}

/// A ausência gravada; sem arquivo, ilegível ou de outra versão, nenhuma (o modo fica desligado).
pub fn load(dir: &Path) -> Option<AwaySession> {
    let file: AwayFile = serde_json::from_slice(&fs::read(away_path(dir)).ok()?).ok()?;
    (file.version == AWAY_VERSION).then_some(file.session).flatten()
}

/// Grava por arquivo temporário e renomeia: uma queda no meio deixa o arquivo anterior inteiro.
pub fn save(dir: &Path, session: Option<&AwaySession>) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!("{AWAY_FILE}.tmp"));
    let file = AwayFile { version: AWAY_VERSION, session: session.cloned() };
    fs::write(&temp, serde_json::to_vec_pretty(&file).map_err(io::Error::other)?)?;
    fs::rename(&temp, away_path(dir))
}

/// Detecção da volta: a ociosidade passou de 10 min e depois caiu (houve teclado ou mouse).
#[derive(Debug, Default)]
pub struct ReturnDetector {
    idle_long: bool,
}

impl ReturnDetector {
    /// `idle_ms`: tempo desde a última entrada de teclado ou mouse. `true` na leitura da volta.
    pub fn observe(&mut self, idle_ms: u64) -> bool {
        if idle_ms >= RETURN_IDLE_MS {
            self.idle_long = true;
            return false;
        }
        std::mem::take(&mut self.idle_long)
    }

    pub fn reset(&mut self) {
        self.idle_long = false;
    }
}

/// O modo como as telas o mostram (`PressureView.away`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AwayView {
    pub on: bool,
    pub started_at_ms: u64,
    pub duration: AwayDuration,
    pub until_ms: Option<u64>,
    pub ended_at_ms: Option<u64>,
    pub ended_by: Option<AwayEnd>,
    /// A volta detectada que ainda espera "Ver relatório", "Manter ligado" ou "Desligar".
    pub returned_at_ms: Option<u64>,
}

/// O que mudou no modo, para a auditoria.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AwayChange {
    TurnedOn { duration: AwayDuration, until_ms: Option<u64> },
    TurnedOff { by: AwayEnd },
    /// O app abriu com o modo ainda ligado (reinício do app ou do Windows).
    Resumed { until_ms: Option<u64> },
    Returned,
}

/// O modo ausente no processo do app.
#[derive(Debug)]
pub struct AwayMode {
    dir: PathBuf,
    session: Option<AwaySession>,
    detector: ReturnDetector,
    returned_at_ms: Option<u64>,
}

impl AwayMode {
    pub fn load(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf(), session: load(dir), detector: ReturnDetector::default(), returned_at_ms: None }
    }

    pub fn session(&self) -> Option<&AwaySession> {
        self.session.as_ref()
    }

    pub fn is_on(&self, now_ms: u64) -> bool {
        self.session.as_ref().is_some_and(|session| session.is_on_at(now_ms))
    }

    /// Grava a sessão nova antes de ela valer: sem gravar, o modo não liga.
    fn store(&mut self, session: AwaySession) -> io::Result<()> {
        save(&self.dir, Some(&session))?;
        self.session = Some(session);
        Ok(())
    }

    /// "Ligar modo ausente": começa agora, com o fim marcado pela duração.
    pub fn turn_on(&mut self, duration: AwayDuration, now_ms: u64) -> Result<AwayChange, String> {
        let until_ms = duration.length_ms().map(|length| now_ms + length);
        let session = AwaySession { started_at_ms: now_ms, duration, until_ms, ended_at_ms: None, ended_by: None, episodes: 0, stops: Vec::new() };
        self.store(session).map_err(|err| format!("Não deu para gravar o modo ausente ({err}); ele continua desligado."))?;
        self.detector.reset();
        self.returned_at_ms = None;
        Ok(AwayChange::TurnedOn { duration, until_ms })
    }

    /// "Desligar".
    pub fn turn_off(&mut self, now_ms: u64) -> Result<AwayChange, String> {
        let session = self.session.clone().filter(|session| session.is_on_at(now_ms)).ok_or_else(|| "O modo ausente já está desligado.".to_string())?;
        self.end(session, now_ms, AwayEnd::Owner)
            .map_err(|err| format!("Não deu para gravar o fim do modo ausente ({err}); ele continua ligado."))
    }

    fn end(&mut self, mut session: AwaySession, at_ms: u64, by: AwayEnd) -> io::Result<AwayChange> {
        session.ended_at_ms = Some(at_ms);
        session.ended_by = Some(by);
        self.store(session)?;
        self.returned_at_ms = None;
        self.detector.reset();
        Ok(AwayChange::TurnedOff { by })
    }

    /// A cada leitura: o fim da duração (registrado no horário marcado, mesmo que o app estivesse
    /// fechado) e a volta do dono pela ociosidade (`idle_ms`, `None` quando o Windows não respondeu).
    pub fn follow(&mut self, now_ms: u64, idle_ms: Option<u64>) -> Vec<AwayChange> {
        let mut changes = Vec::new();
        let expired = self
            .session
            .clone()
            .filter(|session| session.ended_at_ms.is_none() && session.until_ms.is_some_and(|until| now_ms >= until));
        if let Some(session) = expired {
            let until = session.until_ms.unwrap_or(now_ms);
            match self.end(session, until, AwayEnd::Duration) {
                Ok(change) => changes.push(change),
                // Sem gravar, o fim continua valendo em memória pelo horário marcado.
                Err(_) => self.returned_at_ms = None,
            }
        }
        if self.is_on(now_ms)
            && let Some(idle) = idle_ms
            && self.detector.observe(idle)
            && self.returned_at_ms.is_none()
        {
            self.returned_at_ms = Some(now_ms);
            changes.push(AwayChange::Returned);
        }
        changes
    }

    /// "Manter ligado" (e "Ver relatório"): a volta foi vista; o modo segue até o fim.
    pub fn keep(&mut self) {
        self.returned_at_ms = None;
        self.detector.reset();
    }

    /// Um episódio de pressão começou: conta para "Enquanto você estava fora" se o modo vale.
    pub fn note_episode(&mut self, now_ms: u64) {
        if let Some(mut session) = self.session.clone().filter(|session| session.is_on_at(now_ms)) {
            session.episodes += 1;
            let _ = self.store(session);
        }
    }

    /// Ao iniciar: uma parada inesperada com o modo ligado entra na ausência. Devolve `Resumed`
    /// quando o modo continua ligado agora.
    pub fn note_start(&mut self, stop: Option<&LastStop>, now_ms: u64) -> Option<AwayChange> {
        let mut session = self.session.clone()?;
        if let Some(stop) = stop.filter(|stop| session.is_on_at(stop.stopped_at_ms)) {
            session.stops.push(AwayStop {
                stopped_at_ms: stop.stopped_at_ms,
                resumed_at_ms: now_ms,
                kind: stop.kind,
                peak_memory_pct: stop.peak.memory_pct,
            });
            let _ = self.store(session.clone());
        }
        session.is_on_at(now_ms).then_some(AwayChange::Resumed { until_ms: session.until_ms })
    }

    pub fn view(&self, now_ms: u64) -> Option<AwayView> {
        let session = self.session.as_ref()?;
        let on = session.is_on_at(now_ms);
        Some(AwayView {
            on,
            started_at_ms: session.started_at_ms,
            duration: session.duration,
            until_ms: session.until_ms,
            ended_at_ms: session.ended_at_ms,
            ended_by: session.ended_by,
            returned_at_ms: self.returned_at_ms.filter(|_| on),
        })
    }
}

/// Tempo desde a última entrada de teclado ou mouse na sessão do Windows.
#[cfg(windows)]
pub fn idle_ms() -> Option<u64> {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        time: u32,
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount() -> u32;
    }
    let mut info = LastInputInfo { cb_size: std::mem::size_of::<LastInputInfo>() as u32, time: 0 };
    // SAFETY: `info` é um LASTINPUTINFO na pilha com `cbSize` preenchido.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // SAFETY: sem argumentos. Os dois contadores dão a volta juntos a cada 49 dias.
    let now = unsafe { GetTickCount() };
    Some(u64::from(now.wrapping_sub(info.time)))
}

#[cfg(not(windows))]
pub fn idle_ms() -> Option<u64> {
    None
}

/// Quando o Windows iniciou, no relógio de `now_ms`: separa um reinício de uma parada do app.
#[cfg(windows)]
pub fn booted_at_ms(now_ms: u64) -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTickCount64() -> u64;
    }
    // SAFETY: sem argumentos.
    now_ms.saturating_sub(unsafe { GetTickCount64() })
}

#[cfg(not(windows))]
pub fn booted_at_ms(_now_ms: u64) -> u64 {
    0
}
