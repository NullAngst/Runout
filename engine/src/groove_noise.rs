//! Finds bare groove: a stretch with nothing on it but surface noise, for the
//! denoiser to learn from.
//!
//! The quietest spot of a side is not always that. A live record never stops,
//! and a capture trimmed to the music has no lead-in, so the quietest spot is
//! an audience or a held chord. Learned as noise, it gets taken out of
//! everything. Bare groove sits far below the music and it holds still: a fade
//! slides past that level and a quiet intro jumps around it. An audience between
//! songs can hold still too, but it is all voices and hands: at 10 kHz there is
//! next to nothing left of it, where a groove hisses on. Levels are taken above
//! 300 Hz, since rumble and warp are often louder than the hiss.

use crate::audio::SourceAudio;
use crate::dsp::biquad;
use crate::dsp::denoise::NoiseProfile;

/// Seconds per level reading.
const STEP_S: f64 = 0.05;
/// How far below the music a stretch at the start or end of a side must be.
const BELOW_AT_EDGE_DB: f32 = 22.0;
/// The same for one anywhere else, where a pause in the music is likelier.
const BELOW_ANYWHERE_DB: f32 = 32.0;
/// How far apart the readings in bare groove may be, the odd click left out,
/// and how far it may get louder or quieter from its first half to its second.
const SPREAD_DB: f32 = 6.0;
const SLIDE_DB: f32 = 3.0;
/// How much quieter bare groove may be at 10 kHz than at 1.7, per Hz. It loses
/// 6 to 8 dB. An audience loses 24 or more.
const DROPS_DB: f32 = 12.0;

pub struct Levels {
    step: usize,
    /// None where the file is digitally silent: that is no groove at all.
    db: Vec<Option<f32>>,
    /// The level the music mostly plays at.
    music_db: f32,
}

pub fn levels(src: &SourceAudio) -> Levels {
    let step = ((src.rate as f64 * STEP_S) as usize).max(1);
    let mut hp = biquad::butter_highpass(src.rate as f64, 300.0, 4);
    let mut db = Vec::with_capacity(src.frames / step + 1);
    let mut at = 0;
    while at + step <= src.frames {
        let to = (at + step * 200).min(src.frames);
        let mut x = src.read_mono(at as i64, to as i64);
        let silent: Vec<bool> = x.chunks_exact(step).map(|c| c.iter().filter(|v| v.abs() < 1e-6).count() > step / 10).collect();
        biquad::run_cascade(&mut hp, &mut x);
        for (c, silent) in x.chunks_exact(step).zip(silent) {
            let p = c.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / step as f64;
            let l = (10.0 * p.max(1e-20).log10()) as f32;
            db.push(if silent || l < -95.0 { None } else { Some(l) });
        }
        at = to;
    }
    let mut v: Vec<f32> = db.iter().flatten().copied().collect();
    v.sort_by(f32::total_cmp);
    let music_db = v.get(v.len() * 4 / 5).copied().unwrap_or(-120.0);
    Levels { step, db, music_db }
}

impl Levels {
    /// Loudest reading in [from, to), or None if any of it is silence.
    fn loudest(&self, from: usize, to: usize) -> Option<f32> {
        let (a, b) = (from / self.step, to.div_ceil(self.step).min(self.db.len()));
        self.db.get(a..b)?.iter().try_fold(-200.0f32, |m, v| v.map(|v| m.max(v)))
    }

    /// Is [from, to), near the start or end of a side, bare groove? Goes by the
    /// level it mostly has: a lead-in with clicks in it still is one.
    pub fn bare_at_edge(&self, from: usize, to: usize) -> bool {
        let v = self.db.get(from / self.step..(to / self.step).min(self.db.len())).unwrap_or(&[]);
        steady(v) && middle(v).is_some_and(|l| self.music_db - l >= BELOW_AT_EDGE_DB)
    }

    /// The quietest bare groove anywhere, up to 1.5 s of it.
    pub fn bare_anywhere(&self) -> Option<(usize, usize)> {
        const LEAST: usize = 3;
        let quietest = (0..self.db.len().saturating_sub(LEAST - 1))
            .filter(|i| steady(&self.db[*i..i + LEAST]))
            .filter_map(|i| self.loudest(i * self.step, (i + LEAST) * self.step).map(|l| (i, l)))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let (i, l) = quietest;
        if self.music_db - l < BELOW_ANYWHERE_DB {
            return None;
        }
        let same = |i: usize| self.db[i].is_some_and(|v| v <= l + 3.0);
        let (mut a, mut b) = (i, i + LEAST);
        while b < self.db.len() && b - a < 30 && same(b) {
            b += 1;
        }
        while a > 0 && b - a < 30 && same(a - 1) {
            a -= 1;
        }
        Some((a * self.step, b * self.step))
    }

    /// Starts of the `n` quietest stretches of `len` samples that are music:
    /// not silence, not bare groove.
    pub fn quiet_music(&self, len: usize, n: usize) -> Vec<usize> {
        let w = (len / self.step).max(1);
        let mut v: Vec<(f32, usize)> = (0..self.db.len() / w)
            .filter_map(|i| {
                let c = &self.db[i * w..(i + 1) * w];
                let quietest = c.iter().try_fold(200.0f32, |m, v| v.map(|v| m.min(v)))?;
                let loudest = c.iter().flatten().fold(-200.0f32, |m, v| m.max(*v));
                (self.music_db - quietest < BELOW_ANYWHERE_DB).then_some((loudest, i * w * self.step))
            })
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().take(n).map(|x| x.1).collect()
    }
}

/// Does it go on to the top like groove noise does, and not stop like a crowd?
/// A file too slow to have a top cannot tell.
pub fn hisses(n: &NoiseProfile) -> bool {
    n.rate < 24000 || n.density(1200.0, 2400.0) - n.density(8000.0, 12000.0) <= DROPS_DB
}

/// The level half of the readings are under.
fn middle(v: &[Option<f32>]) -> Option<f32> {
    let mut v: Vec<f32> = v.iter().flatten().copied().collect();
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Does the level hold still, but for a click here and there?
fn steady(v: &[Option<f32>]) -> bool {
    let mut s: Vec<f32> = v.iter().flatten().copied().collect();
    if s.is_empty() {
        return false;
    }
    s.sort_by(f32::total_cmp);
    let odd = s.len() / 5;
    let (first, second) = v.split_at(v.len() / 2);
    let slide = middle(first).zip(middle(second)).map(|(a, b)| (a - b).abs()).unwrap_or(0.0);
    // too few readings to say anything about halves
    let slides = v.len() >= 8 && slide > SLIDE_DB;
    s[s.len() - 1 - odd] - s[odd] <= SPREAD_DB && !slides
}
