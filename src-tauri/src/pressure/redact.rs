//! Remoção de segredos das linhas de comando (RULE-09). É a única porta de saída de comando para
//! a tela, o log, a IA e os avisos: tokens, `--password=`, URL com usuário e senha e variáveis
//! `*_TOKEN`, `*_KEY` e `*_SECRET` viram `•••`.

pub const MASK: &str = "•••";

/// Flags cujo valor é segredo, na forma `--flag=valor` ou `--flag valor`.
const SECRET_FLAGS: &[&str] = &[
    "password", "passwd", "pwd", "pass", "token", "secret", "api-key", "apikey", "api_key", "access-token",
    "access_token", "auth-token", "auth", "client-secret", "private-key", "key",
];

/// Sufixos de variáveis de ambiente cujo valor é segredo (`NOME_TOKEN=valor`).
const SECRET_ENV_SUFFIXES: &[&str] = &["_TOKEN", "_KEY", "_SECRET", "_PASSWORD", "_PASS", "_PWD"];
const SECRET_ENV_NAMES: &[&str] = &["PASSWORD", "TOKEN", "SECRET", "PGPASSWORD", "API_KEY"];

/// Prefixos de tokens conhecidos (OpenAI, Anthropic, GitHub, GitLab, Slack, AWS, npm, Stripe).
const TOKEN_PREFIXES: &[&str] = &[
    "sk-", "sk_live_", "sk_test_", "rk_live_", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "glpat-",
    "xoxb-", "xoxp-", "xoxa-", "xoxs-", "akia", "asia", "npm_",
];

/// A linha de comando inteira, com os argumentos entre aspas quando têm espaço, já sem segredos.
pub fn redact_command(args: &[String]) -> String {
    let joined = args
        .iter()
        .map(|arg| if arg.contains(char::is_whitespace) { format!("\"{arg}\"") } else { arg.clone() })
        .collect::<Vec<_>>()
        .join(" ");
    redact_text(&joined)
}

/// Remove segredos de um texto livre, palavra por palavra, preservando os espaços originais.
pub fn redact_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut mask_next = false;
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, mask_next: &mut bool| {
        if word.is_empty() {
            return;
        }
        if *mask_next && !word.starts_with('-') {
            out.push_str(&mask_keeping_quotes(word));
            *mask_next = false;
        } else {
            *mask_next = is_secret_flag_alone(word);
            out.push_str(&redact_word(word));
        }
        word.clear();
    };
    for ch in text.chars() {
        if ch.is_whitespace() {
            flush(&mut word, &mut out, &mut mask_next);
            out.push(ch);
        } else {
            word.push(ch);
        }
    }
    flush(&mut word, &mut out, &mut mask_next);
    out
}

fn trim_quotes(word: &str) -> &str {
    word.trim_matches(|c| c == '"' || c == '\'')
}

fn mask_keeping_quotes(word: &str) -> String {
    let lead: String = word.chars().take_while(|c| *c == '"' || *c == '\'').collect();
    let trail: String = word.chars().rev().take_while(|c| *c == '"' || *c == '\'').collect();
    format!("{lead}{MASK}{trail}")
}

fn flag_name(word: &str) -> Option<String> {
    let bare = trim_quotes(word);
    let name = bare.strip_prefix("--").or_else(|| bare.strip_prefix('-')).or_else(|| bare.strip_prefix('/'))?;
    Some(name.to_ascii_lowercase())
}

/// `--password` sozinho: a próxima palavra é o valor.
fn is_secret_flag_alone(word: &str) -> bool {
    !word.contains('=') && flag_name(word).is_some_and(|name| SECRET_FLAGS.contains(&name.as_str()))
}

fn is_secret_env_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    let is_env_like = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    is_env_like
        && (SECRET_ENV_NAMES.contains(&upper.as_str()) || SECRET_ENV_SUFFIXES.iter().any(|suffix| upper.ends_with(suffix)))
}

fn looks_like_token(value: &str) -> bool {
    let bare = trim_quotes(value);
    let lower = bare.to_ascii_lowercase();
    let has_prefix = TOKEN_PREFIXES.iter().any(|prefix| lower.starts_with(prefix) && bare.len() >= prefix.len() + 12);
    // JWT: três partes base64url, a primeira começando por `eyJ`.
    let is_jwt = bare.starts_with("eyJ") && bare.split('.').count() == 3 && bare.len() > 40;
    let is_bearer = lower.starts_with("bearer") && bare.len() > 20;
    has_prefix || is_jwt || is_bearer
}

fn redact_word(word: &str) -> String {
    if looks_like_token(word) {
        return mask_keeping_quotes(word);
    }
    if let Some((name, value)) = word.split_once('=') {
        let bare_name = trim_quotes(name);
        let is_secret_flag = flag_name(bare_name).is_some_and(|flag| SECRET_FLAGS.contains(&flag.as_str()));
        if is_secret_flag || is_secret_env_name(bare_name) {
            let trail: String = value.chars().rev().take_while(|c| *c == '"' || *c == '\'').collect();
            return format!("{name}={MASK}{trail}");
        }
        if looks_like_token(value) {
            return format!("{name}={}", mask_keeping_quotes(value));
        }
        return format!("{name}={}", redact_url(value));
    }
    redact_url(word)
}

/// `esquema://usuario:senha@host` vira `esquema://usuario:•••@host`.
pub fn redact_url(text: &str) -> String {
    let Some(scheme_end) = text.find("://") else {
        return text.to_string();
    };
    let auth_start = scheme_end + 3;
    let rest = &text[auth_start..];
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..host_end];
    let Some(at) = authority.rfind('@') else {
        return text.to_string();
    };
    let user_info = &authority[..at];
    let Some(colon) = user_info.find(':') else {
        return text.to_string();
    };
    format!(
        "{}{}:{MASK}{}",
        &text[..auth_start],
        &user_info[..colon],
        &text[auth_start + at..]
    )
}
