import { afterEach, describe, expect, it } from 'vitest';
import {
  BYTES_PER_GB,
  STATE_CHIP,
  STATE_LABEL,
  bytesToGb,
  decimalSeparator,
  displayPath,
  formatAge,
  formatBytes,
  formatClock,
  formatClockSeconds,
  formatDate,
  formatDateTime,
  formatDayMonth,
  formatDaysAgo,
  formatDuration,
  formatGbNumber,
  formatReadingAgo,
  formatSize,
  formatThreshold,
  rulerScaleMax,
} from './format';
import { applyLanguage } from './i18n.svelte';

describe('format', () => {
  it('AC-01 converts bytes to GB the way Windows reports them (1024³)', () => {
    expect(bytesToGb(15 * 1024 ** 3)).toBe(15);
    expect(BYTES_PER_GB).toBe(1073741824);
  });

  it('AC-06 shows the free space on the ruler with one decimal and a comma', () => {
    expect(formatGbNumber(39.2449)).toBe('39,2');
    expect(formatGbNumber(4)).toBe('4,0');
  });

  it('AC-06 formats sizes as KB, MB or GB', () => {
    expect(formatSize(0)).toBe('0 MB');
    expect(formatSize(0.5)).toBe('512 MB');
    expect(formatSize(1.84)).toBe('1,8 GB');
    expect(formatSize(1 / (1024 * 1024) * 12)).toBe('12 KB');
  });

  it('AC-06 prints thresholds without trailing zeros', () => {
    expect(formatThreshold(15)).toBe('15');
    expect(formatThreshold(15.5)).toBe('15,5');
  });

  it("AC-01 labels the three states as 'saudável', 'aviso' and 'crítico' with distinct chips", () => {
    expect(STATE_LABEL).toEqual({ healthy: 'saudável', warning: 'aviso', critical: 'crítico' });
    expect(new Set(Object.values(STATE_CHIP)).size).toBe(3);
  });

  it("AC-01 reports the reading age as 'lido há N s' and then in minutes", () => {
    expect(formatReadingAgo(1_000, 1_000)).toBe('lido há 1 s');
    expect(formatReadingAgo(0, 42_000)).toBe('lido há 42 s');
    expect(formatReadingAgo(0, 125_000)).toBe('lido há 2 min');
  });

  it('AC-06 keeps the ruler scale at 60 GB or more, rounded up to tens', () => {
    expect(rulerScaleMax(12.4)).toBe(60);
    expect(rulerScaleMax(39.2)).toBe(60);
    expect(rulerScaleMax(58)).toBe(70);
    expect(rulerScaleMax(40, 30)).toBe(80);
  });

  it('AC-44 widens the ruler scale so a warning threshold up to 200 GB stays on the ruler', () => {
    expect(rulerScaleMax(34.8, 0, 15)).toBe(60);
    expect(rulerScaleMax(34.8, 0, 70)).toBe(80);
    expect(rulerScaleMax(34.8, 0, 200)).toBe(210);
  });

  it('AC-08 shows the age of an item: today, days, months, or the cut of aggregated items', () => {
    const now = Date.UTC(2026, 11, 4, 12);
    const day = 24 * 60 * 60 * 1000;
    expect(formatAge(now - 2 * 60 * 60 * 1000, now)).toBe('hoje');
    expect(formatAge(now - day, now)).toBe('1 dia');
    expect(formatAge(now - 23 * day, now)).toBe('23 dias');
    expect(formatAge(now - 120 * day, now)).toBe('4 meses');
    expect(formatAge(null, now)).toBe('—');
    expect(formatAge(now, now, 30)).toBe('> 30 dias');
    expect(formatDaysAgo(now - 3 * day, now)).toBe('há 3 dias');
  });

  it('AC-08 shows the scan duration', () => {
    expect(formatDuration(850)).toBe('850 ms');
    expect(formatDuration(12_400)).toBe('12 s');
    expect(formatDuration(65_000)).toBe('1 min 05 s');
  });

  it('shows the Git Bash private colon of stray folders as a colon', () => {
    const stray = String.raw`C:\dev\online\C` + '\uF03A' + String.raw`\Program Files`;
    expect(displayPath(stray)).toBe(String.raw`C:\dev\online\C:\Program Files`);
  });
});

describe('AC-app-i18n-08 numbers, dates and times follow the language', () => {
  // 9 de dezembro de 2026, 14:05:30 e 09:05 no fuso de quem roda (as telas usam a hora local).
  const afternoon = new Date(2026, 11, 9, 14, 5, 30).getTime();
  const morning = new Date(2026, 11, 9, 9, 5).getTime();

  afterEach(() => applyLanguage('pt-BR'));

  it("pt-BR keeps '3,9 GB', '09/12/2026' and '14:05'", () => {
    applyLanguage('pt-BR');
    expect(decimalSeparator()).toBe(',');
    expect(formatGbNumber(3.94)).toBe('3,9');
    expect(formatBytes(3.9 * BYTES_PER_GB)).toBe('3,9 GB');
    expect(formatThreshold(12.5)).toBe('12,5');
    expect(formatDate(afternoon)).toBe('09/12/2026');
    expect(formatDayMonth(afternoon)).toBe('09/12');
    expect(formatClock(afternoon)).toBe('14:05');
    expect(formatClock(morning)).toBe('09:05');
    expect(formatClockSeconds(afternoon)).toBe('14:05:30');
    expect(formatDateTime(afternoon)).toBe('09/12/2026 14:05');
  });

  it("English (en-US) shows '3.9 GB', '12/09/2026' and '2:05 PM'", () => {
    applyLanguage('en');
    expect(decimalSeparator()).toBe('.');
    expect(formatGbNumber(3.94)).toBe('3.9');
    expect(formatBytes(3.9 * BYTES_PER_GB)).toBe('3.9 GB');
    expect(formatSize(0.5)).toBe('512 MB');
    expect(formatThreshold(12.5)).toBe('12.5');
    expect(formatDate(afternoon)).toBe('12/09/2026');
    expect(formatDayMonth(afternoon)).toBe('12/09');
    expect(formatClock(afternoon)).toBe('2:05 PM');
    expect(formatClock(morning)).toBe('9:05 AM');
    expect(formatClockSeconds(afternoon)).toBe('2:05:30 PM');
    expect(formatDateTime(afternoon)).toBe('12/09/2026 2:05 PM');
  });
});
