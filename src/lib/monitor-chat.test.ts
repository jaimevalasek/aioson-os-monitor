import { expect, it } from 'vitest';
import { Conversation, selectedContext } from './monitor-chat';
import type { Candidate } from './api';

it('AC-SR-11 AC-SR-18 includes only visible selectable marks', () => {
 const list = [{id:'visible',category:'uncertain'},{id:'blocked',category:'protected'}] as Candidate[];
 const result = selectedContext(list, new Set(['visible','blocked','hidden']));
 expect(result.items.map(c=>c.id)).toEqual(['visible']);
 expect(result.excluded).toBe(2);
});

it('AC-SR-13 AC-SR-14 AC-SR-32 invalidates late replies and keeps the same episode revision', () => {
 const thread = new Conversation();
 thread.sync('episode1');
 const a=thread.begin('first')!;
 expect(thread.begin('duplicate')).toBeNull();
 thread.cancel();
 const b=thread.begin('second')!;
 expect(thread.finish(a)).toBe(false);
 expect(thread.finish(b)).toBe(true);
 const revision=thread.revision;
 thread.sync('episode1');
 expect(thread.revision).toBe(revision);
 thread.sync('episode2');
 thread.sync('episode1');
 expect(thread.revision).toBeGreaterThan(revision);
 expect(thread.begin('   ')).toBeNull();
});

import { vi, afterEach, afterAll } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { invoke } from '@tauri-apps/api/core';
import type { SettingsView } from './api';
import { settingsView } from './app-state';
import { pressureView } from './pressure';
import { view } from './pressure.fixtures';
import { conversations } from './monitor-chat';
import Health from '../routes/health/+page.svelte';
import { formatClockSeconds } from './format';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(), isTauri: () => false }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

// jsdom has no layout engine. Verify the scroll request here and the actual position in WebView2.
const originalScroll = HTMLElement.prototype.scrollIntoView;
const scroll = vi.fn();
HTMLElement.prototype.scrollIntoView = scroll;
afterAll(() => {
  if (originalScroll) HTMLElement.prototype.scrollIntoView = originalScroll;
  else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
});

afterEach(() => {
  scroll.mockClear();
  pressureView.set(null);
  settingsView.set(null);
  conversations.health.turns = [];
  vi.mocked(invoke).mockReset();
});

async function openChat() {
  settingsView.set({ language: 'pt-BR', settings: { aiProvider:'codex', aiFallback:true } } as SettingsView);
  pressureView.set(view({ episodeStartedAtMs:100, readAtMs:2000 }));
  render(Health);
  await fireEvent.click(screen.getByRole('button', { name:'Perguntar ao Monitor' }));
  expect(scroll).toHaveBeenCalledWith({ block: 'nearest' });
  expect(document.activeElement).toBe(screen.getByRole('textbox', { name: 'Sua pergunta' }));
  return within(screen.getByRole('complementary', { name:'Perguntar ao Monitor' }));
}

it('AC-SR-11 AC-SR-14 AC-SR-15 AC-SR-17 renders inert provider text and dates answers by reading', async () => {
  const chat = await openChat();
  expect(invoke).not.toHaveBeenCalledWith('ask_monitor', expect.anything());
  const input = chat.getByRole('textbox');
  await fireEvent.input(input, {target:{value:'   '}});
  expect(chat.getByRole('button',{name:'Enviar'}).hasAttribute('disabled')).toBe(true);
  await fireEvent.click(chat.getByRole('button',{name:'Ocultar guia'}));
  await fireEvent.click(chat.getByRole('button',{name:'Abrir guia'}));
  await fireEvent.input(input, {target:{value:'RAM?'}});
  const answer = '<a href="file:///bad">bad</a>';
  vi.mocked(invoke).mockResolvedValueOnce({ provider:'codex', answer, readAt:2000, total:0,covered:0,findings:[],trace:[] });
  await fireEvent.click(chat.getByRole('button',{name:'Enviar'}));
  expect(await chat.findByText(answer)).toBeTruthy();
  expect(chat.queryByRole('link',{name:'bad'})).toBeNull();
  pressureView.set(view({ episodeStartedAtMs:100, readAtMs:4000 }));
  await tick();
  expect(chat.getByText('Leitura de '+formatClockSeconds(2000))).toBeTruthy();
  expect(chat.queryByText(/Análise vencida/)).toBeNull();
  pressureView.set(view({ episodeStartedAtMs:5000, readAtMs:6000 }));
  await tick();
  expect(chat.getByText(/Análise vencida/)).toBeTruthy();
});

it('AC-SR-05 AC-SR-13 drops a delayed answer during an emergency', async () => {
  const chat = await openChat();
  let resolve!: (value:unknown) => void;
  vi.mocked(invoke).mockReturnValueOnce(new Promise(done => resolve=done)).mockResolvedValue(undefined);
  await fireEvent.input(chat.getByRole('textbox'), {target:{value:'RAM?'}});
  await fireEvent.click(chat.getByRole('button',{name:'Enviar'}));
  expect(chat.getByRole('button',{name:'Cancelar consulta'})).toBeTruthy();
  pressureView.set(view({ episodeStartedAtMs:100,memoryState:'emergency' }));
  await tick();
  expect(invoke).toHaveBeenCalledWith('cancel_monitor',expect.objectContaining({scope:'health'}));
  resolve({answer:'late'});
  await tick();
  expect(chat.queryByText('late')).toBeNull();
  expect(chat.getByRole('button',{name:'Tentar de novo'}).hasAttribute('disabled')).toBe(true);
});
