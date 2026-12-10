<script lang="ts">
  // Faixa de pressão no Painel (AC-PG-31): estado, memória, CPU, freio e modo ausente; leva à Saúde.
  import { t } from '$lib/i18n.svelte';
  import { MEMORY_STATE_CHIP, MEMORY_STATE_INK, memorySourceText, memoryStateLabel, type PressureView } from '$lib/pressure';

  interface Props {
    view: PressureView | null;
  }
  let { view }: Props = $props();

  const BAR_COLOR = { normal: 'var(--patina)', attention: 'var(--cobre)', critical: 'var(--perigo)', emergency: 'var(--perigo)' } as const;

  const sample = $derived(view?.sample ?? null);
  const state = $derived(view?.memoryState ?? 'normal');
  const memory = $derived(Math.round(sample?.memoryPct ?? 0));
  const cpu = $derived(Math.round(sample?.cpuPct ?? 0));
  const braked = $derived(view?.brakedCount ?? 0);
</script>

<a
  class="panel span-12 link p-strip"
  href="/health"
  data-aioson-id="pressure-strip"
  data-state={!view ? 'loading' : sample ? 'ready' : 'error'}
  aria-label={t('pressure_strip.aria')}
>
  <span class="eyebrow" class:zinco={state !== 'normal'}>{t('pressure_strip.eyebrow')}</span>
  {#if !view}
    <span class="mono muted">{t('pressure_strip.loading')}</span>
  {:else if !sample}
    <span class="mono muted">{t('pressure_strip.error')}</span>
  {:else}
    <span class="ps-item"><span class="mono muted">{t('pressure_strip.memory')}</span><b class={MEMORY_STATE_INK[state]} data-aioson-id="strip-memory">{memory}%</b><span
        class="mono muted"
        data-aioson-id="strip-memory-source">{memorySourceText(sample)}</span
      ></span>
    <span class="mini" aria-hidden="true"><span style:width="{memory}%" style:background={BAR_COLOR[state]}></span></span>
    <span class="ps-item"><span class="mono muted">cpu</span><b data-aioson-id="strip-cpu">{cpu}%</b></span>
    <span class="chip {MEMORY_STATE_CHIP[state]}" data-aioson-id="strip-state"><span class="dot"></span>{memoryStateLabel(state)}</span>
    <span class="mono muted" data-aioson-id="strip-ladder"
      >{braked > 0 ? t('pressure_strip.braked', { count: braked }) : t('pressure_strip.none_braked')} · {view.awayMode
        ? t('pressure_strip.away_on')
        : t('pressure_strip.away_off')}</span
    >
  {/if}
  <span class="ps-go">{t('pressure_strip.open_health')}<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
</a>
