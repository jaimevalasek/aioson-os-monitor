import { afterEach, describe, expect, it } from 'vitest';
import type { CompactionResult, DockerStatus, PruneOptionView } from './api';
import {
  compactConsequence,
  compactionGain,
  compactTitle,
  defaultSelection,
  effectiveStage,
  hasPairWarning,
  initialStage,
  isContainerListKnown,
  pruneConsequence,
  pruneTitle,
  selectionBytes,
  stepClass,
  stopConsequence,
  stopLabel,
  stopTitle,
  textSlots,
} from './docker';
import { applyLanguage } from './i18n.svelte';

const GB = 1024 ** 3;

function option(id: PruneOptionView['id'], estimatedBytes: number, isDefault: boolean): PruneOptionView {
  return { id, label: id, hint: '', estimatedBytes, isDefault, warning: isDefault ? null : 'aviso', command: `docker ${id}` };
}

const OPTIONS: PruneOptionView[] = [
  option('build-cache', 15 * GB, true),
  option('dangling-images', 1 * GB, true),
  option('unused-images', 20 * GB, false),
  option('stopped-containers', 0.5 * GB, false),
  option('anonymous-volumes', 0.25 * GB, false),
];

function dockerStatusFixture(overrides: Partial<DockerStatus> = {}): DockerStatus {
  return {
    engine: 'running',
    engineNote: null,
    desktopVersion: '4.88.1',
    moveNeedsUpdate: true,
    context: { name: 'desktop-linux', endpoint: 'npipe:////./pipe/dockerDesktopLinuxEngine' },
    pruneBlocked: null,
    disk: { path: String.raw`C:\WSL\DockerDesktopData\disk\docker_data.vhdx`, sizeBytes: 118 * GB, isOnC: true, source: 'settings' },
    usage: {
      images: { sizeBytes: 32 * GB, reclaimableBytes: 20 * GB, count: 49, active: 7 },
      buildCache: { sizeBytes: 44 * GB, reclaimableBytes: 15 * GB, count: 391, active: 9 },
      containers: { sizeBytes: 1 * GB, reclaimableBytes: 0.5 * GB, count: 18, active: 8 },
      volumes: { sizeBytes: 26 * GB, reclaimableBytes: 3 * GB, count: 42, active: 9 },
    },
    pruneOptions: OPTIONS,
    pairWarning: 'Containers parados e volumes anônimos juntos: dados de bancos criados sem volume nomeado se perdem.',
    runningContainers: ['aioson-postgres', 'aioson-redis'],
    distros: [],
    runningDistros: ['Ubuntu', 'docker-desktop'],
    compactBlocked: 'Pare o Docker no passo 2 antes de compactar.',
    readAtMs: Date.now(),
    task: null,
    lastPrune: null,
    lastCompaction: null,
    ...overrides,
  };
}

function compaction(overrides: Partial<CompactionResult> = {}): CompactionResult {
  return {
    path: String.raw`C:\WSL\DockerDesktopData\disk\docker_data.vhdx`,
    status: 'done',
    beforeBytes: 118 * GB,
    afterBytes: 80 * GB,
    method: 'optimizeVhd',
    isDetached: true,
    error: null,
    startedAtMs: 1,
    finishedAtMs: 2,
    ...overrides,
  };
}

const STOPPED: Partial<DockerStatus> = { engine: 'stopped', runningDistros: [], runningContainers: [], compactBlocked: null };

describe('Docker flow stages', () => {
  it('AC-38 starts at the prune with Docker running, at the stop with only WSL running, at the compaction with everything stopped', () => {
    expect(initialStage(dockerStatusFixture())).toBe('prune');
    expect(initialStage(dockerStatusFixture({ engine: 'stopped', runningDistros: ['Ubuntu'] }))).toBe('stop');
    expect(initialStage(dockerStatusFixture({ engine: 'unreachable', runningDistros: [] }))).toBe('stop');
    expect(initialStage(dockerStatusFixture(STOPPED))).toBe('compact');
    expect(initialStage(dockerStatusFixture({ ...STOPPED, lastCompaction: compaction({ status: 'recovered' }) }))).toBe('restart');
    expect(initialStage(dockerStatusFixture({ task: 'compacting' }))).toBe('compact');
  });

  it('AC-41 the compaction step goes back to the stop when Docker or WSL runs again', () => {
    expect(effectiveStage('compact', dockerStatusFixture())).toBe('stop');
    expect(effectiveStage('stop', dockerStatusFixture(STOPPED))).toBe('compact');
    expect(effectiveStage('restart', dockerStatusFixture({ task: 'starting' }))).toBe('restart');
    expect(effectiveStage('prune', dockerStatusFixture({ task: 'stopping' }))).toBe('stop');
  });

  it('marks earlier steps done and later ones locked', () => {
    expect(['prune', 'stop', 'compact', 'restart'].map((s) => stepClass(s as never, 'compact'))).toEqual(['done', 'done', 'cur', 'locked']);
  });
});

describe('Docker prune selection', () => {
  it('AC-39 opens with the unused build cache and the dangling images checked, the rest unchecked', () => {
    expect([...defaultSelection(OPTIONS)]).toEqual(['build-cache', 'dangling-images']);
  });

  it('AC-39 does not count the dangling images twice when all unused images are checked', () => {
    expect(selectionBytes(OPTIONS, new Set(['build-cache', 'dangling-images']))).toBe(16 * GB);
    expect(selectionBytes(OPTIONS, new Set(['dangling-images', 'unused-images']))).toBe(20 * GB);
  });

  it('AC-39 warns only when stopped containers and anonymous volumes are checked together', () => {
    expect(hasPairWarning(new Set(['stopped-containers']))).toBe(false);
    expect(hasPairWarning(new Set(['stopped-containers', 'anonymous-volumes']))).toBe(true);
  });
});

describe('Docker modal copy', () => {
  it('AC-40 the stop modal says every WSL distro stops and that nothing is deleted', () => {
    const text = stopConsequence(['db', 'web'], ['Ubuntu', 'docker-desktop']);
    expect(text).toContain('2 containers vão parar');
    expect(text).toContain('todas as distros WSL também param (Ubuntu, docker-desktop)');
    expect(text).toContain('Nada é apagado');
    expect(stopLabel(['db', 'web'])).toBe('Parar 2 containers');
    expect(stopLabel([])).toBe('Parar o Docker e o WSL');
  });

  it('AC-41 the gain is the size before minus the size after', () => {
    expect(compactionGain(compaction())).toBe(38 * GB);
    expect(compactionGain(compaction({ afterBytes: null }))).toBeNull();
  });
});

describe('Docker stop modal with an engine that does not answer', () => {
  it('AC-40 never claims no container runs when the list could not be read', () => {
    const text = stopConsequence([], ['docker-desktop'], false);
    expect(text).not.toContain('Nenhum container');
    expect(text).toContain('o engine não respondeu para listá-los');
  });

  it('AC-40 the list is known when the engine answered or Docker Desktop is stopped, unknown while it does not answer or is starting', () => {
    expect(isContainerListKnown('running')).toBe(true);
    expect(isContainerListKnown('stopped')).toBe(true);
    expect(isContainerListKnown('notInstalled')).toBe(true);
    expect(isContainerListKnown('unreachable')).toBe(false);
    expect(isContainerListKnown('starting')).toBe(false);
  });
});

describe('AC-app-i18n-06 Docker modal copy in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('the stop, prune and compact modals read in English, with plurals', () => {
    applyLanguage('en');
    expect(stopConsequence(['db', 'web'], ['Ubuntu'])).toBe(
      '2 containers will stop, and all WSL distros stop too (Ubuntu). Nothing is deleted: they come back when you restart Docker in step 4.',
    );
    expect(stopConsequence(['db'], [])).toContain('1 container will stop, and all WSL distros stop too.');
    expect(stopConsequence([], ['docker-desktop'], false)).toContain('the engine did not answer to list them');
    expect(stopLabel(['db'])).toBe('Stop 1 container');
    expect(stopLabel([])).toBe('Stop Docker and WSL');
    expect(stopTitle()).toBe('Stop Docker and WSL now?');
    expect(pruneTitle(0)).toMatch(/^Clean .+ inside Docker\?$/);
    expect(pruneConsequence()).toContain('This cannot be undone');
    expect(compactTitle()).toBe("Compact Docker's virtual disk?");
    expect(compactConsequence()).toContain('Windows will ask for administrator permission');
  });

  it('switching back to pt-BR brings the Portuguese copy back', () => {
    applyLanguage('en');
    applyLanguage('pt-BR');
    expect(stopLabel(['db', 'web'])).toBe('Parar 2 containers');
  });

  it('textSlots splits a text around its slots so markup can fill them', () => {
    expect(textSlots('Open {path} now.')).toEqual([
      { text: 'Open ', slot: null },
      { text: '{path}', slot: 'path' },
      { text: ' now.', slot: null },
    ]);
  });
});
