// AC-PG-55: no Painel, com a limpeza automática ligada, "o que precisa de você" mostra os incertos
// esperando revisão e o widget da limpeza automática reage a um lote automático novo; desligada,
// volta a "Lista pronta".
import { render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => null) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import type { AiReviewState, Candidate, ScanSnapshot } from '$lib/api';
import { diskStatus, history, scanSnapshot } from '$lib/app-state';
import { batch, batchItem } from '$lib/batch.fixtures';
import { applyLanguage } from '$lib/i18n.svelte';
import { pressureView } from '$lib/pressure';
import { view } from '$lib/pressure.fixtures';
import HomePage from './+page.svelte';

const GB = 1024 ** 3;
const AI_DONE: AiReviewState = { status: 'done', provider: 'claude', reason: null, durationMs: 1000, sentCount: 2, reviewedCount: 2, notSentCount: 0 };

function candidate(id: string, overrides: Partial<Candidate>): Candidate {
  return {
    id,
    rule: 'node-modules',
    category: 'regenerable',
    ruleCategory: 'regenerable',
    path: `C:\\dev\\${id}`,
    label: null,
    entryCount: 1,
    sizeBytes: GB,
    totalBytes: null,
    newestMs: null,
    olderThanDays: null,
    project: null,
    isActive: false,
    protection: null,
    isUserProtected: false,
    isRecommended: false,
    unreadCount: 0,
    via: null,
    review: null,
    ...overrides,
  };
}

function setup(autoClean: boolean) {
  diskStatus.set({
    drive: 'C:',
    freeBytes: 12 * GB,
    totalBytes: 464 * GB,
    state: 'warning',
    readAtMs: Date.now(),
    warningGb: 15,
    criticalGb: 5,
    intervalSecs: 60,
  });
  const snapshot: ScanSnapshot = {
    status: 'idle',
    progress: null,
    error: null,
    report: {
      startedAtMs: Date.now(),
      trigger: 'warning',
      durationMs: 1000,
      roots: ['C:\\dev'],
      candidates: [
        candidate('sessions', { rule: 'codex-sessions', category: 'uncertain', ruleCategory: 'uncertain', sizeBytes: 1.5 * GB }),
        candidate('stray', { rule: 'stray-path-dirs', category: 'uncertain', ruleCategory: 'uncertain', sizeBytes: 0.6 * GB }),
        candidate('played', { rule: 'cargo-target', sizeBytes: 4 * GB }),
      ],
      unread: [],
      dockerDisk: null,
      rules: [],
      activeProjectDays: 14,
      ai: AI_DONE,
    },
  };
  scanSnapshot.set(snapshot);
  history.set([]);
  pressureView.set(view({ autoClean: { enabled: autoClean, waiting: null } }));
}

describe('home page auto-clean widgets', () => {
  it("AC-PG-55 with auto-clean on shows the uncertain items waiting and the widget reacts to a new automatic batch", async () => {
    setup(true);
    render(HomePage);
    const attention = document.querySelector('[data-aioson-id="attention-uncertain"]');
    expect(attention?.textContent?.replace(/\s+/g, ' ').trim()).toBe('2,1 GB incertos esperando revisão');
    expect(screen.getByText(/O regenerável já sai sozinho\. Os incertos e os protegidos continuam com você\./)).toBeTruthy();
    expect(screen.getByText('Nenhuma limpeza automática ainda.')).toBeTruthy();

    history.set([batch({ id: 'auto-1', origin: 'automatic', freedBytes: 3.2 * GB, finishedAtMs: Date.now(), items: [batchItem()] })]);
    await tick();
    expect(screen.queryByText('Nenhuma limpeza automática ainda.')).toBeNull();
    const widget = document.querySelector('[data-aioson-id="widget-autoclean"]');
    expect(widget?.getAttribute('data-state')).toBe('ready');
    expect(widget?.textContent).toContain('3,2 GB');
    expect(widget?.querySelector('[data-aioson-id="autoclean-last"]')?.getAttribute('href')).toBe('/history?batch=auto-1');
  });

  it("AC-PG-55 with auto-clean off the attention widget is the current 'Lista pronta'", () => {
    setup(false);
    render(HomePage);
    expect(document.querySelector('[data-aioson-id="attention-uncertain"]')).toBeNull();
    expect(screen.getByText(/Lista pronta:/)).toBeTruthy();
    expect(screen.getByText('Desligada: nada sai sem a sua confirmação.')).toBeTruthy();
  });
});

/** Palavras da interface em português que não podem sobrar na tela em inglês. */
const PORTUGUESE_UI = /[ãõçáéíóúâêà]|\b(não|itens|limpeza|lista|marcados|quarentena|varredura|revisão|revisar|livres|nenhuma|aviso|agora)\b/i;

describe('home page in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('AC-app-i18n-06 AC-app-i18n-15 the dashboard widgets read in English with sizes, paths and tool names unchanged', () => {
    setup(false);
    applyLanguage('en');
    history.set([batch({ id: 'manual-1', origin: 'manual', freedBytes: 3.2 * GB, items: [batchItem(), batchItem({ candidateId: 'c2', status: 'skipped', reason: 'x' })] })]);
    render(HomePage);

    expect(screen.getByRole('heading', { name: 'C: space' })).toBeTruthy();
    expect(screen.getByText('Below 15 GB: the analysis runs on its own when the warning is crossed.')).toBeTruthy();
    const attention = document.querySelector('[data-aioson-id="widget-attention"]')!;
    expect(attention.textContent).toContain('what needs you');
    expect(attention.textContent).toContain('List ready:');
    expect(attention.textContent?.replace(/\s+/g, ' ')).toContain('0 items selected out of 3 candidates, plus 0 protected that never leave.');
    expect(document.querySelector('[data-aioson-id="scan-origin"]')?.textContent?.trim()).toMatch(/^today, .+ · on crossing the warning$/);
    expect(document.querySelector('[data-aioson-id="dashboard-ai"]')?.textContent).toBe('Claude Code · 1 s');
    expect(screen.getByRole('link', { name: /Review the list/ }).getAttribute('href')).toBe('/review');

    const ruler = document.querySelector('[data-aioson-id="disk-ruler"]')!;
    expect(ruler.getAttribute('aria-label')).toBe('Drive C: ruler');
    expect(ruler.textContent).toContain('12.0GB free');
    expect(ruler.textContent).toContain('warning 15 GB · critical 5 GB');

    const lastCleanup = document.querySelector('[data-aioson-id="widget-last-cleanup"]')!;
    expect(lastCleanup.textContent).toContain('last cleanup');
    expect(lastCleanup.textContent).toContain('3.2 GB');
    expect(lastCleanup.textContent?.replace(/\s+/g, ' ')).toContain('2 items · 1 skipped');
    const quarantineWidget = document.querySelector('[data-aioson-id="widget-quarantine"]')!;
    expect(quarantineWidget.textContent).toContain('quarantine on D:');
    expect(quarantineWidget.textContent).toContain('0 items');
    expect(quarantineWidget.textContent).toContain('Empty.');
    const docker = document.querySelector('[data-aioson-id="widget-docker"]')!;
    expect(docker.textContent).toContain('No Docker reading');
    expect(screen.getByText('Off: nothing leaves without your confirmation.')).toBeTruthy();
    expect(screen.getByText('No automatic cleanup yet.')).toBeTruthy();

    for (const id of ['widget-attention', 'disk-ruler', 'widget-last-cleanup', 'widget-quarantine', 'widget-docker', 'widget-autoclean', 'widget-sources']) {
      expect(document.querySelector(`[data-aioson-id="${id}"]`)?.textContent, id).not.toMatch(PORTUGUESE_UI);
    }
  });

  it("AC-app-i18n-06 with auto-clean on the attention widget counts the uncertain items in English", () => {
    setup(true);
    applyLanguage('en');
    render(HomePage);
    const attention = document.querySelector('[data-aioson-id="attention-uncertain"]');
    expect(attention?.textContent?.replace(/\s+/g, ' ').trim()).toBe('2.1 GB uncertain waiting for review');
    expect(screen.getByText(/Regenerable items already leave on their own\. Uncertain and protected items stay with you\. 2 uncertain items,/)).toBeTruthy();
  });
});

describe('home page pressure strip', () => {
  it('AC-PG-31 QA-F1 the strip says the memory % is the committed one and shows the physical next to it', () => {
    setup(true);
    pressureView.set(view({ sample: { ...view().sample!, memoryPct: 75.9, physicalPct: 68.6, commitPct: 75.9 } }));
    render(HomePage);
    expect(document.querySelector('[data-aioson-id="strip-memory"]')?.textContent).toBe('76%');
    expect(document.querySelector('[data-aioson-id="strip-memory-source"]')?.textContent).toBe('confirmada (física 69%)');
  });
});
