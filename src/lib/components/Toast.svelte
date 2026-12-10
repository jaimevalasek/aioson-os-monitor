<script lang="ts">
  // Avisos no canto da janela: o aviso do backend (ex.: configurações ilegíveis) e os avisos
  // das ações da tela, com "Desfazer" quando a ação volta atrás (AC-22).
  import { t } from '$lib/i18n.svelte';
  import { dismissToast, toasts } from '$lib/toasts';

  interface Props {
    message: string | null;
    tone?: 'info' | 'alert';
  }
  let { message, tone = 'info' }: Props = $props();
  let dismissed = $state<string | null>(null);
  const visible = $derived(message !== null && message !== dismissed);
</script>

<div class="toasts" aria-live="polite" role="status">
  {#if visible}
    <div class="toast" data-aioson-id="toast">
      <svg class="i" aria-hidden="true"><use href={tone === 'alert' ? '#i-alert' : '#i-info'} /></svg>
      <span>{message}</span>
      <button class="btn ghost sm" type="button" onclick={() => (dismissed = message)}>{t('toast.close')}</button>
    </div>
  {/if}
  {#each $toasts as item (item.id)}
    <div class="toast" data-aioson-id="toast-action">
      <svg class="i" aria-hidden="true"><use href={item.tone === 'alert' ? '#i-alert' : '#i-check'} /></svg>
      <span>{item.message}</span>
      {#if item.undo}
        <button
          class="btn sm"
          type="button"
          onclick={() => {
            dismissToast(item.id);
            item.undo?.();
          }}>{t('toast.undo')}</button
        >
      {:else}
        <button class="btn ghost sm" type="button" onclick={() => dismissToast(item.id)}>{t('toast.close')}</button>
      {/if}
    </div>
  {/each}
</div>
