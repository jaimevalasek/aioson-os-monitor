// AC-PG-50, AC-PG-51, AC-PG-52: Configurações de pressão preenchidas com valores válidos e
// inválidos, "Salvar", "Restaurar padrões", o freio preventivo e o "nunca tocar" com modal.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/settings/pressure') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import type { NeverTouchItem, PressureConfig, PressureDraft, PressureSettingsView } from '$lib/pressure-settings';
import { toasts } from '$lib/toasts';
import PressureSettingsPage from './+page.svelte';

const DEFAULTS: PressureConfig = {
  version: 1,
  attentionPct: 80,
  criticalPct: 90,
  emergencyPct: 95,
  cpuSaturatedPct: 90,
  cpuWindowSecs: 60,
  pauseMaxMins: 5,
  preventiveBrake: true,
  autoClean: true,
  aiAdvisor: true,
  neverTouch: [],
};

function view(config: Partial<PressureConfig> = {}): PressureSettingsView {
  return {
    config: { ...DEFAULTS, ...config },
    defaults: DEFAULTS,
    builtins: [
      { label: 'aioson-play.exe e WebViews do Play', why: 'embutido' },
      { label: 'claude.exe · codex.exe', why: 'embutido · CLIs de agente' },
    ],
    warning: null,
    path: 'C:\\Users\\dev\\AppData\\Roaming\\com.cleandev.app\\pressure.json',
    aiChain: 'Claude Code, depois Codex, depois só regras',
  };
}

const label = (item: NeverTouchItem) => (item.exe && item.folder ? `${item.exe} em ${item.folder}` : (item.exe ?? item.folder ?? ''));

/** Backend simulado: guarda as configurações e responde como os comandos reais. */
function serve(initial: PressureSettingsView) {
  let current = initial;
  const calls: Array<[string, unknown]> = [];
  const mocked = vi.mocked(invoke);
  mocked.mockReset();
  mocked.mockImplementation(async (command: string, args?: unknown) => {
    calls.push([command, args]);
    const payload = args as Record<string, unknown> | undefined;
    switch (command) {
      case 'get_pressure_settings':
        return current;
      case 'save_pressure_settings':
        current = view({ ...current.config, ...(payload?.draft as PressureDraft) });
        return current;
      case 'set_preventive_brake':
        current = view({ ...current.config, preventiveBrake: Boolean(payload?.on) });
        return current;
      case 'set_ai_advisor':
        current = view({ ...current.config, aiAdvisor: Boolean(payload?.on) });
        return current;
      case 'set_auto_clean':
        current = view({ ...current.config, autoClean: Boolean(payload?.on) });
        return current;
      case 'add_never_touch': {
        const value = String(payload?.value);
        const item = value.toLowerCase().endsWith('.exe') ? { exe: value, folder: null } : { exe: null, folder: value };
        current = view({ ...current.config, neverTouch: [...current.config.neverTouch, item] });
        return current;
      }
      case 'remove_never_touch':
        current = view({ ...current.config, neverTouch: current.config.neverTouch.filter((i) => label(i) !== payload?.label) });
        return current;
      // A seção do aviso às sessões tem testes próprios (session-notice-section.test.ts).
      case 'get_session_notice_status':
        return [];
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
  return calls;
}

async function renderPage() {
  render(PressureSettingsPage);
  await screen.findByRole('heading', { name: 'Limiares de memória' });
}

function field(name: string): HTMLInputElement {
  return screen.getByLabelText(name) as HTMLInputElement;
}

async function type(name: string, text: string) {
  const input = field(name);
  await fireEvent.input(input, { target: { value: text } });
  await fireEvent.blur(input);
  return input;
}

describe('pressure settings screen "Configurações de pressão"', () => {
  beforeEach(() => {
    toasts.set([]);
  });

  it('AC-PG-50 shows the PRD defaults and accepts only digits', async () => {
    serve(view());
    await renderPage();
    expect(field('Atenção').value).toBe('80');
    expect(field('Crítico').value).toBe('90');
    expect(field('Emergência').value).toBe('95');
    expect(field('CPU saturada a partir de').value).toBe('90');
    expect(field('Por pelo menos').value).toBe('60');
    expect(field('Pausa no máximo').value).toBe('5');
    expect(field('Atenção')).toHaveProperty('inputMode', 'numeric');
    expect(field('Atenção').maxLength).toBe(2);
    const attention = await type('Atenção', '7x5%');
    expect(attention.value).toBe('75');
  });

  it('AC-PG-50 critical equal to emergency shows the error next to the field with aria-invalid and blocks "Salvar"', async () => {
    const calls = serve(view());
    await renderPage();
    const emergency = await type('Emergência', '90');
    expect(emergency.getAttribute('aria-invalid')).toBe('true');
    const message = document.getElementById(emergency.getAttribute('aria-describedby') ?? '');
    expect(message?.textContent).toContain('A emergência precisa ficar acima do crítico (90%).');

    await type('Por pelo menos', '5');
    expect(screen.getByText('Use de 10 a 600 segundos.')).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Salvar' }));
    expect(calls.some(([command]) => command === 'save_pressure_settings')).toBe(false);
    expect(screen.getByText('Corrija os campos marcados.')).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(emergency));

    // Mudar o crítico revalida a emergência.
    await type('Crítico', '85');
    expect(emergency.getAttribute('aria-invalid')).toBe('false');
  });

  it('AC-PG-50 "Salvar" sends the thresholds and "Restaurar padrões" brings the defaults back before saving', async () => {
    const calls = serve(view());
    await renderPage();
    await type('Atenção', '50');
    await type('Crítico', '55');
    await type('Emergência', '99');
    await type('Pausa no máximo', '15');
    await fireEvent.click(screen.getByRole('button', { name: 'Salvar' }));
    await waitFor(() => expect(get(toasts).map((t) => t.message)).toContain('Configurações salvas.'));
    const sent = calls.find(([command]) => command === 'save_pressure_settings')?.[1] as { draft: PressureDraft };
    expect(sent.draft).toEqual({ attentionPct: 50, criticalPct: 55, emergencyPct: 99, cpuSaturatedPct: 90, cpuWindowSecs: 60, pauseMaxMins: 15 });

    await fireEvent.click(screen.getByRole('button', { name: 'Restaurar padrões' }));
    expect(field('Atenção').value).toBe('80');
    expect(field('Emergência').value).toBe('95');
    expect(calls.filter(([command]) => command === 'save_pressure_settings')).toHaveLength(1);
  });

  it('AC-PG-51 the preventive brake switch applies at once', async () => {
    const calls = serve(view());
    await renderPage();
    const toggle = screen.getByRole('switch', { name: 'Freio preventivo' });
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    await fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute('aria-checked')).toBe('false'));
    expect(calls).toContainEqual(['set_preventive_brake', { on: false }]);
    expect(get(toasts).map((t) => t.message)).toContain('Freio preventivo desligado.');
  });

  it('AC-PG-51 AC-PG-47 the auto-clean switch comes on, applies at once and says where it starts', async () => {
    const calls = serve(view());
    await renderPage();
    const toggle = screen.getByRole('switch', { name: 'Limpeza automática do regenerável' });
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    expect(screen.getByText(/^Nos dois modos\. Começa no aviso de .*\. Incertos e protegidos continuam com você\.$/)).toBeTruthy();
    await fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute('aria-checked')).toBe('false'));
    expect(calls).toContainEqual(['set_auto_clean', { on: false }]);
    expect(get(toasts).map((t) => t.message)).toContain('Limpeza automática desligada.');
    await fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute('aria-checked')).toBe('true'));
    expect(calls).toContainEqual(['set_auto_clean', { on: true }]);
    expect(get(toasts).map((t) => t.message)).toContain('Limpeza automática ligada.');
  });

  it('AC-PG-51 AC-PG-43 the AI advisor switch applies at once and says rules only when off', async () => {
    const calls = serve(view());
    await renderPage();
    const toggle = screen.getByRole('switch', { name: 'IA conselheira' });
    expect(toggle.getAttribute('aria-checked')).toBe('true');
    expect(screen.getByText(/Claude Code, depois Codex, depois só regras\. Uma chamada por episódio, só com a memória abaixo de 95%\./)).toBeTruthy();
    await fireEvent.click(toggle);
    await waitFor(() => expect(toggle.getAttribute('aria-checked')).toBe('false'));
    expect(calls).toContainEqual(['set_ai_advisor', { on: false }]);
    expect(get(toasts).map((t) => t.message)).toContain('IA conselheira desligada: só regras.');
  });

  it('AC-PG-52 built-ins have a lock and no "Remover"; "Adicionar" refuses empty, bad format and duplicates', async () => {
    const calls = serve(view({ neverTouch: [{ exe: 'node.exe', folder: 'C:\\dev\\aioson-play-online\\demo' }] }));
    await renderPage();
    const list = screen.getByRole('list', { name: 'Nunca tocar' });
    const builtin = within(list).getByText('claude.exe · codex.exe').closest('li') as HTMLElement;
    expect(builtin.textContent).toContain('embutido · CLIs de agente');
    expect(within(builtin).queryByRole('button')).toBeNull();
    expect(within(list).getByText('node.exe em C:\\dev\\aioson-play-online\\demo')).toBeTruthy();

    const add = screen.getByRole('button', { name: 'Adicionar' });
    await fireEvent.click(add);
    expect(screen.getByText('Digite um executável ou uma pasta.')).toBeTruthy();
    await type('Adicionar executável ou pasta', 'redis-server');
    await fireEvent.click(add);
    expect(screen.getByText(/Use o nome do executável \(ex\.: redis-server\.exe\)/)).toBeTruthy();
    expect(field('Adicionar executável ou pasta').getAttribute('aria-invalid')).toBe('true');

    const input = await type('Adicionar executável ou pasta', 'c:/dev/meu-projeto');
    expect(input.value).toBe('C:\\dev\\meu-projeto');
    await fireEvent.click(add);
    await waitFor(() => expect(within(list).getByText('C:\\dev\\meu-projeto')).toBeTruthy());
    expect(calls).toContainEqual(['add_never_touch', { value: 'C:\\dev\\meu-projeto' }]);

    await type('Adicionar executável ou pasta', 'C:\\dev\\meu-projeto');
    await fireEvent.click(add);
    expect(screen.getByText('Esse item já está na lista.')).toBeTruthy();
  });

  it('AC-PG-52 RULE-15 "Remover" asks in the modal; cancel keeps the item and confirm removes it', async () => {
    const calls = serve(view({ neverTouch: [{ exe: 'redis-server.exe', folder: null }] }));
    await renderPage();
    await fireEvent.click(screen.getByRole('button', { name: 'Remover redis-server.exe' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Tirar redis-server.exe de "nunca tocar"?')).toBeTruthy();
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(calls.some(([command]) => command === 'remove_never_touch')).toBe(false);

    await fireEvent.click(screen.getByRole('button', { name: 'Remover redis-server.exe' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remover de nunca tocar' }));
    await waitFor(() => expect(screen.queryByText('redis-server.exe')).toBeNull());
    expect(calls).toContainEqual(['remove_never_touch', { label: 'redis-server.exe' }]);
  });
});

it('AC-MS-10 shows only the saved eligible providers in the pressure advisor help', async () => {
  serve({ ...view(), aiChain: 'Codex, depois só regras' });
  await renderPage();
  const help = document.querySelector('[data-aioson-id="ai-advisor-help"]');
  expect(help?.textContent).toContain('Codex, depois só regras');
  expect(help?.textContent).not.toContain('Claude Code');
});
