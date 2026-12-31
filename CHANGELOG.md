# Changelog

Format: [Better Changelogs](https://github.com/NullAngst/Better_Changelogs)

## 2026.12.31 - Changelog, README and maintenance guide follow Better Changelogs

* Added entries for V0.1.0, V1.0.0, V1.1.0 and the updates on 2026.10.23 and 2026.12.14, which had none. They are written from what changed in the code.
* Added `tools/release_notes.sh`, which prints the release notes for a tag from this file. The build uses it.
* Added a Run workflow button to the Checks workflow, since GitHub does not let you repeat a run that is older than 30 days.
* Changed the release notes to cover everything since the last full release. The build used to take the newest entry only, which would leave out updates that went in between two releases.
* Changed the build to stop within a minute when a tag has no entry in this file.
* Changed this file, the README and `maintenance.md` to the layout and rules of Better Changelogs.
* Fixed the build refusing tags of test releases, like `v1.9.0-rc1`. The test build in `maintenance.md` could not work because of that.

Why: These files should follow the same standard as in the rest of my projects, and the build could not deal with an update that is not a release.

## 2026.12.31 - v1.8.0 - Mono records are read from both walls of the groove - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.8.0)

* Added Mono, both walls, a new channel mode for vinyl. Whatever differs between the two walls of the groove comes out, spot by spot, so the wall that is clean at that moment is the one you hear. It works under a loud voice too, and what is in both walls stays.
* Added a check for mono recordings to Match to this record. It works on every vinyl medium, switches Mono, both walls on, and makes the export a mono file. A record with even one stereo song on it stays stereo. Projects keep their settings, SO FOR ONE YOU ALREADY HAVE, press Match to this record in the Clean step and export it again.
* Added a step that lines the two walls up before comparing them. A cartridge that sits a hair crooked hears one wall some microseconds late, and that drifts as the arm swings in, so it is measured all along the side.
* Added whether a record is mono to what `runout analyze` prints.
* Changed Match to this record to judge the surface noise at the loudness the record ends up at. A quiet one gets turned up, by leveling or at the amp, and its noise with it, so noise it called too quiet to hear was not.
* Changed Match to this record to switch Denoise on sooner next to a voice alone than under a band.
* Changed Match to this record to raise the rumble filter from 20 to 45 Hz when nothing is recorded under 50 Hz, like on spoken word.
* Changed Listen to removed to play the dirt that was in one wall only, too.
* Fixed Declick and Decrackle taking the edge off consonants on mono records. A T or a K starts as sharp as a click, but it is in both walls alike and dirt is not, so now they check.
* Fixed Decrackle taking a dB or more off one loud consonant in six on crackly stereo records. It leaves alone what is in both channels alike now, like a voice or a snare in the middle. The crackle still goes.
* Fixed album mode changing the levels between songs. When one song's peaks ran into the limiter cap, only that song was held back. Now the tallest peak on the album decides for all of them, and every track gets the same gain.
* Fixed mono files reading 3 dB low and coming out 3 dB louder than stereo ones. They are measured the way they play now, on both speakers. EXPECT NEW MONO EXPORTS WITH LEVELING ON TO BE 3 dB QUIETER THAN OLD ONES.

Why: A mono record has the same sound in both walls of the groove, and most of its clicks are in one of them only.

## 2026.12.26 - v1.7.0 - Every record gets measured, and drums and snaps keep their attack - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.7.0)

* BREAKING: Default settings is gone from the list in Batch for vinyl. Pick Match each record instead, which does everything it did and leaves the music alone.
* Added a note on the Declick card that says so when Stand out by is at 0 on a record.
* Changed Batch to measure each record when you pick Clean modern pressing, Light wear or Played-to-death 70s LP. `runout process --preset clean-modern` and the other two still do what they always did, bit for bit, for scripts that count on it, and `--preset auto` measures.
* Changed Declick to leave finger snaps, plucks and synths on one side alone. They start with an edge just like a click, and being on one side counted against them too, so their first spike went on every beat. They ring on for some milliseconds and dirt does not, so what comes right after a hit is compared with what came before it. Clicks are found as often as before. Very short synth blips, over within a millisecond, can still lose their edge.
* Changed Declick to take a few more big ticks it took for music, the ones where the stylus is thrown one way and straight back, also with applause around them. It is a handful per record.
* Fixed conditions turning off Match to this record. A condition says how worn the record looks, and the record is measured on import now whichever one you picked. A condition you saved yourself is still used as it is. IF YOU PICKED A CONDITION FOR A PROJECT YOU ALREADY HAVE, open it, press Match to this record in the Clean step and export it again. Projects keep their settings, so an update alone does not change them.
* Fixed Declick going back to repairing every sharp edge when you picked a condition in the Clean step or the Medium dialog.
* Fixed Denoise being taught the audience. v1.6.0 said a quiet intro no longer passes for bare groove, and that was not true for every live record: a crowd between two songs holds still just as well. A crowd has next to nothing at 10 kHz and groove noise has plenty, so that is checked now.

Why: With Clean modern pressing, Light wear or Played-to-death 70s LP picked for a new project, nothing got measured, and Declick repaired every sharp edge, music included. On songs with drums and close vocals that took 3 dB or more off three to six attacks in ten.

## 2026.12.25 - v1.6.0 - Tags on import, and loud music left alone - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.6.0)

* Added tags to Import files. Songs with a title or a track number come in as tracks, in track order, with their titles, numbers, artist, album, year and genre, the same as Import folder. A complete capture takes the artist and album from its tags. Only empty fields get filled in, so what you typed stays. `runout process` with single files does it too.
* Added what the tags say to the folder dialog, so you see it before you import.
* Changed the tracklist lookup to wait when MusicBrainz is busy. It answers one request per second and address, and says 503 to everything past that or when its servers are full. Runout keeps its requests apart now, asks again after 2, 4 and 8 seconds, and if that does not help, the dialog says what is going on.
* Changed Declick to leave loud music alone. Distorted guitars throw up something that passes for a loud click several times a second. Real clicks get rarer the louder they are, so the louder one is, the further it has to stand out. In loud passages it repairs a third to four fifths less than it did, and still finds the real ones at the same rate, the densest guitars aside. A project from v1.5.0 comes out a little different when you export it again, unless Stand out by is at 0.
* Changed what Declick finds in a solid wall of distorted guitars, which is the price for that. It misses a few more quiet clicks there: at -24 dBFS it gets six in ten, down from seven in ten. The guitars cover most of those.
* Changed Declick to leave the beater of a kick drum alone. It is as short as a click, but it sits in the middle, so both channels jump at once and the same way.
* Changed Declick to find sharp ticks it took for music. A stylus thrown one way and straight back has a gap right around 17 kHz, where Only what goes past 17 kHz looks.
* Changed Only what goes past 17 kHz to work the same for 44.1 kHz captures, which are often already on their way down at 19 kHz.
* Fixed tracks by somebody else losing their artist. On export, every track used to get the artist most of the album has, which was wrong for guests and compilations.
* Fixed part of an album saying track 9 of 2. The total is at least the highest number now.
* Fixed WAVs with half of their tags in one format and half in another being read only in part.
* Fixed Match to this record measuring only the first file of an import. One song could set the whole record wrong: one that leans to the left shifted the balance of all of them, and one that opens on a synth turned Decrackle on for the album. The button measures all songs from a folder too. If you made a project from one, press Match to this record in it again.
* Fixed Denoise being taught an intro or a fade. A quiet opening, or applause fading out, could pass for bare groove, and then Denoise took that out of every song. Bare groove holds still, so that is checked now.
* Fixed Decrackle turning itself on for synths. Edges only count as crackle when the other channel does not have them.

Why: Import files ignored tags, one song could set a whole record wrong, and Declick and Denoise still took some of the music along.

## 2026.12.24 - v1.5.0 - Declick for quiet passages - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.5.0)

* Added Only what goes past 17 kHz to the Declick card. Dirt gives a click all the way up, a clap or a guitar pick stops where the recording does. With it on, Declick leaves the claps alone and can go after softer clicks. Match to this record turns it on when the clicks on your record do get that far, so a cartridge that rolls off sooner is safe.
* Changed Declick to find softer clicks. It looks for what a stylus does when it hits dirt, a jump of some 60 microseconds, played through the RIAA curve of the phono preamp. This is for Declick with Stand out by above 0, which is what new vinyl projects get. A project from v1.4.0 comes out a little different when you export it again. With Stand out by at 0, nothing changed.
* Changed Declick to use both channels. Dirt sits in one wall of the groove, so the other channel says what the music was. That finds clicks one channel alone hides, and rebuilds them closer to what was there.
* Changed Declick to take less of the music. The tail of a click is worked out from the hit now instead of guessed, so it no longer takes some bass along. A drum or a clap that hits both channels at once has a lot more to prove before it counts as a click.
* Changed Declick to take out the small copy that a click in one channel leaks into the other.
* Changed how long Declick takes, which is the price for all of this. An export at 48 kHz takes two to three times as long. An 18 minute side takes about 3 minutes on two cores.
* Fixed clusters of clicks staying in. Dirt comes in crumbs, and when two clicks sat within a millisecond of each other, each one kept the other from being repaired.
* Fixed big pops staying in. When the stylus got thrown, the repair gave up, and those are the loudest clicks on a record.
* Fixed Declick working differently from one sample rate to the next.
* Fixed the report calling music a noise floor when the bare groove in the file has a lot of rumble. It compares with what the groove itself plays at, cleaned the same way.

Why: Small ticks in quiet songs stayed in, because a single sample does not stand out there and the shape of a click does.

## 2026.12.24 - v1.4.0 - Cleaning that leaves the music alone, and complete captures - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.4.0)

* Added Stand out by to the Declick card, which tells a click from a guitar. A click stands alone and the sound around it is ordinary once it is gone; a guitar, a drum or applause throws up one sharp edge after another. Projects and presets from before keep the old way until you turn it up from 0.
* Added Match to this record to the Clean step. It measures speed, balance, bass, surface noise, hum, clipping and crackle, sets the stages from that, and lists what it found. The first raw capture or import of a new vinyl project is matched by itself, unless you picked a condition or changed the settings. `runout process --preset auto` and batch mode do it too.
* Added Complete Capture - Vinyl, for a whole release in one file with the flips and record changes already cut out. Pick it as the medium, or press Complete capture in the Import section. Nothing is called Side A, it arrives as one track, and splitting is by hand like always.
* Added marks for flips and record changes on the timeline, read off the warp of the record. They are only marks: `[` and `]` hop to them, Boundary here splits at one, and Smooth crossfades over the tick a hard cut leaves.
* Added Mono below to the Rumble card. Records are cut with deep bass in the middle, so what differs between the channels down there is warp and rumble. Folding it to mono takes that out and leaves the bass.
* Added records to what Auto on Speed can measure. The warp repeats once per turn, which gives the speed of the platter to a few hundredths of a percent.
* Changed Declick to take out the tail of a click along with its edge. The old repair left the tail, which is a soft thud.
* Changed Auto on Channel tools to read the balance from the bass for records. It no longer sets a channel delay, since guitars panned apart read as one.
* Changed the report to say Quietest part instead of Noise floor when a track never gets quiet enough to hear the noise, since that number is music or audience. When there is bare groove elsewhere in the file, it gives the surface noise from that.
* Fixed Denoise learning from music. With no lead-in in the file, it used to learn from the quietest music and take that out of everything. Now it looks for bare groove anywhere in the file, and stays off when there is none.
* Fixed Auto on Denoise turning itself up for a warped record. It goes by the hiss now, not the rumble.
* Fixed the AppImage and the reports naming the wrong version, since v1.3.0 still called itself 1.2.0. The build takes it from the tag now.

Why: Declick repaired guitars, drums and applause too, dozens of times a second on loud records, and dulled them.

## 2026.12.23 - v1.3.0 - Code review: lost work, stuck playback and overwritten files fixed - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.3.0)

* Added a question about unsaved changes when you open another project, the same as New project and closing the window have. It has a Cancel button now, and nothing is left behind when saving fails.
* Added the Speed, Azimuth, Dropouts and Errors strips under the waveform. Their buttons were there and did nothing.
* Changed New project and Open project to be refused during a capture or a level check, since there was no way back to stop it.
* Changed a picked input that is not connected to be an error. Before, Runout recorded from the default input without saying so, a webcam microphone for example.
* Changed a cut that would leave nothing of a track to be refused. Delete the track instead.
* Changed Learn noise and Repair to refuse a selection that spans two sides.
* Changed Export to say which side has no audio before it writes anything.
* Changed folder import and batch to skip hidden files, like the `._` files macOS leaves behind.
* Changed Batch to name album folders without tags after their folder.
* Changed `--level` and Level to a target to work with every medium and preset in Batch.
* Changed this file's name from `changes.md` to `CHANGELOG.md`. The build takes the release notes from here now.
* Fixed one missing or unreadable audio file keeping the whole project from opening. The project opens anyway and names the file.
* Fixed editing anything in the window marking every track as not analyzed.
* Fixed a folder import that takes a while losing the edits made in the meantime.
* Fixed a crash recovery that fails not being offered again. Its capture never lands in a different project now, either.
* Fixed the suggested project name using the UTC date, so evenings in America got tomorrow's. It uses the local date.
* Fixed unplugging the input during a capture. The capture stops there and keeps what was recorded, and a full disk does the same.
* Fixed Shift+Space so it stops a capture from every step. A capture that stops by itself is added whichever step is open.
* Fixed side names that could not be typed in, and the input picked in the list not staying picked. Both were reset many times a second.
* Fixed a long input name pushing the Refresh button out of the panel.
* Fixed a capture that got no audio adding an empty side. It says so instead.
* Fixed S/PDIF cards that send plain 24-bit samples without a sign reading as clipping.
* Fixed playback getting stuck with loops longer than about a minute, and with loops switched off while playing.
* Fixed a mono side after a stereo one, or switching channel mode while playing, killing playback until a restart.
* Fixed playback across sides with different sample rates. It goes on now, and plays silence for a side whose file is missing.
* Fixed loops where a cut covers the end of the loop.
* Fixed dragging the playhead, which ends where the pointer does now.
* Fixed overlapping cuts being taken out twice. They count once in lengths, exports and playback.
* Fixed the waveform moving after a cut, and Analyze listing clicks past a cut twice.
* Fixed a tracklist with track lengths throwing away the cuts when you apply it.
* Fixed exports into a folder that holds the project's own source files, which could overwrite or empty them.
* Fixed two tracks that come out with the same file name. Both get written, the second with the disc or a number added.
* Fixed FLAC export above 96 kHz.
* Fixed two albums in Batch overwriting each other when they would land in the same folder.
* Fixed Batch sending the old preset unseen when the medium changes to another family. The preset goes back to Default settings.
* Fixed the sizes in WAV headers for odd-sized files and for captures right at the 4 GB limit.
* Fixed clipping being missed when only one channel clips.
* Fixed digital errors being missed when they cross a 10 second mark, also by `runout verify`.
* Fixed a speed measured from the tape being lost when only the condition or medium changes. Switching to a digital medium resets it, since digital sources are never resampled.
* Fixed settings getting rounded when you click a number box and leave it. Clearing a number in the Medium dialog puts the old one back.
* Fixed the waveform and spectrogram keeping their old colors after a theme switch.

Why: A review of the code found ways to lose work, get playback stuck and overwrite files.

## 2026.12.15 - v1.2.0 - UX overhaul, backend overhaul, export fixes - Release [here](https://github.com/NullAngst/Runout/releases/tag/v1.2.0)

* BREAKING: Automatic splitting is gone, and with it the Auto-split buttons, the split threshold and Split at program changes. Put the boundaries in by hand. 8-track program changes are listed, with Boundary here for each one.
* BREAKING: `runout process` no longer splits, levels or fades by itself. Add `--split`, `--level` and `--fades` to scripts that count on it. `--no-split` and `--no-level` are still accepted.
* Added cuts. Select a stretch and press Delete, K or Ctrl+X to take it out. Export crossfades across it (20 ms), playback jumps over it, the Split step lists cuts with Put back, and the timeline shows them hatched.
* Added a check of every export before it counts. Each FLAC is decoded in full by a second decoder (frame CRCs, length, frame sizes, MD5, every sample against what went in). It is written under a temporary name, renamed only once it passes, and written again once if it fails. Raw WAVs are compared with their source.
* Added `checksums.sha256` to every album folder, in sha256sum format, written after everything checked out.
* Added Check files in the Export step and `runout check`, which read back old exports and checksum files.
* Added a switch for fades at track edges to the Split step. Each track keeps its own fade times.
* Added a number box beside every slider to type into, with the name in bold, as in AUD_2_SBD.
* Added the themes System (the new default, follows the desktop), Light and Dark with AUD_2_SBD's colors, next to Verdigris and the Kawaii pair.
* Added Format and Lineage to the Export dialog and the Export step, and `--format` and `--lineage` to the command line. They are free text, left out of the info file when empty.
* Added a Checks workflow for pushes and pull requests.
* Added sections to README.md, `maintenance.md`, and this file.
* Changed tracks to play as captured by default: no fades at track edges, no leveling, nothing muted or turned down. A live recording runs straight through every track change.
* Changed leveling to be off by default. Switching it on in the Level step works as before. Changing the medium or applying a condition preset never switches it back on.
* Changed how projects from older versions open. They keep every setting they had, with the controls showing them. Fades and leveling switch off with a dialog saying so, and the old project.json is kept as project.v2.json (or v1).
* Changed the project format to version 3, with a setting for track fades in the whole project.
* Changed the look and layout to follow AUD_2_SBD: a top bar with Undo, Redo, Save, New project and Open project; five big step buttons with a status line each and a tick once passed; Back and Next; a status bar with a progress bar; Play, Original and Cleaned, and "Hear only what is removed" under the timeline.
* Changed the info file (`Runout report.txt`) to a new layout: an Artist, Album, Format, Lineage and Runtime header, then the tracklisting with each track's runtime, file SHA-256 and what was done to it, then Notes on how the export was made.
* Changed the Build AppImage workflow to run by hand on a release tag. It uploads with `gh release upload --clobber` and sets the release notes from changes.md.
* Fixed damaged FLACs with a new writer. Blocks are sized by an exact bit count and capped at plain PCM, with simpler settings and then plain PCM as fallbacks, and the file is written to disk as it goes.
* Fixed the controls of a stage disappearing when it is off, so Denoise's Smoothing, and every other value, can be seen and set.
* Fixed the timeline playhead, selection, boundaries and cuts not following the theme. The playhead and boundaries used a color no theme defined and did not show.

Why: Fading every track out to silence and back in, and leveling each track to its own target, made a live recording dip and jump at every track change. Auto-split was not wanted at all. There was no way to take a bad spot out. Smoothing could not be found while Denoise was off. Some exports came out damaged: on loud 24-bit material flacenc's estimate picked encodings many times bigger than PCM, some past what the file header can describe, which some players stop on and some stutter through, and a long loud export could run out of memory partway through writing the file. Nothing checked an export after writing it.

## 2026.12.14 - Timeline back to an older version

* BREAKING: The Speed, Azimuth, Dropouts and Errors strips under the waveform are gone, and so are the program change marks and the theme colors on the timeline. It went back to what it was on 2026.10.23. Update to v1.3.0 or newer to get the strips and colors back. Program changes are listed in the Split step since v1.2.0.

## 2026.10.28 - V1.1.0 - Fix launch hang - Release [here](https://github.com/NullAngst/Runout/releases/tag/V1.1.0)

* Fixed Runout hanging at launch.

## 2026.10.28 - V1.0.0 - Feature expansion and UX improvements - Release [here](https://github.com/NullAngst/Runout/releases/tag/V1.0.0)

* BREAKING: Captures and imports no longer split by themselves. They arrive as one track per side. Press Auto-split, or put the boundaries in by hand.
* Added cassettes, reels, 8-track, video and digital media besides vinyl. Each has a medium preset that decides how it is captured, which cleaning stages show, how sides are named and how it is exported.
* Added condition presets for tape, and deck profiles for what a playback machine does wrong.
* Added wow and flutter correction, azimuth correction, dropout repair, a channel mode, a band limit and playback EQ curves for tape, reels and 78s.
* Added noise reduction decoding for B-type and dbx II tapes.
* Added bit-perfect S/PDIF capture, error repair and de-emphasis for digital sources, and `runout verify` to check a file.
* Added Speed, Azimuth, Dropouts and Errors strips under the waveform.
* Added three ways to lay out an export: Album, Mixtape and Recording.
* Added captures over 4 GB.
* Added five themes and a Settings dialog.
* Added `--medium`, `--deck` and `--no-split` to `runout process`, and `runout media` to list what it knows.
* Changed the export folder for new projects from `~/Music/Runout/Artists` to `~/Music/Runout`.

## 2026.10.23 - Playback no longer locks up near the end of a loop

* Changed the playhead to play straight on when you place it past the loop. Only playback that runs into the end of the loop jumps back.
* Fixed playback locking up when the playhead was close to the end of a loop, or past it.
* Fixed a loop staying on after you click its selection away. Loop stays armed and picks up the next selection.

## 2026.10.09 - V0.1.0 - First release - Release [here](https://github.com/NullAngst/Runout/releases/tag/V0.1.0)

* Added everything. This is the first release, for vinyl only.
* Added recording from the turntable, and import of WAV, FLAC, AIFF, OGG and MP3 files or a folder of tracks.
* Added splitting on silence, and a tracklist lookup on MusicBrainz.
* Added the cleaning chain: DC offset, speed and pitch, rumble, hum, declick, decrackle, manual repair, declip, denoise, channel tools, EQ, leveling and a limiter.
* Added tagged FLAC export with the raw WAV, the cover and a report.
* Added condition presets, batch mode, a capture level check, crash recovery and the `runout` command.
* Added an AppImage, built by GitHub Actions.
