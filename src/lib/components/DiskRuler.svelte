<script lang="ts">
  // Régua do C: (assinatura do produto): espaço livre sobre a Pauta, com as marcas de aviso e crítico.
  import { STATE_CHIP, STATE_LABEL, formatGbNumber, formatSize, formatThreshold, rulerScaleMax, type DiskState } from '$lib/format';

  interface Props {
    freeGb: number;
    totalGb: number;
    warningGb: number;
    criticalGb: number;
    state: DiskState;
    readingText: string;
    intervalSecs: number;
    /** Mostra o bloco "depois da limpeza" com o ganho dos itens marcados. */
    projection?: boolean;
    projectedGainGb?: number;
    compact?: boolean;
    /** Âncora do tour de primeira abertura (só no Painel). */
    tourAnchor?: string;
  }

  let {
    freeGb,
    totalGb,
    warningGb,
    criticalGb,
    state,
    readingText,
    intervalSecs,
    projection = false,
    projectedGainGb = 0,
    compact = false,
    tourAnchor,
  }: Props = $props();

  const gain = $derived(projection ? projectedGainGb : 0);
  const after = $derived(freeGb + gain);
  const max = $derived(rulerScaleMax(freeGb, gain, warningGb));
  const step = $derived(max <= 60 ? 5 : 10);
  const ticks = $derived(Array.from({ length: Math.floor(max / step) + 1 }, (_, i) => i * step));
  const usedGb = $derived(Math.max(0, totalGb - freeGb));

  function pct(value: number): string {
    return `${((Math.min(Math.max(value, 0), max) / max) * 100).toFixed(3)}%`;
  }
  function span(from: number, to: number): string {
    return `${(((Math.min(to, max) - Math.min(from, max)) / max) * 100).toFixed(3)}%`;
  }

  const trackLabel = $derived(
    `Espaço livre: ${formatGbNumber(freeGb)} GB. Aviso em ${formatThreshold(warningGb)} GB, crítico em ${formatThreshold(criticalGb)} GB.` +
      (gain > 0 ? ` Depois da limpeza marcada: ${formatGbNumber(after)} GB.` : ''),
  );
</script>

<section class="ruler" class:compact data-aioson-id="disk-ruler" data-aioson-tour={tourAnchor} aria-label="Régua do drive C:">
  <div class="ruler-head">
    <span class="ruler-drive">C:</span>
    <div>
      <div class="free-num" data-aioson-id="free-now" data-free-gb={freeGb.toFixed(3)}>
        {formatGbNumber(freeGb)}<small>GB livres</small>
      </div>
    </div>
    <div class="ruler-meta">
      <span class="chip {STATE_CHIP[state]}" data-aioson-id="disk-state" data-disk-state={state}
        ><span class="dot"></span>{STATE_LABEL[state]}</span
      >
      <span class="mono muted">aviso {formatThreshold(warningGb)} GB · crítico {formatThreshold(criticalGb)} GB</span>
    </div>
    {#if projection}
      <div class="ruler-after" data-aioson-id="ruler-projection">
        <span class="eyebrow zinco">depois da limpeza</span>
        <div class="after-num" class:idle={gain <= 0}>{formatGbNumber(after)} <small class="mono">GB</small></div>
        <span class="mono muted">{gain > 0 ? `+${formatSize(gain)} marcados` : 'nada marcado'}</span>
      </div>
    {:else}
      <div class="ruler-after">
        <span class="eyebrow">última leitura</span>
        <div class="mono soft" style="margin-top: 6px">{readingText} · a cada {intervalSecs} s</div>
      </div>
    {/if}
  </div>

  <div class="drive-mini">
    <span class="mono muted">disco inteiro</span>
    <div class="bar" role="img" aria-label="{formatGbNumber(usedGb)} de {formatGbNumber(totalGb)} GB usados">
      <span style:width="{totalGb > 0 ? ((usedGb / totalGb) * 100).toFixed(2) : 0}%"></span>
    </div>
    <span class="mono muted">{formatGbNumber(usedGb)} / {formatGbNumber(totalGb)} GB usados</span>
  </div>

  <div class="track-wrap" role="img" aria-label={trackLabel}>
    <div class="track">
      <span class="zone crit" style:left="0" style:width={pct(criticalGb)}></span>
      <span class="zone warn" style:left={pct(criticalGb)} style:width={span(criticalGb, warningGb)}></span>
      <span class="thr crit" style:left={pct(criticalGb)}></span>
      <span class="thr-label crit" style:left={pct(criticalGb)}><span class="w">crítico&nbsp;</span>{formatThreshold(criticalGb)}</span>
      <span class="thr warn" style:left={pct(warningGb)}></span>
      <span class="thr-label warn" style:left={pct(warningGb)}><span class="w">aviso&nbsp;</span>{formatThreshold(warningGb)}</span>
      <span class="proj" class:hidden={gain <= 0} style:left={pct(freeGb)} style:width={span(freeGb, after)}></span>
      <span class="now" style:left={pct(freeGb)}></span>
      {#if freeGb > max * 0.07 && freeGb < max * 0.88}
        <span class="now-label" style:left={pct(freeGb)}>agora {formatGbNumber(freeGb)}</span>
      {/if}
      {#each ticks as tick (tick)}
        <span class="tick-mark" style:left={pct(tick)}></span>
        {#if tick === 0}<span class="tick" style:left="0">0</span>{/if}
        {#if tick === max}<span class="tick end" style:left="100%">{max} GB</span>{/if}
      {/each}
    </div>
  </div>

  <div class="ruler-legend">
    <span><i style:background="var(--marfim)"></i>agora</span>
    {#if projection}<span><i style:background="var(--zinco)"></i>ganho dos itens marcados</span>{/if}
    <span><i style:background="var(--cobre-wash)" style:border="1px solid var(--cobre)"></i>faixa de aviso</span>
    <span><i style:background="var(--perigo-wash)" style:border="1px solid var(--perigo)"></i>faixa crítica</span>
    <span>escala: últimos {max} GB livres</span>
  </div>
</section>
