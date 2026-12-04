// Formatação de tamanhos, estados e tempos na voz do produto (pt-BR).

/** GB como o Windows exibe (1024³ bytes), igual ao backend. */
export const BYTES_PER_GB = 1024 ** 3;

export type DiskState = 'healthy' | 'warning' | 'critical';

export const STATE_LABEL: Record<DiskState, string> = {
  healthy: 'saudável',
  warning: 'aviso',
  critical: 'crítico',
};

/** Classe do chip de estado (`.chip.ok`, `.chip.warn`, `.chip.crit`). */
export const STATE_CHIP: Record<DiskState, string> = {
  healthy: 'ok',
  warning: 'warn',
  critical: 'crit',
};

const oneDecimal = new Intl.NumberFormat('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const upToTwoDecimals = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 2 });

export function bytesToGb(bytes: number): number {
  return bytes / BYTES_PER_GB;
}

/** Número de GB com uma casa: `39,2`. */
export function formatGbNumber(gb: number): string {
  return oneDecimal.format(gb);
}

/** Tamanho legível: `0 MB`, `12 KB`, `512 MB`, `1,2 GB`. */
export function formatSize(gb: number): string {
  if (gb <= 0) return '0 MB';
  const mb = gb * 1024;
  if (mb < 1) return `${Math.max(1, Math.round(mb * 1024))} KB`;
  if (gb < 1) return `${Math.round(mb)} MB`;
  return `${oneDecimal.format(gb)} GB`;
}

/** Limite configurado, sem zeros sobrando: `15`, `15,5`. */
export function formatThreshold(gb: number): string {
  return upToTwoDecimals.format(gb);
}

/** Tempo desde a última leitura: `lido há 5 s`, `lido há 2 min`. */
export function formatReadingAgo(readAtMs: number, nowMs: number): string {
  const seconds = Math.max(1, Math.round((nowMs - readAtMs) / 1000));
  if (seconds < 60) return `lido há ${seconds} s`;
  return `lido há ${Math.floor(seconds / 60)} min`;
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
  if (olderThanDays !== null) return `> ${olderThanDays} dias`;
  if (newestMs === null) return '—';
  const days = Math.floor((nowMs - newestMs) / DAY_MS);
  if (days < 1) return 'hoje';
  if (days === 1) return '1 dia';
  if (days < 90) return `${days} dias`;
  return `${Math.floor(days / 30)} meses`;
}

/** Tempo relativo de um evento do projeto: `hoje`, `há 1 dia`, `há 23 dias`. */
export function formatDaysAgo(atMs: number, nowMs: number): string {
  const days = Math.floor((nowMs - atMs) / DAY_MS);
  if (days < 1) return 'hoje';
  return days === 1 ? 'há 1 dia' : `há ${days} dias`;
}

/**
 * Caminho para leitura: o Git Bash grava os dois-pontos de `C:` como o caractere privado U+F03A
 * em nomes de pasta; a tela mostra `:` para o caminho fazer sentido.
 */
export function displayPath(path: string): string {
  return path.replaceAll('\uF03A', ':');
}

/** Hora `14:32` de um instante. */
export function formatClock(atMs: number): string {
  return new Date(atMs).toLocaleTimeString('pt-BR', { hour: '2-digit', minute: '2-digit' });
}

/** Duração curta: `850 ms`, `12 s`, `1 min 05 s`. */
export function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} ms`;
  const seconds = Math.round(ms / 1000);
  if (seconds < 60) return `${seconds} s`;
  return `${Math.floor(seconds / 60)} min ${String(seconds % 60).padStart(2, '0')} s`;
}

/** Data e hora `04/12/2026 15:02`. */
export function formatDateTime(atMs: number): string {
  const date = new Date(atMs);
  return `${date.toLocaleDateString('pt-BR')} ${formatClock(atMs)}`;
}
