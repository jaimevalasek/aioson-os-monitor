// Regras da Revisão (CAP-review): filtros, grupos por categoria, pré-seleção, totais do lote,
// textos da revisão por IA e "Maiores fontes no C:" do Painel. Funções puras, testadas em `review.test.ts`.
import type { AiProvider, AiReviewState, Candidate, Risk, RuleInfo, ScanReport } from './api';
import { displayPath } from './format';
import { t } from './i18n.svelte';

export type ListCategory = 'regenerable' | 'uncertain' | 'protected';
export type CategoryFilter = 'all' | ListCategory;

export interface ReviewFilter {
  category: CategoryFilter;
  query: string;
  /** Fonte escolhida em "Maiores fontes no C:" (`RuleInfo.sourceKey`). */
  source: string | null;
}

export const EMPTY_FILTER: ReviewFilter = { category: 'all', query: '', source: null };

export const CATEGORY_ORDER: ListCategory[] = ['regenerable', 'uncertain', 'protected'];

/** Título e destino de cada categoria no idioma em uso (getters: lidos num template, acompanham a troca). */
function categoryView(category: ListCategory, chip: string): { title: string; destination: string; chip: string } {
  return {
    get title() {
      return t(`review.category.${category}`);
    },
    get destination() {
      return t(`review.destination.${category}`);
    },
    chip,
  };
}

export const CATEGORY_VIEW: Record<ListCategory, { title: string; destination: string; chip: string }> = {
  regenerable: categoryView('regenerable', 'zinco'),
  uncertain: categoryView('uncertain', 'warn'),
  protected: categoryView('protected', ''),
};

/** Botões do filtro por categoria. */
export function filterLabels(): Array<[CategoryFilter, string]> {
  return [
    ['all', t('review.filter.all')],
    ['regenerable', t('review.category.regenerable')],
    ['uncertain', t('review.category.uncertain')],
    ['protected', t('review.category.protected')],
  ];
}

export function findRule(report: ScanReport, ruleId: string): RuleInfo | undefined {
  return report.rules.find((rule) => rule.id === ruleId);
}

/** Só o que não está protegido pode ser marcado (AC-10). */
export function isSelectable(candidate: Candidate): boolean {
  if (candidate.protection) return false;
  if (candidate.residue && !candidate.residue.verified) return false;
  return candidate.category === 'regenerable' || candidate.category === 'uncertain';
}

/** Pré-seleção (AC-21): só o regenerável de projeto inativo, nunca protegido. */
export function recommendedIds(candidates: Candidate[]): Set<string> {
  return new Set(candidates.filter((c) => !c.residue && c.isRecommended && isSelectable(c)).map((c) => c.id));
}

/** Tira da lista o que o usuário ignorou nesta análise. */
export function visibleCandidates(candidates: Candidate[], ignored: ReadonlySet<string>): Candidate[] {
  return candidates.filter((c) => !ignored.has(c.id));
}

/** Caminho como a tela mostra: o local e, nos itens agregados, o recorte entre parênteses. */
export function candidateTitle(candidate: Candidate): string {
  const path = displayPath(candidate.path);
  return candidate.label ? `${path} (${candidate.label})` : path;
}

function matchesQuery(candidate: Candidate, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return candidateTitle(candidate).toLowerCase().includes(needle) || candidate.rule.toLowerCase().includes(needle);
}

/** Lista do filtro atual (AC-20): fonte do Painel ou categoria, mais a busca por caminho ou regra. */
export function filterCandidates(report: ScanReport, visible: Candidate[], filter: ReviewFilter): Candidate[] {
  return visible
    .filter((c) => {
      if (filter.source) return findRule(report, c.rule)?.sourceKey === filter.source;
      return filter.category === 'all' || c.category === filter.category;
    })
    .filter((c) => matchesQuery(c, filter.query));
}

export interface CandidateGroup {
  category: ListCategory;
  items: Candidate[];
  totalBytes: number;
}

/** Grupos por categoria, na ordem regenerável, incerto, protegido; itens do maior para o menor. */
export function groupByCategory(list: Candidate[]): CandidateGroup[] {
  return CATEGORY_ORDER.map((category) => {
    const items = list.filter((c) => c.category === category).sort((a, b) => b.sizeBytes - a.sizeBytes);
    return { category, items, totalBytes: items.reduce((sum, c) => sum + c.sizeBytes, 0) };
  }).filter((group) => group.items.length > 0);
}

export function categoryCounts(visible: Candidate[]): Record<CategoryFilter, number> {
  const counts: Record<CategoryFilter, number> = { all: visible.length, regenerable: 0, uncertain: 0, protected: 0 };
  for (const c of visible) {
    if (c.category === 'regenerable' || c.category === 'uncertain' || c.category === 'protected') counts[c.category] += 1;
  }
  return counts;
}

export interface SelectionTotals {
  count: number;
  bytes: number;
  deleteCount: number;
  deleteBytes: number;
  quarantineCount: number;
  quarantineBytes: number;
}

/** "N itens · X GB" do gate, separando apagar de vez e quarentena (AC-21). */
export function selectionTotals(visible: Candidate[], selected: ReadonlySet<string>): SelectionTotals {
  const totals: SelectionTotals = { count: 0, bytes: 0, deleteCount: 0, deleteBytes: 0, quarantineCount: 0, quarantineBytes: 0 };
  // sizeBytes already excludes shared hard links and referenced store files in the scanner.
  const seen = new Set<string>();
  for (const c of visible) {
    if (!selected.has(c.id) || !isSelectable(c) || seen.has(c.id)) continue;
    seen.add(c.id);
    totals.count += 1;
    totals.bytes += c.sizeBytes;
    if (c.category === 'regenerable') {
      totals.deleteCount += 1;
      totals.deleteBytes += c.sizeBytes;
    } else {
      totals.quarantineCount += 1;
      totals.quarantineBytes += c.sizeBytes;
    }
  }
  return totals;
}

/** Mantém na seleção só o que ainda existe e pode ser marcado. */
export function pruneSelection(selected: ReadonlySet<string>, candidates: Candidate[]): Set<string> {
  const selectable = new Set(candidates.filter(isSelectable).map((c) => c.id));
  return new Set([...selected].filter((id) => selectable.has(id)));
}

export interface SourceRow {
  key: string;
  label: string;
  bytes: number;
  isProtected: boolean;
  /** A fonte do Docker leva à tela Docker; as demais, à Revisão filtrada. */
  href: string | null;
}

/** "Maiores fontes no C:" (AC-06, AC-07): soma por fonte do catálogo, mais o disco do Docker no C:. */
export function topSources(report: ScanReport, limit = 7): SourceRow[] {
  const rows = new Map<string, SourceRow & { hasSelectable: boolean }>();
  for (const c of report.candidates) {
    const rule = findRule(report, c.rule);
    if (!rule) continue;
    const row = rows.get(rule.sourceKey) ?? {
      key: rule.sourceKey,
      label: rule.sourceLabel,
      bytes: 0,
      isProtected: true,
      hasSelectable: false,
      href: null,
    };
    row.bytes += c.sizeBytes;
    row.hasSelectable ||= isSelectable(c);
    row.isProtected = !row.hasSelectable;
    rows.set(rule.sourceKey, row);
  }
  const list: SourceRow[] = [...rows.values()].map(({ hasSelectable: _unused, ...row }) => row);
  const disk = report.dockerDisk;
  if (disk && /^c:\\/i.test(disk.path)) {
    list.push({ key: 'docker', label: t('review.source.docker_disk'), bytes: disk.sizeBytes, isProtected: false, href: '/docker' });
  }
  return list
    .filter((row) => row.bytes > 0)
    .sort((a, b) => b.bytes - a.bytes)
    .slice(0, limit);
}

/** Nome do provedor; os nomes das ferramentas não se traduzem (RULE-app-i18n-04), "Sem IA" sim. */
export const PROVIDER_NAME: Record<AiProvider, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
  get none() {
    return t('settings.ai.none_title');
  },
};

function riskView(risk: Risk, tone: string): { label: string; tone: string } {
  return {
    get label() {
      return t(`review.risk.${risk}`);
    },
    tone,
  };
}

/** Rótulo e classe (`.risk.baixo|medio|alto`) do risco dado pela IA. */
export const RISK_VIEW: Record<Risk, { label: string; tone: string }> = {
  low: riskView('low', 'baixo'),
  medium: riskView('medium', 'medio'),
  high: riskView('high', 'alto'),
};

/** "IA: pode apagar", "quarentena, reversível" ou "manter…" (AC-53). */
export function recommendationText(candidate: Candidate): string {
  switch (candidate.review?.applied) {
    case 'keep':
      return t(candidate.isActive ? 'review.recommendation.keep_active' : 'review.recommendation.keep');
    case 'delete':
      return t('review.recommendation.delete');
    case 'quarantine':
      return t('review.recommendation.quarantine');
    default:
      return '';
  }
}

/** O que a regra fez com a recomendação da IA (AC-18, AC-53), para o detalhe do item. */
export function aiDecisionNote(candidate: Candidate): string | null {
  const review = candidate.review;
  if (!review) return null;
  if (review.suggested === 'delete' && review.applied !== 'delete') return t('review.ai_note.delete_refused');
  if (review.suggested === 'quarantine' && review.applied === 'keep') return t('review.ai_note.quarantine_refused');
  if (review.applied === 'quarantine' && candidate.ruleCategory === 'regenerable') return t('review.ai_note.demoted');
  if (review.applied === 'keep') return t('review.ai_note.keep');
  return null;
}

function seconds(ms: number | null): string {
  return `${Math.max(1, Math.round((ms ?? 0) / 1000))} s`;
}

/** Linha da revisão por IA no topo da Revisão (AC-17). */
export function aiMetaText(ai: AiReviewState): string {
  switch (ai.status) {
    case 'pending':
      return t('review.ai_meta.pending');
    case 'done': {
      if (!ai.provider) return t('review.ai_meta.empty');
      const provider = PROVIDER_NAME[ai.provider];
      const duration = seconds(ai.durationMs);
      return ai.reason
        ? t('review.ai_meta.backup', { provider, duration, reason: ai.reason })
        : t('review.ai_meta.done', { provider, duration });
    }
    case 'unavailable':
      return t('review.ai_meta.unavailable');
    default:
      return t('review.ai_meta.off');
  }
}

/** "revisão por IA" no widget do Painel. */
export function aiSummaryText(ai: AiReviewState): string {
  switch (ai.status) {
    case 'pending':
      return t('review.ai_summary.pending', { provider: PROVIDER_NAME[ai.provider ?? 'claude'] });
    case 'done':
      return ai.provider ? `${PROVIDER_NAME[ai.provider]} · ${seconds(ai.durationMs)}` : t('review.ai_meta.empty');
    case 'unavailable':
      return t('review.ai_summary.unavailable');
    default:
      return t('review.ai_summary.off');
  }
}
