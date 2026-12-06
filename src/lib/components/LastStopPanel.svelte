<script lang="ts">
  // "Antes da última parada" (AC-PG-49): o gravador de voo dos 10 min antes de uma parada inesperada
  // do app ou do Windows, com o gráfico e o que estava no pico.
  import { peakText, stopLines, stopSummary, type LastStop } from '$lib/away';
  import { formatClock } from '$lib/format';

  interface Props {
    stop: LastStop;
  }
  let { stop }: Props = $props();

  const W = 590;
  const H = 70;
  const lines = $derived(stopLines(stop, W, H));
  const from = $derived(stop.samples[0]?.atMs ?? stop.stoppedAtMs);
</script>

<section class="panel span-12" data-aioson-id="last-stop" data-stop-kind={stop.kind}>
  <div class="panel-head">
    <h2>Antes da última parada</h2>
    <span class="mono muted">gravador de voo · {formatClock(from)} a {formatClock(stop.stoppedAtMs)}</span>
  </div>
  <p class="soft" style="margin: 0 0 var(--s-3); font-size: var(--t-13)">{stopSummary(stop)}</p>
  <div class="recorder" style="height: 70px">
    <svg viewBox="0 0 {W} {H}" preserveAspectRatio="none" role="img" aria-label="Memória e CPU nos 10 minutos antes da parada">
      <polyline class="r-cpu" points={lines.cpu} />
      <polyline class="r-mem" points={lines.memory} />
    </svg>
  </div>
  <dl class="kv"><dt>no pico</dt><dd class="mono" data-aioson-id="last-stop-peak">{peakText(stop)}</dd></dl>
</section>
