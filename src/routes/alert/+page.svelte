<script lang="ts">
  // Janela de aviso da emergência (AC-PG-21, AC-PG-22, AC-PG-34): por cima das outras, no canto,
  // enquanto o núcleo conta 15 s. "Encerrando {comando} em {projeto} em N s", com "Cancelar" e
  // "Encerrar agora". A contagem é do núcleo (`deadlineMs`): esta janela só mostra; fechar ou
  // travar a janela não muda nada. Com movimento reduzido, a barra fica estática.
  import { onMount } from 'svelte';
  import { t } from '$lib/i18n.svelte';
  import {
    cancelEmergency,
    formatPct,
    killEmergencyNow,
    pressureView,
    secondsLeft,
    targetName,
  } from '$lib/pressure';

  const view = $derived($pressureView);
  const countdown = $derived(view?.emergency.countdown ?? null);
  let nowMs = $state(Date.now());
  let isBusy = $state(false);
  let error = $state<string | null>(null);

  onMount(() => {
    const timer = setInterval(() => (nowMs = Date.now()), 250);
    return () => clearInterval(timer);
  });

  // Uma contagem nova limpa o erro da anterior.
  $effect(() => {
    if (countdown) error = null;
  });

  const headline = $derived.by(() => {
    if (!view?.sample || !countdown) return t('alert.headline.plain');
    if (countdown.kind === 'cpu') return t('alert.headline.cpu', { pct: formatPct(view.sample.cpuPct ?? 98) });
    return t('alert.headline.memory', { pct: formatPct(view.sample.memoryPct) });
  });
  const remainingMs = $derived(countdown ? Math.max(0, countdown.deadlineMs - nowMs) : 0);
  const isAgentWork = $derived(countdown?.target.originKind === 'agent');

  async function act(action: () => Promise<void>) {
    isBusy = true;
    error = null;
    try {
      await action();
    } catch (reason) {
      error = String(reason);
    } finally {
      isBusy = false;
    }
  }

  function onKey(event: KeyboardEvent) {
    if (event.key === 'Escape' && countdown && !isBusy) act(cancelEmergency);
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="alert-window" role="alertdialog" aria-labelledby="alert-title" aria-describedby="alert-body" data-aioson-id="emergency-alert">
  <div class="w-head">
    <svg class="i" aria-hidden="true" style="color: var(--perigo)"><use href="#i-alert" /></svg>
    <span>{t('alert.window_title')}</span>
  </div>
  {#if countdown}
    <b id="alert-title">{headline}</b>
    <p id="alert-body" data-aioson-id="alert-countdown">
      {t('alert.countdown.killing', { target: targetName(countdown.target), project: countdown.target.tree.project })}
      <span class="secs" data-aioson-id="alert-seconds">{secondsLeft(countdown, nowMs)}</span> s.
      {isAgentWork ? t('alert.countdown.session_told') : ''}
    </p>
    {#key countdown.deadlineMs}
      <div class="countdown" aria-hidden="true"><span style:--countdown-ms="{remainingMs}ms"></span></div>
    {/key}
    <div class="w-actions">
      <button class="btn sm" type="button" disabled={isBusy} onclick={() => act(cancelEmergency)} data-aioson-id="alert-cancel">
        <svg class="i" aria-hidden="true"><use href="#i-x" /></svg>{t('confirm.cancel')}
      </button>
      <button class="btn sm solid-danger" type="button" disabled={isBusy} onclick={() => act(killEmergencyNow)} data-aioson-id="alert-kill-now">
        {t('alert.kill_now')}
      </button>
    </div>
  {:else}
    <b id="alert-title">{t('alert.none.title')}</b>
    <p id="alert-body">{t('alert.none.body')}</p>
  {/if}
  {#if error}<p role="status" data-aioson-id="alert-error">{error}</p>{/if}
</div>
