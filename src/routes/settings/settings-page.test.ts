// AC-44, AC-45, AC-46, AC-56: a tela Configurações preenchida com valores válidos e inválidos,
// "Salvar configurações", "Voltar aos padrões" e adicionar e remover caminho protegido pelo modal.
// AC-app-i18n-03, AC-app-i18n-04: o controle "Idioma", a troca ao vivo e a falha ao gravar.
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://localhost/settings') } }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import type { Settings, SettingsDraft, SettingsView } from '$lib/api';
import { toasts } from '$lib/toasts';
import { applyLanguage } from '$lib/i18n.svelte';
import { pressureView } from '$lib/pressure';
import { view as pressureFixture } from '$lib/pressure.fixtures';
import SettingsPage from './+page.svelte';

const AI_CALLS = {
  claude: 'claude -p --no-session-persistence --output-format json --json-schema <schema> --tools "" < prompt',
  codex: 'codex exec --ephemeral --sandbox read-only --output-schema schema.json < prompt',
  none: '(nenhuma chamada)',
};

const DEFAULTS: Settings = {
  version: 1,
  warningGb: 15,
  criticalGb: 5,
  readIntervalSecs: 60,
  aiProvider: 'claude',
  aiFallback: true,
  aiTimeoutSecs: 120,
  quarantineDir: 'D:\\CleanDev\\quarantine',
  quarantineRetentionDays: 7,
  activeProjectDays: 14,
  scanRoots: ['C:\\dev'],
  protectedPaths: [],
  startWithWindows: true,
  theme: 'dark',
};

function view(settings: Partial<Settings> = {}): SettingsView {
  return {
    settings: { ...DEFAULTS, ...settings },
    warning: null,
    dataDir: 'C:\\Users\\dev\\AppData\\Roaming\\com.cleandev.app',
    defaults: DEFAULTS,
    defaultRoot: 'C:\\dev',
    builtinProtections: [
      { path: '**\\.git', why: 'repositórios' },
      { path: '**\\release-artifacts', why: 'artefatos de release' },
    ],
    language: settings.language ?? 'pt-BR',
    languages: [
      { tag: 'pt-BR', name: 'Português (Brasil)' },
      { tag: 'en', name: 'English' },
    ],
  };
}

/** Backend simulado: guarda as configurações e responde como os comandos reais. */
function serve(initial: SettingsView, options: { languageFails?: string } = {}) {
  let current = initial;
  const calls: Array<[string, unknown]> = [];
  const mocked = vi.mocked(invoke);
  mocked.mockReset();
  mocked.mockImplementation(async (command: string, args?: unknown) => {
    calls.push([command, args]);
    const payload = args as Record<string, unknown> | undefined;
    switch (command) {
      case 'get_settings':
        return current;
      case 'save_settings': {
        const draft = payload?.draft as SettingsDraft;
        current = view({ ...current.settings, ...draft });
        return current;
      }
      case 'set_language':
        if (options.languageFails) throw options.languageFails;
        current = view({ ...current.settings, language: String(payload?.language) });
        return current;
      case 'check_quarantine_dir':
        return 840.9 * 1024 ** 3;
      case 'get_ai_calls':
        return AI_CALLS;
      case 'add_protected_path':
        current = view({ ...current.settings, protectedPaths: [...current.settings.protectedPaths, String(payload?.path)] });
        return current;
      case 'remove_protected_path':
        current = view({ ...current.settings, protectedPaths: current.settings.protectedPaths.filter((p) => p !== payload?.path) });
        return current;
      case 'add_scan_root':
        if (String(payload?.path).startsWith('D:')) throw 'A raiz precisa ficar no C:.';
        current = view({ ...current.settings, scanRoots: [...current.settings.scanRoots, String(payload?.path)] });
        return current;
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
  return calls;
}

async function renderPage() {
  render(SettingsPage);
  await screen.findByRole('heading', { name: 'Limites e leitura' });
}

function field(label: string): HTMLInputElement {
  return screen.getByLabelText(label) as HTMLInputElement;
}

async function type(label: string, text: string) {
  const input = field(label);
  await fireEvent.input(input, { target: { value: text } });
  await fireEvent.blur(input);
  return input;
}

describe('Configurações', () => {
  beforeEach(() => {
    toasts.set([]);
  });

  it('AC-44 shows the PRD defaults and masks what is typed', async () => {
    serve(view());
    await renderPage();
    expect(field('Aviso').value).toBe('15');
    expect(field('Crítico').value).toBe('5');
    expect(field('Ler o espaço a cada').value).toBe('60');
    expect(field('Desistir da IA após').value).toBe('120');
    expect(field('Pasta da quarentena').value).toBe('D:\\CleanDev\\quarantine');
    expect(field('Manter por').value).toBe('7');
    expect(field('Projeto ativo se mexido há menos de').value).toBe('14');
    expect(field('Aviso')).toHaveProperty('inputMode', 'decimal');

    const warning = await type('Aviso', '12.5x');
    expect(warning.value).toBe('12,5');
    const interval = await type('Ler o espaço a cada', '3O0');
    expect(interval.value).toBe('30');
  });

  it('AC-44 RULE-12 an invalid value shows the expected range in the field with aria-invalid, and saving is refused', async () => {
    const calls = serve(view());
    await renderPage();
    const critical = await type('Crítico', '20');
    expect(critical.getAttribute('aria-invalid')).toBe('true');
    const message = document.getElementById(critical.getAttribute('aria-describedby') ?? '');
    expect(message?.textContent).toContain('O crítico (20 GB) precisa ser menor que o aviso (15 GB).');

    const interval = await type('Ler o espaço a cada', '5');
    expect(interval.getAttribute('aria-invalid')).toBe('true');
    expect(screen.getByText('Use de 10 a 3600 segundos.')).toBeTruthy();

    const quarantine = await type('Pasta da quarentena', 'c:/quarentena');
    expect(quarantine.value).toBe('C:\\quarentena');
    expect(screen.getByText(/A quarentena no C: não libera espaço/)).toBeTruthy();

    await fireEvent.click(screen.getByRole('button', { name: 'Salvar configurações' }));
    expect(calls.some(([command]) => command === 'save_settings')).toBe(false);
    await waitFor(() => expect(document.activeElement).toBe(critical));

    // Corrigir o campo tira o erro na hora.
    await fireEvent.input(critical, { target: { value: '4,5' } });
    expect(critical.getAttribute('aria-invalid')).toBe('false');
  });

  it('AC-45 saving sends the form, shows "Configurações salvas." and "Voltar aos padrões" restores the defaults before saving', async () => {
    const calls = serve(view());
    await renderPage();
    await type('Aviso', '45');
    await type('Crítico', '4,5');
    await type('Ler o espaço a cada', '10');
    await fireEvent.click(screen.getByRole('radio', { name: /Sem IA/ }));
    expect(screen.getByText('(nenhuma chamada)')).toBeTruthy();
    await type('Pasta da quarentena', 'e:/CleanDev/q');
    await waitFor(() => expect(screen.getByText(/Pasta acessível · 840,9 GB livres no E:/)).toBeTruthy());

    await fireEvent.click(screen.getByRole('button', { name: 'Salvar configurações' }));
    await waitFor(() => expect(get(toasts).map((t) => t.message)).toContain('Configurações salvas.'));
    const draft = calls.find(([command]) => command === 'save_settings')?.[1] as { draft: SettingsDraft };
    expect(draft.draft).toMatchObject({
      warningGb: 45,
      criticalGb: 4.5,
      readIntervalSecs: 10,
      aiProvider: 'none',
      quarantineDir: 'E:\\CleanDev\\q',
      startWithWindows: true,
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Voltar aos padrões' }));
    expect(field('Aviso').value).toBe('15');
    expect(field('Crítico').value).toBe('5');
    expect(field('Pasta da quarentena').value).toBe('D:\\CleanDev\\quarantine');
    expect(screen.getByRole('radio', { name: /Claude Code/ }).getAttribute('aria-checked')).toBe('true');
    // Antes de salvar, nada mudou no backend.
    expect(calls.filter(([command]) => command === 'save_settings')).toHaveLength(1);
  });

  it('AC-46 AC-56 adds a protected pattern, keeps the built-ins without "Remover", and removes only after the modal', async () => {
    const calls = serve(view());
    await renderPage();
    const list = screen.getByRole('list', { name: 'Caminhos protegidos' });
    const builtin = within(list).getByText('**\\.git').closest('li') as HTMLElement;
    expect(builtin.textContent).toContain('embutido');
    expect(within(builtin).queryByRole('button')).toBeNull();

    await type('Proteger caminho', 'backups');
    await fireEvent.click(screen.getByRole('button', { name: 'Proteger' }));
    expect(screen.getByText('Use um caminho absoluto ou padrão, ex.: C:\\dev\\*\\backups.')).toBeTruthy();

    await type('Proteger caminho', 'c:/dev/*/backups');
    await fireEvent.click(screen.getByRole('button', { name: 'Proteger' }));
    await waitFor(() => expect(within(list).getByText('C:\\dev\\*\\backups')).toBeTruthy());
    expect(calls).toContainEqual(['add_protected_path', { path: 'C:\\dev\\*\\backups' }]);

    // Remover abre o modal; "Cancelar" não executa nada.
    await fireEvent.click(screen.getByRole('button', { name: 'Remover a proteção de C:\\dev\\*\\backups' }));
    const dialog = screen.getByRole('dialog', { name: 'Remover a proteção de C:\\dev\\*\\backups?' });
    expect(dialog.textContent).toContain('dá para proteger de novo');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(calls.some(([command]) => command === 'remove_protected_path')).toBe(false);

    // Esc também cancela.
    await fireEvent.click(screen.getByRole('button', { name: 'Remover a proteção de C:\\dev\\*\\backups' }));
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(calls.some(([command]) => command === 'remove_protected_path')).toBe(false);

    await fireEvent.click(screen.getByRole('button', { name: 'Remover a proteção de C:\\dev\\*\\backups' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Remover proteção' }));
    await waitFor(() => expect(within(list).queryByText('C:\\dev\\*\\backups')).toBeNull());
    expect(calls).toContainEqual(['remove_protected_path', { path: 'C:\\dev\\*\\backups' }]);
  });

  it('AC-46 a root outside RULE-14 is refused in the field; a valid one joins the scope and the default stays', async () => {
    serve(view());
    await renderPage();
    const roots = screen.getByRole('list', { name: 'Raízes extras' });
    expect(within(roots).getByText('padrão')).toBeTruthy();
    expect(within(roots).queryByRole('button', { name: 'Remover' })).toBeNull();

    await type('Adicionar raiz', 'D:\\projetos');
    await fireEvent.click(screen.getByRole('button', { name: 'Adicionar' }));
    await waitFor(() => expect(screen.getByText('A raiz precisa ficar no C:.')).toBeTruthy());
    expect(field('Adicionar raiz').getAttribute('aria-invalid')).toBe('true');

    await type('Adicionar raiz', 'c:/projetos');
    await fireEvent.click(screen.getByRole('button', { name: 'Adicionar' }));
    await waitFor(() => expect(within(roots).getByText('C:\\projetos')).toBeTruthy());
    expect(within(roots).getByRole('button', { name: 'Remover' })).toBeTruthy();
  });

  it("AC-16 'chamada que o app faz' shows the real argv of the chosen provider", async () => {
    const calls = serve(view());
    await renderPage();
    expect(calls.some(([command]) => command === 'get_ai_calls')).toBe(true);
    const shown = () => document.querySelector('[data-aioson-id="provider-call"]')?.textContent;
    await waitFor(() => expect(shown()).toBe(AI_CALLS.claude));
    await fireEvent.click(screen.getByRole('radio', { name: /Codex/ }));
    expect(shown()).toBe(AI_CALLS.codex);
  });
});

describe('Configurações auto-clean safety text', () => {
  it('AC-PG-54 the safety rules name the regenerable exception with auto-clean on and go back to the current text when off', async () => {
    serve(view());
    pressureView.set(pressureFixture({ autoClean: { enabled: true, waiting: null } }));
    await renderPage();
    const safety = () => document.querySelector('[data-aioson-id="settings-safety"]')?.textContent;
    expect(safety()).toContain('nada sai sem confirmação, exceto o regenerável livre na limpeza automática');
    pressureView.set(pressureFixture({ autoClean: { enabled: false, waiting: null } }));
    await waitFor(() =>
      expect(safety()).toBe('Tudo aqui é seu. As regras de segurança (nada sai sem confirmação, a IA nunca apaga) não têm chave para desligar.'),
    );
    pressureView.set(null);
  });
});

describe('Configurações language', () => {
  beforeEach(() => {
    toasts.set([]);
  });
  afterEach(() => applyLanguage('pt-BR'));

  function languageButton(name: string): HTMLElement {
    const group = screen.getByRole('group', { name: 'Idioma' });
    return within(group).getByRole('button', { name });
  }

  it('AC-app-i18n-03 "Idioma" lists one item per language file by its own name and marks the one in use', async () => {
    serve(view());
    await renderPage();
    const group = screen.getByRole('group', { name: 'Idioma' });
    expect(within(group).getAllByRole('button').map((b) => b.textContent)).toEqual(['Português (Brasil)', 'English']);
    expect(languageButton('Português (Brasil)').getAttribute('aria-pressed')).toBe('true');
    expect(languageButton('English').getAttribute('aria-pressed')).toBe('false');
  });

  it('AC-app-i18n-04 choosing English saves it and switches the screen right away, without touching the form', async () => {
    const calls = serve(view());
    await renderPage();
    await type('Aviso', '45');
    await fireEvent.click(languageButton('English'));
    await screen.findByRole('heading', { name: 'Limits and reading' });
    expect(calls).toContainEqual(['set_language', { language: 'en' }]);
    const group = screen.getByRole('group', { name: 'Language' });
    expect(within(group).getByRole('button', { name: 'English' }).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: 'Save settings' })).toBeTruthy();
    expect(document.documentElement.lang).toBe('en');
    // O que estava sendo digitado continua no campo (a troca não reinicia nada).
    expect(field('Warning').value).toBe('45');

    // "Restore defaults" e "Save settings" não mudam o idioma (RULE-app-i18n-06).
    await fireEvent.click(screen.getByRole('button', { name: 'Restore defaults' }));
    await fireEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    await waitFor(() => expect(get(toasts).map((t) => t.message)).toContain('Settings saved.'));
    const draft = calls.find(([command]) => command === 'save_settings')?.[1] as { draft: Record<string, unknown> };
    expect(draft.draft).not.toHaveProperty('language');
    expect(calls.filter(([command]) => command === 'set_language')).toHaveLength(1);
    expect(screen.getByRole('heading', { name: 'Limits and reading' })).toBeTruthy();
  });

  it('AC-app-i18n-04 a failed save keeps the previous language and shows the error', async () => {
    serve(view(), { languageFails: 'Não foi possível gravar as configurações (acesso negado).' });
    await renderPage();
    await fireEvent.click(languageButton('English'));
    await waitFor(() =>
      expect(get(toasts).map((t) => t.message)).toContain('Não foi possível gravar as configurações (acesso negado).'),
    );
    expect(languageButton('Português (Brasil)').getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('heading', { name: 'Limites e leitura' })).toBeTruthy();
  });
});
