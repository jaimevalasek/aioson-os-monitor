//! Leitura e verificação dos arquivos de idioma (`locales/*.json`). Usado pelo `build.rs`, que
//! barra a geração do app com um arquivo incompleto (RULE-app-i18n-02), e pelo catálogo em tempo de
//! execução, que ignora um arquivo ilegível (RULE-app-i18n-03). Só depende de `std` e `serde_json`
//! porque o `build.rs` inclui este arquivo direto.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

/// O arquivo de referência: todos os outros têm exatamente as mesmas chaves e variáveis.
pub const REFERENCE: &str = "pt-BR";
/// O idioma de fallback por texto e por idioma do Windows sem arquivo.
pub const FALLBACK: &str = "en";
/// Objeto com os dados do próprio arquivo (o nome do idioma na própria língua).
pub const META_KEY: &str = "_meta";

/// Um texto: uma forma só, ou singular e plural.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Text {
    Single(String),
    Plural { one: String, other: String },
}

impl Text {
    /// A forma para `count` (sem contagem, a do plural): só singular e plural (fora: plurais complexos).
    pub fn form(&self, count: Option<u64>) -> &str {
        match self {
            Text::Single(text) => text,
            Text::Plural { one, other } => {
                if count == Some(1) {
                    one
                } else {
                    other
                }
            }
        }
    }

    /// As variáveis (`{gb}`) de todas as formas.
    pub fn placeholders(&self) -> BTreeSet<String> {
        match self {
            Text::Single(text) => placeholders(text),
            Text::Plural { one, other } => placeholders(one).union(&placeholders(other)).cloned().collect(),
        }
    }

    fn is_plural(&self) -> bool {
        matches!(self, Text::Plural { .. })
    }
}

/// Um arquivo de idioma lido: a etiqueta (o nome do arquivo), o nome do idioma e os textos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locale {
    pub tag: String,
    pub name: String,
    pub texts: BTreeMap<String, Text>,
}

/// As variáveis de um texto: `{nome}` com letras minúsculas, dígitos e `_`.
pub fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let name = &after[..end];
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
                    found.insert(name.to_string());
                }
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    found
}

fn text_from(key: &str, value: &serde_json::Value, file: &str) -> Result<Text, String> {
    if let Some(text) = value.as_str() {
        return Ok(Text::Single(text.to_string()));
    }
    let forms = value.as_object().filter(|map| map.len() == 2);
    match forms.and_then(|map| Some((map.get("one")?.as_str()?, map.get("other")?.as_str()?))) {
        Some((one, other)) => Ok(Text::Plural { one: one.to_string(), other: other.to_string() }),
        None => Err(format!("{file}: `{key}` precisa ser um texto ou {{\"one\", \"other\"}}")),
    }
}

/// Lê um arquivo de idioma. Erro: JSON inválido, sem `_meta.name` ou um valor que não é texto.
pub fn parse(tag: &str, source: &str) -> Result<Locale, String> {
    let file = format!("{tag}.json");
    let value: serde_json::Value =
        serde_json::from_str(source).map_err(|err| format!("{file}: JSON inválido ({err})"))?;
    let object = value.as_object().ok_or_else(|| format!("{file}: o arquivo precisa ser um objeto JSON"))?;
    let name = object
        .get(META_KEY)
        .and_then(|meta| meta.get("name"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| format!("{file}: falta `{META_KEY}.name`, o nome do idioma"))?;
    let mut texts = BTreeMap::new();
    for (key, value) in object.iter().filter(|(key, _)| key.as_str() != META_KEY) {
        texts.insert(key.clone(), text_from(key, value, &file)?);
    }
    Ok(Locale { tag: tag.to_string(), name: name.to_string(), texts })
}

/// Diferenças de `other` para a referência: chave a menos, chave a mais, variáveis diferentes ou
/// forma (singular/plural) diferente. Cada linha aponta o arquivo e a chave (AC-app-i18n-10).
pub fn compare(reference: &Locale, other: &Locale) -> Vec<String> {
    let file = format!("{}.json", other.tag);
    let mut problems = Vec::new();
    for (key, expected) in &reference.texts {
        let Some(found) = other.texts.get(key) else {
            problems.push(format!("{file}: falta a chave `{key}`"));
            continue;
        };
        if expected.is_plural() != found.is_plural() {
            problems.push(format!("{file}: `{key}` precisa ter a mesma forma (singular/plural) de {REFERENCE}.json"));
        }
        let (want, got) = (expected.placeholders(), found.placeholders());
        if want != got {
            let list = |set: &BTreeSet<String>| set.iter().map(|name| format!("{{{name}}}")).collect::<Vec<_>>().join(", ");
            problems.push(format!(
                "{file}: `{key}` tem as variáveis [{}], mas {REFERENCE}.json tem [{}]",
                list(&got),
                list(&want)
            ));
        }
    }
    for key in other.texts.keys().filter(|key| !reference.texts.contains_key(*key)) {
        problems.push(format!("{file}: chave a mais `{key}` (não existe em {REFERENCE}.json)"));
    }
    problems
}

/// Verifica o conjunto entregue: todos legíveis, referência e fallback presentes, tudo igual à
/// referência. Vazio quando o app pode ser gerado.
pub fn check_all(sources: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut locales = Vec::new();
    for (tag, source) in sources {
        match parse(tag, source) {
            Ok(locale) => locales.push(locale),
            Err(problem) => problems.push(problem),
        }
    }
    let Some(reference) = locales.iter().find(|locale| locale.tag == REFERENCE) else {
        problems.push(format!("falta o arquivo de referência {REFERENCE}.json"));
        return problems;
    };
    if !sources.iter().any(|(tag, _)| tag == FALLBACK) {
        problems.push(format!("falta o arquivo {FALLBACK}.json, usado quando falta um texto"));
    }
    for locale in locales.iter().filter(|locale| locale.tag != REFERENCE) {
        problems.extend(compare(reference, locale));
    }
    problems
}
