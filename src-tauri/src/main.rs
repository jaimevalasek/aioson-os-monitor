// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `clean-dev.exe --elevated <arquivo>`: só a operação fixa pedida pelo UAC, sem abrir o app.
    if let Some(code) = clean_dev_lib::elevated::run_if_requested(std::env::args_os()) {
        std::process::exit(code);
    }
    clean_dev_lib::run()
}
