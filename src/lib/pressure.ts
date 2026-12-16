// Pressão de memória e CPU: tipos do backend (`pressure::service`), comandos, eventos, lojas da
// Saúde e do Painel, e os textos de estado. Os textos da escada e dos modais estão em
// `pressure-ladder.ts`.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { get, writable } from 'svelte/store';
import { bytesToGb, formatClock, formatGbNumber } from './format';
import { t } from './i18n.svelte';

export type MemoryState = 'normal' | 'attention' | 'critical' | 'emergency';
export type CpuState = 'normal' | 'saturated' | 'emergency';
export type TreeKind = 'work' | 'agent' | 'database' | 'play';
export type StaleKind = 'orphan' | 'forgotten' | 'duplicate';
/**
 * De onde veio a árvore, como código: só `agent` (sessão de uma CLI de agente) recebe o aviso.
 * As decisões leem isto, nunca o texto de `origin`, que segue o idioma (RULE-app-i18n-07).
 */
export type OriginKind = 'agent' | 'terminal' | 'closedTerminal' | 'play';
/** `preventive`: abaixo do normal, sem Efficiency mode; `brake`: degrau 1 ou "Frear". */
export type BrakeLevel = 'preventive' | 'brake';
/** `ai`: a IA conselheira escolheu e o app validou ("sugerido pela IA"). */
export type Decider = 'rule' | 'owner' | 'ai';
export type BrakeStepStatus = 'idle' | 'applied' | 'undone' | 'refused';
export type ResumeCause = 'otherFinished' | 'memoryCalm' | 'owner' | 'ceiling';
/** Ações do detalhe de uma árvore na Saúde ("Pausar" e "Encerrar" abrem o modal antes). */
export type TreeAction = 'brake' | 'release' | 'pause' | 'resume' | 'kill' | 'never-touch' | 'remove-never-touch';

export interface Thresholds {
  attentionPct: number;
  criticalPct: number;
  emergencyPct: number;
  cpuSaturatedPct: number;
  cpuWindowSecs: number;
}

export interface SampleView {
  memoryPct: number;
  physicalPct: number;
  commitPct: number;
  usedPhysBytes: number;
  totalPhysBytes: number;
  commitUsedBytes: number;
  commitLimitBytes: number;
  cpuPct: number | null;
}

export interface StaleMark {
  kind: StaleKind;
  reason: string;
}

export interface WorkTree {
  id: string;
  rootPid: number;
  rootStartedAtS: number;
  kind: TreeKind;
  label: string;
  project: string;
  command: string;
  cwd: string;
  processes: string[];
  processCount: number;
  memoryBytes: number;
  cpuPct: number;
  ageSecs: number;
  growthMbPerMin: number;
  ports: number[];
  origin: string | null;
  originKind: OriginKind | null;
  guard: string | null;
  stale: StaleMark | null;
  isBuildOrTest: boolean;
  isHeavy: boolean;
  brake: BrakeLevel | null;
  /** Rótulo do item do "nunca tocar" do dono que protege a raiz. */
  neverTouch: string | null;
  /** Pausada até este horário (o teto). */
  pausedUntilMs: number | null;
}

export interface TreeRef {
  id: string;
  label: string;
  project: string;
}

/** O degrau 1 como o backend o vê agora. */
export interface BrakeStepView {
  status: BrakeStepStatus;
  tree: TreeRef | null;
  atMs: number | null;
  decidedBy: Decider | null;
  reason: string | null;
}

/** A pausa aplicada agora (degrau 2 ou "Pausar"). */
export interface PausedView {
  tree: TreeRef;
  other: TreeRef | null;
  atMs: number;
  untilMs: number;
  decidedBy: Decider;
  /** A memória estava na atenção ou acima ao pausar: cair abaixo dela retoma. */
  resumeOnMemory: boolean;
}

/** O degrau 2 propõe pausar o trabalho pesado mais novo para o outro terminar. */
export interface PauseProposal {
  tree: TreeRef;
  other: TreeRef | null;
  growthMbPerMin: number;
  resumeOnMemory: boolean;
}

export interface PauseStepView {
  paused: PausedView | null;
  proposal: PauseProposal | null;
  resumed: { tree: TreeRef; atMs: number; cause: ResumeCause } | null;
  maxMins: number;
}

export interface StaleCandidate {
  tree: TreeRef;
  mark: StaleMark;
  memoryBytes: number;
  processCount: number;
}

export interface KillDone {
  atMs: number;
  trees: TreeRef[];
  freedBytes: number;
}

export interface StaleStepView {
  candidates: StaleCandidate[];
  done: KillDone | null;
}

export interface LadderView {
  brake: BrakeStepView;
  preventiveOn: boolean;
  pause: PauseStepView;
  stale: StaleStepView;
}

/** Resposta de "Encerrar": o que saiu, a memória devolvida e o que ficou com o motivo. */
export interface KillReport {
  killed: TreeRef[];
  freedBytes: number;
  refused: Array<{ tree: TreeRef; reason: string }>;
}

export interface OutsideGroup {
  name: string;
  memoryBytes: number;
  count: number;
}

// ---------- degrau 4: emergência (AC-PG-20 a AC-PG-25) ----------

export type EmergencyKind = 'memory' | 'cpu';

/** O alvo: a árvore toda (memória) ou um processo descontrolado dela (`process`, CPU). */
export interface EmergencyTarget {
  tree: TreeRef;
  process: string | null;
  memoryBytes: number;
  growthMbPerMin: number;
  origin: string | null;
  originKind: OriginKind | null;
}

export interface CountdownView {
  kind: EmergencyKind;
  target: EmergencyTarget;
  startedAtMs: number;
  /** Quando o núcleo confere e encerra. */
  deadlineMs: number;
}

export interface EmergencyKill {
  kind: EmergencyKind;
  target: EmergencyTarget;
  atMs: number;
  decidedBy: Decider;
  memoryBeforePct: number | null;
  memoryAfterPct: number | null;
  cpuBeforePct: number | null;
}

export interface EmergencyNote {
  atMs: number;
  target: TreeRef;
  reason: string;
}

export interface EmergencyView {
  kind: EmergencyKind | null;
  countdown: CountdownView | null;
  culprit: EmergencyTarget | null;
  /** Emergência sem nada que o app possa encerrar, com o maior consumo de fora do Play. */
  nothingToKill: boolean;
  outsideTop: OutsideGroup | null;
  cancelled: { atMs: number; rearmAtMs: number; target: TreeRef } | null;
  lastKill: EmergencyKill | null;
  skipped: EmergencyNote | null;
  refused: EmergencyNote | null;
  killsInEpisode: number;
  limitReached: boolean;
  cooldownUntilMs: number | null;
  cap: { tree: TreeRef; atMs: number } | null;
}

// ---------- aviso às sessões (AC-PG-26 a AC-PG-28) ----------

export type NoticeState = 'waiting' | 'delivered' | 'notDelivered';

export interface NoticeView {
  id: string;
  createdAtMs: number;
  /** "claude" ou "codex". */
  cli: string;
  treeId: string;
  tree: string;
  project: string;
  action: 'killed' | 'paused';
  text: string;
  state: NoticeState;
  deliveredAtMs: number | null;
  reason: 'noHook' | 'expired' | null;
}

export type AgentCli = 'claude' | 'codex';
export type HookState = 'installed' | 'notInstalled' | 'needsTrust' | 'unreadable';

export interface HookStatus {
  cli: AgentCli;
  label: string;
  file: string;
  backup: string;
  state: HookState;
  reason: string | null;
  events: string[];
}

export interface RecoveryPoint {
  atMs: number;
  sample: SampleView;
  groups: { eligible: number; protected: number; outside: number } | null;
}

export interface RecoveryAttempt {
  target: string | null;
  action: string;
  before: RecoveryPoint;
  first: RecoveryPoint | null;
  after: RecoveryPoint | null;
  finished: boolean;
  changed: boolean;
  activeAfter?: boolean;
}

export interface RecoveryView {
  physical?: [number, number][];
  enabled: boolean;
  episode: {
    trigger: RecoveryPoint;
    earlyTarget: string | null;
    brakeRefused?: boolean;
    status: string;
    attempts: RecoveryAttempt[];
    concurrent: boolean;
    incomplete: boolean;
    endedAtMs: number | null;
  } | null;
}

export function recoveryResult(attempt: RecoveryAttempt, early: boolean): string {
  if (!attempt.finished) return 'watching';
  if (!attempt.first || !attempt.after) return 'missing';
  const base = attempt.before.sample.usedPhysBytes;
  const first = attempt.first.sample.usedPhysBytes;
  const after = attempt.after.sample.usedPhysBytes;
  if (first < base) return after < base ? 'sustained' : 'transient';
  if (early && after <= base) return 'contained';
  return 'unchanged';
}

export interface PressureView {
  recovery?: RecoveryView;
  readAtMs: number;
  sample: SampleView | null;
  sampleError: string | null;
  memoryState: MemoryState | null;
  cpuState: CpuState | null;
  cpuHighSinceMs: number | null;
  episodeStartedAtMs: number | null;
  playOpen: boolean;
  trees: WorkTree[];
  outside: OutsideGroup[];
  processesError: string | null;
  thresholds: Thresholds;
  brakedCount: number;
  awayMode: boolean;
  /** O modo ausente (ligado ou a última ausência); `null` quando nunca foi ligado. */
  away: AwayView | null;
  ladder: LadderView;
  emergency: EmergencyView;
  notices: NoticeView[];
  /** A IA conselheira: "só regras", analisando ou o que sugeriu (AC-PG-40 a AC-PG-43). */
  advisor: AdvisorView;
  /** A limpeza automática do regenerável: ligada ou não e o que ela espera (AC-PG-54). */
  autoClean: AutoCleanView;
}

export interface AutoCleanView {
  enabled: boolean;
  /** "esperando a pressão de memória e CPU passar", enquanto o cruzamento do aviso espera. */
  waiting: string | null;
}

// ---------- IA conselheira ----------

export type AiProviderName = 'claude' | 'codex' | 'none';
/** `off`, `unavailable` e `cancelled` são "só regras", com o motivo. */
export type AdvisorStatus = 'off' | 'idle' | 'running' | 'done' | 'unavailable' | 'cancelled';
export type AdvisorAction = 'brake' | 'pause' | 'killStale';
/** `executed`: rodou como "sugerido pela IA"; `proposed`: espera o dono; `discarded`: não passou. */
export type AdviceOutcome = 'executed' | 'proposed' | 'discarded';

export interface AdviceItem {
  /** `null` quando a IA pediu algo fora da lista. */
  action: AdvisorAction | null;
  tree: TreeRef;
  explanation: string;
  outcome: AdviceOutcome;
  reason: string | null;
}

/** Guia de configuração para o episódio: o app mostra o passo a passo e não aplica nada (AC-PG-42). */
export interface AdviceGuide {
  title: string;
  steps: string[];
  gain: string;
}

export interface AdvisorView {
  status: AdvisorStatus;
  provider: AiProviderName | null;
  reason: string | null;
  atMs: number | null;
  summary: string | null;
  items: AdviceItem[];
  guides: AdviceGuide[];
}

export type AwayDuration = 'hours2' | 'hours4' | 'hours8' | 'untilReturn';
export type AwayEnd = 'owner' | 'duration';
export type StopKind = 'app' | 'windows';

export interface AwayView {
  on: boolean;
  startedAtMs: number;
  duration: AwayDuration;
  untilMs: number | null;
  endedAtMs: number | null;
  endedBy: AwayEnd | null;
  /** A volta detectada que espera "Ver relatório", "Manter ligado" ou "Desligar". */
  returnedAtMs: number | null;
}

export interface RecorderSample {
  atMs: number;
  memoryPct: number;
  cpuPct: number;
  top: { label: string; memoryBytes: number }[];
}

/** "Antes da última parada" (AC-PG-49): o gravador dos 10 min antes de uma parada inesperada. */
export interface LastStop {
  stoppedAtMs: number;
  detectedAtMs: number;
  kind: StopKind;
  samples: RecorderSample[];
  peak: RecorderSample;
}

export interface HistoryPoint {
  atMs: number;
  memoryPct: number;
  cpuPct: number;
}

export interface PressureSnapshot {
  view: PressureView | null;
  history: HistoryPoint[];
  /** "Antes da última parada": a parada inesperada encontrada ao abrir o app (AC-PG-49). */
  lastStop: LastStop | null;
}

export const STATUS_EVENT = 'pressure://status';
/** Leitura a cada 2 s; o gravador guarda os últimos 10 min. */
export const RECORDER_WINDOW_MS = 10 * 60_000;

export function getPressureSnapshot(): Promise<PressureSnapshot> {
  return invoke<PressureSnapshot>('get_pressure_snapshot');
}

/** "Tentar de novo": a próxima leitura sai agora. */
export function refreshPressure(): Promise<void> {
  return invoke('refresh_pressure');
}

/** "Frear" e "Frear de novo": prioridade abaixo do normal e Efficiency mode na árvore. */
export function brakeTree(treeId: string): Promise<void> {
  return invoke('brake_tree', { treeId });
}

/** "Desfazer" e "Soltar freio". */
export function releaseTree(treeId: string): Promise<void> {
  return invoke('release_tree', { treeId });
}

/** "Pausar", só depois da confirmação no modal (RULE-15). */
export function pauseTree(treeId: string): Promise<void> {
  return invoke('pause_tree', { treeId });
}

/** "Retomar agora" e "Retomar". */
export function resumeTree(treeId: string): Promise<void> {
  return invoke('resume_tree', { treeId });
}

/** "Encerrar" (detalhe) e "Encerrar os N" (degrau 3, `fromLadder`), só depois da confirmação. */
export function killTrees(treeIds: string[], fromLadder: boolean): Promise<KillReport> {
  return invoke<KillReport>('kill_trees', { treeIds, fromLadder });
}

/** "Cancelar" na contagem: desarma e arma de novo em 2 min se a emergência continuar. */
export function cancelEmergency(): Promise<void> {
  return invoke('cancel_emergency');
}

/** "Encerrar agora": o núcleo confere numa leitura nova e encerra. */
export function killEmergencyNow(): Promise<void> {
  return invoke('kill_emergency_now');
}

/** "Desfazer" do teto de CPU. */
export function uncapTree(treeId: string): Promise<void> {
  return invoke('uncap_tree', { treeId });
}

export function getSessionNoticeStatus(): Promise<HookStatus[]> {
  return invoke<HookStatus[]>('get_session_notice_status');
}

/** "Instalar", só depois da confirmação no modal. */
export function installSessionNotice(cli: AgentCli): Promise<HookStatus[]> {
  return invoke<HookStatus[]>('install_session_notice', { cli });
}

/** "Remover", só depois da confirmação no modal. */
export function removeSessionNotice(cli: AgentCli): Promise<HookStatus[]> {
  return invoke<HookStatus[]>('remove_session_notice', { cli });
}

export function onPressureStatus(handler: (view: PressureView) => void): Promise<UnlistenFn> {
  return listen<PressureView>(STATUS_EVENT, (event) => handler(event.payload));
}

/** Última leitura de pressão; `null` até a primeira chegar (estado "carregando"). */
export const pressureView = writable<PressureView | null>(null);
/** A parada inesperada encontrada ao abrir o app desta vez (`get_pressure_snapshot`). */
export const lastStop = writable<LastStop | null>(null);
/** Pontos do gravador de voo dos últimos 10 min, do mais antigo ao mais novo. */
export const pressureHistory = writable<HistoryPoint[]>([]);

/** Junta uma leitura nova ao gravador e descarta o que passou de 10 min. */
export function appendHistory(history: HistoryPoint[], view: PressureView): HistoryPoint[] {
  if (!view.sample) return history;
  const last = history[history.length - 1];
  if (last && last.atMs >= view.readAtMs) return history;
  const point = { atMs: view.readAtMs, memoryPct: view.sample.memoryPct, cpuPct: view.sample.cpuPct ?? 0 };
  return [...history, point].filter((p) => view.readAtMs - p.atMs <= RECORDER_WINDOW_MS);
}

export function applyPressureView(view: PressureView): void {
  pressureView.set(view);
  pressureHistory.set(appendHistory(get(pressureHistory), view));
}

/** Carrega a última leitura e o gravador e passa a ouvir o laço de 2 s. Devolve a função que para. */
export function startPressureState(): () => void {
  const unlisten = onPressureStatus(applyPressureView);
  getPressureSnapshot().then(
    (snapshot) => {
      pressureHistory.set(snapshot.history);
      lastStop.set(snapshot.lastStop ?? null);
      if (snapshot.view && !get(pressureView)) applyPressureView(snapshot.view);
    },
    () => undefined,
  );
  return () => {
    unlisten.then((stop) => stop());
  };
}

// ---------- textos ----------

/** The memory state in the active language ("normal", "atenção"/"attention", ...). */
export function memoryStateLabel(state: MemoryState): string {
  return t(`pressure.memory_state.${state}`);
}

/** Same labels as a map: each read goes through the catalog, so markup re-renders on a language switch. */
export const MEMORY_STATE_LABEL: Record<MemoryState, string> = {
  get normal() {
    return memoryStateLabel('normal');
  },
  get attention() {
    return memoryStateLabel('attention');
  },
  get critical() {
    return memoryStateLabel('critical');
  },
  get emergency() {
    return memoryStateLabel('emergency');
  },
};

/** Classe do chip (`.chip.ok`, `.chip.warn`, `.chip.crit`). */
export const MEMORY_STATE_CHIP: Record<MemoryState, string> = {
  normal: 'ok',
  attention: 'warn',
  critical: 'crit',
  emergency: 'crit',
};

/** Classe da cor do número grande e da barra. */
export const MEMORY_STATE_INK: Record<MemoryState, string> = {
  normal: '',
  attention: 'warn-ink',
  critical: 'crit-ink',
  emergency: 'crit-ink',
};

export function formatPct(pct: number): string {
  return String(Math.round(pct));
}

/**
 * De onde vem a "memória %" (Definições: o maior entre a carga física e a confirmada/commit) e o
 * outro valor, para a tela bater com o Gerenciador de Tarefas: "confirmada (física 68%)" ou
 * "física (confirmada 60%)". No empate vale a física, a que o Gerenciador mostra em Processos.
 */
export function memorySourceText(sample: Pick<SampleView, 'physicalPct' | 'commitPct'>): string {
  return sample.commitPct > sample.physicalPct
    ? t('pressure.source.commit', { physical: formatPct(sample.physicalPct) })
    : t('pressure.source.physical', { commit: formatPct(sample.commitPct) });
}

/** `6,8 GB`. */
export function formatGb(bytes: number): string {
  return `${formatGbNumber(bytesToGb(bytes))} GB`;
}

/** Idade de uma árvore: `11 min`, `2 h 51 min`, `40 s`. */
export function formatAge(secs: number): string {
  if (secs < 60) return `${Math.max(0, Math.round(secs))} s`;
  const minutes = Math.floor(secs / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** Crescimento: acima de 50 MB/min, `+210 MB/min`; abaixo, estável. */
export function formatGrowth(mbPerMin: number): { text: string; isRising: boolean } {
  if (mbPerMin > 50) return { text: `+${Math.round(mbPerMin)} MB/min`, isRising: true };
  return { text: t('pressure.growth.stable'), isRising: false };
}

/** A frase sob o número da memória na régua. */
export function memoryNote(view: PressureView): string {
  const limits = view.thresholds;
  switch (view.memoryState) {
    case 'emergency':
      return t('pressure.memory_note.emergency', { pct: formatPct(limits.emergencyPct) });
    case 'critical':
      return view.episodeStartedAtMs !== null
        ? t('pressure.memory_note.critical_since', { clock: formatClock(view.episodeStartedAtMs), pct: formatPct(limits.criticalPct) })
        : t('pressure.memory_note.critical', { pct: formatPct(limits.criticalPct) });
    case 'attention':
      return t('pressure.memory_note.attention');
    default:
      return t('pressure.memory_note.normal', { pct: formatPct(limits.attentionPct) });
  }
}

/** "CPU ≥ 90% há 2 min" ou "CPU dentro do normal". */
export function cpuNote(view: PressureView, nowMs: number): string {
  const limits = view.thresholds;
  if (view.cpuState === 'emergency') return t('pressure.cpu_note.emergency');
  if (view.cpuHighSinceMs !== null) {
    const minutes = Math.floor((nowMs - view.cpuHighSinceMs) / 60_000);
    const since = minutes >= 1 ? `${minutes} min` : `${Math.max(1, Math.round((nowMs - view.cpuHighSinceMs) / 1000))} s`;
    const key = view.cpuState === 'saturated' ? 'pressure.cpu_note.high_saturated' : 'pressure.cpu_note.high';
    return t(key, { pct: formatPct(limits.cpuSaturatedPct), since });
  }
  return t('pressure.cpu_note.normal');
}

export function isPressured(view: PressureView): boolean {
  return view.memoryState === 'critical' || view.memoryState === 'emergency' || (view.cpuState ?? 'normal') !== 'normal';
}

/** Rótulo de um grupo de fora do Play: `chrome · 26 processos`. */
export function outsideLabel(group: OutsideGroup): string {
  const name = group.name.replace(/\.exe$/i, '');
  return group.count > 1 ? t('pressure.outside.label', { name, count: group.count }) : name;
}

/** An outside group is heavy from 1 GB: the same line as the Rust `HEAVY_BYTES` ("trabalho pesado"). */
export const HEAVY_OUTSIDE_BYTES = 1024 ** 3;

/** "fora do Play" lists only the heavy groups; the full list stays in the Task Manager. */
export function heavyOutside(groups: OutsideGroup[]): OutsideGroup[] {
  return groups.filter((group) => group.memoryBytes >= HEAVY_OUTSIDE_BYTES);
}

/** Motivo de proteção e de origem no detalhe da árvore. */
export function treeWhy(tree: WorkTree): string | null {
  if (tree.guard) return t('pressure.why.guard', { guard: tree.guard });
  if (tree.neverTouch) return t('pressure.why.never_touch');
  if (tree.stale) return `${tree.stale.reason.charAt(0).toUpperCase()}${tree.stale.reason.slice(1)}.`;
  if (tree.origin && tree.originKind !== 'terminal') return t('pressure.why.agent', { origin: tree.origin });
  if (tree.origin) return t('pressure.why.terminal');
  return null;
}

const CLI_LABEL: Record<string, string> = { claude: 'Claude Code', codex: 'Codex' };

export function cliLabel(cli: string): string {
  return CLI_LABEL[cli] ?? cli;
}

/** O estado do aviso à sessão (AC-PG-28). */
export function noticeStateText(notice: NoticeView): string {
  switch (notice.state) {
    case 'waiting':
      return t('pressure.notice.waiting');
    case 'delivered':
      return t('pressure.notice.delivered', { cli: cliLabel(notice.cli), clock: formatClock(notice.deliveredAtMs ?? notice.createdAtMs) });
    default:
      return notice.reason === 'noHook' ? t('pressure.notice.no_hook', { cli: cliLabel(notice.cli) }) : t('pressure.notice.expired');
  }
}

/** O aviso mais novo de uma árvore. */
export function noticeFor(view: PressureView, treeId: string): NoticeView | null {
  return view.notices.find((notice) => notice.treeId === treeId) ?? null;
}

/** "Encerrando playwright test em aioson-os-monitor": o processo descontrolado ou a árvore. */
export function targetName(target: EmergencyTarget): string {
  return target.process ?? target.tree.label;
}

/** Segundos que faltam na contagem (0 a 15). */
export function secondsLeft(countdown: CountdownView, nowMs: number): number {
  return Math.max(0, Math.ceil((countdown.deadlineMs - nowMs) / 1000));
}
