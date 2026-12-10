<script lang="ts">
  import '@fontsource-variable/inter';
  import '@fontsource-variable/jetbrains-mono';
  import '$lib/styles/tokens.css';
  import '$lib/styles/app.css';
  import '$lib/styles/pressure.css';
  import '$lib/styles/away.css';
  import { onMount } from 'svelte';
  import { afterNavigate, goto } from '$app/navigation';
  import { page } from '$app/state';
  import AppNav from '$lib/components/AppNav.svelte';
  import AwayBanner from '$lib/components/AwayBanner.svelte';
  import AwayModal from '$lib/components/AwayModal.svelte';
  import AwayReturnModal from '$lib/components/AwayReturnModal.svelte';
  import ScanNowButton from '$lib/components/ScanNowButton.svelte';
  import Toast from '$lib/components/Toast.svelte';
  import Tour from '$lib/components/Tour.svelte';
  import { getTourDone, markTourDone, onNavigate } from '$lib/api';
  import { diskStatus, now, settingsView, startAppState } from '$lib/app-state';
  import { STATE_CHIP, STATE_LABEL, bytesToGb, formatGbNumber, formatReadingAgo } from '$lib/format';
  import { MEMORY_STATE_CHIP, MEMORY_STATE_LABEL, pressureView, startPressureState } from '$lib/pressure';
  import { awayKeptToast, awayModalOpen, awayOnToast, getAwayReport, keepAway, setAwayMode, switchOffAway, type AwayDuration, type AwayReport } from '$lib/away';
  import { showToast } from '$lib/toasts';
  import { isLanguageReady, t } from '$lib/i18n.svelte';

  let { children } = $props();

  const TITLES: Record<string, string> = {
    '/': 'page.dashboard',
    '/health': 'page.health',
    '/health/report': 'page.away_report',
    '/review': 'page.review',
    '/batch': 'page.batch',
    '/docker': 'page.docker',
    '/quarantine': 'page.quarantine',
    '/history': 'page.history',
    '/settings': 'page.settings',
  };

  // O popover da bandeja e o aviso da emergência são outras janelas e não levam o shell.
  const isOverlayWindow = $derived(page.url.pathname.startsWith('/tray') || page.url.pathname.startsWith('/alert'));
  const title = $derived(t(TITLES[page.url.pathname] ?? 'page.dashboard'));
  const pressure = $derived($pressureView);
  const memoryPct = $derived(pressure?.sample ? Math.round(pressure.sample.memoryPct) : null);
  const healthBadge = $derived(
    memoryPct !== null && (pressure?.memoryState === 'critical' || pressure?.memoryState === 'emergency') ? `${memoryPct}%` : null,
  );

  // Modo ausente: faixa em todas as telas, modal de ligar e o resumo da volta (AC-PG-35, AC-PG-38).
  const away = $derived(pressure?.away?.on ? pressure.away : null);
  let awayBusy = $state(false);
  let returnReport = $state<AwayReport | null>(null);
  let reportFor: number | null = null;

  async function turnOn(duration: AwayDuration) {
    awayBusy = true;
    try {
      const view = await setAwayMode(duration);
      awayModalOpen.set(false);
      showToast(awayOnToast(view));
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      awayBusy = false;
    }
  }

  async function turnOff() {
    awayBusy = true;
    await switchOffAway();
    awayBusy = false;
  }

  async function keep(message: string | null) {
    try {
      await keepAway();
      if (message) showToast(message);
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    }
  }

  // A volta detectada pelo núcleo traz a janela; o resumo lê o relatório uma vez por volta.
  $effect(() => {
    const returnedAt = away?.returnedAtMs ?? null;
    if (returnedAt === null || returnedAt === reportFor) return;
    reportFor = returnedAt;
    returnReport = null;
    getAwayReport().then(
      (report) => (returnReport = report),
      () => (returnReport = null),
    );
  });

  // A bandeja abre "Estou saindo…" na janela principal pela rota `?away=open`.
  $effect(() => {
    if (page.url.searchParams.get('away') !== 'open') return;
    awayModalOpen.set(true);
    goto(page.url.pathname, { replaceState: true });
  });

  // Tour de primeira abertura (AC-47): abre sozinho até ser concluído ou pulado; o botão de ajuda reabre.
  let tourStep = $state<number | null>(null);

  function openTour() {
    tourStep = 0;
  }

  function tourDone() {
    markTourDone().catch((reason) => showToast(String(reason), { tone: 'alert' }));
  }

  /** Aberto pelo início do Windows, a janela nasce escondida: o tour espera ela aparecer. */
  function startTourWhenVisible(): () => void {
    const start = () => {
      if (document.visibilityState !== 'visible') return false;
      tourStep = 0;
      return true;
    };
    if (start()) return () => {};
    const onVisible = () => {
      if (start()) document.removeEventListener('visibilitychange', onVisible);
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => document.removeEventListener('visibilitychange', onVisible);
  }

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
    const isOverlay = () => page.url.pathname.startsWith('/tray') || page.url.pathname.startsWith('/alert');
    const stopAppState = startAppState(() => {
      if (!isOverlay()) goto('/batch');
    });
    // O evento "navigate" é da janela principal; o `listen` global também o entrega ao popover e
    // ao aviso, que precisam continuar na própria rota.
    // Memória, CPU e árvores do Play, lidas a cada 2 s pelo núcleo (AC-PG-01).
    const stopPressure = startPressureState();
    const stopNavigate = onNavigate((route) => {
      if (!isOverlay()) goto(route);
    });
    let stopTourWait = () => {};
    let disposed = false;
    if (!isOverlay()) {
      getTourDone().then(
        (done) => {
          if (!done && !disposed) stopTourWait = startTourWhenVisible();
        },
        () => {},
      );
    }
    return () => {
      disposed = true;
      stopTourWait();
      stopAppState();
      stopPressure();
      stopNavigate.then((unlisten) => unlisten());
    };
  });

  $effect(() => {
    const theme = $settingsView?.settings.theme;
    if (theme) document.documentElement.dataset.theme = theme;
  });
</script>

<!-- Nada aparece antes do idioma inicial: quem usa inglês não vê um relance em português. -->
{#if !isLanguageReady()}
  <!-- aguardando o idioma -->
{:else if isOverlayWindow}
  {@render children()}
{:else}
  <div class="app">
    <AppNav intervalSecs={$diskStatus?.intervalSecs ?? null} {healthBadge} isAway={away !== null} />
    <div class="main">
      {#if away}<AwayBanner {away} isBusy={awayBusy} onTurnOff={turnOff} />{/if}
      <header class="topbar" data-aioson-id="topbar">
        <div class="title">
          <span id="top-title">{title}</span>
          {#if $diskStatus}
            <span id="top-state">
              <span class="mono">C: {formatGbNumber(bytesToGb($diskStatus.freeBytes))} GB</span>
              <span class="chip {STATE_CHIP[$diskStatus.state]}"><span class="dot"></span>{STATE_LABEL[$diskStatus.state]}</span>
            </span>
          {/if}
          {#if memoryPct !== null && pressure?.memoryState}
            <span id="top-pressure">
              <span class="mono">RAM {memoryPct}%</span>
              <span class="chip {MEMORY_STATE_CHIP[pressure.memoryState]}" data-aioson-id="top-mem"
                ><span class="dot"></span>{MEMORY_STATE_LABEL[pressure.memoryState]}</span
              >
            </span>
          {/if}
        </div>
        {#if $diskStatus}<span class="reading mono">{formatReadingAgo($diskStatus.readAtMs, $now)}</span>{/if}
        <ScanNowButton compactLabel />
        <button class="btn ghost icon" type="button" aria-label={t('layout.tour_reopen')} data-aioson-id="tour-reopen" onclick={openTour}
          ><svg class="i" aria-hidden="true"><use href="#i-help" /></svg></button
        >
      </header>
      <main class="view" class:entering id="view" tabindex="-1">
        {@render children()}
      </main>
    </div>
  </div>
  <Toast message={$settingsView?.warning ?? null} tone="alert" />
  <Tour bind:step={tourStep} onDone={tourDone} />
  {#if $awayModalOpen}
    <AwayModal
      startWithWindows={$settingsView?.settings.startWithWindows ?? true}
      nowMs={$now}
      isBusy={awayBusy}
      onConfirm={turnOn}
      onCancel={() => awayModalOpen.set(false)}
    />
  {:else if away?.returnedAtMs}
    <AwayReturnModal
      {away}
      report={returnReport}
      isBusy={awayBusy}
      onReport={() => keep(null)}
      onKeep={() => keep(awayKeptToast(away))}
      onTurnOff={turnOff}
    />
  {/if}
{/if}
