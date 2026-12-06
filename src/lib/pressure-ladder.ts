// Textos da escada de alívio e dos modais de pausar e encerrar (AC-PG-11 a AC-PG-16, AC-PG-20 a
// AC-PG-25, AC-PG-28, AC-PG-32): o estado de cada degrau, as ações dele, o aviso à sessão e o que
// cada modal diz antes de agir (RULE-15).
import { formatClock } from './format';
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

/** O aviso à sessão de uma árvore, se houver: "aviso para Claude Code · aguardando o próximo comando da sessão". */
export function sessionNote(view: PressureView, treeId: string): SessionNote | null {
  const notice = noticeFor(view, treeId);
  if (!notice) return null;
  return { meta: `aviso para ${cliLabel(notice.cli)} · ${noticeStateText(notice)}`, text: notice.text };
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
    const since = step.atMs !== null ? ` desde ${formatClock(step.atMs)}` : '';
    const by =
      step.decidedBy === 'owner'
        ? 'Freado por você. Fica até você soltar.'
        : step.decidedBy === 'ai'
          ? 'Sugerido pela IA. Volta sozinho quando a pressão passar.'
          : 'Volta sozinho quando a pressão passar.';
    return {
      status: 'done',
      chip: { text: 'aplicado', tone: 'ok' },
      state: `Em ${treeName(tree)}${since}. ${by}`,
      action: { kind: 'release', label: 'Desfazer', treeId: tree.id },
    };
  }
  if (step.status === 'undone' && tree) {
    const at = step.atMs !== null ? ` às ${formatClock(step.atMs)}` : '';
    return {
      status: 'waiting',
      chip: { text: 'desfeito por você', tone: 'warn' },
      state: `Você tirou o freio de ${tree.label}${at}. O app não volta a frear sozinho neste episódio.`,
      action: { kind: 'brake', label: 'Frear de novo', treeId: tree.id },
    };
  }
  if (step.status === 'refused' && tree) {
    return {
      status: 'waiting',
      chip: { text: 'recusado', tone: 'crit' },
      state: `Não deu para frear ${treeName(tree)}: ${step.reason ?? 'o Windows recusou'}. A escada segue.`,
      action: null,
    };
  }
  return idle(
    view.ladder.preventiveOn
      ? 'Nada a frear agora. O freio preventivo mantém os compiladores do Play em prioridade abaixo do normal.'
      : 'Nada a frear agora.',
  );
}

const RESUME_CAUSE: Record<ResumeCause, (view: PressureView) => string> = {
  otherFinished: () => 'o outro trabalho terminou',
  memoryCalm: (view) => `a memória caiu abaixo de ${formatPct(view.thresholds.attentionPct)}%`,
  owner: () => 'você retomou',
  ceiling: () => 'chegou à pausa máxima',
};

/** O degrau 2: pausado (com a contagem até o teto), proposta pedindo o dono, retomado ou parado (AC-PG-13). */
function pauseStep(view: PressureView, nowMs: number): StepState {
  const pause = view.ladder.pause;
  const heavy = view.trees.filter((tree) => tree.kind === 'work' && tree.isHeavy);
  if (pause.paused) {
    const p = pause.paused;
    const until = [
      `Retoma em ${formatCountdown(p.untilMs - nowMs)}`,
      p.other ? `quando ${p.other.label} terminar` : null,
      p.resumeOnMemory ? `quando a memória cair abaixo de ${formatPct(view.thresholds.attentionPct)}%` : null,
    ]
      .filter(Boolean)
      .join(', ou ');
    return {
      status: 'active',
      chip: { text: 'pausado', tone: 'zinco' },
      state: `${treeName(p.tree)} pausado às ${formatClock(p.atMs)}. ${until}.`,
      action: { kind: 'resume', label: 'Retomar agora', treeId: p.tree.id },
      note: sessionNote(view, p.tree.id),
    };
  }
  if (pause.proposal) {
    const list = heavy.map((tree) => `${tree.label} (${tree.project})`).join(' e ');
    return {
      status: 'waiting',
      chip: { text: 'pede você', tone: 'warn' },
      state: `${heavy.length} trabalhos pesados: ${list}. Pausar o mais novo deixa o outro terminar.`,
      action: { kind: 'ask-pause', label: `Pausar ${pause.proposal.tree.label}…`, proposal: pause.proposal },
    };
  }
  if (pause.resumed) {
    const r = pause.resumed;
    return idle(`${treeName(r.tree)} retomado às ${formatClock(r.atMs)}: ${RESUME_CAUSE[r.cause](view)}. Não volta a ser pausado neste episódio.`);
  }
  if (heavy.length >= 2) {
    return idle(isPressured(view) ? `${heavy.length} trabalhos pesados sob pressão.` : `${heavy.length} trabalhos pesados, mas sem pressão: nada a pausar.`);
  }
  return idle(heavy.length === 1 ? 'Só um trabalho pesado rodando: pausar não ajudaria.' : 'Nenhum trabalho pesado rodando.');
}

function killLabel(candidates: StaleCandidate[]): string {
  return candidates.length === 1 ? `Encerrar ${candidates[0].tree.label}…` : `Encerrar os ${candidates.length}…`;
}

/** O degrau 3: feito no episódio, candidatos sob pressão pedindo o dono, guardados ou nenhum (AC-PG-14). */
function staleStep(view: PressureView): StepState {
  const { candidates, done } = view.ladder.stale;
  if (done) {
    const names = done.trees.map(treeName).join(' e ');
    const count = done.trees.length === 1 ? '1 encerrado' : `${done.trees.length} encerrados`;
    const noted = done.trees.map((tree) => sessionNote(view, tree.id)).find(Boolean) ?? null;
    return {
      status: 'done',
      chip: { text: 'feito', tone: 'ok' },
      state: `${count} às ${formatClock(done.atMs)}: ${names}. ${formatGb(done.freedBytes)} devolvidos.`,
      action: null,
      note: noted,
    };
  }
  const bytes = candidates.reduce((sum, c) => sum + c.memoryBytes, 0);
  if (candidates.length > 0 && isPressured(view)) {
    return {
      status: 'waiting',
      chip: { text: 'pede você', tone: 'warn' },
      state: `${candidates.map((c) => treeName(c.tree)).join(' e ')}: ${formatGb(bytes)} sem dono vivo no Play.`,
      action: { kind: 'ask-kill-stale', label: killLabel(candidates), candidates },
    };
  }
  if (candidates.length > 0) {
    const noun = candidates.length === 1 ? 'candidato guardado' : 'candidatos guardados';
    return idle(`${candidates.length} ${noun} (${formatGb(bytes)}). Só age sob pressão.`);
  }
  return idle('Nenhum órfão, esquecido ou duplicado.');
}

/** Por que esse é o alvo: o que mais cresce, o maior ou o processo em laço sob o teto. */
function targetWhy(target: EmergencyTarget): string {
  if (target.process) return 'Ocupa sozinho um núcleo há 10 min sem ler nem gravar em disco, sob o teto de 50% da CPU.';
  if (target.growthMbPerMin > 1) return `É o que mais cresce: +${Math.round(target.growthMbPerMin)} MB/min.`;
  return `É o trabalho pesado que mais usa memória (${formatGb(target.memoryBytes)}).`;
}

/**
 * O degrau 4 (AC-PG-20 a AC-PG-25): a contagem com "Cancelar" e "Encerrar agora", o encerramento
 * com a memória antes e depois e o aviso à sessão, a recusa, "nada que o app possa encerrar", o
 * teto de CPU com "Desfazer", "cancelada por você" e armada.
 */
function emergencyStep(view: PressureView, nowMs: number): StepState {
  const e = view.emergency;
  const t = view.thresholds;
  if (e.countdown) {
    const c = e.countdown;
    return {
      status: 'firing',
      chip: { text: 'disparada', tone: 'crit' },
      state: `Encerrando ${targetName(c.target)} · ${c.target.tree.project} em ${secondsLeft(c, nowMs)} s. ${targetWhy(c.target)}`,
      action: { kind: 'cancel-emergency', label: 'Cancelar' },
      secondary: { kind: 'kill-now', label: 'Encerrar agora' },
    };
  }
  if (e.refused && e.kind) {
    return {
      status: 'waiting',
      chip: { text: 'recusado', tone: 'crit' },
      state: `Não deu para encerrar ${treeName(e.refused.target)}: ${e.refused.reason}. O app não troca de alvo.`,
      action: null,
    };
  }
  if (e.lastKill) {
    const k = e.lastKill;
    const memory =
      k.memoryBeforePct !== null && k.memoryAfterPct !== null
        ? ` A memória foi de ${formatPct(k.memoryBeforePct)}% para ${formatPct(k.memoryAfterPct)}%.`
        : '';
    const freed = k.target.memoryBytes > 0 ? ` ${formatGb(k.target.memoryBytes)} devolvidos.` : '';
    const limit = e.limitReached ? ' Foram 3 encerramentos neste episódio: o app parou de encerrar.' : '';
    return {
      status: 'done',
      chip: { text: 'feito', tone: 'ok' },
      state: `${targetName(k.target)} · ${k.target.tree.project} encerrado às ${formatClock(k.atMs)}.${freed}${memory}${limit}`,
      action: null,
      note: sessionNote(view, k.target.tree.id),
    };
  }
  if (e.nothingToKill) {
    const outside = e.outsideTop ? ` O que mais usa memória está fora do Play: ${outsideLabel(e.outsideTop)} (${formatGb(e.outsideTop.memoryBytes)}).` : '';
    return {
      status: 'waiting',
      chip: { text: 'nada a encerrar', tone: 'warn' },
      state: `Emergência, mas nada que o app possa encerrar: nenhum trabalho pesado do Play fora do "nunca tocar".${outside}`,
      action: null,
    };
  }
  if (e.cap) {
    return {
      status: 'active',
      chip: { text: 'teto de CPU', tone: 'zinco' },
      state: `${treeName(e.cap.tree)} limitado a 50% da CPU desde ${formatClock(e.cap.atMs)}. Sai quando a CPU ficar 60 s fora da saturação.`,
      action: { kind: 'uncap', label: 'Desfazer', treeId: e.cap.tree.id },
    };
  }
  if (e.cancelled && nowMs < e.cancelled.rearmAtMs) {
    return {
      status: 'waiting',
      chip: { text: 'cancelada', tone: 'warn' },
      state: `Emergência cancelada por você às ${formatClock(e.cancelled.atMs)}. Arma de novo às ${formatClock(e.cancelled.rearmAtMs)} se continuar.`,
      action: null,
    };
  }
  if (isPressured(view)) {
    const culprit = e.culprit;
    const target = culprit ? `${targetName(culprit)} · ${culprit.tree.project}` : 'nenhum';
    const skipped = e.skipped ? ` Não encerrou às ${formatClock(e.skipped.atMs)}: ${e.skipped.reason}.` : '';
    return {
      status: 'armed',
      chip: { text: 'armada', tone: 'crit' },
      state: `Dispara com ${formatPct(t.emergencyPct)}% por 10 s, ou se a escada acabar e a memória continuar subindo. Alvo agora: ${target}.${skipped}`,
      action: null,
    };
  }
  return idle(`Desarmada: memória abaixo de ${formatPct(t.criticalPct)}%.`);
}

/**
 * A escada: o que cada degrau faz e o que vê agora. Sem leitura de memória ou de processos, a
 * escada fica parada e diz por quê (AC-PG-33), mas uma pausa aplicada continua com o "Retomar agora".
 */
export function ladderSteps(view: PressureView, nowMs: number = view.readAtMs): LadderStep[] {
  const stopped = view.sampleError !== null || view.processesError !== null;
  const stoppedText = view.sampleError
    ? 'Parada: sem leitura de memória e CPU, nada é feito.'
    : 'Parada até a próxima leitura boa dos processos.';
  const stoppedState = idle(stoppedText);
  const pause = pauseStep(view, nowMs);
  const maxMins = view.ladder.pause.maxMins;
  return [
    {
      n: 1,
      title: 'Freio',
      what: 'Prioridade abaixo do normal e Efficiency mode na árvore que mais pesa. Não perde trabalho.',
      ...(stopped && view.ladder.brake.status === 'idle' ? stoppedState : brakeStep(view)),
    },
    {
      n: 2,
      title: 'Pausa',
      what: `Com dois trabalhos pesados ao mesmo tempo, congela o mais novo até o outro terminar. No máximo ${maxMins} min.`,
      ...(stopped && pause.status !== 'active' ? stoppedState : pause),
    },
    {
      n: 3,
      title: 'Órfãos e esquecidos',
      what: 'Encerra processos do Play sem dono vivo: órfãos, dev servers esquecidos e cópias duplicadas.',
      ...(stopped ? stoppedState : staleStep(view)),
    },
    {
      n: 4,
      title: 'Emergência',
      what: view.awayMode
        ? 'Encerra o trabalho que está travando a máquina e avisa a sessão que o iniciou. No modo ausente, na hora.'
        : 'Encerra o trabalho que está travando a máquina e avisa a sessão que o iniciou. Com você no PC, há 15 s para cancelar.',
      ...(view.sampleError ? idle('Desarmada: sem leitura de memória e CPU.') : emergencyStep(view, nowMs)),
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
    request.other ? `${request.other.label} em ${request.other.project} terminar` : 'você retomar',
    request.resumeOnMemory ? `a memória cair abaixo de ${formatPct(view.thresholds.attentionPct)}%` : null,
  ]
    .filter(Boolean)
    .join(' ou ');
  const growth = Math.round(request.growthMbPerMin);
  return {
    title: `Pausar ${request.tree.label} em ${request.tree.project}?`,
    consequence: `Fica congelado até ${until}, por no máximo ${view.ladder.pause.maxMins} min. Nesse tempo, o agente que rodou o comando vê o comando parado.`,
    confirmLabel: 'Pausar',
    rows: [
      { label: 'Memória agora', value: view.sample ? `${formatPct(view.sample.memoryPct)}%` : '—' },
      {
        label: 'Na hora, libera',
        value: growth > 0 ? `0 GB: só para o crescimento de +${growth} MB/min` : '0 GB: só para a CPU e o crescimento',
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
    title: n === 1 ? 'Encerrar 1 processo sem dono vivo?' : `Encerrar ${n} processos sem dono vivo?`,
    consequence: `Não dá para desfazer. ${n === 1 ? 'Ele não tem' : 'Nenhum deles tem'} terminal vivo do Play. Devolve ${formatGb(bytes)}.`,
    confirmLabel: n === 1 ? 'Encerrar' : `Encerrar os ${n}`,
    rows: [],
    list: candidates.map((c) => `${treeName(c.tree)} · ${formatGb(c.memoryBytes)} · ${c.mark.reason}`),
  };
}

/** "Encerrar {comando} em {projeto}?" do detalhe: em trabalho de agente, o passo falha (AC-PG-16). */
export function killTreeModalText(tree: WorkTree): ModalText {
  const isAgentWork = tree.origin !== null && tree.origin.includes('sessão');
  const consequence = tree.stale
    ? `Não dá para desfazer. ${tree.stale.reason.charAt(0).toUpperCase()}${tree.stale.reason.slice(1)}.`
    : isAgentWork
      ? `É trabalho ativo de um agente: o passo dele vai falhar. O app avisa ${tree.origin} com o motivo.`
      : 'Não dá para desfazer. É trabalho ativo: o comando para no meio.';
  return {
    title: `Encerrar ${tree.label} em ${tree.project}?`,
    consequence,
    confirmLabel: 'Encerrar',
    rows: [{ label: 'Devolve', value: `${formatGb(tree.memoryBytes)} · ${tree.processCount} processos`, tone: 'kill' }],
    list: [],
  };
}
