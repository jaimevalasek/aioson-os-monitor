<script lang="ts">
  // Revisão (CAP-review): estado varrendo com progresso, lista agrupada por categoria, filtros,
  // busca, seleção com projeção na Régua, detalhe, "Ignorar" e "Ignorar sempre" com "Desfazer",
  // e "Revisar e confirmar" com o modal do lote (AC-23). Uma lista nova não troca a seleção em uso
  // nem o modal aberto: aparece como "Nova lista pronta" (AC-54). A revisão por IA chega depois da
  // lista: "IA analisando", a explicação de cada item ou "Revisão por IA indisponível" com
  // "Tentar de novo" (AC-17); a resposta atualiza só a lista, nunca o modal aberto (AC-53). Com a
  // limpeza automática ligada, os textos de "nada sai sem você" nomeiam a exceção (AC-PG-54).
  import { goto } from '$app/navigation';
  import BatchSummary from '$lib/components/BatchSummary.svelte';
  import CandidateDetail from '$lib/components/CandidateDetail.svelte';
  import CandidateList from '$lib/components/CandidateList.svelte';
  import ConfirmModal from '$lib/components/ConfirmModal.svelte';
  import DiskRuler from '$lib/components/DiskRuler.svelte';
  import ScanNowButton from '$lib/components/ScanNowButton.svelte';
  import {
    confirmBatch,
    discardBatchProposal,
    getSettings,
    prepareBatch,
    protectCandidate,
    retryAiReview,
    unprotectCandidate,
    type BatchProposal,
  } from '$lib/api';
  import {
    acceptPendingList,
    applyScanSnapshot,
    batchView,
    clearSelection,
    diskStatus,
    ignoredIds,
    isBatchActive,
    isConfirmOpen,
    isSelectionTouched,
    now,
    pendingSnapshot,
    reviewFilter,
    scanSnapshot,
    selectRecommended,
    selectedIds,
    settingsView,
    toggleSelected,
  } from '$lib/app-state';
  import { autoCleanOn, reviewContext, reviewSafetyNote } from '$lib/auto-clean';
  import { plural } from '$lib/batch';
  import { bytesToGb, displayPath, formatBytes, formatClock, formatDuration, formatReadingAgo } from '$lib/format';
  import {
    FILTER_LABELS,
    PROVIDER_NAME,
    aiMetaText,
    categoryCounts,
    filterCandidates,
    findRule,
    groupByCategory,
    isSelectable,
    selectionTotals,
    visibleCandidates,
    type CategoryFilter,
  } from '$lib/review';
  import { showToast } from '$lib/toasts';

  const snapshot = $derived($scanSnapshot);
  const report = $derived(snapshot?.report ?? null);
  const isScanning = $derived(snapshot?.status === 'scanning');
  // Com a seleção em uso ou o modal aberto, a lista fica na tela enquanto a análise roda.
  const isListHeld = $derived(report !== null && ($isSelectionTouched || $isConfirmOpen));
  const showProgress = $derived(isScanning && !isListHeld);
  const visible = $derived(report ? visibleCandidates(report.candidates, $ignoredIds) : []);
  const list = $derived(report ? filterCandidates(report, visible, $reviewFilter) : []);
  const groups = $derived(groupByCategory(list));
  const counts = $derived(categoryCounts(visible));
  const totals = $derived(selectionTotals(visible, $selectedIds));
  const protectedCount = $derived(visible.filter((c) => c.category === 'protected').length);
  const sourceLabel = $derived(
    report && $reviewFilter.source ? (report.rules.find((r) => r.sourceKey === $reviewFilter.source)?.sourceLabel ?? $reviewFilter.source) : null,
  );
  const settings = $derived($settingsView?.settings);
  const ai = $derived(report?.ai ?? null);
  const aiProvider = $derived(PROVIDER_NAME[ai?.provider ?? 'claude']);
  let isRetryingAi = $state(false);

  /** "Tentar de novo" (AC-17): a mesma lista volta para "IA analisando" pelo evento do backend. */
  async function retryAi() {
    if (!report || isRetryingAi) return;
    isRetryingAi = true;
    try {
      await retryAiReview(report.startedAtMs);
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
    } finally {
      isRetryingAi = false;
    }
  }

  let currentId = $state<string | null>(null);
  let isDetailOpen = $state(false);
  const current = $derived(visible.find((c) => c.id === currentId) ?? null);

  let proposal = $state<BatchProposal | null>(null);
  let isPreparing = $state(false);
  let isConfirming = $state(false);
  const confirmBlocker = $derived(
    $isBatchActive
      ? 'Uma limpeza está em andamento.'
      : isScanning
        ? 'Uma análise está em andamento.'
        : totals.count === 0
          ? 'Marque ao menos um item.'
          : null,
  );

  /** "Revisar e confirmar": o backend monta o lote a partir desta lista e o modal o mostra (AC-23). */
  async function openConfirm() {
    if (!report || confirmBlocker || isPreparing) return;
    const ids = visible.filter((c) => $selectedIds.has(c.id) && isSelectable(c)).map((c) => c.id);
    isPreparing = true;
    try {
      proposal = await prepareBatch(report.startedAtMs, ids);
      isConfirmOpen.set(true);
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
    } finally {
      isPreparing = false;
    }
  }

  function closeConfirm() {
    if (proposal) discardBatchProposal(proposal.id).catch(() => undefined);
    proposal = null;
    isConfirmOpen.set(false);
  }

  /** "Limpar X GB": só o lote mostrado é executado (AC-24); a execução abre na tela do lote. */
  async function runConfirmed() {
    if (!proposal || isConfirming) return;
    isConfirming = true;
    try {
      batchView.set(await confirmBatch(proposal.id));
      proposal = null;
      isConfirmOpen.set(false);
      await goto('/batch');
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
      proposal = null;
      isConfirmOpen.set(false);
    } finally {
      isConfirming = false;
    }
  }

  function setCategory(category: CategoryFilter) {
    reviewFilter.update((filter) => ({ ...filter, category, source: null }));
  }

  function openDetail(id: string) {
    currentId = id;
    isDetailOpen = true;
  }

  function removeId(set: Set<string>, id: string): Set<string> {
    const next = new Set(set);
    next.delete(id);
    return next;
  }

  function ignore(id: string) {
    const wasSelected = $selectedIds.has(id);
    ignoredIds.update((ids) => new Set(ids).add(id));
    selectedIds.update((ids) => removeId(ids, id));
    isDetailOpen = false;
    showToast('Ignorado nesta varredura.', {
      undo: () => {
        ignoredIds.update((ids) => removeId(ids, id));
        if (wasSelected) selectedIds.update((ids) => new Set(ids).add(id));
      },
    });
  }

  async function refreshSettings() {
    settingsView.set(await getSettings());
  }

  async function ignoreAlways(id: string) {
    const wasSelected = $selectedIds.has(id);
    try {
      applyScanSnapshot(await protectCandidate(id));
      await refreshSettings();
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
      return;
    }
    showToast('Protegido. Não aparece mais como selecionável.', {
      undo: async () => {
        try {
          applyScanSnapshot(await unprotectCandidate(id));
          if (wasSelected) selectedIds.update((ids) => new Set(ids).add(id));
          await refreshSettings();
        } catch (error) {
          showToast(String(error), { tone: 'alert' });
        }
      },
    });
  }
</script>

<div class="page-head">
  <div>
    <h1>O que pode sair do C:</h1>
    <p class="page-ctx" data-aioson-id="review-context">{reviewContext($autoCleanOn)}</p>
  </div>
  {#if showProgress}
    <div class="scan-meta"><span>varredura em andamento</span></div>
  {:else if report}
    <div class="scan-meta" data-aioson-id="scan-meta">
      <span>varredura hoje, {formatClock(report.startedAtMs)} · em {formatDuration(report.durationMs)}</span>
      <span>{visible.length - protectedCount} candidatos · {protectedCount} protegidos</span>
      <span data-aioson-id="ai-meta">{aiMetaText(report.ai)}</span>
    </div>
  {/if}
</div>

{#snippet ruler(projection: boolean)}
  {#if $diskStatus}
    <DiskRuler
      compact
      {projection}
      projectedGainGb={bytesToGb(totals.bytes)}
      freeGb={bytesToGb($diskStatus.freeBytes)}
      totalGb={bytesToGb($diskStatus.totalBytes)}
      warningGb={$diskStatus.warningGb}
      criticalGb={$diskStatus.criticalGb}
      state={$diskStatus.state}
      readingText={formatReadingAgo($diskStatus.readAtMs, $now)}
      intervalSecs={$diskStatus.intervalSecs}
    />
  {/if}
{/snippet}

{#snippet unreadBanner()}
  {#if report && report.unread.length > 0}
    <div class="banner warn" data-state="error" data-aioson-id="scan-unread">
      <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
      <div class="b-body">
        <b>{report.unread.length === 1 ? '1 local não lido' : `${report.unread.length} locais não lidos`}</b>
        {#each report.unread.slice(0, 5) as item (item.path)}
          <p class="mono">{displayPath(item.path)} · {item.reason}</p>
        {/each}
        {#if report.unread.length > 5}<p>e mais {report.unread.length - 5}.</p>{/if}
      </div>
    </div>
  {/if}
{/snippet}

{#if showProgress}
  {@render ruler(false)}
  <section class="panel scan-panel" style="margin-top: 16px" data-state="loading" aria-busy="true" data-aioson-id="scan-progress">
    <div class="panel-head" style="margin: 0">
      <h2>Varrendo o C:</h2>
      <span class="mono">{snapshot?.progress?.percent ?? 0}%</span>
    </div>
    <div
      class="progress"
      role="progressbar"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={snapshot?.progress?.percent ?? 0}
      aria-label="Progresso da varredura"
    >
      <span style:width="{snapshot?.progress?.percent ?? 0}%"></span>
    </div>
    <div class="scan-log">
      {#each snapshot?.progress?.log ?? [] as line, index (index)}
        <span class:cur={index === (snapshot?.progress?.log.length ?? 0) - 1}>{displayPath(line)}</span>
      {/each}
    </div>
    <p class="muted" style="margin: 0">A lista por regras aparece assim que a varredura terminar.</p>
  </section>
{:else if !report}
  <section class="panel empty-state" data-state="empty" data-aioson-id="review-empty">
    <h2 class="voice-human">Nenhuma análise ainda.</h2>
    <p>
      A análise procura o que o seu fluxo de dev deixa para trás e lista aqui cada item com a regra, o tamanho e o destino.
      {reviewSafetyNote($autoCleanOn)}
    </p>
    {#if snapshot?.error}<p class="mono">{snapshot.error}</p>{/if}
    <div><ScanNowButton /></div>
  </section>
{:else if report.candidates.length === 0}
  {@render ruler(true)}
  <section class="panel empty-state" style="margin-top: 16px" data-state="empty" data-aioson-id="review-empty">
    <h2 class="voice-human">Nada a limpar agora.</h2>
    <p>
      Nenhuma regra encontrou lixo em {report.roots.map(displayPath).join(', ') || 'nenhuma raiz'} nem nos locais do catálogo.
      {#if $diskStatus}O C: está com {formatBytes($diskStatus.freeBytes)} livres.{/if}
    </p>
    {@render unreadBanner()}
    <div style="display: flex; gap: 8px; flex-wrap: wrap">
      <ScanNowButton label="Analisar de novo" />
      <a class="btn ghost" href="/settings">Ver o escopo da varredura</a>
    </div>
  </section>
{:else}
  <div class="review" data-state="ready">
    <div class="review-main">
      {@render ruler(true)}
      <div class="toolbar">
        <div class="seg" role="group" aria-label="Filtrar por categoria">
          {#each FILTER_LABELS as [category, label] (category)}
            <button
              type="button"
              aria-pressed={$reviewFilter.category === category && !$reviewFilter.source}
              data-filter={category}
              onclick={() => setCategory(category)}>{label} <span class="mono">{counts[category]}</span></button
            >
          {/each}
        </div>
        <label class="search">
          <svg class="i" aria-hidden="true"><use href="#i-search" /></svg>
          <input
            type="search"
            aria-label="Buscar por caminho ou regra"
            inputmode="search"
            autocomplete="off"
            placeholder="Buscar caminho ou regra"
            maxlength="120"
            bind:value={$reviewFilter.query}
          />
        </label>
        <span class="hide-sm-row" style="display: inline-flex; gap: 8px">
          <button class="btn ghost sm" type="button" onclick={() => selectRecommended(visible)}>Selecionar recomendados</button>
          <button class="btn ghost sm" type="button" onclick={clearSelection}>Desmarcar tudo</button>
        </span>
      </div>

      <section class="list" aria-label="Candidatos de limpeza" data-aioson-primary data-aioson-id="review-list" data-aioson-tour="review-list">
        {#if report.unread.length > 0 || sourceLabel || $pendingSnapshot || isScanning || ai?.status === 'pending' || ai?.status === 'unavailable' || (ai?.notSentCount ?? 0) > 0}
          <div class="list-banners">
            {#if $pendingSnapshot}
              <div class="banner ok" data-aioson-id="new-list-ready">
                <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
                <div class="b-body">
                  <b>Nova lista pronta</b>
                  <p>A análise terminou. Esta lista e a sua seleção ficam na tela até você trocar.</p>
                </div>
                <button class="btn zinco sm" type="button" disabled={$isConfirmOpen} onclick={acceptPendingList}>Ver a nova lista</button>
              </div>
            {:else if isScanning}
              <div class="banner" data-state="loading" aria-busy="true" data-aioson-id="scan-in-background">
                <div class="b-body">
                  <b>Analisando de novo · {snapshot?.progress?.percent ?? 0}%</b>
                  <p>Esta lista e a sua seleção ficam na tela; a nova aparece aqui quando terminar.</p>
                </div>
              </div>
            {/if}
            {#if ai?.status === 'unavailable'}
              <div class="banner err" role="alert" data-state="error" data-aioson-id="ai-unavailable">
                <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
                <div class="b-body">
                  <b>Revisão por IA indisponível</b>
                  <p>{ai.reason ?? ''} A lista abaixo usa as explicações fixas de cada regra. Nada muda nas regras de segurança.</p>
                </div>
                <div class="b-actions">
                  <button class="btn sm" type="button" disabled={isRetryingAi} aria-busy={isRetryingAi} data-aioson-id="action-retry-ai" onclick={retryAi}
                    >Tentar de novo</button
                  >
                </div>
              </div>
            {:else if ai?.status === 'pending'}
              <div class="banner" aria-busy="true" data-state="loading" data-aioson-id="ai-pending">
                <svg class="i lg" aria-hidden="true"><use href="#i-note" /></svg>
                <div class="b-body">
                  <b>A IA está lendo os metadados</b>
                  <p>
                    O {aiProvider} recebeu caminho, tamanho e idade de cada item, sem conteúdo de arquivo. Você já pode marcar itens pela
                    regra.
                  </p>
                </div>
              </div>
            {/if}
            {#if ai && ai.status === 'done' && ai.notSentCount > 0}
              <div class="banner" data-aioson-id="ai-not-sent">
                <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
                <div class="b-body">
                  <b>{plural(ai.notSentCount, 'item não foi revisado', 'itens não foram revisados')} pela IA</b>
                  <p>Não couberam no limite de uma chamada e ficam com o texto fixo da regra.</p>
                </div>
              </div>
            {/if}
            {@render unreadBanner()}
            {#if sourceLabel}
              <div class="banner" data-aioson-id="source-filter">
                <div class="b-body"><b>Filtrado por fonte: {sourceLabel}</b></div>
                <button class="btn sm" type="button" onclick={() => setCategory('all')}>Ver tudo</button>
              </div>
            {/if}
          </div>
        {/if}
        {#if groups.length > 0}
          <CandidateList
            {groups}
            selected={$selectedIds}
            {currentId}
            nowMs={$now}
            aiStatus={report.ai.status}
            onToggle={toggleSelected}
            onOpen={openDetail}
          />
        {:else}
          <div class="empty-state" data-state="empty" style="padding: 32px">
            <h2 style="font-size: 20px">Nenhum item com esse filtro.</h2>
            <button class="btn ghost" type="button" onclick={() => reviewFilter.set({ category: 'all', query: '', source: null })}
              >Limpar filtro</button
            >
          </div>
        {/if}
      </section>
      <div class="only-sm">
        <button class="btn ghost sm" type="button" onclick={() => selectRecommended(visible)}>Selecionar recomendados</button>
        <button class="btn ghost sm" type="button" onclick={clearSelection}>Desmarcar tudo</button>
      </div>

      {#if report.dockerDisk && !$reviewFilter.source && $reviewFilter.category === 'all'}
        <div class="docker-strip" data-aioson-id="review-docker-strip">
          <svg class="i lg" aria-hidden="true"><use href="#i-box" /></svg>
          <div style="flex: 1; min-width: 200px">
            <b>docker_data.vhdx · {formatBytes(report.dockerDisk.sizeBytes)}</b>
            <div class="soft" style="font-size: 13px">
              O Docker tem fluxo próprio: limpar por dentro, parar, compactar. Não entra neste lote.
            </div>
          </div>
          <a class="btn zinco sm" href="/docker">Abrir fluxo do Docker</a>
        </div>
      {/if}

      <div class="gate" data-aioson-id="confirm-gate" data-aioson-tour="gate">
        <div class="totals">
          <span class="eyebrow">marcados</span>
          <b data-aioson-id="selection-total">{totals.count} {totals.count === 1 ? 'item' : 'itens'} · {formatBytes(totals.bytes)}</b>
          <span class="split" data-aioson-id="selection-split"
            >{totals.deleteCount} apagar de vez ({formatBytes(totals.deleteBytes)}) · {totals.quarantineCount} quarentena ({formatBytes(
              totals.quarantineBytes,
            )})</span
          >
        </div>
        <span class="intent voice-human">Você decide o que sai.</span>
        <button
          class="btn gate"
          type="button"
          disabled={confirmBlocker !== null || isPreparing}
          aria-busy={isPreparing}
          title={confirmBlocker ?? undefined}
          data-aioson-id="action-review-confirm"
          onclick={openConfirm}>Revisar e confirmar</button
        >
        {#if confirmBlocker && totals.count > 0}<span class="mono muted scan-reason">{confirmBlocker}</span>{/if}
      </div>
    </div>
    <CandidateDetail
      candidate={current}
      rule={current ? findRule(report, current.rule) : undefined}
      aiStatus={report.ai.status}
      isSelected={current ? $selectedIds.has(current.id) : false}
      isOpen={isDetailOpen}
      quarantineDir={settings?.quarantineDir ?? 'D:\\CleanDev\\quarantine'}
      retentionDays={settings?.quarantineRetentionDays ?? 7}
      activeProjectDays={report.activeProjectDays}
      nowMs={$now}
      onToggle={toggleSelected}
      onIgnore={ignore}
      onIgnoreAlways={ignoreAlways}
      onClose={() => (isDetailOpen = false)}
    />
  </div>
{/if}

{#if proposal}
  <ConfirmModal
    title="Limpar {plural(proposal.items.length, 'item', 'itens')} ({formatBytes(proposal.totalBytes)}) do C:?"
    consequence="Cada item é conferido de novo antes de sair. Se algo mudou desde a varredura, ele é pulado."
    confirmLabel="Limpar {formatBytes(proposal.totalBytes)}"
    intent="Esta é a sua decisão."
    isBusy={isConfirming}
    onConfirm={runConfirmed}
    onCancel={closeConfirm}
  >
    <BatchSummary {proposal} />
  </ConfirmModal>
{/if}
