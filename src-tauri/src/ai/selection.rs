//! One frozen sequence per analysis. The preview consumes the same selection and arguments.
use super::catalog::{CatalogState, valid_id};
use super::provider::{self, AiRunner, ProviderFailure};
use super::response::{self, ResponseError};
use super::{Attempt, failure_text, provider_name, provider_order, response_failure_text};
use crate::i18n::t_with;
use crate::settings::{AiProvider, Settings};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preference {
    #[serde(deserialize_with = "Option::deserialize")]
    pub model: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    pub effort: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Models {
    pub claude: Preference,
    pub codex: Preference,
}

impl Models {
    pub fn get(&self, provider: AiProvider) -> &Preference {
        match provider {
            AiProvider::Claude => &self.claude,
            AiProvider::Codex => &self.codex,
            AiProvider::None => unreachable!("no model lookup for disabled AI"),
        }
    }
}

// Missing legacy section uses Settings::default. A damaged entry must never authorize a default.
pub fn read_models<'de, D: Deserializer<'de>>(d: D) -> Result<Models, D::Error> {
    let data = Value::deserialize(d)?;
    let read = |key: &str| {
        serde_json::from_value(data[key].clone()).unwrap_or_else(|_| Preference {
            model: Some(String::new()),
            effort: None,
        })
    };
    Ok(Models {
        claude: read("claude"),
        codex: read("codex"),
    })
}

impl Preference {
    pub fn is_default(&self) -> bool {
        self.model.is_none() && self.effort.is_none()
    }

    pub fn valid(&self, provider: AiProvider) -> bool {
        match self.model.as_deref() {
            None => self.effort.is_none(),
            Some(id) => {
                valid_id(id)
                    && self
                        .effort
                        .as_deref()
                        .is_none_or(|s| super::catalog::valid_effort(provider, s))
            }
        }
    }

    pub fn usable(&self, provider: AiProvider, catalog: &CatalogState, new_choice: bool) -> bool {
        if !self.valid(provider) {
            return false;
        }
        let Some(id) = &self.model else {
            return true;
        };
        match catalog.snapshot(provider) {
            None => !new_choice,
            Some(models) => models.iter().any(|entry| {
                entry.id == *id
                    && self
                        .effort
                        .as_ref()
                        .is_none_or(|level| entry.efforts.contains(level))
            }),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Block {
    Missing,
    ExplicitRequired,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub provider: AiProvider,
    pub preference: Preference,
    pub blocked: Option<Block>,
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub targets: Vec<Target>,
    pub timeout: Duration,
}

#[derive(Debug, Serialize)]
pub struct Preview {
    pub provider: AiProvider,
    pub blocked: Option<Block>,
    pub command: Option<String>,
}

pub struct Execution<T> {
    pub answer: Option<(AiProvider, T)>,
    pub attempts: Vec<Attempt>,
    pub reason: Option<String>,
}

impl Selection {
    pub fn new(
        primary: AiProvider,
        fallback: bool,
        timeout: Duration,
        models: &Models,
        catalog: &CatalogState,
    ) -> Self {
        let targets = provider_order(primary, fallback)
            .into_iter()
            .map(|provider| {
                let preference = models.get(provider).clone();
                let blocked = if provider != primary
                    && !models.get(primary).is_default()
                    && preference.is_default()
                {
                    Some(Block::ExplicitRequired)
                } else if !preference.usable(provider, catalog, false) {
                    Some(Block::Missing)
                } else {
                    None
                };
                Target {
                    provider,
                    preference,
                    blocked,
                }
            })
            .collect();
        Self { targets, timeout }
    }

    pub fn from_settings(settings: &Settings, catalog: &CatalogState) -> Self {
        Self::new(
            settings.ai_provider,
            settings.ai_fallback,
            Duration::from_secs(settings.ai_timeout_secs),
            &settings.ai_models,
            catalog,
        )
    }

    pub fn eligible(&self) -> impl Iterator<Item = AiProvider> + '_ {
        self.targets
            .iter()
            .filter(|target| target.blocked.is_none())
            .map(|target| target.provider)
    }

    pub fn preview(&self) -> Vec<Preview> {
        self.targets
            .iter()
            .map(|target| Preview {
                provider: target.provider,
                blocked: target.blocked.clone(),
                command: target
                    .blocked
                    .is_none()
                    .then(|| provider::display_selected(target.provider, &target.preference)),
            })
            .collect()
    }

    pub fn execute<T>(
        &self,
        started: Instant,
        runner: &dyn AiRunner,
        prompt: &str,
        cancel: &AtomicBool,
        validate: impl Fn(AiProvider, &Value) -> Result<T, ResponseError>,
    ) -> Execution<T> {
        let deadline = started + self.timeout;
        let mut attempts = Vec::new();
        let mut reasons = Vec::new();
        let mut answer = None;
        for target in &self.targets {
            let provider = target.provider;
            if let Some(stop) = stopped(cancel, deadline) {
                reasons.push(failure_text(provider, &stop, self.timeout));
                break;
            }
            if let Some(block) = &target.blocked {
                let key = match block {
                    Block::Missing => "ai.failure.model_missing",
                    Block::ExplicitRequired => "ai.failure.explicit_required",
                };
                reasons.push(t_with(key, &[("name", &provider_name(provider))]));
                continue;
            }
            let before = Instant::now();
            let mut attempt = Attempt {
                provider,
                duration_ms: 0,
                usage: None,
                tool_calls: 0,
                failure: None,
            };
            let result = runner.run(target, prompt, deadline, cancel);
            let cancelled = matches!(result, Err(ProviderFailure::Cancelled));
            let parsed = evaluate(&mut attempt, result, self.timeout, &validate);
            let stop = stopped(cancel, deadline);
            if let Some(failure) = &stop {
                attempt.failure = Some(failure_text(provider, failure, self.timeout));
            }
            attempt.duration_ms = before.elapsed().as_millis() as u64;
            if let Some(message) = &attempt.failure {
                reasons.push(message.clone());
            }
            attempts.push(attempt);
            if cancelled || stop.is_some() {
                break;
            }
            if let Some(value) = parsed {
                answer = Some((provider, value));
                break;
            }
        }
        let reason =
            (!reasons.is_empty() || answer.is_none()).then(|| super::format_reasons(&reasons));
        Execution {
            answer,
            attempts,
            reason,
        }
    }
}

fn stopped(cancel: &AtomicBool, deadline: Instant) -> Option<ProviderFailure> {
    if cancel.load(Ordering::SeqCst) {
        Some(ProviderFailure::Cancelled)
    } else if Instant::now() >= deadline {
        Some(ProviderFailure::TimedOut)
    } else {
        None
    }
}

fn evaluate<T>(
    attempt: &mut Attempt,
    result: Result<String, ProviderFailure>,
    timeout: Duration,
    validate: impl Fn(AiProvider, &Value) -> Result<T, ResponseError>,
) -> Option<T> {
    let provider = attempt.provider;
    let stdout = match result {
        Ok(stdout) => stdout,
        Err(error) => {
            attempt.failure = Some(failure_text(provider, &error, timeout));
            return None;
        }
    };
    let response = response::parse(provider, &stdout).and_then(|parsed| {
        attempt.usage = Some(parsed.usage);
        validate(provider, &parsed.structured)
    });
    match response {
        Ok(value) => Some(value),
        Err(error) => {
            if let ResponseError::ToolCall(count) = error {
                attempt.tool_calls = count;
            }
            attempt.failure = Some(response_failure_text(provider, &error));
            None
        }
    }
}
