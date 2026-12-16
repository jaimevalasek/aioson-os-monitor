<script lang="ts">
  import { formatBytes, formatClockSeconds } from '$lib/format';
  import { formatGb, formatPct, recoveryResult, type RecoveryPoint, type RecoveryView } from '$lib/pressure';
  import { setExtraRelief } from '$lib/pressure-settings';
  import { t } from '$lib/i18n.svelte';
  import ConfirmModal from './ConfirmModal.svelte';

  let { recovery }: { recovery: RecoveryView } = $props();
  const episode = $derived(recovery.episode);
  const curve = $derived(recovery.physical ?? []);
  const end = $derived(curve.at(-1)?.[0] ?? 0);
  const x = (time: number) => 480 - (end - time) / 250;
  const y = (pct: number) => 100 - pct;
  const path = $derived(curve.map(([at, pct], i) =>
    (i && at - curve[i - 1][0] < 4000 ? 'L' : 'M') + x(at) + ' ' + y(pct)).join(' '));
  let requested = $state<boolean | null>(null);
  let busy = $state(false);
  let error = $state('');
  async function confirmChange() {
    if (busy || requested === null) return;
    busy = true;
    error = '';
    try {
      await setExtraRelief(requested);
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
      requested = null;
    }
  }

  function change(delta: number) {
    return (delta > 0 ? '+' : delta < 0 ? '−' : '') + formatBytes(Math.abs(delta));
  }
</script>

{#snippet reading(label: string, point: RecoveryPoint | null, base: RecoveryPoint, pending: boolean)}
  <div class="reading">
    <strong>{label}</strong>
    {#if point}
      {@const s = point.sample}
      {@const free = s.totalPhysBytes - s.usedPhysBytes}
      <span class="mono">{formatClockSeconds(point.atMs)}</span>
      <span>RAM · {t('recovery.used')} <b class="mono">{formatGb(s.usedPhysBytes)}</b></span>
      <span>{t('recovery.free')} <b class="mono">{formatGb(free)}</b></span>
      <span class="mono">{point === base ? t('recovery.baseline') : change(free - (base.sample.totalPhysBytes - base.sample.usedPhysBytes))}</span>
      <span>Commit <span class="mono">{formatGb(s.commitUsedBytes)} / {formatGb(s.commitLimitBytes)}</span></span>
      {#if point.groups}
        <span>{t('recovery.eligible')} <span class="mono">{formatBytes(point.groups.eligible)}</span></span>
        <span>{t('recovery.protected')} <span class="mono">{formatBytes(point.groups.protected)}</span></span>
        <span>{t('recovery.outside')} <span class="mono">{formatGb(point.groups.outside)}</span></span>
      {:else}
        <span>{t('recovery.partial')}</span>
      {/if}
    {:else}
      <span>{pending ? t('recovery.wait') : t('recovery.missing')}</span>
    {/if}
  </div>
{/snippet}

<section class="panel span-12 recovery" data-aioson-id="inspect-pressure">
  <h2>{t('recovery.title')}</h2>
  {#if curve.length > 1}
    <svg class="curve" viewBox="0 0 480 100" preserveAspectRatio="none" role="img" aria-label={t('recovery.curve')}>
      <path d="M0 20H480M0 40H480M0 60H480M0 80H480" stroke="var(--linha)" />
      <path d={path} fill="none" stroke="var(--zinco)" stroke-width="2" vector-effect="non-scaling-stroke" />
      {#if episode && x(episode.trigger.atMs) >= 0}
        <circle cx={x(episode.trigger.atMs)} cy={y(episode.trigger.sample.physicalPct)} r="3" fill="var(--cobre)" />
      {/if}
    </svg>
    <div class="scale mono"><span>{formatClockSeconds(end - 120000)}</span><span>{t('recovery.physical')} · {formatPct(curve.at(-1)?.[1] ?? 0)}%</span><span>{formatClockSeconds(end)}</span></div>
  {/if}
  {#if episode}
    {#if episode.brakeRefused}<p>{t('recovery.brakeRefused')}</p>{/if}
    {@const sample = episode.trigger.sample}
    <p><span class="mono">{formatClockSeconds(episode.trigger.atMs)}</span> ·
      {sample.commitPct > sample.physicalPct ? 'Commit' : t('recovery.physical')} {formatPct(sample.memoryPct)}%
      {#if episode.earlyTarget} · {t('recovery.early', { name: episode.earlyTarget })}{/if}
    </p>
    {#each episode.attempts as attempt}
      <p>{#if attempt.target}<span class="mono">Pillow 12.3.0 · PID {attempt.target.split('-')[0]}</span> · {/if}{t('recovery.' + attempt.action)}</p>
      <div class="measurements">
        {@render reading(t('recovery.before'), attempt.before, attempt.before, false)}
        {@render reading(t('recovery.first'), attempt.first, attempt.before, !attempt.finished && !episode.incomplete)}
        {@render reading(t('recovery.after'), attempt.after, attempt.before, !attempt.finished)}
      </div>
      <p class="result" role="status">{t('recovery.' + recoveryResult(attempt, Boolean(episode.earlyTarget)))}</p>
      {#if attempt.before.groups && attempt.after?.groups}
        <p>{t('recovery.outsideChange', { delta: change(attempt.after.groups.outside - attempt.before.groups.outside), clock: formatClockSeconds(attempt.after.atMs) })}</p>
      {/if}
      {#if attempt.changed}
        <p>{t('recovery.changed')}</p>
      {:else if attempt.activeAfter}
        <p>{t('recovery.activeAfter')}</p>
      {/if}
    {:else}
      {@render reading(t('recovery.trigger'), episode.trigger, episode.trigger, false)}
    {/each}
    {#if episode.concurrent}<p>{t('recovery.concurrent')}</p>{/if}
    {#if episode.incomplete}<p>{t('recovery.gap')}</p>{/if}
    {#if episode.status !== episode.attempts.at(-1)?.action && !['watching', 'gap'].includes(episode.status)}
      <p>{#if episode.endedAtMs}<span class="mono">{formatClockSeconds(episode.endedAtMs)}</span> · {/if}{episode.status === 'noTarget' && episode.attempts.at(-1)?.target ? t('recovery.noMore') : t('recovery.' + episode.status)}</p>
    {/if}
  {:else}
    <p>{t('recovery.empty')}</p>
  {/if}
  <div class="policy">
    <div>
      <h2>{recovery.enabled ? t('recovery.on') : t('recovery.off')}</h2>
      <p>{t('recovery.explain')}</p>
    </div>
    <button class="btn" type="button" data-aioson-id="pause-policy" onclick={() => (requested = !recovery.enabled)}>
      {recovery.enabled ? t('recovery.pause') : t('recovery.resume')}
    </button>
  </div>
  {#if error}<p role="alert">{error}</p>{/if}
</section>

{#if requested !== null}
  <ConfirmModal
    title={requested ? t('recovery.confirmResume') : t('recovery.confirmPause')}
    consequence={requested ? t('recovery.resumeEffect') : t('recovery.pauseEffect')}
    confirmLabel={requested ? t('recovery.start') : t('recovery.stop')}
    tone="solid-zinco"
    isBusy={busy}
    onConfirm={confirmChange}
    onCancel={() => { if (!busy) requested = null; }}
  />
{/if}

<style>
  .curve { width: 100%; height: 88px; }
  .scale { display: flex; justify-content: space-between; gap: var(--s-2); flex-wrap: wrap; font-size: var(--t-12); }
  .recovery, .reading { display: grid; gap: var(--s-2); min-width: 0; overflow-wrap: anywhere; }
  .recovery { padding: var(--s-4); font-size: var(--t-13); }
  h2, p { margin: 0; }
  h2 { font-size: var(--t-14); }
  p, .reading { color: var(--marfim-2); }
  .measurements { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 184px), 1fr)); gap: var(--s-3); }
  .reading, .policy { border-top: 1px solid var(--linha); padding-top: var(--s-3); }
  .reading { align-content: start; font-size: var(--t-12); }
  .reading strong { color: var(--marfim); }
  .result { background: var(--zinco-wash); padding: var(--s-2); color: var(--zinco-ink); }
  .policy { display: flex; flex-wrap: wrap; align-items: center; gap: var(--s-3); margin-top: var(--s-2); }
  .policy div { flex: 1 1 280px; }
  .policy p { margin-top: var(--s-1); }
</style>
