# Changes

2026.12.15 - v1.2.0 - UX overhaul / Backend overhaul / Export fixes

* Tracks play as captured by default: no fades at track edges, no leveling, nothing muted or turned down. A live recording runs straight through every track change
* Fades at track edges are a switch in the Split step; each track keeps its own fade times
* Leveling is off by default; switching it on in the Level step works as before. Changing the medium or applying a condition preset never switches it back on
* No automatic splitting anywhere: the Auto-split buttons, the split threshold and Split at program changes are gone. 8-track program changes are listed, with Boundary here for each one
* Cuts: select a stretch and press Delete, K or Ctrl+X to take it out. Export crossfades across it (20 ms), playback jumps over it, the Split step lists cuts with Put back, the timeline shows them hatched
* New FLAC writer: blocks sized by an exact bit count and capped at plain PCM, with simpler settings and then plain PCM as fallbacks, written to disk as it goes
* Every export is read back before it counts: each FLAC decoded in full by a second decoder (frame CRCs, length, frame sizes, MD5, every sample against what went in), written under a temporary name and renamed only once it passes, written again once if it fails. Raw WAVs compared with their source
* checksums.sha256 in every album folder, in sha256sum format, written after everything checked out
* Check files in the Export step and `runout check` read back old exports and checksum files
* Projects from older versions open with every setting they had and the controls showing them; fades and leveling switch off with a dialog saying so, and the old project.json is kept as project.v2.json (or v1)
* Project format version 3: a project-wide track fades setting
* Look and layout follow AUD_2_SBD: top bar with Undo, Redo, Save, New project, Open project; five big step buttons with a status line each and a tick once passed; Back and Next; a status bar with a progress bar; Play, Original and Cleaned, "Hear only what is removed" under the timeline
* Every slider has a number box beside it to type into, with the name in bold, as in AUD_2_SBD
* Stage controls stay on show when a stage is off, so Denoise's Smoothing (and every other value) can be seen and set
* Themes: System (new default, follows the desktop), Light and Dark with AUD_2_SBD's colors, plus Verdigris and the Kawaii pair. The timeline playhead, selection, boundaries and cuts follow the theme; before, the playhead and boundaries used a color no theme defined and did not show
* CLI: `--split`, `--level` and `--fades` ask for what used to happen by default; `--no-split` and `--no-level` are still accepted
* Releases: the Build AppImage workflow runs by hand on a release tag, uploads with `gh release upload --clobber` and sets the release notes from changes.md. Pushes and pull requests run a new Checks workflow
* New info file layout (`Runout report.txt`): an Artist / Album / Format / Lineage / Runtime header, then the tracklisting with each track's runtime, file SHA-256 and what was done to it, then Notes on how the export was made
* Format and Lineage fields in the Export dialog and the Export step (and `--format`, `--lineage` on the CLI), free text, left out of the info file when empty
* Added README.md sections, maintenance.md and this file

Reasons for changes: fading every track out to silence and back in, and leveling each track to its own target, made a live recording dip and jump at every track change. Auto-split was not wanted at all. There was no way to take a bad spot out. Smoothing could not be found while Denoise was off. Some exports came out damaged: on loud 24-bit material flacenc's estimate picked encodings many times bigger than PCM, some past what the file header can describe, which some players stop on and some stutter through, and a long loud export could run out of memory partway through writing the file. Nothing checked an export after writing it.
