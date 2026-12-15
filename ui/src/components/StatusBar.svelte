<script lang="ts">
  // The bottom edge: Back and Next between the steps, then a status line with
  // a progress bar for whatever job is running, as in AUD_2_SBD.
  import { api } from '../lib/api';
  import { ui } from '../lib/store.svelte';

  const STEPS = ['Capture/Import', 'Split', 'Clean', 'Level', 'Export'];
  const busy = $derived(!!ui.tick.busy && !!ui.job);
  const line = $derived(busy && ui.job ? ui.job.msg : ui.status);
</script>

<div class="nav row">
  <button class="back" disabled={ui.step === 0} onclick={() => (ui.step = Math.max(0, ui.step - 1))} title="The step before">Back</button>
  <span class="grow"></span>
  {#if ui.step < STEPS.length - 1}
    <button class="primary next" onclick={() => (ui.step = Math.min(STEPS.length - 1, ui.step + 1))} title="On to the next step ({ui.step + 2})">Next: {STEPS[ui.step + 1]}</button>
  {/if}
</div>
<div class="status row" role="status">
  <span class="msg grow small">{line}</span>
  {#if busy && ui.job}
    <div class="bar" title="{Math.round(ui.job.frac * 100)}%"><div class="fill" style="width:{Math.round(ui.job.frac * 100)}%"></div></div>
    <button class="ghost small" onclick={() => api.cancelJob()}>Cancel</button>
  {/if}
</div>

<style>
  .nav { padding: 0 8px 6px; }
  .back { min-width: 110px; min-height: 40px; }
  .next { min-width: 200px; min-height: 40px; }
  .status { height: 26px; padding: 0 10px; border-top: 1px solid var(--border); background: var(--surface); gap: 10px; }
  .msg { color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .bar { width: 220px; height: 8px; background: var(--bg); border: 1px solid var(--border); border-radius: 4px; overflow: hidden; }
  .fill { height: 100%; background: var(--accent); transition: width .2s; }
</style>
