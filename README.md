# Runout

Runout is an offline Linux desktop app that takes records, tapes and digital sources from raw capture to clean, level-matched, tagged FLAC files, for one person at a desk with a turntable, a tape deck or a DAT machine.

Capture or import, split into tracks, clean, level if you want it, export. Click and crackle repair, hiss reduction, hum and rumble removal, wow and flutter correction, azimuth alignment, dropout repair, noise reduction decoding, bit-perfect digital capture, loudness matching and tagging. It is non-destructive: source audio is never touched, the project stores settings, and audio is rendered on playback and on export. It is a restoration tool. It is not a DAW.

It ships as an AppImage, built by GitHub Actions. There is also a headless `runout` command for batch work and for CI.

## What you need

* Linux with a glibc at least as new as Ubuntu 22.04's, which covers any current Kubuntu, openSUSE, Fedora or Arch.
* About 90 MB for the AppImage. It's that big because it bundles WebKitGTK.
* Something to clean up: a USB turntable, a deck on a line input, a DAT machine or MiniDisc deck on an S/PDIF input, or files you already have.

## Install

1. Download `Runout_*.AppImage` from the [Releases page](https://github.com/NullAngst/Runout/releases).
2. Make it executable, since a download never is: `chmod +x Runout_*.AppImage`
3. Start it: `./Runout_*.AppImage`

Now Runout is running and ready for your first project. If you would rather build it yourself, see [Building from source](#building-from-source).

## Using it

1. Create a project. Pick the medium (the last one you used is already picked), then the condition and the deck if you have one. The project is a `Name.runout/` folder under `~/Music/Runout/Projects/`, holding `project.json` and the captures.

   DO NOT MOVE OR RENAME ANYTHING INSIDE THE `.runout` FOLDER BY HAND. The project points at `captures/Side A.wav` and friends by path; break that and those sides open with no audio, with a message naming them. Put the files back and open the project again. Moving the whole `.runout` folder is fine.
2. **Capture/Import.** Pick your input. My AT-LP120XUSB shows up as a USB Audio device and my Onkyo cassette deck goes into a line input over RCA; the app remembers the device per capture path. It depends on your setup. If the picked input is unplugged, recording refuses to start instead of taking whatever input is left. Press **Capture level check** (C), play the loudest part for 20 seconds, and read the headroom. Then **Record Side A** (Ctrl+R), flip, record Side B. The record button follows the medium's naming: Side A/B, Program 1 to 4, Reel 1, Tape. Shift+Space stops a recording from any step.
3. **Split.** Each side arrives as one track, and so does a complete capture. Press M where a song ends while listening. **Look up tracklist** (Ctrl+L) if MusicBrainz knows the release. Select anything you want gone and press Delete to cut it.
4. **Clean.** Press **Analyze** (Ctrl+Enter). That fills the click and dropout maps, measures the wow and azimuth curves when those stages are on, and fills the loudness numbers. Listen, flip A/B (A), and check Listen to removed (R). Use `[` and `]` to hop between events.
5. **Level.** Off unless you switch it on. Analyze again if you changed settings.
6. **Export** (Ctrl+E). Albums and mixtapes need every title filled in before export starts. Recordings name untitled parts Part 1, Part 2 and so on. Every file is read back and checked, and `checksums.sha256` is written next to them.

### Projects from older versions

Open them with Open project (Ctrl+O), the same as any other. Everything they had comes in and the controls show it: tracks, titles, cleaning settings, repairs, the noise profile, export settings. Two things change to the new defaults, and a dialog says so: fades at track edges go off (each track keeps its fade times in case you switch them back on) and leveling goes off (its mode and target stay). The project file as it was is kept as `project.v2.json` (or `v1`) in the project folder before anything is saved over it. Then export again: the new export is read back and checked, with a checksums file.

Press `?` in the app for every keyboard shortcut.

The spectrogram matters more than it looks: clicks show as vertical lines and hum as a flat horizontal one. To fix a scratch the declicker missed, drag across it on the waveform (or paint the band on the spectrogram) and press X.

## What it does

**Input.** Record straight from the source with auto-stop at the end (the run-out groove, the end of the tape, or digital silence), import WAV, FLAC, AIFF, OGG or MP3 files (one per side, or the whole release in one file as a complete capture), or import a folder of tracks that are already split. Files with tags bring their titles, numbers, artist, album, year and genre along, and only fill in what is still empty. Folder import reads disc and track tags, falls back to natural filename order (`2 - Song.flac` before `10 - Song.flac`), treats subfolders like `Disc 1` as discs, and asks whether the files are Raw or already Cleaned. A capture that passes 4 GB switches to RF64 on its own, so a long reel at 96 kHz never hits the WAV size limit.

**Split.** Nothing splits by itself, ever. A capture or an import arrives as one track per side (or program, reel, tape; a complete capture is one track), and you put the boundaries in: press M while listening to drop one at the playhead, select a stretch and press T, drag boundaries, merge and delete tracks. There is no auto-split button. Track edges play as captured: no fade, no mute, so a live recording runs straight through every track change. Fades at track edges are an option in the Split step (50 ms in, 500 ms out to start with, per track after that). A tracklist lookup on MusicBrainz fills in titles, filtered by the medium's format, and can snap boundaries to the track lengths. Files that came with tags do not need it.

**Cut.** Select a stretch on the waveform and press Delete (or K, or Ctrl+X) to take it out: a cough, a dropout, a bad splice, a tuning break. Export removes it with a 20 ms crossfade and playback jumps over it. Cuts are listed in the Split step, where Put back undoes one, and they show hatched on the timeline.

**Clean.** A fixed chain, in this order, because the order is part of the result. The medium decides which stages show; vinyl hides the tape stages.

1. DC offset removal (always on, analog only)
2. Speed and pitch, plus wow and flutter (rpm, cm/s or ips; a deck's speed error, a reference tone or a known track length; wow tracked from recorded hum or a test tone)
3. Azimuth, static or tracked (tape, and the two walls of a mono record)
4. Channel mode: stereo, mono sum, one channel, best channel auto, or both walls for mono records
5. Playback EQ correction (cassette 120 and 70 us, reel NAB and IEC, 78 curves, custom)
6. DNR: noise reduction decode, B-type or dbx II (tape)
7. Rumble filter, called High-pass for tape. For records it can also fold the deep bass to mono, where only warp and rumble differ between the channels
8. Hum and buzz (50, 60 or 59.94 Hz and harmonics, detected automatically)
9. Dropout repair (tape)
10. Declick (looks for a stylus hitting dirt, as the RIAA curve plays it, against what the music and the other channel predict; subtracts the click and leaves guitars, drums and applause alone)
11. Decrackle (for dense tiny ticks; leaves alone what is in both channels alike, like a voice in the middle)
12. Manual repair (select a region, or paint a band on the spectrogram)
13. Declip (off unless clipping is found)
14. Denoise (spectral subtraction, profile learned from bare groove or a stretch of plain hiss; off when there is none)
15. Band limit (the medium's real bandwidth, so the hiss above it goes)
16. Channel tools (balance, swap, and azimuth for vinyl)
17. EQ (shelves plus parametric bands)
18. Leveling and limiter (always last)

Digital media get their own short chain: error repair, de-emphasis, manual repair, leveling. With every stage off, the export is bit-identical to what came off the S/PDIF input.

**Match to this record** measures a record and sets these stages from what is there; see Record notes. Every stage has an Auto button where one makes sense. Any track can get its own settings. A/B switches between original and processed at the same playhead, and Listen to removed plays only what the chain took out. If you hear music in it, a setting is too aggressive.

**Level.** Off by default: every track plays and exports at its captured level, with no gain and no limiter. Switch it on in the Level step and each track is measured in LUFS (ITU-R BS.1770), gained to a target (-14 LUFS to start with) and run through a 4x oversampled true-peak limiter with a hard ceiling (-1.0 dBTP). The limiter may take at most 3 dB off a peak by default; a track that needs more stops short of the target instead of getting squashed, and the report flags it. Track mode or album mode. In album mode every track gets the same gain, as much as the tallest peak on the album allows. For a live recording, that is the one that keeps the crowd at the same level from song to song. A mono file counts on both speakers, since it plays on both.

**Export.** Tagged FLAC per track into `~/Music/Runout`, laid out by the project's kind:

| Kind | For | Path |
|---|---|---|
| Album | Commercial releases, every vinyl project | `{artist}/{album artist} - {album}/{track:02}. {title}.flac` |
| Mixtape | Compilations, radio rips, mixes | `Mixtapes/{title}/{track:02}. {artist} - {title}.flac` |
| Recording | Dictation, family tapes, airchecks, lectures | `Recordings/{date} {title}/{part:02}. {title}.flac` |

Vinyl is 16-bit with TPDF dither by default, tape is 24-bit, digital keeps the source's word length. The untouched raw capture of each side goes in `Raw/` as WAV. Two tracks that would get the same file name both get written, the second with the disc or a number added, and an export never writes over the files it reads from. Cover art is embedded and saved as `cover.jpg`. Files get a `MEDIA` tag (Vinyl, Cassette, Reel-to-reel, DAT and so on) and, where they say something, `RUNOUT_MEDIUM`, `RUNOUT_SPEED`, `RUNOUT_NR` and `RUNOUT_DECK`. An info file, `Runout report.txt`, goes with them, laid out like this:

```
======================================================================
                   The Band - Live at the Hall 1979
======================================================================

Artist...............: The Band
Album................: Live at the Hall 1979
Format...............: 4LP 180G Black Vinyl
Lineage..............: Technics SL-1200 -> AT-OC9 -> RME ADI-2 -> Runout -> FLAC
Runtime..............: 01:12:09

======================================================================
                             Tracklisting
======================================================================

01. Opening - 4:21
  SHA256: 36cabb56c6e0ed312dac42e917ba6fd09e6b63649d620538492fda4f890fb0e7
  Chain: rumble 20 Hz 24 dB/oct, declick 13.0 dB/2.0 ms, decrackle 10.5 dB, denoise 6.0 dB, smoothing 50%
  Clicks repaired: 12, crackle ticks: 2
  Noise floor: -29.5 -> -29.6 dBFS (0.1 dB lower)
  Loudness: -20.5 LUFS -> -20.5 LUFS (gain +0.0 dB), LRA 2.0 LU
  True peak: -16.96 dBTP -> -16.96 dBTP, limiter at most 0.0 dB
```

Artist and Album come from the export fields. Format and Lineage are free text you fill in the Export dialog (or the Export step): `6LP`, `4LP 180G Black Vinyl`, a Discogs link, whatever says what it is. Each is left out when empty. Every track gets its file's SHA-256, the same one `checksums.sha256` holds, and tape stages, cuts and limiter notes add their own lines when they did something. A Notes section after the tracklisting says how the export was made: medium, leveling, output format, track edges, verification. A `preset.json` beside it records the medium, condition and deck the export used. After export, every file is measured again; with leveling on, anything over the ceiling is re-rendered with a lower ceiling.

**Export verification.** Every exported file is read back and checked before it counts. A FLAC is written under a temporary name, tagged, then decoded start to finish by claxon, a second FLAC decoder separate from the encoder: every frame header CRC and frame CRC, the length STREAMINFO declares, the frame sizes, the MD5 of the audio, and every decoded sample against the samples that went in. Only a file that passes gets its real name; one that fails is written again from scratch, and if it fails twice the export stops with the reason. Raw WAVs are compared byte for byte with the capture they were copied from. Last, `checksums.sha256` goes in the album folder, covering every file the export wrote, so `sha256sum -c checksums.sha256` from that folder (or Check files in the Export step, or `runout check`) proves nothing changed later.

The check is there because versions before v1.2.0 could write a damaged FLAC. The encoder picked how to compress each block from an estimate that falls apart on loud 24-bit material, so some blocks came out many times bigger than plain PCM, sometimes too big for the size field in the file header. Some players stop halfway through a file like that, some stutter, some play it fine. A long loud 24-bit export could also run the machine out of memory partway through writing. Frames are now sized by an exact count and capped at plain PCM, and the check above catches anything else. Check files reads back old exports too, so you can find the bad ones.

**Extras.** Batch mode for folders, condition presets per medium (Clean modern pressing, Light wear, Played-to-death 70s LP for records, Clean, Worn and Rough for tape, plus your own), deck profiles, a 20-second capture level check, themes, the headless CLI, the before/after report, and crash recovery (autosave every 30 seconds, and a capture in progress is recovered up to the last second written).

The app never touches the network unless you press Look up tracklist.

## Media

Every project has one medium, picked when you create it and changeable later with the Medium button (Ctrl+M). The medium decides the capture path, how speed is expressed, which stages show in the Clean panel, the side naming and the export kind. Projects from before the media expansion open as Vinyl LP. Changing the medium never switches leveling back on.

| Family | Media |
|---|---|
| Vinyl | LP 33 1/3, Complete Capture, Single 45, Mono LP, 78 rpm |
| Cassette | Type I, Type II / IV, Spoken word, Microcassette |
| Cartridge | 8-track |
| Reel | 1/4" half-track, 1/4" quarter-track, full-track mono |
| Video | VHS / Beta Hi-Fi, VHS linear track, LaserDisc analog |
| Digital | DAT, MiniDisc, DCC |
| Generic | Analog line-in, Digital S/PDIF |

The generic presets cover the rest: wire recordings, dictation belts, radio airchecks, anything with a line out.

Settings come in three layers, applied in this order:

1. **Medium preset**: what the thing is. Sets the stages, their defaults and everything above.
2. **Condition preset**: how worn it is. Records and tapes each have their own list. A record gets measured on import whichever one you pick.
3. **Deck profile**: what your playback machine does wrong. Speed error, azimuth offset, balance and a little EQ, applied to every side you play on it.

Every field of a medium is editable in the Medium dialog's Parameters tab. Save as preset keeps your version under `~/.config/runout/media/`, and Reset to base goes back to the built-in one. Changing the medium keeps your captures, tracks and manual repairs.

Deck profiles live in Settings. Measure fills one in from the open project: capture a test tape with tones if you have one, otherwise a tape or record you know well, press Analyze, then Measure.

### Tape notes

* **Noise reduction.** Switch the deck's own NR off, capture the tape undecoded, then switch DNR on in Runout, since plenty of decks decode badly: misaligned heads, drifted calibration, tired chips. The raw stays encoded, so you can redo the decode with other settings any time and A/B it. B-type targets tapes recorded with Dolby B. It is a model of B-type behavior built from the published encode curves, not the original circuit. It needs the tape's reference level in dBFS: Auto reads it from a level tone at the head of the tape, otherwise you type it in. A 2 dB miscalibration is audible as dull or spitty treble. dbx II needs no calibration.
* **Wow and flutter** needs a stable reference recorded on the tape: mains hum that got onto it when it was made, or a test tone. Without one it does nothing and says so. Hum from your own capture chain is rock steady and useless as a reference; Runout spots that and tells you. With a 3150 Hz tone it also reports weighted wow and flutter. The weighting follows IEC 60386 approximately, so treat it as a close reading, not a lab certificate.
* **Speed.** A deck profile, a reference tone at the head of the tape, or a known length (select a track, type `3:41` under Known length) all set the same speed trim.
* **8-track.** Press Find program changes in the Split step. It lists them and splits nothing: put a boundary at each one you want with Boundary here. When a song runs through a change, Join puts the halves back together with a short crossfade.
* **Overlays.** Speed, azimuth and dropout maps show under the waveform once Analyze has run; toggle them in the timeline header. `[` and `]` hop between every event in view: clicks, dropouts, errors, program changes, flips.

### Record notes

* **Complete capture.** I record a whole release in Audacity, cut the gaps at the flips and record changes, and import one big file. For that, pick Complete Capture - Vinyl as the medium, or press **Complete capture** in the Import section. Nothing gets called Side A, it arrives as one track, and the info file takes the speed off the record. The next new project starts out the same way.
* **Match to this record** sets the stages by measuring instead of guessing. It runs by itself on the first raw capture or import of a new vinyl project, unless you changed the settings first or picked a condition you saved yourself. The conditions that come with Runout do not stop it: they say how worn the record looks, and it still gets measured. The button in the Clean step runs it any time. It lists what it found, and everything it sets is yours to change after. When a record comes in several files, like a folder of songs, it measures all of them and goes by what most of them say, since one song is not the record. That takes a few seconds per song.
  * *Speed.* No record is perfectly flat, and the warp repeats once per turn, so it says how fast the platter ran. It is only reported. Auto on the Speed card corrects it, since that means resampling. A very flat record gives no reading.
  * *Mono records.* When both channels hold the same sound, it is a mono recording, and it gets read from both walls of the groove. See below.
  * *Balance.* Records are cut with deep bass in the middle, so a level difference there comes from the cartridge or the preamp.
  * *Surface noise.* Learned from bare groove: a lead-in, a run-out, or a gap of 0.15 s or more anywhere, far below the music and holding still. A fade or a quiet intro does not count, and neither does an audience, which has next to nothing at 10 kHz. A live record cut tight has none, and then Denoise stays off, because learning from the audience takes the audience out of everything. If you know where there is some, select it and press Learn. How much Denoise takes off depends on how loud the noise ends up: a quiet record gets turned up, by leveling or at the amp, and its noise with it. Next to a voice alone it is easier to hear than under a band, so there it goes on sooner.
  * *Rumble.* When there is nothing recorded under 50 Hz, like on spoken word, the rumble filter goes up from 20 to 45 Hz.
  * *Clicks.* Declick is set to spare the music. Decrackle only goes on for a record that crackles all the way through, in one channel or the other. Sharp edges in both at once are a synth or a drum.
* **Declick, Stand out by.** How far a click has to stand above what is around it, 4 dB to start with. The louder a click is, the further it has to stand out over the noise, since real ones get rarer the louder they are and loud guitars do not. A jump in both channels at once is usually a drum: in the middle of loud music it has to stand out twice as far, and when both go the same way, eight times. A hit that sets something ringing is left alone, since a snap or a pluck does that and dirt does not. The price: a small click right under a loud guitar is left in, where it is also hardest to hear. Lower it for more, or set it to 0 to repair every edge like older versions did. AT 0 IT TAKES THE TOP OFF DRUMS AND CONSONANTS. If Hear only what is removed plays music, turn it up.
* **Declick, Only what goes past 17 kHz.** Dirt hits the stylus long after the recording was made, so its click goes all the way up. A clap or a pick stops where the recording stops, often around 16 kHz. With this on, Declick leaves alone what stops short, and Stand out by can come down to 3 dB. It only works when your cartridge gets that far: Match to this record checks the clicks and turns it on if they do. LEAVE IT OFF WITH A CARTRIDGE THAT ROLLS OFF SOONER, or real clicks stay in.
* **Flips.** Every side has a warp of its own, so where the pattern changes, the record was turned over or changed. Those spots are marked on the timeline and listed in the Split step. They split nothing. Needs about 8 turns of each side, and sides warped enough to tell apart.
* **Mono records, both walls.** A mono record has the same sound in both walls of the groove, and most clicks hit only one of them. So Runout goes through it spot by spot and takes out of the sum whatever moves along with the difference between the channels. Where the left wall is dirty, the right one is what you hear, and the other way around. Nothing that is in both can get lost. Declick and Decrackle ask both walls too: a T or a K starts as sharp as a click, but it is in both alike, so it stays. Match to this record turns this on when it finds a mono recording, on any vinyl medium, and Auto on the Channel mode card does the same. It also lines the walls up first, since a cartridge that sits a hair crooked hears one of them some microseconds late, and that drifts as the arm swings in. The export is a mono file. DO NOT PICK IT FOR A STEREO RECORD: what differs between the channels is music there, and it takes that out. Dirt that hits both walls the same way stays in, and so does distortion from wear.
* **Mono LP** as a medium starts with the plain sum of the channels, which cancels the vertical noise a mono groove cannot carry. Match to this record switches it to both walls. Best channel auto is there for a record with one worn wall.
* **78s need a wider stylus than LPs.** A 78 played with an LP stylus rides the groove bottom and sounds awful no matter what the software does. The 78 preset offers 78.26, 77.92, 78 and 80 rpm plus custom, heavier declick and decrackle, best channel mono, the band limit on, and playback EQ correction from RIAA to the record's own curve.

### S/PDIF and bit-perfect capture

Digital media capture through the ALSA hw device directly, bypassing PipeWire and PulseAudio, so nothing resamples or adjusts volume on the way in. The hw device is exclusive: close anything else using the card first, or the capture refuses to start and says so. During capture, the bit-perfect light stays green while every sample is a clean 16-bit value; if the low bits of a 24-bit stream carry data, something between the source and the input changed the samples, and the light goes to the warning color. When the card exposes the IEC958 channel status, Runout reads the sample rate and the emphasis flag from it, and switches de-emphasis on when the source says it was pre-emphasized. `runout verify` runs the same check on a file.

## Themes

The look follows AUD_2_SBD: a top bar with Undo, Redo, Save, New project and Open project, the five steps as big buttons with a line each saying where they stand, Back and Next at the bottom, a status line with a progress bar, Play with Original and Cleaned and "Hear only what is removed" under the timeline, and every setting as a slider with a number box you can type into.

Themes: System (the default: Light or Dark, following the desktop), Light, Dark, Verdigris (the palette Runout had before), Kawaii Light and Kawaii Dark. Light and Dark use AUD_2_SBD's colors: neutral greys, a blue highlight, a blue waveform, a red playhead and amber selections and boundaries. Pick one in Settings (Ctrl+,). It switches live and is remembered; settings saved by an older version with Verdigris, the old default, move to System once. Themes change colors, corner radius and fonts only, never the layout. The Kawaii themes use Nunito, bundled with its OFL licence in `ui/src/assets/fonts/`, since the app works offline. Every text and background pair passes WCAG AA, checked by a test.

## The command line

The AppImage is the app. The `runout` command is built from the same engine:

```
cargo build --release -p runout
./target/release/runout --help
```

Some examples:

```
# the CI smoke test: vinyl, tape and digital chains on generated signals
runout --self-test

# a whole release in one file: measure the record, set the stages from that
runout process --medium vinyl-complete --preset auto live_album.flac

# a folder of tagged songs off one record: measure all of them, set the stages from that
runout process --preset auto ~/Music/Rips/Album/

# one folder of old rips, worn record settings, used as they are: nothing is measured, and Declick
# repairs every sharp edge. For anything with drums or a voice, auto is the better pick
runout process --preset worn-70s ~/Music/Old/Album/

# a folder of album folders, one export each; albums without tags are named after their folder
runout process --batch --preset light-wear ~/Music/Old/

# already cleaned rips: no restoration, no leveling, new tags only, audio bit for bit
runout process --cleaned ~/Music/Old/Album/

# two sides recorded elsewhere, split on silence, leveled to -14 LUFS, faded at the edges
runout process --split --level --fades --artist "Artist" --album "Album" --year 1979 side_a.wav side_b.wav

# a Type II cassette played on a profiled deck, one track per side, as captured
runout process --medium cassette-type-ii --deck onkyo --preset cassette-worn side_a.wav side_b.wav

# read back every FLAC under a folder, and check its checksums file
runout check ~/Music/Runout/Artist/

# was this DAT capture bit-perfect?
runout verify dat_tape.wav

runout analyze side_a.wav
runout presets
runout media
```

Like the app, the CLI plays everything as captured: no splitting, no leveling, no fades. `--split`, `--level` and `--fades` ask for each one. Exports go to `~/Music/Runout` unless you pass `--out`, and every export is read back and checked the same way the app's is.

## Building from source

### Prerequisites

* Rust, latest stable (rustup is easiest)
* Node.js, current LTS
* The WebKitGTK 4.1 and ALSA development packages

### Steps

1. Install the system packages. I use apt, so in my case:

   ```
   sudo apt install libwebkit2gtk-4.1-dev libasound2-dev librsvg2-dev patchelf build-essential file
   ```

   It depends on your system. On openSUSE it's roughly `sudo zypper in webkit2gtk3-devel alsa-devel librsvg-devel libopenssl-devel file` plus `sudo zypper in -t pattern devel_basis`; check Tauri's Linux prerequisites page for your distro's names.

2. Clone the repo and go into it:

   ```
   git clone https://github.com/NullAngst/Runout.git
   cd Runout
   ```

3. Install the npm packages, since the UI and the Tauri CLI come from npm:

   ```
   npm install
   ```

4. Run the engine tests, which check the DSP against the reference clips in `tests/`, vinyl against the goldens in `engine/tests/golden/`, the media checks, and export verification:

   ```
   cargo test --release -p runout-engine
   ```

5. Build the AppImage:

   ```
   npm run tauri build -- --bundles appimage
   ```

   It lands in `target/release/bundle/appimage/`.

5.5. For working on the UI, `npm run tauri dev` runs the app with live reload instead.

6. Run the app tests and the self-test, since the app tests need the UI built in step 5:

   ```
   cargo test --release -p runout-app
   ./target/release/runout --self-test
   ```

Now the AppImage is built, vinyl renders bit for bit as it did before the media expansion, the tape and digital chains pass their checks, and everything is working as it should be. Tinker as you see fit.

### The vinyl goldens

`engine/tests/golden/` holds what Runout did to vinyl before the media expansion: export hashes, tags, report numbers and self-test values, recorded once from the unmodified code. The regression tests check every build against them. Splitting, leveling and track fades were on by default when they were recorded and are opt-in now, so the test asks for them explicitly; the audio still has to come out bit for bit the same.

NEVER REGENERATE THE GOLDENS. If a vinyl golden fails, the code is wrong, not the golden. Regenerating them from changed code makes the no-regression test prove nothing.

## Making a release

Nothing builds or releases on a push or a tag push. Pushes to main and pull requests only run the checks in `.github/workflows/checks.yml` (engine tests, the UI type check, app tests and the self-test).

1. Add an entry for the release at the top of `CHANGELOG.md`, following [Better Changelogs](https://github.com/NullAngst/Better_Changelogs). THE VERSION HAS TO BE WRITTEN EXACTLY LIKE THE TAG, since the build looks it up:

   ```
   ## 2027.02.01 - v1.9.0 - What is new - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.9.0)
   ```

1.5. If nothing changed since the newest entry and it has no version, put the version and the link in that one instead. Leave its date alone.

2. Bump the version in `package.json`, `app/tauri.conf.json` and the three `Cargo.toml` files (engine, app, cli), so builds from source say it too. The workflow sets it from the tag either way.
3. On GitHub, go to Releases and press Draft a new release.
4. Under Choose a tag, type the tag, like `v1.9.0`, and pick Create new tag on publish.
5. For the title, use the header without the date and the link: `v1.9.0 - What is new`.
6. For a test release, with a tag like `v1.9.0-rc1`, tick Set as a pre-release.
7. Publish it. The notes can stay empty, since the build fills them in.
8. Go to Actions and click the Build AppImage workflow.
9. Press Run workflow, pick the tag you just made under "Use workflow from", and run it.

Now the release has the AppImage and its notes: the entry for that version, and every entry below it down to the previous full release. To see them before you publish, run `bash tools/release_notes.sh v1.9.0`.

The workflow in `.github/workflows/build.yml` stops with a clear message if it was run on a branch instead of a tag, if no release exists for that tag yet, or if `CHANGELOG.md` has no entry for it. Otherwise it sets the version from the tag, installs the build packages, runs the engine tests, builds the AppImage, runs the app tests and `runout --self-test`, attaches the AppImage to that release with `gh release upload --clobber` (so running it again on the same tag replaces the file), and sets the release notes.

It builds on `ubuntu-22.04`, the oldest runner GitHub still offers, since the AppImage only runs where glibc is at least as new as the build machine's. That runner is in deprecated support until 17 April 2027. After that, change `runs-on` to `ubuntu-24.04`.

Nothing is pinned. There is no `Cargo.lock` or `package-lock.json` in the repo, so every build resolves the newest versions that fit the ranges in `Cargo.toml` and `package.json`. You always ship current libraries. The cost: an upstream release that breaks something shows up as a failed build, or worse, a passing build with a behavior change. The engine tests, the goldens and the self-test exist to catch the second case.

## Notes and known limits

* **Wayland and AMD.** On Linux, Tauri draws through WebKitGTK, which has a history of blank or flickering windows on some AMD and Wayland setups. The app sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` at startup, the known workaround, and all heavy drawing (waveform, spectrogram, overlays) happens in Rust, so the web view only shows pictures. KDE Plasma on Wayland is the primary test target. If WebKitGTK still proves unworkable, the plan is to swap the UI layer for Slint and keep the engine.
* **Real-time preview.** Playback renders the whole chain in 1 second blocks ahead of the playhead on all cores. Change a setting and it re-renders from the playhead; you hear the change within about a quarter second. The self-test measures the vinyl chain at about 29x real time and the full tape chain (wow, azimuth, NR decode, dropouts) at about 20x at 96 kHz, both on 2 threads, so a 16-thread desktop has plenty of headroom. If rendering ever falls behind, playback pauses with a warning instead of stuttering.
* **Wow and azimuth curves come from Analyze** and are stored in the project's `analysis/` folder. Preview only applies them. If those files go missing, the project still opens and Analyze rebuilds them.
* **Leveling in preview**, when it is on, uses the gains from the last Analyze. Until you analyze, preview plays at unity gain with the limiter on, and the track list marks tracks that are stale.
* **Folder imports start with no fade times**, since those files are already trimmed and fading them would clip gapless albums. With track fades switched on, set them per track if you want them.
* **MusicBrainz says 503** when its servers are full, or when more than one request per second comes from your internet address. Everything on your network counts: Picard, Jellyfin, whichever else uses it. Runout waits and asks four times over about 15 seconds. If it is still busy, give it a minute.
* **Cuts in preview** jump straight over the cut; export crossfades across it, so the export is the smoother of the two.
* **Very loud 24-bit blocks** that FLAC's predictors cannot shrink are stored as plain PCM inside the FLAC. The report says how many frames that was. The file is still a normal, valid FLAC.
* **Cleaned imports and digital captures pass through bit for bit**: no DC filter, no fades, no dither. Turning any stage on for that file brings the full path back.
* **Sample rates above 96 kHz** export as FLAC at that rate, and the `flac` tool reads them back fine. Some players do not go that high; set the export rate to 96 or 48 kHz for those.
* **Dropouts longer than the repair limit** (300 ms by default) are flagged, not repaired. Short ones are rebuilt; longer ones get their level back but not their lost treble.
* **Print-through** has no automatic stage. Select the echo and use a manual repair.
* **Album mode loudness** is the duration-weighted energy mean of the tracks' integrated loudness, which stays within a fraction of a LU of a gated whole-album measurement and can be recomputed from stored numbers.
* **The spectrogram shows the original audio**, since that's where you hunt for the scratch to repair. Judge the result by ear with A/B.
* **FLAC encoding** uses flacenc's default settings with 4096-sample blocks. flacenc has no numbered levels; on the test material its files came out about 1% smaller than ffmpeg's level 5, so "level 5 or better" is fair.
* **Speed and wow correction** use the engine's own windowed-sinc interpolator rather than rubato, because preview blocks need to read the source at exact absolute positions.
* **Playback EQ curves** are built from analog time constants as first-order sections matched at DC and a reference frequency, which tracks the analog curve closer than a plain bilinear transform near the top of the band. The 78 curves come from a cited table, named in `engine/src/dsp/tape_eq.rs`.
* **Off-center pressing correction** is not in yet. Match to this record sees the once-per-turn pattern, but not how far the pitch swings with it.
* **Declick does not find everything.** In loud passages it gets about six in seven clicks that reach -12 dBFS, four in five at -18 and seven in ten at -24. In quiet passages, four in five at -36 and about half at -48. In a solid wall of distorted guitars it is six in ten at -24. Those are counts of clicks put in on purpose, at known levels, with the shape a stylus gives them, and with the check for 17 kHz on.

## Layout

```
engine/   all DSP, the media and project model, file I/O, export and its read-back check (one crate, shared)
cli/      the headless runout command
app/      the Tauri shell: commands, playback, capture (analog and S/PDIF), MusicBrainz lookup
ui/       the Svelte front end and its themes
tests/    short reference clips: synthetic clicks and hum on a sine sweep
tools/    the script that takes the release notes from CHANGELOG.md
```

Regenerate the reference clips with `runout gen-test-clips tests`. It also writes `tape_clip.wav`, the 96 kHz tape signal the self-test builds in memory (wow, azimuth error, B-type encoding, dropouts), for listening to or trying the tape stages by hand.

## More

* [CHANGELOG.md](CHANGELOG.md): what changed in each update
* [maintenance.md](maintenance.md): what to check every couple of months
* [docs/media-expansion.md](docs/media-expansion.md): how support for tapes and digital sources was built, and where it differs from the plan

## License

GPL-3.0. The full text is in [LICENSE](LICENSE). Nunito is under the SIL Open Font License; see `ui/src/assets/fonts/OFL.txt`.
