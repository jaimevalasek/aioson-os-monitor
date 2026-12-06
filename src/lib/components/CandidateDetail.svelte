<script lang="ts">
  // Detalhe do item (AC-19, AC-53): a explicação e o custo de regenerar da IA (ou, sem IA, o texto
  // fixo da regra), o destino com o rebaixamento da IA, a recomendação e o projeto; ações de
  // marcar, "Ignorar nesta varredura" e "Ignorar sempre" (AC-22).
  import type { AiStatus, Candidate, RuleInfo } from '$lib/api';
  import { formatAge, formatBytes, formatDaysAgo } from '$lib/format';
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
      ? `último commit ${formatDaysAgo(project.lastCommitMs, nowMs)}`
      : project.lastChangeMs
        ? `sem commit · arquivo mudado ${formatDaysAgo(project.lastChangeMs, nowMs)}`
        : 'sem atividade registrada';
    return `${project.name} · ${activity}${c.isActive ? ` · ativo (menos de ${activeProjectDays} dias)` : ''}`;
  }

  function destinationText(c: Candidate): string {
    if (c.category === 'regenerable') {
      return c.via ? `Limpo pelo comando ${c.via}. Libera o C: na hora.` : 'Apagado de vez. Libera o C: na hora.';
    }
    return `Movido para a quarentena em ${quarantineDir}. Volta por ${retentionDays} dias.`;
  }
</script>

{#if !candidate}
  <aside class="panel detail" class:closed={!isOpen} id="detail" aria-label="Detalhe do item">
    <span class="eyebrow">detalhe</span>
    <p style="margin-top: 12px">Escolha um item da lista para ver a explicação, o custo de regenerar e as ações.</p>
  </aside>
{:else}
  {@const isProtected = !isSelectable(candidate)}
  {@const view = CATEGORY_VIEW[isProtected ? 'protected' : candidate.category === 'regenerable' ? 'regenerable' : 'uncertain']}
  <aside class="panel detail" class:closed={!isOpen} id="detail" aria-label="Detalhe do item" data-aioson-id="item-detail">
    <div class="panel-head" style="margin-bottom: 0">
      <span class="eyebrow">{view.title.toLowerCase()} · {candidate.rule}</span>
      <button class="btn ghost icon sm detail-close" type="button" aria-label="Fechar detalhe" onclick={onClose}
        ><svg class="i" aria-hidden="true"><use href="#i-x" /></svg></button
      >
    </div>
    <div class="p">{candidateTitle(candidate)}</div>
    <div class="mini-stat">
      <b>{formatBytes(candidate.sizeBytes)}</b>
      <span class="mono muted">
        {candidate.totalBytes !== null
          ? `de ${formatBytes(candidate.totalBytes)} no total`
          : `idade ${formatAge(candidate.newestMs, nowMs, candidate.olderThanDays)}`}
      </span>
    </div>

    {#if isProtected}
      <h3>Por que está protegido</h3>
      <p data-aioson-id="detail-protection">{candidate.protection}</p>
      <h3>Como liberar</h3>
      <p>
        {candidate.isUserProtected
          ? 'Só removendo a proteção em Configurações › Caminhos protegidos. O item então volta a aparecer na revisão.'
          : 'É uma proteção embutida do Aioson OS Monitor: não pode ser removida.'}
      </p>
    {:else if aiStatus === 'pending'}
      <h3>Explicação</h3>
      <div style="display: grid; gap: 8px" aria-busy="true" data-aioson-id="detail-ai-pending">
        <span class="skel" style="width: 100%"></span><span class="skel" style="width: 85%"></span><span class="skel" style="width: 60%"></span>
      </div>
      <div class="ai-src"><svg class="i" aria-hidden="true"><use href="#i-note" /></svg>IA analisando os metadados…</div>
      <h3>Custo de regenerar</h3>
      <p>…</p>
      <h3>Destino se confirmar</h3>
      <p>{destinationText(candidate)}</p>
    {:else if candidate.review}
      {@const review = candidate.review}
      {@const note = aiDecisionNote(candidate)}
      <h3>Explicação</h3>
      <p data-aioson-id="detail-explanation">{review.explanation}</p>
      <div class="ai-src"><svg class="i" aria-hidden="true"><use href="#i-note" /></svg>{PROVIDER_NAME[review.provider]} · só metadados · sem sessão gravada</div>
      <h3>Custo de regenerar</h3>
      <p data-aioson-id="detail-regen-cost">{review.regenCost}</p>
      <h3>Destino se confirmar</h3>
      <p data-aioson-id="detail-destination">{destinationText(candidate)}</p>
      <h3>Recomendação</h3>
      <p data-aioson-id="detail-recommendation">
        <span class="risk {RISK_VIEW[review.risk].tone}">risco {RISK_VIEW[review.risk].label}</span> · IA: {recommendationText(candidate)}
      </p>
      {#if note}<p class="muted" data-aioson-id="detail-ai-note">{note}</p>{/if}
    {:else}
      <h3>Explicação (texto fixo da regra)</h3>
      <p data-aioson-id="detail-explanation">{rule?.explanation ?? ''}</p>
      <h3>Custo de regenerar</h3>
      <p data-aioson-id="detail-regen-cost">{rule?.regenCost ?? ''}</p>
      <h3>Destino se confirmar</h3>
      <p data-aioson-id="detail-destination">{destinationText(candidate)}</p>
      {#if aiStatus === 'done'}<p class="muted">Sem revisão da IA para este item: vale o texto da regra.</p>{/if}
    {/if}
    {#if candidate.project}
      <h3>Projeto</h3>
      <p class="mono">{projectLine(candidate)}</p>
    {/if}
    {#if candidate.entryCount > 1}
      <h3>O que entra</h3>
      <p>{candidate.entryCount} itens desta pasta, medidos nesta análise.</p>
    {/if}
    {#if candidate.unreadCount > 0}
      <p class="muted" style="margin-top: 12px">
        {candidate.unreadCount === 1 ? '1 pasta dentro não pôde ser lida' : `${candidate.unreadCount} pastas dentro não puderam ser lidas`}; o
        tamanho real pode ser maior.
      </p>
    {/if}

    {#if !isProtected}
      <div class="actions">
        <button class="btn sm" class:zinco={!isSelected} type="button" onclick={() => onToggle(candidate.id)}
          >{isSelected ? 'Desmarcar' : 'Marcar'}</button
        >
        <button class="btn ghost sm" type="button" data-aioson-id="ignore-{candidate.id}" onclick={() => onIgnore(candidate.id)}
          >Ignorar nesta varredura</button
        >
        <button
          class="btn ghost sm"
          type="button"
          data-aioson-id="ignore-always-{candidate.id}"
          onclick={() => onIgnoreAlways(candidate.id)}
          ><svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>Ignorar sempre</button
        >
      </div>
    {/if}
  </aside>
{/if}
