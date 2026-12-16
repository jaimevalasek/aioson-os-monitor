import { afterEach, describe, expect, it } from 'vitest';
import type { AiReview, AiReviewState, Candidate, RuleInfo, ScanReport } from './api';
import { applyLanguage } from './i18n.svelte';
import {
  CATEGORY_VIEW,
  EMPTY_FILTER,
  PROVIDER_NAME,
  RISK_VIEW,
  aiDecisionNote,
  aiMetaText,
  aiSummaryText,
  candidateTitle,
  categoryCounts,
  filterCandidates,
  filterLabels,
  groupByCategory,
  pruneSelection,
  recommendationText,
  recommendedIds,
  selectionTotals,
  topSources,
  visibleCandidates,
} from './review';

it('AC-SR-10 keeps manual residues out of recommendations even after a favorable review', () => {
  const existing = candidate('existing', { isRecommended: true });
  const manual = candidate('manual', {
    rule: 'npm-debug-log',
    category: 'uncertain',
    isRecommended: true,
    residue: { verified: true, cutoffMs: 100 },
    review: { provider: 'claude', risk: 'low', explanation: 'x', regenerable: true, regenCost: 'y', suggested: 'delete', applied: 'quarantine' },
  });
  const unknown = candidate('unknown', { rule: 'rustup-partial', isRecommended: true, residue: { verified: false, cutoffMs: 100 } });
  expect(recommendedIds([existing, manual, unknown])).toEqual(new Set(['existing']));
  expect(pruneSelection(new Set(['manual', 'unknown']), [manual, unknown])).toEqual(new Set(['manual']));
});

const GB = 1024 ** 3;

function rule(id: string, category: RuleInfo['category'], sourceKey = id, sourceLabel = id): RuleInfo {
  return { id, category, sourceKey, sourceLabel, explanation: '', regenCost: '', action: '', via: null };
}

function candidate(id: string, overrides: Partial<Candidate>): Candidate {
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

const idleNodeModules = candidate('idle', {});
const activeTarget = candidate('play', {
  rule: 'cargo-target',
  path: 'C:\\dev\\aioson-play\\src-tauri\\target',
  sizeBytes: 19 * GB,
  isActive: true,
  isRecommended: false,
});
const codexSessions = candidate('codex', {
  rule: 'codex-sessions',
  category: 'uncertain',
  ruleCategory: 'uncertain',
  path: 'C:\\Users\\dev\\.codex\\sessions',
  label: 'mais de 30 dias',
  sizeBytes: 5 * GB,
  isRecommended: false,
});
const claudeTranscripts = candidate('claude', {
  rule: 'claude-transcripts',
  category: 'uncertain',
  ruleCategory: 'uncertain',
  path: 'C:\\Users\\dev\\.claude\\projects',
  sizeBytes: 2 * GB,
  isRecommended: false,
});
const releaseArtifacts = candidate('release', {
  rule: 'release-artifacts',
  category: 'protected',
  ruleCategory: 'protected',
  path: 'C:\\dev\\aioson-play\\release-artifacts',
  sizeBytes: 3 * GB,
  protection: 'Pode ser a única cópia de um instalador ou pacote já distribuído.',
  isRecommended: false,
});
const distWithGit = candidate('site', {
  rule: 'build-outputs',
  category: 'protected',
  path: 'C:\\dev\\site\\dist',
  protection: 'Contém .git: repositório git.',
  isRecommended: false,
});

const report: ScanReport = {
  startedAtMs: 1,
  trigger: 'manual',
  durationMs: 1000,
  ai: { status: 'off', provider: null, reason: null, durationMs: null, sentCount: 0, reviewedCount: 0, notSentCount: 0 },
  roots: ['C:\\dev'],
  candidates: [activeTarget, codexSessions, releaseArtifacts, claudeTranscripts, idleNodeModules, distWithGit],
  unread: [],
  dockerDisk: { path: 'C:\\WSL\\DockerDesktopData\\disk\\docker_data.vhdx', sizeBytes: 118 * GB },
  rules: [
    rule('node-modules', 'regenerable', 'node-modules', 'node_modules'),
    rule('cargo-target', 'regenerable', 'cargo-target', 'target do Cargo'),
    rule('build-outputs', 'regenerable', 'build-outputs', 'Saídas de build'),
    rule('codex-sessions', 'uncertain', 'ai-sessions', 'Sessões das CLIs de IA'),
    rule('claude-transcripts', 'uncertain', 'ai-sessions', 'Sessões das CLIs de IA'),
    rule('release-artifacts', 'protected', 'release-artifacts', 'release-artifacts'),
  ],
  activeProjectDays: 14,
};

describe('review selection', () => {
  it('AC-21 preselects only regenerable items of inactive projects', () => {
    expect([...recommendedIds(report.candidates)]).toEqual(['idle']);
  });

  it('AC-21 marking or unmarking updates "N itens · X GB" and the quarantine count', () => {
    const selected = new Set(['idle', 'codex', 'play']);
    expect(selectionTotals(report.candidates, selected)).toEqual({
      count: 3,
      bytes: 25 * GB,
      deleteCount: 2,
      deleteBytes: 20 * GB,
      quarantineCount: 1,
      quarantineBytes: 5 * GB,
    });
  });

  it('AC-11 an active project item can be marked by hand', () => {
    const totals = selectionTotals(report.candidates, new Set(['play']));
    expect(totals.count).toBe(1);
    expect(totals.deleteBytes).toBe(19 * GB);
  });

  it('AC-10 protected items never count as selected, even if their id is in the selection', () => {
    expect(selectionTotals(report.candidates, new Set(['release', 'site'])).count).toBe(0);
    expect([...pruneSelection(new Set(['release', 'idle', 'gone']), report.candidates)]).toEqual(['idle']);
  });

  it('AC-22 "Ignorar" takes the item out of this analysis', () => {
    const visible = visibleCandidates(report.candidates, new Set(['idle']));
    expect(visible.map((c) => c.id)).not.toContain('idle');
    expect(selectionTotals(visible, new Set(['idle'])).count).toBe(0);
  });
});

describe('review filters', () => {
  it('AC-20 groups by category, biggest first, in the order regenerable, uncertain, protected', () => {
    const groups = groupByCategory(report.candidates);
    expect(groups.map((g) => g.category)).toEqual(['regenerable', 'uncertain', 'protected']);
    expect(groups[0].items.map((c) => c.id)).toEqual(['play', 'idle']);
    expect(groups[2].items.map((c) => c.id)).toEqual(['release', 'site']);
    expect(groups[1].totalBytes).toBe(7 * GB);
  });

  it('AC-20 filters by "Regenerável", "Incerto" and "Protegido" and counts each one', () => {
    expect(categoryCounts(report.candidates)).toEqual({ all: 6, regenerable: 2, uncertain: 2, protected: 2 });
    const onlyProtected = filterCandidates(report, report.candidates, { ...EMPTY_FILTER, category: 'protected' });
    expect(onlyProtected.map((c) => c.id)).toEqual(['release', 'site']);
  });

  it('AC-20 searches by path or rule', () => {
    const byPath = filterCandidates(report, report.candidates, { ...EMPTY_FILTER, query: 'AIOSON-PLAY' });
    expect(byPath.map((c) => c.id).sort()).toEqual(['play', 'release']);
    const byRule = filterCandidates(report, report.candidates, { ...EMPTY_FILTER, query: 'codex-sess' });
    expect(byRule.map((c) => c.id)).toEqual(['codex']);
    expect(filterCandidates(report, report.candidates, { ...EMPTY_FILTER, query: 'nada-disso' })).toEqual([]);
  });

  it('AC-07 a source from the Painel filters the review by that source', () => {
    const sessions = filterCandidates(report, report.candidates, { ...EMPTY_FILTER, source: 'ai-sessions' });
    expect(sessions.map((c) => c.id)).toEqual(['codex', 'claude']);
  });

  it('shows aggregated items with their cut in parentheses', () => {
    expect(candidateTitle(codexSessions)).toBe('C:\\Users\\dev\\.codex\\sessions (mais de 30 dias)');
    expect(candidateTitle(candidate('stray', { path: 'C:\\dev\\x\\C\uF03A' }))).toBe('C:\\dev\\x\\C:');
  });
});

describe('Painel sources', () => {
  it('AC-06 lists the biggest sources of C:, the Docker disk first when it is the biggest', () => {
    const sources = topSources(report);
    expect(sources.map((s) => s.key)).toEqual(['docker', 'cargo-target', 'ai-sessions', 'release-artifacts', 'node-modules', 'build-outputs']);
    expect(sources[0]).toMatchObject({ label: 'Disco do Docker', href: '/docker' });
    expect(sources.find((s) => s.key === 'ai-sessions')?.bytes).toBe(7 * GB);
    expect(sources.find((s) => s.key === 'release-artifacts')?.isProtected).toBe(true);
    expect(sources.find((s) => s.key === 'cargo-target')?.href).toBeNull();
  });

  it('AC-06 leaves out a Docker disk that is not on C:', () => {
    const moved = { ...report, dockerDisk: { path: 'D:\\WSL\\docker_data.vhdx', sizeBytes: 118 * GB } };
    expect(topSources(moved).map((s) => s.key)).not.toContain('docker');
  });
});

describe('AI review texts', () => {
  const review = (suggested: AiReview['suggested'], applied: AiReview['applied']): AiReview => ({
    provider: 'claude',
    risk: 'low',
    explanation: 'x',
    regenerable: true,
    regenCost: 'y',
    suggested,
    applied,
  });
  const state = (overrides: Partial<AiReviewState>): AiReviewState => ({
    status: 'off',
    provider: null,
    reason: null,
    durationMs: null,
    sentCount: 0,
    reviewedCount: 0,
    notSentCount: 0,
    ...overrides,
  });

  it('AC-18 a promotion to delete that the rule ignored is explained in the detail', () => {
    const sessions = candidate('s', { category: 'uncertain', ruleCategory: 'uncertain', review: review('delete', 'quarantine') });
    expect(recommendationText(sessions)).toBe('quarentena, reversível');
    expect(aiDecisionNote(sessions)).toBe('A IA sugeriu apagar de vez; a regra mantém a quarentena. A IA só pode rebaixar um item.');
  });

  it("AC-53 'manter' reads as 'manter, projeto ativo' on an active project and as a demotion note", () => {
    const active = candidate('a', { isActive: true, review: review('keep', 'keep') });
    expect(recommendationText(active)).toBe('manter, projeto ativo');
    expect(recommendationText({ ...active, isActive: false })).toBe('manter por agora');
    expect(aiDecisionNote(active)).toBe('A IA recomenda manter: o item saiu da pré-seleção e continua marcável.');
    const store = candidate('p', { via: 'pnpm store prune', review: review('quarantine', 'keep') });
    expect(aiDecisionNote(store)).toContain('só sai pelo comando oficial ou com permissão de administrador');
    expect(aiDecisionNote(candidate('d', { review: review('delete', 'delete') }))).toBeNull();
    expect(aiDecisionNote(candidate('n', {}))).toBeNull();
  });

  it('AC-MS-11 AC-MS-12 AC-MS-14 shows the actual responder and the reason for switching', () => {
    const reason = 'O Codex não está instalado.';
    const result = state({ status: 'done', provider: 'claude', reason, durationMs: 2100 });
    expect(aiMetaText(result)).toContain('Claude Code');
    expect(aiMetaText(result)).toContain('reserva');
    expect(aiMetaText(result)).toContain(reason);
    expect(aiMetaText(state({ status: 'done', provider: null }))).not.toContain('Claude Code');
    expect(aiSummaryText(state({ status: 'done', provider: null }))).not.toContain('Claude Code');
  });

  it('AC-17 the status line follows the review state', () => {
    expect(aiMetaText(state({ status: 'pending', provider: 'claude' }))).toBe('IA analisando');
    expect(aiMetaText(state({ status: 'done', provider: 'codex', durationMs: 41_400 }))).toBe('IA: Codex em 41 s');
    expect(aiMetaText(state({ status: 'unavailable' }))).toBe('IA indisponível · só regras');
    expect(aiMetaText(state({ status: 'off' }))).toBe('IA desligada · só regras');
    expect(aiSummaryText(state({ status: 'pending', provider: 'claude' }))).toBe('Claude Code analisando os metadados…');
    expect(aiSummaryText(state({ status: 'done', provider: 'claude', durationMs: 34_000 }))).toBe('Claude Code · 34 s');
  });

  describe('in English', () => {
    afterEach(() => applyLanguage('pt-BR'));

    it('AC-app-i18n-06 recommendation, decision note and status line follow English', () => {
      applyLanguage('en');
      const sessions = candidate('s', { category: 'uncertain', ruleCategory: 'uncertain', review: review('delete', 'quarantine') });
      expect(recommendationText(sessions)).toBe('quarantine, reversible');
      expect(aiDecisionNote(sessions)).toBe('The AI suggested deleting for good; the rule keeps the quarantine. The AI can only downgrade an item.');
      const active = candidate('a', { isActive: true, review: review('keep', 'keep') });
      expect(recommendationText(active)).toBe('keep, active project');
      expect(recommendationText({ ...active, isActive: false })).toBe('keep for now');
      expect(aiMetaText(state({ status: 'pending', provider: 'claude' }))).toBe('AI analyzing');
      expect(aiMetaText(state({ status: 'unavailable' }))).toBe('AI unavailable · rules only');
      expect(aiMetaText(state({ status: 'off' }))).toBe('AI off · rules only');
      expect(aiSummaryText(state({ status: 'unavailable' }))).toBe('unavailable · rules only');
      expect(CATEGORY_VIEW.uncertain).toMatchObject({ title: 'Uncertain', destination: 'quarantine on D:' });
      expect(filterLabels().map(([, label]) => label)).toEqual(['All', 'Regenerable', 'Uncertain', 'Protected']);
      expect(RISK_VIEW.medium.label).toBe('medium');
      expect(PROVIDER_NAME.none).toBe('No AI');
    });

    it('AC-app-i18n-15 tool names and durations stay the same in English', () => {
      applyLanguage('en');
      expect(aiMetaText(state({ status: 'done', provider: 'codex', durationMs: 41_400 }))).toBe('AI: Codex in 41 s');
      expect(aiSummaryText(state({ status: 'pending', provider: 'claude' }))).toBe('Claude Code analyzing the metadata…');
      expect(aiSummaryText(state({ status: 'done', provider: 'claude', durationMs: 34_000 }))).toBe('Claude Code · 34 s');
      expect(PROVIDER_NAME.claude).toBe('Claude Code');
      // A fonte do Docker é rótulo do app; os rótulos das regras chegam do backend como vieram.
      const sources = topSources(report);
      expect(sources[0]).toMatchObject({ label: 'Docker disk', href: '/docker' });
      expect(sources.find((s) => s.key === 'node-modules')?.label).toBe('node_modules');
    });
  });
});
