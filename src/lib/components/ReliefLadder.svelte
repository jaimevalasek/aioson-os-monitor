<script lang="ts">
  // Escada de alívio (assinatura do protótipo): os quatro degraus empilhados, com o que cada um
  // faz, o estado agora, as ações quando houver ("Desfazer", "Frear de novo", "Pausar {mais novo}…",
  // "Retomar agora", "Encerrar os N…", "Cancelar" e "Encerrar agora" na emergência) e o aviso à
  // sessão de origem. Pausar e encerrar os órfãos só abrem o modal. Embaixo, a IA conselheira:
  // "só regras" com o motivo, analisando, ou cada ação "sugerida pela IA" com a explicação, a
  // proposta com botão (o mesmo modal do degrau) e o guia de configuração (AC-PG-40 a AC-PG-43).
  import { formatClock } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import type { AdviceGuide, AdviceItem } from '$lib/pressure';
  import { adviceRow, type AdvisorLine } from '$lib/pressure-advisor';
  import type { LadderStep, StepAction } from '$lib/pressure-ladder';

  const BUTTON: Record<StepAction['kind'], { tone: string; icon: string | null }> = {
    release: { tone: '', icon: 'i-undo' },
    brake: { tone: 'zinco', icon: null },
    'ask-pause': { tone: 'zinco', icon: 'i-pause' },
    resume: { tone: '', icon: 'i-play' },
    'ask-kill-stale': { tone: 'danger', icon: 'i-stop' },
    'cancel-emergency': { tone: '', icon: 'i-x' },
    'kill-now': { tone: 'solid-danger', icon: null },
    uncap: { tone: '', icon: 'i-undo' },
  };

  interface Props {
    steps: LadderStep[];
    awayMode: boolean;
    episodeStartedAtMs: number | null;
    onAction?: (action: StepAction) => void;
    /** Uma ação foi enviada e espera a resposta. */
    isBusy?: boolean;
    /** A IA conselheira: a linha de estado, as ações e os guias. */
    advisor?: { line: AdvisorLine; items: AdviceItem[]; guides: AdviceGuide[] } | null;
    onAdvice?: (item: AdviceItem) => void;
    onGuide?: (guide: AdviceGuide) => void;
  }
  let { steps, awayMode, episodeStartedAtMs, onAction, isBusy = false, advisor = null, onAdvice, onGuide }: Props = $props();
</script>

<section class="panel span-5" data-aioson-id="relief-ladder" data-aioson-primary data-state="ready">
  <div class="panel-head">
    <h2>{t('relief.title')}</h2>
    <span class="mono muted"
      >{episodeStartedAtMs !== null ? t('relief.episode', { clock: formatClock(episodeStartedAtMs) }) : t('relief.no_episode')}</span
    >
  </div>
  <div class="mode-line">
    {#if awayMode}
      <svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>
      <span><b style="color: var(--ouro-ink)">{t('relief.away.label')}</b> {t('relief.away.text')}</span>
    {:else}
      <svg class="i" aria-hidden="true"><use href="#i-info" /></svg>
      <span><b>{t('relief.present.label')}</b> {t('relief.present.text')}</span>
    {/if}
  </div>
  <ol class="escada">
    {#each steps as step (step.n)}
      <li class="degrau" data-status={step.status} data-aioson-id="degrau-{step.n}">
        <span class="d-n">{step.n}</span>
        <div>
          <h3>{step.title} {#if step.chip}<span class="chip {step.chip.tone}">{step.chip.text}</span>{/if}</h3>
          <p class="d-what">{step.what}</p>
          <div class="d-state">{step.state}</div>
          {#if step.action && onAction}
            <div class="d-actions">
              {#each [step.action, step.secondary ?? null] as action, index (index)}
                {#if action}
                  {@const button = BUTTON[action.kind]}
                  <button
                    class="btn sm {button.tone}"
                    type="button"
                    data-aioson-id="degrau-{step.n}-{index === 0 ? 'action' : 'secondary'}"
                    disabled={isBusy}
                    onclick={() => onAction(action)}
                  >
                    {#if button.icon}<svg class="i" aria-hidden="true"><use href="#{button.icon}" /></svg>{/if}{action.label}
                  </button>
                {/if}
              {/each}
            </div>
          {/if}
          {#if step.note}
            <div class="session-note" data-aioson-id="session-note-{step.n}">
              <span class="sn-meta">{step.note.meta}</span>{step.note.text}
            </div>
          {/if}
        </div>
      </li>
    {/each}
  </ol>
  {#if advisor}
    <div class="advisor" data-aioson-id="advisor" data-rules-only={advisor.line.isRulesOnly}>
      <div class="ai-src">
        <svg class="i" aria-hidden="true"><use href="#{advisor.line.isRulesOnly ? 'i-list' : 'i-note'}" /></svg>
        <span data-aioson-id="advisor-label">{advisor.line.label}</span>
      </div>
      {#if advisor.line.text}<p class="advisor-text" data-aioson-id="advisor-text">{advisor.line.text}</p>{/if}
      {#each advisor.items as item, index (`${index}-${item.tree.id}-${item.action}`)}
        {@const row = adviceRow(item)}
        <div class="advice" data-outcome={item.outcome} data-aioson-id="advice-{index}">
          <span class="chip {row.chip.tone}">{row.chip.text}</span>
          <span class="advice-text">{row.text}</span>
          {#if row.buttonLabel && onAdvice}
            <button class="btn sm zinco" type="button" data-aioson-id="advice-{index}-action" disabled={isBusy} onclick={() => onAdvice(item)}
              >{row.buttonLabel}</button
            >
          {/if}
        </div>
      {/each}
      {#each advisor.guides as guide, index (index)}
        <div class="advice" data-outcome="guide" data-aioson-id="advice-guide-{index}">
          <span class="chip">{t('relief.ai_guide')}</span>
          <span class="advice-text">{guide.title}</span>
          {#if onGuide}
            <button class="btn sm" type="button" data-aioson-id="advice-guide-{index}-open" onclick={() => onGuide(guide)}
              >{t('relief.guide_open')}</button
            >
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .advisor {
    border-top: 1px solid var(--linha);
    margin-top: var(--s-3);
    padding-top: var(--s-2);
    display: grid;
    gap: var(--s-2);
  }
  .advisor .ai-src {
    margin-top: 0;
  }
  .advisor[data-rules-only='true'] .ai-src span {
    color: var(--marfim-2);
  }
  .advisor-text {
    margin: 0;
    font-size: var(--t-12);
    color: var(--marfim-2);
  }
  .advice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-2);
    font-size: var(--t-12);
    color: var(--marfim-2);
  }
  .advice[data-outcome='discarded'] .advice-text {
    color: var(--fumaca);
  }
  .advice-text {
    flex: 1 1 220px;
  }
</style>
