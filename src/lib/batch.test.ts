import { describe, expect, it } from 'vitest';
import type { BatchItemView, BatchView } from './api';
import { batchCounts, batchOutcomeLabel, itemSizeText, itemStatusText, itemStepIndex, itemSteps, proposalLine, TRIGGER_LABEL } from './batch';

const GB = 1024 ** 3;

function item(overrides: Partial<BatchItemView> = {}): BatchItemView {
  return {
    candidateId: 'c1',
    rule: 'node-modules',
    category: 'regenerable',
    action: 'delete',
    path: 'C:\\dev\\loja\\node_modules',
    label: null,
    estimatedBytes: 2 * GB,
    freedBytes: null,
    status: 'waiting',
    step: null,
    reason: null,
    via: null,
    commandLine: null,
    demotedByAi: false,
    ...overrides,
  };
}

function batch(items: BatchItemView[], overrides: Partial<BatchView> = {}): BatchView {
  return {
    id: 'b1',
    status: 'done',
    trigger: 'manual',
    confirmedAtMs: 0,
    finishedAtMs: 1,
    freeBeforeBytes: 10 * GB,
    freeAfterBytes: 12 * GB,
    freedBytes: 2 * GB,
    quarantinedBytes: 0,
    cancelRequested: false,
    items,
    interruptedAtMs: null,
    recovery: null,
    ...overrides,
  };
}

describe('batch texts', () => {
  it("AC-28 a quarantine item walks 'conferir › copiar › verificar › apagar origem' and ends 'na quarentena'", () => {
    const uncertain = item({ action: 'quarantine', category: 'uncertain', status: 'running' });
    expect(itemSteps(uncertain)).toEqual(['conferir', 'copiar', 'verificar', 'apagar origem']);
    expect(itemStatusText({ ...uncertain, step: 'copying' })).toBe('copiando para o D:');
    expect(itemStepIndex({ ...uncertain, step: 'copying' })).toBe(1);
    expect(itemStatusText({ ...uncertain, step: 'verifying' })).toBe('verificando a cópia');
    expect(itemStepIndex({ ...uncertain, step: 'verifying' })).toBe(2);
    expect(itemStatusText({ ...uncertain, step: 'deletingSource' })).toBe('apagando a origem');
    expect(itemStepIndex({ ...uncertain, step: 'deletingSource' })).toBe(3);
    expect(itemStatusText({ ...uncertain, status: 'done', step: null })).toBe('na quarentena');
    expect(itemStatusText({ ...uncertain, status: 'skipped', reason: 'o D: não está disponível' })).toBe('pulado: o D: não está disponível');
  });

  it("AC-26 AC-30 AC-31 items show 'pulado', 'falhou' and 'não processado' with the reason", () => {
    expect(itemStatusText(item({ status: 'skipped', reason: 'o projeto ficou ativo' }))).toBe('pulado: o projeto ficou ativo');
    expect(itemStatusText(item({ status: 'skipped', reason: 'mudou desde a varredura' }))).toBe('pulado: mudou desde a varredura');
    expect(itemStatusText(item({ status: 'failed', reason: 'arquivo em uso: C:\\x\\a.dll' }))).toBe('falhou: arquivo em uso: C:\\x\\a.dll');
    expect(itemStatusText(item({ status: 'notProcessed', reason: 'cancelado' }))).toBe('não processado: cancelado');
    expect(itemStatusText(item({ status: 'done' }))).toBe('apagado');
    expect(itemStatusText(item({ status: 'running', step: 'deleting' }))).toBe('apagando');
  });

  it("AC-55 a refused UAC reads 'falhou: permissão recusada'", () => {
    expect(itemStatusText(item({ action: 'elevated', status: 'failed', reason: 'permissão recusada' }))).toBe(
      'falhou: permissão recusada',
    );
  });

  it("AC-27 a command item shows 'até X GB (estimativa)' before running and the measured size after", () => {
    const prune = item({ rule: 'pnpm-store', action: 'command', via: 'pnpm store prune', commandLine: 'pnpm store prune --store-dir C:\\p' });
    expect(proposalLine(prune)).toBe('comando · pnpm store prune --store-dir C:\\p · até 2,0 GB (estimativa)');
    expect(itemSizeText(prune)).toBe('até 2,0 GB');
    expect(itemSizeText({ ...prune, status: 'done', freedBytes: 1.5 * GB })).toBe('1,5 GB');
    expect(itemStatusText({ ...prune, status: 'running', step: 'command' })).toBe('rodando pnpm store prune');
  });

  it('AC-23 the modal line says what happens to each item', () => {
    expect(proposalLine(item())).toBe('apagar · C:\\dev\\loja\\node_modules');
    expect(proposalLine(item({ action: 'elevated', path: 'C:\\Windows\\Temp', label: 'conteúdo' }))).toBe(
      'apagar com permissão de administrador · C:\\Windows\\Temp (conteúdo)',
    );
    expect(proposalLine(item({ action: 'quarantine', path: 'C:\\dev\\x\\C\uF03A' }))).toBe('quarentena · C:\\dev\\x\\C:');
  });

  it('AC-25 AC-33 counts and the outcome label separate deleted, skipped and not processed items', () => {
    const view = batch([
      item({ status: 'done' }),
      item({ status: 'skipped', reason: 'mudou desde a varredura' }),
      item({ status: 'notProcessed', reason: 'cancelado' }),
    ]);
    expect(batchCounts(view)).toEqual({ total: 3, processed: 3, deleted: 1, quarantined: 0, skipped: 1, failed: 0, notProcessed: 1 });
    expect(batchOutcomeLabel(view)).toBe('concluída com itens pulados');
    expect(batchOutcomeLabel(batch([item({ status: 'done' })]))).toBe('concluída');
    expect(batchOutcomeLabel({ ...view, status: 'cancelled' })).toBe('cancelada por você');
    expect(TRIGGER_LABEL.manual).toBe('análise pedida por você · confirmada por você');
  });

  it('AC-53 a batch item demoted by the AI reads as quarantine in the modal', () => {
    expect(proposalLine(item({ action: 'quarantine', category: 'uncertain', demotedByAi: true }))).toBe(
      'quarentena (rebaixado pela IA) · C:\\dev\\loja\\node_modules',
    );
  });
});
