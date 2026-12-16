import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { invoke } from '@tauri-apps/api/core';
import { get } from 'svelte/store';
import { tick } from 'svelte';
import type { BatchView, Candidate, ScanReport, SettingsView } from '$lib/api';
import { applyAiReview, applyBatchFinished, applyScanSnapshot, diskStatus, isConfirmOpen, isSelectionTouched,
  pendingSnapshot, reviewFilter, scanSnapshot, selectedIds, settingsView, toggleSelected } from '$lib/app-state';
import { conversations } from '$lib/monitor-chat';
import { selectionTotals } from '$lib/review';
import ReviewPage from './+page.svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

const GB = 1024 ** 3;
let stamp = 400;
let report: ScanReport;
const button = (name: string) => screen.getByRole('button', { name });
const click = (name: string) => fireEvent.click(button(name));
const element = (id: string) => document.querySelector('[data-aioson-id="' + id + '"]')!;
function candidate(id: string, size: number, category = 'regenerable') {
  return { id, category, ruleCategory: category, rule: 'cache', sizeBytes: size * GB,
    path: 'C:\\test\\' + id, entryCount: 1, isRecommended: true, protection: null, review: null } as Candidate;
}
function answer(ids: string[]) {
  return { answer: 'Resposta', provider: 'codex', total: ids.length, covered: ids.length, trace: [],
    findings: ids.map(id => ({ id, destination: 'keep', token: id, reason: 'unknown', why: 'Motivo ' + id, signals: {} })) };
}
async function ask() {
  await fireEvent.input(screen.getByRole('textbox', { name: 'Sua pergunta' }), {target: {value:'Posso limpar?'}});
  await fireEvent.submit(screen.getByRole('textbox', { name: 'Sua pergunta' }).closest('form')!);
  await tick();
}
const originalScroll = HTMLElement.prototype.scrollIntoView;
beforeEach(async () => {
  HTMLElement.prototype.scrollIntoView = vi.fn();
  settingsView.set({language:'pt-BR', settings:{aiProvider:'codex'}} as SettingsView);
  isConfirmOpen.set(false);
  isSelectionTouched.set(false);
  pendingSnapshot.set(null);
  report = { startedAtMs: ++stamp, ai:{status:'off'}, unread: [], roots: [], durationMs: 10,
    rules:[{ id:'cache', regenCost:'Reinstalar' }], candidates:[
      candidate('one', 6), candidate('two', 4.5), candidate('held', 4.8, 'uncertain')
    ] } as unknown as ScanReport;
  applyScanSnapshot({ report, status:'idle', progress:null, error:null });
  diskStatus.set({ drive:'C:', freeBytes:8.6*GB, totalBytes:64*GB, readAtMs:0,
    warningGb:15, criticalGb:5, state:'warning', intervalSecs:60 });
  vi.mocked(invoke).mockImplementation(async (cmd, args) => {
    if (cmd === 'ask_monitor') return answer((args as {question:{ids:string[]}}).question.ids);
    if (cmd === 'check_comparison') return ['one','two','held'];
    throw Error('stop');
  });
  render(ReviewPage);
  await fireEvent.click(element('open-monitor'));
});
afterEach(() => {
  HTMLElement.prototype.scrollIntoView = originalScroll;
  conversations.review.turns = [];
  vi.mocked(invoke).mockReset();
});

it('AC-SR-26 projects only direct bytes and counts a shared scan item once', async () => {
  expect(element('selection-total').textContent).toContain('15,3 GB');
  expect(element('selection-split').textContent).toContain('4,8 GB');
  expect(element('ruler-projection').textContent).toContain('19,1');
  toggleSelected('held');
  await tick();
  expect(element('selection-total').textContent).toContain('10,5 GB');
  expect(element('ruler-projection').textContent).toContain('19,1');
  const item = {...report.candidates[0], totalBytes: 30 * GB};
  expect(selectionTotals([item, item], new Set(['one'])).deleteBytes).toBe(6 * GB);
});

it('AC-SR-23 sends precisely the visible marks to chat and preview under two filters', async () => {
  for (const [category, ids, size] of [['regenerable',['one','two'],'10,5 GB'],['uncertain',['held'],'4,8 GB']] as const) {
    reviewFilter.update(f => ({...f, category}));
    await tick();
    expect(element('ask-monitor').textContent).toContain('Seleção · ' + ids.length + ' · ' + size + ' · Fora da consulta · ' + (3-ids.length));
    await ask();
    expect(invoke).toHaveBeenCalledWith('ask_monitor',{question:expect.objectContaining({ids})});
    await fireEvent.click(element('action-review-confirm'));
    expect(invoke).toHaveBeenCalledWith('prepare_batch',{reportStartedAtMs:stamp, ids});
    expect(get(selectedIds).size).toBe(3);
  }
});

it('AC-SR-24 refuses, accepts a subset and restores just that subset, without starting a batch', async () => {
  reviewFilter.update(f => ({...f,category:'regenerable'}));
  await tick();
  await ask();
  await click('Comparar seleção');
  expect(screen.getByRole('dialog').textContent).toContain('Reinstalar');
  await click('Cancelar');
  expect(get(selectedIds).size).toBe(3);
  await click('Comparar seleção');
  await fireEvent.click(within(screen.getByRole('dialog')).getAllByRole('checkbox')[1]);
  await click('Aplicar marcas');
  expect([...get(selectedIds)]).toEqual(['two','held']);
  await click('Desfazer marcas');
  expect(get(selectedIds)).toEqual(new Set(['one','two','held']));
  expect(vi.mocked(invoke).mock.calls.map(([cmd])=>cmd)).toEqual(['ask_monitor','check_comparison','check_comparison']);
});

it('AC-SR-25 AC-SR-33 rejects a round trip even inside a single update and an automatic review during acceptance', async () => {
  await ask();
  reviewFilter.update(f=>({...f,query:'one'}));
  reviewFilter.update(f=>({...f,query:''}));
  toggleSelected('two');
  toggleSelected('two');
  await tick();
  expect(screen.queryByRole('button',{name:'Comparar seleção'})).toBeNull();
  await ask();
  await click('Comparar seleção');
  let release!: (ids:string[])=>void;
  vi.mocked(invoke).mockReturnValueOnce(new Promise(resolve=>release=resolve));
  await click('Aplicar marcas');
  applyAiReview({...report, candidates:report.candidates.slice(1)});
  release(['one','two','held']);
  await tick();
  expect(get(selectedIds)).toEqual(new Set(['two','held']));
  expect(element('ask-monitor').textContent).toContain('Análise vencida');
  expect(vi.mocked(invoke).mock.calls.filter(([cmd])=>cmd==='ask_monitor')).toHaveLength(2);
});

it('AC-SR-23 refuses partial, duplicate or external suggestions without altering hidden marks', async () => {
  for (const ids of [['one','two'], ['one','one','held'], ['one','two','external']]) {
    vi.mocked(invoke).mockResolvedValueOnce({...answer(ids),total:3});
    await ask();
    expect(screen.queryByRole('button',{name:'Comparar seleção'})).toBeNull();
    expect(button('Preparar nova pergunta')).toBeTruthy();
    expect(get(selectedIds)).toEqual(new Set(['one','two','held']));
  }
});

it('AC-SR-23 separates explicit additions only after the user asks again', async () => {
  toggleSelected('two');
  await tick();
  await ask();
  toggleSelected('two');
  await tick();
  expect(screen.queryByRole('button',{name:'Comparar seleção'})).toBeNull();
  expect(invoke).toHaveBeenCalledTimes(1);
  const result = answer(['one','two','held']);
  result.findings[1].destination = 'delete';
  vi.mocked(invoke).mockResolvedValueOnce(result);
  await ask();
  await click('Comparar seleção');
  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.getByText('Incluídos por você desde a última consulta · 1')).toBeTruthy();
  expect(dialog.getAllByRole('checkbox')).toHaveLength(2);
  await click('Aplicar marcas');
  expect(get(selectedIds)).toEqual(new Set(['two']));
});

it('AC-SR-33 expires the comparison if another batch consumes an item', async () => {
  await ask();
  await click('Comparar seleção');
  applyBatchFinished({status:'done',items:[{candidateId:'two',status:'done'}]} as BatchView);
  await tick();
  expect(screen.queryByRole('dialog')).toBeNull();
  expect(get(selectedIds)).toEqual(new Set(['one','held']));
  expect(button('Preparar nova pergunta')).toBeTruthy();
  expect(vi.mocked(invoke).mock.calls.map(([cmd])=>cmd)).not.toContain('check_comparison');
});

it('AC-SR-24 AC-SR-33 skips consumed and newly protected items during undo', async () => {
  await ask();
  await click('Comparar seleção');
  await click('Aplicar marcas');
  expect(get(selectedIds).size).toBe(0);
  applyAiReview({...report,candidates:[report.candidates[0],{...report.candidates[2],category:'protected'}]});
  vi.mocked(invoke).mockResolvedValueOnce(['one']);
  await click('Desfazer marcas');
  expect(get(selectedIds)).toEqual(new Set(['one']));
  expect(screen.getByText(/sem validade · 2/)).toBeTruthy();
});

it('AC-SR-25 keeps the displayed report but refuses an evicted comparison after a background scan', async () => {
  await ask();
  for (const offset of [1,2]) {
    const fresh = {...report, startedAtMs:stamp+offset, candidates:[]};
    applyScanSnapshot({report:fresh,status:'idle',progress:null,error:null});
  }
  await tick();
  expect(get(scanSnapshot)?.report?.startedAtMs).toBe(stamp);
  expect(get(pendingSnapshot)?.report?.startedAtMs).toBe(stamp+2);
  await click('Comparar seleção');
  vi.mocked(invoke).mockRejectedValueOnce('Abra a nova lista e pergunte de novo.');
  await click('Aplicar marcas');
  expect(screen.getByText('Abra a nova lista e pergunte de novo.')).toBeTruthy();
  expect(get(selectedIds).size).toBe(3);
});

it('AC-SR-25 AC-SR-33 cancels late answers without disturbing the open confirmation', async () => {
  let resolve!: (value: unknown) => void;
  vi.mocked(invoke).mockReturnValueOnce(new Promise(done => resolve = done));
  await ask();
  vi.mocked(invoke).mockResolvedValueOnce({
    id:'frozen',totalBytes:15.3*GB,deleteCount:2,deleteBytes:10.5*GB,quarantineCount:1,
    quarantineBytes:4.8*GB,quarantineRetentionDays:7,quarantineDir:'D:/test',quarantineExpiresAtMs:0,
    items:report.candidates.map(c=>({...c,candidateId:c.id,action:'delete',estimatedBytes:c.sizeBytes}))
  });
  await fireEvent.click(element('action-review-confirm'));
  const modal = screen.getByRole('dialog');
  const text = modal.textContent;
  settingsView.update(view=>({...view!,settings:{...view!.settings,aiFallback:true}}));
  settingsView.update(view=>({...view!,settings:{...view!.settings,aiFallback:false}}));
  await tick();
  resolve(answer(['one','two','held']));
  await tick();
  expect(invoke).toHaveBeenCalledWith('cancel_monitor',expect.objectContaining({scope:'review'}));
  expect(get(selectedIds).size).toBe(3);
  expect(screen.getByRole('dialog').textContent).toBe(text);
  expect(screen.queryByRole('button',{name:'Comparar seleção'})).toBeNull();
});
