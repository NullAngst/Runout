//! Somebody talking on a mono record, made up here, with dirt in the walls of
//! the groove. What was said is known, so it can be checked to the sample.

use runout_engine::audio::SourceAudio;
use runout_engine::chain::{Chain, ChannelModeKind, SourceFx};
use runout_engine::dsp::{biquad, both_walls, resample};
use runout_engine::project::{Project, SourceKind};
use runout_engine::{album_match, auto, low_end, media, mono_record, ops, render, tune};
use std::f64::consts::TAU;
use std::sync::Arc;

const RATE: u32 = 48000;

struct Rng(u32);
impl Rng {
    /// -1 to 1
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f64 / (1u32 << 23) as f64 - 1.0
    }
}

/// Where a T is said.
fn ts(seconds: usize) -> Vec<usize> {
    (0..seconds * 2).filter(|i| i % 4 != 3).map(|i| i * RATE as usize / 2 + 9000).collect()
}

/// Half a second a word: a vowel, then a T. Every fourth word is a pause.
fn talk(seconds: usize) -> Vec<f32> {
    let fs = RATE as f64;
    let mut x: Vec<f32> = (0..seconds * RATE as usize)
        .map(|i| {
            let (word, t) = (i / (RATE as usize / 2), (i % (RATE as usize / 2)) as f64 / fs);
            if word % 4 == 3 || t > 0.17 {
                return 0.0;
            }
            let pitch = 110.0 + 10.0 * (word % 3) as f64;
            let loud = (t / 0.02).min((0.17 - t) / 0.03).clamp(0.0, 1.0);
            (0.06 * loud * (1..25).map(|h| (TAU * pitch * h as f64 * t + h as f64).sin() / (1.0 + (h as f64 / 6.0).powi(2))).sum::<f64>()) as f32
        })
        .collect();
    let mut rng = Rng(77);
    for at in ts(seconds) {
        // the tongue lets go, then breath
        let mut breath = 0.0;
        for i in 0..1400 {
            let t = i as f64 / fs;
            breath += 0.5 * (rng.next() - breath);
            let burst = -0.15 * (-0.5 * ((t - 150e-6) / 30e-6).powi(2)).exp();
            x[at + i] += (burst + 0.03 * breath * (1.0 - (-t / 1e-3).exp()) * (-t / 6e-3).exp()) as f32;
        }
    }
    // no voice goes this low, and no studio lets it through
    biquad::run_cascade_zero_phase(&biquad::butter_highpass(fs, 95.0, 8), &mut x);
    x
}

/// Clicks in one wall or the other, `each` samples apart.
fn dirt(n: usize, each: usize, seed: u32) -> [Vec<f32>; 2] {
    let mut rng = Rng(seed);
    let mut walls = [vec![0.0f32; n], vec![0.0f32; n]];
    let mut at = 3000;
    while at + 400 < n {
        let wall = usize::from(rng.next() > 0.0);
        let size = 0.02 * 10f64.powf(0.6 * rng.next());
        for i in 0..200 {
            let t = (i as f64 - 15.0) / RATE as f64;
            let after = if t > 0.0 { -0.15 * (-t / 700e-6).exp() } else { 0.0 };
            walls[wall][at + i] += (size * ((-0.5 * (t / 18e-6).powi(2)).exp() + after)) as f32;
        }
        at += (each as f64 * (1.0 + 0.5 * rng.next())) as usize;
    }
    walls
}

/// The record: `left_db` louder on the left, the right wall `late` seconds late.
fn play(said: &[f32], dirt: &[Vec<f32>; 2], left_db: f64, late: f64) -> SourceAudio {
    play_noisy(said, dirt, left_db, late, 1.2e-4)
}

fn play_noisy(said: &[f32], dirt: &[Vec<f32>; 2], left_db: f64, late: f64, noise: f64) -> SourceAudio {
    let mut rng = Rng(3);
    let gain = 10f64.powf(left_db / 20.0);
    let mut wall = |w: usize| -> Vec<f32> {
        said.iter()
            .enumerate()
            .map(|(i, v)| {
                let warp = 0.004 * (TAU * 9.0 * i as f64 / RATE as f64).sin() * if w == 0 { 1.0 } else { -1.0 };
                (*v as f64 + dirt[w][i] as f64 + warp + noise * rng.next()) as f32
            })
            .collect()
    };
    let (l, r) = (wall(0), wall(1));
    SourceAudio::from_planar(RATE, 24, &[l.iter().map(|v| (*v as f64 * gain) as f32).collect(), resample::frac_delay(&r, late * RATE as f64)])
}

fn clean(a: &SourceAudio, p: &Project, sid: u64) -> Vec<Vec<f32>> {
    render::render_range(a, &p.source(sid).unwrap().fx, &p.chain, 0, a.frames, false, false, false).out
}

/// Peak of what is sharp around `at`.
fn sharp(x: &[f32], at: usize) -> f32 {
    (at..at + 20).map(|i| (x[i] - 0.5 * (x[i - 4] + x[i + 4])).abs()).fold(0.0, f32::max)
}

#[test]
fn a_mono_record_is_known_by_its_walls() {
    let said = talk(40);
    let d = dirt(said.len(), 4000, 5);
    let w = mono_record::measure(&play(&said, &d, 0.9, 10e-6)).expect("both walls hold the same");
    assert!((w.left_db - 0.9).abs() < 0.05, "{} dB", w.left_db);
    // the right one is late, so it has to come 10 us sooner
    assert!((w.lag.mean() + 10.0).abs() < 1.5, "{} us", w.lag.mean());

    // the voice in the middle, a guitar a little to each side
    let guitar = |f: f64| -> Vec<f32> { said.iter().enumerate().map(|(i, v)| v + (0.03 * (TAU * f * i as f64 / RATE as f64).sin()) as f32).collect() };
    assert!(mono_record::measure(&SourceAudio::from_planar(RATE, 24, &[guitar(440.0), guitar(554.0)])).is_none(), "that is stereo");
    assert!(mono_record::measure(&SourceAudio::from_planar(RATE, 24, &[said.clone(), said.clone()])).is_none(), "one channel twice has nothing to tell");
    assert!(mono_record::measure(&SourceAudio::from_planar(RATE, 24, &[said])).is_none());
}

#[test]
fn match_takes_the_dirt_and_leaves_what_was_said() {
    let said = talk(40);
    let d = dirt(said.len(), 1200, 5);
    let a = play(&said, &d, 0.9, 10e-6);
    let mut p = Project::default();
    let sid = ops::add_source(&mut p, "a", SourceKind::Folder, true, "a", &a);
    let notes = tune::match_project(&mut p, sid, &tune::measure(&a)).join("\n");
    assert_eq!(p.chain.channel_mode.mode, ChannelModeKind::BothWalls, "{notes}");
    assert!(notes.contains("mono recording") && notes.contains("under 50 Hz"), "{notes}");
    p.chain.rumble.enabled = false;
    p.chain.denoise.enabled = false;

    let run = |mode: ChannelModeKind| {
        let mut p = p.clone();
        p.chain.channel_mode.mode = mode;
        let out = clean(&a, &p, sid);
        assert_eq!(out.len(), 1);
        // how loud the Ts still are, and what else is left where nobody speaks
        let mut kept: Vec<f32> = ts(40).iter().map(|at| sharp(&out[0], *at) / sharp(&said, *at)).collect();
        kept.sort_by(f32::total_cmp);
        let quiet = (0..said.len()).step_by(960).filter(|i| *i > 48000 && i + 960 < said.len() && said[*i..i + 960].iter().all(|v| *v == 0.0));
        let ticks = quiet.map(|i| sharp(&out[0], i + 400)).fold(0.0f32, f32::max);
        (kept[kept.len() / 20], ticks)
    };
    let (kept, left) = run(ChannelModeKind::BothWalls);
    let (summed, _) = run(ChannelModeKind::MonoSum);
    assert!(kept > 0.93, "one T in 20 is down to {kept}");
    assert!(left < 0.004, "a tick of {left} is left");
    // what this is for: with the walls summed first nobody can tell them apart
    assert!(summed < 0.5, "{summed}");
}

#[test]
fn what_one_wall_has_does_not_come_through() {
    let said = talk(6);
    let d = dirt(said.len(), 1500, 9);
    let (l, r): (Vec<f32>, Vec<f32>) = (0..said.len()).map(|i| (said[i] + d[0][i], said[i] + d[1][i])).unzip();
    let error = |x: &[f32]| (x.iter().zip(&said).skip(4800).map(|(a, b)| ((a - b) as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt();
    let sum: Vec<f32> = l.iter().zip(&r).map(|(l, r)| 0.5 * (l + r)).collect();
    let (merged, diff) = both_walls::merge(&l, &r, 0, RATE);
    assert!(error(&merged) < 0.35 * error(&sum), "{} of {}", error(&merged), error(&sum));

    // two walls without dirt are the recording
    let (same, _) = both_walls::merge(&said, &said, 0, RATE);
    assert!(error(&same) < 1e-6, "{}", error(&same));

    // a T is in both, a click is not
    let hits = ts(6);
    assert!(hits.iter().filter(|at| both_walls::alike(&merged, &diff, **at + 7, RATE)).count() >= hits.len() - 1);
    // and a block comes out like the whole
    let (from, to) = (100_003usize, 180_001usize);
    let (block, _) = both_walls::merge(&l[from..to], &r[from..to], from as i64, RATE);
    let edge = 14400;
    let off = (edge..to - from - edge).map(|i| (block[i] - merged[from + i]).abs()).fold(0.0f32, f32::max);
    assert!(off < 1e-5, "off by {off}");
}

#[test]
fn one_stereo_song_keeps_the_record_stereo() {
    let said = talk(20);
    let d = dirt(said.len(), 4000, 5);
    let mono = Arc::new(play(&said, &d, 0.0, 0.0));
    let wide: Vec<f32> = said.iter().enumerate().map(|(i, v)| v + (0.05 * (TAU * 500.0 * i as f64 / RATE as f64).sin()) as f32).collect();
    let stereo = Arc::new(SourceAudio::from_planar(RATE, 24, &[said.clone(), wide]));
    let run = |files: &[Arc<SourceAudio>], p: &mut Project| {
        let found = album_match::measure(files, &mut |_| {});
        let ids: Vec<u64> = files.iter().map(|a| ops::add_source(p, "x", SourceKind::Folder, true, "x", a)).collect();
        album_match::apply(p, &ids.into_iter().zip(found).collect::<Vec<_>>());
    };
    let mut p = Project::default();
    run(&[mono.clone(), mono.clone()], &mut p);
    assert!(p.chain.channel_mode.both_walls());
    assert!(p.sources.iter().all(|s| s.fx.analysis.azimuth().is_some()));
    // another record in the same project, with one song in stereo
    run(&[mono.clone(), stereo.clone()], &mut p);
    assert_eq!(p.chain.channel_mode, Chain::default().channel_mode);
    // a Mono LP goes back to the sum instead
    let mut p = Project::default();
    media::apply_to_project(&mut p, &media::find("vinyl-mono-lp").unwrap(), None, None);
    let own = p.chain.channel_mode.clone();
    run(&[mono.clone(), mono], &mut p);
    assert!(p.chain.channel_mode.both_walls());
    run(&[stereo.clone(), stereo], &mut p);
    assert_eq!(p.chain.channel_mode, own);
}

/// On a crackly stereo record, Decrackle used to take the edge of every T: a
/// voice in the middle is alike in both channels, and crackle is not.
#[test]
fn decrackle_leaves_a_voice_in_the_middle_alone() {
    let said = talk(20);
    let d = dirt(said.len(), 1200, 5);
    // loud enough that a T is no click to Declick
    let a = play_noisy(&said, &d, 0.0, 0.0, 3e-3);
    let mut chain = Chain::default();
    tune::set_declick(&mut chain, true, false);
    tune::set_decrackle(&mut chain, true);
    chain.declick.threshold_db = 40.0;
    chain.rumble.enabled = false;
    chain.denoise.enabled = false;
    let out = render::render_range(&a, &SourceFx::default(), &chain, 0, a.frames, false, false, true);
    assert!(out.clicks.len() > 100, "it still takes crackle: {}", out.clicks.len());
    let mut kept: Vec<f32> = ts(20).iter().map(|at| sharp(&out.out[0], *at) / sharp(&said, *at)).collect();
    kept.sort_by(f32::total_cmp);
    assert!(kept[kept.len() / 5] > 0.9, "one T in five is down to {}", kept[kept.len() / 5]);
}

#[test]
fn a_voice_alone_has_nothing_down_low() {
    let said = talk(40);
    let none = [vec![0.0; said.len()], vec![0.0; said.len()]];
    assert!(low_end::is_empty(&play(&said, &none, 0.0, 0.0)));
    // a bass drum, four times in 40 seconds
    let drum: Vec<f32> = said.iter().enumerate().map(|(i, v)| {
        let t = (i as f64 / RATE as f64) % 5.0;
        v + (0.2 * (TAU * 45.0 * t).sin() * (-t * 4.0).exp()) as f32
    }).collect();
    assert!(!low_end::is_empty(&play(&drum, &none, 0.0, 0.0)));

    // noise that is fine under a band is not next to a voice that gets lifted
    let a = play(&said, &none, 0.0, 0.0);
    let n = auto::learn_noise_at(&a, 80000, 94000).unwrap();
    let mut chain = Chain::default();
    let quiet = tune::set_denoise(&mut chain, Some(&n), 0.0, false).unwrap();
    assert!(!chain.denoise.enabled, "{quiet}");
    let lifted = tune::set_denoise(&mut chain, Some(&n), 12.0, true).unwrap();
    assert!((lifted - quiet - 12.0).abs() < 0.01);
    assert!(chain.denoise.enabled, "{lifted}");
}
