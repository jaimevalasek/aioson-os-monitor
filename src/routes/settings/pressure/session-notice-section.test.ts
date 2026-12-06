// AC-PG-26: "Aviso às sessões dos agentes" mostra cada CLI como instalado, não instalado ou
// "confie em /hooks"; "Instalar" e "Remover" só agem depois do modal que nomeia o arquivo; um
// arquivo ilegível mostra o motivo e não oferece "Instalar".
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import SessionNoticeSection from '$lib/components/SessionNoticeSection.svelte';
import type { HookState, HookStatus } from '$lib/pressure';
import { toasts } from '$lib/toasts';

function status(cli: 'claude' | 'codex', state: HookState, reason: string | null = null): HookStatus {
  const file = cli === 'claude' ? 'C:\\Users\\dono\\.claude\\settings.json' : 'C:\\Users\\dono\\.codex\\hooks.json';
  return {
    cli,
    label: cli === 'claude' ? 'Claude Code' : 'Codex',
    file,
    backup: `${file}.cleandev-bak`,
    state,
    reason,
    events: cli === 'claude' ? ['PostToolUse', 'PostToolUseFailure', 'UserPromptSubmit'] : ['PostToolUse', 'UserPromptSubmit'],
  };
}

/** Backend simulado: o estado de cada CLI e o que "Instalar" e "Remover" fazem. */
function serve(initial: HookStatus[]) {
  let current = initial;
  const calls: Array<[string, unknown]> = [];
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (command: string, args?: unknown) => {
    calls.push([command, args]);
    const cli = (args as { cli?: string } | undefined)?.cli;
    switch (command) {
      case 'get_session_notice_status':
        return current;
      case 'install_session_notice':
        current = current.map((s) => (s.cli === cli ? status(s.cli, s.cli === 'codex' ? 'needsTrust' : 'installed') : s));
        return current;
      case 'remove_session_notice':
        current = current.map((s) => (s.cli === cli ? status(s.cli, 'notInstalled') : s));
        return current;
      default:
        throw new Error(`unexpected command ${command}`);
    }
  });
  return calls;
}

function row(cli: string): HTMLElement {
  return document.querySelector(`[data-cli="${cli}"]`) as HTMLElement;
}

beforeEach(() => toasts.set([]));

describe('AC-PG-26 session notice section', () => {
  it('shows each CLI as "instalado", "não instalado" or "confie em /hooks" with the file it changes', async () => {
    serve([status('claude', 'installed'), status('codex', 'needsTrust')]);
    render(SessionNoticeSection);
    expect(await screen.findByRole('heading', { name: 'Aviso às sessões dos agentes' })).toBeTruthy();
    await waitFor(() => expect(row('claude')).toBeTruthy());
    expect(within(row('claude')).getByText('instalado')).toBeTruthy();
    expect(within(row('claude')).getByText('C:\\Users\\dono\\.claude\\settings.json')).toBeTruthy();
    expect(within(row('codex')).getByText('confie em /hooks')).toBeTruthy();
    expect(within(row('codex')).getByText(/confie no hook do Aioson OS Monitor em/)).toBeTruthy();
  });

  it('"Instalar…" opens the modal naming the file and the backup; "Cancelar" changes nothing', async () => {
    const calls = serve([status('claude', 'notInstalled'), status('codex', 'notInstalled')]);
    render(SessionNoticeSection);
    await waitFor(() => expect(row('claude')).toBeTruthy());
    await fireEvent.click(within(row('claude')).getByRole('button', { name: 'Instalar…' }));
    const dialog = screen.getByRole('dialog');
    expect(within(dialog).getByText('Instalar o aviso no Claude Code?')).toBeTruthy();
    expect(dialog.textContent).toContain('C:\\Users\\dono\\.claude\\settings.json');
    expect(dialog.textContent).toContain('O resto do arquivo fica como está');
    expect(dialog.textContent).toContain('C:\\Users\\dono\\.claude\\settings.json.cleandev-bak');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Cancelar' }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(calls.map(([c]) => c)).toEqual(['get_session_notice_status']);
  });

  it('confirming "Instalar" installs only that CLI and Codex then asks for trust in /hooks', async () => {
    const calls = serve([status('claude', 'notInstalled'), status('codex', 'notInstalled')]);
    render(SessionNoticeSection);
    await waitFor(() => expect(row('codex')).toBeTruthy());
    await fireEvent.click(within(row('codex')).getByRole('button', { name: 'Instalar…' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Instalar' }));
    await waitFor(() => expect(within(row('codex')).getByText('confie em /hooks')).toBeTruthy());
    expect(calls).toContainEqual(['install_session_notice', { cli: 'codex' }]);
    expect(within(row('claude')).getByText('não instalado')).toBeTruthy();
    expect(get(toasts).map((t) => t.message)).toContain('Aviso instalado no Codex. Abra o Codex e confie no hook em /hooks.');
  });

  it('"Remover" confirms first and takes the entry out', async () => {
    const calls = serve([status('claude', 'installed'), status('codex', 'notInstalled')]);
    render(SessionNoticeSection);
    await waitFor(() => expect(row('claude')).toBeTruthy());
    await fireEvent.click(within(row('claude')).getByRole('button', { name: 'Remover…' }));
    const dialog = screen.getByRole('dialog');
    expect(dialog.textContent).toContain('Só a entrada do Aioson OS Monitor sai de C:\\Users\\dono\\.claude\\settings.json');
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Remover' }));
    await waitFor(() => expect(within(row('claude')).getByText('não instalado')).toBeTruthy());
    expect(calls).toContainEqual(['remove_session_notice', { cli: 'claude' }]);
  });

  it('an unreadable file shows the reason and offers no "Instalar"', async () => {
    serve([status('claude', 'unreadable', 'o arquivo não é JSON válido (EOF while parsing a list at line 1 column 34)'), status('codex', 'notInstalled')]);
    render(SessionNoticeSection);
    await waitFor(() => expect(row('claude')).toBeTruthy());
    expect(within(row('claude')).getByText('arquivo ilegível')).toBeTruthy();
    expect(within(row('claude')).getByRole('alert').textContent).toContain('o arquivo não é JSON válido');
    expect(within(row('claude')).queryByRole('button')).toBeNull();
  });

  it('a failed install shows the reason as an alert toast', async () => {
    serve([status('claude', 'notInstalled'), status('codex', 'notInstalled')]);
    vi.mocked(invoke).mockImplementation(async (command: string) => {
      if (command === 'get_session_notice_status') return [status('claude', 'notInstalled'), status('codex', 'notInstalled')];
      throw 'C:\\Users\\dono\\.claude\\settings.json: o arquivo não é JSON válido. Nada mudou.';
    });
    render(SessionNoticeSection);
    await waitFor(() => expect(row('claude')).toBeTruthy());
    await fireEvent.click(within(row('claude')).getByRole('button', { name: 'Instalar…' }));
    await fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Instalar' }));
    await waitFor(() => expect(get(toasts).some((t) => t.message.includes('Nada mudou.') && t.tone === 'alert')).toBe(true));
  });
});
