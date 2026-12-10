// Textos da escada de alívio e dos modais de pausar e encerrar (AC-PG-11 a AC-PG-16, AC-PG-20 a
// AC-PG-25, AC-PG-28, AC-PG-32): o estado de cada degrau, as ações dele, o aviso à sessão e o que
// cada modal diz antes de agir (RULE-15).
import { formatClock } from './format';
import { t } from './i18n.svelte';
import {
  cliLabel,
  formatGb,
  formatPct,
  isPressured,
  noticeFor,
  noticeStateText,
  outsideLabel,
  secondsLeft,
  targetName,
  type EmergencyKill,
  type EmergencyTarget,
  type PauseProposal,
  type PressureView,
  type ResumeCause,
  type StaleCandidate,
  type TreeRef,
  type WorkTree,
} from './pressure';

export type StepStatus = 'idle' | 'waiting' | 'active' | 'armed' | 'done' | 'firing';

/**
 * Ação de um degrau: `release` é "Desfazer"; `brake` é "Frear de novo"; `ask-pause` e
 * `ask-kill-stale` abrem o modal; `resume` é "Retomar agora"; `cancel-emergency` e `kill-now` são
 * "Cancelar" e "Encerrar agora" na contagem; `uncap` é o "Desfazer" do teto de CPU.
 */
export type StepAction =
  | { kind: 'release' | 'brake' | 'resume' | 'uncap'; label: string; treeId: string }
  | { kind: 'cancel-emergency' | 'kill-now'; label: string }
  | { kind: 'ask-pause'; label: string; proposal: PauseProposal }
  | { kind: 'ask-kill-stale'; label: string; candidates: StaleCandidate[] };

/** O aviso à sessão de origem sob o degrau: para quem, o estado e o texto entregue (AC-PG-28). */
export interface SessionNote {
  meta: string;
  text: string;
}

export interface LadderStep {
  n: 1 | 2 | 3 | 4;
  title: string;
  what: string;
  status: StepStatus;
  chip: { text: string; tone: string } | null;
  state: string;
  action: StepAction | null;
  /** A segunda ação do degrau ("Encerrar agora" ao lado de "Cancelar"). */
  secondary?: StepAction | null;
  note?: SessionNote | null;
}

type StepState = Pick<LadderStep, 'status' | 'chip' | 'state' | 'action' | 'secondary' | 'note'>;

const idle = (state: string): StepState => ({ status: 'idle', chip: null, state, action: null });

/** Joins names with the language's "e"/"and". */
function joinAnd(items: string[]): string {
  return items.join(t('ladder.join_and'));
}

/** O aviso à sessão de uma árvore, se houver: "aviso para Claude Code · aguardando o próximo comando da sessão". */
export function sessionNote(view: PressureView, treeId: string): SessionNote | null {
  const notice = noticeFor(view, treeId);
  if (!notice) return null;
  return { meta: t('ladder.session_note', { cli: cliLabel(notice.cli), state: noticeStateText(notice) }), text: notice.text };
}

/** `mm:ss` até o teto da pausa. */
export function formatCountdown(ms: number): string {
  const secs = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;
}

/** "cargo build · aioson-play". */
export function treeName(tree: TreeRef): string {
  return `${tree.label} · ${tree.project}`;
}

/** O degrau 1: aplicado, desfeito pelo dono, recusado pelo Windows ou parado (AC-PG-11, AC-PG-12, AC-PG-19). */
function brakeStep(view: PressureView): StepState {
  const step = view.ladder.brake;
  const tree = step.tree;
  if (step.status === 'applied' && tree) {
    const name = treeName(tree);
    const state =
      step.atMs !== null
        ? t('ladder.brake.applied_since', { name, clock: formatClock(step.atMs) })
        : t('ladder.brake.applied', { name });
    const by =
      step.decidedBy === 'owner'
        ? t('ladder.brake.by_owner')
        : step.decidedBy === 'ai'
          ? t('ladder.brake.by_ai')
          : t('ladder.brake.by_rule');
    return {
      status: 'done',
      chip: { text: t('ladder.chip.applied'), tone: 'ok' },
      state: `${state} ${by}`,
      action: { kind: 'release', label: t('ladder.action.undo'), treeId: tree.id },
    };
  }
  if (step.status === 'undone' && tree) {
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.undone'), tone: 'warn' },
      state:
        step.atMs !== null
          ? t('ladder.brake.undone_at', { label: tree.label, clock: formatClock(step.atMs) })
          : t('ladder.brake.undone', { label: tree.label }),
      action: { kind: 'brake', label: t('ladder.action.brake_again'), treeId: tree.id },
    };
  }
  if (step.status === 'refused' && tree) {
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.refused'), tone: 'crit' },
      state: t('ladder.brake.refused', { name: treeName(tree), reason: step.reason ?? t('ladder.brake.windows_refused') }),
      action: null,
    };
  }
  return idle(view.ladder.preventiveOn ? t('ladder.brake.idle_preventive') : t('ladder.brake.idle'));
}

const RESUME_CAUSE: Record<ResumeCause, (view: PressureView) => string> = {
  otherFinished: () => t('ladder.resume_cause.other_finished'),
  memoryCalm: (view) => t('ladder.resume_cause.memory_calm', { pct: formatPct(view.thresholds.attentionPct) }),
  owner: () => t('ladder.resume_cause.owner'),
  ceiling: () => t('ladder.resume_cause.ceiling'),
};

/** O degrau 2: pausado (com a contagem até o teto), proposta pedindo o dono, retomado ou parado (AC-PG-13). */
function pauseStep(view: PressureView, nowMs: number): StepState {
  const pause = view.ladder.pause;
  const heavy = view.trees.filter((tree) => tree.kind === 'work' && tree.isHeavy);
  if (pause.paused) {
    const p = pause.paused;
    const until = [
      t('ladder.pause.resumes_in', { countdown: formatCountdown(p.untilMs - nowMs) }),
      p.other ? t('ladder.pause.when_other', { label: p.other.label }) : null,
      p.resumeOnMemory ? t('ladder.pause.when_memory', { pct: formatPct(view.thresholds.attentionPct) }) : null,
    ]
      .filter(Boolean)
      .join(t('ladder.join_or_comma'));
    return {
      status: 'active',
      chip: { text: t('ladder.chip.paused'), tone: 'zinco' },
      state: t('ladder.pause.paused', { name: treeName(p.tree), clock: formatClock(p.atMs), until }),
      action: { kind: 'resume', label: t('ladder.action.resume_now'), treeId: p.tree.id },
      note: sessionNote(view, p.tree.id),
    };
  }
  if (pause.proposal) {
    const list = joinAnd(heavy.map((tree) => `${tree.label} (${tree.project})`));
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.needs_you'), tone: 'warn' },
      state: t('ladder.pause.proposal', { count: heavy.length, list }),
      action: { kind: 'ask-pause', label: t('ladder.action.pause_tree', { label: pause.proposal.tree.label }), proposal: pause.proposal },
    };
  }
  if (pause.resumed) {
    const r = pause.resumed;
    return idle(
      t('ladder.pause.resumed', { name: treeName(r.tree), clock: formatClock(r.atMs), cause: RESUME_CAUSE[r.cause](view) }),
    );
  }
  if (heavy.length >= 2) {
    return idle(
      isPressured(view)
        ? t('ladder.pause.heavy_pressured', { count: heavy.length })
        : t('ladder.pause.heavy_calm', { count: heavy.length }),
    );
  }
  return idle(heavy.length === 1 ? t('ladder.pause.one_heavy') : t('ladder.pause.no_heavy'));
}

function killLabel(candidates: StaleCandidate[]): string {
  return candidates.length === 1
    ? t('ladder.action.kill_tree', { label: candidates[0].tree.label })
    : t('ladder.action.kill_n', { count: candidates.length });
}

/** O degrau 3: feito no episódio, candidatos sob pressão pedindo o dono, guardados ou nenhum (AC-PG-14). */
function staleStep(view: PressureView): StepState {
  const { candidates, done } = view.ladder.stale;
  if (done) {
    const names = joinAnd(done.trees.map(treeName));
    const count = t('ladder.killed_count', { count: done.trees.length });
    const noted = done.trees.map((tree) => sessionNote(view, tree.id)).find(Boolean) ?? null;
    return {
      status: 'done',
      chip: { text: t('ladder.chip.done'), tone: 'ok' },
      state: t('ladder.stale.done', { count, clock: formatClock(done.atMs), names, gb: formatGb(done.freedBytes) }),
      action: null,
      note: noted,
    };
  }
  const bytes = candidates.reduce((sum, c) => sum + c.memoryBytes, 0);
  if (candidates.length > 0 && isPressured(view)) {
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.needs_you'), tone: 'warn' },
      state: t('ladder.stale.candidates', { names: joinAnd(candidates.map((c) => treeName(c.tree))), gb: formatGb(bytes) }),
      action: { kind: 'ask-kill-stale', label: killLabel(candidates), candidates },
    };
  }
  if (candidates.length > 0) {
    return idle(t('ladder.stale.kept', { count: candidates.length, gb: formatGb(bytes) }));
  }
  return idle(t('ladder.stale.none'));
}

/** Por que esse é o alvo: o que mais cresce, o maior ou o processo em laço sob o teto. */
function targetWhy(target: EmergencyTarget): string {
  if (target.process) return t('ladder.target_why.process');
  if (target.growthMbPerMin > 1) return t('ladder.target_why.growth', { growth: Math.round(target.growthMbPerMin) });
  return t('ladder.target_why.largest', { gb: formatGb(target.memoryBytes) });
}

/** Step 4 after an emergency kill: the target, memory returned, memory before/after and the episode limit. */
function killedState(view: PressureView, k: EmergencyKill): StepState {
  const memory =
    k.memoryBeforePct !== null && k.memoryAfterPct !== null
      ? ` ${t('ladder.emergency.memory_change', { before: formatPct(k.memoryBeforePct), after: formatPct(k.memoryAfterPct) })}`
      : '';
  const freed = k.target.memoryBytes > 0 ? ` ${t('ladder.emergency.freed', { gb: formatGb(k.target.memoryBytes) })}` : '';
  const limit = view.emergency.limitReached ? ` ${t('ladder.emergency.limit')}` : '';
  const killed = t('ladder.emergency.killed', { name: targetName(k.target), project: k.target.tree.project, clock: formatClock(k.atMs) });
  return {
    status: 'done',
    chip: { text: t('ladder.chip.done'), tone: 'ok' },
    state: `${killed}${freed}${memory}${limit}`,
    action: null,
    note: sessionNote(view, k.target.tree.id),
  };
}

/**
 * O degrau 4 (AC-PG-20 a AC-PG-25): a contagem com "Cancelar" e "Encerrar agora", o encerramento
 * com a memória antes e depois e o aviso à sessão, a recusa, "nada que o app possa encerrar", o
 * teto de CPU com "Desfazer", "cancelada por você" e armada.
 */
function emergencyStep(view: PressureView, nowMs: number): StepState {
  const e = view.emergency;
  const limits = view.thresholds;
  if (e.countdown) {
    const c = e.countdown;
    return {
      status: 'firing',
      chip: { text: t('ladder.chip.firing'), tone: 'crit' },
      state: t('ladder.emergency.countdown', {
        name: targetName(c.target),
        project: c.target.tree.project,
        seconds: secondsLeft(c, nowMs),
        why: targetWhy(c.target),
      }),
      action: { kind: 'cancel-emergency', label: t('ladder.action.cancel') },
      secondary: { kind: 'kill-now', label: t('ladder.action.kill_now') },
    };
  }
  if (e.refused && e.kind) {
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.refused'), tone: 'crit' },
      state: t('ladder.emergency.refused', { name: treeName(e.refused.target), reason: e.refused.reason }),
      action: null,
    };
  }
  if (e.lastKill) return killedState(view, e.lastKill);
  if (e.nothingToKill) {
    const outside = e.outsideTop
      ? ` ${t('ladder.emergency.outside_top', { label: outsideLabel(e.outsideTop), gb: formatGb(e.outsideTop.memoryBytes) })}`
      : '';
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.nothing_to_kill'), tone: 'warn' },
      state: `${t('ladder.emergency.nothing_to_kill')}${outside}`,
      action: null,
    };
  }
  if (e.cap) {
    return {
      status: 'active',
      chip: { text: t('ladder.chip.cpu_cap'), tone: 'zinco' },
      state: t('ladder.emergency.cap', { name: treeName(e.cap.tree), clock: formatClock(e.cap.atMs) }),
      action: { kind: 'uncap', label: t('ladder.action.undo'), treeId: e.cap.tree.id },
    };
  }
  if (e.cancelled && nowMs < e.cancelled.rearmAtMs) {
    return {
      status: 'waiting',
      chip: { text: t('ladder.chip.cancelled'), tone: 'warn' },
      state: t('ladder.emergency.cancelled', { clock: formatClock(e.cancelled.atMs), rearm: formatClock(e.cancelled.rearmAtMs) }),
      action: null,
    };
  }
  if (isPressured(view)) {
    const culprit = e.culprit;
    const target = culprit ? `${targetName(culprit)} · ${culprit.tree.project}` : t('ladder.emergency.no_target');
    const skipped = e.skipped ? ` ${t('ladder.emergency.skipped', { clock: formatClock(e.skipped.atMs), reason: e.skipped.reason })}` : '';
    return {
      status: 'armed',
      chip: { text: t('ladder.chip.armed'), tone: 'crit' },
      state: `${t('ladder.emergency.armed', { pct: formatPct(limits.emergencyPct), target })}${skipped}`,
      action: null,
    };
  }
  return idle(t('ladder.emergency.disarmed', { pct: formatPct(limits.criticalPct) }));
}

/**
 * A escada: o que cada degrau faz e o que vê agora. Sem leitura de memória ou de processos, a
 * escada fica parada e diz por quê (AC-PG-33), mas uma pausa aplicada continua com o "Retomar agora".
 */
export function ladderSteps(view: PressureView, nowMs: number = view.readAtMs): LadderStep[] {
  const stopped = view.sampleError !== null || view.processesError !== null;
  const stoppedText = view.sampleError ? t('ladder.stopped.no_sample') : t('ladder.stopped.no_processes');
  const stoppedState = idle(stoppedText);
  const pause = pauseStep(view, nowMs);
  const maxMins = view.ladder.pause.maxMins;
  return [
    {
      n: 1,
      title: t('ladder.step1.title'),
      what: t('ladder.step1.what'),
      ...(stopped && view.ladder.brake.status === 'idle' ? stoppedState : brakeStep(view)),
    },
    {
      n: 2,
      title: t('ladder.step2.title'),
      what: t('ladder.step2.what', { max: maxMins }),
      ...(stopped && pause.status !== 'active' ? stoppedState : pause),
    },
    {
      n: 3,
      title: t('ladder.step3.title'),
      what: t('ladder.step3.what'),
      ...(stopped ? stoppedState : staleStep(view)),
    },
    {
      n: 4,
      title: t('ladder.step4.title'),
      what: view.awayMode ? t('ladder.step4.what_away') : t('ladder.step4.what_present'),
      ...(view.sampleError ? idle(t('ladder.emergency.disarmed_no_sample')) : emergencyStep(view, nowMs)),
    },
  ];
}

// ---------- modais (RULE-15) ----------

/** O que o modal de "Pausar" precisa: o alvo, o outro trabalho e se a memória retoma. */
export interface PauseRequest {
  tree: TreeRef;
  other: TreeRef | null;
  growthMbPerMin: number;
  resumeOnMemory: boolean;
}

/** "Pausar…" do detalhe: o outro é o trabalho pesado mais antigo, como no degrau 2. */
export function pauseRequestFor(tree: WorkTree, view: PressureView): PauseRequest {
  const others = view.trees
    .filter((t) => t.kind === 'work' && t.isHeavy && t.id !== tree.id)
    .sort((a, b) => a.rootStartedAtS - b.rootStartedAtS);
  const other = others[0];
  return {
    tree: { id: tree.id, label: tree.label, project: tree.project },
    other: other ? { id: other.id, label: other.label, project: other.project } : null,
    growthMbPerMin: tree.growthMbPerMin,
    resumeOnMemory: view.memoryState !== null && view.memoryState !== 'normal',
  };
}

export interface ModalText {
  title: string;
  consequence: string;
  confirmLabel: string;
  rows: Array<{ label: string; value: string; tone?: 'kill' | 'quar' }>;
  list: string[];
}

/** "Pausar {comando} em {projeto}?": até quando, o teto e que o agente vê o comando parado (AC-PG-13). */
export function pauseModalText(request: PauseRequest, view: PressureView): ModalText {
  const until = [
    request.other
      ? t('ladder.pause_modal.until_other', { label: request.other.label, project: request.other.project })
      : t('ladder.pause_modal.until_you'),
    request.resumeOnMemory ? t('ladder.pause_modal.until_memory', { pct: formatPct(view.thresholds.attentionPct) }) : null,
  ]
    .filter(Boolean)
    .join(t('ladder.join_or'));
  const growth = Math.round(request.growthMbPerMin);
  return {
    title: t('ladder.pause_modal.title', { label: request.tree.label, project: request.tree.project }),
    consequence: t('ladder.pause_modal.consequence', { until, max: view.ladder.pause.maxMins }),
    confirmLabel: t('ladder.action.pause'),
    rows: [
      { label: t('ladder.pause_modal.memory_now'), value: view.sample ? `${formatPct(view.sample.memoryPct)}%` : '—' },
      {
        label: t('ladder.pause_modal.frees_now'),
        value: growth > 0 ? t('ladder.pause_modal.frees_growth', { growth }) : t('ladder.pause_modal.frees_cpu'),
        tone: 'quar',
      },
    ],
    list: [],
  };
}

/** "Encerrar os N…" do degrau 3: a lista com os motivos e a memória devolvida (AC-PG-14). */
export function killStaleModalText(candidates: StaleCandidate[]): ModalText {
  const bytes = candidates.reduce((sum, c) => sum + c.memoryBytes, 0);
  const n = candidates.length;
  return {
    title: t('ladder.kill_stale_modal.title', { count: n }),
    consequence: t('ladder.kill_stale_modal.consequence', { count: n, gb: formatGb(bytes) }),
    confirmLabel: n === 1 ? t('ladder.action.kill') : t('ladder.action.kill_n_confirm', { count: n }),
    rows: [],
    list: candidates.map((c) => `${treeName(c.tree)} · ${formatGb(c.memoryBytes)} · ${c.mark.reason}`),
  };
}

/** "Encerrar {comando} em {projeto}?" do detalhe: em trabalho de agente, o passo falha (AC-PG-16). */
export function killTreeModalText(tree: WorkTree): ModalText {
  const isAgentWork = tree.originKind === 'agent';
  const consequence = tree.stale
    ? t('ladder.kill_modal.stale', { reason: `${tree.stale.reason.charAt(0).toUpperCase()}${tree.stale.reason.slice(1)}` })
    : isAgentWork
      ? t('ladder.kill_modal.agent', { origin: tree.origin ?? '' })
      : t('ladder.kill_modal.active');
  return {
    title: t('ladder.kill_modal.title', { label: tree.label, project: tree.project }),
    consequence,
    confirmLabel: t('ladder.action.kill'),
    rows: [
      {
        label: t('ladder.kill_modal.returns'),
        value: t('ladder.kill_modal.returns_value', { gb: formatGb(tree.memoryBytes), count: tree.processCount }),
        tone: 'kill',
      },
    ],
    list: [],
  };
}
