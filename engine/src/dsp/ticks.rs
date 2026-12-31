//! Click repair that tells a click from a loud guitar.
//!
//! `declick` flags every edge the music's own model cannot explain. On a calm
//! recording that is the dirt in the groove. On distorted guitars, drums and
//! applause it is also most of the attack, and rebuilding those dulls them.
//! This one knows more about dirt:
//!
//! - What it looks like. A stylus hitting dirt jumps for some 60 microseconds.
//!   The phono preamp then plays that hit through the RIAA curve, which is what
//!   gives a click its tail. So the hit is looked for, not the click, and that
//!   finds clicks far below where a single sample stands out. It also makes the
//!   tail something to work out from the hit instead of something to guess.
//! - Where it is. Dirt sits on one wall of the groove, so it is mostly in one
//!   channel, and what the other channel plays says what the music was.
//! - It stands alone. A string or a drum throws up one sharp edge after
//!   another, all about as tall. A click has nothing like it within 30 ms.
//! - It heals. Take it out and what is around it is ordinary again. Take a
//!   slice out of a drum hit and the rest of the hit is still there.
//! - Big ones are rare. A record has a lot of small clicks and few loud ones,
//!   no matter how loud the music is. Loud guitars throw up something that
//!   just about passes for a big click several times a second. So the bigger
//!   it is, the further it has to stand out.
//! - Nothing rings after it. A snap, a pick or a synth starts with an edge like
//!   a click and goes on for some milliseconds. After dirt, the music is as loud
//!   as it was before.
//! - It is not on the beat. The beater of a kick drum is as short as a click,
//!   but it is in the middle, so both channels jump at once and the same way.

use super::both_walls;
use super::declick::{clean_fit, Click};
use super::lpc;

#[derive(Clone, Copy, Debug)]
pub struct TickParams {
    /// How far above the noise level a click must be, in dB.
    pub threshold_db: f32,
    /// Longest hit, in samples, the tail the preamp gives it not included.
    pub max_len: usize,
    /// AR model order.
    pub order: usize,
    /// How far a click must stand above its neighbours, in dB.
    pub isolation_db: f32,
    /// Leave out what stops short of 17 kHz. Dirt hits the stylus after the
    /// recording was made, so it goes on where the recording ends. Only for a
    /// record and cartridge where clicks do get that far: see `past_17k`.
    pub treble: bool,
    pub rate: u32,
}

/// Samples the music is modelled over at a time, and how many more either side
/// go into the model.
const FRAME: usize = 4096;
const CONTEXT: usize = 512;
/// The other channel predicts this one from this many samples either side, so
/// a cartridge that hears one channel a hair later does not matter.
const LAGS: usize = 2;
/// Places tried for the peak: a sample early, right there, and a sample late.
const SHIFTS: usize = 3;
/// Times to look again: once a big click is gone, the one next to it shows.
const PASSES: usize = 3;
/// How tall the neighbours get over the noise level where nothing but noise is
/// going on, and in busy music.
const CALM: f32 = 4.3;
const BUSY: f32 = 5.2;
/// Above 17 kHz against 10 kHz: a hit below this stops short, one above that
/// goes all the way, dB. Looked at up to 18.5 kHz, since a 44.1 kHz capture is
/// often already on its way down at 19.
const PAST: (f64, f64) = (17000.0, 18500.0);
const STOPS_DB: f64 = -18.5;
const FULL_DB: f64 = -10.7;
/// As little as a hit next to certain dirt may have.
const DULLEST_DB: f64 = -30.0;
/// How tall plain noise gets within a few milliseconds.
const NOISE_PEAKS: f32 = 3.6;
/// How far over the noise level a click with a peak of RARE_FROM_DB has to be,
/// and how much further for every dB more. Real clicks get some eight times
/// rarer per 12 dB, while what loud music throws up by chance gets rarer the
/// further out it is: below this line it is likelier the music.
const RARE_FROM_DB: f32 = -36.0;
const RARE_BAR: f32 = 8.0;
const RARE_PER_DB: f32 = 0.25;
/// A hit in both channels, this alike and this close in size, was recorded:
/// kick drums are in the middle.
const IN_STEP: f64 = 0.2;
const BOTH_JUMP: f32 = 0.35;
/// This many times its neighbours and it is dirt, no matter how it looks.
const TOWERS: f32 = 8.0;
/// A hit that seems to stop short of 17 kHz is dirt after all when it is over in
/// BRIEF seconds and this many times its neighbours: a stylus thrown one way and
/// straight back has a notch right there, while a tap on a guitar takes longer.
/// FAR times its neighbours it may take longer too, if it is no more than
/// JUST_DB short of the treble it should have.
const BRIEF: f32 = 125e-6;
const CLEAR: f32 = 3.5;
const FAR: f32 = 12.0;
const JUST_DB: f64 = 5.0;
/// This much louder right after a hit than before it, in dB, and the hit set
/// something ringing. Under RING_SHARE of the click it does not count.
const RINGS_DB: f32 = 9.0;
const RING_SHARE: f32 = 0.04;
/// Where that is heard: a snap or a pick for some milliseconds, a synth for a
/// handful of quick swings.
const RINGS: [Ring; 2] = [
    Ring { hz: (1500.0, 6000.0), after: (0.8e-3, 2.2e-3), half: 0.67e-3 },
    Ring { hz: (2500.0, 8000.0), after: (0.3e-3, 0.9e-3), half: 0.5e-3 },
];
/// What it is compared with, in seconds from the hit. The calmer of the two
/// counts, since a hit in the other wall may be in one of them.
const RING_BEFORE: [(f64, f64); 2] = [(-5e-3, -0.8e-3), (-12e-3, -5e-3)];
struct Ring {
    hz: (f64, f64),
    /// Seconds from the hit.
    after: (f64, f64),
    /// Reach of the filter that lets `hz` through, in seconds.
    half: f64,
}
/// Time constants of the RIAA playback curve, in seconds.
const RIAA: [f64; 3] = [3180e-6, 318e-6, 75e-6];
/// Hits looked for, as (when, how wide, how tall) bumps in seconds from the
/// peak: a bare one, ones where the stylus swings back after, before or on both
/// sides, and a wide one.
const HITS: [&[(f64, f64, f64)]; 5] = [
    &[(0.0, 18e-6, 1.0)],
    &[(0.0, 18e-6, 1.0), (45e-6, 18e-6, -0.5)],
    &[(-45e-6, 18e-6, -0.5), (0.0, 18e-6, 1.0)],
    &[(-50e-6, 20e-6, -0.4), (0.0, 20e-6, 1.0), (60e-6, 22e-6, -0.45)],
    &[(0.0, 45e-6, 1.0)],
];
/// The part of a hit before its peak, in seconds.
const RISE: f64 = 100e-6;
/// What a hit is expected to be: how tall it may get over which stretch, in
/// seconds from a peak of 1.
struct Kind {
    /// Samples that go up and down as they like.
    spike: &'static [(f64, f64, f64)],
    /// Samples that move together, like the slope of a third of a millisecond
    /// that leads up to most hits. Small, but it decides how loud the tail is.
    slope: &'static [(f64, f64, f64)],
}
/// The usual one, a wide one, a stylus thrown and landing again, and a scrape.
const KINDS: [Kind; 4] = [
    Kind { spike: &[(-100e-6, -30e-6, 0.3), (-30e-6, 30e-6, 0.8), (30e-6, 100e-6, 0.3)], slope: &[(-330e-6, -20e-6, 0.08), (60e-6, 200e-6, 0.03)] },
    Kind { spike: &[(-150e-6, 170e-6, 0.5)], slope: &[(-400e-6, 300e-6, 0.12)] },
    Kind { spike: &[(-600e-6, 500e-6, 0.5)], slope: &[(-700e-6, 600e-6, 0.15)] },
    Kind { spike: &[(-250e-6, 1250e-6, 0.35)], slope: &[(-350e-6, 1300e-6, 0.1)] },
];
/// Which of the neighbours counts, from the tallest down. A scratch is several
/// clicks in a row, and where treble tells them from music they may be more.
const PEERS: usize = 3;
const PEERS_TREBLE: usize = 5;
/// Hits taken out together at most, in calm and in busy music, and which of the
/// KINDS those may be.
const CRUMBS: usize = 5;
const CRUMBS_BUSY: usize = 3;
const CRUMB_KINDS: usize = 2;
/// How far samples of a slope move together, in seconds.
const TOGETHER: f64 = 120e-6;
/// How far off zero all samples of a hit may add up, for a peak of 1. The
/// stylus lands where it took off, so its ups and downs all but cancel. Without
/// this, a slow swing of the music goes into the tail and out with the click.
const LANDS: f64 = 1.0;

/// What the music is like in one frame, and what a click would look like in it.
struct Frame {
    /// Prediction-error filter.
    c: Vec<f64>,
    /// What a one-sample hit looks like in the prediction error: the filter
    /// after the RIAA curve.
    hit: Vec<f64>,
    /// This channel's prediction error, told from the other's.
    from_other: [f64; 2 * LAGS + 1],
    /// Energy of each of the HITS in the prediction error, as a square root.
    norms: Vec<f64>,
    /// Noise level of the prediction error: on its own, and with the other
    /// channel's part taken out.
    sigma: [f32; 2],
    /// The same for the other channel, through this one's filter.
    sigma_other: f32,
}

/// Which prediction error a click was found in.
const ALONE: usize = 0;
const AGAINST: usize = 1;

/// Repairs every channel in place. `abs0` is the absolute sample index of the
/// first sample: frames sit on a fixed grid, so a block render decides the same
/// as a full one.
///
/// Above 48 kHz the search runs on a copy at 48 kHz or a little under, and only
/// the clicks go back up. No cartridge puts much of a click above that, and it
/// makes a record come out the same at every sample rate.
pub fn process(ch: &mut [Vec<f32>], abs0: i64, prm: &TickParams) -> Vec<Vec<Click>> {
    search(ch, None, abs0, prm).into_iter().map(|v| v.into_iter().map(|f| f.click).collect()).collect()
}

/// The same for a mono record: `x` is what its two walls have in common, `diff`
/// what they do not. What hits both walls alike was cut into them.
pub fn process_mono_record(x: &mut Vec<f32>, diff: &[f32], abs0: i64, prm: &TickParams) -> Vec<Click> {
    search(std::slice::from_mut(x), Some(diff), abs0, prm).into_iter().flatten().map(|f| f.click).collect()
}

/// How many clicks there are in `ch`, and how many of those go on past 17 kHz.
pub fn past_17k(ch: &[Vec<f32>], abs0: i64, prm: &TickParams) -> (usize, usize) {
    let found = search(&mut ch.to_vec(), None, abs0, &TickParams { treble: false, ..*prm });
    let all: Vec<Found> = found.into_iter().flatten().collect();
    (all.len(), all.iter().filter(|f| f.treble_db > FULL_DB).count())
}

#[derive(Clone, Copy)]
struct Found {
    click: Click,
    /// The hit above 17 kHz against 10 kHz, in dB.
    treble_db: f64,
}

fn search(ch: &mut [Vec<f32>], diff: Option<&[f32]>, abs0: i64, prm: &TickParams) -> Vec<Vec<Found>> {
    let step = ((prm.rate as f64 / 48000.0).round() as usize).max(1);
    if step == 1 {
        return at_rate(ch, diff, abs0, prm);
    }
    let first = (-abs0).rem_euclid(step as i64) as usize;
    let filter = Between::new(step);
    let low: Vec<Vec<f32>> = ch.iter().map(|x| filter.down(x, first)).collect();
    let mut clean = low.clone();
    let p = TickParams { rate: prm.rate / step as u32, max_len: (prm.max_len / step).max(1), order: (prm.order / step).max(24), ..*prm };
    let diff = diff.map(|d| filter.down(d, first));
    let found = at_rate(&mut clean, diff.as_deref(), (abs0 + first as i64) / step as i64, &p);
    for ((x, low), clean) in ch.iter_mut().zip(&low).zip(&clean) {
        filter.take_out(x, first, low, clean);
    }
    found.into_iter().map(|v| v.into_iter().map(|f| Found { click: Click { pos: f.click.pos * step + first, len: f.click.len * step, size: f.click.size }, ..f }).collect()).collect()
}

/// Goes between a high sample rate and a `step` times lower one.
struct Between {
    step: usize,
    /// One half of a symmetric low-pass, the middle first.
    half: Vec<f32>,
}

impl Between {
    fn new(step: usize) -> Between {
        const REACH: usize = 32;
        let n = REACH * step;
        let half = (0..n)
            .map(|i| {
                let t = i as f64 / step as f64;
                let sinc = if i == 0 { 0.95 } else { (std::f64::consts::PI * 0.95 * t).sin() / (std::f64::consts::PI * t) };
                (sinc * (0.5 + 0.5 * (std::f64::consts::PI * i as f64 / n as f64).cos())) as f32
            })
            .collect();
        Between { step, half }
    }

    fn down(&self, x: &[f32], first: usize) -> Vec<f32> {
        (first..x.len())
            .step_by(self.step)
            .map(|i| {
                let at = |j: Option<usize>| j.and_then(|j| x.get(j)).copied().unwrap_or(0.0);
                let sides: f32 = self.half.iter().enumerate().skip(1).map(|(k, h)| h * (at(i.checked_sub(k)) + at(i.checked_add(k)))).sum();
                (self.half[0] * x[i] + sides) / self.step as f32
            })
            .collect()
    }

    /// Takes what went from `low` to `clean` out of x.
    fn take_out(&self, x: &mut [f32], first: usize, low: &[f32], clean: &[f32]) {
        for (j, (a, b)) in low.iter().zip(clean).enumerate() {
            let d = a - b;
            if d == 0.0 {
                continue;
            }
            let mid = first + j * self.step;
            let from = (mid + 1).saturating_sub(self.half.len());
            let to = (mid + self.half.len()).min(x.len());
            for (i, v) in x[from..to].iter_mut().enumerate() {
                *v -= d * self.half[(from + i).abs_diff(mid)];
            }
        }
    }
}

fn at_rate(ch: &mut [Vec<f32>], diff: Option<&[f32]>, abs0: i64, prm: &TickParams) -> Vec<Vec<Found>> {
    let pair = ch.len() == 2 && ch[0].len() == ch[1].len();
    if pair && ch[0] == ch[1] {
        // a mono file with two channels: it has to stay one
        let found = one_channel(&mut ch[0], None, None, abs0, prm);
        ch[1] = ch[0].clone();
        return vec![found.clone(), found];
    }
    let mut found: Vec<Vec<Found>> = vec![Vec::new(); ch.len()];
    // a big click in one channel leaks a small copy into the other. That one
    // only shows once the big one is gone, so the first channel goes twice
    let order: Vec<usize> = if pair { vec![0, 1, 0] } else { (0..ch.len()).collect() };
    for i in order {
        let mut x = std::mem::take(&mut ch[i]);
        found[i].extend(one_channel(&mut x, if pair { Some(&ch[1 - i]) } else { None }, diff, abs0, prm));
        found[i].sort_by_key(|f| f.click.pos);
        ch[i] = x;
    }
    found
}

fn one_channel(x: &mut [f32], other: Option<&Vec<f32>>, diff: Option<&[f32]>, abs0: i64, prm: &TickParams) -> Vec<Found> {
    let n = x.len();
    let p = prm.order;
    if n < FRAME / 2 + 2 * p {
        return Vec::new();
    }
    let k = 10f32.powf(prm.threshold_db / 20.0);
    let need = 10f32.powf(prm.isolation_db / 20.0);
    let hits = Hits::new(prm.rate);
    let off = abs0.rem_euclid(FRAME as i64) as usize;
    let frame_of = |i: usize| (i + off) / FRAME;
    let mut frames: Vec<Option<Frame>> = Vec::new();
    // how much each sample looks like a hit, in both errors
    let mut look = [vec![0.0f32; n], vec![0.0f32; n]];
    for f in 0..(n + off).div_ceil(FRAME) {
        let f0 = (f * FRAME).saturating_sub(off);
        let f1 = ((f + 1) * FRAME).saturating_sub(off).min(n);
        let frame = if f1 > f0 { frame(x, other, f0, f1, k, p, &hits) } else { None };
        if let Some(fr) = &frame {
            fill(x, other, fr, &hits, f0, f1, &mut look);
        }
        frames.push(frame);
    }

    let mut out: Vec<Found> = Vec::new();
    let side = prm.rate as usize / 2000;
    for _ in 0..PASSES {
        let before = out.len();
        let mut i = p + LAGS;
        while i < n {
            let Some(fr) = &frames[frame_of(i)] else {
                i += 1;
                continue;
            };
            // the other channel knows more, so it is asked first
            for view in if other.is_some() { [AGAINST, ALONE].as_slice() } else { &[ALONE] } {
                let l = &look[*view];
                if l[i] <= k * fr.sigma[*view] || l[i.saturating_sub(side)..(i + side).min(n)].iter().any(|o| *o > l[i]) {
                    continue;
                }
                let (strict, among) = neighbours(l, i, prm);
                // one of several in a row, like a scratch, has to be in one wall
                // and right next to certain dirt, how big that is
                let near = prm.rate as usize * 20 / 1000;
                let company = out.iter().filter(|f| prm.treble && f.treble_db > FULL_DB && f.click.pos.abs_diff(i) < near).map(|f| f.click.size).fold(0.0f32, f32::max);
                let found = [(strict, false), (among, true)]
                    .into_iter()
                    .filter(|(around, _)| l[i] >= need * around)
                    .find_map(|(around, row)| heal(x, other, diff, fr, &hits, *view, i, l[i] / need, around, row, company, prm));
                let Some(f) = found else { continue };
                let c = f.click;
                // the click is not evidence against its neighbours any more
                let (mut a, b) = (c.pos.saturating_sub(p + 2 * side), (c.pos + c.len + p + LAGS).min(n));
                while a < b {
                    let e = ((frame_of(a) + 1) * FRAME - off).min(b);
                    if let Some(fr) = &frames[frame_of(a)] {
                        fill(x, other, fr, &hits, a, e, &mut look);
                    }
                    a = e;
                }
                out.push(f);
                break;
            }
            i += 1;
        }
        if out.len() == before {
            break;
        }
    }
    out.sort_by_key(|f| f.click.pos);
    out
}

/// The hits looked for at this sample rate, and the RIAA curve.
struct Hits {
    /// How far into each shape the peak is, in samples.
    rise: usize,
    shapes: Vec<Vec<f64>>,
    /// What the preamp makes of a one-sample hit.
    riaa: Vec<f64>,
    /// KINDS in samples.
    kinds: Vec<Expected>,
    /// How far past its peak the longest of them goes, and before it.
    reach: usize,
    before: usize,
    /// The filters of RINGS, one half of each, the middle first.
    rings: [Vec<f32>; 2],
}

/// One of the KINDS at a sample rate.
struct Expected {
    /// Samples before the peak.
    before: usize,
    n: usize,
    /// The inverse of how its samples vary together, for a peak of 1, and the
    /// logarithm of its determinant.
    stiff: Vec<f64>,
    log_det: f64,
}

impl Expected {
    fn new(k: &Kind, fs: f64) -> Expected {
        let at = |t: f64| (t * fs).round() as i64;
        let ends = || k.spike.iter().chain(k.slope);
        let from = ends().map(|b| at(b.0)).min().unwrap_or(0);
        let n = (ends().map(|b| at(b.1)).max().unwrap_or(0) - from).max(1) as usize;
        let tall = |v: &[(f64, f64, f64)], i: usize| v.iter().find(|b| (at(b.0)..at(b.1)).contains(&(i as i64 + from))).map(|b| b.2).unwrap_or(0.0);
        let mut m = vec![0.0f64; n * n];
        for a in 0..n {
            for b in 0..n {
                m[a * n + b] = tall(k.slope, a) * tall(k.slope, b) * (-0.5 * ((a as f64 - b as f64) / fs / TOGETHER).powi(2)).exp();
            }
            m[a * n + a] += tall(k.spike, a).powi(2) + 1e-3;
        }
        let l = lower(&m, n).unwrap_or_else(|| (0..n * n).map(|i| if i % (n + 1) == 0 { 1.0 } else { 0.0 }).collect());
        let mut stiff = vec![0.0f64; n * n];
        for c in 0..n {
            let mut y = vec![0.0f64; n];
            y[c] = 1.0;
            forward(&l, n, &mut y);
            backward(&l, n, &mut y);
            for (r, v) in y.iter().enumerate() {
                stiff[r * n + c] = *v;
            }
        }
        let free: f64 = m.iter().sum();
        for v in stiff.iter_mut() {
            *v += 1.0 / (LANDS * LANDS);
        }
        Expected { before: (-from).max(0) as usize, n, stiff, log_det: (1.0 + free / (LANDS * LANDS)).ln() - 2.0 * (0..n).map(|i| l[i * n + i].ln()).sum::<f64>() }
    }
}

/// Cholesky: the lower triangle whose square is `m`.
fn lower(m: &[f64], n: usize) -> Option<Vec<f64>> {
    let mut l = vec![0.0f64; n * n];
    for a in 0..n {
        for b in 0..=a {
            let v = m[a * n + b] - l[a * n..a * n + b].iter().zip(&l[b * n..b * n + b]).map(|(x, y)| x * y).sum::<f64>();
            if a == b {
                if v <= 0.0 {
                    return None;
                }
                l[a * n + a] = v.sqrt();
            } else {
                l[a * n + b] = v / l[b * n + b];
            }
        }
    }
    Some(l)
}

fn forward(l: &[f64], n: usize, y: &mut [f64]) {
    for a in 0..n {
        let v = y[a] - l[a * n..a * n + a].iter().zip(&y[..a]).map(|(x, y)| x * y).sum::<f64>();
        y[a] = v / l[a * n + a];
    }
}

fn backward(l: &[f64], n: usize, y: &mut [f64]) {
    for a in (0..n).rev() {
        let v = y[a] - (a + 1..n).map(|k| l[k * n + a] * y[k]).sum::<f64>();
        y[a] = v / l[a * n + a];
    }
}

impl Hits {
    fn new(rate: u32) -> Hits {
        let fs = rate as f64;
        let rise = (RISE * fs).ceil() as usize;
        let shapes = HITS.iter().map(|h| (0..=3 * rise).map(|i| h.iter().map(|(at, wide, tall)| tall * (-0.5 * ((i as f64 - rise as f64) / fs - at).powi(2) / (wide * wide)).exp()).sum()).collect()).collect();
        let [a, z, b] = RIAA.map(|t| (-1.0 / (t * fs)).exp());
        let (mut y1, mut y2) = (0.0, 0.0);
        // 25 ms, by when the slow part of the curve is gone
        let riaa = (0..rate as usize / 40)
            .map(|i| {
                let v = if i == 0 { 1.0 } else if i == 1 { -z } else { 0.0 };
                let y = v + (a + b) * y1 - a * b * y2;
                (y1, y2) = (y, y1);
                y
            })
            .collect();
        let kinds: Vec<Expected> = KINDS.iter().map(|k| Expected::new(k, fs)).collect();
        let reach = kinds.iter().map(|k| k.n - k.before.min(k.n)).max().unwrap_or(0) + SHIFTS;
        let before = kinds.iter().map(|k| k.before).max().unwrap_or(0) + 1;
        let rings = RINGS.map(|r| {
            let half = (r.half * fs).round() as usize;
            (0..=half)
                .map(|i| {
                    let sinc = |hz: f64| if i == 0 { 2.0 * hz / fs } else { (std::f64::consts::TAU * hz / fs * i as f64).sin() / (std::f64::consts::PI * i as f64) };
                    ((sinc(r.hz.1) - sinc(r.hz.0)) * (0.54 + 0.46 * (std::f64::consts::PI * i as f64 / half as f64).cos())) as f32
                })
                .collect()
        });
        Hits { rise, shapes, riaa, kinds, reach, before, rings }
    }

    /// Did the hit at `pos` with its peak at i set something ringing? By how much
    /// louder it is right after than before, once the hit is taken out. By the
    /// median, so that a crumb nearby does not count.
    fn rings(&self, x: &[f32], i: usize, pos: usize, hit: &[f64], rate: u32) -> bool {
        let at = |t: f64| (i as f64 + t * rate as f64).max(0.0) as usize;
        let most = self.rings[0].len();
        let from = at(RING_BEFORE[1].0).saturating_sub(most).min(pos);
        let mut y = x[from..(at(RINGS[0].after.1) + most).min(x.len())].to_vec();
        let click = take_out(&mut y, pos - from, hit, self);
        self.rings.iter().zip(&RINGS).any(|(filter, r)| {
            let half = filter.len() - 1;
            let loud = |(a, b): (f64, f64)| {
                let mut v: Vec<f32> = (at(a).max(from + half) - from..(at(b) - from).min(y.len().saturating_sub(half)))
                    .map(|j| (filter[0] * y[j] + filter.iter().enumerate().skip(1).map(|(k, h)| h * (y[j - k] + y[j + k])).sum::<f32>()).abs())
                    .collect();
                let mid = v.len() / 2;
                v.get(mid)?;
                Some(*v.select_nth_unstable_by(mid, f32::total_cmp).1)
            };
            // nothing before it to compare with, at the start of a file
            let (Some(after), Some(before)) = (loud(r.after), RING_BEFORE.into_iter().filter_map(loud).reduce(f32::min)) else { return false };
            // what a repair leaves of a big pop in near silence is no ring
            after > RING_SHARE * click.size && after > 10f32.powf(RINGS_DB / 20.0) * before
        })
    }

    /// Samples of prediction error it takes to judge one position.
    fn taps(&self, fr: &Frame) -> usize {
        fr.hit.len() + self.shapes[0].len()
    }
}

fn frame(x: &[f32], other: Option<&Vec<f32>>, f0: usize, f1: usize, k: f32, p: usize, hits: &Hits) -> Option<Frame> {
    let n = x.len();
    let c = clean_fit(&x[f0.saturating_sub(CONTEXT)..(f1 + CONTEXT).min(n)], p, k as f64)?;
    let (lo, hi) = (f0.max(p + LAGS), f1.min(n - LAGS));
    if hi <= lo + 64 {
        return None;
    }
    let e: Vec<f64> = (lo..hi).map(|i| lpc::fwd_err(x, &c, i)).collect();
    let sigma = 1.4826 * lpc::median_abs(&e);
    if sigma <= 1e-7 {
        return None;
    }
    // the curve's fast part. The slow one is far below the music down there
    let long = p + 1 + (6.0 * RIAA[2] * hits.riaa.len() as f64 * 40.0).ceil() as usize;
    let mut hit = vec![0.0f64; long];
    for (i, h) in hit.iter_mut().enumerate() {
        *h = c.iter().enumerate().take(i + 1).map(|(k, c)| c * hits.riaa[i - k]).sum();
    }
    let norms = hits
        .shapes
        .iter()
        .map(|g| {
            let mut h = vec![0.0f64; hit.len() + g.len() - 1];
            for (i, a) in g.iter().enumerate() {
                for (j, b) in hit.iter().enumerate() {
                    h[i + j] += a * b;
                }
            }
            h.iter().map(|v| v * v).sum::<f64>().sqrt()
        })
        .collect();
    let mut fr = Frame { c, hit, norms, from_other: [0.0; 2 * LAGS + 1], sigma: [sigma as f32; 2], sigma_other: 0.0 };
    if let Some(o) = other {
        let eo: Vec<f64> = (lo - LAGS..hi + LAGS).map(|i| lpc::fwd_err(o, &fr.c, i)).collect();
        let so = 1.4826 * lpc::median_abs(&eo);
        if so > 1e-7 {
            fr.sigma_other = so as f32;
            if let Some(b) = predict(&e, &eo, 3.0 * sigma, 3.0 * so) {
                let d: Vec<f64> = e.iter().enumerate().map(|(i, v)| v - b.iter().zip(&eo[i..]).map(|(b, o)| b * o).sum::<f64>()).collect();
                fr.from_other = b;
                fr.sigma[AGAINST] = ((1.4826 * lpc::median_abs(&d)) as f32).max(1e-7);
            }
        }
    }
    Some(fr)
}

/// Least-squares filter that tells `e` from `eo` (which starts LAGS earlier).
/// Samples past the limits are clicks or attacks and do not count.
fn predict(e: &[f64], eo: &[f64], top: f64, top_o: f64) -> Option<[f64; 2 * LAGS + 1]> {
    const M: usize = 2 * LAGS + 1;
    let mut a = [[0.0f64; M]; M];
    let mut b = [0.0f64; M];
    for (i, v) in e.iter().enumerate() {
        let w = &eo[i..i + M];
        if v.abs() > top || w[LAGS].abs() > top_o {
            continue;
        }
        for r in 0..M {
            b[r] += w[r] * v;
            for c in 0..M {
                a[r][c] += w[r] * w[c];
            }
        }
    }
    for (r, row) in a.iter_mut().enumerate() {
        row[r] = row[r] * 1.001 + 1e-15;
    }
    for r in 0..M {
        let d = a[r][r];
        if d <= 0.0 {
            return None;
        }
        for q in r + 1..M {
            let f = a[q][r] / d;
            let pivot = a[r];
            for (v, s) in a[q].iter_mut().zip(pivot) {
                *v -= f * s;
            }
            b[q] -= f * b[r];
        }
    }
    for r in (0..M).rev() {
        for q in r + 1..M {
            b[r] -= a[r][q] * b[q];
        }
        b[r] /= a[r][r];
    }
    Some(b)
}

/// Prediction error over [a, b), alone and with the other channel's part taken
/// out. Zero where there are no samples to tell it from.
fn errors(x: &[f32], other: Option<&Vec<f32>>, fr: &Frame, a: usize, b: usize) -> [Vec<f32>; 2] {
    let (n, p) = (x.len(), fr.c.len() - 1);
    let own: Vec<f32> = (a..b).map(|i| if i >= p && i < n { lpc::fwd_err(x, &fr.c, i) as f32 } else { 0.0 }).collect();
    let mut against = own.clone();
    if let Some(o) = other {
        let eo: Vec<f64> = (a..b + 2 * LAGS).map(|i| if i >= p + LAGS && i < n + LAGS { lpc::fwd_err(o, &fr.c, i - LAGS) } else { 0.0 }).collect();
        for (i, v) in against.iter_mut().enumerate() {
            *v -= fr.from_other.iter().zip(&eo[i..]).map(|(b, o)| b * o).sum::<f64>() as f32;
        }
    }
    [own, against]
}

/// The prediction error matched against a one-sample hit at every position.
fn matched(e: &[f32], fr: &Frame) -> Vec<f32> {
    let h: Vec<f32> = fr.hit.iter().map(|v| *v as f32).collect();
    e.windows(h.len()).map(|w| w.iter().zip(&h).map(|(a, b)| a * b).sum()).collect()
}

/// How much `m[i..]` looks like a hit, whichever kind fits best: how far above
/// the noise, and the height of the hit.
fn likeness(m: &[f32], fr: &Frame, hits: &Hits) -> (f32, f32) {
    let mut best = (0.0f32, 0.0f32);
    for (g, norm) in hits.shapes.iter().zip(&fr.norms) {
        let v = g.iter().zip(m).map(|(g, m)| *g as f32 * m).sum::<f32>().abs() / *norm as f32;
        if v > best.0 {
            best = (v, v / *norm as f32);
        }
    }
    best
}

/// Fills `look` for peaks in [a, b).
fn fill(x: &[f32], other: Option<&Vec<f32>>, fr: &Frame, hits: &Hits, a: usize, b: usize, look: &mut [Vec<f32>; 2]) {
    let rise = hits.rise;
    let from = a.saturating_sub(rise);
    let e = errors(x, other, fr, from, b + hits.taps(fr));
    for (v, e) in look.iter_mut().zip(&e) {
        let m = matched(e, fr);
        for i in a.max(rise)..b {
            v[i] = likeness(&m[i - rise - from..], fr, hits).0;
        }
    }
}

/// How tall the neighbours of i are, 30 ms either side. Not the tallest one,
/// since clicks come in groups: the third counts, and further down where a
/// scratch is allowed for.
fn neighbours(look: &[f32], i: usize, prm: &TickParams) -> (f32, f32) {
    let rate = prm.rate;
    let (slot, gap, reach) = (rate as usize / 2000, rate as usize * 3 / 2000, rate as usize * 3 / 100);
    let mut top = [0.0f32; PEERS_TREBLE];
    for (a, b) in [(i.saturating_sub(reach), i.saturating_sub(gap)), ((i + gap).min(look.len()), (i + reach).min(look.len()))] {
        for v in look[a..b].chunks(slot.max(1)) {
            let m = v.iter().fold(0.0f32, |m, v| m.max(*v));
            if let Some(i) = top.iter().position(|t| m > *t) {
                top[i..].rotate_right(1);
                top[i] = m;
            }
        }
    }
    (top[PEERS - 1], top[if prm.treble { PEERS_TREBLE } else { PEERS } - 1])
}

/// The longer the stretch to rebuild, the more it has to stand out: past a
/// sixth of a millisecond a burst of guitar gets likelier than dirt, and there
/// is more music to lose.
fn proof(len: usize, rate: u32) -> f32 {
    (len as f32 * 6000.0 / rate as f32).max(1.0)
}

/// Take the click whose hit peaks at i out and see whether that healed it:
/// nothing left around it, or in the 30 ms beyond (`around`), may come near
/// `limit`. Leaves x alone when it did not.
///
/// Dirt comes in crumbs, so when one hit does not heal it, up to CRUMBS of them
/// within a millisecond or so are taken out one after the other and judged
/// together.
#[allow(clippy::too_many_arguments)]
fn heal(x: &mut [f32], other: Option<&Vec<f32>>, diff: Option<&[f32]>, fr: &Frame, hits: &Hits, view: usize, i: usize, limit: f32, around: f32, row: bool, company: f32, prm: &TickParams) -> Option<Found> {
    let p = prm.order;
    let near = prm.rate as usize * 3 / 2000;
    let rise = hits.rise;
    let from = i.checked_sub(2 * near)?;
    let to = i + hits.reach + 2 * near + hits.taps(fr);
    if from < p + LAGS || to + LAGS > x.len() {
        return None;
    }
    let at = i - from;
    let both = errors(x, other, fr, from, to);
    let alone = matched(&both[ALONE], fr);
    let others = other.map(|o| matched(&errors(o, None, fr, from, to)[0], fr));
    let sigma = fr.sigma[view];
    // how much the other channel jumps at the same moment as this one
    let jump = |at: usize| {
        let top = others.as_ref().map(|m| (at - rise * 3..at + rise * 3).map(|j| likeness(&m[j - rise..], fr, hits).0).fold(0.0f32, f32::max)).unwrap_or(0.0);
        if top > 5.0 * fr.sigma_other {
            top / likeness(&alone[at - rise..], fr, hits).0.max(1e-9)
        } else {
            0.0
        }
    };
    if diff.is_some_and(|d| both_walls::alike(x, d, i, prm.rate)) {
        return None;
    }
    let stands = limit * 10f32.powf(prm.isolation_db / 20.0);
    if stands < TOWERS * around && jump(at) > BOTH_JUMP && others.as_ref().is_some_and(|m| alike(&alone[at - rise..], &m[at - rise..], 2 * rise) > IN_STEP) {
        return None;
    }
    let busy = around > BUSY * sigma;
    let one_wall = if !busy { 0.5 } else if row { 0.25 } else { 0.35 };
    if row && (others.is_none() || jump(at) > one_wall) {
        return None;
    }
    // dirt sits in one wall of the groove, so a jump in both channels in the
    // middle of busy music is likelier a drum. It has more to prove
    let limit = if busy && jump(at) > 0.25 { limit / 2.0 } else { limit };
    // the median, since the first part of a big pop may be in there
    let quiet: Vec<f64> = both[view][..at - rise].iter().map(|v| *v as f64).collect();
    let noise = (1.4826 * lpc::median_abs(&quiet)).max(sigma as f64 * 0.7).powi(2);
    // in a calm spot what is left may be plain noise. That is healed too
    let calm = if around < CALM * sigma { NOISE_PEAKS * sigma } else { 0.0 };
    for kinds in [&hits.kinds[..], &hits.kinds[..CRUMB_KINDS]] {
        let crumbs = if kinds.len() == hits.kinds.len() { 1 } else if busy { CRUMBS_BUSY } else { CRUMBS };
        let mut left = both[view].clone();
        let mut m = matched(&left, fr);
        let mut found: Vec<(usize, Vec<f64>)> = Vec::new();
        let mut longest = 0;
        let mut spot = at;
        for _ in 0..crumbs {
            let (look, tall) = likeness(&m[spot - rise..], fr, hits);
            // a click in the other channel shows up against it too, upside
            // down, and one in both partly cancels: then this channel has to
            // say it alone
            if view == AGAINST && (jump(spot) > 0.5 || likeness(&alone[spot - rise..], fr, hits).0 < 0.5 * look) {
                break;
            }
            // crumbs lie in one wall. A row of hits in both is a drum or a clap
            if crumbs > 1 && jump(spot) > one_wall {
                break;
            }
            let Some((start, hit)) = solve(&m, spot, &fr.hit, tall as f64, noise, kinds) else { break };
            for (j, v) in hit.iter().enumerate() {
                for (l, h) in left[start + j..].iter_mut().zip(&fr.hit) {
                    *l -= (h * v) as f32;
                }
            }
            let top = hit.iter().fold(0.0f64, |m, v| m.max(v.abs()));
            let ends = (hit.iter().position(|v| v.abs() > 0.4 * top), hit.iter().rposition(|v| v.abs() > 0.4 * top));
            let (Some(a), Some(b)) = ends else { break };
            longest = longest.max(b + 1 - a);
            found.push((start, hit));
            // what is left of the error without it
            m = matched(&left, fr);
            let mut after = 0.0f32;
            for j in at - near..(at + hits.reach + near).min(m.len() - hits.shapes[0].len()) {
                let v = likeness(&m[j - rise..], fr, hits).0;
                if v > after {
                    (after, spot) = (v, j);
                }
            }
            let around_it = &left[at - near..at + near];
            let ordinary = (around_it.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / around_it.len() as f64).sqrt() as f32;
            let proof = proof(longest, prm.rate);
            if longest <= prm.max_len && ordinary <= (1.5 * sigma).max(0.1 * limit) && around * proof <= limit && after * proof <= (0.5 * limit).max(calm) {
                let (first, hit) = together(&found);
                let (treble_db, dull) = spectrum(&hit, prm.rate);
                // next to certain dirt about as big, it need not be bright itself
                let top = hit.iter().fold(0.0f64, |m, v| m.max(v.abs())) as f32;
                let dirt = company > 0.5 * top && found.len() == 1 && treble_db > DULLEST_DB && jump(at) <= 0.35;
                let brief = longest as f32 <= BRIEF * prm.rate as f32 && stands > CLEAR * around;
                let just = treble_db > STOPS_DB - JUST_DB && stands > FAR * around;
                let lone = found.len() == 1 && (brief || just) && jump(at) <= BOTH_JUMP;
                if prm.treble && treble_db < STOPS_DB && !dull && !dirt && !lone {
                    break;
                }
                let bar = RARE_BAR + RARE_PER_DB * (20.0 * top.max(1e-9).log10() - RARE_FROM_DB);
                if stands < bar * sigma && company <= 0.5 * top {
                    break;
                }
                if hits.rings(x, i, from + first, &hit, prm.rate) {
                    break;
                }
                return Some(Found { click: take_out(x, from + first, &hit, hits), treble_db });
            }
            // the next crumb has to stand out as well
            if after < around || spot < 2 * rise + hits.before || spot + hits.reach + hits.taps(fr) > left.len() {
                break;
            }
        }
    }
    None
}

/// How much two channels go the same way over the first `n` samples, -1 to 1.
fn alike(a: &[f32], b: &[f32], n: usize) -> f64 {
    let dot = |x: &[f32], y: &[f32]| x.iter().zip(y).take(n).map(|(x, y)| *x as f64 * *y as f64).sum::<f64>();
    dot(a, b) / (dot(a, a) * dot(b, b)).sqrt().max(1e-30)
}

/// Several hits as one: where it starts and its samples.
fn together(found: &[(usize, Vec<f64>)]) -> (usize, Vec<f64>) {
    let first = found.iter().map(|f| f.0).min().unwrap_or(0);
    let last = found.iter().map(|f| f.0 + f.1.len()).max().unwrap_or(0);
    let mut hit = vec![0.0f64; last - first];
    for (start, h) in found {
        for (j, v) in h.iter().enumerate() {
            hit[start - first + j] += v;
        }
    }
    (first, hit)
}

/// How loud a hit is above 17 kHz against 10 kHz, in dB, and whether it is a
/// dull one. A wide hit has little treble as well, but it has little at 10 kHz
/// too. A clap or a pick on a recording that stops at 16 kHz rings at 10.
fn spectrum(hit: &[f64], rate: u32) -> (f64, bool) {
    // a slower file has nothing up there to tell by
    if rate < 42000 {
        return (f64::NEG_INFINITY, true);
    }
    let level = |from: f64, to: f64| {
        let n = ((to - from) / 500.0) as usize;
        let sum: f64 = (0..=n)
            .map(|k| {
                let w = std::f64::consts::TAU * (from + 500.0 * k as f64) / rate as f64;
                let (re, im) = hit.iter().enumerate().fold((0.0, 0.0), |(re, im), (i, h)| (re + h * (w * i as f64).cos(), im + h * (w * i as f64).sin()));
                re * re + im * im
            })
            .sum();
        10.0 * (sum / (n + 1) as f64).max(1e-30).log10()
    };
    let mid = level(7500.0, 13000.0);
    (level(PAST.0, PAST.1) - mid, mid < level(1000.0, 5000.0) - 3.0)
}

/// Plays a hit through the preamp, which makes it the click, and takes that out
/// of x from `pos` on.
fn take_out(x: &mut [f32], pos: usize, hit: &[f64], hits: &Hits) -> Click {
    let mut c = Click { pos, len: hit.len(), size: 0.0 };
    let end = (hit.len() + hits.riaa.len()).min(x.len() - pos);
    for j in 0..end {
        let v: f64 = hit.iter().enumerate().take(j + 1).filter_map(|(k, h)| hits.riaa.get(j - k).map(|r| r * h)).sum();
        x[pos + j] -= v as f32;
        c.size = c.size.max(v.abs() as f32);
        if v.abs() as f32 > c.size * 0.1 {
            c.len = j + 1;
        }
    }
    c
}

/// The likeliest hit with its peak around `at`, given `m`, the error matched
/// against a one-sample hit, its height `tall` and the level of the noise.
/// Knowing what hits look like keeps it from taking music along that it cannot
/// tell from one. Returns where it starts and its samples.
fn solve(m: &[f32], at: usize, h: &[f64], tall: f64, noise: f64, kinds: &[Expected]) -> Option<(usize, Vec<f64>)> {
    let mut best: Option<(f64, usize, Vec<f64>)> = None;
    let scale = noise / (tall * tall).max(1e-20);
    for k in kinds {
        let n = k.n;
        // samples meet each other through the filter's autocorrelation
        let rc: Vec<f64> = (0..n).map(|l| h.iter().zip(h.get(l..).unwrap_or(&[])).map(|(a, b)| a * b).sum()).collect();
        let sum: Vec<f64> = (0..n * n).map(|i| rc[(i / n).abs_diff(i % n)] + scale * k.stiff[i]).collect();
        let l = lower(&sum, n)?;
        let known = 2.0 * (0..n).map(|i| l[i * n + i].ln()).sum::<f64>() - n as f64 * scale.ln() - k.log_det;
        for shift in 0..SHIFTS {
            let Some(start) = (at + shift).checked_sub(k.before + 1) else { continue };
            let mut y: Vec<f64> = m[start..start + n].iter().map(|v| *v as f64).collect();
            forward(&l, n, &mut y);
            // how much likelier it makes the error, less what this many free
            // samples would explain of plain noise
            let gain = y.iter().map(|v| v * v).sum::<f64>() - noise * known;
            if gain > best.as_ref().map(|b| b.0).unwrap_or(0.0) {
                backward(&l, n, &mut y);
                best = Some((gain, start, y));
            }
        }
    }
    best.map(|(_, start, y)| (start, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48000;

    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
    }

    /// Something like a distorted guitar over a drum: a low string clipped
    /// hard, muted and hit again five times a second, with noise bursts on
    /// every other hit.
    fn loud_music(n: usize) -> Vec<f32> {
        let mut seed = 7;
        let mut lp = 0.0f32;
        (0..n)
            .map(|i| {
                let t = i as f64 / RATE as f64;
                let beat = (t * 5.0).fract();
                // the pick takes 3 ms: a jump would be a click of its own
                let env = ((beat / 5.0 / 0.003).min(1.0) * (-beat * 6.0).exp()) as f32;
                let string = (2.0 * std::f64::consts::PI * 82.4 * t).sin() + 0.6 * (2.0 * std::f64::consts::PI * 123.6 * t).sin();
                let fuzz = (string * 9.0).tanh() as f32;
                let drum = if ((t * 5.0) as u64).is_multiple_of(2) { env * (-beat * 60.0).exp() as f32 * noise(&mut seed) } else { 0.0 };
                lp += 0.35 * (0.3 * fuzz * env + 0.7 * drum - lp);
                lp + 0.002 * noise(&mut seed)
            })
            .collect()
    }

    /// A stylus hitting dirt, `wide` seconds across, as it comes out of the
    /// preamp: a slope up to the hit, the hit, a dip after it, then RIAA.
    fn click(size: f32, wide: f64, rate: u32) -> Vec<f32> {
        let bump = |t: f64, at: f64| (-0.5 * ((t - at) / wide).powi(2)).exp();
        played(size, rate, |t| bump(t, 0.0) - 0.35 * bump(t, 2.5 * wide) - if (-220e-6..-2.0 * wide).contains(&t) { 0.07 } else { 0.0 })
    }

    /// What the preamp makes of a hit, given as its height over time in seconds.
    fn played(size: f32, rate: u32, hit: impl Fn(f64) -> f64) -> Vec<f32> {
        let fs = rate as f64;
        let [a, z, b] = RIAA.map(|t| (-1.0 / (t * fs)).exp());
        let (mut x1, mut y1, mut y2) = (0.0, 0.0, 0.0);
        let v: Vec<f64> = (0..rate as usize / 50)
            .map(|i| {
                let x = hit(i as f64 / fs - 400e-6);
                let y = x - z * x1 + (a + b) * y1 - a * b * y2;
                (x1, y1, y2) = (x, y, y1);
                y
            })
            .collect();
        let top = v.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        v.iter().map(|v| (v / top) as f32 * size).collect()
    }

    fn add(x: &mut [f32], at: usize, c: &[f32]) {
        for (x, c) in x[at..].iter_mut().zip(c) {
            *x += c;
        }
    }

    /// Energy of the difference around `at`.
    fn off(x: &[f32], clean: &[f32], at: usize) -> f32 {
        (at..at + 200).map(|i| (x[i] - clean[i]).powi(2)).sum()
    }

    /// A slow chord, a different one in each channel, over a voice in the
    /// middle, with a little hiss of its own in each.
    fn quiet_music(n: usize, rate: u32) -> [Vec<f32>; 2] {
        let mut seed = 3;
        let mut air = 0.0f32;
        let mut out = [Vec::new(), Vec::new()];
        for i in 0..n {
            let t = i as f64 / rate as f64 * std::f64::consts::TAU;
            air += 0.4 * (0.02 * noise(&mut seed) - air);
            for (c, f) in out.iter_mut().zip([220.0, 277.2]) {
                c.push(air + (0.03 * (f * t).sin() + 0.01 * (3.0 * f * t).sin()) as f32 + 3e-4 * noise(&mut seed));
            }
        }
        out
    }

    fn params() -> TickParams {
        TickParams { threshold_db: 11.0, max_len: 96, order: 24, isolation_db: 4.0, treble: false, rate: RATE }
    }

    #[test]
    fn clicks_go_and_loud_music_stays() {
        let clean = loud_music(RATE as usize * 6);
        let mut untouched = clean.clone();
        let on_music = process(std::slice::from_mut(&mut untouched), 0, &params())[0].len();
        let old = super::super::declick::process(&mut clean.clone(), 0, &super::super::declick::ClickParams { threshold_db: 13.0, max_len: 96, order: 24, passes: 2 }).len();
        assert!(on_music <= 5 && old > 10 * on_music.max(1), "{on_music} repairs of clean music, {old} by the plain declicker");

        let mut x = clean.clone();
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        for (j, &a) in at.iter().enumerate() {
            add(&mut x, a, &click(if j % 2 == 0 { 0.4 } else { -0.4 }, 16e-6 + (j % 5) as f64 * 3e-6, RATE));
        }
        let before: Vec<f32> = at.iter().map(|a| off(&x, &clean, *a)).collect();
        let hits = process(std::slice::from_mut(&mut x), 0, &params()).remove(0);
        let found = at.iter().filter(|a| hits.iter().any(|h| h.pos <= **a + 20 && h.pos + h.len > **a + 10)).count();
        assert!(found * 10 >= at.len() * 8, "found {found} of {}", at.len());
        // hit and tail: what is left of a typical one is under a tenth
        let mut left: Vec<f32> = at.iter().zip(&before).map(|(a, b)| off(&x, &clean, *a) / b).collect();
        left.sort_by(f32::total_cmp);
        assert!(left[left.len() / 2] < 0.1, "{left:?}");
    }

    #[test]
    fn a_block_decides_like_the_whole() {
        let mut x = loud_music(RATE as usize * 4);
        for a in (5000..180000).step_by(9001) {
            add(&mut x, a, &click(0.35, 20e-6, RATE));
        }
        // the same samples as if they were 96 kHz, starting off its grid
        for (rate, a) in [(RATE, 60000), (2 * RATE, 60001)] {
            let prm = TickParams { rate, ..params() };
            let mut whole = vec![x.clone(), x.iter().map(|v| -0.5 * v).collect()];
            let source = whole.clone();
            process(&mut whole, 0, &prm);
            let (b, pad) = (a + 50000, rate as usize * 3 / 10);
            let mut part: Vec<Vec<f32>> = source.iter().map(|c| c[a - pad..b + pad].to_vec()).collect();
            process(&mut part, (a - pad) as i64, &prm);
            for (w, p) in whole.iter().zip(&part) {
                assert!(w[a..b].iter().zip(&p[pad..]).all(|(x, y)| (x - y).abs() < 1e-6), "{rate}");
            }
        }
    }

    #[test]
    fn silence_and_short_buffers_are_fine() {
        assert!(process(&mut [vec![0.0; 100]], 0, &params())[0].is_empty());
        assert!(process(&mut [vec![0.0; 20000], vec![0.0; 20000]], 3, &params()).iter().all(|c| c.is_empty()));
    }

    /// Small ticks in one channel, under music seven times as loud.
    #[test]
    fn the_other_channel_says_what_the_music_was() {
        for rate in [RATE, 2 * RATE] {
            let n = rate as usize * 6;
            let clean = quiet_music(n, rate);
            let mut x = clean.to_vec();
            let at: Vec<usize> = (1..38).map(|k| k * n / 40).collect();
            for (j, a) in at.iter().enumerate() {
                add(&mut x[j % 2], *a, &click(if j % 3 == 0 { -0.006 } else { 0.006 }, 18e-6, rate));
            }
            let prm = TickParams { rate, max_len: rate as usize / 500, ..params() };
            let dirty = x.clone();
            let mut alone = 0;
            for (c, x) in x.iter().enumerate() {
                let h = process(&mut [x.clone()], 0, &prm).remove(0);
                alone += at.iter().skip(c).step_by(2).filter(|a| h.iter().any(|h| h.pos.abs_diff(**a) < rate as usize / 1000)).count();
            }
            let hits = process(&mut x, 0, &prm);
            let mut left: Vec<f32> = Vec::new();
            for (j, a) in at.iter().enumerate() {
                if hits[j % 2].iter().any(|h| h.pos.abs_diff(*a) < rate as usize / 1000) {
                    left.push(off(&x[j % 2], &clean[j % 2], *a) / off(&dirty[j % 2], &clean[j % 2], *a));
                }
            }
            left.sort_by(f32::total_cmp);
            assert!(left.len() * 10 >= at.len() * 7 && left.len() > 3 * alone, "{rate}: {} of {} with both channels, {alone} with one", left.len(), at.len());
            assert!(left[left.len() / 2] < 0.5, "{rate}: {left:?}");
        }
    }

    /// The stylus thrown for a third of a millisecond, in near silence.
    #[test]
    fn a_big_pop_goes_whole() {
        let clean = quiet_music(RATE as usize * 2, RATE).map(|c| c.iter().map(|v| v * 0.1).collect::<Vec<f32>>());
        let mut x = clean.to_vec();
        add(&mut x[0], 40000, &click(0.2, 60e-6, RATE));
        add(&mut x[0], 40012, &click(-0.25, 20e-6, RATE));
        let before = off(&x[0], &clean[0], 40000);
        process(&mut x, 0, &params());
        let left = 10.0 * (off(&x[0], &clean[0], 40000) / before).log10();
        assert!(left < -20.0, "{left} dB");
        assert!(x[1] == clean[1], "the other channel was touched");
    }

    /// Two crumbs less than a millisecond apart: each alone would vouch for the
    /// other being music.
    #[test]
    fn crumbs_close_together_go_together() {
        let clean = quiet_music(RATE as usize * 6, RATE);
        let mut x = clean.to_vec();
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        for (j, a) in at.iter().enumerate() {
            add(&mut x[0], *a, &click(0.05, 14e-6, RATE));
            add(&mut x[0], *a + 22 + j, &click(if j % 2 == 0 { 0.03 } else { -0.04 }, 14e-6, RATE));
        }
        let dirty = x[0].clone();
        process(&mut x, 0, &params());
        // the part that is heard as a click: the step from sample to sample
        let steps = |x: &[f32]| x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<f32>>();
        let (x, clean, dirty) = (steps(&x[0]), steps(&clean[0]), steps(&dirty));
        let gone = at.iter().filter(|a| off(&x, &clean, **a) < 0.05 * off(&dirty, &clean, **a)).count();
        assert!(gone * 10 >= at.len() * 9, "{gone} of {}", at.len());
    }

    /// A clap close to the microphone on a recording that stops at 16 kHz.
    fn clap(size: f32) -> Vec<f32> {
        (0..60)
            .map(|i| {
                let t = (i as f64 - 14.0) / RATE as f64;
                size * ((-0.5 * (t / 70e-6).powi(2)).exp() * (std::f64::consts::TAU * 11000.0 * t).cos()) as f32
            })
            .collect()
    }

    #[test]
    fn what_stops_with_the_recording_was_on_it() {
        let clean = quiet_music(RATE as usize * 6, RATE);
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        let with = |c: &[f32]| {
            let mut x = clean.to_vec();
            at.iter().for_each(|a| add(&mut x[0], *a, c));
            x
        };
        let prm = TickParams { treble: true, ..params() };
        let changed = |x: &[Vec<f32>], y: &[Vec<f32>]| at.iter().filter(|a| off(&x[0], &y[0], **a) > 1e-6).count();
        let (claps, clicks) = (with(&clap(0.05)), with(&click(0.05, 12e-6, RATE)));
        let (mut a, mut b, mut c) = (claps.clone(), claps.clone(), clicks.clone());
        process(&mut a, 0, &prm);
        process(&mut b, 0, &params());
        process(&mut c, 0, &prm);
        assert!(changed(&a, &claps) <= 1, "{} claps touched", changed(&a, &claps));
        assert!(changed(&b, &claps) > 13, "without the check they pass for clicks");
        assert!(changed(&c, &clicks) >= 26, "{} clicks found", changed(&c, &clicks));
        // and it can be told from the clicks whether the check applies
        let (n, past) = past_17k(&clicks, 0, &params());
        assert!(n >= 26 && past * 10 >= n * 9, "{past} of {n}");
        let (n, past) = past_17k(&claps, 0, &params());
        assert!(past * 5 < n * 2, "{past} of {n}");
    }

    /// The same record as a mono file with two equal channels.
    #[test]
    fn two_copies_of_one_channel_stay_equal() {
        let mut x = loud_music(RATE as usize * 3);
        for a in (9000..130000).step_by(12007) {
            add(&mut x, a, &click(0.4, 20e-6, RATE));
        }
        let mut one = vec![x.clone()];
        let mut two = vec![x.clone(), x];
        process(&mut one, 0, &params());
        let found = process(&mut two, 0, &params());
        assert!(found[0].len() >= 8, "{}", found[0].len());
        assert!(two[0] == two[1], "the channels came apart");
        assert!(one[0] == two[0]);
    }

    /// The beater of a kick drum is as short and as lonely as a click, but it is
    /// in the middle.
    #[test]
    fn a_kick_drum_keeps_its_beater() {
        let n = RATE as usize * 6;
        let clean = quiet_music(n, RATE);
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        let with = |sizes: [f32; 2]| {
            let mut x = clean.to_vec();
            for a in &at {
                for (x, size) in x.iter_mut().zip(sizes) {
                    add(x, *a, &click(size, 16e-6, RATE));
                    // the pick of a string right after it, so it does not tower
                    add(x, *a + 900, &click(size * 0.3, 25e-6, RATE));
                    add(x, *a + 1000, &click(-size * 0.3, 25e-6, RATE));
                    add(x, *a + 1100, &click(size * 0.3, 25e-6, RATE));
                }
            }
            x
        };
        let changed = |sizes: [f32; 2]| {
            let dirty = with(sizes);
            let mut x = dirty.clone();
            process(&mut x, 0, &params());
            at.iter().filter(|a| off(&x[0], &dirty[0], **a) > 1e-5).count()
        };
        let (both, one, opposite) = (changed([0.05, 0.045]), changed([0.05, 0.0]), changed([0.05, -0.045]));
        assert!(both <= 1, "{both} of {} beaters touched", at.len());
        assert!(one >= 24, "{one} clicks in one wall found");
        assert!(opposite >= 24, "{opposite} clicks that lift the stylus found");
    }

    /// Fuzz that never lets up throws up something like a click several times a
    /// second. Taken for one, it is always a loud one.
    #[test]
    fn a_wall_of_guitars_is_not_full_of_clicks() {
        let n = RATE as usize * 20;
        let mut seed = 11;
        let mut wall = |lean: f32| {
            let (mut a, mut b, mut lp, mut slow) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            (0..n)
                .map(|_| {
                    // a few hits, not a hiss: most samples are small, some are not
                    slow += 0.02 * (noise(&mut seed) - slow);
                    let e = noise(&mut seed) * (0.4 + 12.0 * slow.abs()) * (1.0 + 2.0 * noise(&mut seed).abs());
                    let y = e + 1.5 * a - 0.75 * b;
                    (a, b) = (y, a);
                    lp += 0.5 * (y - lp);
                    lp * lean
                })
                .collect::<Vec<f32>>()
        };
        let mut loud = vec![wall(0.12), wall(0.1)];
        let quiet: Vec<Vec<f32>> = loud.iter().map(|c| c.iter().map(|v| v * 0.01).collect()).collect();
        let clean = loud.clone();
        let found = process(&mut loud, 0, &TickParams { isolation_db: 3.0, ..params() }).iter().map(|c| c.len()).sum::<usize>();
        assert!(found <= 10, "{found} in 20 seconds");
        // real ones in there are still found, and small ones where it is quiet
        for (bed, size) in [(&clean, 0.8f32), (&quiet, 0.004)] {
            let mut x = bed.clone();
            let at: Vec<usize> = (1..90).map(|k| k * 10007).collect();
            at.iter().for_each(|a| add(&mut x[0], *a, &click(size, 16e-6, RATE)));
            let hits = process(&mut x, 0, &TickParams { isolation_db: 3.0, ..params() }).remove(0);
            let n = at.iter().filter(|a| hits.iter().any(|h| h.pos.abs_diff(**a) < 60)).count();
            assert!(n * 10 >= at.len() * 7, "{n} of {} at {size}", at.len());
        }
    }

    /// The stylus thrown one way and straight back has a notch right where the
    /// treble of a click is looked for. Still a tick, when it towers like this.
    #[test]
    fn a_tick_that_only_looks_dull_goes_too() {
        let clean = quiet_music(RATE as usize * 6, RATE);
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        let bump = |t: f64| (-0.5 * (t / 16e-6).powi(2)).exp();
        let tick = played(0.2, RATE, |t| bump(t) - bump(t - 56e-6));
        let mut x = clean.to_vec();
        at.iter().for_each(|a| add(&mut x[0], *a, &tick));
        let dirty = x.clone();
        process(&mut x, 0, &TickParams { treble: true, ..params() });
        let gone = at.iter().filter(|a| off(&x[0], &clean[0], **a) < 0.1 * off(&dirty[0], &clean[0], **a)).count();
        assert!(gone >= 24, "{gone} of {}", at.len());
    }

    /// The same tick with people clapping right after it. It does not tower over
    /// those, but it is over too fast for a clap. The claps stay.
    #[test]
    fn a_brief_tick_goes_in_applause_too() {
        let mut clean = quiet_music(RATE as usize * 6, RATE);
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        at.iter().for_each(|a| (3..9).for_each(|k| add(&mut clean[0], *a + 150 * k, &clap(0.04))));
        let bump = |t: f64| (-0.5 * (t / 16e-6).powi(2)).exp();
        let tick = played(0.2, RATE, |t| bump(t) - bump(t - 56e-6));
        let mut x = clean.to_vec();
        at.iter().for_each(|a| add(&mut x[0], *a, &tick));
        let dirty = x.clone();
        process(&mut x, 0, &TickParams { treble: true, ..params() });
        let gone = at.iter().filter(|a| off(&x[0], &clean[0], **a) < 0.1 * off(&dirty[0], &clean[0], **a)).count();
        let claps = at.iter().filter(|a| off(&x[0], &clean[0], **a + 900) > 1e-5).count();
        assert!(gone >= 24, "{gone} of {}", at.len());
        assert!(claps <= 1, "{claps} claps touched");
    }

    /// A finger snap and a bright synth on one side start with the edge of a click
    /// and ring on for some milliseconds, each in its own range.
    #[test]
    fn what_rings_on_is_music() {
        let clean = quiet_music(RATE as usize * 6, RATE);
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        let taken = |hz: f64, lasts: f64| {
            let mut sound = click(0.1, 16e-6, RATE);
            for (i, v) in sound.iter_mut().enumerate().skip(20) {
                let t = (i as f64 / RATE as f64) - 400e-6;
                *v += (0.05 * (std::f64::consts::TAU * hz * t).sin() * (-t / lasts).exp()) as f32;
            }
            let mut x = clean.to_vec();
            at.iter().for_each(|a| add(&mut x[0], *a, &sound));
            let before = x[0].clone();
            process(&mut x, 0, &TickParams { treble: true, ..params() });
            at.iter().filter(|a| off(&x[0], &before, **a) > 1e-5).count()
        };
        let (snap, synth, dirt) = (taken(2100.0, 3e-3), taken(7000.0, 2.5e-3), taken(2100.0, 1e-9));
        assert!(snap <= 1, "{snap} of {} snaps touched", at.len());
        assert!(synth <= 1, "{synth} of {} notes touched", at.len());
        assert!(dirt >= 26, "{dirt} clicks found");
    }

    /// A click a few milliseconds into the file has nothing before it to go by.
    #[test]
    fn a_click_right_at_the_start_goes_too() {
        let mut clean = quiet_music(RATE as usize * 2, RATE);
        clean.iter_mut().for_each(|c| c[..400].fill(0.0));
        let mut x = clean.to_vec();
        add(&mut x[0], 420, &click(0.1, 16e-6, RATE));
        let before = off(&x[0], &clean[0], 420);
        process(&mut x, 0, &params());
        assert!(off(&x[0], &clean[0], 420) < 0.1 * before);
    }
}
