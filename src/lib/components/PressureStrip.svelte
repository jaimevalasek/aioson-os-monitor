<script lang="ts">
  // Faixa de pressão no Painel (AC-PG-31): estado, memória, CPU, freio e modo ausente; leva à Saúde.
  import { MEMORY_STATE_CHIP, MEMORY_STATE_INK, MEMORY_STATE_LABEL, memorySourceText, type PressureView } from '$lib/pressure';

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
  aria-label="Pressão da máquina: abrir Saúde"
>
  <span class="eyebrow" class:zinco={state !== 'normal'}>pressão</span>
  {#if !view}
    <span class="mono muted">lendo memória e CPU…</span>
  {:else if !sample}
    <span class="mono muted">Não deu para ler a memória e a CPU.</span>
  {:else}
    <span class="ps-item"><span class="mono muted">memória</span><b class={MEMORY_STATE_INK[state]} data-aioson-id="strip-memory">{memory}%</b><span
        class="mono muted"
        data-aioson-id="strip-memory-source">{memorySourceText(sample)}</span
      ></span>
    <span class="mini" aria-hidden="true"><span style:width="{memory}%" style:background={BAR_COLOR[state]}></span></span>
    <span class="ps-item"><span class="mono muted">cpu</span><b data-aioson-id="strip-cpu">{cpu}%</b></span>
    <span class="chip {MEMORY_STATE_CHIP[state]}" data-aioson-id="strip-state"><span class="dot"></span>{MEMORY_STATE_LABEL[state]}</span>
    <span class="mono muted" data-aioson-id="strip-ladder"
      >{braked > 0 ? `${braked} ${braked === 1 ? 'trabalho freado' : 'trabalhos freados'}` : 'nada freado'} · modo ausente {view.awayMode
        ? 'ligado'
        : 'desligado'}</span
    >
  {/if}
  <span class="ps-go">Abrir Saúde<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
</a>
