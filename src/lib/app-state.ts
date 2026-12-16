// Estado da interface alimentado pelo backend: última leitura do C:, configurações carregadas,
// a análise (varredura), a seleção da Revisão, o lote em execução, a quarentena e o Histórico.
import { derived, get, readable, writable } from 'svelte/store';
import type { UnlistenFn } from '@tauri-apps/api/event';
import {
  getBatchView,
  getDiskStatus,
  getHistory,
  getQuarantine,
  getQuarantineLog,
  getScanSnapshot,
  getSettings,
  onBatchFinished,
  onAiReviewUpdated,
  onBatchProgress,
  onDiskStatus,
  onDiskStatusError,
  onQuarantineUpdated,
  onScanFinished,
  onScanProgress,
  onScanUpdated,
  onSettingsUpdated,
  startScan,
  type BatchView,
  type Candidate,
  type DiskStatus,
  type QuarantineEvent,
  type QuarantineView,
  type ScanReport,
  type ScanSnapshot,
  type SettingsView,
} from './api';
import { isBatchRunning } from './batch';
import { applyLanguage, markLanguageReady } from './i18n.svelte';
import { EMPTY_FILTER, filterCandidates, pruneSelection, recommendedIds, selectionTotals, visibleCandidates, type ReviewFilter } from './review';
import { selectedContext } from './monitor-chat';

export const diskStatus = writable<DiskStatus | null>(null);
export const diskError = writable<string | null>(null);
export const settingsView = writable<SettingsView | null>(null);
// Cada janela aplica o idioma do backend na carga e a cada atualização (troca ao vivo, AC-app-i18n-04).
settingsView.subscribe((view) => {
  if (view) applyLanguage(view.language);
});

/** Estado da análise: ociosa ou varrendo, com o último relatório. */
export const scanSnapshot = writable<ScanSnapshot | null>(null);
/** Itens marcados na Revisão; cada relatório novo volta à pré-seleção (AC-21). */
export const selectedIds = writable<Set<string>>(new Set());
/** "Ignorar" desta análise (AC-22). */
export const ignoredIds = writable<Set<string>>(new Set());
export const reviewFilter = writable<ReviewFilter>({ ...EMPTY_FILTER });
/** O usuário mexeu na seleção da lista atual. */
export const isSelectionTouched = writable(false);
/** O modal de confirmação do lote está aberto. */
export const isConfirmOpen = writable(false);
/** Lista nova que chegou com seleção em uso ou modal aberto: espera como "Nova lista pronta" (AC-54). */
export const pendingSnapshot = writable<ScanSnapshot | null>(null);

/** O lote em execução ou o último desta sessão. */
export const batchView = writable<BatchView | null>(null);
export const isBatchActive = derived(batchView, isBatchRunning);
export const reviewSelection = derived([scanSnapshot, ignoredIds, reviewFilter, selectedIds],
  ([snapshot, ignored, filter, selected]) => {
    const report = snapshot?.report;
    const visible = visibleCandidates(report?.candidates ?? [], ignored);
    const list = report ? filterCandidates(report, visible, filter) : [];
    const context = selectedContext(list, selected);
    return { visible, list, ...context, totals: selectionTotals(context.items, selected) };
  });

// Stay subscribed across route changes. A round trip in one render still expires the question.
export const reviewRevision = writable(0);
function invalidateReview() {
  reviewRevision.update(version => version + 1);
}
reviewFilter.subscribe(invalidateReview);
selectedIds.subscribe(invalidateReview);
ignoredIds.subscribe(invalidateReview);
let previousReport: ScanReport | null = null;
scanSnapshot.subscribe(snapshot => {
  const report = snapshot?.report ?? null;
  if (previousReport !== report) invalidateReview();
  previousReport = report;
});
let preferences = '';
settingsView.subscribe(view => {
  const s = view?.settings;
  const next = JSON.stringify([s?.aiProvider, s?.aiModels, s?.aiFallback, s?.aiTimeoutSecs,
    s?.protectedPaths, s?.activeProjectDays, s?.scanRoots, s?.quarantineDir]);
  if (next !== preferences) invalidateReview();
  preferences = next;
});
/** Lotes do Histórico, do mais recente ao mais antigo. */
export const history = writable<BatchView[]>([]);
/** Saídas da quarentena no Histórico, da mais recente à mais antiga. */
export const quarantineLog = writable<QuarantineEvent[]>([]);
/** Itens na quarentena e o estado do destino. */
export const quarantine = writable<QuarantineView | null>(null);

/** Relógio de 1 s para "lido há N s". */
export const now = readable(Date.now(), (set) => {
  const id = setInterval(() => set(Date.now()), 1000);
  return () => clearInterval(id);
});

function applyStatus(status: DiskStatus) {
  diskStatus.set(status);
  diskError.set(null);
}

let lastReportStartedAt: number | null = null;

/**
 * Guarda o estado da análise; um relatório novo reinicia seleção, ignorados e filtro. Com a seleção
 * em uso ou o modal aberto, o relatório novo espera em `pendingSnapshot` (AC-54).
 */
export function applyScanSnapshot(snapshot: ScanSnapshot): void {
  const report = snapshot.report;
  const shown = get(scanSnapshot)?.report ?? null;
  const isNewReport = report !== null && report.startedAtMs !== lastReportStartedAt;
  if (isNewReport && shown && (get(isSelectionTouched) || get(isConfirmOpen))) {
    pendingSnapshot.set(snapshot);
    scanSnapshot.set({ ...snapshot, report: shown });
    return;
  }
  scanSnapshot.set(snapshot);
  if (!report) return;
  if (isNewReport) {
    lastReportStartedAt = report.startedAtMs;
    selectedIds.set(recommendedIds(report.candidates));
    ignoredIds.set(new Set());
    reviewFilter.set({ ...EMPTY_FILTER });
    isSelectionTouched.set(false);
    pendingSnapshot.set(null);
  } else {
    // Mesmo relatório com proteção recalculada ou itens a menos: a seleção acompanha.
    selectedIds.set(pruneSelection(get(selectedIds), report.candidates));
  }
}

/**
 * Resposta da IA (AC-53): troca só a lista com o mesmo início (a mostrada ou a que espera); o modal
 * aberto tem a sua proposta e não muda. O que a IA mandou manter sai da seleção e continua marcável.
 */
export function applyAiReview(report: ScanReport): void {
  const replace = (snapshot: ScanSnapshot | null) =>
    snapshot?.report?.startedAtMs === report.startedAtMs ? { ...snapshot, report } : snapshot;
  const isShown = get(scanSnapshot)?.report?.startedAtMs === report.startedAtMs;
  scanSnapshot.update(replace);
  pendingSnapshot.update(replace);
  if (!isShown) return;
  const kept = new Set(report.candidates.filter((c) => c.review?.applied === 'keep').map((c) => c.id));
  const selected = [...get(selectedIds)].filter((id) => !kept.has(id));
  selectedIds.set(pruneSelection(new Set(selected), report.candidates));
}

/** "Ver a nova lista": troca a lista atual pela que esperava. */
export function acceptPendingList(): void {
  const next = get(pendingSnapshot);
  if (!next) return;
  isSelectionTouched.set(false);
  isConfirmOpen.set(false);
  pendingSnapshot.set(null);
  applyScanSnapshot(next);
}

function withoutCandidates(snapshot: ScanSnapshot | null, removed: ReadonlySet<string>): ScanSnapshot | null {
  if (!snapshot?.report) return snapshot;
  const candidates = snapshot.report.candidates.filter((c: Candidate) => !removed.has(c.id));
  return { ...snapshot, report: { ...snapshot.report, candidates } };
}

/** Fim de um lote: o que saiu deixa a lista mostrada (e a que espera) e o Histórico é relido. */
export function applyBatchFinished(view: BatchView): void {
  batchView.set(view);
  const removed = new Set(view.items.filter((item) => item.status === 'done').map((item) => item.candidateId));
  scanSnapshot.update((snapshot) => withoutCandidates(snapshot, removed));
  pendingSnapshot.update((snapshot) => withoutCandidates(snapshot, removed));
  selectedIds.update((ids) => new Set([...ids].filter((id) => !removed.has(id))));
  refreshHistory();
}

export function refreshHistory(): void {
  getHistory().then(history.set, () => undefined);
  getQuarantineLog().then(quarantineLog.set, () => undefined);
}

/** Quarentena relida do backend (o destino pode ter voltado ou saído). */
export function refreshQuarantine(): void {
  getQuarantine().then(quarantine.set, () => undefined);
}

/** A quarentena mudou (lote, restaurar, apagar, expirar): a tela e o Histórico acompanham. */
export function applyQuarantine(view: QuarantineView): void {
  quarantine.set(view);
  refreshHistory();
}

/** Pede uma análise ("Analisar agora"). Devolve a mensagem de erro, se o backend recusar. */
export async function requestScan(): Promise<string | null> {
  try {
    applyScanSnapshot(await startScan());
    return null;
  } catch (error) {
    return String(error);
  }
}

export function toggleSelected(id: string): void {
  isSelectionTouched.set(true);
  selectedIds.update((current) => {
    const next = new Set(current);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    return next;
  });
}

/** "Selecionar recomendados" (AC-21). */
export function selectRecommended(candidates: Candidate[]): void {
  isSelectionTouched.set(true);
  selectedIds.set(recommendedIds(candidates));
}

/** "Desmarcar tudo" (AC-21). */
export function clearSelection(): void {
  isSelectionTouched.set(true);
  selectedIds.set(new Set());
}

/**
 * Carrega o estado atual e passa a ouvir o monitor, a análise e o lote. `onRecoveredBatch` é
 * chamado quando o app abre com um lote que tinha sido interrompido (AC-32).
 * Devolve a função que para de ouvir.
 */
export function startAppState(onRecoveredBatch?: () => void): () => void {
  const unlisteners: Promise<UnlistenFn>[] = [
    onDiskStatus(applyStatus),
    onDiskStatusError((message) => diskError.set(message)),
    onScanProgress((progress) =>
      scanSnapshot.update((current) => ({
        status: 'scanning',
        progress,
        report: current?.report ?? null,
        error: null,
      })),
    ),
    onScanFinished(applyScanSnapshot),
    onScanUpdated(applyScanSnapshot),
    onAiReviewUpdated(applyAiReview),
    onBatchProgress((view) => batchView.set(view)),
    onBatchFinished(applyBatchFinished),
    onQuarantineUpdated(applyQuarantine),
    onSettingsUpdated(settingsView.set),
  ];
  getDiskStatus().then(applyStatus, (message: string) => diskError.set(String(message)));
  getSettings().then(settingsView.set, () => {
    settingsView.set(null);
    markLanguageReady();
  });
  getScanSnapshot().then(applyScanSnapshot, () => undefined);
  getBatchView().then((view) => {
    batchView.set(view);
    if (view?.interruptedAtMs) onRecoveredBatch?.();
  }, () => undefined);
  refreshHistory();
  refreshQuarantine();
  return () => {
    for (const pending of unlisteners) pending.then((unlisten) => unlisten());
  };
}
