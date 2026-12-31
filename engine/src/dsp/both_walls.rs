//! A mono record, played by a stereo cartridge.
//!
//! Both walls of the groove hold the same sound, so whatever differs between
//! the channels is dirt, wear and rumble. Most clicks are in one wall only, and
//! at that moment the other wall is fine.
//!
//! So this goes through the record spot by spot and asks how much of the sum
//! moves along with the difference. That part comes out. Where the left wall is
//! dirty the right one is what is left, and the other way around. The result is
//! always somewhere between the two walls, so nothing that is in both can get
//! lost, loud consonants included. Nothing has to be found first either.
//!
//! Twice, since dirt comes in two kinds. Ticks are over in a fraction of a
//! millisecond: those by the clock, over `TICKS_HZ`. The thump after them,
//! rumble and rushing are slower and sit in some range: those band by band.
//!
//! By chance a voice moves along with the difference a little, too. The louder
//! it is next to the difference, the more so, and the less it gets believed.
//!
//! The channels have to line up and be equally loud. See `mono_record`.

use crate::dsp::biquad;
use crate::dsp::denoise::{fft_pair, hann};
use realfft::num_complex::Complex;

const WARP_HZ: f64 = 150.0;
/// Ticks have plenty up here and a voice has little.
const TICKS_HZ: f64 = 1500.0;
/// How long a look at a tick is, and the reach of the filter, in seconds.
const TICK_S: f64 = 0.5e-3;
const FILTER_S: f64 = 1.3e-3;
/// A band is looked at for this long, about, and together with its neighbors.
const BAND_S: f64 = 5.3e-3;
const FRAMES: usize = 5;
const BANDS: usize = 3;
/// The walls differ by at least this much of a hit when it is dirt. Looked for
/// this far around it, in what is sharp at this scale, in seconds.
const DIFFER: f32 = 0.42;
const NEAR_S: f64 = 0.3e-3;
const SHARP_S: f64 = 83e-6;
/// How much the voice speaks against believing it, for ticks and for bands.
const DOUBT_TICKS: f32 = 0.1;
const DOUBT_BANDS: f32 = 0.15;

/// The sum of the two walls without their dirt, and the difference between
/// them. `abs0` is where the first sample sits in the recording, so that every
/// block decides alike.
pub fn merge(left: &[f32], right: &[f32], abs0: i64, rate: u32) -> (Vec<f32>, Vec<f32>) {
    let mut sum: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect();
    let mut diff: Vec<f32> = left.iter().zip(right).map(|(l, r)| 0.5 * (l - r)).collect();
    // warp and rumble tower over everything else in there and say nothing about
    // the voice
    biquad::run_cascade_zero_phase(&biquad::butter_highpass(rate as f64, WARP_HZ, 4), &mut diff);
    ticks(&mut sum, &diff, rate);
    bands(&mut sum, &diff, abs0, rate);
    (sum, diff)
}

/// Do both walls hold the hit at `i` alike? Then it was cut into the record: a T
/// or a K starts as sharp as a click. Dirt hardly ever hits both walls the same.
/// `x` is what the walls have in common and `diff` what they do not.
pub fn alike(x: &[f32], diff: &[f32], i: usize, rate: u32) -> bool {
    // against what is a little before and after, which leaves what is sharp
    let step = (SHARP_S * rate as f64).round().max(1.0) as usize;
    let near = (NEAR_S * rate as f64) as usize;
    let sharp = |v: &[f32]| (i.saturating_sub(near).max(step)..(i + near + 1).min(v.len().saturating_sub(step))).map(|j| (v[j] - 0.5 * (v[j - step] + v[j + step])).abs()).fold(0.0f32, f32::max);
    sharp(diff) < DIFFER * sharp(x)
}

/// Highpass without delay, a sinc under a Hamming window. One half of it, the
/// middle first.
fn highpass(rate: u32) -> Vec<f32> {
    let fs = rate as f64;
    let half = (FILTER_S * fs).round() as usize;
    (0..=half)
        .map(|i| {
            let x = std::f64::consts::PI * i as f64;
            let low = if i == 0 { 2.0 * TICKS_HZ / fs } else { (2.0 * TICKS_HZ / fs * x).sin() / x };
            let window = 0.54 + 0.46 * (x / half as f64).cos();
            ((if i == 0 { 1.0 } else { 0.0 }) - low * window) as f32
        })
        .collect()
}

/// `x` through a filter given by one half of it.
fn through(x: &[f32], half: &[f32]) -> Vec<f32> {
    let reach = half.len() - 1;
    let mut padded = vec![0.0f32; x.len() + 2 * reach];
    padded[reach..reach + x.len()].copy_from_slice(x);
    (0..x.len())
        .map(|n| {
            let w = &padded[n..=n + 2 * reach];
            let (before, after) = (&w[..reach], &w[reach + 1..]);
            half[0] * w[reach] + half[1..].iter().zip(before.iter().rev().zip(after)).map(|(h, (a, b))| h * (a + b)).sum::<f32>()
        })
        .collect()
}

/// One half of a Hann window that adds up to 1.
fn look(seconds: f64, rate: u32) -> Vec<f32> {
    let half = (seconds * rate as f64 / 2.0).round().max(1.0) as usize;
    let mut w: Vec<f32> = (0..half).map(|i| (0.5 + 0.5 * (std::f64::consts::PI * i as f64 / half as f64).cos()) as f32).collect();
    let all = 2.0 * w.iter().sum::<f32>() - w[0];
    w.iter_mut().for_each(|v| *v /= all);
    w.push(0.0);
    w
}

fn ticks(sum: &mut [f32], diff: &[f32], rate: u32) {
    let hp = highpass(rate);
    let (m, d) = (through(sum, &hp), through(diff, &hp));
    let w = look(TICK_S, rate);
    let product = |a: &[f32], b: &[f32]| through(&a.iter().zip(b).map(|(a, b)| a * b).collect::<Vec<_>>(), &w);
    let (md, dd, mm) = (product(&m, &d), product(&d, &d), product(&m, &m));
    for (i, v) in sum.iter_mut().enumerate() {
        *v -= (md[i] / (dd[i] + DOUBT_TICKS * mm[i] + 1e-16)).clamp(-1.0, 1.0) * d[i];
    }
}

fn bands(sum: &mut [f32], diff: &[f32], abs0: i64, rate: u32) {
    let n = sum.len();
    let size = ((BAND_S * rate as f64) as usize).next_power_of_two().max(64);
    let hop = size / 4;
    let bins = size / 2 + 1;
    let (fwd, inv) = fft_pair(size);
    let win = hann(size);
    let norm = 1.0 / (size as f32 * 1.5);
    let first = -abs0.rem_euclid(hop as i64) - (size - hop) as i64;
    let frames = ((n as i64 - first) as usize).div_ceil(hop);

    let mut time = vec![0.0f32; size];
    let mut spectra = |x: &[f32]| -> Vec<Complex<f32>> {
        let mut all = vec![Complex::new(0.0f32, 0.0); frames * bins];
        for (f, spec) in all.chunks_mut(bins).enumerate() {
            let at = first + (f * hop) as i64;
            for (i, t) in time.iter_mut().enumerate() {
                let k = at + i as i64;
                *t = if k >= 0 && (k as usize) < n { x[k as usize] * win[i] } else { 0.0 };
            }
            let _ = fwd.process(&mut time, spec);
        }
        all
    };
    let (m, d) = (spectra(sum), spectra(diff));

    // what they share and how loud they are, over a few bands and frames
    let around = |v: &dyn Fn(usize) -> f32| -> Vec<f32> {
        let mut wide = vec![0.0f32; frames * bins];
        for (f, row) in wide.chunks_mut(bins).enumerate() {
            for (k, w) in row.iter_mut().enumerate() {
                *w = (k.saturating_sub(BANDS / 2)..(k + BANDS / 2 + 1).min(bins)).map(|j| v(f * bins + j)).sum();
            }
        }
        let mut out = vec![0.0f32; frames * bins];
        for (f, row) in out.chunks_mut(bins).enumerate() {
            for g in f.saturating_sub(FRAMES / 2)..(f + FRAMES / 2 + 1).min(frames) {
                row.iter_mut().zip(&wide[g * bins..]).for_each(|(o, w)| *o += w);
            }
        }
        out
    };
    let md = around(&|i| m[i].re * d[i].re + m[i].im * d[i].im);
    let dd = around(&|i| d[i].norm_sqr());
    let mm = around(&|i| m[i].norm_sqr());

    let mut out = vec![0.0f32; n];
    let mut spec = vec![Complex::new(0.0f32, 0.0); bins];
    for f in 0..frames {
        for (k, s) in spec.iter_mut().enumerate() {
            let i = f * bins + k;
            *s = m[i] - d[i] * (md[i] / (dd[i] + DOUBT_BANDS * mm[i] + 1e-20)).clamp(-1.0, 1.0);
        }
        spec[0].im = 0.0;
        spec[bins - 1].im = 0.0;
        if inv.process(&mut spec, &mut time).is_err() {
            return;
        }
        let at = first + (f * hop) as i64;
        for (i, t) in time.iter().enumerate() {
            let k = at + i as i64;
            if k >= 0 && (k as usize) < n {
                out[k as usize] += t * win[i] * norm;
            }
        }
    }
    sum.copy_from_slice(&out);
}
