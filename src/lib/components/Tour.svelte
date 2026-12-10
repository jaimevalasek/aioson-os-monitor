<script lang="ts" module>
  /** Passos do tour de primeira abertura (AC-47): régua, fontes, IA, confirmação e Docker. */
  export interface TourStep {
    route: string;
    anchor: string;
    title: string;
    text: string;
  }

  export const TOUR_STEPS: TourStep[] = [
    {
      route: '/',
      anchor: 'ruler',
      title: 'A régua do C:',
      text: 'O Aioson OS Monitor lê o espaço livre do C: em intervalo fixo (1 min por padrão). Abaixo do aviso (15 GB) ele avisa e já prepara uma lista. Abaixo do crítico (5 GB), manda notificação do Windows.',
    },
    {
      route: '/',
      anchor: 'sources',
      title: 'De onde vem o lixo',
      text: 'Ele procura o que o seu fluxo de dev deixa para trás: target do Cargo, node_modules, caches do pnpm, do Playwright e dos gerenciadores de pacotes, temp, Docker e sessões antigas das CLIs de IA.',
    },
    {
      route: '/review',
      anchor: 'review-list',
      title: 'A IA explica cada item',
      text: 'O Claude Code (ou o Codex) lê só os metadados e diz o risco, se o item volta sozinho e quanto custa regenerar. Projetos ativos nunca vêm marcados.',
    },
    {
      route: '/review',
      anchor: 'gate',
      title: 'Nada sai sem você',
      text: 'Você marca, confere o total na régua e confirma. O regenerável sai de vez. O incerto vai para a quarentena no D: (7 dias por padrão) e depois sai de vez.',
    },
    {
      route: '/docker',
      anchor: 'docker-flow',
      title: 'O maior ocupante: Docker',
      text: 'O disco virtual do Docker cresce e não encolhe sozinho. Aqui você limpa por dentro, compacta e segue o guia para mover para o D:.',
    },
  ];
</script>

<script lang="ts">
  // Tour com recorte sobre a área explicada (protótipo `tour`): foco preso no cartão, Esc fecha.
  import { tick, untrack } from 'svelte';
  import { goto } from '$app/navigation';
  import { page } from '$app/state';

  interface Props {
    /** Passo aberto (`null` fecha o tour). */
    step: number | null;
    /** Concluído ou pulado: o tour não volta sozinho. */
    onDone: () => void;
  }

  let { step = $bindable(), onDone }: Props = $props();

  const CARD_WIDTH = 380;
  const CARD_HEIGHT = 220;
  const PAD = 6;
  const WAIT_STEPS = 30;

  let rect = $state<{ top: number; left: number; width: number; height: number } | null>(null);
  let card = $state<HTMLDivElement>();
  let nextButton = $state<HTMLButtonElement>();
  let locateToken = 0;

  const current = $derived(step === null ? null : TOUR_STEPS[step]);
  const isLast = $derived(step === TOUR_STEPS.length - 1);

  /** Vai à tela do passo e mede a área; sem a âncora (lista vazia), recorta a tela inteira. */
  async function locate(index: number) {
    const token = ++locateToken;
    const target = TOUR_STEPS[index];
    if (page.url.pathname !== target.route) await goto(target.route);
    let anchor: Element | null = null;
    for (let i = 0; i < WAIT_STEPS && !anchor; i++) {
      await tick();
      anchor = document.querySelector(`[data-aioson-tour="${target.anchor}"]`);
      if (!anchor) await new Promise((resolve) => setTimeout(resolve, 50));
    }
    if (token !== locateToken) return;
    const area = anchor ?? document.getElementById('view');
    area?.scrollIntoView({ block: 'center', behavior: 'auto' });
    const box = area?.getBoundingClientRect();
    rect = box ? { top: box.top - PAD, left: box.left - PAD, width: box.width + PAD * 2, height: box.height + PAD * 2 } : null;
    await tick();
    nextButton?.focus();
  }

  $effect(() => {
    const index = step;
    if (index === null) {
      rect = null;
      return;
    }
    untrack(() => locate(index));
  });

  function finish() {
    const wasLast = isLast;
    step = null;
    onDone();
    if (wasLast) goto('/');
  }

  function next() {
    if (step === null) return;
    if (isLast) finish();
    else step += 1;
  }

  function back() {
    if (step !== null && step > 0) step -= 1;
  }

  function onKeydown(event: KeyboardEvent) {
    if (step === null) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      finish();
      return;
    }
    if (event.key !== 'Tab' || !card) return;
    const buttons = Array.from(card.querySelectorAll<HTMLButtonElement>('button'));
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (event.shiftKey && index <= 0) {
      event.preventDefault();
      buttons[buttons.length - 1]?.focus();
    } else if (!event.shiftKey && (index === -1 || index === buttons.length - 1)) {
      event.preventDefault();
      buttons[0]?.focus();
    }
  }

  function onResize() {
    if (step !== null) locate(step);
  }

  const holeTop = $derived(Math.max(0, rect?.top ?? 0));
  const holeLeft = $derived(Math.max(0, rect?.left ?? 0));
  const cardTop = $derived.by(() => {
    if (!rect) return 16;
    const below = rect.top + rect.height + 16;
    return below + CARD_HEIGHT < window.innerHeight ? below : Math.max(16, rect.top - CARD_HEIGHT - 16);
  });
  const cardLeft = $derived(
    Math.min(Math.max(16, rect?.left ?? 16), window.innerWidth - Math.min(CARD_WIDTH, window.innerWidth - 32) - 16),
  );
</script>

<svelte:window onkeydown={onKeydown} onresize={onResize} />

{#if current && step !== null}
  <div class="tour-scrim" aria-hidden="true"></div>
  {#if rect}
    <div class="tour-shade" style:top="0" style:left="0" style:right="0" style:height="{holeTop}px"></div>
    <div class="tour-shade" style:top="{holeTop + rect.height}px" style:left="0" style:right="0" style:bottom="0"></div>
    <div class="tour-shade" style:top="{holeTop}px" style:left="0" style:width="{holeLeft}px" style:height="{rect.height}px"></div>
    <div class="tour-shade" style:top="{holeTop}px" style:left="{holeLeft + rect.width}px" style:right="0" style:height="{rect.height}px"></div>
    <div class="tour-hole" style:top="{holeTop}px" style:left="{holeLeft}px" style:width="{rect.width}px" style:height="{rect.height}px"></div>
  {/if}
  <div
    class="tour-card"
    role="dialog"
    aria-modal="true"
    aria-labelledby="tour-title"
    aria-describedby="tour-text"
    style:top="{cardTop}px"
    style:left="{cardLeft}px"
    data-aioson-id="tour-card"
    bind:this={card}
  >
    <h3 id="tour-title">{current.title}</h3>
    <p id="tour-text">{current.text}</p>
    <div class="t-actions">
      <span class="count">{step + 1} de {TOUR_STEPS.length}</span>
      <button class="btn ghost sm" type="button" onclick={finish} data-aioson-id="tour-skip">Pular</button>
      {#if step > 0}<button class="btn sm" type="button" onclick={back} data-aioson-id="tour-prev">Voltar</button>{/if}
      <button class="btn solid-zinco sm" type="button" onclick={next} bind:this={nextButton} data-aioson-id="tour-next"
        >{isLast ? 'Começar' : 'Próximo'}</button
      >
    </div>
  </div>
{/if}
