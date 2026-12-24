//! Reads the platter speed off the record itself.
//!
//! No record is perfectly flat. Each turn lifts the stylus the same way, so
//! below 14 Hz there is a pattern that repeats once per turn. How often says
//! how fast the platter ran, to a few hundredths of a percent. Where the
//! pattern changes from one turn to the next, the record was turned over: that
//! finds the joins in a capture several sides were joined into.

use crate::audio::SourceAudio;
use crate::dsp::biquad;
use crate::dsp::denoise::{fft_pair, hann};
use realfft::num_complex::Complex;
use serde::{Deserialize, Serialize};

/// The speeds records are made for, rpm.
pub const SPEEDS: [f64; 3] = [100.0 / 3.0, 45.0, 78.26];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rotation {
    /// Measured platter speed.
    pub rpm: f32,
    /// The record speed it is closest to.
    pub nominal: f32,
    /// How fast the platter ran against that, percent.
    pub err_pct: f32,
    /// Where one side was joined to the next, source seconds.
    pub joins_s: Vec<f64>,
}

/// Rate the warp is looked at, Hz (about: a whole number of samples each).
const RATE: usize = 120;
/// Points per turn in a turn's pattern.
const POINTS: usize = 128;
const SEGMENT_S: usize = 60;
const FFT: usize = 1 << 16;

/// Below about 25 Hz, at about 120 Hz. Left minus right: warp is up and down
/// movement, and bass is cut side to side. Returns the exact rate too.
fn warp(src: &SourceAudio) -> (Vec<f32>, f64) {
    let first = (src.rate as usize / (RATE * 4)).max(1);
    let rate4 = src.rate as f64 / first as f64;
    let mut lp = biquad::butter_lowpass(rate4, 25.0, 6);
    let mut out = Vec::with_capacity(src.frames / first / 4 + 1);
    let chunk = first * 4 * 4096;
    let mut at = 0;
    while at < src.frames {
        let to = (at + chunk).min(src.frames);
        let l = src.read_channel(0, at as i64, to as i64);
        let x: Vec<f32> = if src.channels > 1 { l.iter().zip(&src.read_channel(1, at as i64, to as i64)).map(|(l, r)| 0.5 * (l - r)).collect() } else { l };
        let mut y: Vec<f32> = x.chunks(first).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
        biquad::run_cascade(&mut lp, &mut y);
        out.extend(y.iter().step_by(4));
        at = to;
    }
    (out, rate4 / 4.0)
}

/// Log power against its surroundings, so a line reads the same whatever it
/// stands on.
fn lines(x: &[f32]) -> Option<Vec<f32>> {
    let (fwd, _) = fft_pair(FFT);
    let mut buf = vec![0.0f32; FFT];
    let mean = x.iter().sum::<f32>() / x.len() as f32;
    for (b, (v, w)) in buf.iter_mut().zip(x.iter().zip(hann(x.len()))) {
        *b = (v - mean) * w;
    }
    let mut spec = vec![Complex::new(0.0f32, 0.0); FFT / 2 + 1];
    fwd.process(&mut buf, &mut spec).ok()?;
    let p: Vec<f32> = spec.iter().map(|c| c.norm_sqr().max(1e-20).log10()).collect();
    // median over about 1.5 Hz, on a coarse grid
    const GRID: usize = 32;
    let half = (0.75 * FFT as f64 / RATE as f64) as usize;
    let base: Vec<f32> = (0..p.len())
        .step_by(GRID)
        .map(|i| {
            let mut v: Vec<f32> = p[i.saturating_sub(half)..(i + half).min(p.len())].iter().step_by(8).copied().collect();
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        })
        .collect();
    Some(p.iter().enumerate().map(|(i, v)| v - base[(i / GRID).min(base.len() - 1)]).collect())
}

/// How well turns at `hz` explain the lines: the mean height of the harmonics.
fn comb(lines: &[f32], rate: f64, hz: f64) -> f32 {
    let bin = |f: f64| {
        let x = f * FFT as f64 / rate;
        let (i, t) = (x as usize, x.fract() as f32);
        lines[i] * (1.0 - t) + lines[i + 1] * t
    };
    let v: Vec<f32> = (2..).map(|h| h as f64 * hz).skip_while(|f| *f < 1.5).take_while(|f| *f < 13.0).map(bin).collect();
    v.iter().sum::<f32>() / v.len() as f32
}

pub fn measure(src: &SourceAudio) -> Option<Rotation> {
    let (x, rate) = warp(src);
    let seg = (SEGMENT_S as f64 * rate) as usize;
    let spectra: Vec<Vec<f32>> = if x.len() < seg { vec![] } else { x.chunks_exact(seg).filter_map(lines).collect() };
    if spectra.is_empty() {
        return None;
    }
    // the best speed near each nominal, within what a pitch slider can do
    let best_near = |nominal: f64| -> (f64, f32) {
        let score = |rpm: f64| spectra.iter().map(|s| comb(s, rate, rpm / 60.0)).sum::<f32>() / spectra.len() as f32;
        let sweep = |from: f64, to: f64, step: f64| (0..=((to - from) / step) as usize).map(|i| from + i as f64 * step).map(|r| (r, score(r))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let rough = sweep(nominal * 0.93, nominal * 1.07, nominal * 2e-4).0;
        sweep(rough * (1.0 - 3e-4), rough * (1.0 + 3e-4), nominal * 2e-5)
    };
    let mut found: Vec<(f64, (f64, f32))> = SPEEDS.iter().map(|n| (*n, best_near(*n))).collect();
    found.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
    let (nominal, (rpm, score)) = found[0];
    // ten times the power of what lies between, and clearly ahead
    if score < 0.8 || score < 1.6 * found[1].1 .1 {
        return None;
    }
    Some(Rotation { rpm: rpm as f32, nominal: nominal as f32, err_pct: ((rpm / nominal - 1.0) * 100.0) as f32, joins_s: joins(&x, rate, rpm).into_iter().map(|s| to_the_sample(src, s)).collect() })
}

/// The warp says where a join is to within a tenth of a second. A cut there
/// butts two different sounds together, and the jump gives the exact spot. One
/// that was crossfaded has no jump, and the warp's answer stands.
fn to_the_sample(src: &SourceAudio, at_s: f64) -> f64 {
    let rate = src.rate as f64;
    let from = ((at_s - 0.12) * rate).max(0.0) as i64;
    let to = ((at_s + 0.12) * rate).min(src.frames as f64) as i64;
    let mut jump = vec![0.0f32; (to - from).max(0) as usize];
    for c in 0..src.channels {
        for (j, w) in jump.iter_mut().zip(src.read_channel(c, from, to).windows(3)) {
            *j = j.max((w[2] - 2.0 * w[1] + w[0]).abs());
        }
    }
    let Some((p, h)) = jump.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)) else { return at_s };
    let near = (rate / 1000.0) as usize;
    let next = jump.iter().enumerate().filter(|(i, _)| i.abs_diff(p) > near).map(|x| *x.1).fold(0.0f32, f32::max);
    if h > 2.5 * next {
        // w[2] is the first sample of the new side
        (from + p as i64 + 2) as f64 / rate
    } else {
        at_s
    }
}

/// Where the pattern of the last turns stops and another one starts.
fn joins(x: &[f32], rate: f64, rpm: f64) -> Vec<f64> {
    const SPAN: usize = 6;
    let turn = rate * 60.0 / rpm;
    // below 0.6 Hz is drift, not pattern
    let mut hp = biquad::butter_highpass(rate, 0.6, 2);
    let mut y = x.to_vec();
    biquad::run_cascade(&mut hp, &mut y);
    let at = |p: f64| {
        let i = p as usize;
        let t = p.fract() as f32;
        y[i.min(y.len() - 1)] * (1.0 - t) + y[(i + 1).min(y.len() - 1)] * t
    };
    let turns = (y.len() as f64 / turn) as usize;
    if turns < 4 * SPAN {
        return Vec::new();
    }
    let pattern: Vec<Vec<f32>> = (0..turns).map(|k| (0..POINTS).map(|i| at((k as f64 + i as f64 / POINTS as f64) * turn)).collect()).collect();
    let mean = |from: usize| -> Vec<f32> { (0..POINTS).map(|i| pattern[from..from + SPAN].iter().map(|t| t[i]).sum::<f32>() / SPAN as f32).collect() };
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    let like: Vec<f32> = (SPAN..=turns - SPAN)
        .map(|k| {
            let (a, b) = (mean(k - SPAN), mean(k));
            dot(&a, &b) / (dot(&a, &a) * dot(&b, &b)).sqrt().max(1e-20)
        })
        .collect();
    let mut sorted = like.clone();
    sorted.sort_by(f32::total_cmp);
    // only when turns do look alike the rest of the time
    if sorted[sorted.len() / 2] < 0.8 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k < like.len() {
        if like[k] >= 0.45 {
            k += 1;
            continue;
        }
        let end = (k..like.len()).find(|i| like[*i] >= 0.45).unwrap_or(like.len());
        let low = (k..end).min_by(|a, b| like[*a].total_cmp(&like[*b])).unwrap();
        k = end + SPAN;
        // a loud thump upsets one turn; a new side is new for good
        let (before, after) = (low.saturating_sub(SPAN), (low + SPAN).min(like.len() - 1));
        if like[before] < 0.7 || like[after] < 0.7 {
            continue;
        }
        // to the sample: the split that leaves the least error against the
        // pattern before it and the one after
        let c = low + SPAN;
        let (a, b) = (mean(c.saturating_sub(SPAN + 2)), mean((c + 2).min(turns - SPAN)));
        let (from, to) = ((c.saturating_sub(4)) * POINTS, (c + 4).min(turns) * POINTS);
        let err = |i: usize, m: &[f32]| (pattern[i / POINTS][i % POINTS] - m[i % POINTS]).powi(2);
        let mut cost: f32 = (from..to).map(|i| err(i, &b)).sum();
        let mut best = (cost, from);
        for i in from..to {
            cost += err(i, &a) - err(i, &b);
            if cost < best.0 {
                best = (cost, i + 1);
            }
        }
        out.push(best.1 as f64 / POINTS as f64 * turn / rate);
    }
    out
}
