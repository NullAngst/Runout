<script lang="ts">
  // Report viewer, preset name prompt, shortcut sheet, what opening an older
  // project changed, and folder check results.
  import { api } from '../lib/api';
  import { ui, fail, toast } from '../lib/store.svelte';

  let report = $state('');
  let presetName = $state('');

  $effect(() => {
    if (ui.dialog === 'report' && ui.lastExport) {
      api.readReport(ui.lastExport.report).then((r) => (report = r)).catch(fail);
    }
  });

  async function savePreset() {
    if (!presetName.trim()) return;
    try {
      ui.presets = await api.presetSave(presetName.trim(), ui.scope === 'track' ? ui.selTrack : null);
      toast(`Preset "${presetName.trim()}" saved.`);
      ui.dialog = null;
      presetName = '';
    } catch (e) { fail(e); }
  }

  const keys: [string, string][] = [
    ['Space', 'Play / pause'], ['Shift+Space', 'Stop recording'], ['Click', 'Seek'], ['Drag', 'Select (on the spectrogram: paint a band)'],
    ['Ctrl+Wheel', 'Zoom'], ['Wheel', 'Scroll'], ['+ / -', 'Zoom in / out'], ['0', 'Fit the whole timeline'],
    ['Left / Right', 'Back / forward 5 s (Shift: 1 s)'], ['Home / End', 'Start / end'], ['Up / Down', 'Previous / next track'],
    ['[ / ]', 'Previous / next event: click, dropout, error, program change'], ['A', 'Original / cleaned'], ['R', 'Hear only what is removed'], ['L', 'Loop the selection'],
    ['M', 'Mark track end'], ['T', 'Track from selection'], ['J', 'Merge with next'], ['Delete', 'Cut the selection; with none, delete the track'],
    ['K / Ctrl+X', 'Cut the selection'],
    ['X', 'Repair selection'], ['C', 'Capture level check'], ['Ctrl+R', 'Record a side'], ['Ctrl+Enter', 'Analyze'],
    ['1 to 5', 'Steps'], ['W', 'Waveform / spectrogram / both'], ['Ctrl+Z', 'Undo'], ['Ctrl+Shift+Z', 'Redo'], ['Ctrl+S', 'Save'],
    ['Ctrl+N', 'New project'], ['Ctrl+O', 'Open project'], ['Ctrl+I', 'Import files'], ['Ctrl+Shift+I', 'Import folder'],
    ['Ctrl+L', 'Look up tracklist'], ['Ctrl+M', 'Medium'], ['Ctrl+,', 'Settings'], ['Ctrl+E', 'Export'], ['Ctrl+B', 'Batch mode'], ['Esc', 'Clear selection / close'], ['?', 'This sheet'],
  ];
</script>

{#if ui.dialog === 'report' && ui.lastExport}
  <div class="modal-back" role="presentation" onkeydown={(e) => e.stopPropagation()}>
    <div class="modal wide">
      <header><h2 class="grow">Export finished</h2></header>
      <div class="body col">
        <p class="mono small selectable">{ui.lastExport.album_dir}</p>
        {#each ui.lastExport.warnings as w}<p class="attention small">{w}</p>{/each}
        <div class="checked col small">
          <span class="accent">Every file read back and checked. Checksums in {ui.lastExport.checksums}.</span>
          {#each ui.lastExport.verified as v}<span class="mono muted">{v}</span>{/each}
        </div>
        <pre class="mono small report selectable">{report}</pre>
      </div>
      <footer>
        <button onclick={() => api.openFolder(ui.lastExport!.album_dir).catch(fail)}>Open folder</button>
        <button class="primary" onclick={() => (ui.dialog = null)}>Done</button>
      </footer>
    </div>
  </div>
{:else if ui.dialog === 'preset-save'}
  <div class="modal-back" role="presentation" onkeydown={(e) => { e.stopPropagation(); if (e.key === 'Enter') savePreset(); }}>
    <div class="modal narrow">
      <header><h2>Save preset</h2></header>
      <div class="body col">
        <!-- svelte-ignore a11y_autofocus -->
        <input type="text" placeholder="Name, e.g. Scratchy 60s mono-era stereo" bind:value={presetName} autofocus />
        <p class="muted small">Saved to ~/.config/runout/presets, for this medium's family. Hum, declip and measured settings are kept per recording when a preset is applied.</p>
      </div>
      <footer><button onclick={() => (ui.dialog = null)}>Cancel</button><button class="primary" disabled={!presetName.trim()} onclick={savePreset}>Save</button></footer>
    </div>
  </div>
{:else if ui.dialog === 'upgrade' && ui.upgrade}
  <div class="modal-back" role="presentation" onkeydown={(e) => e.stopPropagation()}>
    <div class="modal">
      <header><h2 class="grow">Project from an older Runout</h2></header>
      <div class="body col">
        <p>This project was saved by an older version. It opened with every setting it had: tracks, titles, cleaning, repairs, cuts and export settings, and the controls show them. Two things now follow the new defaults:</p>
        {#each ui.upgrade.notes as n}<p class="note">{n}</p>{/each}
        {#if !ui.upgrade.notes.length}<p class="muted">Nothing it used changes: it had no fades or leveling to switch off.</p>{/if}
        {#if ui.upgrade.backup}<p class="muted small">The project file as it was is kept as <span class="mono">{ui.upgrade.backup}</span> in the project folder. Save to write it in the new format.</p>{/if}
        <p class="muted small">Export it again to get files that are read back and checked, with a checksums file next to them.</p>
      </div>
      <footer>
        <button onclick={() => { ui.dialog = null; ui.step = 3; }}>Show Level</button>
        <button class="primary" onclick={() => (ui.dialog = null)}>OK</button>
      </footer>
    </div>
  </div>
{:else if ui.dialog === 'check' && ui.check}
  {@const bad = ui.check.files.filter((f) => !f.ok)}
  <div class="modal-back" role="presentation" onkeydown={(e) => e.stopPropagation()}>
    <div class="modal wide">
      <header><h2 class="grow">Check files</h2><span class:attention={bad.length} class:accent={!bad.length}>{bad.length ? `${bad.length} of ${ui.check.files.length} failed` : `All ${ui.check.files.length} passed`}</span></header>
      <div class="body col">
        <p class="mono small selectable">{ui.check.path}</p>
        {#if !ui.check.files.length}<p class="muted">No FLAC files or checksum files in that folder.</p>{/if}
        <div class="col results selectable">
          {#each [...bad, ...ui.check.files.filter((f) => f.ok)] as f}
            <div class="res">
              <span class="tag" class:attention={!f.ok} class:accent={f.ok}>{f.ok ? 'ok' : 'FAIL'}</span>
              <span class="mono small path">{f.path.startsWith(ui.check.path) ? f.path.slice(ui.check.path.length).replace(/^\//, '') : f.path}</span>
              <span class="small" class:muted={f.ok} class:attention={!f.ok}>{f.note}</span>
            </div>
          {/each}
        </div>
        {#if bad.length}<p class="muted small">A file that fails is damaged or cut off: some players stop partway through it, others stutter. Export it again from the project; the new export is read back and checked before it is kept.</p>{/if}
      </div>
      <footer><button class="primary" onclick={() => (ui.dialog = null)}>Done</button></footer>
    </div>
  </div>
{:else if ui.dialog === 'help'}
  <div class="modal-back" role="presentation" onclick={() => (ui.dialog = null)} onkeydown={() => {}}>
    <div class="modal">
      <header><h2>Keyboard shortcuts</h2></header>
      <div class="body keys">
        {#each keys as [k, d]}<span class="mono k">{k}</span><span>{d}</span>{/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .wide { width: min(900px, 94vw); }
  .narrow { width: min(460px, 92vw); }
  .report { white-space: pre-wrap; background: var(--bg); border: 1px solid var(--border); border-radius: 6px; padding: 10px; margin: 0; max-height: 52vh; overflow: auto; }
  .keys { display: grid; grid-template-columns: 140px 1fr 140px 1fr; gap: 5px 12px; }
  .k { color: var(--accent); }
  .checked { gap: 2px; }
  .note { margin: 0; padding: 8px 10px; background: var(--bg); border: 1px solid var(--border); border-left: 3px solid var(--accent); border-radius: var(--radius-btn); }
  .results { gap: 4px; max-height: 56vh; overflow: auto; }
  .res { display: grid; grid-template-columns: 44px 1fr; gap: 2px 8px; align-items: baseline; }
  .res .small:last-child { grid-column: 2; }
  .path { word-break: break-all; }
</style>
