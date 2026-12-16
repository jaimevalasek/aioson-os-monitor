//! CAP-quarantine: copiar, conferir e só então apagar a origem (AC-28), destino indisponível ou
//! sem espaço (AC-29), retomada no meio da cópia (AC-32), restaurar com conflito (AC-35), apagar
//! agora e expirar pela data fixada com relógio simulado (AC-36), destino desconectado (AC-37),
//! manifesto no destino (reinstalar retoma) e trava com o lote (RULE-15), sobre árvores de fixture.
mod common;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};

use aioson_os_monitor_lib::app_state::AppState;
use aioson_os_monitor_lib::batch::actions::{ToolCommand, ToolRunner};
use aioson_os_monitor_lib::batch::executor::{self, ExecEnv, SilentBatchObserver};
use aioson_os_monitor_lib::batch::journal::{self, Journal};
use aioson_os_monitor_lib::batch::{BatchProposal, BatchStatus, BatchView, ConfirmedBatch, ItemStatus, ItemStep};
use aioson_os_monitor_lib::elevated::{ElevatedOutcome, ElevatedRequest, ElevatedRunner};
use aioson_os_monitor_lib::history::{self, QuarantineEventKind};
use aioson_os_monitor_lib::quarantine::index::{self, RecordState};
use aioson_os_monitor_lib::quarantine::transfer::{FileCopier, SystemCopier};
use aioson_os_monitor_lib::quarantine::{self, QuarantineTarget, expiry, restore};
use aioson_os_monitor_lib::scan::catalog;
use aioson_os_monitor_lib::scan::project::DAY_MS;
use aioson_os_monitor_lib::scan::protect::Protector;
use aioson_os_monitor_lib::scan::{Candidate, ScanReport};
use aioson_os_monitor_lib::settings::{LoadedSettings, Settings};
use common::{Fixture, age_tree, junction, missing_drive_dir};

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

struct NoTools;
impl ToolRunner for NoTools {
    fn run(&self, _command: &ToolCommand) -> Result<(), String> {
        Ok(())
    }
}

struct NoElevation;
impl ElevatedRunner for NoElevation {
    fn run(&self, _request: &ElevatedRequest) -> ElevatedOutcome {
        ElevatedOutcome::Refused
    }
}

/// Cópia que estraga o arquivo depois de gravá-lo no destino da quarentena.
struct CorruptingCopier {
    quarantine_root: PathBuf,
}

impl FileCopier for CorruptingCopier {
    fn copy_new(&self, from: &Path, to: &Path) -> io::Result<u64> {
        let len = SystemCopier.copy_new(from, to)?;
        if to.starts_with(&self.quarantine_root) {
            OpenOptions::new().append(true).open(to)?.write_all(b"!")?;
        }
        Ok(len)
    }
}

/// Cópia que funciona para a quarentena e falha no caminho de volta para a origem.
struct NoWayBackCopier {
    quarantine_root: PathBuf,
}

impl FileCopier for NoWayBackCopier {
    fn copy_new(&self, from: &Path, to: &Path) -> io::Result<u64> {
        if !to.starts_with(&self.quarantine_root) {
            return Err(io::Error::other("disco cheio"));
        }
        SystemCopier.copy_new(from, to)
    }
}

/// Espaço livre simulado no drive do destino.
type FreeSpace = Box<dyn Fn(&Path) -> Option<u64>>;

/// Ambiente de execução sobre a fixture, com o destino da quarentena dentro dela.
struct Harness {
    data_dir: PathBuf,
    protector: Protector,
    cancel: AtomicBool,
    copier: Box<dyn FileCopier>,
    dest_free_space: FreeSpace,
    target: QuarantineTarget,
}

impl Harness {
    fn new(fx: &Fixture) -> Self {
        let locations = fx.locations();
        Self {
            data_dir: fx.path("appdata"),
            protector: Protector::new(&locations.claude_home, &locations.codex_home, &[]),
            cancel: AtomicBool::new(false),
            copier: Box::new(SystemCopier),
            dest_free_space: Box::new(|_| None),
            target: fx.quarantine_target(),
        }
    }

    fn root(&self) -> &Path {
        &self.target.dir
    }

    fn env(&self) -> ExecEnv<'_> {
        ExecEnv {
            data_dir: &self.data_dir,
            protector: &self.protector,
            user_paths: &[],
            clock: &now_ms,
            free_space: &|| None,
            cancel: &self.cancel,
            tools: &NoTools,
            elevation: &NoElevation,
            copier: &*self.copier,
            dest_free_space: &*self.dest_free_space,
        }
    }

    fn confirm(&self, report: &ScanReport, ids: &[String], confirmed_at_ms: i64) -> ConfirmedBatch {
        let proposal = BatchProposal::from_report(report, ids, self.target.clone()).unwrap();
        let shown = proposal.view();
        proposal.confirm(&shown.id, confirmed_at_ms).unwrap()
    }

    fn run(&self, report: &ScanReport, ids: &[String]) -> BatchView {
        executor::run(self.confirm(report, ids, now_ms()), &self.env(), &mut SilentBatchObserver)
    }
}

fn only(report: &ScanReport, rule: &str) -> Candidate {
    let found: Vec<&Candidate> = report.candidates.iter().filter(|c| c.rule == rule).collect();
    assert_eq!(found.len(), 1, "one {rule} candidate expected");
    found[0].clone()
}

/// Sessões do Codex com mais de 30 dias: duas entradas (julho e agosto) e três arquivos; dezembro fica.
fn codex_sessions(fx: &Fixture) -> (PathBuf, [PathBuf; 3]) {
    let sessions = fx.path(r"Users\dev\.codex\sessions");
    let files = [
        fx.text(r"Users\dev\.codex\sessions\2026\07\01\rollout-a.jsonl", "julho"),
        fx.text(r"Users\dev\.codex\sessions\2026\08\01\rollout-b.jsonl", "agosto b"),
        fx.text(r"Users\dev\.codex\sessions\2026\08\02\rollout-c.jsonl", "agosto c"),
    ];
    fx.text(r"Users\dev\.codex\sessions\2026\12\03\rollout-new.jsonl", "dezembro");
    age_tree(&sessions.join(r"2026\07"), 60);
    age_tree(&sessions.join(r"2026\08"), 60);
    (sessions, files)
}

/// Pasta criada por engano dentro de um projeto (`Program Files`), com três arquivos.
fn stray_dir(fx: &Fixture) -> PathBuf {
    fx.text(r"dev\online\package.json", "{}");
    for name in ["a.txt", "b.txt", "c.txt"] {
        fx.text(&format!(r"dev\online\Program Files\{name}"), &format!("conteúdo de {name}"));
    }
    fx.path(r"dev\online\Program Files")
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(files_under(&path));
            } else {
                found.push(path);
            }
        }
    }
    found
}

/// AC-28: o incerto sai do C: só depois de a cópia conferir; destino e expiração fixados na confirmação.
#[test]
fn ac28_uncertain_item_is_copied_verified_and_removed_from_the_source() {
    let fx = Fixture::new("quar-move");
    let (sessions, files) = codex_sessions(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::CODEX_SESSIONS);
    assert_eq!(item.entry_count, 2);
    let h = Harness::new(&fx);
    let confirmed_at = now_ms();
    let batch = h.confirm(&report, std::slice::from_ref(&item.id), confirmed_at);
    let batch_id = batch.id().to_string();

    let view = executor::run(batch, &h.env(), &mut SilentBatchObserver);
    assert_eq!(view.status, BatchStatus::Done);
    assert_eq!(view.items[0].status, ItemStatus::Done, "{:?}", view.items[0].reason);
    for file in &files {
        assert!(!file.exists(), "{} left the source", file.display());
    }
    assert!(sessions.join(r"2026\12\03\rollout-new.jsonl").exists(), "entries outside the scan stay");
    let expected_bytes: u64 = ["julho", "agosto b", "agosto c"].iter().map(|t| t.len() as u64).sum();
    assert_eq!(view.quarantined_bytes, expected_bytes);

    let records = index::read(&h.data_dir);
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.state, RecordState::Active);
    assert_eq!(record.root, h.root());
    assert_eq!(record.expires_at_ms, confirmed_at + 7 * DAY_MS, "the expiry is fixed at the confirmation");
    assert_eq!(record.size_bytes, expected_bytes);
    let stored: Vec<String> = files_under(&record.dir).iter().map(|p| fs::read_to_string(p).unwrap()).collect();
    assert_eq!(stored.len(), 3);
    for text in ["julho", "agosto b", "agosto c"] {
        assert!(stored.iter().any(|s| s == text), "{text} is in the quarantine");
    }
    assert!(quarantine::batch_dir(h.root(), &batch_id).join(index::MANIFEST_FILE).is_file(), "the batch leaves a manifest on the destination");
    assert!(!journal::journal_path(&h.data_dir).exists());
    assert_eq!(history::read_batches(&h.data_dir)[0].items[0].status, ItemStatus::Done);
}

/// AC-28: cópia corrompida — a origem fica intacta, a cópia parcial sai e o item aparece como falho.
#[test]
fn ac28_corrupted_copy_leaves_the_source_intact_and_fails_the_item() {
    let fx = Fixture::new("quar-corrupt");
    let (_, files) = codex_sessions(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::CODEX_SESSIONS);
    let mut h = Harness::new(&fx);
    h.copier = Box::new(CorruptingCopier { quarantine_root: h.target.dir.clone() });

    let view = h.run(&report, &[item.id]);
    let result = &view.items[0];
    assert_eq!(result.status, ItemStatus::Failed);
    assert!(result.reason.as_deref().is_some_and(|r| r.starts_with("a cópia não confere com a origem")), "{:?}", result.reason);
    for (file, text) in files.iter().zip(["julho", "agosto b", "agosto c"]) {
        assert_eq!(fs::read_to_string(file).unwrap(), text, "the source is untouched");
    }
    assert!(files_under(h.root()).is_empty(), "no partial copy stays on the destination");
    assert!(index::read(&h.data_dir).is_empty());
}

/// AC-28: a origem trava no meio da remoção — o que já tinha saído volta a partir da cópia conferida.
#[test]
fn ac28_source_locked_midway_is_put_back_from_the_verified_copy() {
    let fx = Fixture::new("quar-locked");
    let stray = stray_dir(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::STRAY_PATH_DIRS);
    let h = Harness::new(&fx);
    // Leitura liberada (a cópia funciona), remoção bloqueada: `a.txt` sai antes, `b.txt` trava.
    let mut lock = common::LockOnStep { path: stray.join("b.txt"), step: ItemStep::DeletingSource, held: None };
    let view = executor::run(h.confirm(&report, &[item.id], now_ms()), &h.env(), &mut lock);
    assert!(lock.held.take().is_some());
    let result = &view.items[0];
    assert_eq!(result.status, ItemStatus::Failed);
    let reason = result.reason.clone().unwrap_or_default();
    assert!(reason.contains("arquivo em uso"), "{reason}");
    assert!(reason.contains("voltou para o lugar"), "{reason}");
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert_eq!(fs::read_to_string(stray.join(name)).unwrap(), format!("conteúdo de {name}"), "{name} is back");
    }
    assert!(files_under(h.root()).is_empty(), "the copy leaves once everything is back");
    assert!(index::read(&h.data_dir).is_empty());
}

/// AC-28 (RULE-06): quando nem tudo volta, a cópia fica presa na quarentena e nunca expira.
#[test]
fn rule06_item_that_could_not_be_put_back_is_held_and_never_expires() {
    let fx = Fixture::new("quar-held");
    let stray = stray_dir(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::STRAY_PATH_DIRS);
    let mut h = Harness::new(&fx);
    h.copier = Box::new(NoWayBackCopier { quarantine_root: h.target.dir.clone() });
    let mut lock = common::LockOnStep { path: stray.join("b.txt"), step: ItemStep::DeletingSource, held: None };
    let view = executor::run(h.confirm(&report, &[item.id], now_ms()), &h.env(), &mut lock);
    assert!(lock.held.take().is_some());
    assert_eq!(view.items[0].status, ItemStatus::Failed);
    assert!(view.items[0].reason.as_deref().is_some_and(|r| r.contains("sem expirar")), "{:?}", view.items[0].reason);
    assert!(!stray.join("a.txt").exists(), "a.txt could not go back");
    let records = index::read(&h.data_dir);
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].state, RecordState::Held);
    let stored = files_under(&records[0].dir);
    assert!(stored.iter().any(|p| p.ends_with("a.txt")), "the only copy of a.txt stays in the quarantine");

    let far_future = now_ms() + 365 * DAY_MS;
    let report = expiry::run(&h.data_dir, far_future);
    assert!(report.expired.is_empty(), "a held item never expires");
    assert_eq!(index::read(&h.data_dir).len(), 1);
    assert!(stored.iter().all(|p| p.exists()));
}

/// RULE-11: um link dentro do item incerto nunca é seguido; o item fica no lugar.
#[test]
fn rule11_uncertain_item_with_a_junction_inside_stays_in_place() {
    let fx = Fixture::new("quar-link");
    let stray = stray_dir(&fx);
    let target = fx.text(r"elsewhere\keep.txt", "alvo");
    junction(&stray.join("link"), target.parent().unwrap());
    let report = fx.scan();
    let item = only(&report, catalog::STRAY_PATH_DIRS);
    let h = Harness::new(&fx);

    let view = h.run(&report, &[item.id]);
    assert_eq!(view.items[0].status, ItemStatus::Failed);
    assert!(view.items[0].reason.as_deref().is_some_and(|r| r.starts_with("contém um link (junção ou simbólico) e fica no lugar")), "{:?}", view.items[0].reason);
    assert!(stray.join("a.txt").exists() && stray.join("link").exists());
    assert_eq!(fs::read_to_string(&target).unwrap(), "alvo");
    assert!(files_under(h.root()).is_empty());
}

/// AC-29: com o D: desconectado, o incerto é pulado com o motivo e nada dele é apagado; o resto do lote roda.
#[test]
fn ac29_missing_destination_drive_skips_uncertain_items_and_deletes_nothing() {
    let fx = Fixture::new("quar-missing");
    let stray = stray_dir(&fx);
    fx.text(r"dev\idle\package.json", "{}");
    let node = fx.dir(r"dev\idle\node_modules\a");
    fx.text(r"dev\idle\node_modules\a\index.js", "x");
    age_tree(&fx.path(r"dev\idle"), 40);
    let report = fx.scan();
    let uncertain = only(&report, catalog::STRAY_PATH_DIRS);
    let regenerable = only(&report, catalog::NODE_MODULES);
    let mut h = Harness::new(&fx);
    h.target = QuarantineTarget { dir: missing_drive_dir(), retention_days: 7 };
    let drive = quarantine::drive_label(&h.target.dir);

    let proposal = BatchProposal::from_report(&report, &[uncertain.id.clone(), regenerable.id.clone()], h.target.clone()).unwrap();
    let note = proposal.view().quarantine_note.expect("the modal warns before confirming");
    assert_eq!(note, format!("o {drive} não está disponível"));

    let view = h.run(&report, &[uncertain.id.clone(), regenerable.id]);
    let skipped = view.items.iter().find(|i| i.candidate_id == uncertain.id).unwrap();
    assert_eq!(skipped.status, ItemStatus::Skipped);
    assert_eq!(skipped.reason.as_deref(), Some(note.as_str()));
    assert!(stray.join("a.txt").exists());
    assert!(!node.exists(), "the regenerable item still runs");
    assert!(index::read(&h.data_dir).is_empty());
}

/// AC-29: sem espaço no destino, o incerto é pulado com o motivo.
#[test]
fn ac29_destination_without_space_skips_the_uncertain_item() {
    let fx = Fixture::new("quar-full");
    let stray = stray_dir(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::STRAY_PATH_DIRS);
    let mut h = Harness::new(&fx);
    h.dest_free_space = Box::new(|_| Some(1));

    let view = h.run(&report, &[item.id]);
    assert_eq!(view.items[0].status, ItemStatus::Skipped);
    assert!(view.items[0].reason.as_deref().is_some_and(|r| r.starts_with("sem espaço no ")), "{:?}", view.items[0].reason);
    assert!(stray.join("a.txt").exists());
}

/// AC-32: o app fechou no meio da cópia — a cópia parcial sai e a origem fica inteira.
#[test]
fn ac32_interrupted_while_copying_removes_the_partial_copy_and_keeps_the_source() {
    let fx = Fixture::new("quar-recover-copy");
    let stray = stray_dir(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::STRAY_PATH_DIRS);
    let h = Harness::new(&fx);
    let batch = h.confirm(&report, std::slice::from_ref(&item.id), now_ms());
    let item_dir = quarantine::item_dir(h.root(), batch.id(), 0);
    let mut journal = Journal::start(&h.data_dir, &batch, None).unwrap();
    journal.step(0, ItemStep::Revalidating, now_ms()).unwrap();
    journal.step(0, ItemStep::Copying, now_ms()).unwrap();
    fs::create_dir_all(item_dir.join(r"0\Program Files")).unwrap();
    fs::write(item_dir.join(r"0\Program Files\a.txt"), "conteúdo de a.txt").unwrap();
    drop(journal);

    let state = journal::read(&h.data_dir).unwrap();
    assert_eq!(state.in_progress, Some((0, ItemStep::Copying)));
    let view = executor::recover(state, &h.env(), &mut SilentBatchObserver).unwrap();
    assert_eq!(view.items[0].status, ItemStatus::NotProcessed);
    assert!(view.recovery.as_deref().is_some_and(|r| r.contains("cópia parcial foi removida")), "{:?}", view.recovery);
    assert!(!item_dir.exists(), "no partial copy stays in the quarantine");
    for name in ["a.txt", "b.txt", "c.txt"] {
        assert!(stray.join(name).exists());
    }
    assert!(index::read(&h.data_dir).is_empty());
}

/// AC-32: o app fechou apagando a origem — o que já tinha saído volta a partir da cópia conferida.
#[test]
fn ac32_interrupted_while_deleting_the_source_puts_back_what_had_left() {
    let fx = Fixture::new("quar-recover-delete");
    let stray = stray_dir(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::STRAY_PATH_DIRS);
    let h = Harness::new(&fx);
    let batch = h.confirm(&report, std::slice::from_ref(&item.id), now_ms());
    let item_dir = quarantine::item_dir(h.root(), batch.id(), 0);
    let mut journal = Journal::start(&h.data_dir, &batch, None).unwrap();
    for step in [ItemStep::Revalidating, ItemStep::Copying, ItemStep::Verifying, ItemStep::DeletingSource] {
        journal.step(0, step, now_ms()).unwrap();
    }
    let copy = item_dir.join(r"0\Program Files");
    fs::create_dir_all(&copy).unwrap();
    for name in ["a.txt", "b.txt", "c.txt"] {
        fs::copy(stray.join(name), copy.join(name)).unwrap();
    }
    fs::remove_file(stray.join("a.txt")).unwrap();
    drop(journal);

    let view = executor::recover(journal::read(&h.data_dir).unwrap(), &h.env(), &mut SilentBatchObserver).unwrap();
    assert_eq!(view.items[0].status, ItemStatus::NotProcessed, "{:?}", view.items[0].reason);
    assert!(view.recovery.as_deref().is_some_and(|r| r.contains("voltou para o lugar")), "{:?}", view.recovery);
    assert_eq!(fs::read_to_string(stray.join("a.txt")).unwrap(), "conteúdo de a.txt");
    assert!(!item_dir.exists());
    assert!(index::read(&h.data_dir).is_empty());
}

/// AC-35: "Restaurar" devolve arquivo a arquivo; o que já existe no caminho original não é
/// sobrescrito e fica como conflito; resolvido o conflito, o resto volta e o item sai da quarentena.
#[test]
fn ac35_restore_puts_files_back_and_keeps_conflicts_in_the_quarantine() {
    let fx = Fixture::new("quar-restore");
    let (_, [july, aug_b, aug_c]) = codex_sessions(&fx);
    let report = fx.scan();
    let item = only(&report, catalog::CODEX_SESSIONS);
    let h = Harness::new(&fx);
    h.run(&report, &[item.id]);
    let record = index::read(&h.data_dir).remove(0);
    fs::create_dir_all(aug_b.parent().unwrap()).unwrap();
    fs::write(&aug_b, "versão nova").unwrap();

    let partial = restore::restore_record(&h.data_dir, &record.id, &SystemCopier, now_ms()).unwrap();
    assert!(!partial.is_complete);
    assert_eq!(partial.restored_files, 2);
    assert_eq!(partial.conflicts, vec![aug_b.display().to_string()]);
    assert_eq!(fs::read_to_string(&july).unwrap(), "julho");
    assert_eq!(fs::read_to_string(&aug_c).unwrap(), "agosto c");
    assert_eq!(fs::read_to_string(&aug_b).unwrap(), "versão nova", "an existing file is never overwritten");
    let kept = index::find(&h.data_dir, &record.id).expect("the conflict stays in the quarantine");
    assert_eq!(kept.conflicts, partial.conflicts);
    assert_eq!(kept.size_bytes, "agosto b".len() as u64);
    assert_eq!(kept.expires_at_ms, record.expires_at_ms);
    assert_eq!(files_under(&record.dir).len(), 1);

    fs::remove_file(&aug_b).unwrap();
    let rest = restore::restore_record(&h.data_dir, &record.id, &SystemCopier, now_ms()).unwrap();
    assert!(rest.is_complete);
    assert_eq!(fs::read_to_string(&aug_b).unwrap(), "agosto b");
    assert!(index::read(&h.data_dir).is_empty());
    assert!(!quarantine::batch_dir(h.root(), &record.batch_id).exists(), "the batch folder leaves with its last item");
    let kinds: Vec<QuarantineEventKind> = history::read_quarantine_events(&h.data_dir).iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec![QuarantineEventKind::Restored, QuarantineEventKind::PartlyRestored]);
}

/// AC-36 (RULE-16): a expiração segue a data fixada em cada lote, com relógio simulado; mudar a
/// retenção depois vale só para lotes novos. Vale também para o que venceu com o app fechado.
#[test]
fn ac36_expiry_follows_the_date_fixed_in_each_batch_even_after_the_retention_changes() {
    let fx = Fixture::new("quar-expiry");
    codex_sessions(&fx);
    let stray = stray_dir(&fx);
    let report = fx.scan();
    let mut h = Harness::new(&fx);
    let t0 = now_ms();
    let first = h.confirm(&report, &[only(&report, catalog::CODEX_SESSIONS).id], t0);
    executor::run(first, &h.env(), &mut SilentBatchObserver);
    // O usuário reduz a retenção para 1 dia depois do primeiro lote.
    h.target.retention_days = 1;
    let second = h.confirm(&report, &[only(&report, catalog::STRAY_PATH_DIRS).id], t0);
    executor::run(second, &h.env(), &mut SilentBatchObserver);
    let records = index::read(&h.data_dir);
    assert_eq!(records.len(), 2);
    let week = records.iter().find(|r| r.rule == catalog::CODEX_SESSIONS).unwrap().clone();
    let day = records.iter().find(|r| r.rule == catalog::STRAY_PATH_DIRS).unwrap().clone();
    assert_eq!(week.expires_at_ms, t0 + 7 * DAY_MS, "the old item keeps its 7 days");
    assert_eq!(day.expires_at_ms, t0 + DAY_MS);

    assert!(expiry::run(&h.data_dir, t0 + DAY_MS - 1).expired.is_empty(), "nothing leaves before the fixed date");
    let after_two_days = expiry::run(&h.data_dir, t0 + 2 * DAY_MS);
    assert_eq!(after_two_days.expired.iter().map(|r| r.id.clone()).collect::<Vec<_>>(), vec![day.id.clone()]);
    assert!(!day.dir.exists());
    assert!(!stray.exists(), "the expired item does not come back");
    assert!(week.dir.exists());

    let next_start = expiry::run(&h.data_dir, t0 + 30 * DAY_MS);
    assert_eq!(next_start.expired.len(), 1, "an item that expired while the app was closed leaves on the next start");
    assert!(!week.dir.exists());
    assert!(index::read(&h.data_dir).is_empty());
    let events = history::read_quarantine_events(&h.data_dir);
    assert_eq!(events.iter().map(|e| e.kind).collect::<Vec<_>>(), vec![QuarantineEventKind::Expired; 2]);
    assert_eq!(events[0].path, week.path);
}

/// AC-36: "Apagar agora" tira o item do destino na hora e registra no Histórico.
#[test]
fn ac36_purge_now_removes_the_item_from_the_destination() {
    let fx = Fixture::new("quar-purge");
    stray_dir(&fx);
    let report = fx.scan();
    let h = Harness::new(&fx);
    h.run(&report, &[only(&report, catalog::STRAY_PATH_DIRS).id]);
    let record = index::read(&h.data_dir).remove(0);

    let purged = expiry::purge_now(&h.data_dir, &record.id, now_ms()).unwrap();
    assert_eq!(purged.id, record.id);
    assert!(!record.dir.exists());
    assert!(index::read(&h.data_dir).is_empty());
    assert_eq!(history::read_quarantine_events(&h.data_dir)[0].kind, QuarantineEventKind::Purged);
    assert_eq!(expiry::purge_now(&h.data_dir, &record.id, now_ms()).unwrap_err(), "Este item não está mais na quarentena.");
}

/// AC-37: com o destino de um item desconectado, restaurar, apagar e expirar ficam pausados e a tela avisa.
#[test]
fn ac37_disconnected_destination_pauses_restore_purge_and_expiry() {
    let fx = Fixture::new("quar-offline");
    stray_dir(&fx);
    let report = fx.scan();
    let h = Harness::new(&fx);
    h.run(&report, &[only(&report, catalog::STRAY_PATH_DIRS).id]);
    let mut record = index::read(&h.data_dir).remove(0);
    let offline = missing_drive_dir();
    let drive = quarantine::drive_label(&offline);
    index::update(&h.data_dir, |records| {
        records[0].root = offline.clone();
        records[0].dir = offline.join("lote").join("0");
    })
    .unwrap();
    record = index::find(&h.data_dir, &record.id).unwrap();

    assert!(restore::restore_record(&h.data_dir, &record.id, &SystemCopier, now_ms()).unwrap_err().starts_with("Restaurar está pausado"));
    assert!(expiry::purge_now(&h.data_dir, &record.id, now_ms()).unwrap_err().starts_with("Apagar está pausado"));
    let report = expiry::run(&h.data_dir, record.expires_at_ms + DAY_MS);
    assert_eq!((report.expired.len(), report.paused), (0, 1), "expiry waits for the drive to come back");
    assert_eq!(index::read(&h.data_dir).len(), 1);

    let view = quarantine::build_view(&h.data_dir, h.root(), 7, None);
    assert_eq!(view.unavailable_drive.as_deref(), Some(drive.as_str()));
    assert!(!view.items[0].is_available);
    let empty = quarantine::build_view(&fx.path("other-appdata"), &offline, 7, None);
    assert!(empty.items.is_empty() && empty.unavailable_drive.is_some(), "the empty screen also warns about the drive");
}

/// RULE-16: o manifesto de cada lote no destino refaz o índice depois de reinstalar o app.
#[test]
fn rule16_reinstall_resumes_the_items_from_the_destination_manifests() {
    let fx = Fixture::new("quar-reinstall");
    stray_dir(&fx);
    let report = fx.scan();
    let h = Harness::new(&fx);
    h.run(&report, &[only(&report, catalog::STRAY_PATH_DIRS).id]);
    let original = index::read(&h.data_dir);

    let fresh_data_dir = fx.path("appdata-after-reinstall");
    assert_eq!(index::import_manifests(&fresh_data_dir, h.root()).unwrap(), 1);
    assert_eq!(index::read(&fresh_data_dir), original, "same origin, destination and fixed expiry");
    assert_eq!(index::import_manifests(&fresh_data_dir, h.root()).unwrap(), 0, "importing twice adds nothing");
}

/// RULE-15: com um lote em execução, as ações da quarentena ficam desabilitadas com o motivo, e vice-versa.
#[test]
fn rule15_quarantine_actions_and_batches_never_run_together() {
    let fx = Fixture::new("quar-lock");
    let state = AppState::new(fx.path("appdata"), LoadedSettings { settings: Settings::default(), warning: None });

    state.begin_batch().unwrap();
    let blocked = "Uma limpeza está em andamento. Restaurar e apagar voltam quando ela terminar.";
    assert_eq!(state.begin_quarantine().unwrap_err(), blocked);
    assert_eq!(state.quarantine_blocked_reason().as_deref(), Some(blocked));
    state.end_batch();

    state.begin_quarantine().unwrap();
    let busy = "Uma ação da quarentena está em andamento. Confirme o lote quando ela terminar.";
    assert_eq!(state.begin_batch().unwrap_err(), busy);
    assert_eq!(state.check_can_start_batch().unwrap_err(), busy);
    state.end_quarantine();
    state.begin_batch().unwrap();
}

/// AC-23: o modal do lote mostra destino, "Restaurável por 7 dias" e a data de saída das configurações de agora.
#[test]
fn ac23_proposal_shows_the_quarantine_destination_retention_and_exit_date() {
    let fx = Fixture::new("quar-proposal");
    stray_dir(&fx);
    let report = fx.scan();
    let h = Harness::new(&fx);
    let before = now_ms();
    let view = BatchProposal::from_report(&report, &[only(&report, catalog::STRAY_PATH_DIRS).id], h.target.clone()).unwrap().view();
    assert_eq!(view.quarantine_count, 1);
    assert_eq!(view.quarantine_dir, h.root().display().to_string());
    assert_eq!(view.quarantine_retention_days, 7);
    assert!(view.quarantine_expires_at_ms >= before + 7 * DAY_MS && view.quarantine_expires_at_ms <= now_ms() + 7 * DAY_MS);
    assert_eq!(view.quarantine_note, None, "an available destination raises no warning");
}
