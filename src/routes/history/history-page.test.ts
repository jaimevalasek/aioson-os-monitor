// Desvio 5 e AC-PG-55: o Histórico marca o lote da limpeza automática "automático" e, com
// `?batch=<id>` (widget do Painel e notificação), mostra só aquele lote, já aberto.
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/history?batch=auto-1') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => []) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { history, quarantineLog } from '$lib/app-state';
import { batch, batchItem } from '$lib/batch.fixtures';
import HistoryPage from './+page.svelte';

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
