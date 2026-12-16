// Textos e contas do lote (CAP-execution) para o modal, a tela de execução, o Histórico e o Painel.
// Funções puras, testadas em `batch.test.ts`.
import type { BatchItemView, BatchStatus, BatchView, ItemStep, QuarantineItem, ScanTrigger } from './api';
import { displayPath, formatBytes } from './format';
import { t } from './i18n.svelte';

/** Caminho do item como a tela mostra (com o recorte dos itens agregados). */
export function batchItemTitle(item: BatchItemView): string {
  const path = displayPath(item.path);
  return item.label ? `${path} (${item.label})` : path;
}

export function observedSpace(view: BatchView): string {
  const { freeBeforeBytes: before, freeAfterBytes: after } = view;
  if (before == null || after == null) return t('batch.result.unavailable');
  const delta = after - before;
  return (delta < 0 ? '−' : delta > 0 ? '+' : '') + formatBytes(Math.abs(delta));
}

export function batchReadings(view: BatchView): string {
  const reading = (value: number | null) => value == null ? t('batch.result.unavailable') : formatBytes(value);
  return t('batch.result.readings', {
    before: reading(view.freeBeforeBytes),
    after: reading(view.freeAfterBytes),
    estimate: formatBytes(view.items.reduce((sum, item) => sum + (item.action === 'quarantine' ? 0 : item.estimatedBytes), 0)),
    transferred: formatBytes(view.quarantinedBytes),
  });
}

export function pendingCopy(batch: BatchView, index: number, copies: QuarantineItem[]) {
  const item = batch.items[index];
  if (item?.action !== 'quarantine') return;
  return copies.find(copy => copy.batchId === batch.id && copy.id === batch.id + '-' + index
    && copy.path === item.path && copy.rule === item.rule && (item.status === 'done' || copy.state === 'held'));
}

const STEP_TEXT: Record<ItemStep, (item: BatchItemView) => string> = {
  revalidating: () => t('batch.step.revalidating'),
  deleting: () => t('batch.step.deleting'),
  command: (item) => (item.via ? t('batch.step.command', { via: item.via }) : t('batch.step.command_unknown')),
  elevating: () => t('batch.step.elevating'),
  copying: () => t('batch.step.copying'),
  verifying: () => t('batch.step.verifying'),
  deletingSource: () => t('batch.step.deleting_source'),
};

/** Posição de cada passo em `itemSteps` (conferir é 0). */
const STEP_INDEX: Record<ItemStep, number> = {
  revalidating: 0,
  deleting: 1,
  command: 1,
  elevating: 1,
  copying: 1,
  verifying: 2,
  deletingSource: 3,
};

/** Estado do item em texto: `na fila`, `apagando`, `apagado`, `pulado: …`, `falhou: …`. */
export function itemStatusText(item: BatchItemView): string {
  switch (item.status) {
    case 'waiting':
      return t('batch.status.waiting');
    case 'running':
      return item.step ? STEP_TEXT[item.step](item) : t('batch.step.revalidating');
    case 'done':
      if (item.action === 'command') return item.via ? t('batch.status.done_command', { via: item.via }) : t('batch.status.done_command_unknown');
      return t(item.action === 'quarantine' ? 'batch.status.quarantined' : 'batch.status.deleted');
    case 'skipped':
      return t('batch.status.skipped', { reason: item.reason ?? '' });
    case 'failed':
      return t('batch.status.failed', { reason: item.reason ?? '' });
    case 'notProcessed':
      return t('batch.status.not_processed', { reason: item.reason ?? '' });
  }
}

/** Passos mostrados sob o item: conferir e a ação. */
export function itemSteps(item: BatchItemView): string[] {
  const check = t('batch.steps.check');
  if (item.action === 'command') return [check, item.via ?? t('batch.steps.command')];
  if (item.action === 'elevated') return [check, 'UAC', t('batch.steps.delete')];
  if (item.action === 'quarantine') return [check, t('batch.steps.copy'), t('batch.steps.verify'), t('batch.steps.delete_source')];
  return [check, t('batch.steps.delete')];
}

/** Índice do passo atual em `itemSteps` (todos feitos quando o item terminou). */
export function itemStepIndex(item: BatchItemView): number {
  if (item.status === 'done') return itemSteps(item).length;
  if (item.status !== 'running') return -1;
  return item.step ? STEP_INDEX[item.step] : 0;
}

/** Tamanho do item: o medido quando terminou; antes disso, a estimativa (AC-27). */
export function itemSizeText(item: BatchItemView): string {
  if (item.status === 'done' && item.freedBytes !== null) return formatBytes(item.freedBytes);
  if (item.action === 'command') return t('batch.size_up_to', { size: formatBytes(item.estimatedBytes) });
  return t('batch.result.estimate', { size: formatBytes(item.estimatedBytes) });
}

/** Linha do item no modal: o que acontece com ele e, no item por comando, a linha de comando (AC-23). */
export function proposalLine(item: BatchItemView): string {
  const title = batchItemTitle(item);
  switch (item.action) {
    case 'command':
      return t('batch.proposal.command', { command: item.commandLine ?? item.via ?? '', size: formatBytes(item.estimatedBytes) });
    case 'elevated':
      return t('batch.proposal.elevated', { title });
    case 'quarantine':
      return t(item.demotedByAi ? 'batch.proposal.quarantine_demoted' : 'batch.proposal.quarantine', { title });
    default:
      return t('batch.proposal.delete', { title });
  }
}

export interface BatchCounts {
  total: number;
  /** Itens que já saíram da fila (terminados, pulados, falhos ou não processados). */
  processed: number;
  deleted: number;
  quarantined: number;
  skipped: number;
  failed: number;
  notProcessed: number;
}

export function batchCounts(view: BatchView): BatchCounts {
  const counts: BatchCounts = { total: view.items.length, processed: 0, deleted: 0, quarantined: 0, skipped: 0, failed: 0, notProcessed: 0 };
  for (const item of view.items) {
    if (item.status === 'waiting' || item.status === 'running') continue;
    counts.processed += 1;
    if (item.status === 'done') {
      if (item.action === 'quarantine') counts.quarantined += 1;
      else counts.deleted += 1;
    } else if (item.status === 'skipped') counts.skipped += 1;
    else if (item.status === 'failed') counts.failed += 1;
    else counts.notProcessed += 1;
  }
  return counts;
}

/** Itens que não saíram: pulados, falhos e não processados. */
export function leftCount(counts: BatchCounts): number {
  return counts.skipped + counts.failed + counts.notProcessed;
}

/** Gatilho do lote no Histórico, no idioma em uso (getters: acompanham a troca). */
export const TRIGGER_LABEL: Record<ScanTrigger, string> = {
  get manual() {
    return t('batch.trigger.manual');
  },
  get warning() {
    return t('batch.trigger.warning');
  },
  get critical() {
    return t('batch.trigger.critical');
  },
};

/** Rótulo do resultado do lote. */
export function batchOutcomeLabel(view: BatchView): string {
  const statusKey: Partial<Record<BatchStatus, string>> = {
    cancelled: 'batch.outcome.cancelled',
    interrupted: 'batch.outcome.interrupted',
  };
  const key = statusKey[view.status];
  if (key) return t(key);
  return t(leftCount(batchCounts(view)) > 0 ? 'batch.outcome.done_with_skipped' : 'batch.outcome.done');
}

export function isBatchRunning(view: BatchView | null): boolean {
  return view?.status === 'running';
}
