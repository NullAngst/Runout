<script lang="ts">
  // Step 2: tracks and cuts. Nothing splits by itself: every side arrives as
  // one track and the boundaries go in by hand. Track edges play as captured
  // unless fades are switched on here.
  import { ask } from '@tauri-apps/plugin-dialog';
  import { api } from '../lib/api';
  import { ui, edit, run, selectedTrack, toast, isComplete } from '../lib/store.svelte';
  import { seekTo, markBoundary, addTrackFromSelection, deleteSelectedTrack, cutSelection } from '../lib/actions';
  import Num from '../components/Num.svelte';
  import { time } from '../lib/format';

  const p = $derived(ui.view?.project);
  const t = $derived(selectedTrack());
  const tv = $derived(ui.view?.tracks.find((x) => x.id === ui.selTrack));
  const hasSides = $derived((p?.sources ?? []).some((s) => s.kind !== 'folder'));
  const album = $derived(p?.export.kind === 'album');
  const eightTrack = $derived(p?.medium.preset.split.mode === 'program_change');
  const changes = $derived((ui.view?.events ?? []).filter((e) => e.kind === 'programchange'));
  const flips = $derived((ui.view?.events ?? []).filter((e) => e.kind === 'flip'));
  let searched = $state(false);

  // every cut, on the timeline, in play order
  const cuts = $derived.by(() => {
    const v = ui.view;
    if (!v) return [];
    const out: { track: number; title: string; index: number; a: number; b: number; len: number }[] = [];
    for (const tr of v.project.tracks) {
      const l = v.layout.find((l) => l.source_id === tr.source_id);
      if (!l) continue;
      tr.joins.forEach((j, index) => {
        const a = Math.max(j.start_s, tr.start_s);
        const b = Math.min(j.end_s, tr.end_s);
        if (b > a) out.push({ track: tr.id, title: `${tr.number ?? ''}${tr.title ? '. ' + tr.title : ''}`, index, a: l.start + a / l.ratio, b: l.start + b / l.ratio, len: (b - a) / l.ratio });
      });
    }
    return out.sort((x, y) => x.a - y.a);
  });

  async function find() {
    await run(() => api.findProgramChanges(null));
    searched = true;
    const n = (ui.view?.events ?? []).filter((e) => e.kind === 'programchange').length;
    toast(n ? `${n} program change${n > 1 ? 's' : ''} found. Put a boundary at the ones you want.` : 'No program changes found.');
  }

  async function join(c: { source_id: number; start_s: number; end_s: number; g: number }) {
    seekTo(c.g);
    const yes = await ask('A song runs through this program change. Join the two halves with a short crossfade?', { title: 'Runout', kind: 'info', okLabel: 'Join', cancelLabel: 'Leave it' });
    if (yes) run(() => api.joinProgramChange(c.source_id, c.start_s, c.end_s, 20), 'Joined across the program change.');
  }

  function setFades(on: boolean) {
    edit('Track fades', (p) => (p.fades.enabled = on));
  }
</script>

{#if p}
<div class="col gap">
  <h2>Split</h2>
  <p class="muted small">{isComplete() ? 'The capture is one track' : 'Every side arrives as one track'} and nothing splits by itself. Put each boundary in where you hear it: press M at the playhead while listening, select a stretch and press T, or drag an edge on the timeline.</p>

  <div class="row wrap">
    <button title="Put a track boundary at the playhead (M)" onclick={markBoundary} disabled={!hasSides && !p.tracks.length}>Mark track end<span class="key">M</span></button>
    <button title="Make a new track from the selection (T)" onclick={addTrackFromSelection} disabled={!ui.selection}>Track from selection<span class="key">T</span></button>
    <button title="Join the selected track with the next one on the same side (J)" disabled={!t} onclick={() => t && run(() => api.mergeNext(t.id))}>Merge with next<span class="key">J</span></button>
    <button class="danger" title="Remove the selected track (Delete with no selection)" disabled={!t} onclick={deleteSelectedTrack}>Delete track</button>
  </div>
  {#if album}
    <button title="Search MusicBrainz for the tracklist. This is the only thing in the app that uses the network. (Ctrl+L)" onclick={() => (ui.dialog = 'lookup')}>Look up tracklist<span class="key">Ctrl+L</span></button>
  {/if}

  {#if flips.length}
    <div class="sep"></div>
    <h3>Flips and record changes</h3>
    <p class="muted small">Read off the warp of the record, which changes with every flip. They are only marks. Put a boundary where a song starts, or smooth a cut that music or applause runs across: a 20 ms crossfade over the tick it leaves.</p>
    <div class="col list">
      {#each flips as f (f.g)}
        <div class="row small item">
          <button class="ghost mono" onclick={() => seekTo(Math.max(0, f.g - 3))} title="Listen from just before it">{time(f.g, true)}</button>
          <span class="grow"></span>
          <button title="Crossfade across the cut. It shows under Cuts, where you can put it back." onclick={() => run(() => api.addCut(f.g - 0.0015, f.g + 0.0015), 'Smoothed.')}>Smooth</button>
          <button title="Put a track boundary here" onclick={() => run(() => api.markBoundary(f.g))}>Boundary here</button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="sep"></div>
  <div class="row"><h3 class="grow">Cuts</h3><span class="muted small">{cuts.length ? `${cuts.length} in all` : ''}</span></div>
  <p class="muted small">Take a spot out: a cough, a dropout, a bad splice, a tuning break. Select it on the waveform and press Cut (Delete or K). Export takes it out with a 20 ms crossfade; playback jumps over it.</p>
  <div class="row wrap">
    <button class="primary" disabled={!ui.selection || !!ui.selection.band} onclick={cutSelection} title="Cut the selection out (Delete or K)">Cut selection<span class="key">Del</span></button>
    {#if ui.selection && !ui.selection.band}<span class="muted small mono">{time(ui.selection.b - ui.selection.a, true)} selected</span>{/if}
  </div>
  {#if cuts.length}
    <div class="col list">
      {#each cuts as c (c.track + ':' + c.index)}
        <div class="row small item">
          <button class="ghost mono" onclick={() => seekTo(Math.max(0, c.a - 2))} title="Listen from just before the cut">{time(c.a, true)}</button>
          <span class="mono muted">{c.len.toFixed(2)} s</span>
          <span class="grow ttl" title="Track {c.title}">{c.title}</span>
          <button class="ghost" title="Put this stretch back" onclick={() => run(() => api.removeCut(c.track, c.index), 'Cut removed.')}>Put back</button>
        </div>
      {/each}
    </div>
  {/if}

  {#if eightTrack}
    <div class="sep"></div>
    <h3>Program changes</h3>
    <p class="muted small">Finds the short mute and thump where the head moves to the next program. Nothing is split: put a boundary at each one you want, and join a song that runs through one.</p>
    <button title="Look for the program changes on every side" onclick={find} disabled={!hasSides || !!ui.tick.busy}>Find program changes</button>
    {#if changes.length}
      <div class="col list">
        {#each changes as c (c.g)}
          <div class="row small item">
            <button class="ghost mono" onclick={() => seekTo(c.g)} title="Go there">{time(c.g)}</button>
            <span class="grow" class:attention={c.spans_song} class:muted={!c.spans_song}>{c.spans_song ? 'A song runs through it' : 'Between songs'}</span>
            <button title="Put a track boundary in the middle of this program change" onclick={() => run(() => api.markBoundary(c.g + c.len / 2))}>Boundary here</button>
            {#if c.spans_song}<button title="Join the halves with a short crossfade. Needs a boundary here first." onclick={() => join(c)}>Join</button>{/if}
          </div>
        {/each}
      </div>
    {:else if searched}
      <p class="muted small">None found.</p>
    {/if}
  {/if}

  <div class="sep"></div>
  <div class="row">
    <h3 class="grow">Track edges</h3>
    <button class="switch" class:on={p.fades.enabled} aria-label="toggle" title={p.fades.enabled ? 'Play track edges as captured again' : 'Fade each track in and out'}
      onclick={() => setFades(!p.fades.enabled)}></button>
  </div>
  {#if p.fades.enabled}
    <p class="muted small">Each track fades in and out by its own times. Set them for the selected track below.</p>
  {:else}
    <p class="muted small">As captured: tracks run straight into each other with nothing faded or muted, so a live recording plays through every track change. Switch on to fade each track in and out instead.</p>
  {/if}

  {#if t && tv}
    <div class="sep"></div>
    <h3>Track {t.number ?? ''}</h3>
    <label class="col"><span>Title</span>
      <input type="text" value={t.title} placeholder="Asked for at export" onkeydown={(e) => e.stopPropagation()}
        onchange={(e) => { const v = (e.target as HTMLInputElement).value; edit('Title', (p) => { const x = p.tracks.find((x) => x.id === t.id); if (x) x.title = v; }); }} />
    </label>
    <p class="mono small muted">{time(tv.start_g, true)} to {time(tv.end_g, true)} ({time(tv.end_g - tv.start_g)}){t.joins.length ? `, ${t.joins.length} cut${t.joins.length > 1 ? 's' : ''}` : ''}</p>
    {#if p.fades.enabled}
      <Num label="Fade in" value={t.fade_in_ms} min={0} max={2000} step={10} unit="ms" digits={0}
        tip="Fades the start of the track up from silence"
        onchange={(v) => edit('Fade in', (p) => { const x = p.tracks.find((x) => x.id === t.id); if (x) x.fade_in_ms = v; })} />
      <Num label="Fade out" value={t.fade_out_ms} min={0} max={5000} step={10} unit="ms" digits={0}
        tip="Fades the end of the track down to silence"
        onchange={(v) => edit('Fade out', (p) => { const x = p.tracks.find((x) => x.id === t.id); if (x) x.fade_out_ms = v; })} />
    {/if}
  {:else}
    <p class="muted small">Select a track to edit its title{p.fades.enabled ? ' and fades' : ''}.</p>
  {/if}
</div>
{/if}

<style>
  .gap { gap: 10px; }
  .list { gap: 2px; max-height: 220px; overflow: auto; }
  .item { gap: 6px; }
  .ttl { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
