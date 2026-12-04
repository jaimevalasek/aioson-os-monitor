<script lang="ts">
  // "Analisar agora" (AC-08): um só botão para o topo, os widgets, a revisão e a bandeja;
  // desabilitado com o motivo durante uma análise ou um lote (AC-54).
  // Pede a varredura ao backend e leva à Revisão, que mostra o progresso e depois a lista.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { openMainWindow } from '$lib/api';
  import { isBatchActive, requestScan, scanSnapshot } from '$lib/app-state';
  import { showToast } from '$lib/toasts';

  interface Props {
    size?: 'md' | 'sm';
    /** Esconde o rótulo em telas estreitas (uso na barra superior). */
    compactLabel?: boolean;
    label?: string;
  }
  let { size = 'md', compactLabel = false, label = 'Analisar agora' }: Props = $props();

  const isScanning = $derived($scanSnapshot?.status === 'scanning');
  // RULE-15: com um lote em execução, a análise fica desabilitada com o motivo.
  const blocker = $derived(
    isScanning ? 'Uma análise já está em andamento.' : $isBatchActive ? 'Uma limpeza está em andamento. Analise de novo quando ela terminar.' : null,
  );
  const isTrayWindow = $derived(page.url.pathname.startsWith('/tray'));

  async function scan() {
    const error = await requestScan();
    if (isTrayWindow) {
      await openMainWindow('/review');
      return;
    }
    if (error) showToast(error, { tone: 'alert' });
    await goto('/review');
  }
</script>

<button
  class="btn zinco"
  class:sm={size === 'sm'}
  type="button"
  disabled={blocker !== null}
  aria-busy={isScanning}
  title={blocker ?? undefined}
  data-aioson-id="action-scan-now"
  onclick={scan}
>
  <svg class="i" aria-hidden="true"><use href="#i-scan" /></svg><span class:hide-sm={compactLabel}
    >{isScanning ? 'Analisando…' : label}</span
  >
</button>
