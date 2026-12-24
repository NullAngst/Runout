//! Click repair that tells a click from a loud guitar.
//!
//! `declick` flags every edge the music's own model cannot explain. On a calm
//! recording that is the dirt in the groove. On distorted guitars, drums and
//! applause it is also most of the attack, and rebuilding those dulls them.
//! A click has two marks music does not:
//!
//! - It stands alone. A string or a drum throws up one sharp edge after
//!   another, all about as tall. A click is one edge with nothing like it
//!   within 30 ms.
//! - It heals. Rebuild the few samples it hit and what is around them is
//!   ordinary again. Rebuild a slice out of a drum hit and the rest of the hit
//!   is still there.
//!
//! The rebuilt stretch is also grown to cover the tail a click leaves after its
//! edge (the stylus settling), which is a soft thud when it stays behind.

use super::declick::{clean_fit, Click};
use super::lpc;

#[derive(Clone, Copy, Debug)]
pub struct TickParams {
    /// How far above the residual noise level an edge must be, in dB.
    pub threshold_db: f32,
    /// Longest click, in samples, its tail included.
    pub max_len: usize,
    /// AR model order.
    pub order: usize,
    /// How far a click must stand above its neighbours, in dB.
    pub isolation_db: f32,
    pub rate: u32,
}

const FRAME: usize = 4096;
const CONTEXT: usize = 512;

/// `abs0` is the absolute sample index of x[0]: frames sit on a fixed grid, so
/// a block render decides the same as a full one.
pub fn process(x: &mut [f32], abs0: i64, prm: &TickParams) -> Vec<Click> {
    let n = x.len();
    let p = prm.order;
    if n < FRAME / 2 + 2 * p {
        return Vec::new();
    }
    let k = 10f32.powf(prm.threshold_db / 20.0);
    let need = 10f32.powf(prm.isolation_db / 20.0);
    let off = abs0.rem_euclid(FRAME as i64) as usize;
    let mut models: Vec<Option<Vec<f64>>> = Vec::new();
    // forward prediction error, and the hits: the error from both sides, over
    // the frame's own noise level
    let mut resid = vec![0.0f32; n];
    let mut hit = vec![false; n];
    for f in 0..(n + off).div_ceil(FRAME) {
        let f0 = (f * FRAME).saturating_sub(off);
        let f1 = ((f + 1) * FRAME).saturating_sub(off).min(n);
        let model = if f1 > f0 { clean_fit(&x[f0.saturating_sub(CONTEXT)..(f1 + CONTEXT).min(n)], p, k as f64) } else { None };
        if let Some(c) = &model {
            let (lo, hi) = (f0.max(p), f1.min(n - p));
            if hi > lo {
                let e: Vec<f64> = (lo..hi).map(|i| lpc::fwd_err(x, c, i)).collect();
                let sigma = (1.4826 * lpc::median_abs(&e)) as f32;
                for (i, e) in (lo..hi).zip(&e) {
                    let e = e.abs() as f32;
                    resid[i] = e;
                    hit[i] = sigma > 1e-7 && e > k * sigma && lpc::bwd_err(x, c, i).abs() as f32 > k * sigma;
                }
            }
        }
        models.push(model);
    }

    let mut out: Vec<Click> = Vec::new();
    let mut i = p;
    while i + p < n {
        if !hit[i] {
            i += 1;
            continue;
        }
        let s = i;
        let mut e = i + 1;
        let mut j = e;
        while j + p < n && j <= e + p / 3 {
            if hit[j] {
                e = j + 1;
            }
            j += 1;
        }
        i = e;
        if e - s + 2 > prm.max_len || out.last().is_some_and(|c| s <= c.pos + c.len) {
            continue;
        }
        let peak = resid[s..e].iter().fold(0.0f32, |m, v| m.max(*v));
        let around = neighbours(&resid, s, e, prm.rate);
        if peak < need * proof(e - s, prm.rate) * around {
            continue;
        }
        let Some(c) = models[((s + off) / FRAME).min(models.len() - 1)].as_ref() else { continue };
        if let Some(k) = heal(x, c, s, e, peak / need, around, prm) {
            // what the model made of the click is not evidence any more
            for (r, i) in resid[k.pos..(k.pos + k.len + p).min(n - p)].iter_mut().zip(k.pos..) {
                *r = lpc::fwd_err(x, c, i).abs() as f32;
            }
            i = i.max(k.pos + k.len);
            out.push(k);
        }
    }
    out
}

/// How tall the neighbours of [s, e) are, 30 ms either side. The third tallest
/// counts, since clicks do come in pairs.
fn neighbours(resid: &[f32], s: usize, e: usize, rate: u32) -> f32 {
    const PEERS: usize = 3;
    let (slot, gap, reach) = (rate as usize / 2000, rate as usize * 3 / 2000, rate as usize * 3 / 100);
    let mut top = [0.0f32; PEERS];
    for (a, b) in [(s.saturating_sub(reach), s.saturating_sub(gap)), ((e + gap).min(resid.len()), (e + reach).min(resid.len()))] {
        for v in resid[a..b].chunks(slot.max(1)) {
            let m = v.iter().fold(0.0f32, |m, v| m.max(*v));
            if let Some(i) = top.iter().position(|t| m > *t) {
                top[i..].rotate_right(1);
                top[i] = m;
            }
        }
    }
    top[PEERS - 1]
}

/// The longer the stretch to rebuild, the more it has to stand out: past a
/// sixth of a millisecond a burst of guitar gets likelier than dirt, and there
/// is more music to lose.
fn proof(len: usize, rate: u32) -> f32 {
    (len as f32 * 6000.0 / rate as f32).max(1.0)
}

/// Decay times tried for the tail, in seconds. A cartridge settles within these.
const TAILS: [f64; 7] = [40e-6, 65e-6, 100e-6, 150e-6, 220e-6, 320e-6, 450e-6];

/// Take the click at [s, e) out and see whether that healed it: nothing left
/// around it, or in the 30 ms beyond (`around`), may come near `limit`. Leaves
/// x alone when it did not.
///
/// The samples of the edge itself are lost and get rebuilt. The tail is not:
/// it is a smooth decay with the music still under it, so its size is solved
/// for along with the lost samples and it is subtracted.
fn heal(x: &mut [f32], c: &[f64], s: usize, e: usize, limit: f32, around: f32, prm: &TickParams) -> Option<Click> {
    let p = prm.order;
    let near = prm.rate as usize * 3 / 2000;
    let g0 = s - 1;
    let span = prm.max_len.max(e + 1 - g0);
    if g0 < near + p || g0 + 2 * span + near + p > x.len() {
        return None;
    }
    let before: f64 = (g0 - near..g0).map(|i| lpc::fwd_err(x, c, i).powi(2)).sum::<f64>() / near as f64;
    // every try is judged over the same stretch: how much error is left in it,
    // plus a price for each sample given up and each decay added
    let price = 12.0 * before;
    let mut best: Option<(f64, usize, f64, Vec<f64>)> = None;
    for grow in [1usize, 4, 8, 14, 22, 34, 50, 70] {
        let g1 = e + grow;
        if g1 - g0 > span {
            break;
        }
        for tail in TAILS {
            let Some((cost, sol)) = solve(x, c, g0, g1, tail, 2 * span, prm.rate) else { continue };
            let total = cost + price * sol.len() as f64;
            if best.as_ref().map(|b| total < b.0).unwrap_or(true) {
                best = Some((total, g1, tail, sol));
            }
        }
    }
    let (_, g1, tail, sol) = best?;
    let end = g0 + 2 * span;
    let mut w: Vec<f32> = x[g0 - near - p..end + p].to_vec();
    let w0 = g0 - near - p;
    let gap = g1 - g0;
    for (i, v) in w.iter_mut().enumerate().take(end - w0).skip(g0 - w0) {
        let k = i + w0 - g0;
        if k < gap {
            *v = sol[k] as f32;
        } else {
            *v -= (sol[gap] * decay(k, tail, prm.rate)) as f32;
        }
    }
    let err = |a: usize, b: usize| (a - w0..b - w0).map(|i| lpc::fwd_err(&w, c, i).abs() as f32).fold(0.0f32, f32::max);
    if err(g0 - near, g0).max(err(g1, g1 + near.min(end - g1))).max(around) * proof(gap, prm.rate) > limit {
        return None;
    }
    let mut size = 0.0f32;
    let mut len = gap;
    for i in g0..end {
        let d = (x[i] - w[i - w0]).abs();
        size = size.max(d);
        if d > 1e-5 {
            len = i + 1 - g0;
        }
        x[i] = w[i - w0];
    }
    Some(Click { pos: g0, len, size })
}

fn decay(k: usize, tau: f64, rate: u32) -> f64 {
    (-(k as f64) / (tau * rate as f64)).exp()
}

/// The samples of [g0, g1) and the size of the tail after them that leave the
/// least prediction error over `span` samples from g0. Returns what is left
/// and the solution.
fn solve(x: &[f32], c: &[f64], g0: usize, g1: usize, tail: f64, span: usize, rate: u32) -> Option<(f64, Vec<f64>)> {
    let gap = g1 - g0;
    let m = gap + 1;
    // each row is one prediction error, written as known + sum(col * unknown)
    let mut ata = vec![0.0f64; m * m];
    let mut atb = vec![0.0f64; m];
    let mut btb = 0.0;
    let mut row = vec![0.0f64; m];
    for r in 0..span {
        let mut known = 0.0;
        row.fill(0.0);
        for (k, ck) in c.iter().enumerate() {
            let i = g0 + r - k.min(g0 + r);
            if i >= g0 && i < g1 {
                row[i - g0] += ck;
            } else {
                known += ck * x[i] as f64;
                if i >= g1 {
                    row[gap] -= ck * decay(i - g0, tail, rate);
                }
            }
        }
        btb += known * known;
        let first = r.saturating_sub(c.len() - 1).min(gap);
        let last = (r + 1).min(gap);
        let used: Vec<usize> = (first..last).chain(gap..m).collect();
        for (n, &a) in used.iter().enumerate() {
            atb[a] -= row[a] * known;
            for &b in &used[n..] {
                ata[a * m + b] += row[a] * row[b];
            }
        }
    }
    // Cholesky on the upper triangle, nudged so that near-equal decays solve
    let mut l = vec![0.0f64; m * m];
    for i in 0..m {
        for j in 0..=i {
            let mut v = ata[j * m + i] * if i == j { 1.0 + 1e-9 } else { 1.0 };
            for k in 0..j {
                v -= l[i * m + k] * l[j * m + k];
            }
            if i == j {
                if v <= 0.0 {
                    return None;
                }
                l[i * m + i] = v.sqrt();
            } else {
                l[i * m + j] = v / l[j * m + j];
            }
        }
    }
    let mut y = atb.clone();
    for i in 0..m {
        for k in 0..i {
            y[i] -= l[i * m + k] * y[k];
        }
        y[i] /= l[i * m + i];
    }
    let left = btb - y.iter().map(|v| v * v).sum::<f64>();
    for i in (0..m).rev() {
        for k in i + 1..m {
            y[i] -= l[k * m + i] * y[k];
        }
        y[i] /= l[i * m + i];
    }
    Some((left.max(0.0), y))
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

    /// A stylus hitting dirt: an edge two samples long and a decay.
    fn click(size: f32, tau: f32) -> Vec<f32> {
        (0..60).map(|k| size * if k < 2 { (k + 1) as f32 / 3.0 } else { (-(k as f32 - 2.0) / tau).exp() }).collect()
    }

    fn params() -> TickParams {
        TickParams { threshold_db: 11.0, max_len: 96, order: 24, isolation_db: 4.0, rate: RATE }
    }

    #[test]
    fn clicks_go_and_loud_music_stays() {
        let clean = loud_music(RATE as usize * 6);
        let mut untouched = clean.clone();
        let on_music = process(&mut untouched, 0, &params()).len();
        let old = super::super::declick::process(&mut clean.clone(), 0, &super::super::declick::ClickParams { threshold_db: 13.0, max_len: 96, order: 24, passes: 2 }).len();
        assert!(on_music <= 3 && old > 10 * on_music.max(1), "{on_music} repairs of clean music, {old} by the plain declicker");

        let mut x = clean.clone();
        let at: Vec<usize> = (1..28).map(|k| k * 10007).collect();
        for (j, &a) in at.iter().enumerate() {
            for (k, v) in click(if j % 2 == 0 { 0.4 } else { -0.4 }, 4.0 + (j % 5) as f32 * 2.0).iter().enumerate() {
                x[a + k] += v;
            }
        }
        let energy = |x: &[f32], a: usize| (a - 20..a + 90).map(|i| (x[i] - clean[i]).powi(2)).sum::<f32>();
        let before: Vec<f32> = at.iter().map(|a| energy(&x, *a)).collect();
        let hits = process(&mut x, 0, &params());
        let found = at.iter().filter(|a| hits.iter().any(|h| h.pos <= **a + 4 && h.pos + h.len > **a)).count();
        assert!(found * 10 >= at.len() * 8, "found {found} of {}", at.len());
        // edge and tail: what is left of a typical one is under a tenth
        let mut left: Vec<f32> = at.iter().zip(&before).map(|(a, b)| energy(&x, *a) / b).collect();
        left.sort_by(f32::total_cmp);
        assert!(left[left.len() / 2] < 0.1, "{left:?}");
    }

    #[test]
    fn a_block_decides_like_the_whole() {
        let mut x = loud_music(RATE as usize * 4);
        for a in (5000..180000).step_by(9001) {
            for (k, v) in click(0.35, 7.0).iter().enumerate() {
                x[a + k] += v;
            }
        }
        let mut whole = x.clone();
        process(&mut whole, 0, &params());
        let (a, b, pad) = (60000, 110000, 14400);
        let mut part = x[a - pad..b + pad].to_vec();
        process(&mut part, (a - pad) as i64, &params());
        assert_eq!(whole[a..b], part[pad..pad + b - a]);
    }

    #[test]
    fn silence_and_short_buffers_are_fine() {
        assert!(process(&mut [0.0; 100], 0, &params()).is_empty());
        assert!(process(&mut vec![0.0; 20000], 3, &params()).is_empty());
    }
}
