//! Fluxo do Docker (CAP-docker): o `docker_data.vhdx` achado pelo local configurado, o uso real
//! dentro dele, o contexto, as distros WSL e as quatro etapas (prune, parada, compactação sob UAC,
//! reinício), mais o guia de mudança para o `D:`. O app nunca move o disco sozinho.
pub mod engine;
pub mod registry;
pub mod service;
pub mod vhdx;
pub mod wsl;
