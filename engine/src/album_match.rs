//! Match to this record, for a record that comes in several files: a folder of
//! songs, or one file per side.
//!
//! One song is not the record. Its bass may lean to one side, it may open on a
//! synth that looks like crackle, and it seldom has any bare groove in it. So
//! every file is measured, and what most of them say goes for all.

use crate::audio::SourceAudio;
use crate::channel_balance::Bass;
use crate::media::SideNaming;
use crate::mono_record::Walls;
use crate::project::Project;
use crate::rotation::Rotation;
use crate::tune::{self, Found};
use std::sync::Arc;

/// A file's own groove noise counts unless it is this much louder than the
/// quietest groove of the record: then it was something else.
const SAME_GROOVE_DB: f32 = 6.0;

/// Measure every file. `progress` is told which one is next.
pub fn measure(files: &[Arc<SourceAudio>], progress: &mut dyn FnMut(usize)) -> Vec<Found> {
    files
        .iter()
        .enumerate()
        .map(|(i, a)| {
            progress(i);
            tune::measure(a)
        })
        .collect()
}

fn middle(mut v: Vec<f32>) -> Option<f32> {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).or(v.last()).map(|hi| if v.len() % 2 == 0 { (hi + v[v.len() / 2 - 1]) / 2.0 } else { *hi })
}

/// What the files say together.
pub fn together(found: &[&Found]) -> Found {
    let mut bass: Vec<&Bass> = found.iter().filter_map(|f| f.bass.as_ref()).collect();
    if bass.len() * 2 < found.len() {
        // the few that have their bass in the middle do not speak for the rest
        bass.clear();
    }
    let bass = middle(bass.iter().map(|b| b.left_db).collect()).zip(middle(bass.iter().map(|b| b.side_db).collect())).map(|(left_db, side_db)| Bass { left_db, side_db });
    let mut turns: Vec<&Rotation> = found.iter().filter_map(|f| f.rotation.as_ref()).collect();
    turns.sort_by(|a, b| a.rpm.total_cmp(&b.rpm));
    let hum: Vec<f32> = found.iter().filter_map(|f| f.hum_hz).collect();
    Found {
        rotation: turns.get(turns.len() / 2).map(|r| Rotation { joins_s: Vec::new(), ..(*r).clone() }),
        bass,
        noise: found.iter().filter_map(|f| f.noise.as_ref()).min_by(|a, b| a.level_above(300.0).total_cmp(&b.level_above(300.0))).cloned(),
        // mains hum does not come and go between songs
        hum_hz: if hum.len() * 2 > found.len() { hum.first().copied() } else { None },
        // the highest: lower down, the others may have peaks that are whole
        clip_db: found.iter().filter_map(|f| f.clip_db).max_by(f32::total_cmp),
        edges: middle(found.iter().map(|f| f.edges).collect()).unwrap_or(0.0),
        clicks: found.iter().fold((0, 0), |n, f| (n.0 + f.clicks.0, n.1 + f.clicks.1)),
        no_bass: found.iter().all(|f| f.no_bass),
        loudness: middle(found.iter().filter_map(|f| f.loudness).collect()),
        // one stereo song and the record stays stereo
        walls: found.iter().map(|f| f.walls.clone()).collect::<Option<Vec<_>>>().and_then(|w| Some(Walls { left_db: middle(w.iter().map(|w| w.left_db).collect())?, lag: Default::default() })),
    }
}

/// Set the stages every track uses from all of these sources.
pub fn apply(p: &mut Project, found: &[(u64, Found)]) -> Vec<String> {
    if let [(sid, f)] = found {
        return tune::match_project(p, *sid, f);
    }
    let all = together(&found.iter().map(|f| &f.1).collect::<Vec<_>>());
    let mut notes = vec![format!("Measured all {} files. What most of them say goes for the whole record.", found.len())];
    let complete = p.medium.preset.side_naming == SideNaming::Complete;
    if let (false, Some(r), Some((sid, _))) = (complete, &all.rotation, found.first()) {
        let set_to = p.source(*sid).map(|s| s.fx.speed.captured).unwrap_or(r.nominal);
        notes.extend(tune::rotation_notes(r, set_to));
    }
    let mut chain = p.chain.clone();
    let mut noise = None;
    notes.extend(tune::set_walls(&mut chain, &p.medium.preset, all.walls.as_ref()));
    notes.extend(tune::apply(&mut chain, &mut noise, &all));
    let floor = noise.as_ref().map(|n| n.level_above(300.0));
    for (sid, f) in found {
        let Some(s) = p.source_mut(*sid) else { continue };
        if let (true, Some(r)) = (complete, &f.rotation) {
            s.fx.speed.captured = r.nominal;
            s.fx.speed.correct = r.nominal;
        }
        s.fx.analysis.rotation = f.rotation.clone();
        if let (Some(_), Some(w)) = (&all.walls, &f.walls) {
            s.fx.analysis.set_azimuth(*sid, Some(w.lag.clone()));
        }
        let own = f.noise.as_ref().filter(|n| floor.is_some_and(|l| n.level_above(300.0) < l + SAME_GROOVE_DB));
        s.fx.noise = own.or(noise.as_ref()).cloned();
    }
    p.chain = chain;
    notes
}
