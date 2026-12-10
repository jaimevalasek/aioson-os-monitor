<script lang="ts">
  // Relatório da ausência (AC-PG-39): período, resumo (episódios, ações, memória devolvida, C:
  // liberado, travamentos), linha do tempo com hora, degrau, alvo, motivo e resultado, avisos às
  // sessões, pendências e "Antes da última parada" (AC-PG-49). Sem ações: "Nada aconteceu enquanto
  // você estava fora.".
  import { onMount } from 'svelte';
  import LastStopPanel from '$lib/components/LastStopPanel.svelte';
  import { now } from '$lib/app-state';
  import { formatClock } from '$lib/format';
  import { cliLabel, formatGb, noticeStateText } from '$lib/pressure';
  import { t } from '$lib/i18n.svelte';
  import { awayModalOpen, getAwayReport, pendingItems, periodText, timeline, type AwayReport } from '$lib/away';

  let report = $state<AwayReport | null>(null);
  let error = $state<string | null>(null);
  let isLoading = $state(true);

  async function load() {
    isLoading = true;
    error = null;
    try {
      report = await getAwayReport();
    } catch (reason) {
      error = String(reason);
    } finally {
      isLoading = false;
    }
  }

  onMount(load);

  const entries = $derived(report ? timeline(report) : []);
  const pending = $derived(report ? pendingItems(report) : []);
  const pageState = $derived(error ? 'error' : isLoading ? 'loading' : !report?.session ? 'none' : entries.length === 0 ? 'empty' : 'ready');
</script>

<div class="page-head">
  <div>
    <h1>{t('health_report.title')}</h1>
    <p class="page-ctx" data-aioson-id="report-period">{report ? periodText(report, $now) : t('health_report.away_mode')}</p>
  </div>
  <a class="btn sm ghost" href="/health">{t('health_report.back')}</a>
</div>

{#if pageState === 'loading'}
  <div class="home-grid" data-state="loading" aria-busy="true">
    <section class="panel span-12" data-state="loading">
      <p class="soft">{t('health_report.loading')}</p>
      <div class="skel-rows"><div class="skel w80"></div><div class="skel w60"></div></div>
    </section>
  </div>
{:else if pageState === 'error'}
  <div class="home-grid" data-state="error">
    <div class="span-12 banner err" role="alert">
      <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
      <div class="b-body"><b>{t('health_report.error')}</b><p>{error}</p></div>
      <div class="b-actions"><button class="btn sm" type="button" onclick={load}>{t('health_report.retry')}</button></div>
    </div>
  </div>
{:else if pageState === 'none'}
  <div class="home-grid" data-state="empty">
    <section class="panel span-12 empty-state" data-state="empty" data-aioson-id="report-none">
      <h2 class="voice-human">{t('health_report.none.title')}</h2>
      <p>{t('health_report.none.body')}</p>
      <button class="btn gate" type="button" onclick={() => awayModalOpen.set(true)}
        ><svg class="i" aria-hidden="true"><use href="#i-moon" /></svg>{t('health_report.none.leaving')}</button
      >
    </section>
  </div>
{:else if report}
  <div class="home-grid" data-state={pageState}>
    {#if pageState === 'empty'}
      <section class="panel span-12 empty-state" data-state="empty" data-aioson-id="report-empty">
        <h2 class="voice-human">{t('health_report.empty.title')}</h2>
        <p>{t('health_report.empty.body')}</p>
        <a class="btn" href="/health">{t('health_report.back')}</a>
      </section>
    {:else}
      <section class="panel span-12" data-aioson-id="report-summary">
        <div class="rep-sum">
          <div><b>{report.session?.episodes ?? 0}</b><span>{t('health_report.sum.episodes')}</span></div>
          <div><b>{report.rows.length}</b><span>{t('health_report.sum.actions')}</span></div>
          <div><b>{formatGb(report.memoryFreedBytes)}</b><span>{t('health_report.sum.memory_freed')}</span></div>
          <div><b>{formatGb(report.diskFreedBytes)}</b><span>{t('health_report.sum.disk_freed')}</span></div>
          <div><b class={report.crashes === 0 ? 'ok-ink' : 'crit-ink'}>{report.crashes}</b><span>{t('health_report.sum.crashes')}</span></div>
        </div>
      </section>
      <section class="panel {pending.length > 0 ? 'span-8' : 'span-12'}" data-aioson-id="report-timeline">
        <div class="panel-head">
          <h2>{t('health_report.timeline.title')}</h2>
          <span class="mono muted">{t('health_report.timeline.events', { count: entries.length })}</span>
        </div>
        <table class="tbl tl">
          <thead>
            <tr>
              <th>{t('health_report.col.time')}</th>
              <th>{t('health_report.col.step')}</th>
              <th>{t('health_report.col.action')}</th>
              <th>{t('health_report.col.why')}</th>
              <th>{t('health_report.col.result')}</th>
            </tr>
          </thead>
          <tbody>
            {#each entries as entry, index (index)}
              <tr data-problem={entry.isProblem}>
                <td class="time">{formatClock(entry.atMs)}</td>
                <td class="sub">{entry.step ? t('health_report.step', { step: entry.step }) : '—'}</td>
                <td><div class="ev">{entry.action}</div><div class="sub">{entry.target}</div></td>
                <td class="sub">{entry.why}</td>
                <td class="sub">{entry.result}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#each report.notices as notice (notice.id)}
          <div style="margin-top: var(--s-4)" data-aioson-id="report-notice">
            <span class="eyebrow">{t('health_report.notice.eyebrow', { clock: formatClock(notice.createdAtMs) })}</span>
            <div class="session-note">
              <span class="sn-meta">{t('ladder.session_note', { cli: cliLabel(notice.cli), state: noticeStateText(notice) })}</span>{notice.text}
            </div>
          </div>
        {/each}
      </section>
    {/if}
    {#if pending.length > 0}
      <section class="panel {pageState === 'empty' ? 'span-12' : 'span-4'}" data-aioson-id="report-pending">
        <span class="eyebrow zinco">{t('health_report.pending')}</span>
        <div class="pend">
          {#each pending as item (item.title)}
            <div class="banner warn">
              <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
              <div class="b-body"><b>{item.title}</b><p>{item.body}</p></div>
            </div>
            {#if item.href && item.linkLabel}<a class="btn sm" href={item.href}>{item.linkLabel}</a>{/if}
          {/each}
        </div>
      </section>
    {/if}
    {#if report.lastStop}
      <LastStopPanel stop={report.lastStop} />
    {/if}
  </div>
{/if}
