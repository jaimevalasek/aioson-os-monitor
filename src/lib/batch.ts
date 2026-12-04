// Textos e contas do lote (CAP-execution) para o modal, a tela de execução, o Histórico e o Painel.
// Funções puras, testadas em `batch.test.ts`.
import type { BatchItemView, BatchStatus, BatchView, ItemStep, ScanTrigger } from './api';
import { displayPath, formatBytes } from './format';

/** Caminho do item como a tela mostra (com o recorte dos itens agregados). */
export function batchItemTitle(item: BatchItemView): string {
  const path = displayPath(item.path);
  return item.label ? `${path} (${item.label})` : path;
}

const STEP_TEXT: Record<ItemStep, (item: BatchItemView) => string> = {
  revalidating: () => 'conferindo de novo',
  deleting: () => 'apagando',
  command: (item) => `rodando ${item.via ?? 'o comando'}`,
  elevating: () => 'pedindo permissão de administrador',
  copying: () => 'copiando para o D:',
  verifying: () => 'verificando a cópia',
  deletingSource: () => 'apagando a origem',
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
      return 'na fila';
    case 'running':
      return item.step ? STEP_TEXT[item.step](item) : 'conferindo de novo';
    case 'done':
      if (item.action === 'command') return `limpo por ${item.via ?? 'comando'}`;
      return item.action === 'quarantine' ? 'na quarentena' : 'apagado';
    case 'skipped':
      return `pulado: ${item.reason ?? ''}`;
    case 'failed':
      return `falhou: ${item.reason ?? ''}`;
    case 'notProcessed':
      return `não processado: ${item.reason ?? ''}`;
  }
}

/** Passos mostrados sob o item: conferir e a ação. */
export function itemSteps(item: BatchItemView): string[] {
  if (item.action === 'command') return ['conferir', item.via ?? 'comando'];
  if (item.action === 'elevated') return ['conferir', 'UAC', 'apagar'];
  if (item.action === 'quarantine') return ['conferir', 'copiar', 'verificar', 'apagar origem'];
  return ['conferir', 'apagar'];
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
  if (item.action === 'command') return `até ${formatBytes(item.estimatedBytes)}`;
  return formatBytes(item.estimatedBytes);
}

/** Linha do item no modal: o que acontece com ele e, no item por comando, a linha de comando (AC-23). */
export function proposalLine(item: BatchItemView): string {
  switch (item.action) {
    case 'command':
      return `comando · ${item.commandLine ?? item.via ?? ''} · até ${formatBytes(item.estimatedBytes)} (estimativa)`;
    case 'elevated':
      return `apagar com permissão de administrador · ${batchItemTitle(item)}`;
    case 'quarantine':
      return `${item.demotedByAi ? 'quarentena (rebaixado pela IA)' : 'quarentena'} · ${batchItemTitle(item)}`;
    default:
      return `apagar · ${batchItemTitle(item)}`;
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

export const TRIGGER_LABEL: Record<ScanTrigger, string> = {
  manual: 'análise pedida por você · confirmada por você',
  warning: 'análise automática no aviso · confirmada por você',
  critical: 'análise automática no crítico · confirmada por você',
};

/** Rótulo do resultado do lote. */
export function batchOutcomeLabel(view: BatchView): string {
  const statusLabel: Partial<Record<BatchStatus, string>> = {
    cancelled: 'cancelada por você',
    interrupted: 'interrompida',
  };
  const label = statusLabel[view.status];
  if (label) return label;
  return leftCount(batchCounts(view)) > 0 ? 'concluída com itens pulados' : 'concluída';
}

export function isBatchRunning(view: BatchView | null): boolean {
  return view?.status === 'running';
}

/** Plural simples dos textos da tela: `1 item`, `3 itens`. */
export function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}
