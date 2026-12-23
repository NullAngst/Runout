//! Works out where every file of an export goes before any of it is written:
//! no two files share a name, no track is empty, and nothing lands on a file
//! the project is reading from.

use crate::project::{Project, SourceKind, Track};
use crate::{Error, Result};
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// What to do for one source's raw copy.
pub struct RawFile {
    pub source_id: u64,
    pub from: PathBuf,
    pub to: PathBuf,
    /// The source already is the file in this export's Raw folder (an old
    /// export opened again), so there is nothing to copy.
    pub in_place: bool,
}

pub struct Names {
    /// One name per track, in play order, without the extension.
    pub tracks: Vec<String>,
    pub raws: Vec<RawFile>,
}

/// Which file a path is, whatever name or link it goes by. None when there is
/// no such file.
fn file_id(p: &Path) -> Option<(u64, u64)> {
    std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
}

/// `name`, or the first variation of it nothing else has taken: the disc goes
/// on first, since two discs numbered from 1 are the usual reason. Letter case
/// is ignored, as it is on exFAT and network shares.
fn unique(taken: &mut HashSet<String>, name: &str, disc: Option<u32>) -> String {
    let with_disc = disc.map(|d| format!("{name} (Disc {d})"));
    let numbered = (2..).map(|n| format!("{name} ({n})"));
    for n in std::iter::once(name.to_string()).chain(with_disc).chain(numbered) {
        if taken.insert(n.to_lowercase()) {
            return n;
        }
    }
    unreachable!("the numbers do not run out")
}

fn number(t: &Track) -> String {
    t.number.map(|n| n.to_string()).unwrap_or_else(|| "?".into())
}

/// Plan an export of `order` into `dir`.
pub fn plan(p: &Project, project_dir: &Path, dir: &Path, order: &[Track]) -> Result<Names> {
    if let Some(t) = order.iter().find(|t| !crate::cuts::leaves_something(p, t)) {
        return Err(Error::Project(format!(
            "track {} ({}) is empty: it lies past the end of its side, or its cuts take out all of it. Delete it or move its edges.",
            number(t),
            crate::export::track_title(p, t)
        )));
    }
    let sources: Vec<(u64, PathBuf, Option<(u64, u64)>)> = p
        .sources
        .iter()
        .map(|s| {
            let path = p.resolve(project_dir, &s.path);
            let id = file_id(&path);
            (s.id, path, id)
        })
        .collect();
    let source_at = |to: &Path| file_id(to).and_then(|id| sources.iter().find(|s| s.2 == Some(id)));
    let clash = |to: &Path| Error::Project(format!("this export would write over {}, which the project reads from. Pick another export folder, or another artist or album name.", to.display()));

    let mut taken = HashSet::new();
    let mut tracks = Vec::new();
    for t in order {
        let name = unique(&mut taken, &crate::export::track_file_name_in(p, t), t.disc);
        let to = dir.join(format!("{name}.flac"));
        if let Some((sid, _, _)) = source_at(&to) {
            // Retagging a finished file where it is changes none of its audio.
            // Anything else would replace the only copy with a processed one.
            let frames = p.source(*sid).map(|s| s.frames);
            let whole = p.track_range(t).map(|(a, n)| a == 0 && Some(n) == frames).unwrap_or(false);
            if *sid != t.source_id || !p.is_passthrough(t) || !whole {
                return Err(clash(&to));
            }
        }
        tracks.push(name);
    }

    let raw_dir = dir.join("Raw");
    let mut taken = HashSet::new();
    let mut raws = Vec::new();
    for s in p.sources.iter().filter(|s| s.raw) {
        let from = p.resolve(project_dir, &s.path);
        let disc = p.tracks.iter().find(|t| t.source_id == s.id).and_then(|t| t.disc);
        let (stem, ext) = match s.kind {
            SourceKind::Folder => (
                from.file_stem().unwrap_or_default().to_string_lossy().to_string(),
                from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default(),
            ),
            _ => (crate::export::safe_name(&s.name), ".wav".to_string()),
        };
        // the whole file name has to be free: Side A.wav and Side A.flac are
        // different files
        let mut full: HashSet<String> = taken.iter().filter_map(|n: &String| n.strip_suffix(&ext.to_lowercase()).map(String::from)).collect();
        let name = unique(&mut full, &stem, disc);
        taken.insert(format!("{name}{ext}").to_lowercase());
        let to = raw_dir.join(format!("{name}{ext}"));
        let in_place = match source_at(&to) {
            Some((sid, _, _)) if *sid == s.id => true,
            Some(_) => return Err(clash(&to)),
            None => false,
        };
        raws.push(RawFile { source_id: s.id, from, to, in_place });
    }
    Ok(Names { tracks, raws })
}
