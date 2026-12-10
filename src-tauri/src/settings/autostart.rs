//! "Iniciar com o Windows" (AC-49): a entrada em `HKCU\...\CurrentVersion\Run` segue o interruptor.
//! O Windows abre o app com `--minimized`, e ele nasce só na bandeja.
use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;

use super::store;

/// Argumento que a entrada do início com o Windows passa ao app.
pub const MINIMIZED_ARG: &str = "--minimized";

/// O app foi aberto pelo início com o Windows: fica na bandeja, sem a janela principal.
pub fn launched_minimized<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    args.into_iter().any(|arg| arg.as_ref() == MINIMIZED_ARG)
}

/// Um app com a pasta de dados trocada pela variável de ambiente (e2e, smoke isolado) nunca mexe
/// no início com o Windows do usuário: senão o binário de teste tomaria o lugar do instalado.
pub fn may_touch_registry(data_dir_overridden: bool) -> bool {
    !data_dir_overridden
}

/// Grava ou remove a entrada conforme o interruptor. Ligado, regrava sempre: o caminho do
/// executável fica o do app que está rodando (reinstalação em outra pasta).
pub fn sync(app: &AppHandle, start_with_windows: bool) -> Result<(), String> {
    if !may_touch_registry(store::data_dir_override().is_some()) {
        return Ok(());
    }
    let manager = app.autolaunch();
    let result = if start_with_windows { manager.enable() } else { manager.disable() };
    result.map_err(|err| format!("Não deu para atualizar o início com o Windows ({err})."))
}
