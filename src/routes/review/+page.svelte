<script lang="ts">
  import { onDestroy } from 'svelte';
  import MonitorChat from '$lib/components/MonitorChat.svelte';
  import { resetUndo } from '$lib/selection-comparison';
  let chatOpen = $state(false);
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
    reviewSelection,
    reviewRevision,
    scanSnapshot,
    selectRecommended,
    selectedIds,
    settingsView,
    toggleSelected,
  } from '$lib/app-state';
  import { autoCleanOn, reviewContext, reviewSafetyNote } from '$lib/auto-clean';
  import { bytesToGb, displayPath, formatBytes, formatClock, formatDuration, formatReadingAgo } from '$lib/format';
  import { t } from '$lib/i18n.svelte';
  import {
    filterLabels,
    PROVIDER_NAME,
    aiMetaText,
    categoryCounts,
    findRule,
    groupByCategory,
    type CategoryFilter,
  } from '$lib/review';
  import { showToast } from '$lib/toasts';

  const snapshot = $derived($scanSnapshot);
  const report = $derived(snapshot?.report ?? null);
  const isScanning = $derived(snapshot?.status === 'scanning');
  // Com a seleção em uso ou o modal aberto, a lista fica na tela enquanto a análise roda.
  const isListHeld = $derived(report !== null && ($isSelectionTouched || $isConfirmOpen));
  const showProgress = $derived(isScanning && !isListHeld);
  const visible = $derived($reviewSelection.visible);
  const list = $derived($reviewSelection.list);
  const groups = $derived(groupByCategory(list));
  const counts = $derived(categoryCounts(visible));
  const totals = $derived($reviewSelection.totals);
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
  let disposed = false;
  onDestroy(() => {
    disposed = true;
    if (proposal && !isConfirming) closeConfirm();
  });
  let reviewButton = $state<HTMLButtonElement>();
  let isPreparing = $state(false);
  let isConfirming = $state(false);
  const confirmBlocker = $derived(
    $isBatchActive
      ? t('review.blocker.batch')
      : isScanning
        ? t('review.blocker.scan')
        : totals.count === 0
          ? t('review.blocker.none_selected')
          : null,
  );

  /** "Revisar e confirmar": o backend monta o lote a partir desta lista e o modal o mostra (AC-23). */
  async function openConfirm() {
    if (!report || confirmBlocker || isPreparing || proposal || isConfirming) return;
    const revision = $reviewRevision;
    const ids = $reviewSelection.items.map(c => c.id);
    isPreparing = true;
    try {
      const prepared = await prepareBatch(report.startedAtMs, ids);
      if (disposed || revision !== $reviewRevision) {
        await discardBatchProposal(prepared.id);
        if (!disposed) showToast(t('batch_exec.error.proposal_mismatch'), { tone: 'alert' });
        return;
      }
      proposal = prepared;
      isConfirmOpen.set(true);
    } catch (error) {
      showToast(String(error), { tone: 'alert' });
    } finally {
      isPreparing = false;
    }
  }

  async function closeConfirm() {
    if (isConfirming) return;
    const id = proposal?.id;
    proposal = null;
    isConfirmOpen.set(false);
    if (!id) return;
    try {
      await discardBatchProposal(id);
    } catch (error) {
      if (!disposed) showToast(String(error), { tone: 'alert' });
    }
  }

  /** "Limpar X GB": só o lote mostrado é executado (AC-24); a execução abre na tela do lote. */
  async function runConfirmed() {
    if (!proposal || isConfirming) return;
    isConfirming = true;
    try {
      const started = await confirmBatch(proposal.id);
      // Progress and completion events may arrive before the command returns.
      batchView.update(current => current?.id === started.id ? current : started);
      resetUndo();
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
    chatOpen = false;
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
    showToast(t('review.toast.ignored'), {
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
    showToast(t('review.toast.protected'), {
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
    <h1>{t('review.heading')}</h1>
    <p class="page-ctx" data-aioson-id="review-context">{reviewContext($autoCleanOn)}</p>
  </div>
  {#if showProgress}
    <div class="scan-meta"><span>{t('review.meta.scanning')}</span></div>
  {:else if report}
    <div class="scan-meta review-meta" data-aioson-id="scan-meta">
      <span>{t('review.meta.scan', { time: formatClock(report.startedAtMs), duration: formatDuration(report.durationMs) })}</span>
      <span>{t('review.meta.counts', { candidates: visible.length - protectedCount, protected: protectedCount })}</span>
      <span class="ai-result" data-aioson-id="ai-meta" role="status">{aiMetaText(report.ai)}</span>
    </div>
  {/if}
</div>

{#snippet ruler(projection: boolean)}
  {#if $diskStatus}
    <DiskRuler
      compact
      {projection}
      projectedGainGb={bytesToGb(totals.deleteBytes)}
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
        <b>{t('review.unread.title', { count: report.unread.length })}</b>
        {#each report.unread.slice(0, 5) as item (item.path)}
          <p class="mono">{displayPath(item.path)} · {item.reason}</p>
        {/each}
        {#if report.unread.length > 5}<p>{t('review.unread.more', { more: report.unread.length - 5 })}</p>{/if}
      </div>
    </div>
  {/if}
{/snippet}

<MonitorChat scope="review" bind:open={chatOpen} items={$reviewSelection.items} excluded={$reviewSelection.excluded}
  report={report?.startedAtMs ?? null} reviewVersion={$reviewRevision} blocked={isPreparing || $isConfirmOpen}>
{#if showProgress}
  {@render ruler(false)}
  <section class="panel scan-panel" style="margin-top: 16px" data-state="loading" aria-busy="true" data-aioson-id="scan-progress">
    <div class="panel-head" style="margin: 0">
      <h2>{t('review.progress.heading')}</h2>
      <span class="mono">{snapshot?.progress?.percent ?? 0}%</span>
    </div>
    <div
      class="progress"
      role="progressbar"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={snapshot?.progress?.percent ?? 0}
      aria-label={t('review.progress.aria')}
    >
      <span style:width="{snapshot?.progress?.percent ?? 0}%"></span>
    </div>
    <div class="scan-log">
      {#each snapshot?.progress?.log ?? [] as line, index (index)}
        <span class:cur={index === (snapshot?.progress?.log.length ?? 0) - 1}>{displayPath(line)}</span>
      {/each}
    </div>
    <p class="muted" style="margin: 0">{t('review.progress.note')}</p>
  </section>
{:else if !report}
  <section class="panel empty-state" data-state="empty" data-aioson-id="review-empty">
    <h2 class="voice-human">{t('review.empty.heading')}</h2>
    <p>
      {t('review.empty.intro')}
      {reviewSafetyNote($autoCleanOn)}
    </p>
    {#if snapshot?.error}<p class="mono">{snapshot.error}</p>{/if}
    <div><ScanNowButton /></div>
  </section>
{:else if report.candidates.length === 0}
  {@render ruler(true)}
  <section class="panel empty-state" style="margin-top: 16px" data-state="empty" data-aioson-id="review-empty">
    <h2 class="voice-human">{t(report.unread.length ? 'review.incomplete' : 'review.clean.heading')}</h2>
    <p>
      {report.unread.length ? t('review.incomplete_empty') : t('review.clean.no_junk', { roots: report.roots.map(displayPath).join(', ') || t('review.clean.no_root') })}
      {#if $diskStatus}{t('review.clean.free', { size: formatBytes($diskStatus.freeBytes) })}{/if}
    </p>
    {@render unreadBanner()}
    <div style="display: flex; gap: 8px; flex-wrap: wrap">
      <ScanNowButton label={t('review.clean.scan_again')} />
      <a class="btn ghost" href="/settings">{t('review.clean.open_scope')}</a>
    </div>
  </section>
{:else}
  <div class="review" data-state="ready">
    <div class="review-main">
      {@render ruler(true)}
      <div class="toolbar">
        <div class="seg" role="group" aria-label={t('review.filter.aria')}>
          {#each filterLabels() as [category, label] (category)}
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
            aria-label={t('review.search.aria')}
            inputmode="search"
            autocomplete="off"
            placeholder={t('review.search.placeholder')}
            maxlength="120"
            bind:value={$reviewFilter.query}
          />
        </label>
        <span class="hide-sm-row" style="display: inline-flex; gap: 8px">
          <button class="btn ghost sm" type="button" onclick={() => selectRecommended(visible)}>{t('review.select_recommended')}</button>
          <button class="btn ghost sm" type="button" onclick={clearSelection}>{t('review.clear_selection')}</button>
        </span>
      </div>

      <section class="list" aria-label={t('review.list_aria')} data-aioson-primary data-aioson-id="review-list" data-aioson-tour="review-list">
        {#if report.unread.length > 0 || sourceLabel || $pendingSnapshot || isScanning || ai?.status === 'pending' || ai?.status === 'unavailable' || (ai?.notSentCount ?? 0) > 0}
          <div class="list-banners">
            {#if $pendingSnapshot}
              <div class="banner ok" data-aioson-id="new-list-ready">
                <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
                <div class="b-body">
                  <b>{t('review.new_list.title')}</b>
                  <p>{t('review.new_list.text')}</p>
                </div>
                <button class="btn zinco sm" type="button" disabled={$isConfirmOpen} onclick={acceptPendingList}>{t('review.new_list.open')}</button>
              </div>
            {:else if isScanning}
              <div class="banner" data-state="loading" aria-busy="true" data-aioson-id="scan-in-background">
                <div class="b-body">
                  <b>{t('review.rescan.title', { pct: snapshot?.progress?.percent ?? 0 })}</b>
                  <p>{t('review.rescan.text')}</p>
                </div>
              </div>
            {/if}
            {#if ai?.status === 'unavailable'}
              <div class="banner err" role="alert" data-state="error" data-aioson-id="ai-unavailable">
                <svg class="i lg" aria-hidden="true"><use href="#i-alert" /></svg>
                <div class="b-body">
                  <b>{t('review.ai_unavailable.title')}</b>
                  <p>{ai.reason ?? ''} {t('review.ai_unavailable.text')}</p>
                </div>
                <div class="b-actions">
                  <button class="btn sm" type="button" disabled={isRetryingAi} aria-busy={isRetryingAi} data-aioson-id="action-retry-ai" onclick={retryAi}
                    >{t('review.ai_unavailable.retry')}</button
                  >
                </div>
              </div>
            {:else if ai?.status === 'pending'}
              <div class="banner" aria-busy="true" data-state="loading" data-aioson-id="ai-pending">
                <svg class="i lg" aria-hidden="true"><use href="#i-note" /></svg>
                <div class="b-body">
                  <b>{t('review.ai_pending.title')}</b>
                  <p>{t('review.ai_pending.text', { provider: aiProvider })}</p>
                </div>
              </div>
            {/if}
            {#if ai && ai.status === 'done' && ai.notSentCount > 0}
              <div class="banner" data-aioson-id="ai-not-sent">
                <svg class="i lg" aria-hidden="true"><use href="#i-info" /></svg>
                <div class="b-body">
                  <b>{t('review.ai_not_sent.title', { count: ai.notSentCount })}</b>
                  <p>{t('review.ai_not_sent.text')}</p>
                </div>
              </div>
            {/if}
            {@render unreadBanner()}
            {#if sourceLabel}
              <div class="banner" data-aioson-id="source-filter">
                <div class="b-body"><b>{t('review.source_filter.title', { source: sourceLabel })}</b></div>
                <button class="btn sm" type="button" onclick={() => setCategory('all')}>{t('review.source_filter.all')}</button>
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
            <h2 style="font-size: 20px">{t('review.no_match.heading')}</h2>
            <button class="btn ghost" type="button" onclick={() => reviewFilter.set({ category: 'all', query: '', source: null })}
              >{t('review.no_match.clear')}</button
            >
          </div>
        {/if}
      </section>
      <div class="only-sm">
        <button class="btn ghost sm" type="button" onclick={() => selectRecommended(visible)}>{t('review.select_recommended')}</button>
        <button class="btn ghost sm" type="button" onclick={clearSelection}>{t('review.clear_selection')}</button>
      </div>

      {#if report.dockerDisk && !$reviewFilter.source && $reviewFilter.category === 'all'}
        <div class="docker-strip" data-aioson-id="review-docker-strip">
          <svg class="i lg" aria-hidden="true"><use href="#i-box" /></svg>
          <div style="flex: 1; min-width: 200px">
            <b>docker_data.vhdx · {formatBytes(report.dockerDisk.sizeBytes)}</b>
            <div class="soft" style="font-size: 13px">{t('review.docker_strip.text')}</div>
          </div>
          <a class="btn zinco sm" href="/docker">{t('review.docker_strip.open')}</a>
        </div>
      {/if}

      <div class="gate" data-aioson-id="confirm-gate" data-aioson-tour="gate">
        <div class="totals">
          <span class="eyebrow">{t('review.gate.selected')}</span>
          <b data-aioson-id="selection-total">{t('common.items', { count: totals.count })} · {formatBytes(totals.bytes)}</b>
          <span class="split" data-aioson-id="selection-split"
            >{t('review.gate.split', {
              delete_count: totals.deleteCount,
              delete_size: formatBytes(totals.deleteBytes),
              quarantine_count: totals.quarantineCount,
              quarantine_size: formatBytes(totals.quarantineBytes),
            })}</span
          >
          {#if totals.quarantineCount}<span class="split">{t('comparison.held')}</span>{/if}
        </div>
        <span class="intent voice-human">{t('review.gate.intent')}</span>
        <button
          class="btn gate"
          type="button"
          disabled={confirmBlocker !== null || isPreparing}
          aria-busy={isPreparing}
          title={confirmBlocker ?? undefined}
          bind:this={reviewButton}
          data-aioson-id="action-review-confirm"
          onclick={openConfirm}>{t('review.gate.confirm')}</button
        >
        {#if confirmBlocker && totals.count > 0}<span class="mono muted scan-reason">{confirmBlocker}</span>{/if}
      </div>
    </div>
    {#if !chatOpen}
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
    {/if}
  </div>
{/if}

</MonitorChat>
{#if proposal}
  <ConfirmModal
    title={t('review.modal.title', { items: t('common.items', { count: proposal.items.length }), size: formatBytes(proposal.totalBytes) })}
    consequence={t('review.modal.consequence')}
    confirmLabel={t('review.modal.confirm', { size: formatBytes(proposal.totalBytes) })}
    intent={t('review.modal.intent')}
    returnFocus={reviewButton}
    isBusy={isConfirming}
    onConfirm={runConfirmed}
    onCancel={closeConfirm}
  >
    <BatchSummary {proposal} />
  </ConfirmModal>
{/if}

<style>
  .gate > button.gate { position: static; }
  @media (max-width: 860px) {
    .scan-meta.review-meta { display: flex; min-width: 0; }
    .review-meta > span:not(.ai-result) { display: none; }
  }
</style>
