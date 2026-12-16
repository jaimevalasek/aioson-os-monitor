<script lang="ts">
  // Detalhe do item (AC-19, AC-53): a explicação e o custo de regenerar da IA (ou, sem IA, o texto
  // fixo da regra), o destino com o rebaixamento da IA, a recomendação e o projeto; ações de
  // marcar, "Ignorar nesta varredura" e "Ignorar sempre" (AC-22).
  import type { AiStatus, Candidate, RuleInfo } from '$lib/api';
  import { formatAge, formatBytes, formatDateTime, formatDaysAgo } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import { CATEGORY_VIEW, PROVIDER_NAME, RISK_VIEW, aiDecisionNote, candidateTitle, isSelectable, recommendationText } from '$lib/review';

  interface Props {
    candidate: Candidate | null;
    rule: RuleInfo | undefined;
    aiStatus: AiStatus;
    isSelected: boolean;
    isOpen: boolean;
    quarantineDir: string;
    retentionDays: number;
    activeProjectDays: number;
    nowMs: number;
    onToggle: (id: string) => void;
    onIgnore: (id: string) => void;
    onIgnoreAlways: (id: string) => void;
    onClose: () => void;
  }
  let {
    candidate,
    rule,
    aiStatus,
    isSelected,
    isOpen,
    quarantineDir,
    retentionDays,
    activeProjectDays,
    nowMs,
    onToggle,
    onIgnore,
    onIgnoreAlways,
    onClose,
  }: Props = $props();

  function projectLine(c: Candidate): string {
    const project = c.project;
    if (!project) return '';
    const activity = project.lastCommitMs
      ? t('candidate.project.last_commit', { ago: formatDaysAgo(project.lastCommitMs, nowMs) })
      : project.lastChangeMs
        ? t('candidate.project.last_change', { ago: formatDaysAgo(project.lastChangeMs, nowMs) })
        : t('candidate.project.no_activity');
    const active = c.isActive ? ` · ${t('candidate.project.active', { days: activeProjectDays })}` : '';
    return `${project.name} · ${activity}${active}`;
  }

  function destinationText(c: Candidate): string {
    if (c.category === 'regenerable') {
      return c.via ? t('candidate.destination.command', { via: c.via }) : t('candidate.destination.delete');
    }
    return t('candidate.destination.quarantine', { dir: quarantineDir, days: retentionDays });
  }
</script>

{#if !candidate}
  <aside class="panel detail" class:closed={!isOpen} id="detail" aria-label={t('candidate.detail.aria')}>
    <span class="eyebrow">{t('candidate.detail.eyebrow')}</span>
    <p style="margin-top: 12px">{t('candidate.detail.pick')}</p>
  </aside>
{:else}
  {@const isProtected = !isSelectable(candidate)}
  {@const view = CATEGORY_VIEW[isProtected ? 'protected' : candidate.category === 'regenerable' ? 'regenerable' : 'uncertain']}
  <aside class="panel detail" class:closed={!isOpen} id="detail" aria-label={t('candidate.detail.aria')} data-aioson-id="item-detail">
    <div class="panel-head" style="margin-bottom: 0">
      <span class="eyebrow">{view.title.toLowerCase()} · {candidate.rule}</span>
      <button class="btn ghost icon sm detail-close" type="button" aria-label={t('candidate.detail.close')} onclick={onClose}
        ><svg class="i" aria-hidden="true"><use href="#i-x" /></svg></button
      >
    </div>
    <div class="p">{candidateTitle(candidate)}</div>
    <div class="mini-stat">
      <b>{formatBytes(candidate.sizeBytes)}</b>
      <span class="mono muted">
        {candidate.totalBytes !== null
          ? t('candidate.detail.of_total', { size: formatBytes(candidate.totalBytes) })
          : t('candidate.detail.age', { age: formatAge(candidate.newestMs, nowMs, candidate.olderThanDays) })}
      </span>
    </div>

    {#if candidate.residue && candidate.newestMs !== null}
      <h3>{candidate.residue.verified ? rule?.sourceLabel : t('candidate.unknown')}</h3>
      <p>{t('candidate.cutoff', { modified: formatDateTime(candidate.newestMs), days: activeProjectDays, cutoff: formatDateTime(candidate.residue.cutoffMs) })}</p>
      {#if candidate.residue.verified && (isProtected || candidate.review || aiStatus === 'pending')}<p>{rule?.explanation}</p>{/if}
    {/if}
    {#if isProtected}
      <h3>{t('candidate.detail.why_protected')}</h3>
      <p data-aioson-id="detail-protection">{candidate.protection}</p>
      <p>{t('chat.protected')}</p>
      <h3>{t('candidate.detail.how_release')}</h3>
      <p>{t(candidate.isUserProtected ? 'candidate.detail.release_user' : 'candidate.detail.release_builtin')}</p>
    {:else if aiStatus === 'pending'}
      <h3>{t('candidate.detail.explanation')}</h3>
      <div style="display: grid; gap: 8px" aria-busy="true" data-aioson-id="detail-ai-pending">
        <span class="skel" style="width: 100%"></span><span class="skel" style="width: 85%"></span><span class="skel" style="width: 60%"></span>
      </div>
      <div class="ai-src"><svg class="i" aria-hidden="true"><use href="#i-note" /></svg>{t('candidate.detail.ai_pending')}</div>
      <h3>{t('candidate.detail.regen_cost')}</h3>
      <p>…</p>
      <h3>{t('candidate.detail.destination')}</h3>
      <p>{destinationText(candidate)}</p>
    {:else if candidate.review}
      {@const review = candidate.review}
      {@const note = aiDecisionNote(candidate)}
      <h3>{t('candidate.detail.explanation')}</h3>
      <p data-aioson-id="detail-explanation">{review.explanation}</p>
      <div class="ai-src">
        <svg class="i" aria-hidden="true"><use href="#i-note" /></svg>{t('candidate.detail.ai_source', { provider: PROVIDER_NAME[review.provider] })}
      </div>
      <h3>{t('candidate.detail.regen_cost')}</h3>
      <p data-aioson-id="detail-regen-cost">{review.regenCost}</p>
      <h3>{t('candidate.detail.destination')}</h3>
      <p data-aioson-id="detail-destination">{destinationText(candidate)}</p>
      <h3>{t('candidate.detail.recommendation')}</h3>
      <p data-aioson-id="detail-recommendation">
        <span class="risk {RISK_VIEW[review.risk].tone}">{t('candidate.risk', { risk: RISK_VIEW[review.risk].label })}</span> · {t(
          'candidate.ai_recommendation',
          { text: recommendationText(candidate) },
        )}
      </p>
      {#if note}<p class="muted" data-aioson-id="detail-ai-note">{note}</p>{/if}
    {:else}
      <h3>{t('candidate.detail.explanation_rule')}</h3>
      <p data-aioson-id="detail-explanation">{rule?.explanation ?? ''}</p>
      <h3>{t('candidate.detail.regen_cost')}</h3>
      <p data-aioson-id="detail-regen-cost">{rule?.regenCost ?? ''}</p>
      <h3>{t('candidate.detail.destination')}</h3>
      <p data-aioson-id="detail-destination">{destinationText(candidate)}</p>
      {#if aiStatus === 'done'}<p class="muted">{t('candidate.detail.no_ai_review')}</p>{/if}
    {/if}
    {#if candidate.project}
      <h3>{t('candidate.detail.project')}</h3>
      <p class="mono">{projectLine(candidate)}</p>
    {/if}
    {#if candidate.entryCount > 1}
      <h3>{t('candidate.detail.entries_heading')}</h3>
      <p>{t('candidate.detail.entries', { count: candidate.entryCount })}</p>
    {/if}
    {#if candidate.unreadCount > 0}
      <p class="muted" style="margin-top: 12px">{t('candidate.detail.unread', { count: candidate.unreadCount })}</p>
    {/if}

    {#if !isProtected}
      <div class="actions">
        <button class="btn sm" class:zinco={!isSelected} type="button" onclick={() => onToggle(candidate.id)}
          >{t(isSelected ? 'candidate.detail.unselect' : 'candidate.detail.select')}</button
        >
        <button class="btn ghost sm" type="button" data-aioson-id="ignore-{candidate.id}" onclick={() => onIgnore(candidate.id)}
          >{t('candidate.detail.ignore')}</button
        >
        <button
          class="btn ghost sm"
          type="button"
          data-aioson-id="ignore-always-{candidate.id}"
          onclick={() => onIgnoreAlways(candidate.id)}
          ><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{t('candidate.detail.ignore_always')}</button
        >
      </div>
    {/if}
  </aside>
{/if}
