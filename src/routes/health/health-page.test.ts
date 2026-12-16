// AC-PG-31, AC-PG-32, AC-PG-33, AC-PG-34, AC-PG-05 a AC-PG-09 na tela: a Saúde em cada estado, a
// régua acessível, o detalhe da árvore, "Fora do Play", a faixa do Painel e a navegação.
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/health') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => undefined), isTauri: () => false }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import AppNav from '$lib/components/AppNav.svelte';
import PressureStrip from '$lib/components/PressureStrip.svelte';
import { pressureHistory, pressureView } from '$lib/pressure';
import { toasts } from '$lib/toasts';
import { get } from 'svelte/store';
import { now } from '$lib/app-state';
import { applyLanguage } from '$lib/i18n.svelte';
import { emergency, ladder, notice, tree, view } from '$lib/pressure.fixtures';
import TrayPage from '../tray/+page.svelte';
import HealthPage from './+page.svelte';

const GB = 1024 ** 3;

beforeEach(() => {
  vi.mocked(invoke).mockClear();
  pressureView.set(null);
  pressureHistory.set([]);
});

describe('AC-PG-33 health screen states', () => {
  it('loading before the first reading', () => {
    render(HealthPage);
    expect(screen.getByText('Lendo memória, CPU e a árvore de processos do Play…')).toBeTruthy();
    expect(document.querySelector('[data-state="loading"][aria-busy="true"]')).toBeTruthy();
  });

  it('normal shows ruler, ladder and trees', () => {
    pressureView.set(view());
    render(HealthPage);
    expect(screen.getByText('memória normal')).toBeTruthy();
    expect(screen.getByText('Abaixo de 80%: nada a fazer.')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Escada de alívio' })).toBeTruthy();
    expect(screen.getByText('cargo build')).toBeTruthy();
    expect(document.querySelector('.home-grid')?.getAttribute('data-state')).toBe('ready');
  });

  it('"O Play não está aberto." when the Play is closed', () => {
    pressureView.set(view({ playOpen: false, trees: [] }));
    render(HealthPage);
    expect(screen.getByText('O Play não está aberto.')).toBeTruthy();
    expect(document.querySelector('[data-aioson-id="play-trees"]')?.getAttribute('data-state')).toBe('empty');
  });

  it('process read error keeps memory and CPU, stops the ladder and offers "Tentar de novo"', async () => {
    pressureView.set(view({ processesError: 'o Windows negou acesso à lista de processos', trees: [], playOpen: false }));
    render(HealthPage);
    const banner = screen.getByRole('alert');
    expect(within(banner).getByText('Não deu para ler os processos.')).toBeTruthy();
    expect(within(banner).getByText(/o Windows negou acesso à lista de processos/)).toBeTruthy();
    expect(screen.getAllByRole('meter')).toHaveLength(2);
    expect(screen.queryByText('Processos que o Play abriu')).toBeNull();
    expect(screen.getAllByText('Parada até a próxima leitura boa dos processos.').length).toBeGreaterThan(0);
    await fireEvent.click(within(banner).getByRole('button', { name: 'Tentar de novo' }));
    expect(invoke).toHaveBeenCalledWith('refresh_pressure');
  });

  it('memory and CPU read error hides the ruler and disarms the emergency', async () => {
    pressureView.set(view({ sample: null, sampleError: 'acesso negado', memoryState: null, cpuState: null }));
    render(HealthPage);
    const banner = screen.getByRole('alert');
    expect(within(banner).getByText('Não deu para ler a memória e a CPU.')).toBeTruthy();
    expect(screen.queryAllByRole('meter')).toHaveLength(0);
    expect(screen.getByText('Desarmada: sem leitura de memória e CPU.')).toBeTruthy();
    await fireEvent.click(within(banner).getByRole('button', { name: 'Tentar de novo' }));
    expect(invoke).toHaveBeenCalledWith('refresh_pressure');
  });

  it('critical and emergency show as text, not only color', () => {
    pressureView.set(view({ memoryState: 'critical', sample: { ...view().sample!, memoryPct: 91 } }));
    const { unmount } = render(HealthPage);
    expect(screen.getByText('memória crítico')).toBeTruthy();
    expect(document.querySelector('[data-aioson-id="memory-pct"]')?.className).toContain('crit-ink');
    unmount();
    pressureView.set(view({ memoryState: 'emergency', sample: { ...view().sample!, memoryPct: 96 } }));
    render(HealthPage);
    expect(screen.getByText('memória emergência')).toBeTruthy();
    expect(screen.getByText('Emergência: 95% ou mais há 10 s.')).toBeTruthy();
  });
});

describe('AC-PG-32 QA-F1 ruler says which memory drives the percentage', () => {
  it('with the committed memory higher, the headline is the committed % and the physical % stays visible', () => {
    const GiB = 1024 ** 3;
    const sample = {
      ...view().sample!,
      memoryPct: 75.9,
      physicalPct: 68.6,
      commitPct: 75.9,
      usedPhysBytes: 21.9 * GiB,
      totalPhysBytes: 31.9 * GiB,
      commitUsedBytes: 38.6 * GiB,
      commitLimitBytes: 50.9 * GiB,
    };
    pressureView.set(view({ sample }));
    render(HealthPage);
    expect(screen.getAllByRole('meter')[0].getAttribute('aria-label')).toBe('Memória em 76%');
    expect(document.querySelector('[data-aioson-id="memory-source"]')?.textContent).toBe('confirmada (física 69%)');
    const kv = document.querySelector('[data-aioson-id="pressure-ruler"] dl')?.textContent?.replace(/\s+/g, ' ') ?? '';
    expect(kv).toContain('21,9 de 31,9 GB · 69%');
    expect(kv).toContain('38,6 de 50,9 GB · 76%');
    expect(kv).toContain('física');
    expect(kv).toContain('confirmada');
  });
});

describe('AC-PG-32 AC-PG-34 AC-PG-48 ruler and recorder', () => {
  it('AC-PG-34 bars are meters with the current value and the configured thresholds', () => {
    pressureView.set(view());
    render(HealthPage);
    const [memory, cpu] = screen.getAllByRole('meter');
    expect(memory.getAttribute('aria-valuenow')).toBe('62');
    expect(memory.getAttribute('aria-label')).toBe('Memória em 62%');
    expect(cpu.getAttribute('aria-valuenow')).toBe('34');
    expect(within(memory).getByText('80')).toBeTruthy();
    expect(within(memory).getByText('90')).toBeTruthy();
    // QA-F1: com a física maior, a régua diz "física" e mostra a confirmada.
    expect(document.querySelector('[data-aioson-id="memory-source"]')?.textContent).toBe('física (confirmada 40%)');
    expect(within(memory).getByText('95')).toBeTruthy();
    expect(screen.getByText('19,8 de 31,9 GB · 62%')).toBeTruthy();
  });

  it('the recorder draws the points of the last 10 min', () => {
    pressureView.set(view());
    pressureHistory.set([
      { atMs: 1_000_000 - 4_000, memoryPct: 60, cpuPct: 30 },
      { atMs: 1_000_000 - 2_000, memoryPct: 61, cpuPct: 32 },
      { atMs: 1_000_000, memoryPct: 62, cpuPct: 34 },
    ]);
    render(HealthPage);
    const recorder = document.querySelector('[data-aioson-id="flight-recorder"]')!;
    expect(recorder.getAttribute('data-points')).toBe('3');
    expect(recorder.querySelector('.r-mem')?.getAttribute('points')?.split(' ')).toHaveLength(3);
    expect(screen.getByRole('img', { name: 'Memória e CPU nos últimos 10 minutos' })).toBeTruthy();
  });
});

describe('AC-PG-05 to AC-PG-09 Play work trees', () => {
  const trees = [
    tree({ command: 'cargo build --token=••• --release' }),
    tree({
      id: 'v',
      label: 'vite',
      project: 'aioson-play-online',
      ports: [5173],
      isHeavy: false,
      growthMbPerMin: 0,
      origin: 'terminal do Play já fechado',
      originKind: 'closedTerminal',
      stale: { kind: 'forgotten', reason: 'esquecido: porta 5173 aberta, sem terminal do Play há 46 min' },
    }),
    tree({ id: 'a', kind: 'agent', label: 'claude', guard: 'CLI de agente', origin: null, originKind: null, processes: ['claude.exe', 'node.exe'] }),
  ];

  it('each row shows command, project, port, processes, age, RAM, CPU and growth', () => {
    pressureView.set(view({ trees }));
    render(HealthPage);
    const row = document.querySelector('[data-aioson-id="tree-113-1700000130"]') as HTMLElement;
    expect(within(row).getByText('cargo build')).toBeTruthy();
    expect(within(row).getByText(/aioson-play · 13 proc\. · 11 min/)).toBeTruthy();
    expect(within(row).getByText('6,8 GB')).toBeTruthy();
    expect(within(row).getByText('58%')).toBeTruthy();
    expect(within(row).getByText('+210 MB/min')).toBeTruthy();
    const vite = document.querySelector('[data-aioson-id="tree-v"]') as HTMLElement;
    expect(within(vite).getByText(/aioson-play-online · :5173/)).toBeTruthy();
    expect(within(vite).getByText('esquecido')).toBeTruthy();
    expect(within(vite).getByText('estável')).toBeTruthy();
    expect(screen.getByText('3 árvores · 20,4 GB')).toBeTruthy();
  });

  it('AC-PG-34 AC-PG-06 AC-PG-09 the detail opens from a keyboard-reachable button and shows the redacted command and session of origin', async () => {
    pressureView.set(view({ trees }));
    render(HealthPage);
    const button = screen.getByRole('button', { name: 'Detalhes de cargo build em aioson-play' });
    expect(button.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.click(button);
    expect(button.getAttribute('aria-expanded')).toBe('true');
    const detail = document.querySelector('[data-aioson-id="tree-detail-113-1700000130"]') as HTMLElement;
    expect(within(detail).getByText('cargo build --token=••• --release')).toBeTruthy();
    expect(within(detail).getByText('claude · sessão do aioson-play')).toBeTruthy();
    expect(within(detail).getByText('rustc.exe ×12')).toBeTruthy();
    expect(within(detail).getByText(/Se for encerrado, essa sessão recebe o aviso/)).toBeTruthy();
    await fireEvent.click(button);
    expect(document.querySelector('[data-aioson-id="tree-detail-113-1700000130"]')).toBeNull();
  });

  it('the detail shows the forgotten reason and the agent CLI protection', async () => {
    pressureView.set(view({ trees }));
    render(HealthPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Detalhes de vite em aioson-play-online' }));
    expect(screen.getByText('Esquecido: porta 5173 aberta, sem terminal do Play há 46 min.')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Detalhes de claude em aioson-play' }));
    expect(screen.getByText(/Protegido por padrão \(CLI de agente\)/)).toBeTruthy();
  });

  it('AC-PG-08 "fora do Play" lists only heavy groups by name and memory, with no per-process action', () => {
    pressureView.set(
      view({
        outside: [
          { name: 'vmmemwsl', memoryBytes: 6.1 * GB, count: 1 },
          { name: 'chrome.exe', memoryBytes: 2 * GB, count: 9 },
          { name: 'logitune.exe', memoryBytes: 0.7 * GB, count: 9 },
          { name: 'explorer.exe', memoryBytes: 0.3 * GB, count: 1 },
        ],
      }),
    );
    render(HealthPage);
    const outside = document.querySelector('[data-aioson-id="outside-play"]') as HTMLElement;
    expect(within(outside).getByText('fora do Play · só informação')).toBeTruthy();
    expect(within(outside).getByText('chrome · 9 processos')).toBeTruthy();
    expect(within(outside).getByText('6,1 GB')).toBeTruthy();
    expect(within(outside).queryByText('logitune · 9 processos')).toBeNull();
    expect(within(outside).queryByText('explorer')).toBeNull();
    const buttons = within(outside).getAllByRole('button');
    expect(buttons.map((b) => b.textContent?.trim())).toEqual(['Abrir Gerenciador de Tarefas']);
  });

  it('"fora do Play" says "Nada pesado fora do Play." when every outside group is under 1 GB', () => {
    pressureView.set(view({ outside: [{ name: 'msedge.exe', memoryBytes: 0.4 * GB, count: 7 }] }));
    render(HealthPage);
    const outside = document.querySelector('[data-aioson-id="outside-play"]') as HTMLElement;
    expect(within(outside).getByText('Nada pesado fora do Play.')).toBeTruthy();
    expect(within(outside).queryByText('msedge · 7 processos')).toBeNull();
  });

  it('"Abrir Gerenciador de Tarefas" opens the Task Manager and shows the error when it fails', async () => {
    pressureView.set(view());
    toasts.set([]);
    render(HealthPage);
    const button = screen.getByRole('button', { name: 'Abrir Gerenciador de Tarefas' });
    await fireEvent.click(button);
    expect(invoke).toHaveBeenCalledWith('open_task_manager');
    vi.mocked(invoke).mockRejectedValueOnce('Não foi possível abrir o Gerenciador de Tarefas (acesso negado).');
    await fireEvent.click(button);
    await vi.waitFor(() =>
      expect(get(toasts)).toContainEqual(
        expect.objectContaining({ message: 'Não foi possível abrir o Gerenciador de Tarefas (acesso negado).', tone: 'alert' }),
      ),
    );
  });
});

describe('AC-PG-31 dashboard pressure strip', () => {
  it('shows state, memory, CPU, brake and away mode, and follows a new reading', async () => {
    const { rerender } = render(PressureStrip, { view: view() });
    const strip = screen.getByRole('link', { name: 'Pressão da máquina: abrir Saúde' });
    expect(strip.getAttribute('href')).toBe('/health');
    expect(within(strip).getByText('62%')).toBeTruthy();
    expect(within(strip).getByText('34%')).toBeTruthy();
    expect(within(strip).getByText('normal')).toBeTruthy();
    expect(within(strip).getByText('nada freado · modo ausente desligado')).toBeTruthy();
    expect(within(strip).getByText('Abrir Saúde')).toBeTruthy();

    await rerender({ view: view({ memoryState: 'critical', brakedCount: 1, sample: { ...view().sample!, memoryPct: 91, cpuPct: 97 } }) });
    expect(within(strip).getByText('91%')).toBeTruthy();
    expect(within(strip).getByText('97%')).toBeTruthy();
    expect(within(strip).getByText('crítico')).toBeTruthy();
    expect(within(strip).getByText('1 trabalho freado · modo ausente desligado')).toBeTruthy();
  });

  it('before the first reading and without a memory reading', async () => {
    const { rerender } = render(PressureStrip, { view: null });
    expect(screen.getByText('lendo memória e CPU…')).toBeTruthy();
    await rerender({ view: view({ sample: null, sampleError: 'negado', memoryState: null }) });
    expect(screen.getByText('Não deu para ler a memória e a CPU.')).toBeTruthy();
  });
});

describe('AC-PG-32 navigation', () => {
  it('"Saúde" comes right after "Painel" and shows memory when critical', () => {
    render(AppNav, { intervalSecs: 60, healthBadge: '91%' });
    const links = screen.getAllByRole('link').map((link) => link.getAttribute('aria-label'));
    expect(links.slice(1, 3)).toEqual(['Painel', 'Saúde']);
    const health = screen.getByRole('link', { name: 'Saúde' });
    expect(health.getAttribute('href')).toBe('/health');
    expect(within(health).getByText('91%')).toBeTruthy();
  });
});

describe('AC-PG-11 AC-PG-12 relief ladder step 1 actions', () => {
  const cargo = { id: '113-1700000130', label: 'cargo build', project: 'aioson-play' };

  it('"Desfazer" on the applied brake releases that tree', async () => {
    pressureView.set(view({ memoryState: 'critical', brakedCount: 1, ladder: ladder({ status: 'applied', tree: cargo, atMs: Date.now(), decidedBy: 'rule' }) }));
    render(HealthPage);
    const step = document.querySelector('[data-aioson-id="degrau-1"]') as HTMLElement;
    expect(within(step).getByText('aplicado')).toBeTruthy();
    await fireEvent.click(within(step).getByRole('button', { name: 'Desfazer' }));
    expect(invoke).toHaveBeenCalledWith('release_tree', { treeId: cargo.id });
  });

  it('"Frear de novo" after an undo brakes the tree again', async () => {
    pressureView.set(view({ memoryState: 'critical', ladder: ladder({ status: 'undone', tree: cargo, atMs: Date.now(), decidedBy: 'owner' }) }));
    render(HealthPage);
    const step = document.querySelector('[data-aioson-id="degrau-1"]') as HTMLElement;
    expect(within(step).getByText('desfeito por você')).toBeTruthy();
    await fireEvent.click(within(step).getByRole('button', { name: 'Frear de novo' }));
    expect(invoke).toHaveBeenCalledWith('brake_tree', { treeId: cargo.id });
  });
});

describe('AC-PG-12 AC-PG-15 AC-PG-52 tree detail actions', () => {
  async function openDetail(name: string) {
    await fireEvent.click(screen.getByRole('button', { name }));
    return document.querySelector('[data-aioson-id="tree-actions"]') as HTMLElement;
  }

  it('"Frear" brakes a tree; a braked tree shows "freado" and "Soltar freio"', async () => {
    pressureView.set(view({ trees: [tree()] }));
    const { unmount } = render(HealthPage);
    const actions = await openDetail('Detalhes de cargo build em aioson-play');
    await fireEvent.click(within(actions).getByRole('button', { name: 'Frear' }));
    expect(invoke).toHaveBeenCalledWith('brake_tree', { treeId: '113-1700000130' });
    unmount();

    pressureView.set(view({ trees: [tree({ brake: 'brake' })], brakedCount: 1 }));
    render(HealthPage);
    expect(screen.getByText('freado')).toBeTruthy();
    const braked = await openDetail('Detalhes de cargo build em aioson-play');
    await fireEvent.click(within(braked).getByRole('button', { name: 'Soltar freio' }));
    expect(invoke).toHaveBeenCalledWith('release_tree', { treeId: '113-1700000130' });
  });

  it('AC-PG-10 a build under the preventive brake is marked', () => {
    pressureView.set(view({ trees: [tree({ brake: 'preventive' })] }));
    render(HealthPage);
    expect(screen.getByText('freio preventivo')).toBeTruthy();
  });

  it('AC-PG-15 a guarded tree can be braked but offers no "Nunca tocar"', async () => {
    pressureView.set(view({ trees: [tree({ id: 'a-1', kind: 'agent', label: 'claude', guard: 'CLI de agente', isBuildOrTest: false })] }));
    render(HealthPage);
    const actions = await openDetail('Detalhes de claude em aioson-play');
    expect(within(actions).getByRole('button', { name: 'Frear' })).toBeTruthy();
    expect(within(actions).queryByRole('button', { name: 'Nunca tocar' })).toBeNull();
  });

  it('"Nunca tocar" stores the tree; "Tirar de nunca tocar" asks in the modal first', async () => {
    pressureView.set(view({ trees: [tree()] }));
    const { unmount } = render(HealthPage);
    const actions = await openDetail('Detalhes de cargo build em aioson-play');
    await fireEvent.click(within(actions).getByRole('button', { name: 'Nunca tocar' }));
    expect(invoke).toHaveBeenCalledWith('add_never_touch_tree', { treeId: '113-1700000130' });
    unmount();

    const label = 'cargo.exe em C:\dev\aioson-play';
    pressureView.set(view({ trees: [tree({ neverTouch: label })] }));
    render(HealthPage);
    expect(screen.getByText('nunca tocar')).toBeTruthy();
    const protectedActions = await openDetail('Detalhes de cargo build em aioson-play');
    expect(screen.getByText('Na sua lista "nunca tocar". Só o freio é permitido.')).toBeTruthy();
    await fireEvent.click(within(protectedActions).getByRole('button', { name: 'Tirar de "nunca tocar"' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Tirar cargo build de "nunca tocar"?')).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith('remove_never_touch', expect.anything());
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Tirar de nunca tocar' }));
    expect(invoke).toHaveBeenCalledWith('remove_never_touch', { label });
  });
});

describe('AC-PG-30 tray popover', () => {
  it('shows memory and CPU under the C: and opens "Saúde"', async () => {
    pressureView.set(view({ memoryState: 'critical', cpuState: 'saturated', brakedCount: 1, sample: { ...view().sample!, memoryPct: 91.4, cpuPct: 96 } }));
    render(TrayPage);
    expect(within(document.querySelector('[data-aioson-id="tray-memory"]') as HTMLElement).getByText('91% · crítico')).toBeTruthy();
    // QA-F1: a bandeja diz de onde vem a memória (física 62 é a maior que a confirmada 40 do fixture).
    expect(document.querySelector('[data-aioson-id="tray-memory-source"]')?.textContent).toBe('física (confirmada 40%)');
    expect(within(document.querySelector('[data-aioson-id="tray-cpu"]') as HTMLElement).getByText('96% · saturada')).toBeTruthy();
    expect(screen.getByText('1 trabalho freado')).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Abrir Saúde' }));
    expect(invoke).toHaveBeenCalledWith('open_main_window', { route: '/health' });
  });
});

describe('AC-PG-13 AC-PG-14 AC-PG-16 pause and kill confirm in the modal, cancel never acts', () => {
  const cargoRef = { id: '113-1700000130', label: 'cargo build', project: 'aioson-play' };
  const playwrightRef = { id: '220-1700000200', label: 'playwright test', project: 'aioson-os-monitor' };
  const playwright = tree({ id: playwrightRef.id, rootStartedAtS: 1_700_000_200, label: 'playwright test', project: 'aioson-os-monitor', memoryBytes: 3.1 * GB, growthMbPerMin: 120 });
  const forgottenMark = { kind: 'forgotten' as const, reason: 'esquecido: porta 5173 aberta, sem terminal do Play há 46 min' };
  const orphanMark = { kind: 'orphan' as const, reason: 'órfão: o processo pai morreu há 2 h' };
  const candidates = [
    { tree: { id: 'v-1', label: 'vite', project: 'site' }, mark: forgottenMark, memoryBytes: 0.9 * GB, processCount: 3 },
    { tree: { id: 'n-1', label: 'npm run dev', project: 'aioson-play' }, mark: orphanMark, memoryBytes: 0.5 * GB, processCount: 2 },
  ];

  function step(n: number): HTMLElement {
    return document.querySelector(`[data-aioson-id="degrau-${n}"]`) as HTMLElement;
  }

  async function openDetail(name: string) {
    await fireEvent.click(screen.getByRole('button', { name }));
    return document.querySelector('[data-aioson-id="tree-actions"]') as HTMLElement;
  }

  it('AC-PG-13 step 2 proposes "Pausar {newest}…"; the modal says until when and that the agent sees the command stopped', async () => {
    const proposal = { tree: playwrightRef, other: cargoRef, growthMbPerMin: 120, resumeOnMemory: true };
    pressureView.set(view({ memoryState: 'critical', sample: { ...view().sample!, memoryPct: 91 }, trees: [tree(), playwright], ladder: ladder({}, true, { pause: { proposal } }) }));
    render(HealthPage);
    expect(within(step(2)).getByText('pede você')).toBeTruthy();
    await fireEvent.click(within(step(2)).getByRole('button', { name: 'Pausar playwright test…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Pausar playwright test em aioson-os-monitor?')).toBeTruthy();
    expect(
      within(dialog).getByText(
        'Fica congelado até cargo build em aioson-play terminar ou a memória cair abaixo de 80%, por no máximo 5 min. Nesse tempo, o agente que rodou o comando vê o comando parado.',
      ),
    ).toBeTruthy();
    expect(within(dialog).getByText('91%')).toBeTruthy();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith('pause_tree', expect.anything());

    await fireEvent.click(within(step(2)).getByRole('button', { name: 'Pausar playwright test…' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Pausar' }));
    expect(invoke).toHaveBeenCalledWith('pause_tree', { treeId: playwrightRef.id });
  });

  it('AC-PG-13 a paused tree shows the countdown and "Retomar agora" resumes it', async () => {
    const at = Date.now();
    const paused = { tree: playwrightRef, other: cargoRef, atMs: at, untilMs: at + 5 * 60_000, decidedBy: 'owner' as const, resumeOnMemory: true };
    pressureView.set(view({ memoryState: 'critical', trees: [tree(), { ...playwright, pausedUntilMs: at + 5 * 60_000 }], ladder: ladder({}, true, { pause: { paused } }) }));
    render(HealthPage);
    expect(within(step(2)).getByText('pausado')).toBeTruthy();
    expect(within(step(2)).getByText(/playwright test · aioson-os-monitor pausado às .*\. Retoma em [45]:\d\d, ou quando cargo build terminar, ou quando a memória cair abaixo de 80%\./)).toBeTruthy();
    expect(screen.getAllByText('pausado').length).toBe(2);
    await fireEvent.click(within(step(2)).getByRole('button', { name: 'Retomar agora' }));
    expect(invoke).toHaveBeenCalledWith('resume_tree', { treeId: playwrightRef.id });
  });

  it('AC-PG-14 under pressure step 3 lists the processes with reasons; cancel keeps them and confirm shows the memory returned', async () => {
    vi.mocked(invoke).mockImplementation(async (command: string) =>
      command === 'kill_trees' ? { killed: candidates.map((c) => c.tree), freedBytes: 1.4 * GB, refused: [] } : undefined,
    );
    toasts.set([]);
    pressureView.set(view({ memoryState: 'critical', ladder: ladder({}, true, { stale: { candidates } }) }));
    render(HealthPage);
    expect(within(step(3)).getByText('vite · site e npm run dev · aioson-play: 1,4 GB sem dono vivo no Play.')).toBeTruthy();
    await fireEvent.click(within(step(3)).getByRole('button', { name: 'Encerrar os 2…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Encerrar 2 processos sem dono vivo?')).toBeTruthy();
    expect(within(dialog).getByText('Não dá para desfazer. Nenhum deles tem terminal vivo do Play. Devolve 1,4 GB.')).toBeTruthy();
    expect(within(dialog).getByText('vite · site · 0,9 GB · esquecido: porta 5173 aberta, sem terminal do Play há 46 min')).toBeTruthy();
    expect(within(dialog).getByText('npm run dev · aioson-play · 0,5 GB · órfão: o processo pai morreu há 2 h')).toBeTruthy();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(invoke).not.toHaveBeenCalledWith('kill_trees', expect.anything());

    await fireEvent.click(within(step(3)).getByRole('button', { name: 'Encerrar os 2…' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Encerrar os 2' }));
    expect(invoke).toHaveBeenCalledWith('kill_trees', { treeIds: ['v-1', 'n-1'], fromLadder: true });
    await vi.waitFor(() => expect(get(toasts).map((t) => t.message)).toContain('2 encerrados: 1,4 GB devolvidos.'));
    vi.mocked(invoke).mockImplementation(async () => undefined);
  });

  it('AC-PG-14 without pressure the candidates wait and there is nothing to kill from the ladder', () => {
    pressureView.set(view({ ladder: ladder({}, true, { stale: { candidates } }) }));
    render(HealthPage);
    expect(within(step(3)).getByText('2 candidatos guardados (1,4 GB). Só age sob pressão.')).toBeTruthy();
    expect(within(step(3)).queryByRole('button')).toBeNull();
  });

  it('AC-PG-16 "Encerrar…" in the detail names the command and project and warns the agent session; cancel keeps it', async () => {
    pressureView.set(view({ trees: [tree()] }));
    render(HealthPage);
    const actions = await openDetail('Detalhes de cargo build em aioson-play');
    await fireEvent.click(within(actions).getByRole('button', { name: 'Encerrar…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Encerrar cargo build em aioson-play?')).toBeTruthy();
    expect(within(dialog).getByText('É trabalho ativo de um agente: o passo dele vai falhar. O app avisa claude · sessão do aioson-play com o motivo.')).toBeTruthy();
    expect(within(dialog).getByText('6,8 GB · 13 processos')).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith('kill_trees', expect.anything());

    await fireEvent.click(within(actions).getByRole('button', { name: 'Encerrar…' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Encerrar' }));
    expect(invoke).toHaveBeenCalledWith('kill_trees', { treeIds: ['113-1700000130'], fromLadder: false });
  });

  it('AC-PG-16 "Pausar…" and "Retomar" work from the detail', async () => {
    pressureView.set(view({ memoryState: 'normal', trees: [tree(), playwright] }));
    const { unmount } = render(HealthPage);
    const actions = await openDetail('Detalhes de playwright test em aioson-os-monitor');
    await fireEvent.click(within(actions).getByRole('button', { name: 'Pausar…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Fica congelado até cargo build em aioson-play terminar, por no máximo 5 min. Nesse tempo, o agente que rodou o comando vê o comando parado.')).toBeTruthy();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(invoke).not.toHaveBeenCalledWith('pause_tree', expect.anything());
    await fireEvent.click(within(actions).getByRole('button', { name: 'Pausar…' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Pausar' }));
    expect(invoke).toHaveBeenCalledWith('pause_tree', { treeId: playwrightRef.id });
    unmount();

    pressureView.set(view({ trees: [tree(), { ...playwright, pausedUntilMs: Date.now() + 60_000 }] }));
    render(HealthPage);
    const paused = await openDetail('Detalhes de playwright test em aioson-os-monitor');
    await fireEvent.click(within(paused).getByRole('button', { name: 'Retomar' }));
    expect(invoke).toHaveBeenCalledWith('resume_tree', { treeId: playwrightRef.id });
  });

  it('AC-PG-15 on a guarded or never-touch tree "Pausar" and "Encerrar" are disabled with the reason, "Frear" stays', async () => {
    pressureView.set(view({ trees: [tree({ neverTouch: 'cargo.exe' })] }));
    render(HealthPage);
    const actions = await openDetail('Detalhes de cargo build em aioson-play');
    const pause = within(actions).getByRole('button', { name: 'Pausar…' }) as HTMLButtonElement;
    const kill = within(actions).getByRole('button', { name: 'Encerrar…' }) as HTMLButtonElement;
    expect(pause.disabled && kill.disabled).toBe(true);
    expect(kill.title).toBe('Na sua lista "nunca tocar". Só o freio é permitido.');
    expect((within(actions).getByRole('button', { name: 'Frear' }) as HTMLButtonElement).disabled).toBe(false);
  });
});

describe('AC-PG-33 emergency and resolved states', () => {
  const target = {
    tree: { id: '113-1700000130', label: 'cargo build', project: 'aioson-play' },
    process: null,
    memoryBytes: 6.8 * GB,
    growthMbPerMin: 210,
    origin: 'claude · sessão do aioson-play',
    originKind: 'agent' as const,
  };

  it('emergency: step 4 counts down with "Cancelar" and "Encerrar agora", which only call the core', async () => {
    // O relógio da tela é a loja `now`: a contagem conta a partir dele.
    const base = get(now);
    const countdown = { kind: 'memory' as const, target, startedAtMs: base, deadlineMs: base + 15_000 };
    pressureView.set(view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', countdown }) }));
    render(HealthPage);
    const step = document.querySelector('[data-aioson-id="degrau-4"]') as HTMLElement;
    expect(step.getAttribute('data-status')).toBe('firing');
    expect(within(step).getByText('disparada')).toBeTruthy();
    expect(step.textContent).toContain('Encerrando cargo build · aioson-play em 15 s. É o que mais cresce: +210 MB/min.');
    await fireEvent.click(within(step).getByRole('button', { name: 'Cancelar' }));
    expect(invoke).toHaveBeenCalledWith('cancel_emergency');
    await fireEvent.click(within(step).getByRole('button', { name: 'Encerrar agora' }));
    expect(invoke).toHaveBeenCalledWith('kill_emergency_now');
  });

  it('resolved: "Pressão aliviada." with memory before and after and the notice state', () => {
    const lastKill = { kind: 'memory' as const, target, atMs: 1_000_000, decidedBy: 'rule' as const, memoryBeforePct: 96, memoryAfterPct: 84, cpuBeforePct: 71 };
    pressureView.set(
      view({
        memoryState: 'attention',
        emergency: emergency({ lastKill, killsInEpisode: 1 }),
        notices: [notice({ treeId: target.tree.id, state: 'delivered', deliveredAtMs: 1_060_000 })],
      }),
    );
    render(HealthPage);
    const banner = document.querySelector('[data-aioson-id="pressure-relieved"]') as HTMLElement;
    expect(banner.getAttribute('role')).toBe('status');
    expect(within(banner).getByText('Pressão aliviada.')).toBeTruthy();
    expect(banner.textContent).toContain('A memória caiu de 96% para 84% depois da emergência.');
    expect(banner.textContent).toContain('Aviso para Claude Code: entregue a Claude Code às');
    expect(document.querySelector('.home-grid')?.getAttribute('data-state')).toBe('success');
    expect(document.querySelector('[data-aioson-id="session-note-4"]')?.textContent).toContain('Repita com --workers=2.');
  });

  it('resolved without a hook says the notice was not delivered and how to fix it', () => {
    const lastKill = { kind: 'memory' as const, target, atMs: 1_000_000, decidedBy: 'rule' as const, memoryBeforePct: 96, memoryAfterPct: 80, cpuBeforePct: null };
    pressureView.set(
      view({ memoryState: 'attention', emergency: emergency({ lastKill }), notices: [notice({ treeId: target.tree.id, state: 'notDelivered', reason: 'noHook' })] }),
    );
    render(HealthPage);
    expect(document.querySelector('[data-aioson-id="relieved-notice"]')?.textContent).toBe(
      'Aviso para Claude Code: não entregue: o aviso não está instalado no Claude Code.',
    );
  });

  it('while still in emergency there is no "Pressão aliviada." yet', () => {
    const lastKill = { kind: 'memory' as const, target, atMs: 1_000_000, decidedBy: 'rule' as const, memoryBeforePct: 97, memoryAfterPct: 96, cpuBeforePct: null };
    pressureView.set(view({ memoryState: 'emergency', emergency: emergency({ kind: 'memory', lastKill }) }));
    render(HealthPage);
    expect(screen.queryByText('Pressão aliviada.')).toBeNull();
  });
});

describe('AC-PG-40 to AC-PG-43 the AI advisor under the ladder', () => {
  const playwrightRef = { id: '220-1700000200', label: 'playwright test', project: 'aioson-os-monitor' };
  const playwright = tree({ id: playwrightRef.id, rootStartedAtS: 1_700_000_200, label: 'playwright test', project: 'aioson-os-monitor', memoryBytes: 3.1 * GB, isHeavy: true });
  const orphanRef = { id: '330-1700000300', label: 'npm run dev', project: 'site' };
  const orphan = tree({ id: orphanRef.id, label: 'npm run dev', project: 'site', memoryBytes: 0.5 * GB, stale: { kind: 'orphan', reason: 'órfão: o processo pai morreu há 2 h' } });
  const critical = { memoryState: 'critical' as const, sample: { ...view().sample!, memoryPct: 91 } };
  const advisorBox = () => document.querySelector('[data-aioson-id="advisor"]') as HTMLElement;

  it('AC-PG-43 switched off, without provider, with error or timeout the health tab says "só regras" with the reason', () => {
    const reasons = [
      'IA conselheira desligada nas Configurações de pressão.',
      'O Claude Code passou de 120 s sem responder e o Codex não está instalado.',
      'A emergência foi declarada: a chamada foi cancelada e a resposta descartada.',
    ];
    for (const [index, reason] of reasons.entries()) {
      const status = (['off', 'unavailable', 'cancelled'] as const)[index];
      pressureView.set(view({ ...critical, advisor: { status, provider: null, reason, atMs: null, summary: null, items: [], guides: [] } }));
      const { unmount } = render(HealthPage);
      expect(within(advisorBox()).getByText('só regras')).toBeTruthy();
      expect(within(advisorBox()).getByText(reason)).toBeTruthy();
      unmount();
    }
  });

  it('AC-PG-41 an executed action shows "sugerido pela IA" with the explanation and the brake step says so', () => {
    const at = Date.now();
    const item = { action: 'brake' as const, tree: playwrightRef, explanation: 'O teste cresce 120 MB/min.', outcome: 'executed' as const, reason: null };
    pressureView.set(
      view({
        ...critical,
        trees: [tree(), playwright],
        ladder: ladder({ status: 'applied', tree: playwrightRef, atMs: at, decidedBy: 'ai' }),
        advisor: { status: 'done', provider: 'claude', reason: null, atMs: at, summary: 'Dois testes pesados juntos.', items: [item], guides: [] },
      }),
    );
    render(HealthPage);
    expect(within(advisorBox()).getByText(/^IA conselheira · Claude Code · /)).toBeTruthy();
    expect(within(advisorBox()).getByText('sugerido pela IA')).toBeTruthy();
    expect(within(advisorBox()).getByText('Freio em playwright test · aioson-os-monitor. O teste cresce 120 MB/min.')).toBeTruthy();
    expect(screen.getByText(/Sugerido pela IA\. Volta sozinho quando a pressão passar\./)).toBeTruthy();
  });

  it('AC-PG-41 a proposal opens the step modal; nothing runs before "Pausar", and a discard shows its reason', async () => {
    const items = [
      { action: 'pause' as const, tree: playwrightRef, explanation: 'Deixa o cargo build terminar.', outcome: 'proposed' as const, reason: null },
      { action: null, tree: { id: '', label: 't9', project: '' }, explanation: '', outcome: 'discarded' as const, reason: 'fora da lista: "kill"' },
    ];
    pressureView.set(view({ ...critical, trees: [tree(), playwright], advisor: { status: 'done', provider: 'codex', reason: null, atMs: Date.now(), summary: null, items, guides: [] } }));
    render(HealthPage);
    expect(within(advisorBox()).getByText('sugerida pela IA')).toBeTruthy();
    expect(within(advisorBox()).getByText('Ação fora da lista para t9: fora da lista: "kill".')).toBeTruthy();
    await fireEvent.click(within(advisorBox()).getByRole('button', { name: 'Pausar playwright test…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Pausar playwright test em aioson-os-monitor?')).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith('pause_tree', expect.anything());
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Pausar' }));
    expect(invoke).toHaveBeenCalledWith('pause_tree', { treeId: playwrightRef.id });
  });

  it('AC-PG-41 a kill proposal confirms in the step 3 modal with the orphan reason', async () => {
    const item = { action: 'killStale' as const, tree: orphanRef, explanation: 'Sem dono vivo há 2 h.', outcome: 'proposed' as const, reason: null };
    pressureView.set(view({ ...critical, trees: [tree(), orphan], advisor: { status: 'done', provider: 'claude', reason: null, atMs: Date.now(), summary: null, items: [item], guides: [] } }));
    render(HealthPage);
    await fireEvent.click(within(advisorBox()).getByRole('button', { name: 'Encerrar npm run dev…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Encerrar 1 processo sem dono vivo?')).toBeTruthy();
    expect(within(dialog).getByText(/órfão: o processo pai morreu há 2 h/)).toBeTruthy();
    expect(invoke).not.toHaveBeenCalledWith('kill_trees', expect.anything());
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Encerrar' }));
    expect(invoke).toHaveBeenCalledWith('kill_trees', { treeIds: [orphanRef.id], fromLadder: true });
  });

  it('AC-PG-42 a configuration suggestion shows as a guide with the steps and applies nothing', async () => {
    const guide = { title: 'Rodar o Playwright com 2 workers', steps: ['Abra playwright.config.ts.', 'Troque workers: 8 por workers: 2.'], gain: 'cerca de 3 GB no pico' };
    pressureView.set(view({ ...critical, advisor: { status: 'done', provider: 'claude', reason: null, atMs: Date.now(), summary: null, items: [], guides: [guide] } }));
    render(HealthPage);
    expect(within(advisorBox()).getByText('guia da IA')).toBeTruthy();
    await fireEvent.click(within(advisorBox()).getByRole('button', { name: 'Ver como aplicar' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Rodar o Playwright com 2 workers')).toBeTruthy();
    expect(within(dialog).getByText('Sugestão da IA conselheira. O app não muda arquivos de projeto sozinho: você aplica se quiser.')).toBeTruthy();
    expect(within(dialog).getByText('Troque workers: 8 por workers: 2.')).toBeTruthy();
    expect(within(dialog).getByText('ganho estimado: cerca de 3 GB no pico')).toBeTruthy();
    expect(within(dialog).queryByRole('button', { name: 'Cancelar' })).toBeNull();
    vi.mocked(invoke).mockClear();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Entendi' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });
});

describe('AC-app-i18n-06 Health, ruler, ladder, trees and pressure strip in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  const forgotten = tree({
    id: 'v',
    label: 'vite',
    project: 'site',
    ports: [5173],
    memoryBytes: 0.4 * GB,
    isHeavy: false,
    growthMbPerMin: 0,
    origin: 'closed Play terminal',
    originKind: 'closedTerminal',
    stale: { kind: 'forgotten', reason: 'forgotten: port 5173 open, no Play terminal for 46 min' },
  });

  it('the screen, the ruler and the ladder read in English with English number formats', () => {
    applyLanguage('en');
    pressureView.set(view({ trees: [tree(), forgotten] }));
    render(HealthPage);
    expect(screen.getByRole('heading', { name: 'PC Health' })).toBeTruthy();
    expect(screen.getByText('memory, CPU and Play processes · today')).toBeTruthy();
    expect(screen.getByText('Away report')).toBeTruthy();
    expect(screen.getByText('memory normal')).toBeTruthy();
    expect(screen.getByText('Below 80%: nothing to do.')).toBeTruthy();
    expect(screen.getByText('CPU within normal')).toBeTruthy();
    expect(screen.getByRole('meter', { name: 'Memory at 62%' })).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Relief ladder' })).toBeTruthy();
    expect(screen.getByRole('heading', { name: /^Brake/ })).toBeTruthy();
    expect(screen.getByText("Nothing to brake now. The preventive brake keeps Play's compilers at below-normal priority.")).toBeTruthy();
    expect(screen.getByText('Processes Play started')).toBeTruthy();
    expect(screen.getByText('2 trees · 7.2 GB')).toBeTruthy();
    expect(screen.getByText('6.8 GB')).toBeTruthy();
    expect(screen.getByText('stable')).toBeTruthy();
    expect(screen.getByText('forgotten')).toBeTruthy();
    expect(screen.getByText('outside Play · information only')).toBeTruthy();
  });

  it('the tree detail, its actions and the protection reason read in English', async () => {
    applyLanguage('en');
    pressureView.set(view({ trees: [tree(), forgotten] }));
    render(HealthPage);
    await fireEvent.click(screen.getByRole('button', { name: 'Details of cargo build in aioson-play' }));
    const detail = document.querySelector('[data-aioson-id="tree-detail-113-1700000130"]') as HTMLElement;
    expect(within(detail).getByText('folder')).toBeTruthy();
    expect(within(detail).getByText(/Started by claude · sessão do aioson-play\. If it is ended, that session gets a notice\./)).toBeTruthy();
    const actions = within(detail);
    expect(actions.getByRole('button', { name: 'Brake' })).toBeTruthy();
    expect(actions.getByRole('button', { name: 'Pause…' })).toBeTruthy();
    expect(actions.getByRole('button', { name: 'End…' })).toBeTruthy();
    expect(actions.getByRole('button', { name: 'Never touch' })).toBeTruthy();
  });

  it('the kill modal and its result toast read in English', async () => {
    applyLanguage('en');
    const candidates = [
      { tree: { id: 'v-1', label: 'vite', project: 'site' }, mark: { kind: 'forgotten' as const, reason: 'forgotten: port 5173 open' }, memoryBytes: 0.9 * GB, processCount: 3 },
      { tree: { id: 'n-1', label: 'npm run dev', project: 'aioson-play' }, mark: { kind: 'orphan' as const, reason: 'orphan: the parent process died 2 h ago' }, memoryBytes: 0.5 * GB, processCount: 2 },
    ];
    vi.mocked(invoke).mockImplementation(async (command: string) =>
      command === 'kill_trees' ? { killed: candidates.map((c) => c.tree), freedBytes: 1.4 * GB, refused: [] } : undefined,
    );
    toasts.set([]);
    pressureView.set(view({ memoryState: 'critical', ladder: ladder({}, true, { stale: { candidates } }) }));
    render(HealthPage);
    const step3 = document.querySelector('[data-aioson-id="degrau-3"]') as HTMLElement;
    expect(within(step3).getByText('needs you')).toBeTruthy();
    expect(within(step3).getByText('vite · site and npm run dev · aioson-play: 1.4 GB with no live owner in Play.')).toBeTruthy();
    await fireEvent.click(within(step3).getByRole('button', { name: 'End all 2…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('End 2 processes with no live owner?')).toBeTruthy();
    expect(within(dialog).getByText('This cannot be undone. None of them has a live Play terminal. Returns 1.4 GB.')).toBeTruthy();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'End all 2' }));
    await vi.waitFor(() => expect(get(toasts).map((t) => t.message)).toContain('2 ended: 1.4 GB returned.'));
    vi.mocked(invoke).mockImplementation(async () => undefined);
  });

  it('the dashboard pressure strip reads in English', () => {
    applyLanguage('en');
    render(PressureStrip, { view: view({ memoryState: 'critical', brakedCount: 2, awayMode: true }) });
    const strip = screen.getByRole('link', { name: 'Machine pressure: open Health' });
    expect(within(strip).getByText('critical')).toBeTruthy();
    expect(within(strip).getByText('2 jobs braked · away mode on')).toBeTruthy();
    expect(within(strip).getByText('Open Health')).toBeTruthy();
  });

  it('a switch back to pt-BR re-renders the same texts in Portuguese', async () => {
    applyLanguage('en');
    pressureView.set(view());
    render(HealthPage);
    expect(screen.getByText('memory normal')).toBeTruthy();
    applyLanguage('pt-BR');
    await vi.waitFor(() => expect(screen.getByText('memória normal')).toBeTruthy());
    expect(screen.getByRole('heading', { name: 'Saúde do PC' })).toBeTruthy();
  });
});
