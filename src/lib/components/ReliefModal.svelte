<script lang="ts">
  // Modal de "Pausar" e "Encerrar" (RULE-15): o ConfirmModal do design system com as linhas de
  // memória e a lista de processos com os motivos. Nada acontece antes do botão de confirmar.
  import ConfirmModal from './ConfirmModal.svelte';
  import type { ModalText } from '$lib/pressure-ladder';

  interface Props {
    text: ModalText;
    tone: 'solid-zinco' | 'solid-danger';
    dataId: string;
    isBusy?: boolean;
    onConfirm: () => void;
    onCancel: () => void;
  }
  let { text, tone, dataId, isBusy = false, onConfirm, onCancel }: Props = $props();
</script>

<ConfirmModal
  title={text.title}
  consequence={text.consequence}
  confirmLabel={text.confirmLabel}
  {tone}
  {dataId}
  {isBusy}
  {onConfirm}
  {onCancel}
>
  {#if text.rows.length > 0}
    <div class="m-rows">
      {#each text.rows as row (row.label)}
        <div class="m-row {row.tone ?? ''}"><span>{row.label}</span><b>{row.value}</b></div>
      {/each}
    </div>
  {/if}
  {#if text.list.length > 0}
    <ul class="m-list" data-aioson-id="{dataId}-list">
      {#each text.list as line (line)}<li>{line}</li>{/each}
    </ul>
  {/if}
</ConfirmModal>
