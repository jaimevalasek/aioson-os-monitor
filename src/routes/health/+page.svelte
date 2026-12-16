<script lang="ts">
  // Saúde: régua de memória e CPU com o gravador de voo, escada de alívio e as árvores do Play
  // (AC-PG-32). Estados: carregando, sem Play, erro de processos, erro de memória e CPU, normal,
  // crítico e emergência (AC-PG-33), sempre com texto além da cor. A escada e as árvores têm ações:
  // "Desfazer", "Frear de novo", "Frear", "Soltar freio", "Retomar" e "Nunca tocar" agem na hora
  // (AC-PG-12, AC-PG-52); "Pausar", "Encerrar" e tirar do "nunca tocar" confirmam no modal antes, e
  // "Cancelar" não faz nada (RULE-15, AC-PG-13, AC-PG-14, AC-PG-16). Na emergência, o degrau 4 tem
  // "Cancelar" e "Encerrar agora" (AC-PG-21, AC-PG-22) e "Desfazer" do teto de CPU (AC-PG-25); depois
  // do encerramento, "Pressão aliviada." com a memória antes e depois e o aviso à sessão (AC-PG-24).
  // O painel do modo ausente liga ("Estou saindo…") e desliga o modo (AC-PG-35, AC-PG-37), e
  // "Antes da última parada" aparece depois de uma parada inesperada (AC-PG-49). Sob a escada, a
  // IA conselheira: "só regras" com o motivo, ou as ações "sugeridas pela IA"; a proposta abre o
  // mesmo modal do degrau, e o guia mostra o passo a passo sem aplicar nada (AC-PG-41 a AC-PG-43).
  import MonitorChat from '$lib/components/MonitorChat.svelte';
  import AwayPanel from '$lib/components/AwayPanel.svelte';
  import ConfirmModal from '$lib/components/ConfirmModal.svelte';
  import LastStopPanel from '$lib/components/LastStopPanel.svelte';
  import RecoveryEpisode from '$lib/components/RecoveryEpisode.svelte';
  import PressureRuler from '$lib/components/PressureRuler.svelte';
  import ReliefLadder from '$lib/components/ReliefLadder.svelte';
  import ReliefModal from '$lib/components/ReliefModal.svelte';
  import WorkTreeTable from '$lib/components/WorkTreeTable.svelte';
  import { now } from '$lib/app-state';
  import { formatClock } from '$lib/format';
  import {
    brakeTree,
    cancelEmergency,
    cliLabel,
    formatGb,
    formatPct,
    killEmergencyNow,
    killTrees,
    noticeFor,
    noticeStateText,
    targetName,
    uncapTree,
    pauseTree,
    pressureHistory,
    pressureView,
    refreshPressure,
    releaseTree,
    resumeTree,
    type AdviceGuide,
    type AdviceItem,
    type PressureView,
    type TreeAction,
    type WorkTree,
  } from '$lib/pressure';
  import { adviceKillCandidates, advicePauseRequest, advisorLine, guideModalText, type GuideModalText } from '$lib/pressure-advisor';
  import {
    killStaleModalText,
    killTreeModalText,
    ladderSteps,
    pauseModalText,
    pauseRequestFor,
    treeName,
    type ModalText,
    type PauseRequest,
    type StepAction,
  } from '$lib/pressure-ladder';
  import { addNeverTouchTree, removeNeverTouch } from '$lib/pressure-settings';
  import { t } from '$lib/i18n.svelte';
  import { awayModalOpen, lastStop, switchOffAway } from '$lib/away';
  import { showToast } from '$lib/toasts';

  const view = $derived($pressureView);
  const steps = $derived(view ? ladderSteps(view, $now) : []);
  let isRetrying = $state(false);
  let busyId = $state<string | null>(null);
  let unprotecting = $state<WorkTree | null>(null);
  /** O modal de "Pausar" aberto, com o alvo. */
  let pausing = $state<PauseRequest | null>(null);
  /** O modal de "Encerrar" aberto: as árvores, o texto e se veio do degrau 3. */
  let killing = $state<{ ids: string[]; text: ModalText; fromLadder: boolean } | null>(null);
  const pauseText = $derived(pausing && view ? pauseModalText(pausing, view) : null);
  /** O guia da IA aberto ("Ver como aplicar"). */
  let guiding = $state<GuideModalText | null>(null);
  const advisor = $derived(view ? { line: advisorLine(view), items: view.advisor.items, guides: view.advisor.guides } : null);

  /** A proposta da IA abre o mesmo modal do degrau: nada roda antes da confirmação. */
  function onAdvice(item: AdviceItem) {
    if (!view) return;
    if (item.action === 'pause') {
      const request = advicePauseRequest(item, view);
      if (request) pausing = request;
      else showToast(t('health.toast.not_running', { label: item.tree.label }), { tone: 'alert' });
      return;
    }
    const candidates = adviceKillCandidates(item, view);
    if (candidates) killing = { ids: candidates.map((c) => c.tree.id), text: killStaleModalText(candidates), fromLadder: true };
    else showToast(t('health.toast.no_longer_stale', { label: item.tree.label }), { tone: 'alert' });
  }

  function onGuide(guide: AdviceGuide) {
    guiding = guideModalText(guide);
  }

  /** "Pressão aliviada.": houve encerramento de emergência e a memória saiu da emergência. */
  function relief(view: PressureView): { body: string; notice: string } | null {
    const kill = view.emergency.lastKill;
    if (!kill || view.memoryState === 'emergency' || view.emergency.countdown) return null;
    const before = kill.memoryBeforePct;
    const after = kill.memoryAfterPct ?? view.sample?.memoryPct ?? null;
    const memory =
      before !== null && after !== null
        ? t('health.relieved.memory', { before: formatPct(before), after: formatPct(after) })
        : t('health.relieved.passed');
    const name = t('health.relieved.killed', { name: targetName(kill.target), project: kill.target.tree.project, clock: formatClock(kill.atMs) });
    const notice = noticeFor(view, kill.target.tree.id);
    const noticeText = notice
      ? t('health.relieved.notice', { cli: cliLabel(notice.cli), state: noticeStateText(notice) })
      : t('health.relieved.no_session');
    return { body: `${memory} ${name}`, notice: noticeText };
  }
  const relieved = $derived(view ? relief(view) : null);

  /** Manda a ação e mostra o resultado; o estado novo chega pelo evento de pressão. */
  async function run(treeId: string, action: () => Promise<unknown>, done: string) {
    busyId = treeId;
    try {
      await action();
      showToast(done);
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      busyId = null;
    }
  }

  function onStep(action: StepAction) {
    switch (action.kind) {
      case 'cancel-emergency':
        return run('emergency', () => cancelEmergency(), t('health.toast.emergency_cancelled'));
      case 'kill-now':
        return run('emergency', () => killEmergencyNow(), t('health.toast.killed_now'));
      case 'uncap':
        return run(action.treeId, () => uncapTree(action.treeId), t('health.toast.uncapped'));
      case 'ask-pause':
        pausing = action.proposal;
        return;
      case 'ask-kill-stale':
        killing = { ids: action.candidates.map((c) => c.tree.id), text: killStaleModalText(action.candidates), fromLadder: true };
        return;
      case 'resume': {
        const paused = view?.ladder.pause.paused;
        const name = paused ? treeName(paused.tree) : t('health.toast.the_job');
        return run(action.treeId, () => resumeTree(action.treeId), t('health.toast.resumed', { name }));
      }
    }
    const tree = view?.ladder.brake.tree;
    const name = tree ? treeName(tree) : t('health.toast.the_tree');
    if (action.kind === 'release') run(action.treeId, () => releaseTree(action.treeId), t('health.toast.released', { name }));
    else run(action.treeId, () => brakeTree(action.treeId), t('health.toast.braked', { name }));
  }

  function onTree(action: TreeAction, tree: WorkTree) {
    const name = `${tree.label} · ${tree.project}`;
    switch (action) {
      case 'brake':
        return run(tree.id, () => brakeTree(tree.id), t('health.toast.braked', { name }));
      case 'release':
        return run(tree.id, () => releaseTree(tree.id), t('health.toast.released', { name }));
      case 'pause':
        if (view) pausing = pauseRequestFor(tree, view);
        return;
      case 'resume':
        return run(tree.id, () => resumeTree(tree.id), t('health.toast.resumed', { name }));
      case 'kill':
        killing = { ids: [tree.id], text: killTreeModalText(tree), fromLadder: false };
        return;
      case 'never-touch':
        return run(tree.id, async () => {
          await addNeverTouchTree(tree.id);
          await refreshPressure();
        }, t('health.toast.never_touch_added', { label: tree.label }));
      case 'remove-never-touch':
        unprotecting = tree;
    }
  }

  async function confirmUnprotect() {
    const tree = unprotecting;
    if (!tree?.neverTouch) return;
    const label = tree.neverTouch;
    await run(tree.id, async () => {
      await removeNeverTouch(label);
      await refreshPressure();
    }, t('health.toast.never_touch_removed', { label: tree.label }));
    unprotecting = null;
  }

  /** "Pausar" no modal: só aqui a árvore é suspensa. */
  async function confirmPause() {
    const request = pausing;
    if (!request) return;
    await run(request.tree.id, () => pauseTree(request.tree.id), t('health.toast.paused', { name: treeName(request.tree) }));
    pausing = null;
  }

  /** "Encerrar" no modal: mostra a memória devolvida e o que ficou com o motivo. */
  async function confirmKill() {
    const request = killing;
    if (!request) return;
    busyId = request.ids[0];
    try {
      const report = await killTrees(request.ids, request.fromLadder);
      const count = t('ladder.killed_count', { count: report.killed.length });
      showToast(t('health.toast.killed', { count, gb: formatGb(report.freedBytes) }));
      for (const refused of report.refused) showToast(t('health.toast.kept', { label: refused.tree.label, reason: refused.reason }), { tone: 'alert' });
    } catch (reason) {
      showToast(String(reason), { tone: 'alert' });
    } finally {
      busyId = null;
      killing = null;
    }
  }

  /** "Desligar" no painel do modo ausente (AC-PG-37). */
  async function turnOffAway() {
    busyId = 'away';
    await switchOffAway();
    busyId = null;
  }

  async function retry() {
    isRetrying = true;
    try {
      await refreshPressure();
    } finally {
      // A leitura nova chega pelo evento em até 2 s.
      setTimeout(() => (isRetrying = false), 2000);
    }
  }
</script>

<div class="page-head">
  <div>
    <h1>{t('health.title')}</h1>
    <p class="page-ctx">{t('health.context')}</p>
  </div>
  <div style="display: flex; gap: var(--s-2); flex-wrap: wrap">
    <a class="btn ghost sm" href="/health/report" data-aioson-id="link-away-report">{t('health.link.away_report')}</a>
    <a class="btn ghost sm" href="/settings/pressure" data-aioson-id="link-pressure-settings">
      <svg class="i" aria-hidden="true"><use href="#i-sliders" /></svg>{t('health.link.pressure_settings')}
    </a>
  </div>
</div>

<MonitorChat scope="health">
{#if !view}
  <div class="home-grid" data-state="loading" aria-busy="true">
    <section class="panel span-12" data-state="loading">
      <span class="eyebrow zinco">{t('health.loading.eyebrow')}</span>
      <p class="soft">{t('health.loading.text')}</p>
      <div class="skel-rows"><div class="skel w80"></div><div class="skel w60"></div><div class="skel w40"></div></div>
    </section>
  </div>
{:else}
  <div
    class="home-grid"
    data-state={view.sampleError || view.processesError ? 'error' : relieved ? 'success' : view.trees.length === 0 ? 'empty' : 'ready'}
  >
    {#if relieved}
      <div class="span-12 banner ok" data-state="success" role="status" data-aioson-id="pressure-relieved">
        <svg class="i" aria-hidden="true"><use href="#i-check" /></svg>
        <div class="b-body">
          <b>{t('health.relieved.title')}</b>
          <p>{relieved.body}</p>
          <p data-aioson-id="relieved-notice">{relieved.notice}</p>
        </div>
      </div>
    {/if}
    {#if view.sampleError}
      <div class="span-12 banner err" data-state="error" role="alert" data-aioson-id="sample-error">
        <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
        <div class="b-body">
          <b>{t('health.sample_error.title')}</b>
          <p>{t('health.sample_error.body', { clock: formatClock(view.readAtMs), error: view.sampleError })}</p>
        </div>
        <div class="b-actions"><button class="btn sm" type="button" onclick={retry} disabled={isRetrying}>{t('health.retry')}</button></div>
      </div>
    {/if}
    {#if view.processesError}
      <div class="span-12 banner err" data-state="error" role="alert" data-aioson-id="processes-error">
        <svg class="i" aria-hidden="true"><use href="#i-alert" /></svg>
        <div class="b-body">
          <b>{t('health.processes_error.title')}</b>
          <p>{t('health.processes_error.body', { clock: formatClock(view.readAtMs), error: view.processesError })}</p>
        </div>
        <div class="b-actions"><button class="btn sm" type="button" onclick={retry} disabled={isRetrying}>{t('health.retry')}</button></div>
      </div>
    {/if}
    {#if view.sample}
      <PressureRuler {view} history={$pressureHistory} nowMs={$now} />
    {/if}
    {#if view.recovery}
      <RecoveryEpisode recovery={view.recovery} />
    {/if}
    <ReliefLadder
      {steps}
      awayMode={view.awayMode}
      episodeStartedAtMs={view.episodeStartedAtMs}
      onAction={onStep}
      isBusy={busyId !== null}
      {advisor}
      {onAdvice}
      {onGuide}
    />
    {#if !view.processesError}
      <WorkTreeTable trees={view.trees} outside={view.outside} playOpen={view.playOpen} onAction={onTree} {busyId} />
    {/if}
    <AwayPanel
      away={view.away}
      isBusy={busyId === 'away'}
      onOpen={() => awayModalOpen.set(true)}
      onTurnOff={turnOffAway}
    />
    {#if $lastStop}
      <LastStopPanel stop={$lastStop} />
    {/if}
  </div>
{/if}

</MonitorChat>
{#if pausing && pauseText}
  <ReliefModal
    text={pauseText}
    tone="solid-zinco"
    dataId="confirm-pause"
    isBusy={busyId !== null}
    onConfirm={confirmPause}
    onCancel={() => (pausing = null)}
  />
{/if}

{#if killing}
  <ReliefModal
    text={killing.text}
    tone="solid-danger"
    dataId={killing.fromLadder ? 'confirm-kill-stale' : 'confirm-kill'}
    isBusy={busyId !== null}
    onConfirm={confirmKill}
    onCancel={() => (killing = null)}
  />
{/if}

{#if guiding}
  <ConfirmModal
    title={guiding.title}
    consequence={guiding.consequence}
    confirmLabel={t('health.guide.confirm')}
    tone="solid-zinco"
    intent={guiding.gain}
    dataId="advice-guide"
    isCancelHidden
    onConfirm={() => (guiding = null)}
    onCancel={() => (guiding = null)}
  >
    <ol class="guide-steps">
      {#each guiding.steps as step, index (index)}<li>{step}</li>{/each}
    </ol>
  </ConfirmModal>
{/if}

{#if unprotecting}
  <ConfirmModal
    title={t('health.unprotect.title', { label: unprotecting.label })}
    consequence={t('health.unprotect.consequence')}
    confirmLabel={t('health.unprotect.confirm')}
    tone="danger"
    dataId="confirm-never-touch-tree"
    isBusy={busyId !== null}
    onConfirm={confirmUnprotect}
    onCancel={() => (unprotecting = null)}
  />
{/if}
