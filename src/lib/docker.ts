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

export type DockerStage = 'prune' | 'stop' | 'compact' | 'restart' | 'done';
export type RestartChoice = 'started' | 'left';

export const STAGE_ORDER: DockerStage[] = ['prune', 'stop', 'compact', 'restart', 'done'];

/** Última leitura do Docker (Painel e tela Docker). */
export const dockerStatus = writable<DockerStatus | null>(null);
/** Etapa em que o usuário está nesta sessão; `null` até a primeira leitura. */
export const dockerStage = writable<DockerStage | null>(null);
export const restartChoice = writable<RestartChoice | null>(null);

let reading: Promise<DockerStatus> | null = null;

/** Lê o estado do Docker; leituras simultâneas compartilham a mesma chamada. */
export function refreshDockerStatus(fresh: boolean): Promise<DockerStatus> {
  reading ??= getDockerStatus(fresh).finally(() => {
    reading = null;
  });
  return reading.then((status) => {
    dockerStatus.set(status);
    return status;
  });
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
  return `Limpar ${formatBytes(bytes)} dentro do Docker?`;
}

export const PRUNE_CONSEQUENCE =
  'Não dá para desfazer: o que sair volta só baixando ou buildando de novo. O C: só muda depois da compactação no passo 3.';

export const STOP_TITLE = 'Parar o Docker e o WSL agora?';

/** A lista de containers é a real: o engine respondeu, ou o Docker Desktop está parado (nada roda). */
export function isContainerListKnown(engine: DockerEngineState): boolean {
  return engine === 'running' || engine === 'stopped' || engine === 'notInstalled';
}

/** `isListKnown`: o engine respondeu e a lista de containers é a real. */
export function stopConsequence(containers: string[], distros: string[], isListKnown = true): string {
  const who = !isListKnown
    ? 'Os containers que estiverem rodando param (o engine não respondeu para listá-los)'
    : containers.length === 0
      ? 'Nenhum container está rodando'
      : `${containers.length} ${containers.length === 1 ? 'container vai parar' : 'containers vão parar'}`;
  const wsl = distros.length === 0 ? 'todas as distros WSL também param' : `todas as distros WSL também param (${distros.join(', ')})`;
  return `${who}, e ${wsl}. Nada é apagado: eles voltam quando você reiniciar o Docker no passo 4.`;
}

export function stopLabel(containers: string[]): string {
  if (containers.length === 0) return 'Parar o Docker e o WSL';
  return `Parar ${containers.length} ${containers.length === 1 ? 'container' : 'containers'}`;
}

export const COMPACT_TITLE = 'Compactar o disco virtual do Docker?';
export const COMPACT_CONSEQUENCE =
  'Os dados ficam; só o arquivo encolhe. O Windows vai pedir permissão de administrador e a compactação não pode ser interrompida no meio.';

/** Quanto o C: ganhou com a compactação. */
export function compactionGain(result: CompactionResult): number | null {
  if (result.beforeBytes === null || result.afterBytes === null) return null;
  return Math.max(0, result.beforeBytes - result.afterBytes);
}

export const METHOD_LABEL: Record<NonNullable<CompactionResult['method']>, string> = {
  optimizeVhd: 'Optimize-VHD -Mode Full',
  diskpart: 'diskpart compact vdisk',
};
