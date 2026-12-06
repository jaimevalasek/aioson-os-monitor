<script lang="ts">
  import { page } from '$app/state';

  interface Props {
    intervalSecs: number | null;
    /** Marca ao lado de "Saúde": a memória em % no crítico e na emergência. */
    healthBadge?: string | null;
    /** O modo ausente está ligado: "ausente" em ouro ao lado de "Saúde". */
    isAway?: boolean;
  }
  let { intervalSecs, healthBadge = null, isAway = false }: Props = $props();

  const primaryLinks = [
    { href: '/', label: 'Painel', icon: 'i-gauge' },
    { href: '/health', label: 'Saúde', icon: 'i-pulse' },
    { href: '/review', label: 'Revisão', icon: 'i-list' },
    { href: '/docker', label: 'Docker', icon: 'i-box' },
    { href: '/quarantine', label: 'Quarentena', icon: 'i-archive' },
    { href: '/history', label: 'Histórico', icon: 'i-clock' },
  ];
  const settingsLink = { href: '/settings', label: 'Configurações', icon: 'i-sliders' };

  function isCurrent(href: string): boolean {
    const path = page.url.pathname;
    return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
  }
</script>

{#snippet navLink(link: { href: string; label: string; icon: string })}
  <a class="nav-link" href={link.href} aria-label={link.label} aria-current={isCurrent(link.href) ? 'page' : undefined}>
    <svg class="i" aria-hidden="true"><use href="#{link.icon}" /></svg><span>{link.label}</span>
    <!-- Como no protótipo, "ausente" vale sobre a memória no crítico. -->
    {#if link.href === '/health' && isAway}<span class="count" style="color: var(--ouro-ink)" data-aioson-id="nav-health-away">ausente</span
      >{:else if link.href === '/health' && healthBadge}<span class="count crit-ink" data-aioson-id="nav-health-badge">{healthBadge}</span>{/if}
  </a>
{/snippet}

<nav class="nav" aria-label="Navegação principal" data-aioson-id="nav">
  <a class="brand" href="/" aria-label="Aioson OS Monitor, painel">
    <span class="brand-mark" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke-linecap="round">
        <path d="M3 7h18M3 11h18M3 15h18" stroke="var(--linha-2)" stroke-width="1" />
        <path d="M3 19h18" stroke="var(--marfim-2)" stroke-width="1.4" />
        <path d="M15 4v17" stroke="var(--zinco)" stroke-width="2" />
      </svg>
    </span>
    <span><span class="brand-name">Aioson OS Monitor</span><span class="brand-sub">guardião do C:</span></span>
  </a>
  {#each primaryLinks as link (link.href)}
    {@render navLink(link)}
  {/each}
  <div class="nav-sep"></div>
  {@render navLink(settingsLink)}
  <div class="nav-foot">
    <span class="mono">v0.1.0</span>
    {#if intervalSecs}<span class="mono">leitura do C: a cada {intervalSecs} s</span>{/if}
  </div>
</nav>
