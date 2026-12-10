// Modo ausente (CAP-away-mode): tipos do backend (`pressure::away`, `pressure::away_report`),
// comandos, as lojas do modal e da última parada, e os textos da faixa, do modal, do resumo da
// volta e do relatório da ausência.
import { invoke } from '@tauri-apps/api/core';
import { writable } from 'svelte/store';
import { formatClock, formatDayMonth } from './format';
import { t } from './i18n.svelte';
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
  type StaleKind,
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
  /** Tipo da marca de um encerramento do degrau 3; o backend o completa nas linhas antigas. */
  staleKind?: StaleKind | null;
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
    showToast(t('away.toast.off'));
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
  {
    id: 'untilReturn',
    get label() {
      return t('away.duration.until_return');
    },
    ms: null,
  },
];

/** Texts read at access time, so a language switch shows the new language (array-compatible). */
function liveTexts(keys: string[]): readonly string[] {
  return Object.defineProperties(
    [] as string[],
    Object.fromEntries(keys.map((key, index) => [index, { get: () => t(key), enumerable: true }])),
  );
}

/** O que o app pode fazer no modo ausente (AC-PG-35, AC-PG-36). */
export const AWAY_CAN = liveTexts(['away.can.brake', 'away.can.kill_stale', 'away.can.emergency', 'away.can.clean']);

/** "até 07:30" ou "até você voltar". */
export function awayUntilText(away: Pick<AwayView, 'untilMs'>): string {
  return away.untilMs === null ? t('away.until.return') : t('away.until.clock', { clock: formatClock(away.untilMs) });
}

/** O fim que a duração escolhida marca, para o modal. */
export function untilPreview(duration: AwayDuration, nowMs: number): string {
  const ms = DURATIONS.find((d) => d.id === duration)?.ms ?? null;
  return ms === null ? t('away.preview.return') : t('away.preview.clock', { clock: formatClock(nowMs + ms) });
}

/** Toast after turning the mode on from the modal. */
export function awayOnToast(away: Pick<AwayView, 'untilMs'> | null): string {
  return away ? t('away.toast.on_until', { until: awayUntilText(away) }) : t('away.toast.on');
}

/** Toast after "Manter ligado" in the return summary. */
export function awayKeptToast(away: Pick<AwayView, 'untilMs'>): string {
  return t('away.toast.kept', { until: awayUntilText(away) });
}

// ---------- relatório ----------

const DAY_MS = 86_400_000;

/** "hoje 07:30", "ontem 23:10" ou "02/12 23:10". */
export function dayClock(atMs: number, nowMs: number): string {
  const day = (ms: number) => new Date(ms).toDateString();
  if (day(atMs) === day(nowMs)) return t('format.day_clock_today', { clock: formatClock(atMs) });
  if (day(atMs) === day(nowMs - DAY_MS)) return t('format.day_clock_yesterday', { clock: formatClock(atMs) });
  return `${formatDayMonth(atMs)} ${formatClock(atMs)}`;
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
  if (!session) return t('away.period.none');
  const end = report.periodEndMs ?? nowMs;
  const how = t(session.endedBy === 'owner' ? 'away.period.ended_by_owner' : session.endedBy === 'duration' ? 'away.period.ended_by_duration' : 'away.period.still_on');
  return t('away.period.line', {
    start: dayClock(session.startedAtMs, nowMs),
    end: dayClock(end, nowMs),
    span: spanText(end - session.startedAtMs),
    how,
  });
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
  if (row.metric === 'cpu' && row.cpuBeforePct !== null) return t('away.metric.cpu', { pct: formatPct(row.cpuBeforePct) });
  if (row.memoryBeforePct !== null) return t('away.metric.memory', { pct: formatPct(row.memoryBeforePct) });
  return row.reason ?? '';
}

function afterText(row: AuditRow): string {
  return row.memoryAfterPct !== null ? ` ${t('away.metric.memory_after', { pct: formatPct(row.memoryAfterPct) })}` : '';
}

function freedText(row: AuditRow): string {
  return row.freedBytes ? t('away.result.freed', { gb: formatGb(row.freedBytes) }) : t('away.result.killed');
}

/** O rótulo sai do código da marca, nunca do motivo, que segue o idioma (RULE-app-i18n-07). */
function killLabel(staleKind: StaleKind | null | undefined): string {
  return t(staleKind ? `away.kill.${staleKind}` : 'away.kill.plain');
}

/** Uma linha da linha do tempo: hora, degrau, ação, alvo, motivo e resultado (AC-PG-39). */
export function timelineEntry(row: AuditRow): TimelineEntry {
  const target = row.project ? `${row.tree} · ${row.project}` : row.tree;
  const reason = row.reason ?? '';
  const base = { atMs: row.atMs, target, isProblem: false };
  const by = row.decidedBy === 'owner' ? ` · ${t('away.by.owner')}` : row.decidedBy === 'ai' ? ` · ${t('away.by.ai')}` : '';
  const action = (key: string) => t(`away.action.${key}`);
  const result = (key: string) => t(`away.result.${key}`);
  switch (row.action) {
    case 'brake':
      return { ...base, step: '1', action: `${action('brake')}${by}`, why: metricText(row), result: result('brake') };
    case 'brakeRefused':
      return { ...base, step: '1', action: action('brake_refused'), why: metricText(row), result: reason, isProblem: true };
    case 'release':
      return { ...base, step: '1', action: `${action('release')}${by}`, why: reason, result: `${result('release')}${afterText(row)}` };
    case 'pause':
      return { ...base, step: '2', action: `${action('pause')}${by}`, why: metricText(row), result: reason || result('paused') };
    case 'resume':
      return { ...base, step: '2', action: `${action('resume')}${by}`, why: reason, result: result('resumed') };
    case 'kill':
      return { ...base, step: '3', action: `${killLabel(row.staleKind)}${by}`, why: reason || metricText(row), result: freedText(row) };
    case 'killRefused':
      return { ...base, step: '3', action: action('kill_refused'), why: metricText(row), result: reason, isProblem: true };
    case 'emergencyKill':
      return { ...base, step: '4', action: action('emergency'), why: metricText(row), result: `${freedText(row)}${afterText(row)}` };
    case 'emergencySkip':
      return { ...base, step: '4', action: action('emergency_skip'), why: metricText(row), result: reason };
    case 'emergencyRefused':
      return { ...base, step: '4', action: action('emergency_refused'), why: metricText(row), result: reason, isProblem: true };
    case 'emergencyLimit':
      return { ...base, target: '—', step: '4', action: action('emergency_limit'), why: reason, result: result('emergency_limit'), isProblem: true };
    case 'cpuCap':
      return { ...base, step: '4', action: action('cpu_cap'), why: metricText(row), result: reason || result('cpu_cap') };
    case 'cpuCapRefused':
      return { ...base, step: '4', action: action('cpu_cap_refused'), why: metricText(row), result: reason, isProblem: true };
    case 'cpuUncap':
      return { ...base, step: '4', action: `${action('cpu_uncap')}${by}`, why: reason, result: result('cpu_uncap') };
    default:
      return { ...base, step: '', action: row.action, why: metricText(row), result: reason };
  }
}

/** Uma parada inesperada na linha do tempo. */
export function stopEntry(stop: AwayStop): TimelineEntry {
  return {
    atMs: stop.stoppedAtMs,
    step: '',
    action: t(stop.kind === 'windows' ? 'away.stop.windows' : 'away.stop.app'),
    target: '—',
    why: t('away.stop.why', { pct: formatPct(stop.peakMemoryPct) }),
    result: t('away.stop.result', { clock: formatClock(stop.resumedAtMs) }),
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
    items.push({
      title: t('away.pending.not_delivered', { tree: notice.tree, project: notice.project }),
      body: noticeStateText(notice),
      href: '/settings/pressure',
      linkLabel: t('away.pending.see_notice'),
    });
  }
  if (report.uncertain && report.uncertain.count > 0) {
    items.push({
      title: t('away.pending.uncertain', { count: report.uncertain.count }),
      body: t('away.pending.uncertain_body', { gb: formatGb(report.uncertain.bytes) }),
      href: '/review',
      linkLabel: t('away.pending.review'),
    });
  }
  return items;
}

/** "Enquanto você estava fora": as quatro contagens do resumo da volta (AC-PG-38). */
export function returnRows(report: AwayReport): { label: string; value: string; tone?: string }[] {
  const pending = pendingItems(report).length;
  return [
    { label: t('away.return.episodes'), value: String(report.session?.episodes ?? 0) },
    { label: t('away.return.actions'), value: String(report.rows.length) },
    { label: t('away.return.crashes'), value: String(report.crashes), tone: report.crashes === 0 ? 'ok-ink' : 'crit-ink' },
    { label: t('away.return.waiting'), value: pending === 0 ? t('away.return.nothing') : t('away.return.pending', { count: pending }) },
  ];
}

// ---------- antes da última parada ----------

/** A frase do gravador antes da parada: quem parou, quando e como a memória andou. */
export function stopSummary(stop: LastStop): string {
  const who = t(stop.kind === 'windows' ? 'away.last_stop.windows' : 'away.last_stop.app', { clock: formatClock(stop.stoppedAtMs) });
  const first = stop.samples[0];
  const memory = first
    ? ` ${t('away.last_stop.memory', {
        from: formatPct(first.memoryPct),
        to: formatPct(stop.samples[stop.samples.length - 1].memoryPct),
        peak: formatPct(stop.peak.memoryPct),
        clock: formatClock(stop.peak.atMs),
      })}`
    : '';
  return `${who}.${memory}`;
}

/** "cargo build · aioson-play 9,4 GB · playwright test · aioson-os-monitor 3,8 GB". */
export function peakText(stop: LastStop): string {
  return stop.peak.top.length === 0 ? t('away.last_stop.no_peak_tree') : stop.peak.top.map((top) => `${top.label} ${formatGb(top.memoryBytes)}`).join(' · ');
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
