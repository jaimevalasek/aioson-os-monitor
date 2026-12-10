//! Configurações do Aioson OS Monitor: padrões do PRD (AC-44), arquivo local em `%APPDATA%`, faixas
//! validadas dos dois lados e as mudanças aplicadas na hora.
pub mod autostart;
pub mod service;
pub mod store;
pub mod validate;

pub use store::{AiProvider, LoadedSettings, Settings, Theme};
