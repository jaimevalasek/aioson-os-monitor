<script lang="ts">
  // Painel: a Régua do C: como widget dominante e os widgets de decisão (AC-06).
  // Antes da primeira análise, os widgets que dependem dela mostram o estado vazio. Com a limpeza
  // automática ligada, "o que precisa de você" mostra os incertos esperando revisão, e o widget
  // da limpeza automática fica ao lado (AC-PG-55).
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import AutoCleanWidget from '$lib/components/AutoCleanWidget.svelte';
  import DiskRuler from '$lib/components/DiskRuler.svelte';
  import PressureStrip from '$lib/components/PressureStrip.svelte';
  import ScanNowButton from '$lib/components/ScanNowButton.svelte';
  import { diskError, diskStatus, history, ignoredIds, now, quarantine, reviewFilter, scanSnapshot, selectedIds } from '$lib/app-state';
  import { batchCounts, leftCount } from '$lib/batch';
  import { bytesToGb, formatBytes, formatClock, formatDate, formatDateTime, formatReadingAgo, formatThreshold } from '$lib/format';
  import { autoCleanOn, autoCleanWaiting, uncertainWaiting } from '$lib/auto-clean';
  import { dockerStatus, refreshDockerStatus } from '$lib/docker';
  import { t } from '$lib/i18n.svelte';
  import { pressureView } from '$lib/pressure';
  import { quarantineSummary } from '$lib/quarantine';
  import { EMPTY_FILTER, aiSummaryText, isSelectable, selectionTotals, topSources, visibleCandidates, type SourceRow } from '$lib/review';

  const today = $derived(formatDate(Date.now()));
  const status = $derived($diskStatus);
  const stateNote = $derived.by(() => {
    if (!status) return '';
    if (status.state === 'critical') return t('dashboard.state_note.critical', { gb: formatThreshold(status.criticalGb) });
    if (status.state === 'warning') return t('dashboard.state_note.warning', { gb: formatThreshold(status.warningGb) });
    return t('dashboard.state_note.healthy');
  });

  const report = $derived($scanSnapshot?.report ?? null);
  const visible = $derived(report ? visibleCandidates(report.candidates, $ignoredIds) : []);
  const selectableCount = $derived(visible.filter(isSelectable).length);
  const totals = $derived(selectionTotals(visible, $selectedIds));
  const sources = $derived(report ? topSources(report) : []);
  const biggestSource = $derived(sources[0]?.bytes ?? 0);
  const uncertain = $derived(uncertainWaiting(visible));
  const lastBatch = $derived($history[0] ?? null);
  const lastCounts = $derived(lastBatch ? batchCounts(lastBatch) : null);
  const quarantined = $derived(quarantineSummary($quarantine, $now));

  // Widget do Docker: a leitura real (até 1 min de idade) e, até ela chegar, o disco da varredura.
  onMount(() => {
    refreshDockerStatus(false).catch(() => undefined);
  });
  const dockerDisk = $derived.by(() => {
    const disk = $dockerStatus?.disk;
    if (disk) return { path: disk.path, sizeBytes: disk.sizeBytes ?? 0, isOnC: disk.isOnC };
    const scanned = report?.dockerDisk;
    return scanned ? { ...scanned, isOnC: /^c:/i.test(scanned.path) } : null;
  });
  const dockerUsage = $derived($dockerStatus?.usage ?? null);
  const dockerReclaimable = $derived(
    dockerUsage ? dockerUsage.images.reclaimableBytes + dockerUsage.buildCache.reclaimableBytes + dockerUsage.containers.reclaimableBytes : null,
  );

  /** AC-07: uma fonte leva à Revisão filtrada por ela; o disco do Docker, à tela Docker. */
  function openSource(source: SourceRow) {
    if (source.href) {
      goto(source.href);
      return;
    }
    reviewFilter.set({ ...EMPTY_FILTER, source: source.key });
    goto('/review');
  }
</script>

<div class="page-head">
  <div>
    <h1>{t('dashboard.heading')}</h1>
    <p class="page-ctx">{t('dashboard.context', { date: today })}</p>
  </div>
  {#if stateNote}<span class="page-note">{stateNote}</span>{/if}
</div>

{#if status}
  <div class="home-grid" data-state="ready">
    <PressureStrip view={$pressureView} />
    <div class="span-12">
      <DiskRuler
        freeGb={bytesToGb(status.freeBytes)}
        totalGb={bytesToGb(status.totalBytes)}
        warningGb={status.warningGb}
        criticalGb={status.criticalGb}
        state={status.state}
        readingText={formatReadingAgo(status.readAtMs, $now)}
        intervalSecs={status.intervalSecs}
        tourAnchor="ruler"
      />
    </div>

    {#if report}
      <section class="panel span-7" data-aioson-id="widget-attention" data-state="ready">
        <span class="eyebrow zinco">{t('dashboard.attention.eyebrow')}</span>
        {#if $autoCleanOn}
          <div class="attn-num" style="margin-top: 12px" data-aioson-id="attention-uncertain">
            <span class="zinco">{formatBytes(uncertain.bytes)}</span> {t('dashboard.attention.uncertain_waiting')}
          </div>
          <p class="soft" style="margin: 8px 0 0">
            {t('dashboard.attention.auto_clean_note', {
              uncertain: t('dashboard.attention.uncertain_items', { count: uncertain.count }),
              selected: totals.count,
              candidates: selectableCount,
            })}
          </p>
        {:else}
          <div class="attn-num" style="margin-top: 12px">{t('dashboard.attention.list_ready')} <span class="zinco">{formatBytes(totals.bytes)}</span></div>
          <p class="soft" style="margin: 8px 0 0">
            {t('dashboard.attention.manual_note', {
              selected: totals.count,
              candidates: selectableCount,
              protected: visible.length - selectableCount,
            })}
          </p>
        {/if}
        <dl class="kv">
          <dt>{t('dashboard.attention.scan')}</dt>
          <dd data-aioson-id="scan-origin">
            {t('dashboard.attention.scan_when', { time: formatClock(report.startedAtMs), origin: t(`dashboard.scan_origin.${report.trigger}`) })}
          </dd>
          <dt>{t('dashboard.attention.ai')}</dt>
          <dd data-aioson-id="dashboard-ai">{aiSummaryText(report.ai)}</dd>
          <dt>{t('dashboard.attention.after')}</dt>
          <dd>{t('dashboard.attention.after_value', { size: formatBytes(status.freeBytes + totals.bytes) })}</dd>
        </dl>
        <a class="btn solid-zinco" href="/review" data-aioson-id="open-review"
          >{t('dashboard.attention.open_review')}<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></a
        >
      </section>
    {:else}
      <section class="panel span-7" data-aioson-id="widget-attention" data-state="empty">
        {#if status.state === 'healthy'}
          <span class="eyebrow">{t('dashboard.attention.eyebrow')}</span>
          <div class="attn-num" style="margin-top: 12px">{t('dashboard.attention.nothing')}</div>
          <p class="soft">{t('dashboard.attention.nothing_note', { gb: formatThreshold(status.warningGb) })}</p>
        {:else}
          <span class="eyebrow zinco">{t('dashboard.attention.eyebrow')}</span>
          <div class="attn-num" style="margin-top: 12px">{t('dashboard.attention.no_scan')}</div>
          <p class="soft">{t('dashboard.attention.no_scan_note')}</p>
        {/if}
        <div class="widget-action"><ScanNowButton /></div>
      </section>
    {/if}

    <AutoCleanWidget
      batches={$history}
      nowMs={$now}
      isOn={$autoCleanOn}
      warningGb={status.warningGb}
      waiting={$autoCleanWaiting}
    />

    <a class="panel span-12 link widget-link" href="/docker" data-aioson-id="widget-docker" data-state={dockerDisk ? 'ready' : 'empty'}>
      <span class="eyebrow">{dockerDisk && !dockerDisk.isOnC ? 'docker' : t('dashboard.docker.biggest')}</span>
      {#if dockerDisk}
        <div class="mini-stat" style="margin-top: 12px">
          <b>{formatBytes(dockerDisk.sizeBytes)}</b><span class="mono muted"
            >docker_data.vhdx {t(dockerDisk.isOnC ? 'dashboard.docker.on_c' : 'dashboard.docker.off_c')}</span
          >
        </div>
        <p class="soft" style="margin: 8px 0 0">
          {dockerReclaimable !== null
            ? t('dashboard.docker.reclaimable', { size: formatBytes(dockerReclaimable) })
            : t('dashboard.docker.no_shrink')}
          {t('dashboard.docker.fix')}
        </p>
        <dl class="kv">
          {#if dockerUsage}
            <dt>{t('dashboard.docker.in_use')}</dt>
            <dd>
              {t('dashboard.docker.in_use_value', {
                images: formatBytes(dockerUsage.images.sizeBytes),
                cache: formatBytes(dockerUsage.buildCache.sizeBytes),
                volumes: formatBytes(dockerUsage.volumes.sizeBytes),
              })}
            </dd>
            <dt>{t('dashboard.docker.reclaimable_label')}</dt>
            <dd>
              {t('dashboard.docker.reclaimable_value', {
                images: formatBytes(dockerUsage.images.reclaimableBytes),
                cache: formatBytes(dockerUsage.buildCache.reclaimableBytes),
                containers: formatBytes(dockerUsage.containers.reclaimableBytes),
              })}
            </dd>
          {/if}
          <dt>{t('dashboard.docker.location')}</dt><dd class="mono">{dockerDisk.path}</dd>
        </dl>
      {:else}
        <div class="mini-stat" style="margin-top: 12px"><b>{t('dashboard.docker.no_reading')}</b></div>
        <p class="soft" style="margin: 8px 0 0">{t('dashboard.docker.no_reading_note')}</p>
      {/if}
      <span class="btn zinco sm" style="margin-top: 16px">{t('dashboard.docker.open')}<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
    </a>

    {#if report && sources.length > 0}
      <section class="panel span-8" data-aioson-id="widget-sources" data-aioson-tour="sources" data-state="ready">
        <div class="panel-head">
          <h2>{t('dashboard.sources.heading')}</h2><span class="mono muted">{t('dashboard.sources.scan_today', { time: formatClock(report.startedAtMs) })}</span>
        </div>
        <ul class="src-list" aria-label={t('dashboard.sources.aria')}>
          {#each sources as source (source.key)}
            <li>
              <button class="src-row" type="button" data-aioson-id="source-{source.key}" onclick={() => openSource(source)}>
                <span class="lbl"
                  >{source.label}{#if source.isProtected}&nbsp;<svg class="i" aria-hidden="true"><use href="#i-lock" /></svg>{/if}</span
                >
                <span class="bar"
                  ><span class:prot={source.isProtected} style:width="{Math.max(1.2, (source.bytes / biggestSource) * 100).toFixed(2)}%"
                  ></span></span
                >
                <span class="val">{formatBytes(source.bytes)}</span>
              </button>
            </li>
          {/each}
        </ul>
        <p class="chart-summary">{t('dashboard.sources.summary')}</p>
      </section>
    {:else}
      <section class="panel span-8" data-aioson-id="widget-sources" data-aioson-tour="sources" data-state="empty">
        <div class="panel-head"><h2>{t('dashboard.sources.heading')}</h2><span class="mono muted">{t('dashboard.sources.no_scan')}</span></div>
        <div class="empty-state compact-empty">
          <p>{t('dashboard.sources.empty')}</p>
          <ScanNowButton />
        </div>
      </section>
    {/if}

    <div class="span-4 stack">
      <a
        class="panel link widget-link"
        href="/quarantine"
        data-aioson-id="widget-quarantine"
        data-state={quarantined.count > 0 ? 'ready' : 'empty'}
      >
        <span class="eyebrow">{t('dashboard.quarantine.eyebrow')}</span>
        <div class="mini-stat" style="margin-top: 12px">
          <b>{t('common.items', { count: quarantined.count })}</b><span class="mono muted">{formatBytes(quarantined.bytes)}</span>
        </div>
        <p class="soft" style="margin: 4px 0 8px">{quarantined.nextText}</p>
        <span class="btn ghost sm">{t('dashboard.quarantine.open')}<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
      </a>
      <a
        class="panel link widget-link"
        href="/history"
        data-aioson-id="widget-last-cleanup"
        data-state={lastBatch ? 'ready' : 'empty'}
      >
        <span class="eyebrow">{t('dashboard.last_cleanup.eyebrow')}</span>
        {#if lastBatch && lastCounts}
          <div class="mini-stat" style="margin-top: 12px">
            <b>{formatBytes(lastBatch.freedBytes)}</b><span class="mono muted"
              >{formatDateTime(lastBatch.finishedAtMs ?? lastBatch.confirmedAtMs)}</span
            >
          </div>
          <p class="soft" style="margin: 4px 0 8px">
            {t('common.items', { count: lastCounts.total })} · {t('dashboard.last_cleanup.skipped', { count: leftCount(lastCounts) })}
          </p>
        {:else}
          <div class="mini-stat" style="margin-top: 12px"><b>—</b><span class="mono muted">{t('dashboard.last_cleanup.none')}</span></div>
          <p class="soft" style="margin: 4px 0 8px">{t('dashboard.last_cleanup.empty')}</p>
        {/if}
        <span class="btn ghost sm">{t('dashboard.last_cleanup.open')}<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
      </a>
    </div>
  </div>
{:else if $diskError}
  <section class="panel empty-state" data-state="error" data-aioson-id="disk-error">
    <h2 class="voice-human">{t('dashboard.disk_error.heading')}</h2>
    <p>{$diskError}</p>
    <p class="mono muted">{t('dashboard.disk_error.retry')}</p>
  </section>
{:else}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
    <span class="skel" style="width: 140px"></span>
  </section>
{/if}
