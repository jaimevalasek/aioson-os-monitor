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
  import { t } from '$lib/i18n.svelte';
  import { showToast } from '$lib/toasts';
  import ConfirmModal from './ConfirmModal.svelte';

  const STATE: Record<HookState, { key: string; tone: string }> = {
    installed: { key: 'session_notice_ui.state.installed', tone: 'ok' },
    notInstalled: { key: 'session_notice_ui.state.not_installed', tone: '' },
    needsTrust: { key: 'session_notice_ui.state.needs_trust', tone: 'warn' },
    unreadable: { key: 'session_notice_ui.state.unreadable', tone: 'crit' },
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
      const cli = request.status.label;
      if (request.install) {
        showToast(t(after?.state === 'needsTrust' ? 'session_notice_ui.toast.installed_trust' : 'session_notice_ui.toast.installed', { cli }));
      } else {
        showToast(t('session_notice_ui.toast.removed', { cli }));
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
  <h2>{t('session_notice_ui.title')}</h2>
  <p>{t('session_notice_ui.body')}</p>
  {#if loadError}
    <p class="soft" role="alert">{t('session_notice_ui.load_error', { error: loadError })}</p>
  {:else if !statuses}
    <span class="skel" style="width: 220px" aria-busy="true"></span>
  {:else}
    <div class="hook-list">
      {#each statuses as status (status.cli)}
        {@const chip = STATE[status.state]}
        <div class="hook-row" data-cli={status.cli} data-state={status.state}>
          <div>
            <b>{status.label}</b>
            <span class="chip {chip.tone}" data-aioson-id="hook-state-{status.cli}"><span class="dot"></span>{t(chip.key)}</span>
            <div class="h-file">{status.file}</div>
            {#if status.state === 'unreadable'}
              <div class="help" role="alert">{t('session_notice_ui.unreadable_help', { reason: status.reason ?? '' })}</div>
            {:else if status.state === 'needsTrust'}
              <div class="help">
                {t('session_notice_ui.needs_trust_before')} <span class="mono">/hooks</span>. {t('session_notice_ui.needs_trust_after')}
              </div>
            {/if}
          </div>
          <div class="h-actions">
            {#if status.state === 'notInstalled'}
              <button type="button" class="btn sm zinco" onclick={() => (asking = { status, install: true })}>{t('session_notice_ui.install_ellipsis')}</button>
            {:else if status.state !== 'unreadable'}
              <button type="button" class="btn sm ghost" onclick={() => (asking = { status, install: false })}>{t('session_notice_ui.remove_ellipsis')}</button>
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
      title={t('session_notice_ui.install.title', { cli: status.label })}
      consequence={t('session_notice_ui.install.consequence', { file: status.file, events: events(status), backup: status.backup })}
      confirmLabel={t('session_notice_ui.install.confirm')}
      tone="solid-zinco"
      dataId="confirm-hook-install"
      {isBusy}
      onConfirm={confirm}
      onCancel={() => (asking = null)}
    />
  {:else}
    <ConfirmModal
      title={t('session_notice_ui.remove.title', { cli: status.label })}
      consequence={t('session_notice_ui.remove.consequence', { file: status.file })}
      confirmLabel={t('session_notice_ui.remove.confirm')}
      tone="danger"
      dataId="confirm-hook-remove"
      {isBusy}
      onConfirm={confirm}
      onCancel={() => (asking = null)}
    />
  {/if}
{/if}
