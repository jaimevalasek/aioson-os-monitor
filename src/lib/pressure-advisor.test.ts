import { afterEach, expect, it } from 'vitest';
import { applyLanguage } from './i18n.svelte';
import { advisorLine } from './pressure-advisor';
import type { AdvisorView, PressureView } from './pressure';

function line(changes: Partial<AdvisorView>) {
  const advisor: AdvisorView = {
    status: 'done', provider: 'codex', atMs: null, reason: null,
    summary: 'Compilação em andamento.', items: [], guides: [], ...changes,
  };
  return advisorLine({ advisor } as PressureView);
}

afterEach(() => applyLanguage('pt-BR'));

it('AC-MS-11 AC-MS-15 identifies the responder and preserves both the explanation and advice', () => {
  expect(line({}).text).toBe('Compilação em andamento.');
  const reason = 'O Claude Code não está instalado.';
  const result = line({ reason });
  expect(result.label).toContain('Codex');
  expect(result.text).toContain('reserva');
  expect(result.text).toContain(reason);
  expect(result.text).toContain('Compilação em andamento.');
  expect(result.isRulesOnly).toBe(false);
});

it('AC-MS-13 AC-MS-15 AC-MS-16 discards stale advice while using local rules', () => {
  for (const status of ['off', 'unavailable', 'cancelled'] as const) {
    const reason = 'A consulta foi cancelada.';
    expect(line({ status, reason })).toEqual({ label: 'só regras', text: reason, isRulesOnly: true });
  }
});

it('AC-MS-12 AC-MS-15 explains switching in English even for an empty action list', () => {
  applyLanguage('en');
  const result = line({ provider: 'claude', summary: null, reason: 'Codex failed.' });
  expect(result.label).toContain('Claude Code');
  expect(result.text).toContain('backup');
  expect(result.text).toContain('Codex failed.');
  expect(result.text).toContain('No action suggested.');
});
