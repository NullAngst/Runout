<script lang="ts">
  // The five steps across the top, as AUD_2_SBD has them: a big button each,
  // the number, a tick once you are past it, and a line saying where it stands.
  import { ui, isComplete } from '../lib/store.svelte';

  const STEPS = ['Capture/Import', 'Split', 'Clean', 'Level', 'Export'];

  const notes = $derived.by((): string[] => {
    const v = ui.view;
    if (!v) return ['', '', '', '', ''];
    const p = v.project;
    const sides = p.sources.length;
    const tracks = p.tracks.length;
    const cuts = p.tracks.reduce((n, t) => n + t.joins.length, 0);
    const analysed = p.tracks.filter((t) => t.analysis).length;
    const untitled = p.export.kind === 'recording' ? 0 : p.tracks.filter((t) => !t.title.trim()).length;
    const lv = p.chain.level;
    return [
      !sides ? 'Nothing yet' : isComplete() ? 'Complete capture' : `${sides} ${sides === 1 ? 'side' : 'sides'}`,
      tracks ? `${tracks} ${tracks === 1 ? 'track' : 'tracks'}${cuts ? `, ${cuts} ${cuts === 1 ? 'cut' : 'cuts'}` : ''}` : 'No tracks',
      !tracks ? '' : v.stale && analysed ? `${v.stale} to analyze` : analysed ? 'Analyzed' : 'Not analyzed',
      lv.enabled ? `${lv.mode === 'album' ? 'Album' : 'Track'} mode, ${lv.target_lufs} LUFS` : 'Off: as captured',
      ui.lastExport ? 'Exported and checked' : untitled ? `${untitled} untitled` : tracks ? 'Ready' : '',
    ];
  });
</script>

<nav class="steps" aria-label="Steps">
  {#each STEPS as s, i}
    <button class="step" class:active={ui.step === i} onclick={() => (ui.step = i)} title="{s} ({i + 1})" aria-current={ui.step === i ? 'step' : undefined}>
      <span class="name"><span class="n">{i + 1}</span>{i < ui.step ? '✓ ' : ''}{s}</span>
      <span class="note">{notes[i]}</span>
    </button>
  {/each}
</nav>

<style>
  .steps { display: flex; gap: 6px; }
  .step { flex: 1 1 0; min-height: 52px; display: flex; flex-direction: column; align-items: flex-start; justify-content: center; text-align: left; padding: 4px 12px; gap: 1px; }
  .step.active { border-color: var(--accent); background: var(--accent-wash); box-shadow: inset 0 -2px 0 var(--accent); }
  .step.active .name { font-weight: 700; }
  .name { font-size: 13px; }
  .n { display: inline-block; min-width: 18px; color: var(--muted); font-variant-numeric: tabular-nums; }
  .step.active .n { color: var(--accent); }
  .note { font-size: 11.5px; color: var(--muted); padding-left: 18px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
</style>
