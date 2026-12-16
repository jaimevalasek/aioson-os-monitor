//! Native catalog of text models. Only a complete, current response can replace it.
use crate::settings::AiProvider;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Serialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub efforts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CatalogError {
    NotInstalled,
    Access,
    Empty,
    Timeout,
    Failed,
    Cancelled,
}

type Result<T> = std::result::Result<T, CatalogError>;

#[derive(Default)]
struct Slot {
    active: Option<(String, Arc<AtomicBool>)>,
    models: Option<Vec<Model>>,
}

#[derive(Default)]
pub struct CatalogState {
    claude: Mutex<Slot>,
    codex: Mutex<Slot>,
}

pub struct Query {
    provider: AiProvider,
    cancelled: Arc<AtomicBool>,
}

impl CatalogState {
    fn slot(&self, provider: AiProvider) -> Result<std::sync::MutexGuard<'_, Slot>> {
        let slot = match provider {
            AiProvider::Claude => &self.claude,
            AiProvider::Codex => &self.codex,
            AiProvider::None => return Err(CatalogError::Cancelled),
        };
        slot.lock().map_err(|_| CatalogError::Failed)
    }

    pub fn snapshot(&self, provider: AiProvider) -> Option<Vec<Model>> {
        self.slot(provider).ok()?.models.clone()
    }

    pub fn begin(&self, provider: AiProvider, id: String) -> Result<Query> {
        if id.is_empty() || id.len() > 80 {
            return Err(CatalogError::Failed);
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut slot = self.slot(provider)?;
        if let Some((_, prior)) = slot.active.replace((id, cancelled.clone())) {
            prior.store(true, Ordering::Release);
        }
        Ok(Query {
            provider,
            cancelled,
        })
    }

    pub fn cancel(&self, provider: AiProvider, id: &str) {
        if let Ok(mut slot) = self.slot(provider)
            && let Some((current, flag)) = &slot.active
            && current == id
        {
            flag.store(true, Ordering::Release);
            slot.active = None;
        }
    }

    pub fn finish(&self, query: Query, result: Result<Vec<Model>>) -> Result<Vec<Model>> {
        let mut slot = self.slot(query.provider)?;
        if !slot
            .active
            .as_ref()
            .is_some_and(|(_, flag)| Arc::ptr_eq(flag, &query.cancelled))
        {
            return Err(CatalogError::Cancelled);
        }
        slot.active = None;
        let models = result?;
        if models.is_empty() {
            return Err(CatalogError::Empty);
        }
        slot.models = Some(models.clone());
        Ok(models)
    }
}

pub async fn list_ai_models(
    state: &CatalogState,
    provider: AiProvider,
    request_id: String,
) -> Result<Vec<Model>> {
    let query = state.begin(provider, request_id)?;
    let cancelled = query.cancelled.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        super::catalog_process::fetch(provider, &cancelled)
    })
    .await
    .unwrap_or(Err(CatalogError::Failed));
    state.finish(query, result)
}

pub fn valid_id(id: &str) -> bool {
    id.len() <= 160
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_:/".contains(&b))
}

pub fn valid_effort(provider: AiProvider, level: &str) -> bool {
    matches!(level, "low" | "medium" | "high" | "xhigh" | "max")
        || provider == AiProvider::Codex && level == "ultra"
}

fn model(provider: AiProvider, row: &Value) -> Result<Option<Model>> {
    let claude = provider == AiProvider::Claude;
    if row["hidden"] == true || row["value"] == "default" {
        return Ok(None);
    }
    if let Some(modes) = row.get("inputModalities") {
        let modes = modes.as_array().ok_or(CatalogError::Failed)?;
        if !modes.iter().any(|m| m == "text") {
            return Ok(None);
        }
    }
    let key = if claude { "value" } else { "model" };
    let id = row["resolvedModel"]
        .as_str()
        .or_else(|| row[key].as_str())
        .ok_or(CatalogError::Failed)?;
    if !valid_id(id) {
        return Ok(None);
    }
    let name = row["displayName"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 200 && !s.contains(char::is_control))
        .unwrap_or(id);
    let mut efforts = Vec::new();
    let levels = if claude {
        &row["supportedEffortLevels"]
    } else {
        &row["supportedReasoningEfforts"]
    };
    if row["supportsEffort"] != false && !levels.is_null() {
        for level in levels.as_array().ok_or(CatalogError::Failed)? {
            let effort = if claude {
                level
            } else {
                &level["reasoningEffort"]
            };
            let value = effort.as_str().ok_or(CatalogError::Failed)?;
            if valid_effort(provider, value)
                && !efforts.iter().any(|s| s == value)
            {
                efforts.push(value.to_owned());
            }
        }
    }
    Ok(Some(Model {
        id: id.to_owned(),
        name: name.to_owned(),
        efforts,
    }))
}

fn append(models: &mut Vec<Model>, provider: AiProvider, data: &Value) -> Result<()> {
    let rows = data.as_array().ok_or(CatalogError::Failed)?;
    if rows.len() + models.len() > 1024 {
        return Err(CatalogError::Failed);
    }
    for row in rows {
        if let Some(entry) = model(provider, row)?
            && !models.iter().any(|item| item.id == entry.id)
        {
            models.push(entry);
        }
    }
    Ok(())
}

pub fn discover(
    provider: AiProvider,
    mut exchange: impl FnMut(Value) -> Result<Value>,
) -> Result<Vec<Model>> {
    let mut models = Vec::new();
    match provider {
        AiProvider::None => return Err(CatalogError::Cancelled),
        AiProvider::Claude => {
            let response = exchange(json!({
                "type":"control_request", "request_id":"catalog", "request":{"subtype":"initialize"}
            }))?;
            if response.get("account").is_some_and(Value::is_null) {
                return Err(CatalogError::Access);
            }
            append(&mut models, provider, &response["models"])?;
        }
        AiProvider::Codex => {
            exchange(json!({"method":"initialize","id":1,"params":{
                "clientInfo":{"name":"aioson_os_monitor","version":env!("CARGO_PKG_VERSION")}
            }}))?;
            exchange(json!({"method":"initialized"}))?;
            let account =
                exchange(json!({"method":"account/read","id":2,"params":{"refreshToken":false}}))?;
            if account["requiresOpenaiAuth"] == true && account["account"].is_null() {
                return Err(CatalogError::Access);
            }
            let mut cursor = Value::Null;
            let mut seen = HashSet::new();
            loop {
                let page = exchange(json!({"method":"model/list","id":3+seen.len(),
                    "params":{"limit":60,"includeHidden":false,"cursor":cursor}}))?;
                append(&mut models, provider, &page["data"])?;
                let next = page.get("nextCursor").ok_or(CatalogError::Failed)?;
                if next.is_null() {
                    break;
                }
                let token = next.as_str().ok_or(CatalogError::Failed)?;
                if token.is_empty()
                    || token.len() > 2048
                    || seen.len() >= 31
                    || !seen.insert(token.to_owned())
                {
                    return Err(CatalogError::Failed);
                }
                cursor = next.clone();
            }
        }
    }
    if models.is_empty() {
        Err(CatalogError::Empty)
    } else {
        Ok(models)
    }
}
