<script lang="ts">
  // Lista da Revisão agrupada por categoria (AC-20): caminho, regra, sinal de projeto ativo,
  // risco e recomendação da IA (ou "só regra"), destino, idade e tamanho; protegidos com cadeado e
  // sem marcação (AC-10). Enquanto a IA analisa, a coluna mostra o carregamento (AC-17).
  import type { AiStatus, Candidate } from '$lib/api';
  import { formatAge, formatBytes } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import { CATEGORY_VIEW, RISK_VIEW, candidateTitle, isSelectable, recommendationText, type CandidateGroup } from '$lib/review';

  interface Props {
    groups: CandidateGroup[];
    selected: ReadonlySet<string>;
    currentId: string | null;
    nowMs: number;
    aiStatus: AiStatus;
    onToggle: (id: string) => void;
    onOpen: (id: string) => void;
  }
  let { groups, selected, currentId, nowMs, aiStatus, onToggle, onOpen }: Props = $props();
  const isAiPending = $derived(aiStatus === 'pending');

  function destination(candidate: Candidate): string {
    return t(candidate.category === 'regenerable' ? 'review.destination.regenerable' : 'candidate.destination_quarantine');
  }
</script>

{#each groups as group (group.category)}
  {@const view = CATEGORY_VIEW[group.category]}
  <div data-category={group.category}>
    <div class="group-head">
      <h3>{view.title}</h3>
      <span class="mono">{group.items.length} · {formatBytes(group.totalBytes)}</span>
      <span class="dest chip {view.chip}">{view.destination}</span>
    </div>
    {#each group.items as candidate (candidate.id)}
      {@const isProtected = !isSelectable(candidate)}
      {@const isChecked = selected.has(candidate.id)}
      {@const title = candidateTitle(candidate)}
      {@const review = candidate.review}
      <!-- O clique na linha é atalho; o botão do caminho dá o mesmo acesso pelo teclado. -->
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="row"
        class:is-protected={isProtected}
        data-current={candidate.id === currentId ? 'true' : 'false'}
        data-aioson-id="cand-{candidate.id}"
        data-rule={candidate.rule}
        data-path={candidate.path}
        aria-busy={isAiPending && !isProtected ? 'true' : undefined}
        onclick={() => onOpen(candidate.id)}
      >
        {#if isProtected}
          <span class="cb" aria-disabled="true" role="checkbox" aria-checked="false" aria-label={t('candidate.protected_aria')}
            ><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg></span
          >
        {:else}
          <button
            class="cb"
            type="button"
            role="checkbox"
            aria-checked={isChecked}
            aria-label={t('candidate.select_aria', { title })}
            data-aioson-id="select-{candidate.id}"
            onclick={(event) => {
              event.stopPropagation();
              onToggle(candidate.id);
            }}
          >
            {#if isChecked}<svg class="i" aria-hidden="true"><use href="#i-check" /></svg>{/if}
          </button>
        {/if}
        <button
          type="button"
          class="path"
          aria-current={candidate.id === currentId ? 'true' : 'false'}
          aria-label={t('candidate.open_aria', { title })}
          onclick={(event) => {
            event.stopPropagation();
            onOpen(candidate.id);
          }}
        >
          <span class="p" {title}><bdi>{title}</bdi></span>
          <span class="tags">
            {#if candidate.residue}
              <span class="rule-id">{candidate.residue.verified ? t(`rule.${candidate.rule}.label`) : t('candidate.unknown')}</span>
              {#if candidate.residue.verified && !isProtected}<span class="chip">{t('candidate.manual')}</span>{/if}
            {:else}
              <span class="rule-id">{candidate.rule}</span>
            {/if}
            {#if candidate.isActive}<span class="chip warn"><span class="dot"></span>{t('candidate.active_project')}</span>{/if}
            {#if candidate.via}<span class="chip">{t('candidate.via', { via: candidate.via })}</span>{/if}
            {#if candidate.rule === 'stray-path-dirs'}<span class="chip warn"><span class="dot"></span>{t('candidate.stray')}</span>{/if}
            {#if isProtected}<span class="chip"><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{t('candidate.protected')}</span>{/if}
          </span>
          {#if !isProtected}
            <span class="ai-inline tags">
              {#if isAiPending}<span class="skel" style="width: 90px"></span>
              {:else if review}<span class="risk {RISK_VIEW[review.risk].tone}">{RISK_VIEW[review.risk].label}</span>
              {:else}<span class="muted mono">{t('candidate.rule_only')}</span>{/if}
            </span>
          {/if}
        </button>
        <div class="ai" data-aioson-id="ai-{candidate.id}">
          {#if isProtected}
            <span class="muted">{candidate.protection}</span>
          {:else if isAiPending}
            <span class="skel" style="width: 120px"></span><span class="skel" style="width: 80px"></span>
          {:else if review}
            <span class="risk {RISK_VIEW[review.risk].tone}">{t('candidate.risk', { risk: RISK_VIEW[review.risk].label })}</span>
            <span class="rec">{t('candidate.ai_recommendation', { text: recommendationText(candidate) })}</span>
          {:else}
            <span class="muted">{t('candidate.rule_only_destination', { destination: destination(candidate) })}</span>
          {/if}
        </div>
        <div class="age">{formatAge(candidate.newestMs, nowMs, candidate.olderThanDays)}</div>
        <div class="size">{formatBytes(candidate.sizeBytes)}</div>
      </div>
    {/each}
  </div>
{/each}
