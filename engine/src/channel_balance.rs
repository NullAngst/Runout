//! Channel balance, read from the bass.
//!
//! Music leans left and right as it likes, so comparing how loud the channels
//! are says little. Deep bass is different: records are cut with it in the
//! middle, since a stylus cannot follow much of it up and down. So a difference
//! there comes from the cartridge, the preamp or the wiring.

use crate::audio::SourceAudio;
use crate::dsp::biquad;

pub struct Bass {
    /// How much louder left is than right, dB.
    pub left_db: f32,
    /// How far what the channels do not share sits below what they do, dB,
    /// once they are matched.
    pub side_db: f32,
}

/// Rate the bass is looked at, Hz (about).
const RATE: usize = 1200;
const WINDOW_S: usize = 10;

/// None for mono files, too little bass, or bass that is not in the middle.
pub fn from_bass(src: &SourceAudio) -> Option<Bass> {
    if src.channels != 2 {
        return None;
    }
    let step = (src.rate as usize / RATE).max(1);
    let rate = src.rate as f64 / step as f64;
    let mut filters: Vec<Vec<biquad::Biquad>> = (0..2)
        .map(|_| {
            let mut f = biquad::butter_highpass(rate, 45.0, 4);
            f.extend(biquad::butter_lowpass(rate, 110.0, 4));
            f
        })
        .collect();
    let window = WINDOW_S * RATE * step;
    // left power, right power, and what they share, per window
    let mut cov: Vec<(f64, f64, f64)> = Vec::new();
    let mut at = 0;
    while at + window <= src.frames {
        let ch: Vec<Vec<f32>> = (0..2)
            .map(|c| {
                let x = src.read_channel(c, at as i64, (at + window) as i64);
                let mut y: Vec<f32> = x.chunks(step).map(|v| v.iter().sum::<f32>() / v.len() as f32).collect();
                biquad::run_cascade(&mut filters[c], &mut y);
                y
            })
            .collect();
        let sum = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| *a as f64 * *b as f64).sum::<f64>() / a.len() as f64;
        cov.push((sum(&ch[0], &ch[0]), sum(&ch[1], &ch[1]), sum(&ch[0], &ch[1])));
        at += window;
    }
    let loud = cov.iter().map(|c| c.0 + c.1).fold(0.0, f64::max);
    if loud < 1e-7 {
        return None;
    }
    // Windows with bass in them, and the same bass on both sides. The gain is
    // the direction the two channels move along together.
    let mut diff: Vec<(f64, f64)> = cov
        .iter()
        .filter(|(l, r, s)| l + r > loud / 30.0 && *s > 0.95 * (l * r).sqrt())
        .map(|(l, r, s)| {
            let g = ((l - r) + ((l - r).powi(2) + 4.0 * s * s).sqrt()) / (2.0 * s);
            let (m, d) = (l / (g * g) + r + 2.0 * s / g, l / (g * g) + r - 2.0 * s / g);
            (20.0 * g.log10(), 10.0 * (d.max(1e-20) / m).log10())
        })
        .collect();
    if diff.len() < 3 {
        return None;
    }
    diff.sort_by(|a, b| a.0.total_cmp(&b.0));
    let left_db = diff[diff.len() / 2].0;
    // a cartridge does not change its mind from song to song
    if diff[diff.len() * 3 / 4].0 - diff[diff.len() / 4].0 > 0.8 {
        return None;
    }
    diff.sort_by(|a, b| a.1.total_cmp(&b.1));
    Some(Bass { left_db: left_db as f32, side_db: diff[diff.len() / 2].1 as f32 })
}
