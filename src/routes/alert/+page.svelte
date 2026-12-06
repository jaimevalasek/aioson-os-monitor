<script lang="ts">
  // Janela de aviso da emergência (AC-PG-21, AC-PG-22, AC-PG-34): por cima das outras, no canto,
  // enquanto o núcleo conta 15 s. "Encerrando {comando} em {projeto} em N s", com "Cancelar" e
  // "Encerrar agora". A contagem é do núcleo (`deadlineMs`): esta janela só mostra; fechar ou
  // travar a janela não muda nada. Com movimento reduzido, a barra fica estática.
  import { onMount } from 'svelte';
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
    if (!view?.sample || !countdown) return 'Emergência.';
    if (countdown.kind === 'cpu') return `CPU em ${formatPct(view.sample.cpuPct ?? 98)}%. Emergência.`;
    return `Memória em ${formatPct(view.sample.memoryPct)}%. Emergência.`;
  });
  const remainingMs = $derived(countdown ? Math.max(0, countdown.deadlineMs - nowMs) : 0);
  const isAgentWork = $derived(countdown?.target.origin?.includes('sessão') ?? false);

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
    <span>Aioson OS Monitor · emergência</span>
  </div>
  {#if countdown}
    <b id="alert-title">{headline}</b>
    <p id="alert-body" data-aioson-id="alert-countdown">
      Encerrando {targetName(countdown.target)} em {countdown.target.tree.project} em
      <span class="secs" data-aioson-id="alert-seconds">{secondsLeft(countdown, nowMs)}</span> s.
      {isAgentWork ? 'A sessão que o iniciou será avisada.' : ''}
    </p>
    {#key countdown.deadlineMs}
      <div class="countdown" aria-hidden="true"><span style:--countdown-ms="{remainingMs}ms"></span></div>
    {/key}
    <div class="w-actions">
      <button class="btn sm" type="button" disabled={isBusy} onclick={() => act(cancelEmergency)} data-aioson-id="alert-cancel">
        <svg class="i" aria-hidden="true"><use href="#i-x" /></svg>Cancelar
      </button>
      <button class="btn sm solid-danger" type="button" disabled={isBusy} onclick={() => act(killEmergencyNow)} data-aioson-id="alert-kill-now">
        Encerrar agora
      </button>
    </div>
  {:else}
    <b id="alert-title">Nenhuma emergência agora.</b>
    <p id="alert-body">A contagem terminou ou foi cancelada. Veja a Saúde para o que aconteceu.</p>
  {/if}
  {#if error}<p role="status" data-aioson-id="alert-error">{error}</p>{/if}
</div>
