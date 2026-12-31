# Maintenance

A check to run every couple of months. Nothing is pinned (no `Cargo.lock` or `package-lock.json` in the repo), so most of this is making sure the crates and npm packages Runout pulls in still behave the way the code expects.

## 1. Run the checks

1. Open the Actions tab and look at the last Checks run on main. If it is older than a month, re-run it so it runs against current packages.
2. If it fails, read which step:
   - **Engine tests, `vinyl_exports_match_the_goldens` or another regression test**: something changed what vinyl renders. NEVER REGENERATE THE GOLDENS. Find the crate that changed (the log's `Compiling` lines show versions) and the code that depends on it.
   - **Engine tests, `export_checks`**: the FLAC writer or the read-back check broke. `loud_24_bit_never_comes_out_bigger_than_pcm` failing means a flacenc release changed how frames come out; `engine/src/flac_write.rs` explains what it guards against. `the_check_catches_cut_off_damaged_and_padded_files` failing means claxon changed what it reports; `engine/src/verify.rs` is the place.
   - **Engine tests, `fixes`** (`engine/tests/fixes.rs`): one test per bug fixed before. Its name says which one came back.
   - **Engine tests, `record`** (`engine/tests/record.rs`): Match to this record on made-up records, where the speed, joins, balance and noise are known. If one fails after an update, a measurement drifted.
   - **Engine tests, `mono_record`** (`engine/tests/mono_record.rs`): a made-up voice on a mono record with dirt in its walls. If one fails after an update, either a mono record is not recognized any more or the voice loses its consonants.
   - **Engine tests, `import_tags`** (`engine/tests/import_tags.rs`): reading tags and what they fill in. If it fails after an update, look at lofty first.
   - **Engine tests, `every_theme_passes_wcag_aa`**: a color in `ui/src/styles.css` changed. Every text color has to reach 4.5:1 on every background.
   - **UI type check**: a Svelte or TypeScript release tightened something. Fix what it says.
   - **App tests**: the playback scheduler (`app/src/player.rs`), the IEC958 parser, or the tracklist lookup (`app/src/lookup.rs`), which is tested against a small server of its own. If the lookup test fails after an update, look at ureq.
   - **Smoke test**: `runout --self-test` prints which check failed and by how much.

## 2. Build a test release

1. Make a release with a throwaway tag like `v0.0.0-test` (mark it pre-release) and run the Build AppImage workflow on it. See "Making a release" in README.md.
2. Download the AppImage and run it. Open a project from before, check the dialog says what changed and the Level and Split steps show the project's settings. Play across a track change: no dip. Select a stretch, press Delete, play over it, Put back. Export, and check `sha256sum -c checksums.sha256` in the album folder passes. Run Check files on the same folder. Import a tagged file and check its title and number come along. Look up a tracklist. Record a minute from a real input, walk to the Clean step and press Shift+Space: the side has to show up. No test covers real capture hardware.
3. Delete the test release and its tag.

## 3. Check the runner image

The build and the checks run on `ubuntu-22.04` on purpose: an AppImage only starts on systems with a glibc at least as new as the one it was built on. That runner is in deprecated support until 17 April 2027. When it gets a retirement date, move `runs-on` in both workflows to `ubuntu-24.04`, and note in CHANGELOG.md and the README that the minimum glibc went up.

## 4. Check the FLAC crates

`flacenc` writes the FLACs and `claxon` reads them back. Read their changelogs on crates.io:

- If flacenc fixes its fixed-predictor order estimate (it assumes the Rice parameter can go past 14), the fallbacks in `flac_write.rs` just stop being used. Leave them in.
- flacenc refuses sample rates above 96 kHz, so `flac_write.rs` encodes those under a stand-in rate and writes the real one into the header after. If flacenc starts taking them, that can go.
- If flacenc changes its `BitSink` trait, `CappedSink` in `flac_write.rs` needs the same methods.
- claxon works out a frame's start as frame number times that frame's length, which is wrong for a short last frame, so `check_flac` skips that check on it. If claxon fixes that, the skip can go.

## 5. Updating

- Bump the version in `package.json`, `app/tauri.conf.json` and the three `Cargo.toml` files.
- Add an entry to CHANGELOG.md in the usual format, at the top. The release notes come from it.
- Make the release as in README.md.

## Where things live

- `engine/` has all the audio work and no UI. One feature per file for the newer parts: `flac_write.rs` (writing), `verify.rs` (reading back), `checksums.rs` (the sums file), `cuts.rs` (cuts), `export_names.rs` (which file each track goes to, decided before anything is written), `dsp/ticks.rs` (clicks that stand alone, as a hit played through RIAA), `groove_noise.rs` (bare groove to learn noise from), `rotation.rs` (platter speed and flips, from the warp), `channel_balance.rs` (balance, from the bass), `mono_record.rs` (is it mono, and how the two walls line up), `dsp/both_walls.rs` (what the two walls agree on), `low_end.rs` (is there any bass on it), `tune.rs` (Match to this record: runs those and sets the stages), `album_match.rs` (the same for a record in several files), `import_tags.rs` (what the tags of an imported file are used for).
- `cli/` is the headless `runout` command.
- `app/` is the Tauri shell: commands, playback, capture.
- `ui/` only draws and calls commands. Colors are tokens in `ui/src/styles.css`.
