// Antes do Tauri: verifica os arquivos de idioma de `../locales` e gera a lista que o catálogo
// embute (`include_str!`). Um arquivo com chave a menos, chave a mais, variável diferente de
// `pt-BR.json` ou JSON inválido barra a geração do app apontando o arquivo e a chave
// (RULE-app-i18n-02, AC-app-i18n-10). Um idioma novo é só um arquivo novo nessa pasta.
#[path = "src/i18n/check.rs"]
mod check;

use std::fs;
use std::path::{Path, PathBuf};

fn locale_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(dir).unwrap_or_else(|err| panic!("não foi possível ler {} ({err})", dir.display()));
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| Some((path.file_stem()?.to_str()?.to_string(), path)))
        .collect();
    files.sort();
    files
}

fn embed_locales() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let dir = manifest_dir.join("..").join("locales");
    println!("cargo:rerun-if-changed={}", dir.display());
    let files = locale_files(&dir);
    let mut sources = Vec::new();
    for (tag, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path).unwrap_or_else(|err| panic!("não foi possível ler {} ({err})", path.display()));
        sources.push((tag.clone(), text));
    }
    let problems = check::check_all(&sources);
    if !problems.is_empty() {
        panic!("arquivos de idioma em {} com problemas:\n  {}", dir.display(), problems.join("\n  "));
    }
    let entries: String = files
        .iter()
        .map(|(tag, path)| format!("    ({tag:?}, include_str!({:?})),\n", path.display().to_string()))
        .collect();
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("locales.rs");
    fs::write(&out, format!("pub static LOCALES: &[(&str, &str)] = &[\n{entries}];\n"))
        .unwrap_or_else(|err| panic!("não foi possível gravar {} ({err})", out.display()));
}

fn main() {
    embed_locales();
    tauri_build::build()
}
