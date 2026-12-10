//! AC-49: o início com o Windows abre o app com `--minimized`, e um app com a pasta de dados
//! trocada (e2e, smoke isolado) nunca grava nem apaga a entrada do usuário no registro.
use aioson_os_monitor_lib::settings::autostart::{MINIMIZED_ARG, launched_minimized, may_touch_registry};

#[test]
fn ac49_windows_start_argument_keeps_the_app_in_the_tray() {
    assert_eq!(MINIMIZED_ARG, "--minimized");
    assert!(launched_minimized([r"C:\Apps\aioson-os-monitor.exe", "--minimized"]));
}

#[test]
fn ac49_a_launch_by_the_user_opens_the_main_window() {
    assert!(!launched_minimized([r"C:\Apps\aioson-os-monitor.exe"]));
    assert!(!launched_minimized(Vec::<String>::new()));
    // Só o argumento exato conta: outros modos do executável não escondem a janela por engano.
    assert!(!launched_minimized([r"C:\Apps\aioson-os-monitor.exe", "--minimized=false", "--elevated"]));
}

#[test]
fn ac49_an_isolated_data_dir_never_touches_the_users_windows_start_entry() {
    assert!(may_touch_registry(false));
    assert!(!may_touch_registry(true));
}
