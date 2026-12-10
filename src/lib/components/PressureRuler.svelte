<script lang="ts">
  // Régua de pressão: memória e CPU sobre a pauta com os limiares e o gravador dos últimos 10 min
  // (AC-PG-32, AC-PG-34: as barras são `role="meter"` com o valor atual).
  import {
    MEMORY_STATE_CHIP,
    MEMORY_STATE_INK,
    memoryStateLabel,
    RECORDER_WINDOW_MS,
    cpuNote,
    formatGb,
    formatPct,
    memoryNote,
    memorySourceText,
    type HistoryPoint,
    type PressureView,
  } from '$lib/pressure';
  import { formatClockSeconds } from '$lib/format';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    view: PressureView;
    history: HistoryPoint[];
    nowMs: number;
  }
  let { view, history, nowMs }: Props = $props();

  const sample = $derived(view.sample);
  const state = $derived(view.memoryState ?? 'normal');
  const limits = $derived(view.thresholds);
  const memory = $derived(Math.round(sample?.memoryPct ?? 0));
  const cpu = $derived(Math.round(sample?.cpuPct ?? 0));
  const memoryFill = $derived(state === 'normal' ? 'ok' : MEMORY_STATE_CHIP[state]);
  const cpuFill = $derived(cpu >= limits.cpuSaturatedPct ? 'warn' : 'ok');
  const readClock = $derived(formatClockSeconds(view.readAtMs));
  /** "5,4 de 16 GB": used GB without the unit, then the total. */
  const usedOf = (used: number, total: number) =>
    t('pressure_ruler.used_of', { used: formatGb(used).replace(' GB', ''), total: formatGb(total) });

  // Gráfico: 10 min na largura, de 30% a 100% na altura (como no protótipo).
  const W = 600;
  const H = 82;
  function y(pct: number): number {
    const clamped = Math.min(100, Math.max(30, pct));
    return H - ((clamped - 30) / 70) * H;
  }
  function line(points: HistoryPoint[], pick: (p: HistoryPoint) => number): string {
    const end = view.readAtMs;
    return points
      .filter((p) => end - p.atMs <= RECORDER_WINDOW_MS)
      .map((p) => `${(((p.atMs - (end - RECORDER_WINDOW_MS)) / RECORDER_WINDOW_MS) * W).toFixed(1)},${y(pick(p)).toFixed(1)}`)
      .join(' ');
  }
  const memLine = $derived(line(history, (p) => p.memoryPct));
  const cpuLine = $derived(line(history, (p) => p.cpuPct));
</script>

<section class="panel span-12" data-aioson-id="pressure-ruler" data-state="ready">
  <div class="panel-head">
    <span class="eyebrow" class:zinco={state !== 'normal'}>{t('pressure_ruler.eyebrow')}</span>
    <span class="mono muted">{t('pressure_ruler.reading', { clock: readClock })}</span>
  </div>
  <div class="pressure">
    <div class="p-metric">
      <div class="num-44 {MEMORY_STATE_INK[state]}" data-aioson-id="memory-pct">{memory}<small>%</small></div>
      <div class="line">
        <span class="chip {MEMORY_STATE_CHIP[state]}" data-aioson-id="memory-state"><span class="dot"></span>{t('pressure_ruler.memory_state', { state: memoryStateLabel(state) })}</span>
        {#if sample}
          <span class="mono muted" data-aioson-id="memory-source">{memorySourceText(sample)}</span>
        {/if}
      </div>
      {#if sample}
        <dl class="kv" style="margin: var(--s-2) 0 0">
          <dt>{t('pressure_ruler.physical')}</dt>
          <dd class="mono">{usedOf(sample.usedPhysBytes, sample.totalPhysBytes)} · {formatPct(sample.physicalPct)}%</dd>
          <dt>{t('pressure_ruler.committed')}</dt>
          <dd class="mono">{usedOf(sample.commitUsedBytes, sample.commitLimitBytes)} · {formatPct(sample.commitPct)}%</dd>
          <dt>cpu</dt>
          <dd class="mono">{cpuNote(view, nowMs)}</dd>
        </dl>
      {/if}
      <p class="soft" style="margin: 0; font-size: var(--t-13)">{memoryNote(view)}</p>
    </div>
    <div class="p-tracks">
      <div class="ptrack" style="margin-top: 14px">
        <span class="lbl">{t('pressure_ruler.memory')}</span>
        <div class="pbar" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow={memory} aria-label={t('pressure_ruler.memory_meter', { pct: memory })}>
          <span class="fill {memoryFill}" style:width="{memory}%"></span>
          <i class="mark warn" style:left="{limits.attentionPct}%"></i><span class="mark-label" style:left="{limits.attentionPct}%">{formatPct(limits.attentionPct)}</span>
          <i class="mark crit" style:left="{limits.criticalPct}%"></i><span class="mark-label" style:left="{limits.criticalPct}%">{formatPct(limits.criticalPct)}</span>
          <i class="mark emerg" style:left="{limits.emergencyPct}%"></i><span class="mark-label" style:left="{limits.emergencyPct + 2.5}%">{formatPct(limits.emergencyPct)}</span>
        </div>
        <span class="val">{memory}%</span>
      </div>
      <div class="ptrack" style="margin-top: 10px">
        <span class="lbl">cpu</span>
        <div class="pbar" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow={cpu} aria-label={t('pressure_ruler.cpu_meter', { pct: cpu })}>
          <span class="fill {cpuFill}" style:width="{cpu}%"></span>
          <i class="mark warn" style:left="{limits.cpuSaturatedPct}%"></i><span class="mark-label" style:left="{limits.cpuSaturatedPct}%">{formatPct(limits.cpuSaturatedPct)}</span>
        </div>
        <span class="val">{cpu}%</span>
      </div>
      <div>
        <div class="recorder" data-aioson-id="flight-recorder" data-points={history.length}>
          <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label={t('pressure_ruler.recorder_label')}>
            <line class="r-thr warn" x1="0" x2={W} y1={y(limits.criticalPct)} y2={y(limits.criticalPct)} />
            <line class="r-thr" x1="0" x2={W} y1={y(limits.emergencyPct)} y2={y(limits.emergencyPct)} />
            <polyline class="r-cpu" points={cpuLine} />
            <polyline class="r-mem" points={memLine} />
          </svg>
        </div>
        <div class="rec-legend" style="margin-top: 8px">
          <span><i></i>{t('pressure_ruler.memory')}</span><span><i class="cpu"></i>cpu</span><span><i class="thr"></i
            >{t('pressure_ruler.thresholds', { critical: formatPct(limits.criticalPct), emergency: formatPct(limits.emergencyPct) })}</span
          ><span>{t('pressure_ruler.recorder')}</span>
        </div>
      </div>
    </div>
  </div>
</section>
