<script lang="ts">
  // "Enquanto você estava fora" (AC-PG-38): abre na volta depois de 10 min ociosos, com episódios,
  // ações, travamentos e pendências, "Ver relatório", "Manter ligado" e "Desligar".
  import ConfirmModal from './ConfirmModal.svelte';
  import { returnRows, type AwayReport, type AwayView } from '$lib/away';
  import { formatClock } from '$lib/format';

  interface Props {
    away: AwayView;
    report: AwayReport | null;
    isBusy?: boolean;
    onReport: () => void;
    onKeep: () => void;
    onTurnOff: () => void;
  }
  let { away, report, isBusy = false, onReport, onKeep, onTurnOff }: Props = $props();
</script>

<ConfirmModal
  title="Enquanto você estava fora"
  consequence="Desde {formatClock(away.startedAtMs)}. Desligar o modo ausente agora?"
  confirmLabel="Desligar"
  cancelLabel="Manter ligado"
  tone="solid-zinco"
  dataId="away-return"
  {isBusy}
  onConfirm={onTurnOff}
  onCancel={onKeep}
>
  {#if report}
    <div class="m-rows" data-aioson-id="away-return-rows">
      {#each returnRows(report) as row (row.label)}
        <div class="m-row"><span>{row.label}</span><b class={row.tone ?? ''}>{row.value}</b></div>
      {/each}
    </div>
  {:else}
    <p class="soft" aria-busy="true">Lendo o que aconteceu…</p>
  {/if}
  {#snippet secondary()}
    <a class="btn ghost" href="/health/report" data-aioson-id="away-return-report" onclick={onReport}>Ver relatório</a>
  {/snippet}
</ConfirmModal>
