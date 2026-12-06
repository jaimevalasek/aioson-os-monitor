<script lang="ts">
  // "Aviso às sessões dos agentes" (AC-PG-26; desvio 2 do PRD): cada CLI como instalado, não
  // instalado ou "confie em /hooks" (Codex). "Instalar" e "Remover" confirmam no modal, que nomeia o
  // arquivo, diz que o resto do conteúdo fica e onde fica a cópia (RULE-15). Um arquivo ilegível não
  // muda nada e mostra o motivo.
  import { onMount } from 'svelte';
  import {
    getSessionNoticeStatus,
    installSessionNotice,
    removeSessionNotice,
    type HookState,
    type HookStatus,
  } from '$lib/pressure';
  import { showToast } from '$lib/toasts';
  import ConfirmModal from './ConfirmModal.svelte';

  const STATE: Record<HookState, { text: string; tone: string }> = {
    installed: { text: 'instalado', tone: 'ok' },
    notInstalled: { text: 'não instalado', tone: '' },
    needsTrust: { text: 'confie em /hooks', tone: 'warn' },
    unreadable: { text: 'arquivo ilegível', tone: 'crit' },
  };

  let statuses = $state<HookStatus[] | null>(null);
  let loadError = $state<string | null>(null);
  /** O modal aberto: a CLI e se instala ou remove. */
  let asking = $state<{ status: HookStatus; install: boolean } | null>(null);
  let isBusy = $state(false);

  async function load() {
    try {
      statuses = await getSessionNoticeStatus();
      loadError = null;
    } catch (reason) {
      loadError = String(reason);
    }
  }

  onMount(load);

  async function confirm() {
    const request = asking;
    if (!request) return;
    isBusy = true;
    try {
      statuses = request.install ? await installSessionNotice(request.status.cli) : await removeSessionNotice(request.status.cli);
      const after = statuses.find((s) => s.cli === request.status.cli);
      if (request.install) {
        showToast(
          after?.state === 'needsTrust'
            ? `Aviso instalado no ${request.status.label}. Abra o Codex e confie no hook em /hooks.`
            : `Aviso instalado no ${request.status.label}.`,
        );
      } else {
        showToast(`Aviso removido do ${request.status.label}.`);
      }
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      isBusy = false;
      asking = null;
    }
  }

  function events(status: HookStatus): string {
    return status.events.join(', ');
  }
</script>

<section class="cfg-sec" id="sec-aviso-sessoes" data-aioson-id="session-notice-section">
  <h2>Aviso às sessões dos agentes</h2>
  <p>
    Quando o app encerra ou pausa um trabalho que um agente iniciou, a sessão de origem recebe o que aconteceu no próximo
    comando. Só ela recebe, e uma vez. Sem o aviso instalado, ou sem entrega em 30 min, o aviso fica "não entregue" na Saúde.
  </p>
  {#if loadError}
    <p class="soft" role="alert">Não deu para ler o estado do aviso: {loadError}</p>
  {:else if !statuses}
    <span class="skel" style="width: 220px" aria-busy="true"></span>
  {:else}
    <div class="hook-list">
      {#each statuses as status (status.cli)}
        {@const chip = STATE[status.state]}
        <div class="hook-row" data-cli={status.cli} data-state={status.state}>
          <div>
            <b>{status.label}</b>
            <span class="chip {chip.tone}" data-aioson-id="hook-state-{status.cli}"><span class="dot"></span>{chip.text}</span>
            <div class="h-file">{status.file}</div>
            {#if status.state === 'unreadable'}
              <div class="help" role="alert">{status.reason}. Nada muda até o arquivo voltar a ser JSON válido.</div>
            {:else if status.state === 'needsTrust'}
              <div class="help">Abra o Codex e confie no hook do Aioson OS Monitor em <span class="mono">/hooks</span>. Até lá, ele não roda.</div>
            {/if}
          </div>
          <div class="h-actions">
            {#if status.state === 'notInstalled'}
              <button type="button" class="btn sm zinco" onclick={() => (asking = { status, install: true })}>Instalar…</button>
            {:else if status.state !== 'unreadable'}
              <button type="button" class="btn sm ghost" onclick={() => (asking = { status, install: false })}>Remover…</button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  {/if}
</section>

{#if asking}
  {@const status = asking.status}
  {#if asking.install}
    <ConfirmModal
      title="Instalar o aviso no {status.label}?"
      consequence="O Aioson OS Monitor acrescenta uma entrada própria em {status.file} ({events(status)}). O resto do arquivo fica como está, e uma cópia do arquivo de antes fica em {status.backup}. Dá para remover depois."
      confirmLabel="Instalar"
      tone="solid-zinco"
      dataId="confirm-hook-install"
      {isBusy}
      onConfirm={confirm}
      onCancel={() => (asking = null)}
    />
  {:else}
    <ConfirmModal
      title="Remover o aviso do {status.label}?"
      consequence="Só a entrada do Aioson OS Monitor sai de {status.file}; o resto fica. A sessão deixa de receber o aviso, e ele fica &quot;não entregue&quot; na Saúde."
      confirmLabel="Remover"
      tone="danger"
      dataId="confirm-hook-remove"
      {isBusy}
      onConfirm={confirm}
      onCancel={() => (asking = null)}
    />
  {/if}
{/if}
