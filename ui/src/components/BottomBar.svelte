<script lang="ts">
  // The listening strip, laid out like AUD_2_SBD's: Play, where you are,
  // Loop, Original against Cleaned, "Hear only what is removed", and meters.
  import { api } from '../lib/api';
  import { ui, timelineEnd } from '../lib/store.svelte';
  import { time, db } from '../lib/format';

  let { onPlay }: { onPlay: () => void } = $props();

  function setMon(m: number) {
    ui.monitor = m;
    api.setMonitor(m);
  }

  const bar = (v: number) => Math.max(0, Math.min(100, ((v + 60) / 60) * 100));
  const m = $derived(ui.tick.meters);
  let holdL = $state(-120);
  let holdR = $state(-120);
  let holdAt = 0;
  $effect(() => {
    const [l, r] = ui.tick.peak;
    const now = performance.now();
    if (l > holdL || r > holdR || now - holdAt > 1500) {
      holdL = Math.max(l, now - holdAt > 1500 ? -120 : holdL);
      holdR = Math.max(r, now - holdAt > 1500 ? -120 : holdR);
      holdAt = now;
    }
  });
</script>

<div class="bar row">
  <button class="play big" class:primary={!ui.tick.playing} title="Play or pause (Space)" onclick={onPlay}>{ui.tick.playing ? 'Pause' : 'Play'}</button>
  <span class="mono clock" title="Playhead / total length">{time(ui.tick.pos, true)} / {time(timelineEnd())}</span>
  <button class:on={ui.loop} title="Loop the selection (L)" onclick={() => { ui.loop = !ui.loop; api.setLoop(ui.loop && ui.selection ? [ui.selection.a, ui.selection.b] : null); }}>Loop</button>
  <span class="grow"></span>
  <div class="row seg" role="group" aria-label="Original or cleaned">
    <button class="ab" class:on={ui.monitor === 1} title="The original at the same playhead position (A switches)" onclick={() => setMon(1)}>Original</button>
    <button class="ab" class:on={ui.monitor !== 1} title="The cleaned result (A switches)" onclick={() => setMon(0)}>Cleaned</button>
  </div>
  <label class="check" title="Plays only what the chain took out. Music in here means something is set too hard. (R)">
    <input type="checkbox" checked={ui.monitor === 2} onchange={(e) => setMon((e.target as HTMLInputElement).checked ? 2 : 0)} />Hear only what is removed</label>

  <div class="row meters" title="Meters on what you hear. Before = original, after = cleaned.">
    <div class="pk col">
      {#each [[ui.tick.peak[0], holdL], [ui.tick.peak[1], holdR]] as [v, h], i}
        <div class="meter" title={i === 0 ? 'Left peak' : 'Right peak'}>
          <div class="fill" class:hot={v > -1} style="width:{bar(v)}%"></div>
          {#if h > -60}<div class="hold" style="left:{bar(h)}%"></div>{/if}
        </div>
      {/each}
    </div>
    <div class="vals mono small">
      <span title="True peak after processing">TP {db(m.tp, 1, 'dBTP')}</span>
      <span title="Momentary loudness (400 ms)">M {db(m.m, 1, 'LUFS')}</span>
      <span title="Short-term loudness (3 s)">S {db(m.s, 1, 'LUFS')}</span>
      <span title="Integrated loudness since you pressed play">I {db(m.i, 1, 'LUFS')}</span>
      <span class="muted" title="Integrated loudness and true peak of the original since you pressed play">before: I {db(m.pre_i, 1, 'LUFS')}, TP {db(m.pre_tp, 1, 'dBTP')}</span>
    </div>
  </div>
</div>
{#if ui.tick.warn}
  <div class="warn attention small">{ui.tick.warn}</div>
{/if}

<style>
  .bar { gap: 10px; padding: 6px 10px; margin: 0 8px 6px; background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); }
  .play { min-width: 80px; }
  .clock { min-width: 150px; }
  .seg { gap: 0; }
  .seg .ab { min-height: 36px; border-radius: 0; }
  .seg .ab:first-child { border-radius: var(--radius-btn) 0 0 var(--radius-btn); }
  .seg .ab:last-child { border-radius: 0 var(--radius-btn) var(--radius-btn) 0; border-left: none; }
  .meters { gap: 10px; min-width: 340px; }
  .pk { gap: 3px; width: 140px; }
  .meter { position: relative; height: 6px; background: var(--bg); border: 1px solid var(--border); border-radius: 3px; overflow: hidden; }
  .fill { position: absolute; left: 0; top: 0; bottom: 0; background: var(--accent); transition: width 50ms linear; }
  .fill.hot { background: var(--attention); }
  .hold { position: absolute; top: 0; bottom: 0; width: 2px; background: var(--text); }
  .vals { display: flex; gap: 10px; flex-wrap: wrap; max-width: 420px; }
  .warn { position: absolute; bottom: 120px; left: 50%; transform: translateX(-50%); background: var(--raised); border: 1px solid var(--attention-dim); padding: 6px 12px; border-radius: var(--radius-btn); }
</style>
