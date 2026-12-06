// Modo ausente (CAP-away-mode): tipos do backend (`pressure::away`, `pressure::away_report`),
// comandos, as lojas do modal e da última parada, e os textos da faixa, do modal, do resumo da
// volta e do relatório da ausência.
import { invoke } from '@tauri-apps/api/core';
import { writable } from 'svelte/store';
import { formatClock } from './format';
import {
  formatGb,
  formatPct,
  noticeStateText,
  type AwayDuration,
  type AwayEnd,
  type AwayView,
  type LastStop,
  type NoticeView,
  type RecorderSample,
  type StopKind,
} from './pressure';
import { showToast } from './toasts';

// Os tipos do modo na leitura de pressão (`PressureView.away`) e a última parada moram em
// `pressure.ts`, que não depende deste módulo.
export type { AwayDuration, AwayEnd, AwayView, LastStop, RecorderSample, StopKind } from './pressure';
export { lastStop } from './pressure';

export interface AwayStop {
  stoppedAtMs: number;
  resumedAtMs: number;
  kind: StopKind;
  peakMemoryPct: number;
}

export interface AwaySession {
  startedAtMs: number;
  duration: AwayDuration;
  untilMs: number | null;
  endedAtMs: number | null;
  endedBy: AwayEnd | null;
  episodes: number;
  stops: AwayStop[];
}

export type AuditAction =
  | 'brake'
  | 'brakeRefused'
  | 'release'
  | 'preventiveOn'
  | 'preventiveOff'
  | 'pause'
  | 'resume'
  | 'kill'
  | 'killRefused'
  | 'emergencyCountdown'
  | 'emergencyCancel'
  | 'emergencyKill'
  | 'emergencySkip'
  | 'emergencyRefused'
  | 'emergencyLimit'
  | 'cpuCap'
  | 'cpuCapRefused'
  | 'cpuUncap'
  | 'restoredOnStart'
  | 'restoredOnExit';

/** Uma linha do log de auditoria de pressão. */
export interface AuditRow {
  atMs: number;
  action: AuditAction;
  tree: string;
  project: string;
  treeId: string;
  metric: string | null;
  thresholdPct: number | null;
  mode: string;
  decidedBy: string;
  memoryBeforePct: number | null;
  cpuBeforePct: number | null;
  memoryAfterPct: number | null;
  cpuAfterPct: number | null;
  reason: string | null;
  freedBytes?: number;
}

export interface AwayReport {
  session: AwaySession | null;
  periodEndMs: number | null;
  rows: AuditRow[];
  memoryFreedBytes: number;
  diskFreedBytes: number;
  stops: AwayStop[];
  crashes: number;
  notices: NoticeView[];
  pendingCount: number;
  uncertain: { count: number; bytes: number } | null;
  lastStop: LastStop | null;
}

/** "Ligar modo ausente", depois da escolha da duração no modal. */
export function setAwayMode(duration: AwayDuration): Promise<AwayView | null> {
  return invoke<AwayView | null>('set_away_mode', { duration });
}

/** "Desligar" na faixa, na Saúde, na bandeja ou na volta. */
export function turnOffAway(): Promise<AwayView | null> {
  return invoke<AwayView | null>('turn_off_away');
}

/** "Manter ligado" e "Ver relatório" no resumo da volta. */
export function keepAway(): Promise<AwayView | null> {
  return invoke<AwayView | null>('keep_away');
}

export function getAwayReport(): Promise<AwayReport> {
  return invoke<AwayReport>('get_away_report');
}

/** "Desligar" de qualquer tela, com o resultado no aviso curto. */
export async function switchOffAway(): Promise<void> {
  try {
    await turnOffAway();
    showToast('Modo ausente desligado.');
  } catch (reason) {
    showToast(String(reason), { tone: 'alert' });
  }
}

/** O modal "Ligar o modo ausente" aberto (Saúde, bandeja pela rota `?away=open`). */
export const awayModalOpen = writable(false);

// ---------- textos do modo ----------

export const DURATIONS: { id: AwayDuration; label: string; ms: number | null }[] = [
  { id: 'hours2', label: '2 h', ms: 2 * 3_600_000 },
  { id: 'hours4', label: '4 h', ms: 4 * 3_600_000 },
  { id: 'hours8', label: '8 h', ms: 8 * 3_600_000 },
  { id: 'untilReturn', label: 'até eu voltar', ms: null },
];

/** O que o app pode fazer no modo ausente (AC-PG-35, AC-PG-36). */
export const AWAY_CAN = [
  'Frear e pausar um trabalho pesado para o outro terminar.',
  'Encerrar órfãos, dev servers esquecidos e duplicados.',
  'Na emergência, encerrar o trabalho culpado na hora e avisar a sessão que o iniciou.',
  'Apagar só o lixo regenerável do C:.',
];
export const AWAY_NEVER = 'Nunca: o Play, bancos, CLIs de agente, sua lista "nunca tocar" e itens incertos do C:.';
export const NO_AUTOSTART_WARNING =
  'O início com o Windows está desligado: se o Windows reiniciar, o modo ausente só volta quando você abrir o Aioson OS Monitor.';

/** "até 07:30" ou "até você voltar". */
export function awayUntilText(away: Pick<AwayView, 'untilMs'>): string {
  return away.untilMs === null ? 'até você voltar' : `até ${formatClock(away.untilMs)}`;
}

/** O fim que a duração escolhida marca, para o modal. */
export function untilPreview(duration: AwayDuration, nowMs: number): string {
  const ms = DURATIONS.find((d) => d.id === duration)?.ms ?? null;
  return ms === null ? 'Fica ligado até você voltar e desligar.' : `Fica ligado até ${formatClock(nowMs + ms)}.`;
}

// ---------- relatório ----------

const DAY_MS = 86_400_000;

/** "hoje 07:30", "ontem 23:10" ou "02/12 23:10". */
export function dayClock(atMs: number, nowMs: number): string {
  const day = (ms: number) => new Date(ms).toDateString();
  if (day(atMs) === day(nowMs)) return `hoje ${formatClock(atMs)}`;
  if (day(atMs) === day(nowMs - DAY_MS)) return `ontem ${formatClock(atMs)}`;
  const date = new Date(atMs).toLocaleDateString('pt-BR', { day: '2-digit', month: '2-digit' });
  return `${date} ${formatClock(atMs)}`;
}

/** `8 h 20 min`, `45 min`. */
export function spanText(ms: number): string {
  const minutes = Math.max(0, Math.round(ms / 60_000));
  if (minutes < 60) return `${minutes} min`;
  const rest = minutes % 60;
  return rest === 0 ? `${Math.floor(minutes / 60)} h` : `${Math.floor(minutes / 60)} h ${rest} min`;
}

/** "última ausência: ontem 23:10 até hoje 07:30 · 8 h 20 min · desligado por você". */
export function periodText(report: AwayReport, nowMs: number): string {
  const session = report.session;
  if (!session) return 'nenhuma ausência registrada';
  const end = report.periodEndMs ?? nowMs;
  const how = session.endedBy === 'owner' ? 'desligado por você' : session.endedBy === 'duration' ? 'terminou no fim marcado' : 'ainda ligado';
  return `última ausência: ${dayClock(session.startedAtMs, nowMs)} até ${dayClock(end, nowMs)} · ${spanText(end - session.startedAtMs)} · ${how}`;
}

export interface TimelineEntry {
  atMs: number;
  step: string;
  action: string;
  target: string;
  why: string;
  result: string;
  isProblem: boolean;
}

function metricText(row: AuditRow): string {
  if (row.metric === 'cpu' && row.cpuBeforePct !== null) return `CPU em ${formatPct(row.cpuBeforePct)}%`;
  if (row.memoryBeforePct !== null) return `memória em ${formatPct(row.memoryBeforePct)}%`;
  return row.reason ?? '';
}

function afterText(row: AuditRow): string {
  return row.memoryAfterPct !== null ? ` (memória em ${formatPct(row.memoryAfterPct)}% depois)` : '';
}

function freedText(row: AuditRow): string {
  return row.freedBytes ? `${formatGb(row.freedBytes)} devolvidos` : 'encerrado';
}

function killLabel(reason: string | null): string {
  if (reason?.startsWith('órfão')) return 'Órfão encerrado';
  if (reason?.startsWith('esquecido')) return 'Esquecido encerrado';
  if (reason?.startsWith('duplicado')) return 'Duplicado encerrado';
  return 'Encerrado';
}

/** Uma linha da linha do tempo: hora, degrau, ação, alvo, motivo e resultado (AC-PG-39). */
export function timelineEntry(row: AuditRow): TimelineEntry {
  const target = row.project ? `${row.tree} · ${row.project}` : row.tree;
  const reason = row.reason ?? '';
  const base = { atMs: row.atMs, target, isProblem: false };
  const by = row.decidedBy === 'owner' ? ' · por você' : row.decidedBy === 'ai' ? ' · sugerido pela IA' : '';
  switch (row.action) {
    case 'brake':
      return { ...base, step: '1', action: `Freio${by}`, why: metricText(row), result: 'prioridade abaixo do normal + Efficiency mode' };
    case 'brakeRefused':
      return { ...base, step: '1', action: 'Freio recusado', why: metricText(row), result: reason, isProblem: true };
    case 'release':
      return { ...base, step: '1', action: `Freio desfeito${by}`, why: reason, result: `prioridade devolvida${afterText(row)}` };
    case 'pause':
      return { ...base, step: '2', action: `Pausa${by}`, why: metricText(row), result: reason || 'pausado' };
    case 'resume':
      return { ...base, step: '2', action: `Retomada${by}`, why: reason, result: 'retomado' };
    case 'kill':
      return { ...base, step: '3', action: `${killLabel(row.reason)}${by}`, why: reason || metricText(row), result: freedText(row) };
    case 'killRefused':
      return { ...base, step: '3', action: 'Encerramento recusado', why: metricText(row), result: reason, isProblem: true };
    case 'emergencyKill':
      return { ...base, step: '4', action: 'Emergência', why: metricText(row), result: `${freedText(row)}${afterText(row)}` };
    case 'emergencySkip':
      return { ...base, step: '4', action: 'Emergência sem encerrar', why: metricText(row), result: reason };
    case 'emergencyRefused':
      return { ...base, step: '4', action: 'Emergência recusada', why: metricText(row), result: reason, isProblem: true };
    case 'emergencyLimit':
      return { ...base, target: '—', step: '4', action: 'Limite de emergências', why: reason, result: 'o app parou de encerrar neste episódio', isProblem: true };
    case 'cpuCap':
      return { ...base, step: '4', action: 'Teto de CPU', why: metricText(row), result: reason || 'teto de 50% da CPU' };
    case 'cpuCapRefused':
      return { ...base, step: '4', action: 'Teto de CPU recusado', why: metricText(row), result: reason, isProblem: true };
    case 'cpuUncap':
      return { ...base, step: '4', action: `Teto de CPU retirado${by}`, why: reason, result: 'CPU sem teto' };
    default:
      return { ...base, step: '', action: row.action, why: metricText(row), result: reason };
  }
}

/** Uma parada inesperada na linha do tempo. */
export function stopEntry(stop: AwayStop): TimelineEntry {
  return {
    atMs: stop.stoppedAtMs,
    step: '',
    action: stop.kind === 'windows' ? 'Reinício do Windows' : 'O Aioson OS Monitor parou',
    target: '—',
    why: `memória em ${formatPct(stop.peakMemoryPct)}% no pico dos 10 min antes`,
    result: `o modo ausente voltou ligado às ${formatClock(stop.resumedAtMs)}`,
    isProblem: false,
  };
}

/** A linha do tempo do relatório: ações e paradas em ordem. */
export function timeline(report: AwayReport): TimelineEntry[] {
  return [...report.rows.map(timelineEntry), ...report.stops.map(stopEntry)].sort((a, b) => a.atMs - b.atMs);
}

export interface PendingItem {
  title: string;
  body: string;
  href: string | null;
  linkLabel: string | null;
}

/** "Esperando você": recusas, avisos não entregues e os incertos do C:. */
export function pendingItems(report: AwayReport): PendingItem[] {
  const items: PendingItem[] = report.rows
    .map(timelineEntry)
    .filter((entry) => entry.isProblem)
    .map((entry) => ({ title: `${entry.action}: ${entry.target}`, body: entry.result, href: '/health', linkLabel: null }));
  for (const notice of report.notices.filter((n) => n.state === 'notDelivered')) {
    items.push({ title: `Aviso não entregue: ${notice.tree} · ${notice.project}`, body: noticeStateText(notice), href: '/settings/pressure', linkLabel: 'Ver o aviso às sessões' });
  }
  if (report.uncertain && report.uncertain.count > 0) {
    const count = report.uncertain.count === 1 ? '1 item incerto no C:' : `${report.uncertain.count} itens incertos no C:`;
    items.push({ title: count, body: `${formatGb(report.uncertain.bytes)} que o app não apaga sozinho.`, href: '/review', linkLabel: 'Revisar a lista' });
  }
  return items;
}

/** "Enquanto você estava fora": as quatro contagens do resumo da volta (AC-PG-38). */
export function returnRows(report: AwayReport): { label: string; value: string; tone?: string }[] {
  const pending = pendingItems(report).length;
  return [
    { label: 'Episódios', value: String(report.session?.episodes ?? 0) },
    { label: 'Ações do app', value: String(report.rows.length) },
    { label: 'Travamentos', value: String(report.crashes), tone: report.crashes === 0 ? 'ok-ink' : 'crit-ink' },
    { label: 'Esperando você', value: pending === 0 ? 'nada' : pending === 1 ? '1 pendência' : `${pending} pendências` },
  ];
}

// ---------- antes da última parada ----------

/** A frase do gravador antes da parada: quem parou, quando e como a memória andou. */
export function stopSummary(stop: LastStop): string {
  const who = stop.kind === 'windows' ? `O Windows reiniciou depois das ${formatClock(stop.stoppedAtMs)}` : `O Aioson OS Monitor parou às ${formatClock(stop.stoppedAtMs)} sem fechar normalmente`;
  const first = stop.samples[0];
  const memory = first
    ? ` Nos 10 minutos antes, a memória foi de ${formatPct(first.memoryPct)}% a ${formatPct(stop.samples[stop.samples.length - 1].memoryPct)}%, com o pico de ${formatPct(stop.peak.memoryPct)}% às ${formatClock(stop.peak.atMs)}.`
    : '';
  return `${who}.${memory}`;
}

/** "cargo build · aioson-play 9,4 GB · playwright test · aioson-os-monitor 3,8 GB". */
export function peakText(stop: LastStop): string {
  return stop.peak.top.length === 0 ? 'nenhuma árvore do Play no pico' : stop.peak.top.map((t) => `${t.label} ${formatGb(t.memoryBytes)}`).join(' · ');
}

/** As linhas do gráfico antes da parada: 10 min na largura, de 30% a 100% na altura. */
export function stopLines(stop: LastStop, width: number, height: number): { memory: string; cpu: string } {
  const end = stop.stoppedAtMs;
  const start = end - 600_000;
  const y = (pct: number) => height - ((Math.min(100, Math.max(30, pct)) - 30) / 70) * height;
  const x = (at: number) => (((at - start) / 600_000) * width).toFixed(1);
  const line = (pick: (s: RecorderSample) => number) => stop.samples.map((s) => `${x(s.atMs)},${y(pick(s)).toFixed(1)}`).join(' ');
  return { memory: line((s) => s.memoryPct), cpu: line((s) => s.cpuPct) };
}
