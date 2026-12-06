// Máscaras e validação da tela Configurações (AC-44, AC-46, RULE-12). As faixas e as mensagens são
// as mesmas de `src-tauri/src/settings/validate.rs`, que valida de novo antes de gravar.
import type { AiProvider, Settings, SettingsDraft } from './api';

export type FieldId =
  | 'warningGb'
  | 'criticalGb'
  | 'readIntervalSecs'
  | 'aiTimeoutSecs'
  | 'quarantineDir'
  | 'quarantineRetentionDays'
  | 'activeProjectDays';

/** O formulário guarda o texto de cada campo como a máscara mostra ("12,5"). */
export interface SettingsForm {
  warningGb: string;
  criticalGb: string;
  readIntervalSecs: string;
  aiTimeoutSecs: string;
  quarantineDir: string;
  quarantineRetentionDays: string;
  activeProjectDays: string;
  aiProvider: AiProvider;
  aiFallback: boolean;
  startWithWindows: boolean;
}

export type FieldErrors = Partial<Record<FieldId, string>>;

/** Ordem dos campos na tela: o primeiro com erro recebe o foco ao salvar. */
export const FORM_FIELDS: FieldId[] = [
  'warningGb',
  'criticalGb',
  'readIntervalSecs',
  'aiTimeoutSecs',
  'quarantineDir',
  'quarantineRetentionDays',
  'activeProjectDays',
];

/** `maxlength` de cada campo, coerente com a máscara. */
export const MAX_LENGTH: Record<FieldId, number> = {
  warningGb: 5,
  criticalGb: 5,
  readIntervalSecs: 4,
  aiTimeoutSecs: 3,
  quarantineDir: 240,
  quarantineRetentionDays: 2,
  activeProjectDays: 2,
};

const GB_PATTERN = /^\d{1,3}(,\d)?$/;
const INTEGER_PATTERN = /^\d+$/;
export const ABSOLUTE_PATH = /^[A-Z]:\\[^<>:"|?*]*$/;
const PROTECTED_PATH = /^([A-Z]:\\|%[A-Z_]+%\\|\*\*\\)[^<>:"|?]+$/;

/** GB com vírgula decimal ("12,5"); inteiro sem casa ("15"). */
export function gbToField(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(1).replace('.', ',');
}

export function fieldToNumber(value: string): number {
  return Number(value.replace(',', '.'));
}

export function formFromSettings(settings: Settings): SettingsForm {
  return {
    warningGb: gbToField(settings.warningGb),
    criticalGb: gbToField(settings.criticalGb),
    readIntervalSecs: String(settings.readIntervalSecs),
    aiTimeoutSecs: String(settings.aiTimeoutSecs),
    quarantineDir: settings.quarantineDir,
    quarantineRetentionDays: String(settings.quarantineRetentionDays),
    activeProjectDays: String(settings.activeProjectDays),
    aiProvider: settings.aiProvider,
    aiFallback: settings.aiFallback,
    startWithWindows: settings.startWithWindows,
  };
}

export function draftFromForm(form: SettingsForm): SettingsDraft {
  return {
    warningGb: fieldToNumber(form.warningGb),
    criticalGb: fieldToNumber(form.criticalGb),
    readIntervalSecs: Number(form.readIntervalSecs),
    aiProvider: form.aiProvider,
    aiFallback: form.aiFallback,
    aiTimeoutSecs: Number(form.aiTimeoutSecs),
    quarantineDir: form.quarantineDir.trim(),
    quarantineRetentionDays: Number(form.quarantineRetentionDays),
    activeProjectDays: Number(form.activeProjectDays),
    startWithWindows: form.startWithWindows,
  };
}

/** GB: só dígitos e uma vírgula, ponto vira vírgula, até 3 dígitos e 1 casa. */
export function maskGb(raw: string): string {
  const parts = raw.replace(/\./g, ',').replace(/[^\d,]/g, '').split(',');
  return parts[0].slice(0, 3) + (parts.length > 1 ? ',' + parts.slice(1).join('').slice(0, 1) : '');
}

/** Caminho do Windows: `/` vira `\` e a letra do drive fica maiúscula. */
export function maskPath(raw: string): string {
  const value = raw.replace(/\//g, '\\');
  return /^[a-z]:/.test(value) ? value.charAt(0).toUpperCase() + value.slice(1) : value;
}

export function maskField(id: FieldId, raw: string): string {
  if (id === 'warningGb' || id === 'criticalGb') return maskGb(raw);
  if (id === 'quarantineDir') return maskPath(raw);
  return raw.replace(/\D/g, '').slice(0, MAX_LENGTH[id]);
}

function integerError(value: string, min: number, max: number, message: string): string | null {
  const n = Number(value);
  return !INTEGER_PATTERN.test(value) || n < min || n > max ? message : null;
}

/** Erro do campo com a faixa esperada, ou `null`. O crítico compara com o aviso do formulário. */
export function validateField(id: FieldId, form: SettingsForm): string | null {
  const value = form[id].trim();
  switch (id) {
    case 'warningGb': {
      if (!GB_PATTERN.test(value)) return 'Use um número em GB, ex.: 15 ou 12,5.';
      const n = fieldToNumber(value);
      return n < 1 || n > 200 ? 'O aviso precisa ficar entre 1 e 200 GB.' : null;
    }
    case 'criticalGb': {
      if (!GB_PATTERN.test(value)) return 'Use um número em GB, ex.: 5 ou 4,5.';
      const n = fieldToNumber(value);
      if (n < 0.5) return 'O crítico precisa ser de pelo menos 0,5 GB.';
      const warning = form.warningGb.trim();
      if (GB_PATTERN.test(warning) && n >= fieldToNumber(warning)) {
        return `O crítico (${value} GB) precisa ser menor que o aviso (${warning} GB).`;
      }
      return null;
    }
    case 'readIntervalSecs':
      return integerError(value, 10, 3600, 'Use de 10 a 3600 segundos.');
    case 'aiTimeoutSecs':
      return integerError(value, 30, 600, 'Use de 30 a 600 segundos.');
    case 'quarantineRetentionDays':
    case 'activeProjectDays':
      return integerError(value, 1, 90, 'Use de 1 a 90 dias.');
    case 'quarantineDir':
      if (!ABSOLUTE_PATH.test(value)) return 'Use um caminho absoluto, ex.: D:\\CleanDev\\quarantine.';
      if (/^C:/i.test(value)) return 'A quarentena no C: não libera espaço. Escolha outro drive, ex.: D:\\CleanDev\\quarantine.';
      return null;
  }
}

/** Todos os erros do formulário, como no "Salvar configurações". */
export function validateForm(form: SettingsForm): FieldErrors {
  const errors: FieldErrors = {};
  for (const id of FORM_FIELDS) {
    const error = validateField(id, form);
    if (error) errors[id] = error;
  }
  return errors;
}

/** "Adicionar raiz": caminho absoluto; o lugar (RULE-14) é conferido pelo backend. */
export function validateRootInput(value: string): string | null {
  const path = value.trim();
  if (!path) return 'Digite um caminho absoluto, ex.: C:\\projetos.';
  return ABSOLUTE_PATH.test(path) ? null : 'Use um caminho absoluto, ex.: C:\\projetos.';
}

/** "Proteger caminho": pasta absoluta, `%VAR%\…` ou padrão `**\…`, com `*` como curinga. */
export function validateProtectedInput(value: string): string | null {
  const path = value.trim();
  if (!path) return 'Digite um caminho, ex.: C:\\dev\\*\\backups.';
  return PROTECTED_PATH.test(path) ? null : 'Use um caminho absoluto ou padrão, ex.: C:\\dev\\*\\backups.';
}
