// Textos e contas da quarentena (CAP-quarantine) para a tela Quarentena, o widget do Painel, o modal
// do lote e o Histórico. Funções puras, testadas em `quarantine.test.ts`.
import type { QuarantineEventKind, QuarantineItem, QuarantineView, RestoreReport } from './api';
import { DAY_MS, displayPath, formatBytes } from './format';
import { t } from './i18n.svelte';

/** Data `11/12/2026` no formato do idioma (as telas da quarentena a importam daqui). */
export { formatDate } from './format';

/** Dia do calendário local de um instante, contado em dias (meia-noite em UTC, sem efeito de horário de verão). */
function calendarDay(atMs: number): number {
  const date = new Date(atMs);
  return Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / DAY_MS;
}

/**
 * Dias de calendário até a data de expiração (a mesma data que a tela mostra ao lado): movido hoje
 * com 7 dias de retenção dá 7; vence hoje ou já venceu dá 0.
 */
export function daysLeft(expiresAtMs: number, nowMs: number): number {
  return Math.max(0, calendarDay(expiresAtMs) - calendarDay(nowMs));
}

/** Letra do drive de uma pasta: `D:`. */
export function driveLabel(dir: string): string {
  const match = /^([A-Za-z]):/.exec(dir);
  return match ? `${match[1].toUpperCase()}:` : dir;
}

/** Chip da expiração: `em 6 dias`, `hoje`, `não expira` (item preso por falha). */
export function expiryText(item: QuarantineItem, nowMs: number): string {
  if (item.state === 'held') return t('quarantine.expiry.never');
  const days = daysLeft(item.expiresAtMs, nowMs);
  if (days === 0) return item.isAvailable ? t('format.today') : t('quarantine.expiry.overdue', { drive: driveLabel(item.root) });
  return t('quarantine.expiry.in_days', { count: days });
}

/** Tom do chip: perto de expirar fica em alerta; item preso, em perigo. */
export function expiryTone(item: QuarantineItem, nowMs: number): '' | 'warn' | 'crit' {
  if (item.state === 'held') return 'crit';
  return daysLeft(item.expiresAtMs, nowMs) <= 2 ? 'warn' : '';
}

/** Nome curto do item para o título do modal: a última parte do caminho original. */
export function itemName(item: Pick<QuarantineItem, 'path'>): string {
  const parts = displayPath(item.path).split('\\').filter(Boolean);
  return parts[parts.length - 1] ?? item.path;
}

export function restoreTitle(item: QuarantineItem): string {
  return t('quarantine.restore_title', { name: itemName(item) });
}

export function restoreConsequence(item: QuarantineItem): string {
  return t('quarantine.restore_consequence', { path: displayPath(item.path), size: formatBytes(item.sizeBytes) });
}

export function purgeTitle(item: QuarantineItem): string {
  return t('quarantine.purge_title', { name: itemName(item) });
}

export function purgeConsequence(item: QuarantineItem, nowMs: number): string {
  const drive = driveLabel(item.root);
  const days = daysLeft(item.expiresAtMs, nowMs);
  if (item.state === 'held' || days === 0) return t('quarantine.purge_now', { drive });
  return t('quarantine.purge_early', { drive, count: days });
}

/** Aviso depois de "Restaurar": o que voltou, os conflitos e as falhas. */
export function restoreMessage(report: RestoreReport): { message: string; tone: 'info' | 'alert' } {
  if (report.isComplete && report.failures.length === 0) return { message: t('quarantine.restore.done'), tone: 'info' };
  const parts = [t('quarantine.restore.files_back', { count: report.restoredFiles })];
  if (report.conflicts.length > 0) parts.push(t('quarantine.restore.conflicts', { count: report.conflicts.length }));
  if (report.failures.length > 0) parts.push(t('quarantine.restore.failures', { count: report.failures.length, first: report.failures[0] }));
  return { message: `${parts.join('; ')}.`, tone: 'alert' };
}

export interface QuarantineSummary {
  count: number;
  bytes: number;
  /** `O próximo expira em 2 dias.` ou `Vazia.` */
  nextText: string;
}

/** Widget do Painel: há algo para restaurar antes de expirar. */
export function quarantineSummary(view: QuarantineView | null, nowMs: number): QuarantineSummary {
  const items = view?.items ?? [];
  const bytes = items.reduce((total, item) => total + item.sizeBytes, 0);
  if (items.length === 0) return { count: 0, bytes: 0, nextText: t('quarantine.summary.empty') };
  const expiring = items.filter((item) => item.state === 'active');
  if (expiring.length === 0) return { count: items.length, bytes, nextText: t('quarantine.summary.none_expiring') };
  const next = Math.min(...expiring.map((item) => daysLeft(item.expiresAtMs, nowMs)));
  const when = next === 0 ? t('format.today') : t('quarantine.expiry.in_days', { count: next });
  return { count: items.length, bytes, nextText: t('quarantine.summary.next', { when }) };
}

/** Saída da quarentena no Histórico, no idioma em uso (getters: acompanham a troca). */
export const QUARANTINE_EVENT_LABEL: Record<QuarantineEventKind, string> = {
  get restored() {
    return t('quarantine.event.restored');
  },
  get partlyRestored() {
    return t('quarantine.event.partly_restored');
  },
  get purged() {
    return t('quarantine.event.purged');
  },
  get expired() {
    return t('quarantine.event.expired');
  },
};
