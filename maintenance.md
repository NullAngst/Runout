# Maintenance

How to check Runout every couple of months.

Last checked: not yet

Nothing is pinned (no `Cargo.lock` or `package-lock.json` in the repo), so every build takes the newest crates and npm packages that fit. Most of this is making sure they still behave the way the code expects.

## What can go stale

* The crates and npm packages in the `Cargo.toml` files and `package.json`. If one changes, the build fails, or worse, it passes and Runout sounds different.
* `flacenc`, which writes the FLACs (`engine/src/flac_write.rs`), and `claxon`, which reads them back (`engine/src/verify.rs`). If either changes how it works, exports fail their check.
* The MusicBrainz lookup in `app/src/lookup.rs`. If their API or limits change, looking up a tracklist stops working. The rest of Runout works without it.
* The runner image `ubuntu-22.04` in both workflows. It is in deprecated support until 17 April 2027. When GitHub takes it away, nothing builds.
* The actions the workflows use (`actions/checkout`, `actions/setup-node`, `dtolnay/rust-toolchain`). If GitHub retires the version named there, the workflow stops at that step.

## Every couple of months

1. Run the checks against the current packages: on GitHub, go to Actions > Checks > Run workflow, and pick `main`. Every step should be green after about 15 minutes.
2. Look at the summary page of that run for warnings about the runner image or outdated actions. There should be none.
3. Look for new versions of [flacenc](https://crates.io/crates/flacenc) and [claxon](https://crates.io/crates/claxon). There should be none, or none that touch the points under "The FLAC crates" below.
4. Publish a throwaway release on GitHub with the tag `v0.0.0-rc1`, and tick Set as a pre-release. This tag needs no entry in `CHANGELOG.md`.
5. Run the Build AppImage workflow on that tag. It should end with an AppImage on the release.
6. Start that AppImage: `chmod +x Runout_*.AppImage && ./Runout_*.AppImage`. The window should come up with nothing blank or flickering.
7. Import a tagged file. Its title and number should come along.
8. Look up a tracklist (Ctrl+L). It should find a record you know is on MusicBrainz.
9. Record a minute from a real input, go to the Clean step and press Shift+Space. The side should show up. No test covers real capture hardware.
10. Open a project from an older version. A dialog should say what changed, and the Level and Split steps should show the project's settings.
11. Play across a track change. The level should not dip.
12. Select a stretch, press Delete, play over it, then press Put back. Playback should jump over the cut and play it again after.
13. Export, then go into the album folder and run `sha256sum -c checksums.sha256`. Every line should end in `OK`.
14. Run Check files in the Export step on the same folder. Every file should pass.
15. Delete the test release and its tag on GitHub.
16. Change the "Last checked" date at the top.

## If something is wrong

* `vinyl_exports_match_the_goldens` or another regression test fails: something changed what vinyl renders. NEVER REGENERATE THE GOLDENS. The log's `Compiling` lines show which versions were used, so find the crate that changed and fix the code that depends on it.
* `export_checks` fails: the FLAC writer or the read-back check broke. With `loud_24_bit_never_comes_out_bigger_than_pcm`, a flacenc release changed how frames come out, and `engine/src/flac_write.rs` explains what it guards against. With `the_check_catches_cut_off_damaged_and_padded_files`, claxon changed what it reports, so fix `engine/src/verify.rs`.
* `fixes` fails (`engine/tests/fixes.rs`): a bug that was fixed before came back. There is one test per bug, and its name says which one, so look at what changed around that part of the code.
* `record` fails (`engine/tests/record.rs`): a measurement of Match to this record drifted. The test uses made-up records where the speed, joins, balance and noise are known, so compare what it got with what it expected, and fix the file that measures it (see "Where things live").
* `mono_record` fails (`engine/tests/mono_record.rs`): either a mono record is not recognized any more, or the voice on it loses its consonants. Fix `engine/src/mono_record.rs` for the first and `engine/src/dsp/both_walls.rs` for the second.
* `import_tags` fails (`engine/tests/import_tags.rs`): tags are read or used differently. Look at `lofty` first, since that reads them.
* `every_theme_passes_wcag_aa` fails: a color in `ui/src/styles.css` changed. Pick one that reaches 4.5:1 on every background.
* The UI type check fails: a Svelte or TypeScript release tightened something. Fix what it says.
* The app tests fail: it is the playback scheduler (`app/src/player.rs`), the IEC958 parser, or the tracklist lookup (`app/src/lookup.rs`), which is tested against a small server of its own. For the lookup, look at `ureq` first.
* The smoke test fails: `runout --self-test` prints which check failed and by how much. Start with the stage it names.
* A warning about the runner image: move `runs-on` in both workflows to `ubuntu-24.04`, and say in `CHANGELOG.md` and the README that the minimum glibc went up. The workflows stay on the oldest image on purpose, since an AppImage only starts on systems with a glibc at least as new as the one it was built on.
* A warning about an outdated action: change its version in both workflows to the newest one on its GitHub page.
* The build stops with "has no entry for": the version in `CHANGELOG.md` and the tag are not the same. Fix the header, then delete the release and its tag and make them again, since the build reads the file as it was at the tag.
* The window is blank or flickers: WebKitGTK changed how it draws. See "Wayland and AMD" in the README.

### The FLAC crates

* If flacenc fixes its fixed-predictor order estimate (it assumes the Rice parameter can go past 14), the fallbacks in `flac_write.rs` just stop being used. Leave them in.
* flacenc refuses sample rates above 96 kHz, so `flac_write.rs` encodes those under a stand-in rate and writes the real one into the header after. If flacenc starts taking them, that can go.
* If flacenc changes its `BitSink` trait, `CappedSink` in `flac_write.rs` needs the same methods.
* claxon works out a frame's start as frame number times that frame's length, which is wrong for a short last frame, so `check_flac` skips that check on it. If claxon fixes that, the skip can go.

## When you change something

1. Run the engine tests: `cargo test --release -p runout-engine`
2. Get the npm packages, if you have not yet: `npm install`
3. Run the UI type check: `npm run check`
4. Build the UI: `npm run build`
5. Run the app tests, which need the built UI: `cargo test --release -p runout-app`
6. Run the self-test: `cargo run --release -p runout -- --self-test`
7. Add an entry to `CHANGELOG.md`, following [Better Changelogs](https://github.com/NullAngst/Better_Changelogs).
8. If it is a release, follow "Making a release" in the README.

## Where things live

* `engine/` has all the audio work and no UI. One feature per file for the newer parts: `flac_write.rs` (writing), `verify.rs` (reading back), `checksums.rs` (the sums file), `cuts.rs` (cuts), `export_names.rs` (which file each track goes to, decided before anything is written), `dsp/ticks.rs` (clicks that stand alone, as a hit played through RIAA), `groove_noise.rs` (bare groove to learn noise from), `rotation.rs` (platter speed and flips, from the warp), `channel_balance.rs` (balance, from the bass), `mono_record.rs` (is it mono, and how the two walls line up), `dsp/both_walls.rs` (what the two walls agree on), `low_end.rs` (is there any bass on it), `tune.rs` (Match to this record: runs those and sets the stages), `album_match.rs` (the same for a record in several files), `import_tags.rs` (what the tags of an imported file are used for).
* `cli/` is the headless `runout` command.
* `app/` is the Tauri shell: commands, playback, capture.
* `ui/` only draws and calls commands. Colors are tokens in `ui/src/styles.css`.
