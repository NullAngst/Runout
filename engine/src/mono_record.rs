//! Is this a mono record, and how do its two walls line up?
//!
//! A mono recording has the same sound in both walls of the groove. On a stereo
//! one the channels differ by a lot more than dirt does, even with the singer in
//! the middle, so there is no doubt between the two.
//!
//! For `dsp::both_walls` the channels also have to be equally loud and arrive
//! together. A cartridge that sits a hair crooked hears one wall some
//! microseconds late, and since a pivoted arm changes its angle on the way in,
//! that drifts along the side.

use crate::audio::SourceAudio;
use crate::auto;
use crate::dsp::azimuth::AzimuthCurve;
use crate::dsp::biquad;

/// How far what the channels do not share has to sit below what they do, dB,
/// and in which part of the loud passages.
const SAME_DB: f64 = -16.0;
const PART: f64 = 0.9;
/// Closer than this and it is one channel copied, with nothing to gain.
const COPY_DB: f64 = -70.0;
/// Where voices are, Hz. Under it there is rumble, over it dirt.
const VOICE_HZ: (f64, f64) = (300.0, 3000.0);
const WINDOW_S: f64 = 0.5;
/// This far below the loudest passages it is mostly noise, dB.
const LOUD_DB: f64 = 25.0;
/// The arm moves slowly: the middle of the readings this far around counts, in
/// seconds, one point for every few seconds.
const AROUND_S: f32 = 15.0;
const EVERY_S: f32 = 5.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Walls {
    /// How much louder left is than right, dB.
    pub left_db: f32,
    /// How to delay the right channel so that both arrive together. Empty when
    /// that cannot be read.
    pub lag: AzimuthCurve,
}

/// None for a stereo recording, and for files that hold one channel twice.
pub fn measure(a: &SourceAudio) -> Option<Walls> {
    let left_db = same_sound(a)?;
    Some(Walls { left_db, lag: lag(a) })
}

/// How to delay the right channel, read all along the side.
pub fn lag(a: &SourceAudio) -> AzimuthCurve {
    auto::measure_azimuth(a).map(|c| steady(&c)).unwrap_or_default()
}

fn middle(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// The difference in level when both channels hold the same sound, dB.
fn same_sound(a: &SourceAudio) -> Option<f32> {
    if a.channels != 2 {
        return None;
    }
    let fs = a.rate as f64;
    let mut filters: Vec<Vec<biquad::Biquad>> = (0..2)
        .map(|_| {
            let mut f = biquad::butter_highpass(fs, VOICE_HZ.0, 4);
            f.extend(biquad::butter_lowpass(fs, VOICE_HZ.1, 4));
            f
        })
        .collect();
    let window = (WINDOW_S * fs) as usize;
    // left power, right power, and what they share
    let mut all: Vec<(f64, f64, f64)> = Vec::new();
    for at in (0..a.frames.saturating_sub(window)).step_by(window) {
        let mut x = a.read(at as i64, (at + window) as i64);
        x.iter_mut().zip(&mut filters).for_each(|(x, f)| biquad::run_cascade(f, x));
        let product = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| *a as f64 * *b as f64).sum::<f64>() / window as f64;
        all.push((product(&x[0], &x[0]), product(&x[1], &x[1]), product(&x[0], &x[1])));
    }
    let mut power: Vec<f64> = all.iter().map(|w| w.0 + w.1).collect();
    power.sort_by(f64::total_cmp);
    // a pop is louder than any voice, but seldom
    let loud = *power.get(power.len() * 49 / 50)?;
    if loud < 1e-8 {
        return None;
    }
    let near = loud * 10f64.powf(-LOUD_DB / 10.0);
    let (mut gains, mut apart): (Vec<f64>, Vec<f64>) = all
        .iter()
        .filter(|w| w.0 + w.1 > near)
        .map(|(l, r, s)| {
            if *s <= 0.0 {
                return (0.0, 0.0);
            }
            // the direction the two channels move along together
            let g = ((l - r) + ((l - r).powi(2) + 4.0 * s * s).sqrt()) / (2.0 * s);
            let (shared, not) = (l / (g * g) + r + 2.0 * s / g, l / (g * g) + r - 2.0 * s / g);
            (20.0 * g.log10(), 10.0 * (not.max(1e-20) / shared).log10())
        })
        .unzip();
    if gains.len() < 4 {
        return None;
    }
    apart.sort_by(f64::total_cmp);
    let most = apart[((apart.len() as f64 * PART) as usize).min(apart.len() - 1)];
    (most < SAME_DB && apart[apart.len() / 2] > COPY_DB).then(|| middle(&mut gains) as f32)
}

fn steady(c: &AzimuthCurve) -> AzimuthCurve {
    let mut out = AzimuthCurve::default();
    let (Some(first), Some(last)) = (c.t.first(), c.t.last()) else { return out };
    for i in 0..=((last - first) / EVERY_S) as usize {
        let t = first + i as f32 * EVERY_S;
        let mut near: Vec<f64> = c.t.iter().zip(&c.us).filter(|(at, _)| (**at - t).abs() <= AROUND_S).map(|(_, us)| *us as f64).collect();
        if !near.is_empty() {
            out.t.push(t);
            out.us.push(middle(&mut near) as f32);
        }
    }
    out
}
