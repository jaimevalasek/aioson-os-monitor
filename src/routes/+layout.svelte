<script lang="ts">
  import '@fontsource-variable/inter';
  import '@fontsource-variable/jetbrains-mono';
  import '$lib/styles/tokens.css';
  import '$lib/styles/app.css';
  import { onMount } from 'svelte';
  import { afterNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import AppNav from '$lib/components/AppNav.svelte';
  import ScanNowButton from '$lib/components/ScanNowButton.svelte';
  import Toast from '$lib/components/Toast.svelte';
  import { onNavigate } from '$lib/api';
  import { diskStatus, now, settingsView, startAppState } from '$lib/app-state';
  import { STATE_CHIP, STATE_LABEL, bytesToGb, formatGbNumber, formatReadingAgo } from '$lib/format';

  let { children } = $props();

  const TITLES: Record<string, string> = {
    '/': 'Painel',
    '/review': 'Revisão',
    '/batch': 'Limpeza',
    '/docker': 'Docker',
    '/quarantine': 'Quarentena',
    '/history': 'Histórico',
    '/settings': 'Configurações',
  };

  // O popover da bandeja é outra janela e não leva o shell.
  const isTrayWindow = $derived(page.url.pathname.startsWith('/tray'));
  const title = $derived(TITLES[page.url.pathname] ?? 'Painel');

  // Entrada curta entre telas (220 ms; zerada com prefers-reduced-motion).
  let entering = $state(false);
  let enterTimer: ReturnType<typeof setTimeout> | undefined;
  afterNavigate(({ from }) => {
    if (!from) return;
    entering = false;
    clearTimeout(enterTimer);
    requestAnimationFrame(() => {
      entering = true;
      enterTimer = setTimeout(() => (entering = false), 260);
    });
  });

  onMount(() => {
    // Um lote interrompido na última vez abre direto na tela do lote (AC-32).
    const stopAppState = startAppState(() => {
      if (!page.url.pathname.startsWith('/tray')) goto('/batch');
    });
    // O evento "navigate" é da janela principal; o `listen` global também o entrega ao popover,
    // que precisa continuar na própria rota.
    const stopNavigate = onNavigate((route) => {
      if (!page.url.pathname.startsWith('/tray')) goto(route);
    });
    return () => {
      stopAppState();
      stopNavigate.then((unlisten) => unlisten());
    };
  });

  $effect(() => {
    const theme = $settingsView?.settings.theme;
    if (theme) document.documentElement.dataset.theme = theme;
  });
</script>

{#if isTrayWindow}
  {@render children()}
{:else}
  <div class="app">
    <AppNav intervalSecs={$diskStatus?.intervalSecs ?? null} />
    <div class="main">
      <header class="topbar" data-aioson-id="topbar">
        <div class="title">
          <span id="top-title">{title}</span>
          {#if $diskStatus}
            <span id="top-state">
              <span class="mono">C: {formatGbNumber(bytesToGb($diskStatus.freeBytes))} GB</span>
              <span class="chip {STATE_CHIP[$diskStatus.state]}"><span class="dot"></span>{STATE_LABEL[$diskStatus.state]}</span>
            </span>
          {/if}
        </div>
        {#if $diskStatus}<span class="reading mono">{formatReadingAgo($diskStatus.readAtMs, $now)}</span>{/if}
        <ScanNowButton compactLabel />
      </header>
      <main class="view" class:entering id="view" tabindex="-1">
        {@render children()}
      </main>
    </div>
  </div>
  <Toast message={$settingsView?.warning ?? null} tone="alert" />
{/if}
