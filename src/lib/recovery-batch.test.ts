import { describe, expect, it } from 'vitest';
import { batch, batchItem } from './batch.fixtures';
import { itemSizeText, observedSpace, pendingCopy } from './batch';
import type { QuarantineItem } from './api';
import { applyLanguage } from './i18n.svelte';

describe('AC-SR-29 observed space', () => {
  it('uses only the two disk readings, including losses and transfers', () => {
    applyLanguage('pt-BR');
    expect(itemSizeText(batchItem({ status: 'skipped', estimatedBytes: 1024 ** 3 }))).toBe('Est. 1,0 GB');
    const view = batch({ freedBytes: 123, quarantinedBytes: 3 * 1024 ** 3 });
    expect(observedSpace(view)).toBe('+2,0 GB');
    expect(observedSpace({ ...view, freeAfterBytes: 9 * 1024 ** 3 })).toBe('−1,0 GB');
    expect(observedSpace({ ...view, freeAfterBytes: view.freeBeforeBytes })).toBe('0 MB');
    expect(observedSpace({ ...view, freeAfterBytes: null })).toBe('Indisponível');
    expect(observedSpace({ ...view, freeBeforeBytes: null })).toBe('Indisponível');
  });
});

describe('AC-SR-30 recoverable copies', () => {
  const item = batchItem({ action: 'quarantine' });
  const view = batch({ items: [item] });
  const copy: QuarantineItem = {
    id: 'b1-0', batchId: view.id, rule: item.rule, path: item.path, label: null,
    root: 'D:\\hold', sizeBytes: 80, movedAtMs: 1, expiresAtMs: 2, state: 'active',
    note: null, conflicts: [], isAvailable: true,
  };
  it('keeps overdue or disconnected copies pending until the index records an exit', () => {
    expect(pendingCopy(view, 0, [copy])).toEqual(copy);
    expect(pendingCopy(view, 0, [{ ...copy, isAvailable: false }])?.isAvailable).toBe(false);
    expect(pendingCopy(view, 0, [])).toBeUndefined();
    expect(pendingCopy(view, 0, [{ ...copy, batchId: 'other' }])).toBeUndefined();
    expect(pendingCopy(view, 0, [{ ...copy, id: 'b1-1' }])).toBeUndefined();
    expect(pendingCopy(batch(), 0, [copy])).toBeUndefined();
  });
  it('identifies the held copy from an interrupted removal', () => {
    const interrupted = batch({ items: [{ ...item, status: 'failed' }], status: 'interrupted' });
    expect(pendingCopy(interrupted, 0, [{ ...copy, state: 'held' }])?.id).toBe('b1-0');
    expect(pendingCopy(interrupted, 0, [copy])).toBeUndefined();
  });
});
