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
  import { batchCounts, leftCount, plural } from '$lib/batch';
  import { bytesToGb, formatBytes, formatClock, formatDateTime, formatReadingAgo, formatThreshold } from '$lib/format';
  import { autoCleanOn, autoCleanWaiting, uncertainWaiting } from '$lib/auto-clean';
  import { dockerStatus, refreshDockerStatus } from '$lib/docker';
  import { pressureView } from '$lib/pressure';
  import { quarantineSummary } from '$lib/quarantine';
  import { EMPTY_FILTER, aiSummaryText, isSelectable, selectionTotals, topSources, visibleCandidates, type SourceRow } from '$lib/review';

  const today = new Date().toLocaleDateString('pt-BR');
  const status = $derived($diskStatus);
  const stateNote = $derived.by(() => {
    if (!status) return '';
    if (status.state === 'critical') return `Abaixo de ${formatThreshold(status.criticalGb)} GB: a notificação do Windows sai uma vez por cruzamento.`;
    if (status.state === 'warning') return `Abaixo de ${formatThreshold(status.warningGb)} GB: a análise roda sozinha ao cruzar o aviso.`;
    return 'Acima do aviso: nada roda sozinho agora.';
  });
  /** Quem pediu a varredura da lista (RULE-08: o monitor pede ao cruzar os limites). */
  const SCAN_ORIGIN = { manual: 'pedida por você', warning: 'ao cruzar o aviso', critical: 'ao entrar no crítico' } as const;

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
    <h1>Espaço do C:</h1>
    <p class="page-ctx">drive C: · {today}</p>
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
        <span class="eyebrow zinco">o que precisa de você</span>
        {#if $autoCleanOn}
          <div class="attn-num" style="margin-top: 12px" data-aioson-id="attention-uncertain">
            <span class="zinco">{formatBytes(uncertain.bytes)}</span> incertos esperando revisão
          </div>
          <p class="soft" style="margin: 8px 0 0">
            O regenerável já sai sozinho. Os incertos e os protegidos continuam com você. {plural(uncertain.count, 'item incerto', 'itens incertos')},
            {totals.count} marcados de {selectableCount} candidatos.
          </p>
        {:else}
          <div class="attn-num" style="margin-top: 12px">Lista pronta: <span class="zinco">{formatBytes(totals.bytes)}</span></div>
          <p class="soft" style="margin: 8px 0 0">
            {totals.count} itens marcados de {selectableCount} candidatos, mais {visible.length - selectableCount} protegidos que nunca
            saem. Projetos ativos não vêm marcados.
          </p>
        {/if}
        <dl class="kv">
          <dt>varredura</dt>
          <dd data-aioson-id="scan-origin">hoje, {formatClock(report.startedAtMs)} · {SCAN_ORIGIN[report.trigger]}</dd>
          <dt>revisão por IA</dt>
          <dd data-aioson-id="dashboard-ai">{aiSummaryText(report.ai)}</dd>
          <dt>depois</dt>
          <dd>C: com {formatBytes(status.freeBytes + totals.bytes)} livres</dd>
        </dl>
        <a class="btn solid-zinco" href="/review" data-aioson-id="open-review"
          >Revisar a lista<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></a
        >
      </section>
    {:else}
      <section class="panel span-7" data-aioson-id="widget-attention" data-state="empty">
        {#if status.state === 'healthy'}
          <span class="eyebrow">o que precisa de você</span>
          <div class="attn-num" style="margin-top: 12px">Nada pede ação.</div>
          <p class="soft">O C: está acima do aviso. A próxima análise automática roda quando cruzar {formatThreshold(status.warningGb)} GB.</p>
        {:else}
          <span class="eyebrow zinco">o que precisa de você</span>
          <div class="attn-num" style="margin-top: 12px">Nenhuma análise ainda.</div>
          <p class="soft">Rode uma análise para ver o que pode sair do C:, com a regra e o tamanho de cada item.</p>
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
      <span class="eyebrow">{dockerDisk && !dockerDisk.isOnC ? 'docker' : 'maior ocupante'}</span>
      {#if dockerDisk}
        <div class="mini-stat" style="margin-top: 12px">
          <b>{formatBytes(dockerDisk.sizeBytes)}</b><span class="mono muted">docker_data.vhdx {dockerDisk.isOnC ? 'no C:' : 'fora do C:'}</span>
        </div>
        <p class="soft" style="margin: 8px 0 0">
          {dockerReclaimable !== null ? `Cerca de ${formatBytes(dockerReclaimable)} podem ser recuperados dentro do disco virtual.` : 'O disco virtual do Docker não encolhe sozinho.'}
          Limpar e compactar devolve esse espaço ao C:; mover para o D: resolve a causa.
        </p>
        <dl class="kv">
          {#if dockerUsage}
            <dt>em uso</dt>
            <dd>
              imagens {formatBytes(dockerUsage.images.sizeBytes)} · cache de build {formatBytes(dockerUsage.buildCache.sizeBytes)} · volumes {formatBytes(
                dockerUsage.volumes.sizeBytes,
              )}
            </dd>
            <dt>recuperável</dt>
            <dd>
              imagens {formatBytes(dockerUsage.images.reclaimableBytes)} · cache de build {formatBytes(dockerUsage.buildCache.reclaimableBytes)} · containers
              {formatBytes(dockerUsage.containers.reclaimableBytes)}
            </dd>
          {/if}
          <dt>local</dt><dd class="mono">{dockerDisk.path}</dd>
        </dl>
      {:else}
        <div class="mini-stat" style="margin-top: 12px"><b>Sem leitura do Docker</b></div>
        <p class="soft" style="margin: 8px 0 0">
          A análise mede o disco virtual do Docker e quanto dá para recuperar dentro dele.
        </p>
      {/if}
      <span class="btn zinco sm" style="margin-top: 16px">Abrir a tela do Docker<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
    </a>

    {#if report && sources.length > 0}
      <section class="panel span-8" data-aioson-id="widget-sources" data-aioson-tour="sources" data-state="ready">
        <div class="panel-head"><h2>Maiores fontes no C:</h2><span class="mono muted">varredura de hoje, {formatClock(report.startedAtMs)}</span></div>
        <ul class="src-list" aria-label="Tamanho por fonte, em GB">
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
        <p class="chart-summary">Clique numa linha para ver os itens daquela fonte.</p>
      </section>
    {:else}
      <section class="panel span-8" data-aioson-id="widget-sources" data-aioson-tour="sources" data-state="empty">
        <div class="panel-head"><h2>Maiores fontes no C:</h2><span class="mono muted">sem varredura</span></div>
        <div class="empty-state compact-empty">
          <p>
            A análise mede o target do Cargo, node_modules, caches das ferramentas e sessões antigas das CLIs de IA, e mostra
            aqui as maiores fontes.
          </p>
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
        <span class="eyebrow">quarentena no D:</span>
        <div class="mini-stat" style="margin-top: 12px">
          <b>{plural(quarantined.count, 'item', 'itens')}</b><span class="mono muted">{formatBytes(quarantined.bytes)}</span>
        </div>
        <p class="soft" style="margin: 4px 0 8px">{quarantined.nextText}</p>
        <span class="btn ghost sm">Ver a quarentena<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
      </a>
      <a
        class="panel link widget-link"
        href="/history"
        data-aioson-id="widget-last-cleanup"
        data-state={lastBatch ? 'ready' : 'empty'}
      >
        <span class="eyebrow">última limpeza</span>
        {#if lastBatch && lastCounts}
          <div class="mini-stat" style="margin-top: 12px">
            <b>{formatBytes(lastBatch.freedBytes)}</b><span class="mono muted"
              >{formatDateTime(lastBatch.finishedAtMs ?? lastBatch.confirmedAtMs)}</span
            >
          </div>
          <p class="soft" style="margin: 4px 0 8px">
            {plural(lastCounts.total, 'item', 'itens')} · {plural(leftCount(lastCounts), 'pulado', 'pulados')}
          </p>
        {:else}
          <div class="mini-stat" style="margin-top: 12px"><b>—</b><span class="mono muted">nenhuma</span></div>
          <p class="soft" style="margin: 4px 0 8px">Nenhuma limpeza ainda.</p>
        {/if}
        <span class="btn ghost sm">Ver o histórico<svg class="i" aria-hidden="true"><use href="#i-arrow" /></svg></span>
      </a>
    </div>
  </div>
{:else if $diskError}
  <section class="panel empty-state" data-state="error" data-aioson-id="disk-error">
    <h2 class="voice-human">Não deu para ler o C:.</h2>
    <p>{$diskError}</p>
    <p class="mono muted">O app tenta de novo na próxima leitura.</p>
  </section>
{:else}
  <section class="panel empty-state" data-state="loading" aria-busy="true">
    <span class="skel" style="width: 220px"></span>
    <span class="skel" style="width: 140px"></span>
  </section>
{/if}
