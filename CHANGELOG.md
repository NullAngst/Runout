# Changelog

## 2026.12.31 - v1.8.0 - Mono records are read from both walls of the groove

* New channel mode for vinyl: Mono, both walls. A mono record has the same sound in both walls of the groove, and most of its clicks are in one of them only. Whatever differs between the channels comes out, spot by spot, so the wall that is clean at that moment is the one you hear. It works under a loud voice too, and what is in both walls stays
* Match to this record knows a mono recording when it sees one, on every vinyl medium, and switches that on. The export is a mono file then. A record with even one stereo song on it stays stereo
* It lines the two walls up before comparing them. A cartridge that sits a hair crooked hears one wall some microseconds late, and that drifts as the arm swings in, so it is measured all along the side
* Declick and Decrackle leave the consonants alone on a mono record. A T or a K starts as sharp as a click, and they used to take the edge off. It is in both walls alike and dirt is not, so now they check
* Decrackle leaves alone what is in both channels alike on stereo records as well, like a voice or a snare in the middle. On a crackly record it was taking a dB or more off one loud consonant in six. The crackle still goes
* Match to this record judges the surface noise at the loudness the record ends up at. A quiet one gets turned up, by leveling or at the amp, and its noise with it, so noise it called too quiet to hear was not. Next to a voice alone Denoise goes on sooner than under a band
* When nothing is recorded under 50 Hz, like on spoken word, Match raises the rumble filter from 20 to 45 Hz
* Listen to removed plays the dirt that was in one wall only, too
* Album mode gives every track the same gain. When one song's peaks ran into the limiter cap, only that song was held back, and the levels between songs changed after all. Now the tallest peak on the album decides for all of them
* Mono files are measured the way they play, on both speakers. They read 3 dB low and came out 3 dB louder than stereo ones. EXPECT NEW MONO EXPORTS WITH LEVELING ON TO BE 3 dB QUIETER THAN OLD ONES
* `runout analyze` says whether a record is mono
* Projects keep their settings. FOR ONE YOU ALREADY HAVE, press Match to this record in the Clean step and export it again

## 2026.12.26 - v1.7.0 - Every record gets measured, and drums and snaps keep their attack

* Picking a condition no longer turns off Match to this record. With Clean modern pressing, Light wear or Played-to-death 70s LP picked for a new project, nothing got measured, and Declick ran the old way: it repaired every sharp edge, music included. On songs with drums and close vocals that took 3 dB or more off three to six attacks in ten. A condition says how worn the record looks. It is measured on import now whatever you picked. A condition you saved yourself is still used as it is
* Picking a condition in the Clean step or the Medium dialog keeps Declick from doing the same
* Batch measures each record too when you pick one of those conditions. Default settings is gone from the list for vinyl, since Match each record does everything it did and leaves the music alone
* The Declick card says so when Stand out by is at 0 on a record
* IF YOU PICKED A CONDITION FOR A PROJECT YOU ALREADY HAVE, open it, press Match to this record in the Clean step and export it again. Projects keep their settings, so an update alone does not change them
* Denoise is not taught the audience anymore. 1.6.0 said a quiet intro no longer passes for bare groove, and that was not true for every live record: a crowd between two songs holds still just as well. A crowd has next to nothing at 10 kHz and groove noise has plenty, so that is checked now
* Declick leaves finger snaps, plucks and synths on one side alone. They start with an edge just like a click, and being on one side counted against them too, so their first spike went on every beat. They ring on for some milliseconds and dirt does not, so what comes right after a hit is compared with what came before it. Clicks are found as often as before. Very short synth blips, over within a millisecond, can still lose their edge
* Declick gets a few more big ticks it took for music, the ones where the stylus is thrown one way and straight back, also with applause around them. It is a handful per record
* `runout process --preset clean-modern` and the other two do what they always did, bit for bit, for scripts that count on it. `--preset auto` measures

## 2026.12.25 - v1.6.0 - Tags on import, and loud music left alone

* Import files uses the tags. Songs with a title or a track number come in as tracks, in track order, with their titles, numbers, artist, album, year and genre, the same as Import folder. A complete capture takes the artist and album from its tags. Only empty fields get filled in, so what you typed stays. `runout process` with single files does it too
* A track by somebody else keeps its artist. On export, every track used to get the artist most of the album has, which was wrong for guests and compilations
* Part of an album no longer says track 9 of 2. The total is at least the highest number
* A WAV with half of its tags in one format and half in another is read in full
* The folder dialog says what it found in the tags before you import
* Tracklist lookup waits when MusicBrainz is busy. It answers one request per second and address, and says 503 to everything past that or when its servers are full. Runout keeps its requests apart now, asks again after 2, 4 and 8 seconds, and if that does not help, the dialog says what is going on
* Match to this record measures every file of an import, not only the first. One song could set the whole record wrong: one that leans to the left shifted the balance of all of them, and one that opens on a synth turned Decrackle on for the album. The button does the same for songs from a folder
* Denoise is not taught an intro or a fade anymore. A quiet opening, or applause fading out, could pass for bare groove, and then Denoise took that out of every song. Bare groove holds still, so that is checked now
* Decrackle does not turn itself on for synths. Edges only count as crackle when the other channel does not have them
* Declick leaves loud music alone. Distorted guitars throw up something that passes for a loud click several times a second. Real clicks get rarer the louder they are, so the louder one is, the further it has to stand out. In loud passages it repairs a third to four fifths less than it did, and still finds the real ones at the same rate, the densest guitars aside
* Declick leaves the beater of a kick drum alone. It is as short as a click, but it sits in the middle, so both channels jump at once and the same way
* Declick finds sharp ticks it took for music. A stylus thrown one way and straight back has a gap right around 17 kHz, where Only what goes past 17 kHz looks
* Only what goes past 17 kHz works the same for 44.1 kHz captures, which are often already on their way down at 19 kHz
* The price: in a solid wall of distorted guitars, Declick misses a few more quiet clicks. At -24 dBFS it gets six in ten there, down from seven in ten. The guitars cover most of those
* A project from 1.5.0 comes out a little different when you export it again, unless Stand out by is at 0. If you made one from a folder of songs, press Match to this record in it again

## 2026.12.24 - v1.5.0 - Declick for quiet passages

* Declick finds softer clicks. It looks for what a stylus does when it hits dirt, a jump of some 60 microseconds, played through the RIAA curve of the phono preamp. That shape stands out where a single sample does not, so small ticks in quiet songs go now
* Declick uses both channels. Dirt sits in one wall of the groove, so the other channel says what the music was. That finds clicks one channel alone hides, and rebuilds them closer to what was there
* Declick takes clusters apart. Dirt comes in crumbs, and when two clicks sat within a millisecond of each other, each one kept the other from being repaired
* New: Only what goes past 17 kHz, on the Declick card. Dirt gives a click all the way up, a clap or a guitar pick stops where the recording does. With it on, Declick leaves the claps alone and can go after softer clicks. Match to this record turns it on when the clicks on your record do get that far, so a cartridge that rolls off sooner is safe
* Big pops go. When the stylus got thrown, the repair gave up and left the pop in, and those are the loudest clicks on a record
* Declick takes less of the music. The tail of a click is worked out from the hit now instead of guessed, so it no longer takes some bass along. A drum or a clap that hits both channels at once has a lot more to prove before it counts as a click
* When a click in one channel leaks a small copy into the other, that one goes too
* Declick does the same at every sample rate
* The price: Declick thinks harder now, so an export at 48 kHz takes two to three times as long. An 18 minute side takes about 3 minutes on two cores
* The report no longer calls music a noise floor when the bare groove in the file has a lot of rumble. It compares with what the groove itself plays at, cleaned the same way
* These changes are for Declick with Stand out by above 0, which is what new vinyl projects get. A project from 1.4.0 comes out a little different when you export it again. With Stand out by at 0, nothing changed

## 2026.12.24 - v1.4.0 - Cleaning that leaves the music alone, and complete captures

* Declick tells a click from a guitar. A click stands alone and the sound around it is ordinary once it is gone; a guitar, a drum or applause throws up one sharp edge after another. The old way repaired those too, dozens a second on loud records, and dulled them. The new setting is Stand out by, on the Declick card. Projects and presets from before keep the old way until you turn it up from 0
* Declick takes out the tail of a click along with its edge. The old repair left the tail, which is a soft thud
* New: Match to this record, in the Clean step. It measures speed, balance, bass, surface noise, hum, clipping and crackle, sets the stages from that, and lists what it found. The first raw capture or import of a new vinyl project is matched by itself, unless you picked a condition or changed the settings. `runout process --preset auto` and batch mode do it too
* New: Complete Capture - Vinyl, for a whole release in one file with the flips and record changes already cut out. Pick it as the medium, or press Complete capture in the Import section. Nothing is called Side A, it arrives as one track, and splitting is by hand like always
* New: flips and record changes are marked on the timeline, read off the warp of the record. They are only marks: `[` and `]` hop to them, Boundary here splits at one, and Smooth crossfades over the tick a hard cut leaves
* New: Mono below, on the Rumble card. Records are cut with deep bass in the middle, so what differs between the channels down there is warp and rumble. Folding it to mono takes that out and leaves the bass
* Auto on Speed works for records. The warp repeats once per turn, which gives the speed of the platter to a few hundredths of a percent
* Auto on Channel tools reads the balance from the bass for records, and no longer sets a channel delay. Guitars panned apart read as one
* Denoise is never taught music. With no lead-in in the file, it used to learn from the quietest music and take that out of everything. Now it looks for bare groove anywhere in the file, and stays off when there is none
* Auto on Denoise goes by the hiss, not the rumble, so it no longer turns itself up for a warped record
* The report says Quietest part instead of Noise floor when a track never gets quiet enough to hear the noise, since that number is music or audience. When there is bare groove elsewhere in the file, it gives the surface noise from that
* The AppImage and the reports say the version of the release they came from. The build takes it from the tag now, since 1.3.0 still called itself 1.2.0

## 2026.12.23 - v1.3.0 - Code review: lost work, stuck playback and overwritten files fixed

* Opening another project asks about unsaved changes first, the same as New project and closing the window. The question has a Cancel button now, and nothing is left behind when saving fails
* A project with a missing or unreadable audio file opens anyway and names the file. Before, one missing file kept the whole project from opening
* New project and Open project are refused during a capture or a level check, since there was no way back to stop it
* Editing anything in the window no longer marks every track as not analyzed
* A folder import that takes a while keeps the edits made in the meantime
* A crash recovery that fails is offered again, and its capture never lands in a different project
* The suggested project name uses the local date. It used the UTC date, so evenings in America got tomorrow's
* A picked input that is not connected is an error. Before, Runout recorded from the default input without saying so, a webcam microphone for example
* Unplugging the input stops the capture there and keeps what was recorded. So does a full disk
* Shift+Space stops a capture from every step, and one that stops by itself is added whichever step is open
* A side name can be typed in, and the input picked in the list stays picked. Both were reset many times a second
* A long input name no longer pushes the Refresh button out of the panel
* A capture that got no audio says so instead of adding an empty side
* S/PDIF cards that send plain 24-bit samples without a sign no longer read as clipping
* Loops longer than about a minute, and loops switched off while playing, no longer get playback stuck
* A mono side after a stereo one, or switching channel mode while playing, no longer kills playback until a restart
* Playback goes on across sides with different sample rates, plays silence for a side whose file is missing, and loops correctly when a cut covers the end of the loop
* Dragging the playhead ends where the pointer does
* Overlapping cuts count once in lengths, exports and playback. Before, the overlap was taken out twice
* A cut that would leave nothing of a track is refused. Delete the track instead
* The waveform stays in place after a cut, and Analyze no longer lists clicks past a cut twice
* Applying a tracklist with track lengths keeps the cuts
* Exporting into a folder that holds the project's own source files can no longer overwrite or empty them
* Two tracks that come out with the same file name both get written, the second with the disc or a number added
* Export says which side has no audio before it writes anything
* FLAC export works above 96 kHz
* Batch: album folders without tags are named after their folder, and two albums that would land in the same folder no longer overwrite each other. `--level` and Level to a target work with every medium and preset
* Batch: the preset goes back to Default settings when the medium changes to another family, instead of sending the old one unseen
* Hidden files, like the `._` files macOS leaves behind, are skipped on folder import and in batch
* WAV headers hold the right sizes for odd-sized files and for captures right at the 4 GB limit
* The Speed, Azimuth, Dropouts and Errors strips are drawn under the waveform. Their buttons were there and did nothing
* Clipping is found when only one channel clips
* Digital errors that cross a 10 second mark are found, also by `runout verify`
* A speed measured from the tape stays when only the condition or medium changes. Switching to a digital medium resets it, since digital sources are never resampled
* Learn noise and Repair refuse a selection that spans two sides
* Clicking a number box and leaving it no longer rounds the setting. Clearing a number in the Medium dialog puts the old one back
* A theme switch recolors the waveform and spectrogram right away

This file was `changes.md` before; the build takes the release notes from here now.

## 2026.12.15 - v1.2.0 - UX overhaul / Backend overhaul / Export fixes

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
