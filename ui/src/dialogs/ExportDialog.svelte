<script lang="ts">
  // Title prompt: every track gets a title before export starts.
  import { api, type Project } from '../lib/api';
  import { ui, clone, fail, setView, flushNow } from '../lib/store.svelte';

  let p = $state<Project>(clone(ui.view!.project));
  const order = $derived(
    [...p.tracks].sort((a, b) => {
      const sa = p.sources.findIndex((s) => s.id === a.source_id);
      const sb = p.sources.findIndex((s) => s.id === b.source_id);
      return sa - sb || a.start_s - b.start_s;
    }),
  );
  // recordings may leave titles blank: they become Part 1, Part 2
  const blank = $derived(p.export.kind === 'recording' ? 0 : p.tracks.filter((t) => !t.title.trim()).length);
  const fields = $derived(
    p.export.kind === 'album'
      ? [['artist', 'Artist'], ['album', 'Album'], ['album_artist', 'Album artist'], ['year', 'Year'], ['genre', 'Genre']]
      : p.export.kind === 'mixtape'
        ? [['album', 'Tape title'], ['year', 'Year'], ['genre', 'Genre']]
        : [['album', 'Title'], ['artist', 'Who'], ['year', 'Date'], ['genre', 'Genre']],
  );

  /** Put what this dialog edits into the project as it is now, which can have
   * moved on since the dialog opened. */
  async function put() {
    await flushNow();
    const cur = clone(ui.view!.project);
    cur.album = clone(p.album);
    for (const t of cur.tracks) {
      const x = p.tracks.find((x) => x.id === t.id);
      if (x) [t.title, t.number, t.file_name] = [x.title, x.number, x.file_name];
    }
    setView(await api.projectSet(cur, 'Export details'));
  }

  async function go() {
    try {
      await put();
      ui.dialog = null;
      await api.exportRun();
    } catch (e) {
      fail(e);
    }
  }

  async function lookup() {
    try {
      // what is typed so far is what the lookup searches for
      await put();
      ui.dialogData = { fromExport: true };
      ui.dialog = 'lookup';
    } catch (e) {
      fail(e);
    }
  }
</script>

<div class="modal-back" role="presentation" onkeydown={(e) => e.stopPropagation()}>
  <div class="modal wide">
    <header><h2 class="grow">Export</h2><span class="muted small">{p.tracks.length} tracks, {p.export.bit_depth}-bit FLAC</span></header>
    <div class="body col">
      <div class="albumgrid">
        {#each fields as [k, lab]}
          <label class="col"><span>{lab}</span><input type="text" bind:value={(p.album as any)[k]} /></label>
        {/each}
      </div>
      <div class="infogrid">
        <label class="col" title="What it was released as, for the info file. Free text: 6LP, 4LP 180G Black Vinyl, 2CD, a Discogs link. Left out of the info file when empty.">
          <span>Format</span><input type="text" bind:value={p.album.format} placeholder="e.g. 4LP 180G Black Vinyl, or a Discogs link" /></label>
        <label class="col" title="How it got from the source to these files, for the info file. Left out when empty.">
          <span>Lineage</span><input type="text" bind:value={p.album.lineage} placeholder="e.g. Technics SL-1200 -> AT-OC9 -> RME ADI-2 -> Runout -> FLAC" /></label>
      </div>
      <p class="muted small">Artist, Album, Format and Lineage head the info file (Runout report.txt) next to the tracks, with the runtime, and every track's hash and what was done to it.</p>
      <table class="grid">
        <thead><tr><th style="width:52px">No.</th><th>Title</th><th>File name</th></tr></thead>
        <tbody>
          {#each order as t (t.id)}
            <tr>
              <td><input type="number" class="numin" value={t.number ?? ''} min="1"
                oninput={(e) => { const v = parseInt((e.target as HTMLInputElement).value); t.number = isFinite(v) ? v : null; }} /></td>
              <td><input type="text" class="w" class:missing={!t.title.trim() && p.export.kind !== 'recording'} bind:value={t.title} placeholder={p.export.kind === 'recording' ? `Part ${t.number ?? ''}` : 'Title'} /></td>
              <td>
                {#if t.file_name != null}
                  <input type="text" class="w mono" bind:value={t.file_name} title="Imported files keep their name unless you change it" />
                {:else if t.number == null}
                  <input type="text" class="w mono" placeholder={t.title || 'file name'} oninput={(e) => (t.file_name = (e.target as HTMLInputElement).value || null)} />
                {:else}
                  <span class="mono small muted">{String(t.number).padStart(2, '0')}. {t.title || '...'}.flac</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <footer>
      {#if blank}<span class="attention small grow">{blank} track{blank > 1 ? 's' : ''} still need a title.</span>{/if}
      {#if p.export.kind === 'album'}<button onclick={lookup}>Look up tracklist</button>{/if}
      <button onclick={() => (ui.dialog = null)}>Cancel</button>
      <button class="primary" disabled={blank > 0} onclick={go}>Export</button>
    </footer>
  </div>
</div>

<style>
  .wide { width: min(900px, 94vw); }
  .albumgrid { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 8px; margin-bottom: 8px; }
  .infogrid { display: grid; grid-template-columns: 1fr 2fr; gap: 8px; margin-bottom: 4px; }
  .numin { width: 52px; }
  .w { width: 100%; }
  .missing { border-color: var(--attention); }
  td { vertical-align: middle; }
</style>
