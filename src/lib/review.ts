// Regras da Revisão (CAP-review): filtros, grupos por categoria, pré-seleção, totais do lote,
// textos da revisão por IA e "Maiores fontes no C:" do Painel. Funções puras, testadas em `review.test.ts`.
import type { AiProvider, AiReviewState, Candidate, Risk, RuleInfo, ScanReport } from './api';
import { displayPath } from './format';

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

export const CATEGORY_VIEW: Record<ListCategory, { title: string; destination: string; chip: string }> = {
  regenerable: { title: 'Regenerável', destination: 'apagar de vez', chip: 'zinco' },
  uncertain: { title: 'Incerto', destination: 'quarentena no D:', chip: 'warn' },
  protected: { title: 'Protegido', destination: 'nunca sai', chip: '' },
};

export const FILTER_LABELS: Array<[CategoryFilter, string]> = [
  ['all', 'Tudo'],
  ['regenerable', 'Regenerável'],
  ['uncertain', 'Incerto'],
  ['protected', 'Protegido'],
];

export function findRule(report: ScanReport, ruleId: string): RuleInfo | undefined {
  return report.rules.find((rule) => rule.id === ruleId);
}

/** Só o que não está protegido pode ser marcado (AC-10). */
export function isSelectable(candidate: Candidate): boolean {
  return candidate.category === 'regenerable' || candidate.category === 'uncertain';
}

/** Pré-seleção (AC-21): só o regenerável de projeto inativo, nunca protegido. */
export function recommendedIds(candidates: Candidate[]): Set<string> {
  return new Set(candidates.filter((c) => c.isRecommended && isSelectable(c)).map((c) => c.id));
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
  for (const c of visible) {
    if (!selected.has(c.id) || !isSelectable(c)) continue;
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
    list.push({ key: 'docker', label: 'Disco do Docker', bytes: disk.sizeBytes, isProtected: false, href: '/docker' });
  }
  return list
    .filter((row) => row.bytes > 0)
    .sort((a, b) => b.bytes - a.bytes)
    .slice(0, limit);
}

export const PROVIDER_NAME: Record<AiProvider, string> = { claude: 'Claude Code', codex: 'Codex', none: 'Sem IA' };

/** Rótulo e classe (`.risk.baixo|medio|alto`) do risco dado pela IA. */
export const RISK_VIEW: Record<Risk, { label: string; tone: string }> = {
  low: { label: 'baixo', tone: 'baixo' },
  medium: { label: 'médio', tone: 'medio' },
  high: { label: 'alto', tone: 'alto' },
};

/** "IA: pode apagar", "quarentena, reversível" ou "manter…" (AC-53). */
export function recommendationText(candidate: Candidate): string {
  switch (candidate.review?.applied) {
    case 'keep':
      return candidate.isActive ? 'manter, projeto ativo' : 'manter por agora';
    case 'delete':
      return 'pode apagar';
    case 'quarantine':
      return 'quarentena, reversível';
    default:
      return '';
  }
}

/** O que a regra fez com a recomendação da IA (AC-18, AC-53), para o detalhe do item. */
export function aiDecisionNote(candidate: Candidate): string | null {
  const review = candidate.review;
  if (!review) return null;
  if (review.suggested === 'delete' && review.applied !== 'delete') {
    return 'A IA sugeriu apagar de vez; a regra mantém a quarentena. A IA só pode rebaixar um item.';
  }
  if (review.suggested === 'quarantine' && review.applied === 'keep') {
    return 'A IA sugeriu a quarentena, mas este item só sai pelo comando oficial ou com permissão de administrador: fica como manter.';
  }
  if (review.applied === 'quarantine' && candidate.ruleCategory === 'regenerable') {
    return 'A IA rebaixou este item de apagar de vez para a quarentena.';
  }
  if (review.applied === 'keep') {
    return 'A IA recomenda manter: o item saiu da pré-seleção e continua marcável.';
  }
  return null;
}

function seconds(ms: number | null): string {
  return `${Math.max(1, Math.round((ms ?? 0) / 1000))} s`;
}

/** Linha da revisão por IA no topo da Revisão (AC-17). */
export function aiMetaText(ai: AiReviewState): string {
  switch (ai.status) {
    case 'pending':
      return 'IA analisando';
    case 'done':
      return `IA: ${PROVIDER_NAME[ai.provider ?? 'claude']} em ${seconds(ai.durationMs)}`;
    case 'unavailable':
      return 'IA indisponível · só regras';
    default:
      return 'IA desligada · só regras';
  }
}

/** "revisão por IA" no widget do Painel. */
export function aiSummaryText(ai: AiReviewState): string {
  switch (ai.status) {
    case 'pending':
      return `${PROVIDER_NAME[ai.provider ?? 'claude']} analisando os metadados…`;
    case 'done':
      return `${PROVIDER_NAME[ai.provider ?? 'claude']} · ${seconds(ai.durationMs)}`;
    case 'unavailable':
      return 'indisponível · só regras';
    default:
      return 'desligada · só regras';
  }
}
