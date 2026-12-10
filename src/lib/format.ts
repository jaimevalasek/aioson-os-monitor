// Formatação de tamanhos, estados e tempos na voz do produto. Números, datas e horas seguem o idioma
// em uso (CAP-app-i18n-format): a etiqueta do arquivo de idioma é a do `Intl` (`pt-BR`: `3,9`,
// `09/12/2026`, `14:05`; `en` = en-US: `3.9`, `12/09/2026`, `2:05 PM`). Chamadas dentro de um
// template ou `$derived` acompanham a troca de idioma, porque `activeLanguage()` é reativo.
import { activeLanguage, t } from './i18n.svelte';

/** GB como o Windows exibe (1024³ bytes), igual ao backend. */
export const BYTES_PER_GB = 1024 ** 3;

export type DiskState = 'healthy' | 'warning' | 'critical';

/** Rótulo do estado do disco no idioma em uso (getters: lidos num template, acompanham a troca). */
export const STATE_LABEL: Record<DiskState, string> = {
  get healthy() {
    return t('tray.state.healthy');
  },
  get warning() {
    return t('tray.state.warning');
  },
  get critical() {
    return t('tray.state.critical');
  },
};

/** Classe do chip de estado (`.chip.ok`, `.chip.warn`, `.chip.crit`). */
export const STATE_CHIP: Record<DiskState, string> = {
  healthy: 'ok',
  warning: 'warn',
  critical: 'crit',
};

const ONE_DECIMAL: Intl.NumberFormatOptions = { minimumFractionDigits: 1, maximumFractionDigits: 1 };
const UP_TO_TWO_DECIMALS: Intl.NumberFormatOptions = { maximumFractionDigits: 2 };
const numberFormats = new Map<string, Intl.NumberFormat>();

/** O formatador do idioma em uso, criado uma vez por idioma e opção. */
function numberFormat(options: Intl.NumberFormatOptions): Intl.NumberFormat {
  const tag = activeLanguage();
  const key = `${tag}|${JSON.stringify(options)}`;
  let found = numberFormats.get(key);
  if (!found) {
    found = new Intl.NumberFormat(tag, options);
    numberFormats.set(key, found);
  }
  return found;
}

/** O separador decimal do idioma em uso: `,` (pt-BR), `.` (en). */
export function decimalSeparator(): string {
  return numberFormat(ONE_DECIMAL).formatToParts(1.5).find((part) => part.type === 'decimal')?.value ?? '.';
}

export function bytesToGb(bytes: number): number {
  return bytes / BYTES_PER_GB;
}

/** Número de GB com uma casa: `39,2` (pt-BR), `39.2` (en). */
export function formatGbNumber(gb: number): string {
  return numberFormat(ONE_DECIMAL).format(gb);
}

/** Tamanho legível: `0 MB`, `12 KB`, `512 MB`, `1,2 GB` (pt-BR) / `1.2 GB` (en). */
export function formatSize(gb: number): string {
  if (gb <= 0) return '0 MB';
  const mb = gb * 1024;
  if (mb < 1) return `${Math.max(1, Math.round(mb * 1024))} KB`;
  if (gb < 1) return `${Math.round(mb)} MB`;
  return `${formatGbNumber(gb)} GB`;
}

/** Limite configurado, sem zeros sobrando: `15`, `15,5` (pt-BR) / `15.5` (en). */
export function formatThreshold(gb: number): string {
  return numberFormat(UP_TO_TWO_DECIMALS).format(gb);
}

/** Tempo desde a última leitura: `lido há 5 s`, `lido há 2 min`. */
export function formatReadingAgo(readAtMs: number, nowMs: number): string {
  const seconds = Math.max(1, Math.round((nowMs - readAtMs) / 1000));
  if (seconds < 60) return t('format.read_ago_seconds', { secs: seconds });
  return t('format.read_ago_minutes', { mins: Math.floor(seconds / 60) });
}

/**
 * Escala da Régua do C:: pelo menos 60 GB, arredondada para cima em dezenas com folga de 6 GB.
 * Cobre o espaço depois da limpeza e o limite de aviso, para as marcas nunca ficarem fora da régua.
 */
export function rulerScaleMax(freeGb: number, projectedGainGb = 0, warningGb = 0): number {
  const highest = Math.max(freeGb + projectedGainGb, warningGb);
  return Math.max(60, Math.ceil((highest + 6) / 10) * 10);
}

export const DAY_MS = 24 * 60 * 60 * 1000;

/** Tamanho em bytes, como `formatSize`. */
export function formatBytes(bytes: number): string {
  return formatSize(bytesToGb(bytes));
}

/** Idade de um item: `hoje`, `1 dia`, `23 dias`, `4 meses`; itens agregados por corte mostram `> 7 dias`. */
export function formatAge(newestMs: number | null, nowMs: number, olderThanDays: number | null = null): string {
  if (olderThanDays !== null) return t('format.age_older_than', { days: olderThanDays });
  if (newestMs === null) return '—';
  const days = Math.floor((nowMs - newestMs) / DAY_MS);
  if (days < 1) return t('format.today');
  if (days < 90) return t('format.age_days', { count: days });
  return t('format.age_months', { months: Math.floor(days / 30) });
}

/** Tempo relativo de um evento do projeto: `hoje`, `há 1 dia`, `há 23 dias`. */
export function formatDaysAgo(atMs: number, nowMs: number): string {
  const days = Math.floor((nowMs - atMs) / DAY_MS);
  if (days < 1) return t('format.today');
  return t('format.days_ago', { count: days });
}

/**
 * Caminho para leitura: o Git Bash grava os dois-pontos de `C:` como o caractere privado U+F03A
 * em nomes de pasta; a tela mostra `:` para o caminho fazer sentido.
 */
export function displayPath(path: string): string {
  return path.replaceAll('\uF03A', ':');
}

/** Hora de um instante: `14:32`, `09:05` (pt-BR); `2:32 PM`, `9:05 AM` (en). */
export function formatClock(atMs: number): string {
  return new Date(atMs).toLocaleTimeString(activeLanguage(), { timeStyle: 'short' });
}

/** Hora com segundos: `14:32:07` (pt-BR), `2:32:07 PM` (en). */
export function formatClockSeconds(atMs: number): string {
  return new Date(atMs).toLocaleTimeString(activeLanguage(), { timeStyle: 'medium' });
}

/** Data `09/12/2026` (pt-BR), `12/09/2026` (en). */
export function formatDate(atMs: number): string {
  return new Date(atMs).toLocaleDateString(activeLanguage(), { day: '2-digit', month: '2-digit', year: 'numeric' });
}

/** Dia e mês `09/12` (pt-BR), `12/09` (en). */
export function formatDayMonth(atMs: number): string {
  return new Date(atMs).toLocaleDateString(activeLanguage(), { day: '2-digit', month: '2-digit' });
}

/** Duração curta: `850 ms`, `12 s`, `1 min 05 s`. */
export function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return `${seconds} s`;
  return `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, '0')} s`;
}

/** Data e hora `04/12/2026 15:02` (pt-BR), `12/04/2026 3:02 PM` (en). */
export function formatDateTime(atMs: number): string {
  return `${formatDate(atMs)} ${formatClock(atMs)}`;
}
