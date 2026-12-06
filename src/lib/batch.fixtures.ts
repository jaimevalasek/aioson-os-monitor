// Lotes de teste para o Histórico e os widgets do Painel.
import type { BatchItemView, BatchView } from './api';

const GB = 1024 ** 3;

export function batchItem(overrides: Partial<BatchItemView> = {}): BatchItemView {
  return {
    candidateId: 'c1',
    rule: 'node-modules',
    category: 'regenerable',
    action: 'delete',
    path: 'C:\\dev\\loja\\node_modules',
    label: null,
    estimatedBytes: GB,
    freedBytes: GB,
    status: 'done',
    step: null,
    reason: null,
    via: null,
    commandLine: null,
    demotedByAi: false,
    ...overrides,
  };
}

export function batch(overrides: Partial<BatchView> = {}): BatchView {
  return {
    id: 'b1',
    origin: 'manual',
    status: 'done',
    trigger: 'warning',
    confirmedAtMs: 0,
    finishedAtMs: 1,
    freeBeforeBytes: 10 * GB,
    freeAfterBytes: 12 * GB,
    freedBytes: 2 * GB,
    quarantinedBytes: 0,
    cancelRequested: false,
    items: [batchItem()],
    interruptedAtMs: null,
    recovery: null,
    ...overrides,
  };
}
