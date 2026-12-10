import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import type { CompactionResult, DockerStatus, PruneOptionView } from '$lib/api';
import { dockerStage, dockerStatus, restartChoice } from '$lib/docker';
import { formatBytes } from '$lib/format';
import { applyLanguage } from '$lib/i18n.svelte';
import { toasts } from '$lib/toasts';
import DockerPage from './+page.svelte';

const GB = 1024 ** 3;
const DISK = String.raw`C:\WSL\DockerDesktopData\disk\docker_data.vhdx`;

function option(id: PruneOptionView['id'], label: string, estimatedBytes: number, isDefault: boolean, warning: string | null): PruneOptionView {
  return { id, label, hint: `${label} hint`, estimatedBytes, isDefault, warning, command: `docker --context desktop-linux ${id}` };
}

function status(overrides: Partial<DockerStatus> = {}): DockerStatus {
  return {
    engine: 'running',
    engineNote: null,
    desktopVersion: '4.88.1',
    moveNeedsUpdate: true,
    context: { name: 'desktop-linux', endpoint: 'npipe:////./pipe/dockerDesktopLinuxEngine' },
    pruneBlocked: null,
    disk: { path: DISK, sizeBytes: 118 * GB, isOnC: true, source: 'settings' },
    usage: {
      images: { sizeBytes: 32 * GB, reclaimableBytes: 20 * GB, count: 49, active: 7 },
      buildCache: { sizeBytes: 44 * GB, reclaimableBytes: 15 * GB, count: 391, active: 9 },
      containers: { sizeBytes: 1 * GB, reclaimableBytes: 0.5 * GB, count: 18, active: 8 },
      volumes: { sizeBytes: 26 * GB, reclaimableBytes: 3 * GB, count: 42, active: 9 },
    },
    pruneOptions: [
      option('build-cache', 'Cache de build sem uso', 15 * GB, true, null),
      option('dangling-images', 'Imagens órfãs', 1 * GB, true, null),
      option('unused-images', 'Todas as imagens sem uso', 20 * GB, false, 'O próximo uso baixa ou builda a imagem de novo.'),
      option('stopped-containers', 'Containers parados', 0.5 * GB, false, 'Apaga a camada gravável e a configuração desses containers.'),
      option('anonymous-volumes', 'Volumes anônimos sem uso', 0.25 * GB, false, 'Podem guardar dados de bancos criados sem volume nomeado.'),
    ],
    pairWarning: 'Containers parados e volumes anônimos juntos: dados de bancos criados sem volume nomeado se perdem.',
    runningContainers: ['aioson-postgres', 'aioson-redis'],
    distros: [
      { name: 'docker-desktop', vhdPath: String.raw`C:\WSL\DockerDesktopData\main\ext4.vhdx`, sizeBytes: 0.1 * GB, isOnC: true, isRunning: true, isDocker: true, moveHint: null },
      {
        name: 'Debian',
        vhdPath: String.raw`C:\Users\dev\AppData\Local\Packages\Debian\ext4.vhdx`,
        sizeBytes: 4 * GB,
        isOnC: true,
        isRunning: false,
        isDocker: false,
        moveHint: String.raw`wsl --shutdown e depois wsl --manage Debian --move D:\WSL\Debian (WSL 2.5 ou mais novo)`,
      },
      { name: 'Ubuntu', vhdPath: String.raw`D:\WSL\Ubuntu\ext4.vhdx`, sizeBytes: 28 * GB, isOnC: false, isRunning: true, isDocker: false, moveHint: null },
    ],
    runningDistros: ['Ubuntu', 'docker-desktop'],
    compactBlocked: 'Pare o Docker no passo 2 antes de compactar.',
    readAtMs: Date.now(),
    task: null,
    lastPrune: null,
    lastCompaction: null,
    ...overrides,
  };
}

const STOPPED: Partial<DockerStatus> = { engine: 'stopped', engineNote: 'O Docker Desktop está parado.', runningContainers: [], runningDistros: [], compactBlocked: null, pruneBlocked: 'O prune precisa dele rodando.' };

function compaction(overrides: Partial<CompactionResult> = {}): CompactionResult {
  return { path: DISK, status: 'done', beforeBytes: 118 * GB, afterBytes: 80 * GB, method: 'optimizeVhd', isDetached: true, error: null, startedAtMs: 1, finishedAtMs: 2, ...overrides };
}

function serve(current: DockerStatus, responses: Partial<Record<string, DockerStatus>> = {}) {
  const mockedInvoke = vi.mocked(invoke);
  mockedInvoke.mockReset();
  mockedInvoke.mockImplementation(async (command: string) => {
    if (command === 'get_docker_status') return current;
    if (command in responses) return responses[command];
    return undefined;
  });
  return mockedInvoke;
}

function commands(mockedInvoke: ReturnType<typeof serve>): string[] {
  return mockedInvoke.mock.calls.map(([command]) => command);
}

function checkbox(dialog: HTMLElement, label: string): HTMLElement {
  return within(dialog).getByRole('checkbox', { name: label });
}

beforeEach(() => {
  dockerStatus.set(null);
  dockerStage.set(null);
  restartChoice.set(null);
  toasts.set([]);
});

describe('Docker screen', () => {
  it('AC-38 shows the disk found by the configured location, the real usage, the context and the WSL distros on C:', async () => {
    serve(status());
    render(DockerPage);
    const disk = await screen.findByText(DISK);
    expect(disk.closest('[data-aioson-id="docker-disk"]')?.textContent).toContain(formatBytes(118 * GB));
    expect(document.body.textContent).toContain('local configurado no Docker Desktop');
    expect(screen.getByText('docker desktop 4.88.1 · contexto desktop-linux')).toBeTruthy();
    expect(document.querySelector('[data-aioson-id="docker-usage"]')?.textContent).toContain(formatBytes((32 + 44 + 1 + 26) * GB));
    const debian = document.querySelector('[data-aioson-id="distro-Debian"]')!;
    expect(debian.textContent).toContain('no C:');
    expect(debian.textContent).toContain(String.raw`wsl --manage Debian --move D:\WSL\Debian`);
    expect(document.querySelector('[data-aioson-id="distro-docker-desktop"]')?.textContent).toContain('junto com o disco do Docker');
    expect(document.querySelector('[data-aioson-id="distro-Ubuntu"]')?.textContent).not.toContain('no C:');
  });

  it('AC-38 BR-18 a blocked prune shows the explanation instead of the prune button', async () => {
    serve(status({ pruneBlocked: 'O contexto atual do Docker (build-server) aponta para tcp://10.0.0.5:2376.', pruneOptions: [], usage: null }));
    render(DockerPage);
    expect((await screen.findByText(/build-server/)).textContent).toContain('tcp://10.0.0.5:2376');
    expect(screen.queryByRole('button', { name: 'Limpar dentro do Docker…' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Pular esta etapa' })).toBeTruthy();
  });

  it("AC-39 AC-56 the prune modal opens with the safe options checked; 'Cancelar' and Esc prune nothing; confirming runs the checked options", async () => {
    const after = status({ lastPrune: { freedBytes: 16 * GB, steps: [], diskBytes: 118 * GB, finishedAtMs: 2 } });
    const mockedInvoke = serve(status(), { prune_docker: after });
    render(DockerPage);
    const open = await screen.findByRole('button', { name: 'Limpar dentro do Docker…' });

    await fireEvent.click(open);
    let dialog = screen.getByRole('dialog', { name: `Limpar ${formatBytes(16 * GB)} dentro do Docker?` });
    expect(dialog.textContent).toContain('Não dá para desfazer');
    expect(checkbox(dialog, 'Cache de build sem uso').getAttribute('aria-checked')).toBe('true');
    expect(checkbox(dialog, 'Imagens órfãs').getAttribute('aria-checked')).toBe('true');
    for (const label of ['Todas as imagens sem uso', 'Containers parados', 'Volumes anônimos sem uso']) {
      expect(checkbox(dialog, label).getAttribute('aria-checked')).toBe('false');
    }
    expect(dialog.textContent).toContain('Apaga a camada gravável');
    expect(dialog.textContent).not.toContain('nomeado se perdem');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();

    await fireEvent.click(open);
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(commands(mockedInvoke)).not.toContain('prune_docker');

    await fireEvent.click(open);
    dialog = screen.getByRole('dialog');
    await fireEvent.click(checkbox(dialog, 'Containers parados'));
    await fireEvent.click(checkbox(dialog, 'Volumes anônimos sem uso'));
    expect(within(dialog).getByRole('alert').textContent).toContain('dados de bancos criados sem volume nomeado se perdem');
    await fireEvent.click(checkbox(dialog, 'Volumes anônimos sem uso'));
    await fireEvent.click(checkbox(dialog, 'Containers parados'));
    await fireEvent.click(within(dialog).getByRole('button', { name: `Limpar ${formatBytes(16 * GB)}` }));
    await vi.waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith('prune_docker', { options: ['build-cache', 'dangling-images'] }));
    expect(await screen.findByText(`${formatBytes(16 * GB)} liberados dentro do disco virtual`)).toBeTruthy();
    expect(document.body.textContent).toContain('O C: ainda não mudou');
  });

  it('AC-39 the prune button stays disabled with nothing checked', async () => {
    serve(status());
    render(DockerPage);
    await fireEvent.click(await screen.findByRole('button', { name: 'Limpar dentro do Docker…' }));
    const dialog = screen.getByRole('dialog');
    await fireEvent.click(checkbox(dialog, 'Cache de build sem uso'));
    await fireEvent.click(checkbox(dialog, 'Imagens órfãs'));
    expect((within(dialog).getByRole('button', { name: `Limpar ${formatBytes(0)}` }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("AC-40 AC-56 'Parar o Docker…' lists the running containers and warns that every WSL distro stops; cancelling keeps everything running", async () => {
    const mockedInvoke = serve(status(), { stop_docker: status(STOPPED) });
    dockerStage.set('stop');
    render(DockerPage);
    const open = await screen.findByRole('button', { name: 'Parar o Docker…' });

    await fireEvent.click(open);
    const dialog = screen.getByRole('dialog', { name: 'Parar o Docker e o WSL agora?' });
    expect(within(dialog).getByRole('list', { name: 'Containers em execução' }).textContent).toContain('aioson-postgres');
    expect(dialog.textContent).toContain('todas as distros WSL também param (Ubuntu, docker-desktop)');
    await fireEvent.keyDown(window, { key: 'Escape' });
    await fireEvent.click(open);
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Cancelar' }));
    expect(commands(mockedInvoke)).not.toContain('stop_docker');

    await fireEvent.click(open);
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Parar 2 containers' }));
    await vi.waitFor(() => expect(commands(mockedInvoke)).toContain('stop_docker'));
    expect(await screen.findByRole('button', { name: 'Compactar o disco virtual…' })).toBeTruthy();
  });

  it("AC-41 AC-56 the compaction modal asks for the plugged-in confirmation; Esc compacts nothing; the size before and after shows", async () => {
    const done = status({ ...STOPPED, lastCompaction: compaction() });
    const mockedInvoke = serve(status(STOPPED), { compact_docker_disk: done });
    render(DockerPage);
    const open = await screen.findByRole('button', { name: 'Compactar o disco virtual…' });

    await fireEvent.click(open);
    let dialog = screen.getByRole('dialog', { name: 'Compactar o disco virtual do Docker?' });
    expect(dialog.textContent).toContain('backup dos volumes nomeados');
    expect(dialog.textContent).toContain('Não abra o Docker nem o WSL até terminar');
    const confirm = within(dialog).getByRole('button', { name: 'Compactar o disco' }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(commands(mockedInvoke)).not.toContain('compact_docker_disk');

    await fireEvent.click(open);
    dialog = screen.getByRole('dialog');
    await fireEvent.click(within(dialog).getByRole('checkbox', { name: 'O PC está na tomada' }));
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Compactar o disco' }));
    await vi.waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith('compact_docker_disk', { isPluggedInConfirmed: true }));
    const result = await screen.findByText(`docker_data.vhdx: ${formatBytes(118 * GB)} → ${formatBytes(80 * GB)}`);
    expect(result.closest('[data-aioson-id="docker-compacted"]')?.textContent).toContain('Disco desanexado.');
    expect(get(toasts).map((t) => t.message)).toContain(`O C: ganhou ${formatBytes(38 * GB)}.`);
    expect(screen.getByRole('button', { name: 'Reiniciar o Docker' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Deixar parado' })).toBeTruthy();
  });

  it("AC-41 refusing the UAC shows 'Permissão de administrador recusada' with 'Tentar de novo' and 'Pular'", async () => {
    const refused = status({ ...STOPPED, lastCompaction: compaction({ status: 'refused', afterBytes: 118 * GB, error: 'Permissão de administrador recusada' }) });
    const mockedInvoke = serve(status(STOPPED), { compact_docker_disk: refused });
    render(DockerPage);
    await fireEvent.click(await screen.findByRole('button', { name: 'Compactar o disco virtual…' }));
    const dialog = screen.getByRole('dialog');
    await fireEvent.click(within(dialog).getByRole('checkbox', { name: 'O PC está na tomada' }));
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Compactar o disco' }));

    const banner = await screen.findByRole('alert');
    expect(banner.textContent).toContain('Permissão de administrador recusada');
    expect(banner.textContent).toContain('Nada foi alterado no disco virtual');
    expect(within(banner).getByRole('button', { name: 'Tentar de novo' })).toBeTruthy();
    await fireEvent.click(within(banner).getByRole('button', { name: 'Pular' }));
    expect(screen.getByRole('button', { name: 'Reiniciar o Docker' })).toBeTruthy();
    expect(commands(mockedInvoke).filter((c) => c === 'compact_docker_disk')).toHaveLength(1);
  });

  it('AC-41 BR-19 a compaction recovered on reopening shows the result and the file state', async () => {
    serve(status({ ...STOPPED, lastCompaction: compaction({ status: 'recovered', method: 'diskpart' }) }));
    render(DockerPage);
    const banner = await screen.findByText(/O app fechou durante a compactação/);
    expect(banner.closest('[data-aioson-id="docker-compacted"]')?.textContent).toContain(`${formatBytes(118 * GB)} → ${formatBytes(80 * GB)}`);
  });

  it('AC-42 restarting runs docker desktop start; leaving it stopped runs nothing', async () => {
    const mockedInvoke = serve(status({ ...STOPPED, lastCompaction: compaction() }), { start_docker: status({ lastCompaction: compaction() }) });
    render(DockerPage);
    await fireEvent.click(await screen.findByRole('button', { name: 'Reiniciar o Docker' }));
    await vi.waitFor(() => expect(commands(mockedInvoke)).toContain('start_docker'));
    expect(await screen.findByText(/Docker Desktop rodando · 2 containers rodando/)).toBeTruthy();
  });

  it('AC-38 AC-40 with an engine that does not answer, the prune shows as skipped and the stop modal does not claim zero containers', async () => {
    serve(
      status({
        engine: 'unreachable',
        engineNote: 'O Docker Desktop está aberto, mas o engine não respondeu (sem resposta em 20 s).',
        pruneBlocked: 'O prune usa os comandos do próprio Docker e precisa dele rodando.',
        usage: null,
        pruneOptions: [],
        runningContainers: [],
      }),
    );
    render(DockerPage);
    expect((await screen.findByText(/Sem prune nesta sessão/)).textContent).toContain('precisa dele rodando');
    expect(document.querySelector('[data-aioson-id="docker-step-prune"]')?.className).toContain('skipped');
    await fireEvent.click(screen.getByRole('button', { name: 'Parar o Docker…' }));
    const dialog = screen.getByRole('dialog', { name: 'Parar o Docker e o WSL agora?' });
    expect(dialog.textContent).not.toContain('Nenhum container');
    expect(dialog.textContent).toContain('o engine não respondeu para listá-los');
    await fireEvent.keyDown(window, { key: 'Escape' });
  });

  it('AC-40 with Docker Desktop closed and a WSL distro running, the stop modal says no container runs instead of blaming the engine', async () => {
    serve(status({ ...STOPPED, runningDistros: ['Ubuntu'], compactBlocked: 'Ainda há distros WSL rodando (Ubuntu). Pare o WSL no passo 2.' }));
    render(DockerPage);
    await fireEvent.click(await screen.findByRole('button', { name: 'Parar o Docker…' }));
    const dialog = screen.getByRole('dialog', { name: 'Parar o Docker e o WSL agora?' });
    expect(dialog.textContent).toContain('Nenhum container está rodando, e todas as distros WSL também param (Ubuntu).');
    expect(dialog.textContent).not.toContain('não respondeu');
    await fireEvent.keyDown(window, { key: 'Escape' });
  });

  it('AC-43 the move guide shows the steps and the gain, and asks to update below 4.98.0', async () => {
    serve(status());
    render(DockerPage);
    const guide = (await screen.findByText('Mover o disco do Docker para o D:')).closest('section')!;
    expect(guide.textContent).toContain(`Ganho no C: hoje: ${formatBytes(118 * GB)}`);
    expect(guide.textContent).toContain('Settings › Resources › Advanced');
    expect(guide.textContent).toContain('Disk image location');
    expect(guide.querySelector('[data-aioson-id="docker-update-first"]')?.textContent).toContain('A 4.88.1 tem bugs');
    expect(guide.textContent).toContain('Atualizar o Docker Desktop para a 4.98.0 ou mais nova.');
  });

  it('AC-43 on 4.98.0 or newer the guide neither warns nor lists the update as a step', async () => {
    serve(status({ moveNeedsUpdate: false, desktopVersion: '4.101.0' }));
    render(DockerPage);
    const guide = (await screen.findByText('Mover o disco do Docker para o D:')).closest('section')!;
    expect(guide.querySelector('[data-aioson-id="docker-update-first"]')).toBeNull();
    expect(guide.textContent).not.toContain('Atualizar o Docker Desktop');
    expect(guide.textContent).toContain('Disk image location');
  });

  it('AC-43 after the move the screen says the disk is no longer on C:', async () => {
    serve(status({ moveNeedsUpdate: false, desktopVersion: '4.101.0', disk: { path: String.raw`D:\Docker\disk\docker_data.vhdx`, sizeBytes: 90 * GB, isOnC: false, source: 'settings' } }));
    render(DockerPage);
    expect(await screen.findByText('O disco do Docker não está mais no C:')).toBeTruthy();
    expect(screen.queryByText(/Atualize o Docker Desktop/)).toBeNull();
  });

  it('AC-38 BR-13 without Docker Desktop the screen explains the state', async () => {
    serve(status({ engine: 'notInstalled', engineNote: 'O Docker Desktop não está instalado neste PC: não há disco do Docker para limpar.', disk: null, usage: null, pruneOptions: [], context: null, desktopVersion: null, moveNeedsUpdate: false }));
    render(DockerPage);
    expect(await screen.findByText('Sem Docker Desktop neste PC.')).toBeTruthy();
    expect(document.body.textContent).toContain('não está instalado neste PC');
  });
});

describe('AC-app-i18n-06 Docker screen in English', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('the screen, the steps and the move guide read in English; tool names and paths stay the same', async () => {
    applyLanguage('en');
    serve(status());
    render(DockerPage);
    await screen.findByText(DISK);
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Docker disk');
    expect(screen.getByText('docker desktop 4.88.1 · context desktop-linux')).toBeTruthy();
    expect(document.body.textContent).toContain('location set in Docker Desktop');
    expect(screen.getByRole('button', { name: 'Clean inside Docker…' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Skip this step' })).toBeTruthy();
    expect(screen.getByText('Stop Docker and WSL')).toBeTruthy();
    const guide = screen.getByText('Move the Docker disk to D:').closest('section')!;
    expect(guide.textContent).toContain('Open Docker Desktop at Settings › Resources › Advanced.');
    expect(guide.querySelector('code')?.textContent).toBe('Settings › Resources › Advanced');
    expect(guide.textContent).toContain(String.raw`In Disk image location, choose a folder on D: outside the Docker installation, such as D:\Docker.`);
    expect(guide.textContent).toContain('Version 4.88.1 has bugs');
    const debian = document.querySelector('[data-aioson-id="distro-Debian"]')!;
    expect(debian.textContent).toContain('on C:');
    expect(debian.textContent).toContain('To move:');
    expect(document.querySelector('[data-aioson-id="distro-Ubuntu"]')?.textContent).toContain('running');
  });

  it('the stop and compact modals and their buttons read in English', async () => {
    applyLanguage('en');
    serve(status());
    render(DockerPage);
    dockerStage.set('stop');
    await fireEvent.click(await screen.findByRole('button', { name: 'Stop Docker…' }));
    const stop = screen.getByRole('dialog', { name: 'Stop Docker and WSL now?' });
    expect(stop.textContent).toContain('2 containers will stop');
    expect(within(stop).getByRole('button', { name: 'Stop 2 containers' })).toBeTruthy();
    expect(within(stop).getByRole('list', { name: 'Running containers' })).toBeTruthy();
  });

  it('a refused compaction shows the English refusal', async () => {
    applyLanguage('en');
    serve(status({ ...STOPPED, lastCompaction: compaction({ status: 'refused', afterBytes: null, error: 'Administrator permission refused' }) }));
    render(DockerPage);
    dockerStage.set('compact');
    expect(await screen.findByText('Nothing changed on the virtual disk. Docker is still stopped.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
  });
});

describe('AC-app-i18n-13 Docker screen after a language switch', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it('a reading made in Portuguese is not shown in English while the new reading runs', async () => {
    serve(status(STOPPED));
    const first = render(DockerPage);
    expect(await screen.findByText('O Docker Desktop está parado.')).toBeTruthy();
    first.unmount();

    applyLanguage('en');
    let answer: (value: DockerStatus) => void = () => undefined;
    vi.mocked(invoke).mockImplementation((command: string) =>
      command === 'get_docker_status' ? new Promise<DockerStatus>((resolve) => (answer = resolve)) : Promise.resolve(undefined),
    );
    render(DockerPage);
    expect(document.body.textContent).not.toContain('O Docker Desktop está parado.');
    expect(document.body.textContent).not.toContain('O prune precisa dele rodando.');
    answer(status({ ...STOPPED, engineNote: 'Docker Desktop is stopped.', pruneBlocked: 'Prune needs it running.' }));
    expect(await screen.findByText('Docker Desktop is stopped.')).toBeTruthy();
    expect(document.body.textContent).not.toContain('O Docker Desktop está parado.');
  });

  it('a reading asked in Portuguese that answers after the switch does not replace the English one', async () => {
    const answers: ((value: DockerStatus) => void)[] = [];
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation((command: string) =>
      command === 'get_docker_status' ? new Promise<DockerStatus>((resolve) => answers.push(resolve)) : Promise.resolve(undefined),
    );
    const first = render(DockerPage);
    first.unmount();
    applyLanguage('en');
    render(DockerPage);
    expect(answers).toHaveLength(2);
    answers[1](status({ ...STOPPED, engineNote: 'Docker Desktop is stopped.', pruneBlocked: 'Prune needs it running.' }));
    expect(await screen.findByText('Docker Desktop is stopped.')).toBeTruthy();
    answers[0](status(STOPPED));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(get(dockerStatus)?.engineNote).toBe('Docker Desktop is stopped.');
    expect(document.body.textContent).not.toContain('O Docker Desktop está parado.');
  });
});
