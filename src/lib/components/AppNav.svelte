<script lang="ts">
  import { onMount } from 'svelte';
  import { getVersion } from '@tauri-apps/api/app';
  import { isTauri } from '@tauri-apps/api/core';
  import { page } from '$app/state';
  import { t } from '$lib/i18n.svelte';

  interface Props {
    intervalSecs: number | null;
    /** Marca ao lado de "Saúde": a memória em % no crítico e na emergência. */
    healthBadge?: string | null;
    /** O modo ausente está ligado: "ausente" em ouro ao lado de "Saúde". */
    isAway?: boolean;
  }
  let { intervalSecs, healthBadge = null, isAway = false }: Props = $props();
  let appVersion = $state<string | null>(null);

  onMount(() => {
    if (isTauri()) getVersion().then((version) => (appVersion = version), () => undefined);
  });

  const primaryLinks = $derived([
    { href: '/', label: t('nav.dashboard'), icon: 'i-gauge' },
    { href: '/health', label: t('nav.health'), icon: 'i-pulse' },
    { href: '/review', label: t('nav.review'), icon: 'i-list' },
    { href: '/docker', label: t('nav.docker'), icon: 'i-box' },
    { href: '/quarantine', label: t('nav.quarantine'), icon: 'i-archive' },
    { href: '/history', label: t('nav.history'), icon: 'i-clock' },
  ]);
  const settingsLink = $derived({ href: '/settings', label: t('nav.settings'), icon: 'i-sliders' });

  function isCurrent(href: string): boolean {
    const path = page.url.pathname;
    return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
  }
</script>

{#snippet navLink(link: { href: string; label: string; icon: string })}
  <a class="nav-link" href={link.href} aria-label={link.label} aria-current={isCurrent(link.href) ? 'page' : undefined}>
    <svg class="i" aria-hidden="true"><use href="#{link.icon}" /></svg><span>{link.label}</span>
    <!-- Como no protótipo, "ausente" vale sobre a memória no crítico. -->
    {#if link.href === '/health' && isAway}<span class="count" style="color: var(--ouro-ink)" data-aioson-id="nav-health-away">{t('nav.health_away')}</span
      >{:else if link.href === '/health' && healthBadge}<span class="count crit-ink" data-aioson-id="nav-health-badge">{healthBadge}</span>{/if}
  </a>
{/snippet}

<nav class="nav" aria-label={t('nav.aria')} data-aioson-id="nav">
  <a class="brand" href="/" aria-label={t('nav.brand_aria')}>
    <span class="brand-mark" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke-linecap="round">
        <path d="M3 7h18M3 11h18M3 15h18" stroke="var(--linha-2)" stroke-width="1" />
        <path d="M3 19h18" stroke="var(--marfim-2)" stroke-width="1.4" />
        <path d="M15 4v17" stroke="var(--zinco)" stroke-width="2" />
      </svg>
    </span>
    <span><span class="brand-name">Aioson OS Monitor</span><span class="brand-sub">{t('nav.brand_sub')}</span></span>
  </a>
  {#each primaryLinks as link (link.href)}
    {@render navLink(link)}
  {/each}
  <div class="nav-sep"></div>
  {@render navLink(settingsLink)}
  <div class="nav-foot">
    {#if appVersion}<span class="mono">v{appVersion}</span>{/if}
    {#if intervalSecs}<span class="mono">{t('nav.reading_interval', { secs: intervalSecs })}</span>{/if}
  </div>
</nav>
