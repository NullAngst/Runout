//! Is there any bass on it at all?
//!
//! On a record with somebody talking, a flute or a choir, everything under 50 Hz
//! is rumble. Music with a bass or a drum has as much down there as anywhere
//! else, if only now and then, so the loudest moments of the low bands decide.

use crate::audio::SourceAudio;
use crate::dsp::biquad;

/// Low bands looked at, and where the voices are to compare with, Hz.
const LOW_HZ: [(f64, f64); 2] = [(35.6, 44.9), (44.5, 56.1)];
const PROGRAM_HZ: (f64, f64) = (100.0, 500.0);
/// This far below the program and it is rumble, dB. Spoken word is 45 below,
/// music with any bass on it 15 at most.
const EMPTY_DB: f32 = 30.0;
/// Rate this is looked at, Hz (about).
const RATE: usize = 1200;
const WINDOW_S: f64 = 0.5;

/// Nothing but rumble under 50 Hz?
pub fn is_empty(a: &SourceAudio) -> bool {
    let step = (a.rate as usize / RATE).max(1);
    let rate = a.rate as f64 / step as f64;
    let mut bands: Vec<(Vec<biquad::Biquad>, Vec<f32>)> = LOW_HZ
        .iter()
        .chain([&PROGRAM_HZ])
        .map(|(lo, hi)| {
            // steep, or a deep voice counts as bass
            let mut f = biquad::butter_highpass(rate, *lo, 8);
            f.extend(biquad::butter_lowpass(rate, *hi, 8));
            (f, Vec::new())
        })
        .collect();
    let window = (WINDOW_S * rate) as usize * step;
    for at in (0..a.frames.saturating_sub(window)).step_by(window) {
        let x: Vec<f32> = a.read_mono(at as i64, (at + window) as i64).chunks(step).map(|v| v.iter().sum::<f32>() / v.len() as f32).collect();
        for (filter, levels) in &mut bands {
            let mut y = x.clone();
            biquad::run_cascade(filter, &mut y);
            let p = y.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / y.len() as f64;
            levels.push((10.0 * p.max(1e-20).log10()) as f32);
        }
    }
    // a pop thumps down there too, but not one time in twenty
    let mut level = |i: usize, part: f64| -> Option<f32> {
        let v = &mut bands[i].1;
        v.sort_by(f32::total_cmp);
        v.get((v.len() as f64 * part) as usize).copied()
    };
    let Some(program) = level(LOW_HZ.len(), 0.8).filter(|l| *l > -70.0) else { return false };
    (0..LOW_HZ.len()).all(|i| level(i, 0.95).is_some_and(|l| l < program - EMPTY_DB))
}
