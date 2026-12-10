// CAP-app-i18n-catalog nas telas: os arquivos de `locales/` iguais à referência (AC-app-i18n-10), um
// idioma a mais só com o arquivo (AC-app-i18n-09), texto faltando em inglês e arquivo ilegível fora
// da lista (AC-app-i18n-11), plural e a troca ao vivo do idioma ativo.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { activeLanguage, applyLanguage, compareLocales, createCatalog, languages, parseLocale, t } from './i18n.svelte';

const LOCALES_DIR = join(process.cwd(), 'locales');
const PT_BR = readFileSync(join(LOCALES_DIR, 'pt-BR.json'), 'utf8');
const EN = readFileSync(join(LOCALES_DIR, 'en.json'), 'utf8');

/** Um idioma de teste feito como o README manda: copia `en.json`, troca o nome e um texto. */
const TEST_LANGUAGE = EN.replace('"name": "English"', '"name": "Test language"').replace(
  '"tray.menu.open": "Open Aioson OS Monitor"',
  '"tray.menu.open": "Abrir test"',
);

function catalogWith(extra: Record<string, string> = {}) {
  return createCatalog({ '/locales/pt-BR.json': PT_BR, '/locales/en.json': EN, ...extra });
}

afterEach(() => applyLanguage('pt-BR'));

describe('AC-app-i18n-10 language files match the pt-BR reference', () => {
  it('AC-app-i18n-10 every shipped file has the same keys and variables as pt-BR.json', () => {
    const reference = parseLocale('pt-BR', PT_BR)!;
    const files = readdirSync(LOCALES_DIR).filter((file) => file.endsWith('.json'));
    expect(files).toEqual(expect.arrayContaining(['pt-BR.json', 'en.json']));
    for (const file of files) {
      const locale = parseLocale(file.replace(/\.json$/, ''), readFileSync(join(LOCALES_DIR, file), 'utf8'));
      expect(locale, file).not.toBeNull();
      expect(compareLocales(reference, locale!), file).toEqual([]);
    }
  });

  it('AC-app-i18n-10 a missing key, an extra key and a renamed variable point at the file and the key', () => {
    const reference = parseLocale('pt-BR', PT_BR)!;
    const missing = parseLocale('en', EN.replace('  "tray.menu.quit": "Quit Aioson OS Monitor",\n', ''))!;
    expect(compareLocales(reference, missing)).toEqual(['en.json: falta a chave `tray.menu.quit`']);
    const extra = parseLocale('en', EN.replace('"_meta"', '"tray.menu.extra": "Extra",\n  "_meta"'))!;
    expect(compareLocales(reference, extra)).toEqual(['en.json: chave a mais `tray.menu.extra` (não existe em pt-BR.json)']);
    const renamed = parseLocale('en', EN.replace('C: below {gb} GB', 'C: below {free} GB'))!;
    expect(compareLocales(reference, renamed)).toEqual([
      'en.json: `notify.critical.title` tem as variáveis [free], mas pt-BR.json tem [gb]',
    ]);
  });
});

describe('AC-app-i18n-09 an extra language needs only its file', () => {
  it('the extra file is listed by its own name and its texts are used', () => {
    const catalog = catalogWith({ '/locales/xx.json': TEST_LANGUAGE });
    expect(catalog.languages()).toEqual([
      { tag: 'pt-BR', name: 'Português (Brasil)' },
      { tag: 'en', name: 'English' },
      { tag: 'xx', name: 'Test language' },
    ]);
    expect(catalog.text('xx', 'tray.menu.open')).toBe('Abrir test');
  });

  it('the shipped app lists "Português (Brasil)" and "English"', () => {
    expect(languages()).toEqual([
      { tag: 'pt-BR', name: 'Português (Brasil)' },
      { tag: 'en', name: 'English' },
    ]);
  });
});

describe('AC-app-i18n-11 missing texts and unreadable files', () => {
  it('a text missing in the active language shows the English text, never the raw key', () => {
    const partial = TEST_LANGUAGE.replace('  "tray.menu.quit": "Quit Aioson OS Monitor",\n', '');
    const catalog = catalogWith({ '/locales/xx.json': partial });
    expect(catalog.text('xx', 'tray.menu.quit')).toBe('Quit Aioson OS Monitor');
  });

  it('a file with invalid JSON leaves the list and the others keep working', () => {
    const catalog = catalogWith({ '/locales/xx.json': '{ not json' });
    expect(catalog.languages().map((l) => l.tag)).toEqual(['pt-BR', 'en']);
    expect(catalog.text('en', 'nav.settings')).toBe('Settings');
  });
});

describe('active language', () => {
  it('starts in pt-BR and switches every text live, with plurals and variables', () => {
    expect(activeLanguage()).toBe('pt-BR');
    expect(t('nav.settings')).toBe('Configurações');
    expect(t('notify.critical.items', { count: 1 })).toBe('1 item');
    expect(t('notify.critical.items', { count: 3 })).toBe('3 itens');
    applyLanguage('en');
    expect(document.documentElement.lang).toBe('en');
    expect(t('nav.settings')).toBe('Settings');
    expect(t('notify.critical.items', { count: 3 })).toBe('3 items');
    expect(t('nav.reading_interval', { secs: 60 })).toBe('reading C: every 60 s');
  });

  it('an unknown tag keeps the current language', () => {
    applyLanguage('en');
    applyLanguage('fr');
    expect(activeLanguage()).toBe('en');
  });
});
