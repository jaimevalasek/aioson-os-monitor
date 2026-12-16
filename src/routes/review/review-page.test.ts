import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/review') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import { tick } from 'svelte';
import type { AiReview, AiReviewState, BatchProposal, Candidate, ScanReport, ScanSnapshot } from '$lib/api';
import {
  applyAiReview,
  applyScanSnapshot,
  diskStatus,
  isConfirmOpen,
  isSelectionTouched,
  pendingSnapshot,
  scanSnapshot,
  selectedIds,
  toggleSelected,
} from '$lib/app-state';
import { applyLanguage } from '$lib/i18n.svelte';
import { pressureView } from '$lib/pressure';
import { view as pressureFixture } from '$lib/pressure.fixtures';
import ReviewPage from './+page.svelte';

const GB = 1024 ** 3;
const AI_OFF: AiReviewState = { status: 'off', provider: null, reason: null, durationMs: null, sentCount: 0, reviewedCount: 0, notSentCount: 0 };

function candidate(id: string, overrides: Partial<Candidate> = {}): Candidate {
  return {
    id,
    rule: 'node-modules',
    category: 'regenerable',
    ruleCategory: 'regenerable',
    path: `C:\\dev\\${id}\\node_modules`,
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
    isRecommended: true,
    unreadCount: 0,
    via: null,
    review: null,
    ...overrides,
  };
}

function snapshotWith(startedAtMs: number, candidates: Candidate[]): ScanSnapshot {
  const report: ScanReport = {
    startedAtMs,
    trigger: 'manual',
    durationMs: 1000,
    roots: ['C:\\dev'],
    candidates,
    unread: [],
    dockerDisk: null,
    rules: [],
    activeProjectDays: 14,
    ai: AI_OFF,
  };
  return { status: 'idle', progress: null, error: null, report };
}

function resetReviewState() {
  isSelectionTouched.set(false);
  isConfirmOpen.set(false);
  pendingSnapshot.set(null);
}

function setDisk() {
  diskStatus.set({
    drive: 'C:',
    freeBytes: 12.4 * GB,
    totalBytes: 464.8 * GB,
    state: 'warning',
    readAtMs: Date.now(),
    warningGb: 15,
    criticalGb: 5,
    intervalSecs: 60,
  });
}

describe('review page', () => {
  it.each([
    [false, 'Nada a limpar agora.'],
    [true, 'Análise incompleta'],
  ] as const)('AC-13 AC-SR-09 distinguishes an empty scan with unread locations (%s)', (incomplete, heading) => {
    setDisk();
    applyScanSnapshot({
      status: 'idle',
      progress: null,
      error: null,
      report: {
        startedAtMs: Date.now(),
        trigger: 'manual',
        durationMs: 1200,
        roots: ['C:\dev'],
        candidates: [],
        unread: incomplete ? [{ path: 'C:\\dev\\locked', reason: 'sem permissão de leitura' }] : [],
        dockerDisk: null,
        rules: [],
        activeProjectDays: 14,
        ai: AI_OFF,
      },
    });
    render(ReviewPage);
    expect(screen.getByText(heading)).toBeTruthy();
    const text = document.body.textContent ?? '';
    expect(text).toContain('O C: está com 12,4 GB livres.');
    if (incomplete) {
      expect(text).toContain('C:\\dev\\locked · sem permissão de leitura');
      expect(text).not.toContain('Nada a limpar agora.');
    }
    expect(screen.getByRole('button', { name: 'Analisar de novo' })).toBeTruthy();
  });

  it('AC-08 while scanning shows the progress and the last places read', () => {
    setDisk();
    scanSnapshot.set({
      status: 'scanning',
      progress: { percent: 42, current: 'C:\dev\aioson-play', log: ['C:\Users\dev\AppData\Local\pnpm\store', 'C:\dev\aioson-play'] },
      report: null,
      error: null,
    });
    render(ReviewPage);
    expect(screen.getByText('Varrendo o C:')).toBeTruthy();
    expect(screen.getByRole('progressbar', { name: 'Progresso da varredura' }).getAttribute('aria-valuenow')).toBe('42');
    expect(document.body.textContent).toContain('C:\dev\aioson-play');
  });

  it("AC-23 AC-56 'Revisar e confirmar' opens the batch modal and Esc discards it without running anything", async () => {
    resetReviewState();
    setDisk();
    applyScanSnapshot(snapshotWith(1001, [candidate('idle')]));
    const proposal: BatchProposal = {
      id: 'p1',
      reportStartedAtMs: 1001,
      totalBytes: GB,
      deleteCount: 1,
      deleteBytes: GB,
      quarantineCount: 0,
      quarantineBytes: 0,
      quarantineDir: String.raw`D:\CleanDev\quarantine`,
      quarantineRetentionDays: 7,
      quarantineExpiresAtMs: 0,
      quarantineNote: null,
      items: [
        {
          candidateId: 'idle',
          rule: 'node-modules',
          category: 'regenerable',
          action: 'delete',
          path: 'C:\\dev\\idle\\node_modules',
          label: null,
          estimatedBytes: GB,
          freedBytes: null,
          status: 'waiting',
          step: null,
          reason: null,
          via: null,
          commandLine: null,
          demotedByAi: false,
        },
      ],
    };
    const mockedInvoke = vi.mocked(invoke);
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async (command: string) => (command === 'prepare_batch' ? proposal : undefined));
    render(ReviewPage);

    await fireEvent.click(screen.getByRole('button', { name: 'Revisar e confirmar' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar 1 item (1,0 GB) do C:?' });
    expect(mockedInvoke).toHaveBeenCalledWith('prepare_batch', { reportStartedAtMs: 1001, ids: ['idle'] });
    expect(dialog.textContent).toContain('Não dá para desfazer.');
    expect(dialog.textContent).toContain('apagar · C:\\dev\\idle\\node_modules');
    expect(screen.getByRole('button', { name: 'Limpar 1,0 GB' })).toBeTruthy();

    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(mockedInvoke).toHaveBeenCalledWith('discard_batch_proposal', { proposalId: 'p1' });
    expect(mockedInvoke.mock.calls.map(([command]) => command)).not.toContain('confirm_batch');
    expect(get(isConfirmOpen)).toBe(false);
  });

  it("AC-54 a new list waits as 'Nova lista pronta' while the selection is in use", async () => {
    resetReviewState();
    setDisk();
    applyScanSnapshot(snapshotWith(2001, [candidate('kept'), candidate('other')]));
    toggleSelected('other');
    applyScanSnapshot(snapshotWith(2002, [candidate('fresh')]));
    expect(get(scanSnapshot)?.report?.startedAtMs).toBe(2001);
    expect(get(pendingSnapshot)?.report?.startedAtMs).toBe(2002);
    render(ReviewPage);

    expect(screen.getByText('Nova lista pronta')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Ver detalhe de C:\\dev\\kept\\node_modules' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Ver a nova lista' }));
    expect(get(scanSnapshot)?.report?.startedAtMs).toBe(2002);
    expect(screen.queryByText('Nova lista pronta')).toBeNull();
    expect(await screen.findByRole('button', { name: 'Ver detalhe de C:\\dev\\fresh\\node_modules' })).toBeTruthy();
  });
});

function withAi(snapshot: ScanSnapshot, ai: Partial<AiReviewState>): ScanSnapshot {
  return { ...snapshot, report: snapshot.report && { ...snapshot.report, ai: { ...AI_OFF, ...ai } } };
}

const DEMOTED_REVIEW: AiReview = {
  provider: 'claude',
  risk: 'medium',
  explanation: 'Saída de build com um binário que pode ser a única cópia.',
  regenerable: true,
  regenCost: 'cargo build --release, cerca de 6 min.',
  suggested: 'quarantine',
  applied: 'quarantine',
};

describe('Review page AI states', () => {
  it("AC-17 the rules list shows up at once with 'IA analisando os metadados…'", async () => {
    resetReviewState();
    setDisk();
    applyScanSnapshot(withAi(snapshotWith(3001, [candidate('idle')]), { status: 'pending', provider: 'claude' }));
    render(ReviewPage);

    expect(screen.getByText('A IA está lendo os metadados')).toBeTruthy();
    expect(document.querySelector('[data-aioson-id="ai-meta"]')?.textContent).toBe('IA analisando');
    expect(document.querySelector('[data-aioson-id="cand-idle"]')?.getAttribute('aria-busy')).toBe('true');
    await fireEvent.click(screen.getByRole('button', { name: 'Ver detalhe de C:\\dev\\idle\\node_modules' }));
    expect(screen.getByText('IA analisando os metadados…')).toBeTruthy();
    // A lista por regras já pode ser marcada.
    expect(screen.getByRole('checkbox', { name: 'Marcar C:\\dev\\idle\\node_modules' }).getAttribute('aria-checked')).toBe('true');
  });

  it("AC-17 'Revisão por IA indisponível' keeps the rule text and 'Tentar de novo' asks again", async () => {
    resetReviewState();
    setDisk();
    const reason = 'O Claude Code passou de 120 s sem responder e o Codex não está instalado.';
    const unavailable = withAi(snapshotWith(3002, [candidate('idle')]), { status: 'unavailable', reason });
    applyScanSnapshot(unavailable);
    const retried = withAi(unavailable, { status: 'pending', provider: 'claude' }).report;
    const mockedInvoke = vi.mocked(invoke);
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async () => undefined);
    render(ReviewPage);

    const banner = screen.getByRole('alert');
    expect(banner.textContent).toContain('Revisão por IA indisponível');
    expect(banner.textContent).toContain(reason);
    expect(banner.textContent).toContain('A lista abaixo usa as explicações fixas de cada regra.');
    expect(document.querySelector('[data-aioson-id="ai-meta"]')?.textContent).toBe('IA indisponível · só regras');
    await fireEvent.click(screen.getByRole('button', { name: 'Ver detalhe de C:\\dev\\idle\\node_modules' }));
    expect(screen.getByText('Explicação (texto fixo da regra)')).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Tentar de novo' }));
    expect(mockedInvoke).toHaveBeenCalledWith('retry_ai_review', { reportStartedAtMs: 3002 });
    // O backend avisa pelo evento `ai-review-updated` que a lista voltou para "IA analisando".
    applyAiReview(retried as ScanReport);
    expect(await screen.findByText('A IA está lendo os metadados')).toBeTruthy();
    expect(screen.queryByText('Revisão por IA indisponível')).toBeNull();
  });

  it('AC-19 AC-53 the AI explanation, the cost and a demotion to quarantine show in the list and the detail', async () => {
    resetReviewState();
    setDisk();
    const demoted = candidate('engine', {
      rule: 'cargo-target',
      category: 'uncertain',
      path: 'C:\\dev\\engine\\target',
      review: DEMOTED_REVIEW,
    });
    applyScanSnapshot(withAi(snapshotWith(3003, [demoted]), { status: 'done', provider: 'claude', durationMs: 34_000 }));
    render(ReviewPage);

    expect(document.querySelector('[data-aioson-id="ai-meta"]')?.textContent).toBe('IA: Claude Code em 34 s');
    const row = document.querySelector('[data-aioson-id="ai-engine"]')?.textContent ?? '';
    expect(row).toContain('risco médio');
    expect(row).toContain('IA: quarentena, reversível');
    expect(document.querySelector('[data-category="uncertain"]')).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Ver detalhe de C:\\dev\\engine\\target' }));
    const detail = screen.getByRole('complementary', { name: 'Detalhe do item' }).textContent ?? '';
    expect(detail).toContain(DEMOTED_REVIEW.explanation);
    expect(detail).toContain('Claude Code · só metadados · sem sessão gravada');
    expect(detail).toContain(DEMOTED_REVIEW.regenCost);
    expect(detail).toContain('Movido para a quarentena em');
    expect(detail).toContain('A IA rebaixou este item de apagar de vez para a quarentena.');
  });

  it("AC-53 'manter' unselects the item, which stays selectable, and a late answer never changes the open modal", async () => {
    resetReviewState();
    setDisk();
    const pending = withAi(snapshotWith(3004, [candidate('idle'), candidate('other')]), { status: 'pending', provider: 'claude' });
    applyScanSnapshot(pending);
    const proposal: BatchProposal = {
      id: 'p2',
      reportStartedAtMs: 3004,
      totalBytes: GB,
      deleteCount: 1,
      deleteBytes: GB,
      quarantineCount: 0,
      quarantineBytes: 0,
      quarantineDir: String.raw`D:\CleanDev\quarantine`,
      quarantineRetentionDays: 7,
      quarantineExpiresAtMs: 0,
      quarantineNote: null,
      items: [
        {
          candidateId: 'idle',
          rule: 'node-modules',
          category: 'regenerable',
          action: 'delete',
          path: 'C:\\dev\\idle\\node_modules',
          label: null,
          estimatedBytes: GB,
          freedBytes: null,
          status: 'waiting',
          step: null,
          reason: null,
          via: null,
          commandLine: null,
          demotedByAi: false,
        },
      ],
    };
    const mockedInvoke = vi.mocked(invoke);
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async (command: string) => (command === 'prepare_batch' ? proposal : undefined));
    render(ReviewPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Revisar e confirmar' }));
    const dialog = await screen.findByRole('dialog');

    const keep: AiReview = { ...DEMOTED_REVIEW, risk: 'high', suggested: 'keep', applied: 'keep' };
    const answered = withAi(pending, { status: 'done', provider: 'claude', durationMs: 20_000 }).report as ScanReport;
    answered.candidates = answered.candidates.map((c) => (c.id === 'idle' ? { ...c, isRecommended: false, review: keep } : c));
    applyAiReview(answered);
    await tick();

    expect(get(selectedIds).has('idle')).toBe(false);
    expect(get(selectedIds).has('other')).toBe(true);
    expect(dialog.textContent).toContain('apagar · C:\\dev\\idle\\node_modules');
    expect(screen.getByRole('dialog').textContent).toBe(dialog.textContent);
    expect(document.querySelector('[data-aioson-id="ai-idle"]')?.textContent).toContain('IA: manter por agora');
    expect(screen.getByRole('checkbox', { name: 'Marcar C:\\dev\\idle\\node_modules' }).getAttribute('aria-checked')).toBe('false');
  });

  it("BR-21 groups over the per-call limit are counted as 'não foram revisados'", () => {
    resetReviewState();
    setDisk();
    applyScanSnapshot(withAi(snapshotWith(3005, [candidate('idle')]), { status: 'done', provider: 'codex', durationMs: 50_000, notSentCount: 25 }));
    render(ReviewPage);
    const banner = document.querySelector('[data-aioson-id="ai-not-sent"]')?.textContent ?? '';
    expect(banner).toContain('25 itens não foram revisados pela IA');
    expect(banner).toContain('ficam com o texto fixo da regra');
  });
});

describe('Review page auto-clean texts', () => {
  it("AC-PG-54 the context names the regenerable exception with auto-clean on and goes back to 'nada sai sem você' when off", async () => {
    resetReviewState();
    setDisk();
    applyScanSnapshot({ status: 'idle', progress: null, error: null, report: null });
    pressureView.set(pressureFixture({ autoClean: { enabled: true, waiting: null } }));
    render(ReviewPage);
    const context = () => document.querySelector('[data-aioson-id="review-context"]')?.textContent;
    expect(context()).toBe('revisão · só o regenerável livre sai sozinho');
    expect(screen.getByText(/Só o regenerável que nada está usando sai sozinho/)).toBeTruthy();
    pressureView.set(pressureFixture({ autoClean: { enabled: false, waiting: null } }));
    await tick();
    expect(context()).toBe('revisão · nada sai sem você');
    expect(screen.getByText(/Nada sai do C: sem a sua confirmação\./)).toBeTruthy();
    pressureView.set(null);
  });
});

/** Palavras da interface em português que não podem sobrar na tela em inglês. */
const PORTUGUESE_UI = /[ãõçáéíóúâêà]|\b(não|itens|limpar|marcar|marcados|regra|quarentena|apagar|revisar|varredura|candidatos|protegidos?)\b/i;

describe('Review page in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('AC-app-i18n-06 AC-app-i18n-15 the list, filters, detail, gate and batch modal read in English; the stored AI text stays as written', async () => {
    resetReviewState();
    setDisk();
    applyLanguage('en');
    const demoted = candidate('engine', {
      rule: 'cargo-target',
      category: 'uncertain',
      path: 'C:\\dev\\engine\\target',
      isRecommended: false,
      review: DEMOTED_REVIEW,
    });
    const locked = candidate('release', {
      rule: 'release-artifacts',
      category: 'protected',
      ruleCategory: 'protected',
      path: 'C:\\dev\\engine\\release-artifacts',
      isRecommended: false,
      protection: 'May be the only copy of an installer or package already shipped.',
    });
    const snapshot = withAi(snapshotWith(4001, [candidate('idle'), demoted, locked]), { status: 'done', provider: 'claude', durationMs: 34_000 });
    applyScanSnapshot({
      ...snapshot,
      report: snapshot.report && { ...snapshot.report, unread: [{ path: 'C:\\dev\\locked', reason: 'no read permission' }] },
    });
    const proposal: BatchProposal = {
      id: 'p-en',
      reportStartedAtMs: 4001,
      totalBytes: GB,
      deleteCount: 1,
      deleteBytes: GB,
      quarantineCount: 0,
      quarantineBytes: 0,
      quarantineDir: String.raw`D:\CleanDev\quarantine`,
      quarantineRetentionDays: 7,
      quarantineExpiresAtMs: 0,
      quarantineNote: null,
      items: [
        {
          candidateId: 'idle',
          rule: 'node-modules',
          category: 'regenerable',
          action: 'delete',
          path: 'C:\\dev\\idle\\node_modules',
          label: null,
          estimatedBytes: GB,
          freedBytes: null,
          status: 'waiting',
          step: null,
          reason: null,
          via: null,
          commandLine: null,
          demotedByAi: false,
        },
      ],
    };
    const mockedInvoke = vi.mocked(invoke);
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async (command: string) => (command === 'prepare_batch' ? proposal : undefined));
    render(ReviewPage);

    expect(screen.getByRole('heading', { name: 'What can leave C:' })).toBeTruthy();
    expect(document.querySelector('[data-aioson-id="ai-meta"]')?.textContent).toBe('AI: Claude Code in 34 s');
    const filters = screen.getByRole('group', { name: 'Filter by category' });
    expect(within(filters).getAllByRole('button').map((b) => b.textContent?.replace(/\s+/g, ' ').trim())).toEqual([
      'All 3',
      'Regenerable 1',
      'Uncertain 1',
      'Protected 1',
    ]);
    expect(document.querySelector('[data-aioson-id="scan-unread"]')?.textContent).toContain('1 location not read');
    expect(document.querySelector('[data-aioson-id="scan-unread"]')?.textContent).toContain('C:\\dev\\locked · no read permission');
    const row = document.querySelector('[data-aioson-id="ai-engine"]')?.textContent ?? '';
    expect(row).toContain('medium risk');
    expect(row).toContain('AI: quarantine, reversible');
    expect(document.querySelector('[data-aioson-id="cand-release"]')?.textContent).toContain('protected');
    expect(document.querySelector('[data-aioson-id="selection-total"]')?.textContent).toBe('1 item · 1.0 GB');
    expect(document.querySelector('[data-aioson-id="selection-split"]')?.textContent).toBe('1 delete for good (1.0 GB) · 0 quarantine (0 MB)');

    await fireEvent.click(screen.getByRole('button', { name: 'View details of C:\\dev\\engine\\target' }));
    const detail = screen.getByRole('complementary', { name: 'Item details' }).textContent ?? '';
    // A explicação da IA aparece como foi escrita (RULE-app-i18n-05); o resto da tela segue o inglês.
    expect(detail).toContain(DEMOTED_REVIEW.explanation);
    expect(detail).toContain('Claude Code · metadata only · no session saved');
    expect(detail).toContain('Moved to the quarantine in ');
    expect(detail).toContain('The AI downgraded this item from deleting for good to the quarantine.');
    expect(screen.getByRole('button', { name: 'Always ignore' })).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Review and confirm' }));
    const dialog = await screen.findByRole('dialog', { name: 'Clean 1 item (1.0 GB) from C:?' });
    expect(dialog.textContent).toContain('Delete for good: 1 item.');
    expect(dialog.textContent).toContain('This cannot be undone.');
    expect(dialog.textContent).toContain('delete · C:\\dev\\idle\\node_modules');
    expect(within(dialog).getByRole('button', { name: 'Clean 1.0 GB' })).toBeTruthy();
    expect(within(dialog).getByRole('button', { name: 'Cancel' })).toBeTruthy();
    const screenText = (document.body.textContent ?? '').replace(DEMOTED_REVIEW.explanation, '').replace(DEMOTED_REVIEW.regenCost, '');
    expect(screenText).not.toMatch(PORTUGUESE_UI);
    await fireEvent.keyDown(window, { key: 'Escape' });
  });

  it("AC-app-i18n-06 the scanning state and the empty review read in English", () => {
    resetReviewState();
    setDisk();
    applyLanguage('en');
    scanSnapshot.set({ status: 'scanning', progress: { percent: 42, current: 'C:\\dev', log: ['C:\\dev\\aioson-play'] }, report: null, error: null });
    const first = render(ReviewPage);
    expect(screen.getByText('Scanning C:')).toBeTruthy();
    expect(screen.getByRole('progressbar', { name: 'Scan progress' }).getAttribute('aria-valuenow')).toBe('42');
    expect(screen.getByText('The rule-based list shows up as soon as the scan finishes.')).toBeTruthy();
    first.unmount();

    applyScanSnapshot({ status: 'idle', progress: null, error: null, report: null });
    render(ReviewPage);
    expect(screen.getByText('No analysis yet.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Analyze now' })).toBeTruthy();
    expect(document.body.textContent).not.toMatch(PORTUGUESE_UI);
  });
});
