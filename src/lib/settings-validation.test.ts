// AC-44, AC-46, RULE-12: máscaras, faixas e mensagens do formulário de Configurações.
import { afterEach, describe, expect, it } from 'vitest';
import type { Settings } from './api';
import { applyLanguage } from './i18n.svelte';
import {
  draftFromForm,
  formFromSettings,
  gbToField,
  maskField,
  maskGb,
  maskPath,
  relocalizeForm,
  validateField,
  validateForm,
  validateProtectedInput,
  validateRootInput,
  type SettingsForm,
} from './settings-validation';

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

function form(overrides: Partial<SettingsForm> = {}): SettingsForm {
  return { ...formFromSettings(DEFAULTS), ...overrides };
}

describe('AC-44 masks', () => {
  it('GB fields take digits and one decimal comma; a dot becomes a comma', () => {
    expect(maskGb('12.5')).toBe('12,5');
    expect(maskGb('12,55')).toBe('12,5');
    expect(maskGb('1a2b')).toBe('12');
    expect(maskGb('2000')).toBe('200');
    expect(maskGb('4,5,6')).toBe('4,5');
  });

  it('integer fields keep only digits up to their maxlength', () => {
    expect(maskField('readIntervalSecs', '6O0s')).toBe('60');
    expect(maskField('readIntervalSecs', '123456')).toBe('1234');
    expect(maskField('aiTimeoutSecs', '1200')).toBe('120');
    expect(maskField('quarantineRetentionDays', '7 dias')).toBe('7');
  });

  it('paths use backslashes and an uppercase drive letter', () => {
    expect(maskPath('d:/CleanDev/quarantine')).toBe('D:\\CleanDev\\quarantine');
    expect(maskField('quarantineDir', 'e:/q')).toBe('E:\\q');
  });

  it('numbers go to the form with a decimal comma and back as numbers', () => {
    expect(gbToField(15)).toBe('15');
    expect(gbToField(4.5)).toBe('4,5');
    const draft = draftFromForm(form({ warningGb: '12,5', criticalGb: '4,5', readIntervalSecs: '30' }));
    expect(draft).toMatchObject({ warningGb: 12.5, criticalGb: 4.5, readIntervalSecs: 30 });
    expect(draft).not.toHaveProperty('scanRoots');
    expect(draft).not.toHaveProperty('theme');
  });
});

describe('AC-44 ranges and RULE-12', () => {
  it('the defaults are valid', () => {
    expect(validateForm(form())).toEqual({});
  });

  it('warning stays between 1 and 200 GB', () => {
    expect(validateField('warningGb', form({ warningGb: '200' }))).toBeNull();
    expect(validateField('warningGb', form({ warningGb: '0,9' }))).toBe('O aviso precisa ficar entre 1 e 200 GB.');
    expect(validateField('warningGb', form({ warningGb: '201' }))).toBe('O aviso precisa ficar entre 1 e 200 GB.');
    expect(validateField('warningGb', form({ warningGb: '' }))).toBe('Use um número em GB, ex.: 15 ou 12,5.');
  });

  it('critical is at least 0,5 GB and below the warning', () => {
    expect(validateField('criticalGb', form({ criticalGb: '4,5' }))).toBeNull();
    expect(validateField('criticalGb', form({ criticalGb: '0,4' }))).toBe('O crítico precisa ser de pelo menos 0,5 GB.');
    expect(validateField('criticalGb', form({ criticalGb: '20' }))).toBe('O crítico (20 GB) precisa ser menor que o aviso (15 GB).');
    expect(validateField('criticalGb', form({ warningGb: '12,5', criticalGb: '12,5' }))).toBe(
      'O crítico (12,5 GB) precisa ser menor que o aviso (12,5 GB).',
    );
  });

  it('interval, AI timeout and days reject the edges outside', () => {
    expect(validateForm(form({ readIntervalSecs: '9', aiTimeoutSecs: '601', quarantineRetentionDays: '0', activeProjectDays: '91' }))).toEqual({
      readIntervalSecs: 'Use de 10 a 3600 segundos.',
      aiTimeoutSecs: 'Use de 30 a 600 segundos.',
      quarantineRetentionDays: 'Use de 1 a 90 dias.',
      activeProjectDays: 'Use de 1 a 90 dias.',
    });
    expect(validateForm(form({ readIntervalSecs: '10', aiTimeoutSecs: '30', quarantineRetentionDays: '1', activeProjectDays: '90' }))).toEqual({});
    expect(validateForm(form({ readIntervalSecs: '3600', aiTimeoutSecs: '600' }))).toEqual({});
  });

  it('the quarantine folder is absolute and off C:', () => {
    expect(validateField('quarantineDir', form({ quarantineDir: 'E:\\Q' }))).toBeNull();
    expect(validateField('quarantineDir', form({ quarantineDir: 'C:\\quarentena' }))).toBe(
      'A quarentena no C: não libera espaço. Escolha outro drive, ex.: D:\\CleanDev\\quarantine.',
    );
    expect(validateField('quarantineDir', form({ quarantineDir: 'quarentena' }))).toBe('Use um caminho absoluto, ex.: D:\\CleanDev\\quarantine.');
  });
});

describe('AC-46 roots and protected paths', () => {
  it('a root is an absolute path', () => {
    expect(validateRootInput('C:\\projetos')).toBeNull();
    expect(validateRootInput('')).toBe('Digite um caminho absoluto, ex.: C:\\projetos.');
    expect(validateRootInput('projetos')).toBe('Use um caminho absoluto, ex.: C:\\projetos.');
  });

  it('a protected path is a folder, a %VAR% path or a ** pattern', () => {
    for (const ok of ['C:\\dev\\*\\backups', '**\\.git', '%USERPROFILE%\\notas', 'D:\\dados']) {
      expect(validateProtectedInput(ok), ok).toBeNull();
    }
    for (const bad of ['backups', '**', '*\\x', 'C:\\a?b']) {
      expect(validateProtectedInput(bad), bad).toBe('Use um caminho absoluto ou padrão, ex.: C:\\dev\\*\\backups.');
    }
  });
});

describe('AC-app-i18n-08 GB fields follow the language decimal', () => {
  afterEach(() => applyLanguage('pt-BR'));

  it("English shows and accepts '12.5'; a typed comma becomes a point", () => {
    applyLanguage('en');
    expect(gbToField(12.5)).toBe('12.5');
    expect(gbToField(15)).toBe('15');
    expect(maskGb('12,5')).toBe('12.5');
    expect(maskGb('12.55')).toBe('12.5');
    expect(formFromSettings({ ...DEFAULTS, warningGb: 12.5, criticalGb: 4.5 })).toMatchObject({ warningGb: '12.5', criticalGb: '4.5' });
    expect(draftFromForm(form({ warningGb: '12.5', criticalGb: '4.5' }))).toMatchObject({ warningGb: 12.5, criticalGb: 4.5 });
    expect(validateField('warningGb', form({ warningGb: '12.5' }))).toBeNull();
  });

  it('English validation examples use a decimal point', () => {
    applyLanguage('en');
    expect(validateField('warningGb', form({ warningGb: '' }))).toBe('Use a number in GB, e.g. 15 or 12.5.');
    expect(validateField('criticalGb', form({ criticalGb: '' }))).toBe('Use a number in GB, e.g. 5 or 4.5.');
    expect(validateField('criticalGb', form({ criticalGb: '0.4' }))).toBe('Critical must be at least 0.5 GB.');
    expect(validateField('criticalGb', form({ warningGb: '12.5', criticalGb: '12.5' }))).toBe(
      'Critical (12.5 GB) must be lower than the warning (12.5 GB).',
    );
  });

  it('switching the language rewrites the GB fields with the new decimal', () => {
    const typed = form({ warningGb: '12,5', criticalGb: '4,5' });
    applyLanguage('en');
    expect(relocalizeForm(typed)).toMatchObject({ warningGb: '12.5', criticalGb: '4.5', readIntervalSecs: '60' });
    applyLanguage('pt-BR');
    expect(relocalizeForm({ ...typed, warningGb: '12.5' })).toMatchObject({ warningGb: '12,5', criticalGb: '4,5' });
  });
});

describe('Model settings', () => {
  it('AC-MS-04 AC-MS-07 AC-MS-08 maps legacy defaults and keeps edits separate from saved pairs', () => {
    const initial = formFromSettings(DEFAULTS);
    const standard = { model: null, effort: null };
    expect(initial.aiModels).toEqual({ claude: standard, codex: standard });
    initial.aiModels.codex = { model: 'disk-b', effort: 'high' };
    const payload = draftFromForm(initial);
    initial.aiModels.codex.effort = 'low';
    expect(payload.aiModels?.codex).toEqual({ model: 'disk-b', effort: 'high' });
    const reopened = formFromSettings({ ...DEFAULTS, ...payload, aiProvider: 'none' });
    reopened.aiModels.codex.model = 'another';
    expect(payload.aiModels?.codex.model).toBe('disk-b');
  });

  it('AC-MS-09 only accepts the inclusive total timeout range', () => {
    expect(maskField('aiTimeoutSecs', ' a6x00 s')).toBe('600');
    for (const raw of ['', '29', '601']) {
      expect(validateField('aiTimeoutSecs', form({ aiTimeoutSecs: raw }))).toBeTruthy();
    }
    for (const raw of ['30', '600']) {
      expect(validateField('aiTimeoutSecs', form({ aiTimeoutSecs: raw }))).toBeNull();
    }
  });
});
