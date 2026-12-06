// Limpeza automática do regenerável (CAP-auto-clean) na interface: se a opção está ligada (vem da
// leitura de pressão, que acompanha o interruptor na hora), os textos de "nada sai sem você" com e
// sem a exceção (AC-PG-54), o último lote automático e os incertos esperando revisão (AC-PG-55).
// Funções puras, testadas em `auto-clean.test.ts`.
import { derived } from 'svelte/store';
import type { BatchView, Candidate } from './api';
import { dayClock } from './away';
import { plural } from './batch';
import { formatThreshold } from './format';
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
  return on ? 'revisão · só o regenerável livre sai sozinho' : 'revisão · nada sai sem você';
}

/** Nota da Revisão antes da primeira análise. */
export function reviewSafetyNote(on: boolean): string {
  return on
    ? 'Só o regenerável que nada está usando sai sozinho, no aviso de disco; o resto espera a sua confirmação.'
    : 'Nada sai do C: sem a sua confirmação.';
}

/** Regras de segurança em Configurações. */
export function settingsSafety(on: boolean): string {
  return on
    ? 'Tudo aqui é seu. As regras de segurança (nada sai sem confirmação, exceto o regenerável livre na limpeza automática; a IA nunca apaga) não têm chave para desligar.'
    : 'Tudo aqui é seu. As regras de segurança (nada sai sem confirmação, a IA nunca apaga) não têm chave para desligar.';
}

/** Consequência de tirar um caminho protegido. */
export function unprotectConsequence(on: boolean): string {
  return on
    ? 'Itens nesse caminho voltam a aparecer na revisão com a categoria da regra. Só o regenerável livre sai sozinho no aviso de disco; o resto espera você confirmar um lote, e dá para proteger de novo.'
    : 'Itens nesse caminho voltam a aparecer na revisão com a categoria da regra. Nada é apagado sem você confirmar um lote, e dá para proteger de novo.';
}

/** Ajuda do interruptor e do widget: "Nos dois modos. Começa no aviso de 15 GB. …". */
export function autoCleanHelp(warningGb: number | null): string {
  const start = warningGb === null ? 'Começa no aviso de disco' : `Começa no aviso de ${formatThreshold(warningGb)} GB`;
  return `Nos dois modos. ${start}. Incertos e protegidos continuam com você.`;
}

/** Texto do widget sob o número. */
export function autoCleanWidgetNote(on: boolean, warningGb: number | null, waiting: string | null): string {
  if (!on) return 'Desligada: nada sai sem a sua confirmação.';
  if (waiting) return `Ligada, ${waiting}.`;
  const start = warningGb === null ? 'no aviso de disco' : `no aviso de ${formatThreshold(warningGb)} GB`;
  return `Ligada nos dois modos. Começa ${start} e espera a pressão de memória passar.`;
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
  return `${dayClock(batch.finishedAtMs ?? batch.confirmedAtMs, nowMs)} · ${plural(done, 'item', 'itens')}`;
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
  manual: 'limpeza automática · automático',
  warning: 'limpeza automática no aviso · automático',
  critical: 'limpeza automática no crítico · automático',
} as const;
