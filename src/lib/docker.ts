// Regras da tela Docker que não dependem do DOM: em que etapa o fluxo está, a seleção do prune e
// os textos dos modais (AC-39 a AC-43, AC-56).
import { writable } from 'svelte/store';
import {
  getDockerStatus,
  type CompactionResult,
  type DockerEngineState,
  type DockerStatus,
  type DockerTask,
  type PruneOptionId,
  type PruneOptionView,
} from './api';
import { formatBytes } from './format';
import { activeLanguage, t } from './i18n.svelte';

export type DockerStage = 'prune' | 'stop' | 'compact' | 'restart' | 'done';
export type RestartChoice = 'started' | 'left';

export const STAGE_ORDER: DockerStage[] = ['prune', 'stop', 'compact', 'restart', 'done'];

/** Última leitura do Docker (Painel e tela Docker). */
export const dockerStatus = writable<DockerStatus | null>(null);
/** Etapa em que o usuário está nesta sessão; `null` até a primeira leitura. */
export const dockerStage = writable<DockerStage | null>(null);
export const restartChoice = writable<RestartChoice | null>(null);

/** A leitura em andamento e o idioma em que foi pedida. */
let reading: { language: string; promise: Promise<DockerStatus> } | null = null;
/** Idioma em que a leitura guardada foi pedida: os avisos dela vêm escritos do backend. */
let statusLanguage: string | null = null;

/**
 * Lê o estado do Docker; leituras simultâneas no mesmo idioma compartilham a mesma chamada. Uma
 * resposta pedida antes de trocar o idioma não substitui a tela (AC-app-i18n-13).
 */
export function refreshDockerStatus(fresh: boolean): Promise<DockerStatus> {
  const language = activeLanguage();
  if (reading?.language !== language) {
    const promise = getDockerStatus(fresh).finally(() => {
      if (reading?.promise === promise) reading = null;
    });
    reading = { language, promise };
  }
  return reading.promise.then((status) => {
    if (language === activeLanguage()) {
      dockerStatus.set(status);
      statusLanguage = language;
    }
    return status;
  });
}

/** Esquece uma leitura feita em outro idioma: a tela espera a nova em vez de mostrar avisos no idioma anterior (AC-app-i18n-13). */
export function forgetStatusFromOtherLanguage(): void {
  if (statusLanguage !== null && statusLanguage !== activeLanguage()) {
    dockerStatus.set(null);
    statusLanguage = null;
  }
}

const TASK_STAGE: Record<DockerTask, DockerStage> = { pruning: 'prune', stopping: 'stop', compacting: 'compact', starting: 'restart' };

/** O Docker ou alguma distro WSL ainda roda: a compactação espera pelo passo 2. */
export function needsStop(status: DockerStatus): boolean {
  return status.engine === 'running' || status.engine === 'starting' || status.engine === 'unreachable' || status.runningDistros.length > 0;
}

/** Etapa ao abrir a tela pela primeira vez nesta sessão. */
export function initialStage(status: DockerStatus): DockerStage {
  if (status.task) return TASK_STAGE[status.task];
  if (status.lastCompaction?.status === 'done' || status.lastCompaction?.status === 'recovered') return 'restart';
  if (status.engine === 'running') return 'prune';
  if (needsStop(status)) return 'stop';
  return 'compact';
}

/** A etapa mostrada: a da sessão, corrigida pelo estado real (Docker parado por fora, ou reaberto). */
export function effectiveStage(stage: DockerStage, status: DockerStatus): DockerStage {
  if (status.task) return TASK_STAGE[status.task];
  if (stage === 'stop' && !needsStop(status)) return 'compact';
  if (stage === 'compact' && needsStop(status)) return 'stop';
  return stage;
}

export function stepClass(step: DockerStage, current: DockerStage): 'done' | 'cur' | 'locked' {
  const diff = STAGE_ORDER.indexOf(step) - STAGE_ORDER.indexOf(current);
  return diff < 0 ? 'done' : diff === 0 ? 'cur' : 'locked';
}

/** O modal do prune abre com as opções padrão marcadas (AC-39). */
export function defaultSelection(options: PruneOptionView[]): Set<PruneOptionId> {
  return new Set(options.filter((option) => option.isDefault).map((option) => option.id));
}

/** Estimativa da seleção; "todas as imagens sem uso" já inclui as órfãs. */
export function selectionBytes(options: PruneOptionView[], selected: Set<PruneOptionId>): number {
  return options
    .filter((option) => selected.has(option.id))
    .filter((option) => !(option.id === 'dangling-images' && selected.has('unused-images')))
    .reduce((total, option) => total + option.estimatedBytes, 0);
}

/** Containers parados e volumes anônimos juntos (AC-39). */
export function hasPairWarning(selected: Set<PruneOptionId>): boolean {
  return selected.has('stopped-containers') && selected.has('anonymous-volumes');
}

export function pruneTitle(bytes: number): string {
  return t('docker.prune.title', { size: formatBytes(bytes) });
}

export function pruneConsequence(): string {
  return t('docker.prune.consequence');
}

export function stopTitle(): string {
  return t('docker.stop.title');
}

/** A lista de containers é a real: o engine respondeu, ou o Docker Desktop está parado (nada roda). */
export function isContainerListKnown(engine: DockerEngineState): boolean {
  return engine === 'running' || engine === 'stopped' || engine === 'notInstalled';
}

/** `isListKnown`: o engine respondeu e a lista de containers é a real. */
export function stopConsequence(containers: string[], distros: string[], isListKnown = true): string {
  const who = !isListKnown
    ? t('docker.stop.who_unknown')
    : containers.length === 0
      ? t('docker.stop.who_none')
      : t('docker.stop.who_count', { count: containers.length });
  const wsl = distros.length === 0 ? t('docker.stop.wsl_all') : t('docker.stop.wsl_named', { distros: distros.join(', ') });
  return t('docker.stop.consequence', { who, wsl });
}

export function stopLabel(containers: string[]): string {
  if (containers.length === 0) return t('docker.stop.label_all');
  return t('docker.stop.label_count', { count: containers.length });
}

export function compactTitle(): string {
  return t('docker.compact.title');
}

export function compactConsequence(): string {
  return t('docker.compact.consequence');
}

/** Splits a translated text around its `{name}` slots, so markup (like <code>) can fill them. */
export function textSlots(text: string): { text: string; slot: string | null }[] {
  return text
    .split(/(\{[a-z0-9_]+\})/)
    .filter((part) => part !== '')
    .map((part) => (/^\{[a-z0-9_]+\}$/.test(part) ? { text: part, slot: part.slice(1, -1) } : { text: part, slot: null }));
}

/** Quanto o C: ganhou com a compactação. */
export function compactionGain(result: CompactionResult): number | null {
  if (result.beforeBytes === null || result.afterBytes === null) return null;
  return Math.max(0, result.beforeBytes - result.afterBytes);
}

export const METHOD_LABEL: Record<NonNullable<CompactionResult['method']>, string> = {
  optimizeVhd: 'Optimize-VHD -Mode Full',
  diskpart: 'diskpart compact vdisk',
};
