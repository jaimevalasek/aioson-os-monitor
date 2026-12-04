// Textos e contas da quarentena (CAP-quarantine) para a tela Quarentena, o widget do Painel, o modal
// do lote e o Histórico. Funções puras, testadas em `quarantine.test.ts`.
import type { QuarantineEventKind, QuarantineItem, QuarantineView, RestoreReport } from './api';
import { plural } from './batch';
import { DAY_MS, displayPath, formatBytes } from './format';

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

/** Data `11/12/2026`. */
export function formatDate(atMs: number): string {
  return new Date(atMs).toLocaleDateString('pt-BR');
}

/** Letra do drive de uma pasta: `D:`. */
export function driveLabel(dir: string): string {
  const match = /^([A-Za-z]):/.exec(dir);
  return match ? `${match[1].toUpperCase()}:` : dir;
}

/** Chip da expiração: `em 6 dias`, `hoje`, `não expira` (item preso por falha). */
export function expiryText(item: QuarantineItem, nowMs: number): string {
  if (item.state === 'held') return 'não expira';
  const days = daysLeft(item.expiresAtMs, nowMs);
  if (days === 0) return item.isAvailable ? 'hoje' : `vencido · espera o ${driveLabel(item.root)}`;
  return days === 1 ? 'em 1 dia' : `em ${days} dias`;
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
  return `Restaurar ${itemName(item)} para o C:?`;
}

export function restoreConsequence(item: QuarantineItem): string {
  return `O item volta para ${displayPath(item.path)} e ocupa de novo ${formatBytes(item.sizeBytes)} no C:. Se já existir algo nesse caminho, nada é sobrescrito.`;
}

export function purgeTitle(item: QuarantineItem): string {
  return `Apagar ${itemName(item)} de vez?`;
}

export function purgeConsequence(item: QuarantineItem, nowMs: number): string {
  const drive = driveLabel(item.root);
  const days = daysLeft(item.expiresAtMs, nowMs);
  if (item.state === 'held' || days === 0) return `Sai do ${drive} agora. Não dá para desfazer.`;
  return `Sai do ${drive} agora, sem esperar ${days === 1 ? 'o 1 dia que falta' : `os ${days} dias que faltam`}. Não dá para desfazer.`;
}

/** Aviso depois de "Restaurar": o que voltou, os conflitos e as falhas. */
export function restoreMessage(report: RestoreReport): { message: string; tone: 'info' | 'alert' } {
  if (report.isComplete && report.failures.length === 0) return { message: 'Restaurado para o caminho original.', tone: 'info' };
  const parts = [`${plural(report.restoredFiles, 'arquivo voltou', 'arquivos voltaram')} para o lugar`];
  if (report.conflicts.length > 0) {
    parts.push(
      `${plural(report.conflicts.length, 'conflito ficou', 'conflitos ficaram')} na quarentena porque já existe algo no caminho original`,
    );
  }
  if (report.failures.length > 0) parts.push(`${plural(report.failures.length, 'falha', 'falhas')}: ${report.failures[0]}`);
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
  if (items.length === 0) return { count: 0, bytes: 0, nextText: 'Vazia.' };
  const expiring = items.filter((item) => item.state === 'active');
  if (expiring.length === 0) return { count: items.length, bytes, nextText: 'Nenhum item expira: a limpeza falhou no meio.' };
  const next = Math.min(...expiring.map((item) => daysLeft(item.expiresAtMs, nowMs)));
  const when = next === 0 ? 'hoje' : next === 1 ? 'em 1 dia' : `em ${next} dias`;
  return { count: items.length, bytes, nextText: `O próximo expira ${when}.` };
}

export const QUARANTINE_EVENT_LABEL: Record<QuarantineEventKind, string> = {
  restored: 'restaurado',
  partlyRestored: 'restaurado em parte',
  purged: 'apagado agora',
  expired: 'expirou',
};
