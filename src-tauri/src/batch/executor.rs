//! Execução do lote confirmado (CAP-execution): confere cada item de novo (RULE-05), apaga, move o
//! incerto para a quarentena (copia, confere, apaga a origem, RULE-06) ou roda o comando oficial,
//! pede a elevação uma vez para os itens que precisam dela, para no "Cancelar" depois do item atual,
//! grava o diário antes de cada passo e registra o lote no Histórico. O lote automático passa,
//! antes da revalidação de cada item, pelas exclusões da limpeza automática (`run_guarded`).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::actions::{self, ToolRunner};
use super::journal::{self, Journal, JournalState};
use super::revalidate::{self, Revalidation, RevalidationContext};
use super::{BatchItem, BatchStatus, BatchView, ConfirmedBatch, ItemAction, ItemOutcome, ItemStatus, ItemStep};
use crate::elevated::{ElevatedOutcome, ElevatedRequest, ElevatedRunner};
use crate::history::{self, AuditEvent};
use crate::i18n;
use crate::quarantine::index::{QuarantineRecord, RecordState};
use crate::quarantine::transfer::{self, FileCopier, MoveFailure, MoveStep, MovedItem};
use crate::quarantine::{self, QuarantinePlan};
use crate::scan::protect::Protector;

// Chaves dos motivos nos arquivos de idioma; o texto gravado no item sai no idioma em uso.
pub const CANCELLED: &str = "batch_exec.reason.cancelled";
pub const UAC_REFUSED: &str = "batch_exec.reason.uac_refused";
pub const NOT_STARTED: &str = "batch_exec.reason.not_started";

/// Conferência extra de cada item na hora de agir: `Some(motivo)` pula o item.
pub type ItemGuard<'g> = &'g dyn Fn(&BatchItem) -> Option<String>;

/// Recebe cada mudança do lote (a tela acompanha por evento).
pub trait BatchObserver {
    fn changed(&mut self, view: &BatchView);
}

pub struct SilentBatchObserver;
impl BatchObserver for SilentBatchObserver {
    fn changed(&mut self, _view: &BatchView) {}
}

/// Tudo de que a execução precisa, sem ler o ambiente: os testes montam o seu.
pub struct ExecEnv<'a> {
    pub data_dir: &'a Path,
    pub protector: &'a Protector,
    /// Caminhos protegidos do usuário no momento da execução.
    pub user_paths: &'a [String],
    pub clock: &'a dyn Fn() -> i64,
    /// Espaço livre do C: agora (`None` sem leitura).
    pub free_space: &'a dyn Fn() -> Option<u64>,
    pub cancel: &'a AtomicBool,
    pub tools: &'a dyn ToolRunner,
    pub elevation: &'a dyn ElevatedRunner,
    /// Cópia dos arquivos da quarentena.
    pub copier: &'a dyn FileCopier,
    /// Espaço livre no drive do destino da quarentena (`None` sem leitura).
    pub dest_free_space: &'a dyn Fn(&Path) -> Option<u64>,
}

fn freed(before: Option<u64>, after: Option<u64>) -> Option<u64> {
    Some(after?.saturating_sub(before?))
}

fn journal_failure(err: std::io::Error) -> String {
    i18n::t_with("batch_exec.error.journal_write", &[("err", &err)])
}

fn move_step(step: MoveStep) -> ItemStep {
    match step {
        MoveStep::Copying => ItemStep::Copying,
        MoveStep::Verifying => ItemStep::Verifying,
        MoveStep::DeletingSource => ItemStep::DeletingSource,
    }
}

/// Guarda no índice um item que ficou na quarentena; uma falha de gravação vira observação do item
/// (o manifesto no destino ainda o guarda).
fn save_record(env: &ExecEnv<'_>, batch_id: &str, index: usize, item: &BatchItem, plan: &QuarantinePlan, moved: MovedItem, state: RecordState) -> Option<String> {
    let record = QuarantineRecord::new(batch_id, index, item, plan, moved, (env.clock)(), state);
    quarantine::index::add(env.data_dir, record)
        .err()
        .map(|err| i18n::t_with("batch_exec.error.quarantine_index_write", &[("err", &err)]))
}

struct Run<'r> {
    env: &'r ExecEnv<'r>,
    guard: ItemGuard<'r>,
    observer: &'r mut dyn BatchObserver,
    journal: Journal,
    view: BatchView,
    scan_started_at_ms: i64,
    active_project_days: u32,
    quarantine: QuarantinePlan,
}

impl Run<'_> {
    fn now(&self) -> i64 {
        (self.env.clock)()
    }

    fn free(&self) -> Option<u64> {
        (self.env.free_space)()
    }

    fn context(&self) -> RevalidationContext<'_> {
        RevalidationContext {
            protector: self.env.protector,
            user_paths: self.env.user_paths,
            scan_started_at_ms: self.scan_started_at_ms,
            now_ms: self.now(),
            active_project_days: self.active_project_days,
        }
    }

    /// Grava o passo no diário e só então o mostra e deixa executar.
    fn begin_step(&mut self, index: usize, step: ItemStep) -> Result<(), String> {
        let at = self.now();
        self.journal.step(index, step, at).map_err(journal_failure)?;
        let item = &mut self.view.items[index];
        item.status = ItemStatus::Running;
        item.step = Some(step);
        self.observer.changed(&self.view);
        Ok(())
    }

    fn settle(&mut self, index: usize, item: &BatchItem, outcome: ItemOutcome) {
        // Se esta linha não for gravada, a retomada encontra o item já resolvido no disco.
        let _ = self.journal.result(index, &outcome);
        history::audit(self.env.data_dir, self.now(), &AuditEvent::item(&self.view.id, item, &outcome));
        self.view.items[index].apply(&outcome);
        self.observer.changed(&self.view);
    }

    fn item(&mut self, index: usize, item: &BatchItem) -> Result<(), String> {
        self.begin_step(index, ItemStep::Revalidating)?;
        if let Some(reason) = (self.guard)(item) {
            self.settle(index, item, ItemOutcome::skipped(reason));
            return Ok(());
        }
        if item.action == ItemAction::Quarantine {
            let outcome = self.quarantine_item(index, item)?;
            self.settle(index, item, outcome);
            return Ok(());
        }
        let (entries, note) = match revalidate::revalidate(item, &self.context()) {
            Revalidation::Skip(reason) => {
                self.settle(index, item, ItemOutcome::skipped(reason));
                return Ok(());
            }
            Revalidation::Proceed { entries, note } => (entries, note),
        };
        let outcome = if item.action == ItemAction::Command {
            self.run_command(index, item)?
        } else {
            if entries.len() < item.entries.len() {
                let positions = item.entries.iter().enumerate()
                    .filter_map(|(i, path)| entries.contains(path).then_some(i)).collect();
                self.journal.write(&journal::JournalLine::Eligible { index, positions }).map_err(journal_failure)?;
            }
            self.delete(index, item, &entries, note)?
        };
        self.settle(index, item, outcome);
        Ok(())
    }

    /// RULE-06: sem destino ou sem espaço, o incerto é pulado e nunca apagado de vez (AC-29); com
    /// destino, copia, confere e só então apaga a origem (AC-28).
    fn quarantine_item(&mut self, index: usize, item: &BatchItem) -> Result<ItemOutcome, String> {
        let env = self.env;
        let plan = self.quarantine.clone();
        if let Err(reason) = quarantine::prepare_destination(&plan.dir, item.estimated_bytes, env.dest_free_space) {
            return Ok(ItemOutcome::skipped(reason));
        }
        let (entries, note) = match revalidate::revalidate(item, &self.context()) {
            Revalidation::Skip(reason) => return Ok(ItemOutcome::skipped(reason)),
            Revalidation::Proceed { entries, note } => (entries, note),
        };
        let batch_id = self.view.id.clone();
        let item_dir = quarantine::item_dir(&plan.dir, &batch_id, index);
        let targets = quarantine::stored_entries(&item_dir, &item.entries, &entries);
        let before = self.free();
        let mut skipped = false;
        let moved = transfer::move_entries(&targets, &item_dir, env.copier, &mut |step| {
            self.begin_step(index, move_step(step))?;
            // A project can reopen during a long copy. Stop before removing any source file.
            if step == MoveStep::DeletingSource && let Some(reason) = (self.guard)(item) {
                skipped = true;
                return Err(reason);
            }
            if !revalidate::still_identical(item, &entries) {
                skipped = true;
                return Err(i18n::t(revalidate::SKIP_CHANGED));
            }
            Ok(())
        });
        let freed = freed(before, self.free());
        Ok(match moved {
            Ok(moved) => {
                let transferred_bytes = moved.size_bytes;
                self.view.quarantined_bytes += transferred_bytes;
                let moved_note = moved.note.clone();
                let saved = save_record(env, &batch_id, index, item, &plan, moved, RecordState::Active);
                ItemOutcome { transferred_bytes, ..ItemOutcome::done(quarantine::join_notes([note, moved_note, saved]), freed) }
            }
            Err(MoveFailure::SourceIntact(reason) | MoveFailure::RolledBack(reason)) => ItemOutcome::failed(reason, None),
            Err(MoveFailure::Held { reason, moved }) => {
                let held = MovedItem { note: Some(reason.clone()), ..moved };
                let saved = save_record(env, &batch_id, index, item, &plan, held, RecordState::Held);
                ItemOutcome::failed(quarantine::join_notes([Some(reason), saved]).unwrap_or_default(), None)
            }
            Err(MoveFailure::Journal(reason)) if skipped => ItemOutcome::skipped(reason),
            Err(MoveFailure::Journal(reason)) => return Err(reason),
        })
    }

    fn delete(&mut self, index: usize, item: &BatchItem, entries: &[PathBuf], note: Option<String>) -> Result<ItemOutcome, String> {
        self.begin_step(index, ItemStep::Deleting)?;
        if let Some(reason) = (self.guard)(item) {
            return Ok(ItemOutcome::skipped(reason));
        }
        let before = self.free();
        if !revalidate::still_identical(item, entries) {
            return Ok(ItemOutcome::skipped(i18n::t(revalidate::SKIP_CHANGED)));
        }
        let removal = actions::remove_entries(entries);
        let freed = freed(before, self.free());
        Ok(match removal.reason() {
            Some(reason) => ItemOutcome::failed(reason, freed),
            None => ItemOutcome::done(note, freed),
        })
    }

    fn run_command(&mut self, index: usize, item: &BatchItem) -> Result<ItemOutcome, String> {
        let Some(command) = actions::tool_command(&item.rule, &item.path, item.via.as_deref()) else {
            return Ok(ItemOutcome::failed(i18n::t("batch_exec.error.no_command"), None));
        };
        self.begin_step(index, ItemStep::Command)?;
        if let Some(reason) = (self.guard)(item) {
            return Ok(ItemOutcome::skipped(reason));
        }
        let before = self.free();
        let result = self.env.tools.run(&command);
        let freed = freed(before, self.free());
        Ok(match result {
            Ok(()) => ItemOutcome::done(None, freed),
            Err(reason) => ItemOutcome::failed(reason, freed),
        })
    }

    /// Itens que precisam de administrador: conferidos um a um, depois uma única elevação (AC-55).
    fn elevated_group(&mut self, items: &[BatchItem], start: usize, end: usize) -> Result<(), String> {
        let mut kept: Vec<(usize, Vec<PathBuf>, Option<String>)> = Vec::new();
        for (index, item) in items.iter().enumerate().take(end).skip(start) {
            self.begin_step(index, ItemStep::Revalidating)?;
            if let Some(reason) = (self.guard)(item) {
                self.settle(index, item, ItemOutcome::skipped(reason));
                continue;
            }
            match revalidate::revalidate(item, &self.context()) {
                Revalidation::Skip(reason) => self.settle(index, item, ItemOutcome::skipped(reason)),
                Revalidation::Proceed { entries, note } => kept.push((index, entries, note)),
            }
        }
        if kept.is_empty() {
            return Ok(());
        }
        for (index, _, _) in &kept {
            self.begin_step(*index, ItemStep::Elevating)?;
        }
        let request = ElevatedRequest::clean_windows_temp(kept.iter().flat_map(|(_, entries, _)| entries.clone()).collect());
        let before = self.free();
        let outcome = self.env.elevation.run(&request);
        let total = freed(before, self.free());
        let estimated: u64 = kept.iter().map(|(index, _, _)| items[*index].estimated_bytes).sum();
        let count = kept.len() as u64;
        for (index, entries, note) in kept {
            let item = &items[index];
            // Uma só elevação para todos: o medido é repartido pelo tamanho estimado de cada item.
            let share = total.map(|t| match estimated {
                0 => t / count,
                _ => (u128::from(t) * u128::from(item.estimated_bytes) / u128::from(estimated)) as u64,
            });
            let result = match &outcome {
                ElevatedOutcome::Refused => ItemOutcome::failed(i18n::t(UAC_REFUSED), None),
                ElevatedOutcome::Failed(reason) => ItemOutcome::failed(reason.clone(), share),
                ElevatedOutcome::Done(results) => {
                    let failures: Vec<_> = results
                        .iter()
                        .filter(|r| r.error.is_some() && entries.contains(&r.path))
                        .collect();
                    match failures.first() {
                        None => ItemOutcome::done(note, share),
                        Some(first) => {
                            let more = if failures.len() > 1 { i18n::t_with("batch_exec.error.and_more", &[("more", &(failures.len() - 1))]) } else { String::new() };
                            let why = first.error.clone().unwrap_or_default();
                            ItemOutcome::failed(format!("{why}: {}{more}", first.path.display()), share)
                        }
                    }
                }
            };
            self.settle(index, item, result);
        }
        Ok(())
    }

    fn skip_rest(&mut self, items: &[BatchItem], from: usize, reason: &str) {
        for (index, item) in items.iter().enumerate().skip(from) {
            if matches!(self.view.items[index].status, ItemStatus::Waiting | ItemStatus::Running) {
                self.settle(index, item, ItemOutcome::not_processed(reason));
            }
        }
    }
}

/// Executa o lote confirmado e devolve o resultado, já registrado no Histórico.
pub fn run(batch: ConfirmedBatch, env: &ExecEnv<'_>, observer: &mut dyn BatchObserver) -> BatchView {
    run_guarded(batch, env, &|_| None, observer)
}

/// Como [`run`], conferindo `guard` em cada item antes da revalidação (as exclusões da limpeza
/// automática, RULE-06 e RULE-13: conferidas de novo na hora de sair).
pub fn run_guarded(batch: ConfirmedBatch, env: &ExecEnv<'_>, guard: ItemGuard<'_>, observer: &mut dyn BatchObserver) -> BatchView {
    let mut view = BatchView::for_batch(&batch);
    view.free_before_bytes = (env.free_space)();
    observer.changed(&view);
    let journal = match Journal::start(env.data_dir, &batch, view.free_before_bytes) {
        Ok(journal) => journal,
        Err(err) => {
            // Sem diário, nada é tocado no disco.
            let reason = journal_failure(err);
            for item in &mut view.items {
                item.apply(&ItemOutcome::not_processed(reason.clone()));
            }
            view.finish(BatchStatus::Interrupted, (env.free_space)(), (env.clock)());
            let _ = history::append_batch(env.data_dir, &view);
            observer.changed(&view);
            return view;
        }
    };
    history::audit(env.data_dir, (env.clock)(), &AuditEvent::batch_confirmed(&batch));
    let mut run = Run {
        env,
        guard,
        observer,
        journal,
        view,
        scan_started_at_ms: batch.scan_started_at_ms(),
        active_project_days: batch.active_project_days(),
        quarantine: batch.quarantine().clone(),
    };
    let items = batch.items();
    let mut status = BatchStatus::Done;
    let mut index = 0;
    while index < items.len() {
        if env.cancel.load(Ordering::SeqCst) {
            run.view.cancel_requested = true;
            run.skip_rest(items, index, &i18n::t(CANCELLED));
            status = BatchStatus::Cancelled;
            break;
        }
        let result = if items[index].action == ItemAction::Elevated {
            let end = index + items[index..].iter().take_while(|i| i.action == ItemAction::Elevated).count();
            run.elevated_group(items, index, end).map(|()| end)
        } else {
            run.item(index, &items[index]).map(|()| index + 1)
        };
        match result {
            Ok(next) => index = next,
            Err(reason) => {
                run.skip_rest(items, index, &reason);
                status = BatchStatus::Interrupted;
                break;
            }
        }
    }
    // A pasta do lote no destino sai quando nenhum item ficou nela.
    let _ = std::fs::remove_dir(quarantine::batch_dir(&batch.quarantine().dir, batch.id()));
    let free_after = (env.free_space)();
    let now = (env.clock)();
    run.view.finish(status, free_after, now);
    let _ = run.journal.end(status);
    if history::append_batch(env.data_dir, &run.view).is_ok() {
        let _ = run.journal.remove();
    }
    history::audit(env.data_dir, now, &AuditEvent::batch_finished(&run.view));
    run.observer.changed(&run.view);
    run.view
}

/// Termina de apagar um item confirmado que o app deixou pela metade, sem passar por nada protegido.
fn resume_delete(item: &BatchItem, state: &JournalState, env: &ExecEnv<'_>, guard: ItemGuard<'_>) -> ItemOutcome {
    let ctx = RevalidationContext {
        protector: env.protector,
        user_paths: env.user_paths,
        scan_started_at_ms: state.scan_started_at_ms,
        now_ms: (env.clock)(),
        active_project_days: state.active_project_days,
    };
    if item.entries.iter().all(|path| matches!(path.try_exists(), Ok(false))) {
        return ItemOutcome::done(Some(i18n::t("batch_exec.recover.finished_on_reopen")), None);
    }
    let (remaining, note) = match revalidate::check(item, &ctx, true) {
        Revalidation::Skip(reason) => return ItemOutcome::skipped(reason),
        Revalidation::Proceed { entries, note } => (entries, note),
    };
    if let Some(reason) = guard(item) {
        return ItemOutcome::skipped(reason);
    }
    let before = (env.free_space)();
    let removal = actions::remove_entries(&remaining);
    let freed = freed(before, (env.free_space)());
    match removal.reason() {
        Some(reason) => ItemOutcome::failed(reason, freed),
        None => ItemOutcome::done(quarantine::join_notes([note, Some(i18n::t("batch_exec.recover.finished_on_reopen"))]), freed),
    }
}

/// Item que estava indo para a quarentena quando o app fechou (AC-32): durante a cópia ou a
/// conferência, a origem está inteira e a cópia parcial sai; apagando a origem, o que saiu volta a
/// partir da cópia conferida. Nada fica pela metade nem sem cópia.
fn resume_quarantine(state: &JournalState, index: usize, step: ItemStep, env: &ExecEnv<'_>) -> ItemOutcome {
    let item = &state.items[index];
    let Some(plan) = &state.quarantine else {
        return ItemOutcome::failed(i18n::t("batch_exec.recover.quarantine_no_target"), None);
    };
    let item_dir = quarantine::item_dir(&plan.dir, &state.id, index);
    if step != ItemStep::DeletingSource {
        let reason = i18n::t("batch_exec.recover.copy_interrupted");
        return match transfer::discard_copy(&item_dir) {
            None => ItemOutcome::not_processed(reason),
            Some(left) => ItemOutcome::not_processed(i18n::t_with("quarantine_op.partial_copy_left", &[("reason", &reason), ("left", &left)])),
        };
    }
    let targets = quarantine::stored_entries(&item_dir, &item.entries, &item.entries);
    match transfer::roll_back(&targets, &item_dir, env.copier) {
        Ok(()) => ItemOutcome::not_processed(i18n::t("batch_exec.recover.source_rolled_back")),
        Err(left) => {
            let reason = i18n::t_with("batch_exec.recover.source_held", &[("left", &left)]);
            let held = MovedItem { size_bytes: transfer::stored_size(&targets), entries: targets, note: Some(reason.clone()) };
            let saved = save_record(env, &state.id, index, item, plan, held, RecordState::Held);
            ItemOutcome::failed(quarantine::join_notes([Some(reason), saved]).unwrap_or_default(), None)
        }
    }
}

fn reason_or_unknown(outcome: &ItemOutcome) -> String {
    outcome.reason.clone().unwrap_or_else(|| i18n::t("batch_exec.recovery.unknown_reason"))
}

fn recovery_note(item: &BatchItem, step: ItemStep, outcome: &ItemOutcome) -> String {
    let path = &item.path;
    match (step, outcome.status) {
        (ItemStep::Deleting, ItemStatus::Done) => i18n::t_with("batch_exec.recovery.deleting_done", &[("path", path)]),
        (ItemStep::Deleting, _) => i18n::t_with("batch_exec.recovery.deleting_failed", &[("path", path), ("reason", &reason_or_unknown(outcome))]),
        (ItemStep::Revalidating, _) => i18n::t_with("batch_exec.recovery.revalidating", &[("path", path)]),
        (ItemStep::Command, _) => i18n::t_with("batch_exec.recovery.command", &[("path", path)]),
        (ItemStep::Elevating, _) => i18n::t("batch_exec.recovery.elevating"),
        (ItemStep::Copying | ItemStep::Verifying, _) => i18n::t_with("batch_exec.recovery.copying", &[("path", path)]),
        (ItemStep::DeletingSource, ItemStatus::Failed) => {
            i18n::t_with("batch_exec.recovery.source_failed", &[("path", path), ("reason", &reason_or_unknown(outcome))])
        }
        (ItemStep::DeletingSource, _) => i18n::t_with("batch_exec.recovery.source_rolled_back", &[("path", path)]),
    }
}

/// Retoma o lote que o diário mostra interrompido (AC-32): o item em andamento é terminado ou
/// marcado com o motivo; os que não começaram ficam "não processado" e só rodam num novo lote.
/// Devolve `None` quando o diário era de um lote que já tinha terminado.
pub fn recover(state: JournalState, env: &ExecEnv<'_>, observer: &mut dyn BatchObserver) -> Option<BatchView> {
    recover_guarded(state, env, &|_| None, observer)
}

pub fn recover_guarded(
    state: JournalState, env: &ExecEnv<'_>, guard: ItemGuard<'_>, observer: &mut dyn BatchObserver,
) -> Option<BatchView> {
    let mut view = BatchView::new(&state.id, state.trigger, state.confirmed_at_ms, &state.items);
    view.origin = state.origin;
    view.free_before_bytes = state.free_before_bytes;
    for (item, outcome) in view.items.iter_mut().zip(&state.outcomes) {
        if let Some(outcome) = outcome {
            item.apply(outcome);
            view.quarantined_bytes += outcome.transferred_bytes;
        }
    }
    if let Some(status) = state.end {
        if !history::has_batch(env.data_dir, &state.id) {
            view.finish(status, None, (env.clock)());
            let _ = history::append_batch(env.data_dir, &view);
        }
        journal::discard(env.data_dir);
        return None;
    }
    view.interrupted_at_ms = Some(state.last_at_ms.unwrap_or(state.confirmed_at_ms));
    if let Some((index, step)) = state.in_progress {
        view.items[index].status = ItemStatus::Running;
        view.items[index].step = Some(step);
    }
    observer.changed(&view);
    if let Some((index, step)) = state.in_progress {
        let item = &state.items[index];
        let outcome = match step {
            ItemStep::Revalidating => ItemOutcome::not_processed(i18n::t("batch_exec.recover.before_revalidation")),
            ItemStep::Deleting => resume_delete(item, &state, env, guard),
            ItemStep::Command => ItemOutcome::failed(i18n::t("batch_exec.recover.during_command"), None),
            ItemStep::Elevating => ItemOutcome::failed(i18n::t("batch_exec.recover.during_elevation"), None),
            ItemStep::Copying | ItemStep::Verifying | ItemStep::DeletingSource => resume_quarantine(&state, index, step, env),
        };
        view.recovery = Some(recovery_note(item, step, &outcome));
        history::audit(env.data_dir, (env.clock)(), &AuditEvent::item(&view.id, item, &outcome));
        view.items[index].apply(&outcome);
    }
    if let Some(plan) = &state.quarantine {
        let _ = std::fs::remove_dir(quarantine::batch_dir(&plan.dir, &state.id));
    }
    for item in view.items.iter_mut().filter(|i| matches!(i.status, ItemStatus::Waiting | ItemStatus::Running)) {
        item.apply(&ItemOutcome::not_processed(i18n::t(NOT_STARTED)));
    }
    view.finish(BatchStatus::Interrupted, (env.free_space)(), (env.clock)());
    let _ = history::append_batch(env.data_dir, &view);
    history::audit(env.data_dir, (env.clock)(), &AuditEvent::batch_finished(&view));
    journal::discard(env.data_dir);
    observer.changed(&view);
    Some(view)
}
