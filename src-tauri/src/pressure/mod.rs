//! Guardião de memória e CPU (resource-pressure-guard): leitura a cada 2 s, estados de pressão,
//! árvores de trabalho do AIOSON Play, gravador de voo dos últimos 10 min, escada de alívio (freio
//! e freio preventivo, pausa e encerramento, com diário), emergência com contagem e teto de CPU,
//! aviso às sessões dos agentes, modo ausente com relatório, IA conselheira, limpeza automática do
//! regenerável e configurações de pressão.
pub mod advice;
pub mod advisor;
pub mod alerts;
pub mod autoclean;
pub mod autoclean_service;
pub mod away;
pub mod away_report;
pub mod away_service;
pub mod classify;
pub mod config;
pub mod cooperative;
pub mod episode;
pub mod recovery;
pub mod control;
pub mod cpu_cap;
pub mod emergency;
pub mod hook_install;
pub mod environment;
pub mod journal;
pub mod ladder;
pub mod notice;
pub mod outcomes;
pub mod process_kind;
pub mod processes;
pub mod reading;
pub mod recorder;
pub mod redact;
pub mod relief;
pub mod sampler;
pub mod service;
pub mod settings_service;
pub mod trees;

/// Fixa a raiz do Play num PID (só os testes de runtime definem; protege o Play real do dono).
pub const PLAY_ROOT_PID_ENV: &str = "AIOSON_OS_MONITOR_PLAY_ROOT_PID";
/// Leitura a cada 2 s (fixo no MVP).
pub const SAMPLE_INTERVAL_MS: u64 = 2_000;
