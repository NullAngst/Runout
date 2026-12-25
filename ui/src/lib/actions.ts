// Actions shared by buttons and keyboard shortcuts.
import { open, message } from '@tauri-apps/plugin-dialog';
import { api } from './api';
import { ui, run, fail, toast, flushNow, timelineEnd, selectedTrack, trackAt, setView, fit, medium, isComplete } from './store.svelte';
import { time } from './format';

/** `complete`: the file is a whole release with the flips cut out, not a side. */
export async function importFiles(complete = false) {
  if (!ui.view?.dir) return toast('Create or open a project first.', true);
  const sel = await open({ multiple: true, filters: [{ name: 'Audio', extensions: ['wav', 'flac', 'aif', 'aiff', 'ogg', 'mp3'] }] });
  if (!sel) return;
  const paths = Array.isArray(sel) ? sel : [sel];
  try {
    await api.importFiles(paths.map(String), complete);
  } catch (e) {
    fail(e);
  }
}

export async function importFolder() {
  if (!ui.view?.dir) return toast('Create or open a project first.', true);
  const dir = await open({ directory: true });
  if (!dir) return;
  try {
    const items = await api.folderPlan(String(dir));
    if (!items.length) return toast('No audio files in that folder.', true);
    ui.dialogData = { items, dir: String(dir) };
    ui.dialog = 'folder';
  } catch (e) {
    fail(e);
  }
}

/** Settle unsaved changes before the project goes away. False means stay:
 * Cancel was pressed, or saving failed. */
export async function settle(question: string): Promise<boolean> {
  await flushNow();
  if (!ui.view?.dirty || !ui.view.dir) return true;
  const r = await message(question, { title: 'Runout', kind: 'warning', buttons: { yes: 'Save', no: "Don't save", cancel: 'Cancel' } });
  if (r === "Don't save" || r === 'No') return true;
  if (r !== 'Save' && r !== 'Yes') return false;
  try {
    setView(await api.projectSave());
    return true;
  } catch (e) {
    fail(e);
    return false;
  }
}

/** A capture belongs to the open project, so that one cannot be left. */
function capturing(): boolean {
  if (!ui.tick.capture.active) return false;
  toast(ui.tick.capture.level_check ? 'Stop the level check first.' : 'Stop the recording first (Shift+Space).', true);
  return true;
}

export async function openProject() {
  if (capturing()) return;
  const dir = await open({ directory: true, defaultPath: ui.info?.projects_root });
  if (!dir || !(await settle('Save changes to this project first?'))) return;
  try {
    await api.projectOpen(String(dir));
  } catch (e) {
    fail(e);
  }
}

export async function newProject() {
  if (capturing()) return;
  if (ui.tick.busy) return toast('Wait for the running job to finish first.', true);
  if (!(await settle('Save changes to this project first?'))) return;
  api.pause();
  ui.loop = false;
  ui.found = [];
  ui.view = null;
  ui.clicks = [];
  ui.selTrack = null;
  ui.selection = null;
  api.appInfo().then((i) => (ui.info = i)).catch(fail);
}

/** Open the project of a session that crashed, then add its capture. */
export async function recover(autosave: boolean) {
  const rec = ui.info?.recovery;
  if (!rec?.project) return;
  ui.recovering = { path: rec.capture, name: rec.capture_name };
  try {
    await api.projectOpen(rec.project, autosave);
  } catch (e) {
    ui.recovering = null;
    fail(e);
  }
}

/** The project of a recovery opened, or did not. The offer to recover only
 * goes away once everything is back. */
export async function finishRecovery(ok: boolean) {
  const rc = ui.recovering;
  ui.recovering = null;
  if (!rc || !ok) return;
  try {
    if (rc.path) {
      setView(await api.recoverCapture(rc.path, rc.name));
      toast('Capture recovered.');
    }
    await dismissRecovery();
  } catch (e) {
    fail(e);
  }
}

export async function dismissRecovery() {
  await api.recoveryDismiss();
  if (ui.info) ui.info.recovery = null;
}

let stopping = false;

/** Stop the capture or level check, or collect one that ended by itself.
 * Works from every step. */
export async function stopCapture() {
  if (stopping) return;
  stopping = true;
  const m = medium();
  const digital = m?.capture.path === 'spdif';
  const rule = m?.capture.stop;
  try {
    const r = await api.captureStop();
    if (r.level_check) {
      const head = -r.peak_db;
      toast(r.clipped || head < 0.5
        ? `Level check: the loudest part hit ${r.peak_db.toFixed(1)} dBFS. Turn the input down before recording.`
        : `Level check: peak ${r.peak_db.toFixed(1)} dBFS, so ${head.toFixed(1)} dB of headroom.`, r.clipped || head < 0.5);
    } else if (r.view) {
      setView(r.view);
      fit();
      const sides = r.view.project.sources;
      const why = rule === 'tape_end' ? ', stopped at the end of the tape' : rule === 'digital_silence' ? ', stopped at digital silence' : ', stopped at the run-out groove';
      toast(`${sides[sides.length - 1]?.name || 'Side'} added: ${time(r.seconds)}${r.auto_stopped ? why : ''}.`);
      if (r.bit_perfect === true) toast(`Bit-perfect: ${r.rate / 1000} kHz, ${r.bits}-bit, every sample a clean 16-bit value.`);
      if (r.bit_perfect === false) toast('Not bit-perfect: the low bits carry data, so something between the source and the input changed the samples. Check that nothing resamples or adjusts volume.', true);
      if (m?.family === 'vinyl' && r.notes.length) ui.found = r.notes;
      else for (const n of r.notes) toast(n);
      if (r.clipped && !digital) toast('This clipped during capture. Declip is on, but a clipped capture cannot be fully fixed. Consider recording it again lower.', true);
    }
  } catch (e) {
    fail(e);
  }
  stopping = false;
}

export async function save() {
  if (!ui.view?.dir) return;
  await run(() => api.projectSave(), 'Saved.');
}

export async function togglePlay() {
  await flushNow();
  if (ui.tick.playing) {
    api.pause();
  } else {
    let from = ui.tick.pos;
    if (from >= timelineEnd() - 0.05) from = 0;
    if (ui.loop && ui.selection) {
      api.setLoop([ui.selection.a, ui.selection.b]);
      if (from < ui.selection.a || from > ui.selection.b) from = ui.selection.a;
    }
    api.play(from);
  }
}

export function seekTo(t: number) {
  t = Math.max(0, Math.min(timelineEnd(), t));
  ui.tick.pos = t;
  api.seek(t);
  const span = ui.t1 - ui.t0;
  if (t < ui.t0 || t > ui.t1) {
    ui.t0 = Math.max(0, t - span * 0.1);
    ui.t1 = ui.t0 + span;
  }
}

export function markBoundary() {
  run(() => api.markBoundary(ui.tick.pos));
}

/** Every event [ and ] hop between: clicks, dropouts, digital errors and
 * program changes, in timeline order. */
function eventTimes(): number[] {
  const out = ui.clicks.map(([t]) => t);
  for (const e of ui.view?.events ?? []) out.push(e.g);
  out.sort((a, b) => a - b);
  return out;
}

export function jumpClick(dir: 1 | -1) {
  const p = ui.tick.pos;
  const eps = 0.002;
  const list = eventTimes();
  if (!list.length) return toast('No events yet: run Analyze in the Clean step for the click and dropout maps.');
  let target: number | null = null;
  if (dir > 0) {
    for (const t of list) if (t > p + eps) { target = t; break; }
  } else {
    for (let i = list.length - 1; i >= 0; i--) if (list[i] < p - eps) { target = list[i]; break; }
  }
  if (target == null) return;
  seekTo(target);
  // zoom in around the event so it can be seen
  const span = Math.min(ui.t1 - ui.t0, 1.0);
  ui.t0 = Math.max(0, target - span / 2);
  ui.t1 = ui.t0 + span;
}

export function jumpTrack(dir: 1 | -1) {
  const v = ui.view;
  if (!v) return;
  const order = [...v.tracks].sort((a, b) => a.start_g - b.start_g);
  const cur = order.findIndex((t) => t.id === ui.selTrack);
  const next = order[Math.max(0, Math.min(order.length - 1, cur < 0 ? 0 : cur + dir))];
  if (next) {
    ui.selTrack = next.id;
    seekTo(next.start_g);
  }
}

/** Cut the selected stretch out of the tracks it covers. Export takes it
 * out with a short crossfade and playback jumps over it. */
export function cutSelection() {
  const s = ui.selection;
  if (!s || s.band) return toast('Select a stretch on the waveform first, then Cut (Delete or K).');
  run(() => api.addCut(s.a, s.b), `Cut ${(s.b - s.a).toFixed(2)} s. Remove it in the Split step to put it back.`);
  ui.selection = null;
  if (ui.loop) api.setLoop(null);
}

/** Read back every FLAC in a folder, and its checksum file. */
export async function checkFolder() {
  const dir = await open({ directory: true, defaultPath: ui.lastExport?.album_dir ?? ui.view?.export_dir });
  if (!dir) return;
  try {
    await api.checkFolder(String(dir));
  } catch (e) {
    fail(e);
  }
}

export function repairSelection() {
  const s = ui.selection;
  if (!s) return toast('Select a region on the waveform, or paint one on the spectrogram, then press Repair.');
  run(() => api.addRepair(s.a, s.b, s.band), s.band ? 'Band repaired.' : 'Region repaired.');
  ui.selection = null;
}

export async function analyze(all = true) {
  await flushNow();
  try {
    await api.analyze(all);
  } catch (e) {
    fail(e);
  }
}

export async function undo() {
  await flushNow();
  run(() => api.undo());
}

export async function redo() {
  await flushNow();
  run(() => api.redo());
}

export function openExport() {
  if (!ui.view?.project.tracks.length) return toast('There are no tracks to export yet.', true);
  ui.dialog = 'export';
}

export function deleteSelectedTrack() {
  const t = selectedTrack();
  if (t) run(() => api.deleteTrack(t.id));
}

export function addTrackFromSelection() {
  const s = ui.selection;
  if (!s) return toast('Select a stretch of the timeline first.');
  run(() => api.addTrack(s.a, s.b));
}

export function selectTrackAtPlayhead() {
  const tv = trackAt(ui.tick.pos);
  if (tv) ui.selTrack = tv.id;
}

export function onJob(job: string, ok: boolean, data: any, error: string | undefined) {
  ui.job = null;
  if (!ok) {
    if (error !== 'cancelled') fail(error ?? 'failed');
    else ui.status = 'Cancelled.';
    return;
  }
  switch (job) {
    case 'open': {
      const { upgrade, missing, ...view } = data;
      // nothing from the last project carries over into this one
      ui.selTrack = null;
      ui.selection = null;
      ui.scope = 'all';
      ui.lastExport = null;
      ui.clicks = [];
      ui.found = [];
      ui.loop = false;
      setView(view);
      fit();
      ui.step = view.project.sources.length ? (view.project.tracks.some((t: any) => t.analysis) ? 2 : 1) : 0;
      if (upgrade && upgrade.from < upgrade.to) {
        ui.upgrade = upgrade;
        ui.dialog = 'upgrade';
      }
      toast(`Opened ${view.project.name}.`);
      for (const m of (missing ?? []) as string[]) toast(`No audio for ${m}. Put the file back and open the project again.`, true);
      break;
    }
    case 'import':
    case 'folder':
      setView(data);
      fit();
      ui.step = 1;
      toast(job === 'folder' ? 'Folder imported.'
        : data.project.sources.at(-1)?.kind === 'folder' ? 'Imported as one track per file, with the names from their tags.'
        : isComplete() ? 'Imported as one track. Put the track boundaries in by hand in the Split step.'
        : 'Imported as one track per side. Put the track boundaries in by hand in the Split step.');
      ui.found = data.notes ?? [];
      break;
    case 'match':
      setView(data);
      ui.found = data.notes ?? [];
      toast('Cleaning set to match this record.');
      break;
    case 'analyze':
      setView(data);
      api.clicks().then((c) => (ui.clicks = c));
      for (const n of (data.notes ?? []) as string[]) toast(n);
      toast('Analysis done.');
      break;
    case 'export':
      ui.lastExport = data;
      ui.dialog = 'report';
      ui.status = `Exported and checked ${data.verified.length} file(s). Checksums in ${data.checksums}.`;
      api.projectGet().then(setView);
      break;
    case 'check': {
      ui.check = data;
      ui.dialog = 'check';
      const bad = (data.files as { ok: boolean }[]).filter((f) => !f.ok).length;
      ui.status = bad ? `${bad} of ${data.files.length} check(s) failed in ${data.path}.` : `All ${data.files.length} check(s) passed in ${data.path}.`;
      break;
    }
    case 'batch': {
      const d = data as { done: string[]; failed: string[] };
      toast(`Batch: ${d.done.length} album(s) exported${d.failed.length ? `, ${d.failed.length} failed` : ''}.`, d.failed.length > 0);
      for (const f of d.failed) toast(f, true);
      break;
    }
  }
}
