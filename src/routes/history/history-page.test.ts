// Desvio 5 e AC-PG-55: o Histórico marca o lote da limpeza automática "automático" e, com
// `?batch=<id>` (widget do Painel e notificação), mostra só aquele lote, já aberto.
import { render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/history?batch=auto-1') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => []) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { history, quarantineLog } from '$lib/app-state';
import { batch, batchItem } from '$lib/batch.fixtures';
import { applyLanguage } from '$lib/i18n.svelte';
import HistoryPage from './+page.svelte';

const GB = 1024 ** 3;
/** Palavras da interface em português que não podem sobrar na tela em inglês. */
const PORTUGUESE_UI = /[ãõçáéíóúâêà]|\b(não|itens|limpeza|limpezas|lote|lotes|quarentena|apagados?|pulados?|gatilho|quando|regra|tamanho)\b/i;

describe('history page', () => {
  it("AC-PG-55 '?batch=' shows only the automatic batch, marked 'automático' and already open", () => {
    quarantineLog.set([]);
    history.set([
      batch({ id: 'auto-1', origin: 'automatic', trigger: 'warning', items: [batchItem({ path: 'C:\dev\idle\node_modules' })] }),
      batch({ id: 'manual-1', origin: 'manual', trigger: 'manual' }),
    ]);
    render(HistoryPage);
    expect(document.querySelector('[data-aioson-id="hist-auto-1"]')).toBeTruthy();
    expect(document.querySelector('[data-aioson-id="hist-manual-1"]')).toBeNull();
    const trigger = document.querySelector('[data-aioson-id="hist-trigger-auto-1"]')?.textContent?.replace(/\s+/g, ' ').trim();
    expect(trigger).toBe('automático limpeza automática no aviso · automático');
    expect(document.querySelector('[data-aioson-id="hist-items-auto-1"]')).toBeTruthy();
    expect(screen.getByText('Ver todas as limpezas').getAttribute('href')).toBe('/history');
  });
});

describe('history page in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('AC-app-i18n-14 records written in Portuguese open in English: labels in English, stored reasons shown as written', () => {
    applyLanguage('en');
    const stored = 'mudou desde a varredura';
    const expires = new Date(2026, 11, 9, 12).getTime();
    quarantineLog.set([
      { atMs: expires, kind: 'expired', recordId: 'r1', batchId: 'auto-1', rule: 'codex-sessions', path: 'C:\\Users\\dev\\.codex\\sessions', label: null, sizeBytes: GB, conflicts: 0, expiresAtMs: expires },
      { atMs: expires - 1, kind: 'restored', recordId: 'r2', batchId: 'auto-1', rule: 'stray-path-dirs', path: 'C:\\dev\\x\\C:', label: null, sizeBytes: GB, conflicts: 2, expiresAtMs: expires },
    ]);
    history.set([
      batch({
        id: 'auto-1',
        origin: 'manual',
        trigger: 'manual',
        status: 'cancelled',
        items: [
          batchItem({ path: 'C:\\dev\\loja\\node_modules' }),
          batchItem({ candidateId: 'c2', rule: 'build-outputs', path: 'C:\\dev\\site\\dist', status: 'skipped', freedBytes: null, reason: stored }),
        ],
      }),
    ]);
    render(HistoryPage);

    expect(screen.getByRole('heading', { name: 'Previous cleanups' })).toBeTruthy();
    const table = screen.getByRole('table', { name: 'Cleanup batches' });
    expect(within(table).getAllByRole('columnheader').map((th) => th.textContent)).toEqual(['When', 'Trigger', 'Items', 'Skipped', 'Change on C:']);
    const trigger = document.querySelector('[data-aioson-id="hist-trigger-auto-1"]')?.textContent?.replace(/\s+/g, ' ').trim();
    expect(trigger).toBe('analysis requested by you · confirmed by you · cancelled');
    expect(table.textContent).toContain('2 (1 deleted, 0 quarantine)');
    const items = document.querySelector('[data-aioson-id="hist-items-auto-1"]')!;
    expect(items.textContent).toContain('deleted · node-modules');
    // A frase guardada no registro aparece como foi escrita (RULE-app-i18n-05).
    expect(items.textContent).toContain(`skipped: ${stored} · build-outputs`);

    const log = screen.getByRole('table', { name: 'Quarantine exits' });
    expect(log.textContent).toContain('expired · date set in the batch (12/09/2026)');
    expect(log.textContent).toContain('restored · 2 conflicts stayed');
    // AC-app-i18n-15: caminhos, nomes de regra e unidades iguais nos dois idiomas.
    expect(log.textContent).toContain('C:\\Users\\dev\\.codex\\sessions');
    expect(log.textContent).toContain('1.0 GB');
    expect(screen.getByText('View all cleanups').getAttribute('href')).toBe('/history');
    expect(document.body.textContent?.replace(stored, '')).not.toMatch(PORTUGUESE_UI);
  });
});
