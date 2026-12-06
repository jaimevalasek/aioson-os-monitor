// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `aioson-os-monitor.exe --elevated <arquivo>`: só a operação fixa pedida pelo UAC, sem abrir o app.
    if let Some(code) = aioson_os_monitor_lib::elevated::run_if_requested(std::env::args_os()) {
        std::process::exit(code);
    }
    aioson_os_monitor_lib::run()
}
