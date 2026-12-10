// AC-PG-01, AC-PG-31, AC-PG-32, AC-PG-33, AC-PG-48: lojas de pressão alimentadas pelo backend,
// gravador de 10 min, escada em repouso e textos de estado.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const listeners = new Map<string, (event: { payload: unknown }) => void>();
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    listeners.set(name, handler);
    return () => listeners.delete(name);
  }),
}));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import {
  RECORDER_WINDOW_MS,
  STATUS_EVENT,
  appendHistory,
  cpuNote,
  formatAge,
  formatGrowth,
  memoryNote,
  memorySourceText,
  memoryStateLabel,
  MEMORY_STATE_LABEL,
  heavyOutside,
  outsideLabel,
  pressureHistory,
  pressureView,
  startPressureState,
  treeWhy,
} from './pressure';
import { ladderSteps } from './pressure-ladder';
import { applyLanguage } from './i18n.svelte';

import { ladder, tree, view } from './pressure.fixtures';

beforeEach(() => {
  pressureView.set(null);
  pressureHistory.set([]);
  listeners.clear();
});

describe('AC-PG-30 AC-PG-31 AC-PG-32 memory source (QA-F1)', () => {
  // Definições: a memória é o maior entre a física e a confirmada; a tela diz qual vale e mostra a outra.
  it('names the committed memory when it is the higher one, with the physical next to it', () => {
    expect(memorySourceText({ physicalPct: 68.6, commitPct: 75.9 })).toBe('confirmada (física 69%)');
  });

  it('names the physical memory when it is the higher one, with the committed next to it', () => {
    expect(memorySourceText({ physicalPct: 62, commitPct: 40 })).toBe('física (confirmada 40%)');
  });

  it('on a tie names the physical memory, the one Task Manager shows in Processes', () => {
    expect(memorySourceText({ physicalPct: 80, commitPct: 80 })).toBe('física (confirmada 80%)');
  });
});

describe('AC-PG-48 flight recorder in the interface', () => {
  it('appends each new reading and drops what is older than 10 min', () => {
    const old = { atMs: 1_000_000 - RECORDER_WINDOW_MS - 2_000, memoryPct: 50, cpuPct: 10 };
    const kept = { atMs: 1_000_000 - RECORDER_WINDOW_MS, memoryPct: 55, cpuPct: 12 };
    const next = appendHistory([old, kept], view());
    expect(next).toEqual([kept, { atMs: 1_000_000, memoryPct: 62, cpuPct: 34 }]);
  });

  it('ignores a repeated reading and a reading without memory', () => {
    const history = [{ atMs: 1_000_000, memoryPct: 62, cpuPct: 34 }];
    expect(appendHistory(history, view())).toBe(history);
    expect(appendHistory([], view({ sample: null, sampleError: 'negado', readAtMs: 1_002_000 }))).toEqual([]);
  });
});

describe('AC-PG-01 pressure state from the backend', () => {
  it('loads the recorder and the latest reading, then follows the 2 s event', async () => {
    const first = view();
    vi.mocked(invoke).mockResolvedValueOnce({ view: first, history: [{ atMs: 998_000, memoryPct: 60, cpuPct: 30 }] });
    const stop = startPressureState();
    await vi.waitFor(() => expect(get(pressureView)).toEqual(first));
    expect(invoke).toHaveBeenCalledWith('get_pressure_snapshot');
    expect(get(pressureHistory).map((p) => p.atMs)).toEqual([998_000, 1_000_000]);

    const next = view({ readAtMs: 1_002_000, memoryState: 'critical', sample: { ...first.sample!, memoryPct: 91 } });
    listeners.get(STATUS_EVENT)!({ payload: next });
    expect(get(pressureView)?.memoryState).toBe('critical');
    expect(get(pressureHistory).at(-1)).toEqual({ atMs: 1_002_000, memoryPct: 91, cpuPct: 34 });
    stop();
  });
});

const GB = 1024 ** 3;

describe('AC-PG-32 AC-PG-33 resting relief ladder', () => {
  it('shows the 4 steps with what each one does', () => {
    const steps = ladderSteps(view());
    expect(steps.map((s) => s.title)).toEqual(['Freio', 'Pausa', 'Órfãos e esquecidos', 'Emergência']);
    expect(steps.every((s) => s.status === 'idle')).toBe(true);
    expect(steps[0].state).toBe('Nada a frear agora. O freio preventivo mantém os compiladores do Play em prioridade abaixo do normal.');
    expect(steps[0].action).toBeNull();
    expect(steps[1].state).toBe('Só um trabalho pesado rodando: pausar não ajudaria.');
    expect(steps[2].state).toBe('Nenhum órfão, esquecido ou duplicado.');
    expect(steps[3].state).toBe('Desarmada: memória abaixo de 90%.');
  });

  it('counts marked candidates and heavy jobs', () => {
    const mark = { kind: 'forgotten' as const, reason: 'esquecido: porta 5173 aberta' };
    const stale = tree({ id: 'b', label: 'vite', isHeavy: false, memoryBytes: 0.9 * GB, stale: mark });
    const candidate = { tree: { id: 'b', label: 'vite', project: 'aioson-play' }, mark, memoryBytes: 0.9 * GB, processCount: 3 };
    const steps = ladderSteps(
      view({ trees: [tree(), tree({ id: 'c', label: 'playwright test' }), stale], ladder: ladder({}, true, { stale: { candidates: [candidate] } }) }),
    );
    expect(steps[1].state).toBe('2 trabalhos pesados, mas sem pressão: nada a pausar.');
    expect(steps[2].state).toBe('1 candidato guardado (0,9 GB). Só age sob pressão.');
  });

  it('stops without a memory and CPU reading, with the emergency disarmed', () => {
    const steps = ladderSteps(view({ sample: null, sampleError: 'negado', memoryState: null, cpuState: null }));
    expect(steps[0].state).toBe('Parada: sem leitura de memória e CPU, nada é feito.');
    expect(steps[3].state).toBe('Desarmada: sem leitura de memória e CPU.');
  });

  it('stops without a process reading', () => {
    const steps = ladderSteps(view({ processesError: 'negado', trees: [] }));
    expect(steps[0].state).toBe('Parada até a próxima leitura boa dos processos.');
  });
});

describe('AC-PG-11 AC-PG-12 AC-PG-19 brake step', () => {
  const cargo = { id: '113-1700000130', label: 'cargo build', project: 'aioson-play' };

  it('without the preventive brake says only that there is nothing to brake', () => {
    expect(ladderSteps(view({ ladder: ladder({}, false) }))[0].state).toBe('Nada a frear agora.');
  });

  it('AC-PG-11 applied by the rule names the tree, the time and offers "Desfazer"', () => {
    const at = new Date(2026, 11, 4, 3, 42).getTime();
    const step = ladderSteps(view({ ladder: ladder({ status: 'applied', tree: cargo, atMs: at, decidedBy: 'rule' }) }))[0];
    expect(step.status).toBe('done');
    expect(step.chip).toEqual({ text: 'aplicado', tone: 'ok' });
    expect(step.state).toBe('Em cargo build · aioson-play desde 03:42. Volta sozinho quando a pressão passar.');
    expect(step.action).toEqual({ kind: 'release', label: 'Desfazer', treeId: cargo.id });
  });

  it('AC-PG-12 the owner brake stays until the owner releases it', () => {
    const step = ladderSteps(view({ ladder: ladder({ status: 'applied', tree: cargo, atMs: null, decidedBy: 'owner' }) }))[0];
    expect(step.state).toBe('Em cargo build · aioson-play. Freado por você. Fica até você soltar.');
  });

  it('AC-PG-12 undone shows "desfeito por você" and offers "Frear de novo"', () => {
    const at = new Date(2026, 11, 4, 3, 44).getTime();
    const step = ladderSteps(view({ ladder: ladder({ status: 'undone', tree: cargo, atMs: at, decidedBy: 'owner' }) }))[0];
    expect(step.chip).toEqual({ text: 'desfeito por você', tone: 'warn' });
    expect(step.state).toBe('Você tirou o freio de cargo build às 03:44. O app não volta a frear sozinho neste episódio.');
    expect(step.action).toEqual({ kind: 'brake', label: 'Frear de novo', treeId: cargo.id });
  });

  it('AC-PG-19 a refusal shows the reason and no action', () => {
    const reason = 'o Windows recusou mudar a prioridade (acesso negado; seria preciso administrador, e o app não pede elevação)';
    const step = ladderSteps(view({ ladder: ladder({ status: 'refused', tree: cargo, reason }) }))[0];
    expect(step.chip?.text).toBe('recusado');
    expect(step.state).toBe(`Não deu para frear cargo build · aioson-play: ${reason}. A escada segue.`);
    expect(step.action).toBeNull();
  });

  it('AC-PG-15 a never-touch tree explains that only the brake is allowed', () => {
    expect(treeWhy(tree({ neverTouch: 'cargo.exe em C:\dev\aioson-play' }))).toBe('Na sua lista "nunca tocar". Só o freio é permitido.');
  });
});

describe('state copy', () => {
  it('describes memory by state', () => {
    expect(memoryNote(view())).toBe('Abaixo de 80%: nada a fazer.');
    expect(memoryNote(view({ memoryState: 'attention' }))).toBe('Atenção: o app observa e ainda não age.');
    expect(memoryNote(view({ memoryState: 'emergency' }))).toBe('Emergência: 95% ou mais há 10 s.');
    expect(memoryNote(view({ memoryState: 'critical', episodeStartedAtMs: null }))).toBe('Crítico: acima de 90%.');
  });

  it('AC-PG-03 tells how long the CPU has been at the threshold', () => {
    expect(cpuNote(view(), 1_000_000)).toBe('CPU dentro do normal');
    expect(cpuNote(view({ cpuHighSinceMs: 880_000, cpuState: 'saturated' }), 1_000_000)).toBe('CPU ≥ 90% há 2 min (saturada)');
    expect(cpuNote(view({ cpuHighSinceMs: 970_000 }), 1_000_000)).toBe('CPU ≥ 90% há 30 s');
  });

  it('formats age and growth like the prototype', () => {
    expect(formatAge(660)).toBe('11 min');
    expect(formatAge(171 * 60)).toBe('2 h 51 min');
    expect(formatGrowth(210)).toEqual({ text: '+210 MB/min', isRising: true });
    expect(formatGrowth(40)).toEqual({ text: 'estável', isRising: false });
  });

  it('AC-PG-08 labels outside-the-Play groups with name and count only', () => {
    expect(outsideLabel({ name: 'chrome.exe', memoryBytes: 2 * GB, count: 9 })).toBe('chrome · 9 processos');
    expect(outsideLabel({ name: 'avp.exe', memoryBytes: GB, count: 1 })).toBe('avp');
  });

  it('keeps only outside groups of 1 GB or more, in the order received', () => {
    const groups = [
      { name: 'chrome.exe', memoryBytes: 3.9 * GB, count: 27 },
      { name: 'node.exe', memoryBytes: GB, count: 24 },
      { name: 'logitune.exe', memoryBytes: GB - 1, count: 9 },
      { name: 'explorer.exe', memoryBytes: 0.3 * GB, count: 1 },
    ];
    expect(heavyOutside(groups).map((g) => g.name)).toEqual(['chrome.exe', 'node.exe']);
    expect(heavyOutside([])).toEqual([]);
  });

  it('AC-PG-06 AC-PG-07 explains protection, mark reason and session of origin', () => {
    expect(treeWhy(tree({ guard: 'CLI de agente' }))).toContain('Protegido por padrão (CLI de agente)');
    expect(treeWhy(tree({ stale: { kind: 'orphan', reason: 'órfão: o processo pai morreu há 2 h' } }))).toBe('Órfão: o processo pai morreu há 2 h.');
    expect(treeWhy(tree())).toBe('Iniciado por claude · sessão do aioson-play. Se for encerrado, essa sessão recebe o aviso.');
    expect(treeWhy(tree({ origin: 'terminal do Play', originKind: 'terminal' }))).toBe('Iniciado num terminal do Play.');
  });
});

describe('AC-app-i18n-06 state copy in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('memory state, memory source, notes and growth follow the active language', () => {
    applyLanguage('en');
    expect(memoryStateLabel('critical')).toBe('critical');
    expect(MEMORY_STATE_LABEL.attention).toBe('attention');
    expect(memorySourceText({ physicalPct: 68.6, commitPct: 75.9 })).toBe('committed (physical 69%)');
    expect(memorySourceText({ physicalPct: 62, commitPct: 40 })).toBe('physical (committed 40%)');
    expect(memoryNote(view())).toBe('Below 80%: nothing to do.');
    expect(memoryNote(view({ memoryState: 'attention' }))).toBe('Attention: the app is watching and not acting yet.');
    expect(memoryNote(view({ memoryState: 'emergency' }))).toBe('Emergency: 95% or more for 10 s.');
    expect(memoryNote(view({ memoryState: 'critical', episodeStartedAtMs: null }))).toBe('Critical: above 90%.');
    expect(cpuNote(view(), 1_000_000)).toBe('CPU within normal');
    expect(cpuNote(view({ cpuHighSinceMs: 880_000, cpuState: 'saturated' }), 1_000_000)).toBe('CPU ≥ 90% for 2 min (saturated)');
    expect(formatGrowth(40)).toEqual({ text: 'stable', isRising: false });
    expect(outsideLabel({ name: 'chrome.exe', memoryBytes: 2 * GB, count: 9 })).toBe('chrome · 9 processes');
  });

  it('the map of state labels reads the language at each access', () => {
    expect(MEMORY_STATE_LABEL.emergency).toBe('emergência');
    applyLanguage('en');
    expect(MEMORY_STATE_LABEL.emergency).toBe('emergency');
  });

  it('protection, never-touch and origin reasons follow the active language', () => {
    applyLanguage('en');
    expect(treeWhy(tree({ guard: 'agent CLI' }))).toBe(
      'Protected by default (agent CLI): never paused or ended, not even in an emergency. Only the brake is allowed.',
    );
    expect(treeWhy(tree({ neverTouch: 'cargo.exe' }))).toBe('On your "never touch" list. Only the brake is allowed.');
    expect(treeWhy(tree({ origin: 'Play terminal', originKind: 'terminal' }))).toBe('Started in a Play terminal.');
  });

  it('the resting ladder titles and states read in English', () => {
    applyLanguage('en');
    const steps = ladderSteps(view());
    expect(steps.map((step) => step.title)).toEqual(['Brake', 'Pause', 'Orphaned and forgotten', 'Emergency']);
    expect(steps[2].state).toBe('No orphaned, forgotten or duplicate processes.');
    expect(steps[3].state).toBe('Disarmed: memory below 90%.');
  });
});
