//! O que sai da máquina (AC-14, RULE-07): só metadados — caminho, tamanho, idade, regra e data do
//! último commit — agrupados por regra e projeto, numa chamada por análise, com limite por chamada.
//! Nenhum arquivo é aberto aqui: tudo vem do relatório da varredura.
use std::collections::HashMap;

use serde::Serialize;

use crate::i18n;
use crate::scan::Candidate;
use crate::scan::catalog::{self, Category};
use crate::scan::project::DAY_MS;

/// Limite por chamada: os grupos que não couberem ficam com o texto da regra (BR-21).
pub const MAX_ITEMS_PER_CALL: usize = 150;
pub const MAX_GROUPS_JSON_CHARS: usize = 40_000;

/// Schema da resposta, o mesmo para o `--json-schema` do Claude Code e o `--output-schema` do Codex.
pub const RESPONSE_SCHEMA: &str = r#"{"type":"object","additionalProperties":false,"required":["reviews"],"properties":{"reviews":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["target","risk","explanation","regenerable","regenCost","recommendation"],"properties":{"target":{"type":"string"},"risk":{"type":"string","enum":["low","medium","high"]},"explanation":{"type":"string"},"regenerable":{"type":"boolean"},"regenCost":{"type":"string"},"recommendation":{"type":"string","enum":["delete","quarantine","keep"]}}}}}}"#;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayloadItem {
    pub id: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub size_bytes: u64,
    pub age_days: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayloadGroup {
    pub id: String,
    pub rule: &'static str,
    pub category: Category,
    pub project: Option<String>,
    /// Data do último commit do projeto (AAAA-MM-DD).
    pub last_commit: Option<String>,
    pub active_project: bool,
    pub items: Vec<PayloadItem>,
}

#[derive(Debug, Clone, Default)]
pub struct Payload {
    pub groups: Vec<PayloadGroup>,
    /// Id curto do item (`i3`) → id do candidato.
    pub item_ids: HashMap<String, String>,
    /// Id do grupo (`g2`) → ids dos candidatos.
    pub group_ids: HashMap<String, Vec<String>>,
    pub sent_count: usize,
    pub not_sent_count: usize,
}

/// Data civil (AAAA-MM-DD, UTC) de um instante em ms.
pub fn date_text(ms: i64) -> String {
    // Algoritmo de dias para data civil de Howard Hinnant.
    let z = ms.div_euclid(DAY_MS) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Só o que pode ser marcado vai para a IA: protegidos e operações especiais nunca saem.
fn is_reviewable(candidate: &Candidate) -> bool {
    candidate.protection.is_none() && matches!(candidate.rule_category, Category::Regenerable | Category::Uncertain)
}

fn age_days(candidate: &Candidate, now_ms: i64) -> Option<i64> {
    candidate
        .newest_ms
        .map(|newest| (now_ms - newest).max(0) / DAY_MS)
        .or(candidate.older_than_days.map(i64::from))
}

/// Regra e raiz do projeto: a chave de um grupo.
type GroupKey = (&'static str, Option<String>);

/// Agrupa por regra e projeto, do grupo maior para o menor, e inclui grupos enquanto couberem.
/// Um grupo que não cabe inteiro leva os seus maiores itens até o limite; o resto fica com o texto
/// da regra e entra em `not_sent_count`.
pub fn build(candidates: &[Candidate], now_ms: i64) -> Payload {
    let mut keyed: Vec<(GroupKey, Vec<&Candidate>)> = Vec::new();
    for candidate in candidates.iter().filter(|c| is_reviewable(c)) {
        let key = (candidate.rule, candidate.project.as_ref().map(|p| p.root.clone()));
        match keyed.iter_mut().find(|(k, _)| *k == key) {
            Some((_, members)) => members.push(candidate),
            None => keyed.push((key, vec![candidate])),
        }
    }
    let total = |members: &[&Candidate]| members.iter().map(|c| c.size_bytes).sum::<u64>();
    keyed.sort_by_key(|(_, members)| std::cmp::Reverse(total(members)));

    let mut payload = Payload::default();
    let mut chars = 0;
    for ((rule, root), mut members) in keyed {
        members.sort_by_key(|c| std::cmp::Reverse(c.size_bytes));
        let project = members[0].project.as_ref();
        let mut group = PayloadGroup {
            id: format!("g{}", payload.groups.len() + 1),
            rule,
            category: catalog::rule(rule).category,
            project: root,
            last_commit: project.and_then(|p| p.last_commit_ms).map(date_text),
            active_project: project.is_some_and(|p| p.is_active),
            items: Vec::new(),
        };
        let mut size = serde_json::to_string(&group).map(|text| text.len()).unwrap_or(usize::MAX);
        let mut taken = Vec::new();
        for candidate in &members {
            let item = PayloadItem {
                id: format!("i{}", payload.item_ids.len() + taken.len() + 1),
                path: candidate.path.clone(),
                label: candidate.label.clone(),
                size_bytes: candidate.size_bytes,
                age_days: age_days(candidate, now_ms),
            };
            let item_size = serde_json::to_string(&item).map(|text| text.len() + 1).unwrap_or(usize::MAX);
            if payload.sent_count + taken.len() >= MAX_ITEMS_PER_CALL || chars + size + item_size > MAX_GROUPS_JSON_CHARS {
                break;
            }
            size += item_size;
            group.items.push(item);
            taken.push(*candidate);
        }
        payload.not_sent_count += members.len() - taken.len();
        if taken.is_empty() {
            continue;
        }
        chars += size;
        payload.sent_count += taken.len();
        for (item, candidate) in group.items.iter().zip(&taken) {
            payload.item_ids.insert(item.id.clone(), candidate.id.clone());
        }
        payload.group_ids.insert(group.id.clone(), taken.iter().map(|c| c.id.clone()).collect());
        payload.groups.push(group);
    }
    payload
}

/// Instruções internas em pt-BR, as regras presentes e os grupos. A explicação e o custo de
/// regenerar são pedidos no idioma em uso, pelo nome e pela etiqueta do arquivo (CAP-app-i18n-ai).
/// Vai pela entrada padrão da CLI.
pub fn prompt(payload: &Payload, now_ms: i64) -> String {
    let mut rules: Vec<&'static str> = payload.groups.iter().map(|g| g.rule).collect();
    rules.dedup();
    rules.sort_unstable();
    rules.dedup();
    let rule_lines: String = rules
        .iter()
        .map(|id| {
            let info = catalog::rule(id);
            let category = if info.category == Category::Regenerable { "regenerable" } else { "uncertain" };
            format!("- {id} ({category}): {} Custo de regenerar pela regra: {}\n", info.explanation(), info.regen_cost())
        })
        .collect();
    let groups = serde_json::to_string(&payload.groups).unwrap_or_else(|_| "[]".to_string());
    format!(
        "Você revisa candidatos de limpeza de disco para o Aioson OS Monitor, um app que libera espaço no C: de um desenvolvedor no Windows. Hoje é {today}.\n\
As regras do app já encontraram e classificaram cada item. Você recebe só metadados: caminho, tamanho, idade em dias, regra e data do último commit do projeto. Nenhum conteúdo de arquivo foi enviado. Não use ferramentas, não leia arquivos e não execute nada: responda só com o JSON do schema.\n\
\n\
Devolva uma entrada por grupo, com \"target\" igual ao id do grupo (g1, g2…). Se um item do grupo pedir avaliação diferente da do grupo, acrescente uma entrada com \"target\" igual ao id do item (i1, i2…).\n\
- risk: low, medium ou high, o risco de perder algo que não volta.\n\
- explanation: no idioma {language}, até 200 caracteres: o que é o item e por que pode sair ou deve ficar.\n\
- regenerable: true se a ferramenta de origem recria o item sozinha.\n\
- regenCost: no idioma {language}, até 120 caracteres: o que custa recriar (comando, tempo, rede).\n\
- recommendation: delete (apagar de vez), quarantine (mover para a quarentena reversível no D:) ou keep (manter por agora).\n\
Você só pode manter ou rebaixar a categoria da regra: um grupo regenerable aceita delete, quarantine ou keep; um grupo uncertain aceita quarantine ou keep. activeProject: true quer dizer commit ou mudança recente no projeto.\n\
\n\
Regras:\n{rule_lines}\n\
Grupos:\n{groups}\n",
        today = date_text(now_ms),
        language = i18n::output_language(),
    )
}
