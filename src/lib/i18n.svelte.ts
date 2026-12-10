// Textos das telas por idioma (CAP-app-i18n-catalog): os mesmos arquivos de `locales/` que o backend
// embute. O idioma vem do backend (`SettingsView.language`: escolha gravada ou o do Windows) e muda
// ao vivo; `t()` lê o idioma ativo, então tudo que o chama dentro de um template ou `$derived`
// acompanha a troca. Um arquivo ilegível fica fora da lista (RULE-app-i18n-03).

export const REFERENCE = 'pt-BR';
export const FALLBACK = 'en';
const META_KEY = '_meta';

export type Text = string | { one: string; other: string };
export type Params = Record<string, string | number>;

export interface Locale {
  tag: string;
  name: string;
  texts: Record<string, Text>;
}

export interface LanguageOption {
  tag: string;
  name: string;
}

const RAW_SOURCES = import.meta.glob('../../locales/*.json', { eager: true, query: '?raw', import: 'default' }) as Record<
  string,
  string
>;

/** `../../locales/pt-BR.json` → `pt-BR`. */
function tagFromPath(path: string): string {
  return path.replace(/^.*[\\/]/, '').replace(/\.json$/, '');
}

function isText(value: unknown): value is Text {
  if (typeof value === 'string') return true;
  if (!value || typeof value !== 'object') return false;
  const forms = value as Record<string, unknown>;
  return Object.keys(forms).length === 2 && typeof forms.one === 'string' && typeof forms.other === 'string';
}

/** Lê um arquivo de idioma; `null` quando é ilegível (JSON inválido, sem nome ou valor inválido). */
export function parseLocale(tag: string, source: string): Locale | null {
  let data: unknown;
  try {
    data = JSON.parse(source);
  } catch {
    return null;
  }
  if (!data || typeof data !== 'object' || Array.isArray(data)) return null;
  const { [META_KEY]: meta, ...entries } = data as Record<string, unknown>;
  const name = (meta as { name?: unknown } | undefined)?.name;
  if (typeof name !== 'string' || !name.trim()) return null;
  const texts: Record<string, Text> = {};
  for (const [key, value] of Object.entries(entries)) {
    if (!isText(value)) return null;
    texts[key] = value;
  }
  return { tag, name: name.trim(), texts };
}

/** As variáveis (`{gb}`) de um texto, de todas as formas. */
export function placeholders(text: Text): string[] {
  const forms = typeof text === 'string' ? [text] : [text.one, text.other];
  const found = new Set<string>();
  for (const form of forms) for (const match of form.matchAll(/\{([a-z0-9_]+)\}/g)) found.add(match[1]);
  return [...found].sort();
}

/** Diferenças para a referência, apontando arquivo e chave (AC-app-i18n-10); mesmas regras do `build.rs`. */
export function compareLocales(reference: Locale, other: Locale): string[] {
  const file = `${other.tag}.json`;
  const problems: string[] = [];
  for (const [key, expected] of Object.entries(reference.texts)) {
    const found = other.texts[key];
    if (found === undefined) {
      problems.push(`${file}: falta a chave \`${key}\``);
      continue;
    }
    if (typeof expected !== typeof found) problems.push(`${file}: \`${key}\` precisa ter a mesma forma (singular/plural) de ${REFERENCE}.json`);
    const want = placeholders(expected).join(', ');
    const got = placeholders(found).join(', ');
    if (want !== got) problems.push(`${file}: \`${key}\` tem as variáveis [${got}], mas ${REFERENCE}.json tem [${want}]`);
  }
  for (const key of Object.keys(other.texts)) {
    if (!(key in reference.texts)) problems.push(`${file}: chave a mais \`${key}\` (não existe em ${REFERENCE}.json)`);
  }
  return problems;
}

export interface Catalog {
  locales: Locale[];
  languages(): LanguageOption[];
  find(tag: string): string | null;
  text(tag: string, key: string, params?: Params): string;
}

/** O catálogo a partir dos arquivos (caminho → conteúdo): a referência primeiro, os outros pela etiqueta. */
export function createCatalog(sources: Record<string, string>): Catalog {
  const locales = Object.entries(sources)
    .map(([path, source]) => parseLocale(tagFromPath(path), source))
    .filter((locale): locale is Locale => locale !== null)
    .sort((a, b) => Number(a.tag !== REFERENCE) - Number(b.tag !== REFERENCE) || a.tag.localeCompare(b.tag));
  const byTag = new Map(locales.map((locale) => [locale.tag, locale]));
  return {
    locales,
    languages: () => locales.map(({ tag, name }) => ({ tag, name })),
    find: (tag) => locales.find((locale) => locale.tag.toLowerCase() === tag.trim().toLowerCase())?.tag ?? null,
    text(tag, key, params = {}) {
      // Faltando no idioma em uso, o inglês; nunca a chave crua quando algum arquivo tem o texto.
      const found = [tag, FALLBACK, REFERENCE].map((t) => byTag.get(t)?.texts[key]).find((text) => text !== undefined);
      if (found === undefined) return key;
      const count = params.count;
      const form = typeof found === 'string' ? found : count === 1 ? found.one : found.other;
      return form.replace(/\{([a-z0-9_]+)\}/g, (whole, name: string) => (name in params ? String(params[name]) : whole));
    },
  };
}

const catalog = createCatalog(RAW_SOURCES);
const state = $state({ tag: REFERENCE, ready: false });

/** O texto no idioma em uso. Plural: `t('notify.critical.items', { count: 3 })`. */
export function t(key: string, params?: Params): string {
  return catalog.text(state.tag, key, params);
}

/** Os idiomas embutidos, cada um pelo próprio nome (AC-app-i18n-03). */
export function languages(): LanguageOption[] {
  return catalog.languages();
}

export function activeLanguage(): string {
  return state.tag;
}

/** O idioma em uso já foi aplicado (ou a leitura falhou): as telas podem aparecer. */
export function isLanguageReady(): boolean {
  return state.ready;
}

/** Aplica o idioma vindo do backend; uma etiqueta desconhecida mantém o atual. */
export function applyLanguage(tag: string | null | undefined): void {
  const found = tag ? catalog.find(tag) : null;
  if (found) {
    state.tag = found;
    if (typeof document !== 'undefined') document.documentElement.lang = found;
  }
  state.ready = true;
}

/** Sem idioma do backend (a leitura falhou): mostra a tela no idioma atual em vez de travar. */
export function markLanguageReady(): void {
  state.ready = true;
}
