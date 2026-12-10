//! Textos do app por idioma (CAP-app-i18n-catalog, CAP-app-i18n-choice). Os arquivos de
//! `locales/` (os mesmos que as telas leem) entram no binário pelo `build.rs`, que os verifica antes;
//! um idioma novo é só um arquivo a mais. O idioma ativo vale para o app todo; os testes trocam o
//! idioma só na própria thread com [`with_language`], e o padrão deles é pt-BR (nunca o Windows).
//! Números e horas seguem o mesmo idioma ([`decimal`], [`threshold`], [`clock`]).
pub mod check;
pub mod format;
pub mod windows_language;

pub use format::{clock, decimal, threshold};

use std::cell::RefCell;
use std::fmt::Display;
use std::sync::{LazyLock, OnceLock, RwLock};

use serde::Serialize;

pub use check::{FALLBACK, REFERENCE};
use check::{Locale, Text};

mod embedded {
    // `pub static LOCALES: &[(&str, &str)]`: etiqueta e conteúdo de cada `locales/*.json`.
    include!(concat!(env!("OUT_DIR"), "/locales.rs"));
}

/// Um idioma para o controle "Idioma": a etiqueta e o nome na própria língua.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageOption {
    pub tag: String,
    pub name: String,
}

/// Variáveis de um texto: `&[("gb", &free_gb)]`.
pub type Params<'a> = &'a [(&'a str, &'a dyn Display)];

/// O conjunto de idiomas legíveis, a referência primeiro e os outros pela etiqueta.
#[derive(Debug, Clone)]
pub struct Catalog {
    locales: Vec<Locale>,
}

fn primary(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

impl Catalog {
    /// Lê os arquivos; um arquivo ilegível fica de fora da lista (RULE-app-i18n-03).
    pub fn from_sources(sources: &[(&str, &str)]) -> Self {
        let mut locales: Vec<Locale> = sources.iter().filter_map(|(tag, source)| check::parse(tag, source).ok()).collect();
        locales.sort_by(|a, b| (a.tag != REFERENCE, &a.tag).cmp(&(b.tag != REFERENCE, &b.tag)));
        Self { locales }
    }

    pub fn languages(&self) -> Vec<LanguageOption> {
        self.locales.iter().map(|l| LanguageOption { tag: l.tag.clone(), name: l.name.clone() }).collect()
    }

    /// A etiqueta como está no arquivo, sem diferença de maiúsculas.
    pub fn find(&self, tag: &str) -> Option<&str> {
        self.locales.iter().find(|l| l.tag.eq_ignore_ascii_case(tag.trim())).map(|l| l.tag.as_str())
    }

    /// RULE-app-i18n-01: a escolha gravada que ainda existe; senão o idioma do Windows (etiqueta
    /// exata, depois o mesmo idioma principal); senão inglês.
    pub fn resolve(&self, saved: Option<&str>, windows: Option<&str>) -> String {
        if let Some(tag) = saved.and_then(|saved| self.find(saved)) {
            return tag.to_string();
        }
        if let Some(windows) = windows.map(str::trim).filter(|tag| !tag.is_empty()) {
            if let Some(tag) = self.find(windows) {
                return tag.to_string();
            }
            let wanted = primary(windows);
            if let Some(locale) = self.locales.iter().find(|l| primary(&l.tag).eq_ignore_ascii_case(wanted)) {
                return locale.tag.clone();
            }
        }
        self.find(FALLBACK).or_else(|| self.locales.first().map(|l| l.tag.as_str())).unwrap_or(FALLBACK).to_string()
    }

    /// O idioma como a IA o recebe: o nome do arquivo e a etiqueta ("English (en)"). Vale para
    /// um idioma acrescentado depois, sem código (CAP-app-i18n-ai).
    pub fn language_label(&self, tag: &str) -> String {
        match self.locales.iter().find(|l| l.tag.eq_ignore_ascii_case(tag)) {
            Some(locale) => format!("{} ({})", locale.name, locale.tag),
            None => tag.to_string(),
        }
    }

    /// A chave existe no arquivo de referência.
    pub fn has_key(&self, key: &str) -> bool {
        self.lookup(REFERENCE, key).is_some()
    }

    fn lookup(&self, tag: &str, key: &str) -> Option<&Text> {
        self.locales.iter().find(|l| l.tag == tag).and_then(|l| l.texts.get(key))
    }

    /// O texto no idioma pedido; faltando, em inglês; nunca a chave crua quando algum arquivo o tem.
    pub fn text(&self, tag: &str, key: &str, count: Option<u64>, params: Params) -> String {
        let found = [tag, FALLBACK, REFERENCE].into_iter().find_map(|tag| self.lookup(tag, key));
        let Some(text) = found else { return key.to_string() };
        let mut out = text.form(count).to_string();
        if let Some(count) = count {
            out = out.replace("{count}", &count.to_string());
        }
        for (name, value) in params {
            out = out.replace(&format!("{{{name}}}"), &value.to_string());
        }
        out
    }
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| Catalog::from_sources(embedded::LOCALES));
static ACTIVE: RwLock<Option<String>> = RwLock::new(None);
static WINDOWS_LANGUAGE: OnceLock<Option<String>> = OnceLock::new();

thread_local! {
    static OVERRIDE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Os idiomas embutidos no app.
pub fn catalog() -> &'static Catalog {
    &CATALOG
}

pub fn languages() -> Vec<LanguageOption> {
    CATALOG.languages()
}

pub fn is_available(tag: &str) -> bool {
    CATALOG.find(tag).is_some()
}

/// O idioma em uso (o da thread num teste; sem nada aplicado, pt-BR).
pub fn active() -> String {
    if let Some(tag) = OVERRIDE.with(|cell| cell.borrow().clone()) {
        return tag;
    }
    ACTIVE.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| REFERENCE.to_string())
}

/// Resolve o idioma a partir da escolha gravada e do Windows (lido uma vez por abertura) e o aplica.
pub fn apply(saved: Option<&str>) -> String {
    let windows = WINDOWS_LANGUAGE.get_or_init(windows_language::display_language);
    let tag = CATALOG.resolve(saved, windows.as_deref());
    *ACTIVE.write().unwrap_or_else(|e| e.into_inner()) = Some(tag.clone());
    tag
}

/// Roda `f` com `tag` como idioma ativo só nesta thread (testes em paralelo não se misturam).
pub fn with_language<R>(tag: &str, f: impl FnOnce() -> R) -> R {
    let previous = OVERRIDE.with(|cell| cell.replace(Some(tag.to_string())));
    struct Restore(Option<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            OVERRIDE.with(|cell| *cell.borrow_mut() = previous);
        }
    }
    let _restore = Restore(previous);
    f()
}

/// O idioma em uso como a IA deve escrever a saída: "English (en)", "Português (Brasil) (pt-BR)".
pub fn output_language() -> String {
    CATALOG.language_label(&active())
}

pub fn t(key: &str) -> String {
    CATALOG.text(&active(), key, None, &[])
}

pub fn t_with(key: &str, params: Params) -> String {
    CATALOG.text(&active(), key, None, params)
}

/// Texto com singular e plural; `{count}` já vem preenchido.
pub fn t_count(key: &str, count: u64, params: Params) -> String {
    CATALOG.text(&active(), key, Some(count), params)
}
