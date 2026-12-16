// Configurações de pressão (AC-PG-50 a AC-PG-52): API de `pressure.json`, máscara de dígitos e
// validação ao sair do campo e ao salvar. As faixas e as mensagens são as mesmas de
// `src-tauri/src/pressure/config.rs`, que valida de novo antes de gravar.
import { invoke } from '@tauri-apps/api/core';
import type { SaveSettingsError } from './api';
import { t } from './i18n.svelte';
import { ABSOLUTE_PATH, maskPath } from './settings-validation';

export interface NeverTouchItem {
  exe: string | null;
  folder: string | null;
}

export interface PressureConfig {
  version: number;
  attentionPct: number;
  criticalPct: number;
  emergencyPct: number;
  cpuSaturatedPct: number;
  cpuWindowSecs: number;
  pauseMaxMins: number;
  preventiveBrake: boolean;
  extraRelief?: boolean;
  autoClean: boolean;
  aiAdvisor: boolean;
  neverTouch: NeverTouchItem[];
}

export interface BuiltinNeverTouch {
  label: string;
  why: string;
}

export interface PressureSettingsView {
  config: PressureConfig;
  defaults: PressureConfig;
  builtins: BuiltinNeverTouch[];
  warning: string | null;
  path: string;
  /** A ordem da IA conselheira com o provedor das Configurações: "Claude Code, depois Codex, depois só regras". */
  aiChain: string;
}

export interface PressureDraft {
  attentionPct: number;
  criticalPct: number;
  emergencyPct: number;
  cpuSaturatedPct: number;
  cpuWindowSecs: number;
  pauseMaxMins: number;
}

/** Recusa do "Salvar": a mensagem geral e o erro de cada campo (mesma forma das Configurações). */
export type PressureSaveError = SaveSettingsError;

export function getPressureSettings(): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('get_pressure_settings');
}

export function savePressureSettings(draft: PressureDraft): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('save_pressure_settings', { draft });
}

export function setExtraRelief(on: boolean): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('set_extra_relief', { on });
}

export function setPreventiveBrake(on: boolean): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('set_preventive_brake', { on });
}

/** Interruptor da IA conselheira: vale na hora; desligada, a escada segue só com regras (AC-PG-43, AC-PG-51). */
export function setAiAdvisor(on: boolean): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('set_ai_advisor', { on });
}

/** Interruptor da limpeza automática do regenerável: vale na hora (AC-PG-47, AC-PG-51). */
export function setAutoClean(on: boolean): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('set_auto_clean', { on });
}

export function addNeverTouch(value: string): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('add_never_touch', { value });
}

export function addNeverTouchTree(treeId: string): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('add_never_touch_tree', { treeId });
}

export function removeNeverTouch(label: string): Promise<PressureSettingsView> {
  return invoke<PressureSettingsView>('remove_never_touch', { label });
}

// ---------- formulário ----------

export type PressureFieldId = keyof PressureDraft;

/** O formulário guarda o texto de cada campo como a máscara mostra. */
export type PressureForm = Record<PressureFieldId, string>;
export type PressureFieldErrors = Partial<Record<PressureFieldId, string>>;

/** Ordem na tela: o primeiro campo com erro recebe o foco ao salvar. */
export const PRESSURE_FIELDS: PressureFieldId[] = [
  'attentionPct',
  'criticalPct',
  'emergencyPct',
  'cpuSaturatedPct',
  'cpuWindowSecs',
  'pauseMaxMins',
];

/** `maxlength` coerente com a máscara de dígitos. */
export const PRESSURE_MAX_LENGTH: Record<PressureFieldId, number> = {
  attentionPct: 2,
  criticalPct: 2,
  emergencyPct: 2,
  cpuSaturatedPct: 3,
  cpuWindowSecs: 3,
  pauseMaxMins: 2,
};

const MEMORY_PCT: [number, number] = [50, 99];

export function pressureFormFrom(config: PressureConfig): PressureForm {
  return Object.fromEntries(PRESSURE_FIELDS.map((id) => [id, String(config[id])])) as PressureForm;
}

export function pressureDraftFrom(form: PressureForm): PressureDraft {
  return Object.fromEntries(PRESSURE_FIELDS.map((id) => [id, Number(form[id])])) as unknown as PressureDraft;
}

/** Só dígitos, até o tamanho do campo. */
export function maskPressureField(id: PressureFieldId, raw: string): string {
  return raw.replace(/\D/g, '').slice(0, PRESSURE_MAX_LENGTH[id]);
}

function outOf(value: string, [min, max]: [number, number]): boolean {
  const n = Number(value);
  return !/^\d+$/.test(value) || n < min || n > max;
}

/** O erro de um campo agora, olhando os vizinhos da ordem atenção < crítico < emergência. */
export function validatePressureField(id: PressureFieldId, form: PressureForm): string | null {
  const memoryMessage = () => t('pressure_settings.error.memory_range');
  const { attentionPct: a, criticalPct: c, emergencyPct: e } = form;
  switch (id) {
    case 'attentionPct':
      if (outOf(a, MEMORY_PCT)) return memoryMessage();
      return !outOf(c, MEMORY_PCT) && Number(a) >= Number(c) ? t('pressure_settings.error.attention_below', { pct: c }) : null;
    case 'criticalPct':
      return outOf(c, MEMORY_PCT) ? memoryMessage() : null;
    case 'emergencyPct':
      if (outOf(e, MEMORY_PCT)) return memoryMessage();
      return !outOf(c, MEMORY_PCT) && Number(c) >= Number(e) ? t('pressure_settings.error.emergency_above', { pct: c }) : null;
    case 'cpuSaturatedPct':
      return outOf(form.cpuSaturatedPct, [50, 100]) ? t('pressure_settings.error.cpu_range') : null;
    case 'cpuWindowSecs':
      return outOf(form.cpuWindowSecs, [10, 600]) ? t('pressure_settings.error.window_range') : null;
    case 'pauseMaxMins':
      return outOf(form.pauseMaxMins, [1, 15]) ? t('pressure_settings.error.pause_range') : null;
  }
}

export function validatePressureForm(form: PressureForm): PressureFieldErrors {
  const errors: PressureFieldErrors = {};
  for (const id of PRESSURE_FIELDS) {
    const error = validatePressureField(id, form);
    if (error) errors[id] = error;
  }
  return errors;
}

// ---------- nunca tocar ----------

const EXE_NAME = /^[^\\/:*?"<>|]+\.exe$/i;

/** A mesma máscara de caminho de Configurações (barra invertida, drive em maiúscula). */
export const maskNeverTouch = maskPath;

/** Como a lista mostra: `node.exe`, `C:\dev\demo` ou `node.exe em C:\dev\demo` (in the active language). */
export function neverTouchLabel(item: NeverTouchItem): string {
  if (item.exe && item.folder) return t('never_touch.pair', { exe: item.exe, folder: item.folder });
  return item.exe ?? item.folder ?? '';
}

/**
 * The identity `remove_never_touch` matches (`NeverTouchItem::label` in `pressure/config.rs`).
 * It never follows the language, so removing works in any language (RULE-app-i18n-07).
 */
export function neverTouchKey(item: NeverTouchItem): string {
  if (item.exe && item.folder) return `${item.exe} em ${item.folder}`;
  return item.exe ?? item.folder ?? '';
}

function normalized(value: string): string {
  return value.trim().toLowerCase().replace(/\\+$/, '');
}

/** Validação local de "Adicionar": vazio, formato e duplicado (o backend confere de novo). */
export function validateNeverTouch(value: string, items: NeverTouchItem[]): string | null {
  const text = value.trim();
  if (!text) return t('never_touch.error.empty');
  if (!EXE_NAME.test(text) && !ABSOLUTE_PATH.test(text)) return t('never_touch.error.format');
  const isDuplicate = items.some((item) => !(item.exe && item.folder) && normalized(item.exe ?? item.folder ?? '') === normalized(text));
  return isDuplicate ? t('never_touch.error.duplicate') : null;
}
