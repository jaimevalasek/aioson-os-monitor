// Textos da IA conselheira na escada (AC-PG-40 a AC-PG-43): a linha de estado ("só regras" com o
// motivo, analisando ou o que respondeu), cada ação com a marca "sugerido pela IA", a proposta
// com botão que abre o mesmo modal do degrau, o descarte com o motivo e o guia de configuração,
// que só mostra o passo a passo e não aplica nada.
import { formatClock } from './format';
import { t } from './i18n.svelte';
import { formatPct, type AdviceGuide, type AdviceItem, type AiProviderName, type PressureView, type StaleCandidate } from './pressure';
import { pauseRequestFor, treeName, type PauseRequest } from './pressure-ladder';

/** Tool names stay as they are; only "sem IA" follows the language. */
export const PROVIDER_NAME: Record<AiProviderName, string> = {
  claude: 'Claude Code',
  codex: 'Codex',
  get none() {
    return t('advisor.provider_none');
  },
};

/** A linha da IA conselheira sob os degraus. */
export interface AdvisorLine {
  label: string;
  text: string;
  isRulesOnly: boolean;
}

/** Desligada, sem provedor, com erro, fora do tempo ou cancelada pela emergência: só regras. */
export function isRulesOnly(view: PressureView): boolean {
  return ['off', 'unavailable', 'cancelled'].includes(view.advisor.status);
}

export function advisorLine(view: PressureView): AdvisorLine {
  const a = view.advisor;
  const provider = a.provider ? PROVIDER_NAME[a.provider] : t('advisor.the_ai');
  const at = a.atMs !== null ? ` · ${formatClock(a.atMs)}` : '';
  if (isRulesOnly(view)) {
    return { label: t('advisor.rules_only'), text: a.reason ?? t('advisor.rules_only_text'), isRulesOnly: true };
  }
  if (a.status === 'running') {
    return { label: `${t('advisor.running')}${at}`, text: t('advisor.running_text', { provider }), isRulesOnly: false };
  }
  if (a.status === 'done') {
    const summary = a.summary ?? (a.items.length + a.guides.length === 0 ? t('advisor.no_action') : '');
    const text = a.reason
      ? [t('advisor.backup', { reason: a.reason }), summary].filter(Boolean).join(' ')
      : summary;
    return { label: `${t('advisor.title')} · ${provider}${at}`, text, isRulesOnly: false };
  }
  return {
    label: t('advisor.title'),
    text: t('advisor.idle_text', { pct: formatPct(view.thresholds.emergencyPct) }),
    isRulesOnly: false,
  };
}

/** O que a ação faz, nomeando a árvore: "Freio em cargo build · aioson-play". */
function actionText(item: AdviceItem): string {
  const name = item.tree.project ? treeName(item.tree) : item.tree.label;
  switch (item.action) {
    case 'brake':
      return t('advisor.action.brake', { name });
    case 'pause':
      return t('advisor.action.pause', { name });
    case 'killStale':
      return t('advisor.action.kill', { name });
    default:
      return t('advisor.action.other', { name });
  }
}

export interface AdviceRow {
  chip: { text: string; tone: string };
  text: string;
  /** "Pausar playwright test…" ou "Encerrar npm run dev…" na proposta. */
  buttonLabel: string | null;
}

export function adviceRow(item: AdviceItem): AdviceRow {
  const what = actionText(item);
  if (item.outcome === 'executed') {
    return { chip: { text: t('advisor.chip.executed'), tone: 'ok' }, text: `${what}. ${item.explanation}`, buttonLabel: null };
  }
  if (item.outcome === 'proposed') {
    const button = item.action === 'pause' ? 'advisor.button.pause' : 'advisor.button.kill';
    return {
      chip: { text: t('advisor.chip.proposed'), tone: 'warn' },
      text: `${what}? ${item.explanation}`,
      buttonLabel: t(button, { label: item.tree.label }),
    };
  }
  return { chip: { text: t('advisor.chip.discarded'), tone: '' }, text: `${what}: ${item.reason ?? t('advisor.not_validated')}.`, buttonLabel: null };
}

/** A proposta de pausa abre o mesmo modal do degrau 2, com a árvore da leitura de agora. */
export function advicePauseRequest(item: AdviceItem, view: PressureView): PauseRequest | null {
  const tree = view.trees.find((t) => t.id === item.tree.id);
  return tree ? pauseRequestFor(tree, view) : null;
}

/** A proposta de encerrar abre o modal do degrau 3 com o motivo do órfão, esquecido ou duplicado. */
export function adviceKillCandidates(item: AdviceItem, view: PressureView): StaleCandidate[] | null {
  const listed = view.ladder.stale.candidates.find((c) => c.tree.id === item.tree.id);
  if (listed) return [listed];
  const tree = view.trees.find((t) => t.id === item.tree.id);
  if (!tree?.stale) return null;
  return [{ tree: item.tree, mark: tree.stale, memoryBytes: tree.memoryBytes, processCount: tree.processCount }];
}

export interface GuideModalText {
  title: string;
  consequence: string;
  steps: string[];
  gain: string;
}

/** "Rodar o Playwright com 2 workers": o passo a passo, o ganho e que o app não aplica nada (AC-PG-42). */
export function guideModalText(guide: AdviceGuide): GuideModalText {
  return {
    title: guide.title,
    consequence: t('advisor.guide.consequence'),
    steps: guide.steps,
    gain: guide.gain ? t('advisor.guide.gain', { gain: guide.gain }) : '',
  };
}
