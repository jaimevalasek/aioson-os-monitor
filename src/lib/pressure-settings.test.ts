// AC-PG-50 e AC-PG-52: máscara de dígitos, faixas e ordem dos limiares com as mesmas mensagens do
// domínio, e a validação de "Adicionar" no "nunca tocar".
import { describe, expect, it } from 'vitest';
import {
  NEVER_TOUCH_DUPLICATE,
  NEVER_TOUCH_EMPTY,
  NEVER_TOUCH_FORMAT,
  maskNeverTouch,
  maskPressureField,
  neverTouchLabel,
  pressureDraftFrom,
  pressureFormFrom,
  validateNeverTouch,
  validatePressureField,
  validatePressureForm,
  type PressureConfig,
  type PressureForm,
} from './pressure-settings';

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

function form(overrides: Partial<PressureForm> = {}): PressureForm {
  return { ...pressureFormFrom(DEFAULTS), ...overrides };
}

describe('AC-PG-50 pressure thresholds', () => {
  it('only digits go in, up to the field size', () => {
    expect(maskPressureField('attentionPct', '8a5%')).toBe('85');
    expect(maskPressureField('attentionPct', '123')).toBe('12');
    expect(maskPressureField('cpuWindowSecs', '6000')).toBe('600');
    expect(maskPressureField('cpuSaturatedPct', '1,00')).toBe('100');
  });

  it('round-trips the form and the draft', () => {
    expect(pressureDraftFrom(form())).toEqual({
      attentionPct: 80,
      criticalPct: 90,
      emergencyPct: 95,
      cpuSaturatedPct: 90,
      cpuWindowSecs: 60,
      pauseMaxMins: 5,
    });
    expect(validatePressureForm(form())).toEqual({});
  });

  it('"A emergência precisa ficar acima do crítico (90%)." next to the emergency field', () => {
    expect(validatePressureField('emergencyPct', form({ emergencyPct: '90' }))).toBe('A emergência precisa ficar acima do crítico (90%).');
    expect(validatePressureField('attentionPct', form({ attentionPct: '92' }))).toBe('A atenção precisa ficar abaixo do crítico (90%).');
  });

  it('each field has its range message', () => {
    expect(validatePressureForm(form({ attentionPct: '49', criticalPct: '', emergencyPct: '100' }))).toEqual({
      attentionPct: 'Use um número de 50 a 99.',
      criticalPct: 'Use um número de 50 a 99.',
      emergencyPct: 'Use um número de 50 a 99.',
    });
    expect(validatePressureField('cpuSaturatedPct', form({ cpuSaturatedPct: '101' }))).toBe('Use um número de 50 a 100.');
    expect(validatePressureField('cpuWindowSecs', form({ cpuWindowSecs: '9' }))).toBe('Use de 10 a 600 segundos.');
    expect(validatePressureField('pauseMaxMins', form({ pauseMaxMins: '16' }))).toBe('Use de 1 a 15 minutos.');
    expect(validatePressureForm(form({ attentionPct: '50', criticalPct: '55', emergencyPct: '99', cpuSaturatedPct: '100', cpuWindowSecs: '600', pauseMaxMins: '15' }))).toEqual({});
  });
});

describe('AC-PG-52 never touch', () => {
  it('refuses empty, a bad format and a duplicate with the PRD messages', () => {
    expect(validateNeverTouch('  ', [])).toBe(NEVER_TOUCH_EMPTY);
    expect(NEVER_TOUCH_EMPTY).toBe('Digite um executável ou uma pasta.');
    expect(validateNeverTouch('redis-server', [])).toBe(NEVER_TOUCH_FORMAT);
    expect(validateNeverTouch('dev\\projeto', [])).toBe(NEVER_TOUCH_FORMAT);
    const list = [{ exe: 'redis-server.exe', folder: null }, { exe: null, folder: 'C:\\dev\\demo' }];
    expect(validateNeverTouch('REDIS-SERVER.EXE', list)).toBe(NEVER_TOUCH_DUPLICATE);
    expect(validateNeverTouch('C:\\dev\\demo\\', list)).toBe('Esse item já está na lista.');
    expect(validateNeverTouch('postgres.exe', list)).toBeNull();
    expect(validateNeverTouch('C:\\dev\\outro', list)).toBeNull();
  });

  it('uses the Settings path mask', () => {
    expect(maskNeverTouch('c:/dev/meu-projeto')).toBe('C:\\dev\\meu-projeto');
  });

  it('labels a tree pair as "{executável} em {pasta}"', () => {
    expect(neverTouchLabel({ exe: 'node.exe', folder: 'C:\\dev\\demo' })).toBe('node.exe em C:\\dev\\demo');
    expect(neverTouchLabel({ exe: 'node.exe', folder: null })).toBe('node.exe');
    expect(neverTouchLabel({ exe: null, folder: 'C:\\dev\\demo' })).toBe('C:\\dev\\demo');
  });
});
