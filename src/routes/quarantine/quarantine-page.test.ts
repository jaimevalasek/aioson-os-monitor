import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/quarantine') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import type { QuarantineItem, QuarantineView, RestoreResult } from '$lib/api';
import { batchView, quarantine } from '$lib/app-state';
import { applyLanguage } from '$lib/i18n.svelte';
import { toasts } from '$lib/toasts';
import QuarantinePage from './+page.svelte';

/** Palavras da interface em português que não podem sobrar na tela em inglês. */
const PORTUGUESE_UI = /[ãõçáéíóúâêà]|\b(não|itens|limpeza|lote|quarentena|restaurar|apagar|regra|tamanho|movido|expira|dias)\b/i;

const DAY_MS = 24 * 60 * 60 * 1000;
const MB = 1024 ** 2;
const DIR = String.raw`D:\CleanDev\quarantine`;
const ORIGINAL = String.raw`C:\dev\online\Program Files`;

function item(overrides: Partial<QuarantineItem> = {}): QuarantineItem {
  const moved = Date.now() - DAY_MS;
  return {
    id: 'b1-0',
    batchId: 'b1',
    rule: 'stray-path-dirs',
    path: ORIGINAL,
    label: null,
    root: DIR,
    sizeBytes: 410 * MB,
    movedAtMs: moved,
    expiresAtMs: Date.now() + 6 * DAY_MS,
    state: 'active',
    note: null,
    conflicts: [],
    isAvailable: true,
    ...overrides,
  };
}

function view(items: QuarantineItem[], overrides: Partial<QuarantineView> = {}): QuarantineView {
  return { dir: DIR, retentionDays: 7, items, unavailableDrive: null, blocked: null, ...overrides };
}

function serve(current: QuarantineView, after: QuarantineView = view([])) {
  const mockedInvoke = vi.mocked(invoke);
  mockedInvoke.mockReset();
  mockedInvoke.mockImplementation(async (command: string) => {
    if (command === 'get_quarantine') return current;
    if (command === 'restore_quarantine_item') {
      const result: RestoreResult = {
        report: { path: ORIGINAL, restoredFiles: 3, restoredBytes: 410 * MB, conflicts: [], failures: [], isComplete: true },
        quarantine: after,
      };
      return result;
    }
    if (command === 'purge_quarantine_item') return after;
    if (command === 'get_quarantine_log' || command === 'get_history') return [];
    return undefined;
  });
  return mockedInvoke;
}

function commands(mockedInvoke: ReturnType<typeof serve>): string[] {
  return mockedInvoke.mock.calls.map(([command]) => command);
}

beforeEach(() => {
  quarantine.set(null);
  batchView.set(null);
  toasts.set([]);
});

describe('Quarentena screen', () => {
  it('AC-34 lists the original path, size, entry and expiry dates and says the exit was authorized in the batch', async () => {
    const entry = item();
    serve(view([entry]));
    render(QuarantinePage);

    const table = await screen.findByRole('table', { name: 'Itens em quarentena' });
    const row = within(table).getAllByRole('row')[1];
    expect(row.textContent).toContain(ORIGINAL);
    expect(row.textContent).toContain('410 MB');
    expect(row.textContent).toContain(new Date(entry.movedAtMs).toLocaleDateString('pt-BR'));
    expect(row.textContent).toContain(new Date(entry.expiresAtMs).toLocaleDateString('pt-BR'));
    expect(row.textContent).toContain('em 6 dias');
    expect(document.body.textContent).toContain('essa saída foi autorizada quando você confirmou o lote');
  });

  it("AC-35 AC-56 'Restaurar' opens the modal; 'Cancelar' and Esc restore nothing; confirming restores the item", async () => {
    const mockedInvoke = serve(view([item()]));
    render(QuarantinePage);
    const restore = await screen.findByRole('button', { name: 'Restaurar' });

    await fireEvent.click(restore);
    let dialog = screen.getByRole('dialog', { name: 'Restaurar Program Files para o C:?' });
    expect(dialog.textContent).toContain('Se já existir algo nesse caminho, nada é sobrescrito.');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();

    await fireEvent.click(restore);
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(commands(mockedInvoke)).not.toContain('restore_quarantine_item');

    await fireEvent.click(restore);
    dialog = screen.getByRole('dialog');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Restaurar 410 MB' }));
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(mockedInvoke).toHaveBeenCalledWith('restore_quarantine_item', { id: 'b1-0' });
    expect(get(toasts).map((t) => t.message)).toContain('Restaurado para o caminho original.');
    expect(await screen.findByText('A quarentena está vazia.')).toBeTruthy();
  });

  it("AC-36 AC-56 'Apagar agora' opens a destructive modal; Esc deletes nothing; confirming purges the item", async () => {
    const mockedInvoke = serve(view([item()]));
    render(QuarantinePage);
    const purge = await screen.findByRole('button', { name: 'Apagar agora' });

    await fireEvent.click(purge);
    const dialog = screen.getByRole('dialog', { name: 'Apagar Program Files de vez?' });
    expect(dialog.textContent).toContain('Não dá para desfazer.');
    expect(within(dialog).getByRole('button', { name: 'Cancelar' })).toBe(document.activeElement);
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(commands(mockedInvoke)).not.toContain('purge_quarantine_item');

    await fireEvent.click(purge);
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Apagar 410 MB' }));
    await vi.waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith('purge_quarantine_item', { id: 'b1-0' }));
    expect(await screen.findByText('A quarentena está vazia.')).toBeTruthy();
  });

  it('AC-35 conflicts left by a restore stay listed on the row', async () => {
    serve(view([item({ conflicts: [String.raw`C:\dev\online\Program Files\b.txt`] })]));
    render(QuarantinePage);
    const conflicts = await screen.findByText(/já existe no caminho original, não foi sobrescrito/);
    expect(conflicts.textContent).toContain(String.raw`C:\dev\online\Program Files\b.txt`);
  });

  it('AC-37 shows the empty state and, with D: unavailable, that restore and expiry are paused', async () => {
    serve(view([], { unavailableDrive: 'D:' }));
    render(QuarantinePage);
    expect(await screen.findByText('A quarentena está vazia.')).toBeTruthy();
    const banner = screen.getByRole('alert');
    expect(banner.textContent).toContain('O D: não está acessível');
    expect(banner.textContent).toContain('Restaurar e expirar ficam pausados até o D: voltar.');
  });

  it('AC-37 RULE-15 actions are disabled while D: is unavailable or a batch is running', async () => {
    serve(view([item({ isAvailable: false })], { unavailableDrive: 'D:' }));
    const first = render(QuarantinePage);
    expect(((await screen.findByRole('button', { name: 'Restaurar' })) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Apagar agora' }) as HTMLButtonElement).disabled).toBe(true);
    first.unmount();

    quarantine.set(null);
    serve(view([item()], { blocked: 'Uma limpeza está em andamento. Restaurar e apagar voltam quando ela terminar.' }));
    render(QuarantinePage);
    expect(((await screen.findByRole('button', { name: 'Restaurar' })) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByRole('status').textContent).toContain('Uma limpeza está em andamento.');
  });
});

describe('Quarantine screen in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('AC-app-i18n-06 AC-app-i18n-15 the table, chips and modals read in English with paths, sizes and rules unchanged', async () => {
    applyLanguage('en');
    const entry = item();
    const mockedInvoke = serve(view([entry]));
    render(QuarantinePage);

    const table = await screen.findByRole('table', { name: 'Items in quarantine' });
    expect(within(table).getAllByRole('columnheader').map((th) => th.textContent)).toEqual([
      'Original path',
      'Rule',
      'Moved on',
      'Expires',
      'Size',
      'Actions',
    ]);
    const row = within(table).getAllByRole('row')[1];
    expect(row.textContent).toContain(ORIGINAL);
    expect(row.textContent).toContain('410 MB');
    expect(row.textContent).toContain('stray-path-dirs');
    expect(row.textContent).toContain('in 6 days');
    expect(row.textContent).toContain(new Date(entry.expiresAtMs).toLocaleDateString('en', { day: '2-digit', month: '2-digit', year: 'numeric' }));
    expect(document.body.textContent).toContain('that exit was authorized when you confirmed the batch');
    expect(document.querySelector('[data-aioson-id="quarantine-total"]')?.textContent).toBe('1 item · 410 MB');

    await fireEvent.click(screen.getByRole('button', { name: 'Delete now' }));
    const purge = screen.getByRole('dialog', { name: 'Delete Program Files for good?' });
    expect(purge.textContent).toContain('It leaves D: now, without waiting for the 6 days left. This cannot be undone.');
    expect(within(purge).getByRole('button', { name: 'Delete 410 MB' })).toBeTruthy();
    await fireEvent.click(within(purge).getByRole('button', { name: 'Cancel' }));

    await fireEvent.click(screen.getByRole('button', { name: 'Restore' }));
    const restore = screen.getByRole('dialog', { name: 'Restore Program Files to C:?' });
    expect(document.body.textContent).not.toMatch(PORTUGUESE_UI);
    await fireEvent.click(within(restore).getByRole('button', { name: 'Restore 410 MB' }));
    await vi.waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith('restore_quarantine_item', { id: 'b1-0' }));
    expect(get(toasts).map((t) => t.message)).toContain('Restored to the original path.');
    expect(await screen.findByText('The quarantine is empty.')).toBeTruthy();
  });

  it('AC-app-i18n-14 a held item keeps the note stored in Portuguese while the screen speaks English', async () => {
    applyLanguage('en');
    const note = 'a limpeza falhou no meio: o original continua no C:';
    serve(view([item({ state: 'held', note, conflicts: [String.raw`C:\dev\online\Program Files\b.txt`] })], { unavailableDrive: 'D:' }));
    render(QuarantinePage);

    expect(await screen.findByText(note)).toBeTruthy();
    expect(screen.getByText('never expires')).toBeTruthy();
    expect(screen.getByText(/already exists at the original path, not overwritten/).textContent).toContain(
      String.raw`C:\dev\online\Program Files\b.txt`,
    );
    const banner = screen.getByRole('alert');
    expect(banner.textContent).toContain('D: is not reachable');
    expect(banner.textContent).toContain('Restore and expiry are paused until D: comes back.');
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
    expect(document.body.textContent?.replace(note, '')).not.toMatch(PORTUGUESE_UI);
  });
});
