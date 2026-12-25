//! What the tags in an imported file are used for. Only what is still empty
//! gets filled in: anything typed stays.

use crate::ops;
use crate::project::{self, FileTags, ImportItem, Project};
use std::path::Path;

/// Longer than this and a file with a title but no track number is a side.
const LONGEST_SONG_S: f64 = 12.0 * 60.0;

/// One file for an import list. `disc` is for when its tags do not say.
pub fn item(path: &Path, disc: u32) -> ImportItem {
    let tags = project::read_tags(path);
    ImportItem {
        path: path.to_string_lossy().to_string(),
        name: path.file_stem().unwrap_or_default().to_string_lossy().to_string(),
        disc: tags.disc.unwrap_or(disc.max(1)),
        track: tags.track,
        tags,
        raw: true,
    }
}

/// Are these songs, already split and tagged, or sides to be split? Goes by
/// what most of them look like: (tags, length in seconds).
pub fn are_songs<'a>(files: impl IntoIterator<Item = (&'a FileTags, f64)>) -> bool {
    let (mut songs, mut n) = (0, 0);
    for (t, seconds) in files {
        n += 1;
        songs += (t.track.is_some() || (t.title.is_some() && seconds < LONGEST_SONG_S)) as usize;
    }
    songs > 0 && songs * 2 >= n
}

/// Title, number and the rest for a track that is this file. Run it after the
/// tracks are numbered, or the number is lost again.
pub fn to_track(p: &mut Project, track_id: u64, tags: &FileTags) {
    if let Some(t) = p.tracks.iter_mut().find(|t| t.id == track_id) {
        if let (true, Some(title)) = (t.title.is_empty(), &tags.title) {
            t.title = title.clone();
        }
        t.number = tags.track.or(t.number);
        t.disc = tags.disc.or(t.disc);
        t.tags = tags.clone();
    }
    ops::fill_album_from_tags(p);
}

/// Artist, album and so on from a file that holds a whole release. Its title is
/// the release's name when it has no album tag.
pub fn to_release(p: &mut Project, tags: &FileTags) {
    let a = &mut p.album;
    let fill = |to: &mut String, from: &Option<String>| {
        if let (true, Some(v)) = (to.trim().is_empty(), from) {
            *to = v.clone();
        }
    };
    fill(&mut a.artist, &tags.artist);
    fill(&mut a.album, &tags.album.clone().or(tags.title.clone()));
    fill(&mut a.album_artist, &tags.album_artist);
    fill(&mut a.year, &tags.year);
    fill(&mut a.genre, &tags.genre);
}

/// The artist of a track that is not by the one most of the album is by: a
/// guest, or a compilation.
pub fn guest(p: &Project, tags: &FileTags) -> Option<String> {
    let own = tags.artist.as_ref()?;
    let usual = ops::most_common(p.tracks.iter().filter_map(|t| t.tags.artist.clone()).collect());
    (*own != usual && *own != p.album.artist).then(|| own.clone())
}
