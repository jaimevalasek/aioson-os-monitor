// Limpeza automática do regenerável (CAP-auto-clean) na interface: se a opção está ligada (vem da
// leitura de pressão, que acompanha o interruptor na hora), os textos de "nada sai sem você" com e
// sem a exceção (AC-PG-54), o último lote automático e os incertos esperando revisão (AC-PG-55).
// Funções puras, testadas em `auto-clean.test.ts`.
import { derived } from 'svelte/store';
import type { BatchView, Candidate } from './api';
import { dayClock } from './away';
import { formatThreshold } from './format';
import { t } from './i18n.svelte';
import { pressureView } from './pressure';

/**
 * A limpeza automática está ligada. Antes da primeira leitura de pressão vale o padrão (ligada):
 * prometer "nada sai sem você" sem saber seria a promessa errada.
 */
export const autoCleanOn = derived(pressureView, (view) => view?.autoClean.enabled ?? true);

/** O que a limpeza automática espera agora, quando o cruzamento do aviso marcou uma. */
export const autoCleanWaiting = derived(pressureView, (view) => view?.autoClean.waiting ?? null);

/** Contexto da Revisão. */
export function reviewContext(on: boolean): string {
  return t(on ? 'review.context_auto_clean' : 'review.context_manual');
}

/** Nota da Revisão antes da primeira análise. */
export function reviewSafetyNote(on: boolean): string {
  return t(on ? 'review.safety_auto_clean' : 'review.safety_manual');
}

/** Regras de segurança em Configurações. */
export function settingsSafety(on: boolean): string {
  return t(on ? 'settings.safety_auto_clean' : 'settings.safety_manual');
}

/** Consequência de tirar um caminho protegido. */
export function unprotectConsequence(on: boolean): string {
  return t(on ? 'settings.protected.consequence_auto_clean' : 'settings.protected.consequence_manual');
}

/** Ajuda do interruptor e do widget: "Nos dois modos. Começa no aviso de 15 GB. …". */
export function autoCleanHelp(warningGb: number | null): string {
  return warningGb === null ? t('auto_clean.help_disk') : t('auto_clean.help_gb', { gb: formatThreshold(warningGb) });
}

/** Texto do widget sob o número. */
export function autoCleanWidgetNote(on: boolean, warningGb: number | null, waiting: string | null): string {
  if (!on) return t('auto_clean.note_off');
  if (waiting) return t('auto_clean.note_waiting', { waiting });
  return warningGb === null ? t('auto_clean.note_on_disk') : t('auto_clean.note_on_gb', { gb: formatThreshold(warningGb) });
}

export function isAutomatic(batch: BatchView): boolean {
  return batch.origin === 'automatic';
}

/** O lote automático mais recente do Histórico (que vem do mais novo ao mais antigo). */
export function lastAutoBatch(history: BatchView[]): BatchView | null {
  return history.find(isAutomatic) ?? null;
}

/** "hoje 02:14 · 41 itens": quando e quantos itens saíram. */
export function autoBatchLine(batch: BatchView, nowMs: number): string {
  const done = batch.items.filter((item) => item.status === 'done').length;
  return `${dayClock(batch.finishedAtMs ?? batch.confirmedAtMs, nowMs)} · ${t('common.items', { count: done })}`;
}

/** O Histórico filtrado num lote. */
export function historyHref(batch: BatchView): string {
  return `/history?batch=${encodeURIComponent(batch.id)}`;
}

/** Incertos esperando revisão: quantos e quanto somam. */
export function uncertainWaiting(candidates: Candidate[]): { count: number; bytes: number } {
  const uncertain = candidates.filter((candidate) => candidate.category === 'uncertain');
  return { count: uncertain.length, bytes: uncertain.reduce((sum, candidate) => sum + candidate.sizeBytes, 0) };
}

/** Rótulo do gatilho no Histórico para o lote automático. */
export const AUTO_TRIGGER_LABEL = {
  get manual() {
    return t('auto_clean.trigger.manual');
  },
  get warning() {
    return t('auto_clean.trigger.warning');
  },
  get critical() {
    return t('auto_clean.trigger.critical');
  },
};
