//! One test per bug fixed after 1.2.0, named for what went wrong.

use runout_engine::audio::{self, SourceAudio};
use runout_engine::chain::{Chain, LevelMode, SourceFx, Speed};
use runout_engine::dsp::loudness;
use runout_engine::project::{Join, Project, SourceKind};
use runout_engine::{auto, batch, cuts, export, media, ops, render, tiles, verify};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("runout-fixes-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sine(rate: u32, secs: f64, f: f64, amp: f32) -> Vec<f32> {
    (0..(rate as f64 * secs) as usize).map(|i| ((i as f64 * f * std::f64::consts::TAU / rate as f64).sin()) as f32 * amp).collect()
}

/// Steady noise, so every stretch of it can be told from every other.
fn noise(n: usize, seed: u64, amp: f32) -> Vec<f32> {
    let mut s = seed | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            ((s % 20000) as f32 / 10000.0 - 1.0) * amp
        })
        .collect()
}

fn wav(path: &Path, rate: u32, ch: &[Vec<f32>]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    audio::write_wav(path, rate, 16, ch).unwrap();
}

fn run(p: &mut Project, s: &export::Sources) -> runout_engine::Result<export::ExportResult> {
    export::export(p, Path::new("/"), s, &|_, _| {}, &AtomicBool::new(false))
}

/// A project over files, one side each, that exports bit for bit.
fn plain_project(files: &[&Path], root: &Path) -> (Project, export::Sources) {
    let mut p = Project::default();
    p.as_captured();
    p.chain = Chain::passthrough();
    p.chain.digital = true;
    p.export.root = root.to_string_lossy().to_string();
    p.album.artist = "Band".into();
    p.album.album = "Album".into();
    let mut s = export::Sources::new();
    for (i, f) in files.iter().enumerate() {
        let a = Arc::new(audio::decode_file(f).unwrap());
        let id = ops::add_source(&mut p, &f.to_string_lossy(), SourceKind::File, true, &format!("Side {}", (b'A' + i as u8) as char), &a);
        ops::whole_source_track(&mut p, id, &a);
        s.insert(id, a);
    }
    for t in p.tracks.iter_mut() {
        t.title = format!("Song {}", t.number.unwrap());
    }
    (p, s)
}

// ---------------------------------------------------------------- export

#[test]
fn exporting_from_an_old_exports_raw_folder_does_not_empty_the_raw() {
    let d = tmp("rawself");
    let raw = d.join("Band/Band - Album/Raw/Side A.wav");
    wav(&raw, 44100, &[sine(44100, 2.0, 440.0, 0.3), sine(44100, 2.0, 550.0, 0.3)]);
    let before = std::fs::read(&raw).unwrap();
    let (mut p, s) = plain_project(&[&raw], &d);
    let r = run(&mut p, &s).unwrap();
    assert_eq!(std::fs::read(&raw).unwrap(), before, "the raw capture was written over");
    assert!(verify::check_folder(&r.album_dir).unwrap().iter().all(|v| v.ok));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_export_never_writes_over_the_files_it_came_from() {
    let d = tmp("inplace");
    let dir = d.join("Band/Band - Album");
    let f = dir.join("01. Song.flac");
    std::fs::create_dir_all(&dir).unwrap();
    let ints: Vec<i32> = (0..88200).map(|i| ((i as f64 * 0.05).sin() * 9000.0) as i32).collect();
    export::encode_flac(&f, &ints, 2, 16, 44100).unwrap();
    let before = std::fs::read(&f).unwrap();
    let o = batch::JobOptions { batch: batch::BatchOptions { export_root: Some(d.to_string_lossy().to_string()), ..Default::default() }, artist: Some("Band".into()), album: Some("Album".into()), ..Default::default() };
    let (mut p, s) = batch::job_project(&[dir.clone()], &o, None, &|_| {}).unwrap();
    let e = run(&mut p, &s).expect_err("it should refuse");
    assert!(e.to_string().contains("01. Song.flac"), "{e}");
    assert_eq!(std::fs::read(&f).unwrap(), before, "the source file was written over");
    assert!(!dir.join("Raw").exists(), "nothing should be written before the check");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn two_discs_with_the_same_file_names_both_come_out() {
    let d = tmp("discs");
    for (disc, f) in [("Disc 1", 300.0), ("Disc 2", 700.0)] {
        for n in 1..=2 {
            wav(&d.join("in").join(disc).join(format!("0{n}.wav")), 44100, &[sine(44100, 1.0, f * n as f64, 0.3)]);
        }
    }
    for cleaned in [true, false] {
        let out = d.join(format!("out-{cleaned}"));
        let o = batch::JobOptions { batch: batch::BatchOptions { cleaned, export_root: Some(out.to_string_lossy().to_string()), ..Default::default() }, artist: Some("Band".into()), album: Some("Album".into()), ..Default::default() };
        let (mut p, s) = batch::job_project(&[d.join("in")], &o, None, &|_| {}).unwrap();
        let r = run(&mut p, &s).unwrap();
        let uniq: std::collections::BTreeSet<&PathBuf> = r.files.iter().collect();
        assert_eq!(uniq.len(), r.files.len(), "two files share a name: {:?}", r.files);
        let flacs = r.files.iter().filter(|f| f.extension().unwrap() == "flac").count();
        assert_eq!(flacs, 4);
        assert_eq!(r.files.len() - flacs, if cleaned { 0 } else { 4 });
        assert!(r.files.iter().all(|f| f.exists()));
        assert!(verify::check_folder(&r.album_dir).unwrap().iter().all(|v| v.ok));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn untagged_folders_in_a_batch_each_get_their_own_album() {
    let d = tmp("batch");
    for (a, f) in [("First Record", 300.0), ("Second Record", 700.0)] {
        wav(&d.join("in").join(a).join("01.wav"), 44100, &[sine(44100, 1.0, f, 0.3)]);
    }
    let mut dirs = std::collections::BTreeSet::new();
    let mut claimed = batch::Claimed::default();
    for job in batch::album_folders(&d.join("in")) {
        let o = batch::BatchOptions { cleaned: true, export_root: Some(d.join("out").to_string_lossy().to_string()), ..Default::default() };
        let (mut p, s) = batch::folder_project(&job, &o, None, &|_| {}).unwrap();
        claimed.claim(&mut p, &job).unwrap();
        let r = run(&mut p, &s).unwrap();
        dirs.insert(r.album_dir);
    }
    assert_eq!(dirs.len(), 2, "both went to {dirs:?}");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_192_khz_capture_exports() {
    let d = tmp("hires");
    let src = d.join("in/Side A.wav");
    wav(&src, 192_000, &[sine(192_000, 1.5, 1000.0, 0.4), sine(192_000, 1.5, 1500.0, 0.4)]);
    let (mut p, s) = plain_project(&[&src], &d.join("out"));
    let r = run(&mut p, &s).unwrap();
    let f = r.files.iter().find(|f| f.extension().unwrap() == "flac").unwrap();
    let c = verify::check_flac(f, None).unwrap();
    assert_eq!((c.rate, c.md5_ok), (192_000, true));
    let (a, b) = (audio::decode_file(f).unwrap(), audio::decode_file(&src).unwrap());
    assert_eq!((a.rate, a.frames), (b.rate, b.frames));
    assert_eq!(a.read_int_interleaved(0, a.frames, 16), b.read_int_interleaved(0, b.frames, 16));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_very_long_title_still_exports() {
    let d = tmp("long");
    let src = d.join("in/a.wav");
    wav(&src, 44100, &[sine(44100, 1.0, 440.0, 0.3)]);
    let (mut p, s) = plain_project(&[&src], &d.join("out"));
    p.tracks[0].title = "Symphonie fantastique, épisode de la vie d'un artiste, ".repeat(8);
    let r = run(&mut p, &s).unwrap();
    assert!(r.files.iter().all(|f| f.exists()));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_empty_track_is_named_before_anything_is_written() {
    let d = tmp("empty");
    let src = d.join("in/a.wav");
    wav(&src, 44100, &[sine(44100, 4.0, 440.0, 0.3)]);
    let (mut p, s) = plain_project(&[&src], &d.join("out"));
    ops::mark_boundary(&mut p, 1, 2.0).unwrap();
    for t in p.tracks.iter_mut() {
        t.title = format!("Song {}", t.number.unwrap());
    }
    // both bounds past the end of the audio
    let last = p.tracks.iter_mut().max_by(|a, b| a.start_s.partial_cmp(&b.start_s).unwrap()).unwrap();
    (last.start_s, last.end_s) = (30.0, 40.0);
    let e = run(&mut p, &s).unwrap_err().to_string();
    assert!(e.contains("track 2") && e.contains("empty"), "{e}");
    assert!(!d.join("out").exists());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_blank_export_folder_means_the_default_one() {
    let mut p = Project::default();
    p.album.artist = "Band".into();
    p.album.album = "Album".into();
    let want = export::album_dir(&p);
    p.export.root = "  ".into();
    assert_eq!(export::album_dir(&p), want);
}

#[test]
fn asking_the_cli_to_level_levels_every_medium() {
    let d = tmp("level");
    let f = d.join("a.wav");
    wav(&f, 48000, &[noise(48000 * 6, 3, 0.02), noise(48000 * 6, 5, 0.02)]);
    for m in ["vinyl-lp", "cassette-type-i", "dat"] {
        let o = batch::JobOptions { batch: batch::BatchOptions { level: true, ..Default::default() }, medium: Some(m.into()), ..Default::default() };
        let (p, _) = batch::job_project(&[f.clone()], &o, None, &|_| {}).unwrap();
        assert!(p.chain.level.enabled, "--level did nothing on {m}");
    }
    let _ = std::fs::remove_dir_all(&d);
}

// ---------------------------------------------------------------- import

#[test]
fn hidden_files_are_not_imported() {
    let d = tmp("hidden");
    wav(&d.join("01 - Song.wav"), 44100, &[sine(44100, 1.0, 440.0, 0.3)]);
    // what a Mac leaves on a shared drive, and a leftover from a killed export
    std::fs::write(d.join("._01 - Song.wav"), b"\0\x05\x16\x07").unwrap();
    std::fs::write(d.join(".02. X.partial.flac"), b"fLaC").unwrap();
    std::fs::create_dir_all(d.join(".Trash-1000")).unwrap();
    std::fs::write(d.join(".Trash-1000/old.wav"), b"RIFF").unwrap();
    let v = runout_engine::project::plan_folder_import(&d).unwrap();
    assert_eq!(v.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["01 - Song"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_tracklist_longer_than_the_side_stops_at_the_end_of_it() {
    // one side of a record against the tracklist of the whole album
    let a = SourceAudio::from_interleaved_f32(8000, 1, 16, noise(8000 * 60, 9, 0.1));
    let v = auto::snap_to_lengths(&a, 0.0, &[25.0, 25.0, 25.0, 25.0, 25.0]);
    assert!(v.iter().all(|(s, e)| *e > *s && *e <= a.duration() + 1e-6), "{v:?}");
    assert_eq!(v.len(), 3, "{v:?}");
    // one that fits is untouched by this
    assert_eq!(auto::snap_to_lengths(&a, 0.0, &[20.0, 20.0, 18.0]).len(), 3);
}

// ---------------------------------------------------------------- cuts

#[test]
fn cuts_that_add_up_to_a_whole_track_are_refused() {
    let mut p = Project::default();
    let a = SourceAudio::from_interleaved_f32(8000, 1, 16, vec![0.1; 8000 * 20]);
    let id = ops::add_source(&mut p, "a.wav", SourceKind::File, true, "Side A", &a);
    ops::whole_source_track(&mut p, id, &a);
    cuts::add(&mut p, id, 0.0, 12.0, 20.0).unwrap();
    assert!(cuts::add(&mut p, id, 11.0, 20.0, 20.0).is_err());
    assert_eq!(p.tracks[0].joins.len(), 1);
}

#[test]
fn a_cut_over_a_program_change_does_not_eat_the_song_after_it() {
    let rate = 48000u32;
    let ch = noise(rate as usize * 20, 21, 0.3);
    let a = SourceAudio::from_planar(rate, 24, &[ch.clone()]);
    let mut p = Project::default();
    p.chain = Chain::passthrough();
    let id = ops::add_source(&mut p, "a.wav", SourceKind::File, true, "Program 1", &a);
    ops::whole_source_track(&mut p, id, &a);
    ops::mark_boundary(&mut p, id, 10.0).unwrap();
    // the first half already has a cut that runs into the mute at 9.5 to 10.5
    cuts::add(&mut p, id, 8.0, 9.8, 20.0).unwrap();
    let t: Vec<u64> = p.ordered_tracks().iter().map(|t| t.id).collect();
    assert!(ops::join_across(&mut p, t[0], t[1], (9.5, 10.5), 20.0));
    assert_eq!(p.tracks[0].joins, vec![Join { start_s: 8.0, end_s: 10.5, xfade_ms: 20.0 }]);
    // and a project saved with cuts that overlap still loses only what they cover
    p.tracks[0].joins = vec![Join { start_s: 8.0, end_s: 9.8, xfade_ms: 20.0 }, Join { start_s: 9.5, end_s: 10.5, xfade_ms: 20.0 }];
    let mut buf = vec![ch];
    render::apply_joins(&p, &p.tracks[0].clone(), &mut buf, 0);
    let want = rate as usize * 20 - (rate as f64 * 2.5) as usize - rate as usize / 50;
    assert_eq!(buf[0].len(), want);
}

#[test]
fn the_waveform_stays_in_place_after_a_cut() {
    let rate = 48000u32;
    // quiet, then loud from 12 s on
    let mut x = sine(rate, 12.0, 300.0, 0.05);
    x.extend(sine(rate, 8.0, 300.0, 0.5));
    let a = SourceAudio::from_planar(rate, 24, &[x]);
    let mut p = Project::default();
    p.as_captured();
    p.chain = Chain::passthrough();
    let id = ops::add_source(&mut p, "a.wav", SourceKind::File, true, "Side A", &a);
    ops::whole_source_track(&mut p, id, &a);
    cuts::add(&mut p, id, 4.0, 8.0, 20.0).unwrap();
    let an = render::analyze_track(&p, &p.tracks[0], &a).unwrap();
    let at = |s: f64| an.peaks[(s * rate as f64) as usize / audio::PEAK_BUCKET];
    assert_eq!(an.len, a.frames, "the analysis has to say how much timeline it covers");
    assert_eq!(an.peaks.len(), a.frames.div_ceil(audio::PEAK_BUCKET));
    assert!(at(11.0).1 < 0.1, "the loud part shows 4 s early: {:?}", at(11.0));
    assert!(at(19.5).1 > 0.4, "nothing drawn at the end: {:?}", at(19.5));
    assert_eq!(at(6.0), (0.0, 0.0), "the cut itself is empty");
}

// ---------------------------------------------------------------- media

#[test]
fn a_measured_speed_survives_a_change_of_condition() {
    let a = SourceAudio::from_interleaved_f32(8000, 1, 16, vec![0.1; 8000]);
    let m = media::find("cassette-type-i").unwrap();
    let mut p = Project::default();
    media::apply_to_project(&mut p, &m, None, None);
    let id = ops::add_source(&mut p, "a.wav", SourceKind::File, true, "Side A", &a);
    p.source_mut(id).unwrap().fx.speed.trim_pct = 1.4;
    let worn = runout_engine::presets::find("cassette-worn").unwrap();
    media::apply_to_project(&mut p, &m, Some(&worn), None);
    assert_eq!(p.source(id).unwrap().fx.speed.trim_pct, 1.4);
    // a deck sets it, and taking the deck off takes its error off too
    let deck = media::DeckProfile { id: "d".into(), name: "D".into(), speed_pct: 0.5, ..Default::default() };
    media::apply_to_project(&mut p, &m, None, Some(&deck));
    assert_eq!(p.source(id).unwrap().fx.speed.trim_pct, 0.5);
    media::apply_to_project(&mut p, &m, None, None);
    assert_eq!(p.source(id).unwrap().fx.speed.trim_pct, 0.0);
}

#[test]
fn switching_to_a_digital_medium_drops_the_speed_correction() {
    let a = SourceAudio::from_interleaved_f32(8000, 1, 16, noise(8000 * 4, 2, 0.2));
    let mut p = Project::default();
    let vhs = media::find("vhs-hifi").or_else(|| media::list().into_iter().find(|m| m.family == media::Family::Video)).unwrap();
    media::apply_to_project(&mut p, &vhs, None, None);
    let id = ops::add_source(&mut p, "a.wav", SourceKind::File, true, "Tape", &a);
    ops::whole_source_track(&mut p, id, &a);
    p.source_mut(id).unwrap().fx.speed = Speed { cents: 40.0, trim_pct: 2.0, ..p.source(id).unwrap().fx.speed.clone() };
    media::apply_to_project(&mut p, &media::find("dat").unwrap(), None, None);
    // the digital chain never resamples, so any ratio but 1 puts every track
    // in the wrong place
    assert_eq!(p.source(id).unwrap().fx.speed.ratio(), 1.0);
    assert_eq!(p.track_range(&p.tracks[0]), Some((0, a.frames)));
    assert!(p.is_passthrough(&p.tracks[0]));
}

#[test]
fn sides_past_the_alphabet_keep_different_names() {
    let n = media::SideNaming::SideAb;
    assert_eq!((n.name(0).as_str(), n.name(25).as_str()), ("Side A", "Side Z"));
    let names: std::collections::BTreeSet<String> = (0..300).map(|i| n.name(i)).collect();
    assert_eq!(names.len(), 300);
}

// ---------------------------------------------------------------- analysis

#[test]
fn a_digital_error_across_a_block_edge_is_found() {
    let d = tmp("edge");
    let rate = 48000u32;
    let mut x = sine(rate, 25.0, 440.0, 0.4);
    // checks run in 10 s blocks; this mute starts 20 samples before an edge
    let at = rate as usize * 10 - 20;
    x[at..at + 200].fill(0.0);
    let f = d.join("dat.wav");
    wav(&f, rate, &[x.clone(), x]);
    let v = audio::verify_bit_perfect(&f).unwrap();
    assert_eq!(v.errors.len(), 1, "{:?}", v.errors);
    assert!((v.errors[0].0 - at as f64 / rate as f64).abs() < 1e-3);
    assert!((v.errors[0].1 - 200.0 / 48.0).abs() < 0.2, "{:?}", v.errors);

    let a = audio::decode_file(&f).unwrap();
    let mut p = Project::default();
    media::apply_to_project(&mut p, &media::find("dat").unwrap(), None, None);
    let id = ops::add_source(&mut p, "dat.wav", SourceKind::File, true, "Tape", &a);
    auto::analyze_media(&mut p, id, &a);
    assert_eq!(p.source(id).unwrap().fx.analysis.errors().len(), 1);
    assert!(p.chain.error_repair.enabled);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn clipping_in_one_channel_is_found() {
    let rate = 44100u32;
    let hot: Vec<f32> = sine(rate, 3.0, 200.0, 1.6).iter().map(|v| v.clamp(-0.98, 0.98)).collect();
    let quiet = noise(hot.len(), 5, 0.2);
    for ch in [[hot.clone(), quiet.clone()], [quiet, hot]] {
        let a = SourceAudio::from_planar(rate, 16, &ch);
        let l = auto::detect_clipping(&a).expect("one clipped channel");
        assert!((l - 20.0 * 0.98f32.log10()).abs() < 0.05, "{l}");
    }
}

#[test]
fn an_event_on_the_edge_of_the_picture_draws() {
    use runout_engine::analysis::{EventKind, MapEvent, TapeAnalysis};
    let mut an = TapeAnalysis::default();
    an.set_dropouts(1, vec![MapEvent { start_s: 60.0, len_s: 0.02, kind: EventKind::Dropout, depth_db: 10.0 }]);
    let place = runout_engine::project::Placement { source_id: 1, start: 0.0, duration: 120.0, ratio: 1.0, rate: 48000 };
    let segs = [tiles::OverlaySeg { place: &place, analysis: &an }];
    let png = tiles::overlay(&segs, tiles::Overlay::Dropouts, 0.0, 60.0, 800, 24, &tiles::Palette::verdigris());
    assert!(!png.is_empty());
}

#[test]
fn a_damaged_curve_file_is_written_again() {
    use runout_engine::dsp::azimuth::AzimuthCurve;
    let d = tmp("curve");
    let mut fx = SourceFx::default();
    fx.analysis.set_azimuth(1, Some(AzimuthCurve { t: vec![1.0, 2.0], us: vec![5.0, 6.0] }));
    fx.analysis.write(&d, 48000).unwrap();
    let f = d.join("analysis").join(fx.analysis.azimuth_curve.clone().unwrap());
    let good = std::fs::read(&f).unwrap();
    // what a full disk or a power cut leaves
    std::fs::write(&f, &good[..10]).unwrap();
    fx.analysis.write(&d, 48000).unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), good);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn recovery_takes_a_capture_that_was_already_closed() {
    // past 4 GB the header is already RF64 if the app died after closing the
    // file and before the side was added
    let d = tmp("rf64");
    let f = d.join("reel.wav");
    let mut w = audio::WavWriter::create(&f, 96000, 2, 24).unwrap();
    w.write_silence((u32::MAX as u64 / 6) + 10_000).unwrap();
    let frames = w.finish().unwrap();
    assert!(audio::wav_info(&f).unwrap().rf64);
    assert!(!audio::repair_wav_header(&f).unwrap());
    assert_eq!(audio::wav_info(&f).unwrap().data_len, frames * 6);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn an_odd_sized_wav_counts_its_pad_byte() {
    let d = tmp("pad");
    let f = d.join("mono24.wav");
    let mut w = audio::WavWriter::create(&f, 48000, 1, 24).unwrap();
    w.write(&[1, 2, 3]).unwrap();
    w.finish().unwrap();
    let b = std::fs::read(&f).unwrap();
    assert_eq!(b.len() % 2, 0);
    assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
    assert_eq!(audio::decode_file(&f).unwrap().read_int_interleaved(0, 3, 24), [1, 2, 3]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn retagging_a_finished_file_in_place_still_works() {
    let d = tmp("retag");
    let dir = d.join("Band/Band - Album");
    let f = dir.join("01. Song.flac");
    std::fs::create_dir_all(&dir).unwrap();
    let ints: Vec<i32> = (0..88200).map(|i| ((i as f64 * 0.05).sin() * 9000.0) as i32).collect();
    export::encode_flac(&f, &ints, 2, 16, 44100).unwrap();
    let o = batch::JobOptions { batch: batch::BatchOptions { cleaned: true, export_root: Some(d.to_string_lossy().to_string()), ..Default::default() }, artist: Some("Band".into()), album: Some("Album".into()), year: Some("1979".into()), ..Default::default() };
    let (mut p, s) = batch::job_project(&[dir.clone()], &o, None, &|_| {}).unwrap();
    run(&mut p, &s).unwrap();
    let a = audio::decode_file(&f).unwrap();
    assert_eq!(a.read_int_interleaved(0, a.frames, 16), ints);
    assert_eq!(runout_engine::project::read_tags(&f).year.as_deref(), Some("1979"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_batch_does_not_write_one_album_over_another() {
    let mut c = batch::Claimed::default();
    let mut p = Project::default();
    p.album.artist = "Band".into();
    p.album.album = "Album".into();
    c.claim(&mut p, Path::new("/rips/Album (first pressing)")).unwrap();
    let e = c.claim(&mut p, Path::new("/rips/Album")).unwrap_err().to_string();
    assert!(e.contains("first pressing"), "{e}");
    p.album.album = "Other".into();
    c.claim(&mut p, Path::new("/rips/Other")).unwrap();
}

#[test]
fn an_edit_in_the_window_keeps_the_analysis_fresh() {
    let rate = 44100u32;
    let a = SourceAudio::from_planar(rate, 16, &[sine(rate, 3.0, 440.0, 0.3)]);
    let mut p = Project::default();
    let id = ops::add_source(&mut p, "a.wav", SourceKind::File, true, "Side A", &a);
    ops::whole_source_track(&mut p, id, &a);
    p.tracks[0].analysis = Some(render::analyze_track(&p, &p.tracks[0], &a).unwrap().analysis);
    // a key past 2^53, the way most are
    assert!(p.analysis_fresh(&p.tracks[0]));
    // what a trip through JavaScript does to a number
    let mut v = serde_json::to_value(&p).unwrap();
    let key = v["tracks"][0]["analysis"]["key"].as_u64().unwrap();
    v["tracks"][0]["analysis"]["key"] = serde_json::json!((key >> 12) << 12);
    v["tracks"][0]["title"] = serde_json::json!("New title");
    let mut back: Project = serde_json::from_value(v).unwrap();
    back.keep_measurements(&p);
    assert_eq!(back.tracks[0].title, "New title");
    assert!(back.analysis_fresh(&back.tracks[0]));
}

#[test]
fn a_new_split_keeps_the_cuts() {
    let j = [Join { start_s: 8.0, end_s: 12.0, xfade_ms: 20.0 }, Join { start_s: 30.0, end_s: 31.0, xfade_ms: 20.0 }];
    let spans = |v: Vec<Join>| v.iter().map(|j| (j.start_s, j.end_s)).collect::<Vec<_>>();
    assert_eq!(spans(cuts::within(&j, 0.0, 10.0)), [(8.0, 10.0)]);
    assert_eq!(spans(cuts::within(&j, 10.0, 40.0)), [(10.0, 12.0), (30.0, 31.0)]);
    assert!(cuts::within(&j, 12.0, 30.0).is_empty());
}

#[test]
fn album_mode_gives_every_track_the_same_gain() {
    let d = tmp("album");
    // the second song is no louder but has one tall peak in it
    let calm = sine(44100, 6.0, 440.0, 0.1);
    let mut tall = calm.clone();
    tall[100_000..100_040].iter_mut().for_each(|v| *v = 0.7);
    wav(&d.join("a.wav"), 44100, &[calm.clone(), calm]);
    wav(&d.join("b.wav"), 44100, &[tall.clone(), tall]);
    let (mut p, s) = plain_project(&[&d.join("a.wav"), &d.join("b.wav")], &d.join("out"));
    p.chain.level.enabled = true;
    p.chain.level.mode = LevelMode::Album;
    p.chain.level.target_lufs = -10.0;
    run(&mut p, &s).unwrap();
    let g: Vec<f32> = p.tracks.iter().map(|t| p.gain_for(t).gain_db).collect();
    assert_eq!(g[0], g[1], "{g:?}");
    assert!(g[0] < 7.0, "the peak decides: {g:?}");
    // track by track, the calm one goes up all the way
    p.chain.level.mode = LevelMode::Track;
    assert!(p.gain_for(&p.tracks[0]).gain_db > g[0] + 1.0);
}

#[test]
fn a_mono_file_counts_on_both_speakers() {
    let x = sine(48000, 5.0, 1000.0, 0.1);
    let (mono, _) = loudness::measure(&[x.clone()], 48000);
    let (stereo, _) = loudness::measure(&[x.clone(), x.clone()], 48000);
    assert!((mono.integrated - stereo.integrated).abs() < 0.05, "{} and {}", mono.integrated, stereo.integrated);
    let whole = loudness::integrated(&SourceAudio::from_planar(48000, 24, &[x])).unwrap();
    assert!((whole - mono.integrated).abs() < 0.05, "{whole}");
}
