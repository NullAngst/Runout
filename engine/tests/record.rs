//! Match to this record, on records made up here: what the platter did, where
//! sides were joined, how the channels sit, and how loud the groove is are all
//! known, so every measurement can be checked against the truth.

use runout_engine::audio::SourceAudio;
use runout_engine::chain::{Chain, SourceFx};
use runout_engine::dsp::loudness;
use runout_engine::project::{Project, SourceKind};
use runout_engine::{auto, batch, channel_balance, export, groove_noise, media, ops, render, rotation, tune};
use std::f64::consts::TAU;

const RATE: u32 = 24000;

struct Rng(u32);
impl Rng {
    /// -1 to 1
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f64 / (1u32 << 23) as f64 - 1.0
    }
}

struct Side {
    seconds: f64,
    rpm: f64,
    /// Which warp: no two sides share one.
    warp: u32,
}

struct Record {
    sides: Vec<Side>,
    /// How much louder left plays, dB.
    left_db: f64,
    /// Surface noise, linear.
    noise: f64,
    /// Bare groove before the music of the first side, seconds.
    lead_in: f64,
}

/// Drums, a bass line in the middle, and chords panned apart that never stop:
/// a live record, with no pause to measure noise in.
fn play(r: &Record) -> SourceAudio {
    let mut rng = Rng(5);
    let (mut l, mut rt) = (Vec::new(), Vec::new());
    let gain = 10f64.powf(r.left_db / 20.0);
    let mut start = 0usize;
    let mut crowd = 0.0;
    for s in &r.sides {
        let mut w = Rng(s.warp * 7919 + 13);
        let lines: Vec<(f64, f64, f64)> = (3..17).map(|h| (h as f64 * s.rpm / 60.0, 0.012 * (0.3 + w.next().abs()), w.next() * TAU)).collect();
        let n = (s.seconds * RATE as f64) as usize;
        for i in 0..n {
            let t = i as f64 / RATE as f64;
            let warp: f64 = lines.iter().map(|(f, a, p)| a * (TAU * f * t + p).sin()).sum();
            let on = if start == 0 { ((t - r.lead_in) / 0.05).clamp(0.0, 1.0) } else { 1.0 };
            let beat = (t * 2.0).fract();
            let bass = 0.2 * (TAU * 60.0 * t).sin() * (-beat * 3.0).exp();
            let chord = |f: f64| 0.05 * ((TAU * f * t).sin() + 0.5 * (TAU * f * 2.51 * t).sin());
            // a crowd is mostly below a few kHz
            crowd += 0.05 * (0.05 * rng.next() - crowd);
            let (a, b) = (bass + chord(330.0) + crowd, bass + chord(415.0) + crowd);
            l.push(((a * on + warp + r.noise * rng.next()) * gain) as f32);
            rt.push((b * on - warp + r.noise * rng.next()) as f32);
        }
        start += n;
    }
    SourceAudio::from_planar(RATE, 24, &[l, rt])
}

fn side(seconds: f64, rpm: f64, warp: u32) -> Side {
    Side { seconds, rpm, warp }
}

#[test]
fn the_warp_gives_the_speed() {
    for (rpm, nominal) in [(33.333, 33.333), (33.6, 33.333), (45.0, 45.0), (44.7, 45.0), (78.26, 78.26)] {
        let a = play(&Record { sides: vec![side(125.0, rpm, 1)], left_db: 0.0, noise: 0.0002, lead_in: 0.0 });
        let r = rotation::measure(&a).unwrap_or_else(|| panic!("{rpm} rpm not found"));
        assert!((r.rpm as f64 / rpm - 1.0).abs() < 5e-4, "{rpm} read as {}", r.rpm);
        assert!((r.nominal - nominal as f32).abs() < 0.01);
        assert!((r.err_pct as f64 - (rpm / nominal - 1.0) * 100.0).abs() < 0.06);
        assert!(r.joins_s.is_empty(), "{:?}", r.joins_s);
    }
}

#[test]
fn a_flat_record_gives_no_speed() {
    let n = RATE as usize * 125;
    let mut rng = Rng(9);
    let x: Vec<f32> = (0..n).map(|i| (0.2 * (TAU * 220.0 * i as f64 / RATE as f64).sin() + 0.01 * rng.next()) as f32).collect();
    let y: Vec<f32> = (0..n).map(|i| (0.2 * (TAU * 330.0 * i as f64 / RATE as f64).sin() + 0.01 * rng.next()) as f32).collect();
    assert_eq!(rotation::measure(&SourceAudio::from_planar(RATE, 24, &[x, y])), None);
}

#[test]
fn joined_sides_are_found_to_the_sample() {
    let a = play(&Record { sides: vec![side(70.0, 45.0, 1), side(80.5, 45.0, 2), side(65.25, 45.0, 3)], left_db: 0.0, noise: 0.0002, lead_in: 0.0 });
    let r = rotation::measure(&a).unwrap();
    assert_eq!(r.joins_s.len(), 2, "{:?}", r.joins_s);
    for (got, want) in r.joins_s.iter().zip([70.0, 150.5]) {
        assert!((got - want).abs() < 2.5 / RATE as f64, "{got} for {want}");
    }
}

#[test]
fn balance_comes_from_the_bass() {
    // the chords lean the other way on purpose
    for db in [-2.0, 0.0, 1.1] {
        let a = play(&Record { sides: vec![side(60.0, 45.0, 1)], left_db: db, noise: 0.0002, lead_in: 0.0 });
        let b = channel_balance::from_bass(&a).unwrap();
        assert!((b.left_db as f64 - db).abs() < 0.1, "{} for {db}", b.left_db);
        assert!(b.side_db < -20.0, "{}", b.side_db);
    }
    let mut mono = Chain::default();
    assert!(!tune::set_balance(&mut mono, None));
}

#[test]
fn music_is_never_learned_as_noise() {
    let live = play(&Record { sides: vec![side(90.0, 45.0, 1)], left_db: 0.0, noise: 0.001, lead_in: 0.0 });
    assert!(auto::learn_noise(&live).is_none(), "learned a crowd as noise");
    let studio = play(&Record { sides: vec![side(90.0, 45.0, 1)], left_db: 0.0, noise: 0.001, lead_in: 3.0 });
    let n = auto::learn_noise(&studio).unwrap();
    assert!(n.to_s <= 3.0, "{} to {}", n.from_s, n.to_s);
    // uniform noise of 0.001: -64.8 dBFS a channel, 3 dB less as mono
    assert!((n.level_above(300.0) + 67.8).abs() < 1.0, "{}", n.level_above(300.0));
}

#[test]
fn bare_groove_between_songs_will_do() {
    let mut ch = play(&Record { sides: vec![side(90.0, 45.0, 1)], left_db: 0.0, noise: 0.0005, lead_in: 0.0 }).read(0, RATE as i64 * 90);
    let mut rng = Rng(3);
    for c in ch.iter_mut() {
        for v in &mut c[RATE as usize * 50..RATE as usize * 50 + 6000] {
            *v = (0.0005 * rng.next()) as f32;
        }
    }
    let a = SourceAudio::from_planar(RATE, 24, &ch);
    let (s, e) = groove_noise::levels(&a).bare_anywhere().unwrap();
    assert!(s >= RATE as usize * 50 && e <= RATE as usize * 50 + 6000, "{s} to {e}");
    let n = auto::learn_noise(&a).unwrap();
    assert!((50.0..50.25).contains(&n.from_s));
}

#[test]
fn the_report_does_not_call_music_a_noise_floor() {
    let studio = play(&Record { sides: vec![side(90.0, 45.0, 1)], left_db: 0.0, noise: 0.001, lead_in: 3.0 });
    let n = auto::learn_noise(&studio).unwrap();
    let mut chain = Chain::default();
    tune::apply(&mut chain, &mut None, &tune::measure(&studio));
    let fx = SourceFx::default();
    let quietest = |from: usize, to: usize| loudness::noise_floor_db(&render::render_range(&studio, &fx, &chain, (from * RATE as usize) as i64, (to - from) * RATE as usize, false, false, false).out, RATE);
    assert!(export::reaches_the_noise(quietest(0, 3), &studio, &fx, &chain, &n), "the lead-in is noise");
    assert!(!export::reaches_the_noise(quietest(10, 80), &studio, &fx, &chain, &n), "the music is not");
}

#[test]
fn matching_sets_the_stages_and_says_why() {
    let a = play(&Record { sides: vec![side(70.0, 45.0, 1), side(70.0, 45.0, 2)], left_db: 1.1, noise: 0.0001, lead_in: 0.0 });
    let mut p = Project::default();
    p.as_captured();
    assert!(tune::on_arrival(&p));
    let m = media::find(media::COMPLETE_VINYL).unwrap();
    media::apply_to_project(&mut p, &m, None, None);
    assert!(tune::on_arrival(&p));
    let id = ops::add_source(&mut p, "all.wav", SourceKind::File, true, &m.side_naming.name(0), &a);
    assert_eq!(p.sources[0].name, "Complete capture");
    assert!(!tune::on_arrival(&p), "only the first one sets the stages");
    let notes = tune::match_project(&mut p, id, &tune::measure(&a)).join("\n");
    let c = &p.chain;
    assert!(c.declick.isolation_db > 0.0 && !c.decrackle.enabled, "{notes}");
    assert!(!c.declick.treble, "no clicks on it to tell the treble by");
    assert!(!c.denoise.enabled, "nothing to learn the noise from: {notes}");
    assert_eq!(c.channel.balance_db, 1.1);
    assert_eq!(c.rumble.mono_below_hz, 80.0);
    assert_eq!(p.sources[0].fx.speed.captured, 45.0, "a complete capture takes its speed from the record");
    assert_eq!(p.sources[0].fx.speed.ratio(), 1.0, "and is not resampled for it");
    assert!(notes.contains("45.00 rpm") && notes.contains("1:10") && notes.contains("1.1 dB"), "{notes}");
    // a project somebody has set up by hand is left alone
    let mut own = Project::default();
    own.chain.declick.threshold_db = 15.0;
    assert!(!tune::on_arrival(&own));
}

#[test]
fn platter_speed_is_corrected_on_request() {
    let r = |rpm: f32, nominal: f32| rotation::Rotation { rpm, nominal, err_pct: (rpm / nominal - 1.0) * 100.0, joins_s: vec![] };
    let mut s = SourceFx::default().speed;
    tune::set_speed(&mut s, &r(33.5, 33.333));
    assert!((s.trim_pct - 0.5).abs() < 0.02 && (s.ratio() - 1.0 / 1.005).abs() < 1e-4);
    // on speed: nothing to resample
    tune::set_speed(&mut s, &r(33.34, 33.333));
    assert_eq!(s.ratio(), 1.0);
    // a 45 in a project set to 33 1/3 still plays as captured
    tune::set_speed(&mut s, &r(45.0, 45.0));
    assert_eq!((s.captured, s.ratio()), (45.0, 1.0));
}

#[test]
fn mono_bass_takes_the_warp_and_leaves_the_music() {
    let a = play(&Record { sides: vec![side(20.0, 45.0, 1)], left_db: 0.0, noise: 0.0, lead_in: 0.0 });
    let mut c = Chain::passthrough();
    c.rumble.enabled = true;
    c.rumble.freq_hz = 5.0;
    let run = |c: &Chain, from: i64, len: usize| render::render_range(&a, &SourceFx::default(), c, from, len, false, false, false).out;
    let plain = run(&c, 0, a.frames);
    c.rumble.mono_below_hz = 80.0;
    let folded = run(&c, 0, a.frames);
    let mid = |x: &[Vec<f32>], i: usize| x[0][i] + x[1][i];
    let rms = |v: Vec<f32>| (v.iter().map(|v| v * v).sum::<f32>() / v.len() as f32).sqrt();
    let all = RATE as usize..a.frames - RATE as usize;
    assert!(rms(all.clone().map(|i| mid(&plain, i) - mid(&folded, i)).collect()) < 1e-6, "the middle changed");
    // the difference is warp plus the panned chords; only the chords stay
    let chords = 0.05 * (1.25f32).sqrt();
    let side = rms(all.map(|i| 0.5 * (folded[0][i] - folded[1][i])).collect());
    assert!((side / (chords / 2.0) - 1.0).abs() < 0.03, "{side}");
    // a preview block is the export
    let block = run(&c, 100_000, 50_000);
    let worst = (0..50_000).map(|i| (block[0][i] - folded[0][100_000 + i]).abs()).fold(0.0f32, f32::max);
    assert!(worst < 1e-4, "{worst}");
}

#[test]
fn old_chains_are_saved_as_they_were() {
    let txt = serde_json::to_string(&Chain::default()).unwrap();
    assert!(!txt.contains("isolation_db") && !txt.contains("treble") && !txt.contains("mono_below_hz"));
    let mut c = Chain::default();
    c.declick.isolation_db = 4.0;
    assert!(!c.new_stages_default());
    assert_eq!(serde_json::from_str::<Chain>(&serde_json::to_string(&c).unwrap()).unwrap(), c);
}

#[test]
fn matching_is_for_vinyl() {
    let d = std::env::temp_dir().join(format!("runout-match-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("tape.wav");
    let a = play(&Record { sides: vec![side(4.0, 45.0, 1)], left_db: 0.0, noise: 0.001, lead_in: 0.0 });
    runout_engine::audio::write_source_wav(&f, &a).unwrap();
    let mut o = batch::JobOptions { medium: Some("cassette-type-i".into()), ..Default::default() };
    o.batch.match_record = true;
    let e = batch::job_project(&[f.clone()], &o, None, &|_| {}).err().unwrap().to_string();
    assert!(e.contains("vinyl"), "{e}");
    o.medium = None;
    batch::job_project(&[f], &o, None, &|_| {}).unwrap();
    let _ = std::fs::remove_dir_all(&d);
}
