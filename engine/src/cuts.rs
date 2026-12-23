//! Cuts: stretches taken out of a track, a cough, a dropout, a bad splice,
//! a tuning break. Stored as the track's `joins`, the same thing the 8-track
//! program change join uses, so export removes them with a short crossfade
//! across each cut and playback skips them.
//!
//! Positions are source seconds, as captured, like track bounds.

use crate::project::{Join, Project};
use crate::{Error, Result};

/// Crossfade across a cut, ms. Long enough to hide the splice, short enough
/// not to smear a transient.
pub const DEFAULT_XFADE_MS: f32 = 20.0;
/// Shortest cut taken, seconds.
pub const MIN_CUT_S: f64 = 0.002;

/// Sort a track's cuts and merge the ones that touch or overlap. Every cut is
/// taken out on its own, so two over the same stretch would take it out twice
/// and eat into the audio after them.
pub fn merge(joins: &mut Vec<Join>) {
    joins.sort_by(|x, y| x.start_s.partial_cmp(&y.start_s).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<Join> = Vec::with_capacity(joins.len());
    for j in joins.drain(..) {
        match out.last_mut() {
            Some(l) if j.start_s <= l.end_s => {
                l.end_s = l.end_s.max(j.end_s);
                l.xfade_ms = l.xfade_ms.max(j.xfade_ms);
            }
            _ => out.push(j),
        }
    }
    *joins = out;
}

/// Do these cuts leave nothing of a track running [start_s, end_s)?
fn takes_all(joins: &[Join], start_s: f64, end_s: f64) -> bool {
    let cut: f64 = joins.iter().map(|j| (j.end_s.min(end_s) - j.start_s.max(start_s)).max(0.0)).sum();
    end_s - start_s - cut < MIN_CUT_S
}

/// Cut [start_s, end_s) out of every track on `source_id` it touches. A cut
/// that overlaps one already there merges with it. Returns the number of
/// tracks changed.
pub fn add(p: &mut Project, source_id: u64, start_s: f64, end_s: f64, xfade_ms: f32) -> Result<usize> {
    let (a, b) = (start_s.min(end_s), start_s.max(end_s));
    if b - a < MIN_CUT_S {
        return Err(Error::Project("select something to cut".into()));
    }
    let mut changed = 0;
    for t in p.tracks.iter_mut().filter(|t| t.source_id == source_id) {
        let lo = a.max(t.start_s);
        let hi = b.min(t.end_s);
        if hi - lo < MIN_CUT_S {
            continue;
        }
        let mut joins = t.joins.clone();
        joins.push(Join { start_s: lo, end_s: hi, xfade_ms });
        merge(&mut joins);
        // on its own or together with the cuts already there
        if takes_all(&joins, t.start_s, t.end_s) {
            return Err(Error::Project("that would cut a whole track: delete the track instead".into()));
        }
        t.joins = joins;
        t.analysis = None;
        changed += 1;
    }
    if changed == 0 {
        return Err(Error::Project("nothing to cut there: a cut has to be inside a track".into()));
    }
    Ok(changed)
}

/// Put a cut back.
pub fn remove(p: &mut Project, track_id: u64, index: usize) -> Result<()> {
    let t = p.tracks.iter_mut().find(|t| t.id == track_id).ok_or_else(|| Error::Project("no such track".into()))?;
    if index >= t.joins.len() {
        return Err(Error::Project("no such cut".into()));
    }
    t.joins.remove(index);
    t.analysis = None;
    Ok(())
}

/// Split a track's cuts at `at_s` for a new boundary there: (before, after).
pub fn split_joins(joins: &[Join], at_s: f64) -> (Vec<Join>, Vec<Join>) {
    let mut before = Vec::new();
    let mut after = Vec::new();
    for j in joins {
        if j.end_s <= at_s {
            before.push(j.clone());
        } else if j.start_s >= at_s {
            after.push(j.clone());
        } else {
            before.push(Join { start_s: j.start_s, end_s: at_s, xfade_ms: j.xfade_ms });
            after.push(Join { start_s: at_s, end_s: j.end_s, xfade_ms: j.xfade_ms });
        }
    }
    (before, after)
}

/// The parts of these cuts that fall inside [start_s, end_s).
pub fn within(joins: &[Join], start_s: f64, end_s: f64) -> Vec<Join> {
    let mut v: Vec<Join> = joins
        .iter()
        .map(|j| Join { start_s: j.start_s.max(start_s), end_s: j.end_s.min(end_s), xfade_ms: j.xfade_ms })
        .filter(|j| j.end_s - j.start_s >= MIN_CUT_S)
        .collect();
    merge(&mut v);
    v
}

/// Every cut on the shared timeline, in global seconds, sorted and merged:
/// what playback skips.
pub fn skips(p: &Project) -> Vec<(f64, f64)> {
    let layout = p.layout();
    let mut v: Vec<(f64, f64)> = Vec::new();
    for t in &p.tracks {
        let Some(l) = layout.iter().find(|l| l.source_id == t.source_id) else { continue };
        for j in &t.joins {
            let a = j.start_s.max(t.start_s);
            let b = j.end_s.min(t.end_s);
            if b > a {
                v.push((l.start + a / l.ratio, l.start + b / l.ratio));
            }
        }
    }
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (a, b) in v {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Seconds a track loses to its cuts.
pub fn cut_seconds(t: &crate::project::Track) -> f64 {
    let mut joins = t.joins.clone();
    merge(&mut joins);
    joins.iter().map(|j| (j.end_s.min(t.end_s) - j.start_s.max(t.start_s)).max(0.0)).sum()
}

/// Is anything of this track left to play once its cuts are out?
pub fn leaves_something(p: &Project, t: &crate::project::Track) -> bool {
    let Some(s) = p.source(t.source_id) else { return false };
    let end = t.end_s.min(s.frames as f64 / s.rate.max(1) as f64);
    let mut joins = t.joins.clone();
    merge(&mut joins);
    p.track_range(t).map(|(_, n)| n > 0).unwrap_or(false) && !takes_all(&joins, t.start_s.max(0.0), end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Source, SourceKind};

    fn project() -> Project {
        let mut p = Project::default();
        p.sources.push(Source { id: 1, name: "A".into(), path: "a.wav".into(), kind: SourceKind::File, raw: true, rate: 48000, channels: 2, bits: 16, frames: 48000 * 100, fx: Default::default() });
        crate::ops::new_track(&mut p, 1, 0.0, 50.0);
        crate::ops::new_track(&mut p, 1, 50.0, 100.0);
        p
    }

    #[test]
    fn a_cut_across_a_boundary_lands_in_both_tracks_and_merges() {
        let mut p = project();
        assert_eq!(add(&mut p, 1, 48.0, 52.0, 20.0).unwrap(), 2);
        assert_eq!(p.tracks[0].joins.len(), 1);
        assert_eq!((p.tracks[0].joins[0].start_s, p.tracks[0].joins[0].end_s), (48.0, 50.0));
        assert_eq!((p.tracks[1].joins[0].start_s, p.tracks[1].joins[0].end_s), (50.0, 52.0));
        add(&mut p, 1, 51.0, 53.0, 20.0).unwrap();
        assert_eq!(p.tracks[1].joins.len(), 1);
        assert_eq!((p.tracks[1].joins[0].start_s, p.tracks[1].joins[0].end_s), (50.0, 53.0));
        assert_eq!(skips(&p), vec![(48.0, 53.0)]);
        let id = p.tracks[1].id;
        remove(&mut p, id, 0).unwrap();
        assert!(p.tracks[1].joins.is_empty());
        assert!(add(&mut p, 1, 120.0, 130.0, 20.0).is_err());
        assert!(add(&mut p, 1, 0.0, 50.0, 20.0).is_err());
    }

    #[test]
    fn a_new_boundary_splits_the_cuts() {
        let mut p = project();
        add(&mut p, 1, 10.0, 20.0, 20.0).unwrap();
        crate::ops::mark_boundary(&mut p, 1, 15.0).unwrap();
        let t: Vec<_> = p.ordered_tracks().into_iter().cloned().collect();
        assert_eq!((t[0].joins[0].start_s, t[0].joins[0].end_s), (10.0, 15.0));
        assert_eq!((t[1].joins[0].start_s, t[1].joins[0].end_s), (15.0, 20.0));
    }
}
