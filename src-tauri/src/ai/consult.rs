use super::{
    assessment,
    chat_payload::Context,
    provider::AiRunner,
    selection::{Preference, Selection},
};
use crate::{
    batch::{ItemAction, split_bytes},
    i18n,
    settings::AiProvider,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, sync::atomic::AtomicBool, time::Instant};

pub const SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["answer","calls","items"],"properties":{"answer":{"type":"string"},"calls":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["op","ids"],"properties":{"op":{"type":"string","enum":["selection","activity","rebuild","pressure","simulate"]},"ids":{"type":"array","items":{"type":"string"}}}}},"items":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["id","decision","why"],"properties":{"id":{"type":"string"},"decision":{"type":"string","enum":["keep","review"]},"why":{"type":"string"}}}}}}"#;

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Selection,
    Activity,
    Rebuild,
    Pressure,
    Simulate,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    op: Op,
    ids: Vec<String>,
}
#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Decision {
    Keep,
    Review,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Verdict {
    id: String,
    decision: Decision,
    why: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    answer: String,
    calls: Vec<Call>,
    items: Vec<Verdict>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: String,
    pub token: String,
    pub reason: assessment::Reason,
    pub destination: &'static str,
    pub why: String,
    pub signals: crate::scan::evidence::Signals,
}
#[derive(Serialize)]
pub struct Trace {
    pub round: usize,
    pub op: Op,
    pub count: usize,
    pub split: Option<(u64, u64)>,
    pub available: bool,
    pub pressure: Option<Value>,
    pub tokens: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    pub answer: String,
    pub provider: AiProvider,
    pub preference: Preference,
    pub fallback: Option<String>,
    pub findings: Vec<Finding>,
    pub trace: Vec<Trace>,
    pub total: usize,
    pub covered: usize,
    pub read_at: Option<u64>,
}

fn refused() -> String {
    i18n::t("chat.refused")
}

fn consult(call: Call, ctx: &Context, round: usize) -> Result<(Trace, Value), String> {
    let ids: HashSet<_> = call.ids.iter().collect();
    let pressure = call.op == Op::Pressure;
    if ids.len() != call.ids.len() || (pressure && !ids.is_empty()) || (!pressure && ctx.health) {
        return Err(refused());
    }
    let rows: Vec<_> = ctx
        .rows
        .iter()
        .filter(|r| !pressure && (ids.is_empty() || ids.contains(&r.id)))
        .collect();
    if !ids.is_empty() && rows.len() != ids.len() {
        return Err(refused());
    }
    let split = (call.op == Op::Simulate).then(|| {
        split_bytes(
            rows.iter()
                .map(|r| (ItemAction::for_candidate(r.local), r.bytes)),
        )
    });
    let available = match call.op {
        Op::Pressure => ctx
            .pressure
            .as_ref()
            .is_some_and(|p| !p["sample"].is_null()),
        Op::Activity => rows.iter().all(|r| r.signals.usage_known),
        _ => true,
    };
    let tokens: Vec<_> = rows.iter().map(|r| r.id.clone()).collect();
    let value = match call.op {
        Op::Pressure => ctx.pressure.clone().unwrap_or(Value::Null),
        Op::Simulate => json!({"immediateAndQuarantine":split}),
        Op::Selection => {
            json!({"count":rows.len(),"bytes":rows.iter().map(|r|r.bytes).sum::<u64>(),"vendor":"no rule; keep"})
        }
        Op::Activity => {
            json!({"active":rows.iter().filter(|r|r.signals.active).map(|r|&r.id).collect::<Vec<_>>()})
        }
        Op::Rebuild => {
            json!({"locked":rows.iter().filter_map(|r|r.signals.locked_by.map(|m|(&r.id,m))).collect::<Vec<_>>()})
        }
    };
    let result = json!({"op":call.op,"ids":call.ids,"available":available,"result":value});
    Ok((
        Trace {
            round,
            op: call.op,
            count: rows.len(),
            split,
            available,
            pressure: pressure.then_some(value),
            tokens,
        },
        result,
    ))
}

impl Answer {
    fn round(&mut self, ctx: &Context, reply: Reply, round: usize) -> Result<Value, String> {
        if round > 2 || reply.calls.len() > 5 || !reply.answer.is_empty() || !reply.items.is_empty()
        {
            return Err(refused());
        }
        let mut operations = HashSet::new();
        let mut answers = vec![];
        for call in reply.calls {
            if !operations.insert(call.op) {
                return Err(refused());
            }
            let (trace, value) = consult(call, ctx, round)?;
            self.trace.push(trace);
            answers.push(value);
        }
        Ok(Value::Array(answers))
    }

    fn conclude(&mut self, ctx: &Context, reply: Reply) -> Result<(), String> {
        if reply.answer.trim().is_empty()
            || reply.answer.chars().count() > 4000
            || reply.items.len() > ctx.rows.len()
        {
            return Err(refused());
        }
        let mut seen = HashSet::new();
        for v in reply.items {
            let row = ctx.rows.iter().find(|r| r.id == v.id).ok_or_else(refused)?;
            if !seen.insert(v.id.clone()) || v.why.trim().is_empty() || v.why.chars().count() > 600
            {
                return Err(refused());
            }
            let destination =
                assessment::destination(row.local, row.reason, v.decision == Decision::Review);
            self.findings.push(Finding {
                id: row.local.id.clone(),
                token: v.id,
                reason: row.reason,
                destination,
                why: if destination == "keep" && v.decision == Decision::Review {
                    String::new()
                } else {
                    v.why
                },
                signals: row.signals.clone(),
            });
        }
        self.covered = self.findings.len();
        let contradicted = self.findings.iter().any(|item| item.why.is_empty());
        self.answer = if contradicted {
            i18n::t("chat.reason.unknown")
        } else {
            reply.answer
        };
        Ok(())
    }
}

pub fn execute(
    mut selection: Selection,
    runner: &dyn AiRunner,
    started: Instant,
    cancel: &AtomicBool,
    ctx: &Context,
    question: &str,
    previous: Option<&(String, String)>,
) -> Result<Answer, String> {
    let mut trace_data = Vec::new();
    let mut result = Answer {
        answer: String::new(),
        provider: AiProvider::None,
        preference: Preference::default(),
        fallback: None,
        findings: vec![],
        trace: vec![],
        total: ctx.total,
        covered: 0,
        read_at: ctx.pressure.as_ref().and_then(|p| p["readAt"].as_u64()),
    };
    for round in 1..=3 {
        let prompt = match ctx.prompt(question, previous, &trace_data) {
            Ok(prompt) => prompt,
            Err(message) if round > 1 => {
                result.answer = message;
                return Ok(result);
            }
            Err(message) => return Err(message),
        };
        let run = selection.execute(started, runner, &prompt, cancel, |_, v| {
            Ok(serde_json::from_value::<Reply>(v.clone()))
        });
        let Some((provider, reply)) = run.answer else {
            return Err(run.reason.unwrap_or_else(refused));
        };
        let reply = reply.map_err(|_| refused())?;
        let index = selection
            .targets
            .iter()
            .position(|t| t.provider == provider)
            .ok_or_else(refused)?;
        selection.targets.drain(..index);
        result.provider = provider;
        result.preference = selection.targets[0].preference.clone();
        if run.reason.is_some() {
            result.fallback = run.reason
        }
        if reply.calls.is_empty() {
            result.conclude(ctx, reply)?;
            return Ok(result);
        }
        trace_data.push(result.round(ctx, reply, round)?);
    }
    Err(refused())
}
