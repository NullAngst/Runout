//! Tags in imported files: what they are used for, and what they leave alone.

use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag, TagType};
use runout_engine::audio;
use runout_engine::project::{self, FileTags, Project, SourceKind};
use runout_engine::{batch, export, import_tags, ops};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("runout_tags_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn wav(path: &Path, seconds: f64) {
    let spec = hound::WavSpec { channels: 2, sample_rate: 22050, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..(seconds * 22050.0) as usize {
        let v = (8000.0 * (i as f64 * 0.05).sin()) as i16;
        w.write_sample(v).unwrap();
        w.write_sample(v / 2).unwrap();
    }
    w.finalize().unwrap();
}

fn tag(path: &Path, kind: TagType, items: &[(ItemKey, &str)]) {
    let mut t = Tag::new(kind);
    for (k, v) in items {
        assert!(t.insert_text(*k, v.to_string()), "{k:?} has no place in {kind:?}");
    }
    t.save_to_path(path, WriteOptions::default()).unwrap();
}

/// Three songs, named so that their file names sort the wrong way round.
fn songs(d: &Path) -> Vec<PathBuf> {
    [("c", "1", "First", "The Band"), ("b", "2", "Second", "The Band"), ("a", "3", "Third", "The Band & A Guest")]
        .iter()
        .map(|(file, n, title, artist)| {
            let f = d.join(format!("{file}.wav"));
            wav(&f, 2.0);
            tag(&f, TagType::Id3v2, &[(ItemKey::TrackTitle, title), (ItemKey::TrackArtist, artist), (ItemKey::AlbumTitle, "The Album"), (ItemKey::AlbumArtist, "The Band"), (ItemKey::TrackNumber, n), (ItemKey::RecordingDate, "1999-06-29"), (ItemKey::Genre, "Rock")]);
            f
        })
        .collect()
}

fn import(p: &mut Project, files: &[PathBuf]) {
    let mut items: Vec<_> = files.iter().map(|f| import_tags::item(f, 0)).collect();
    project::sort_import(&mut items);
    ops::import_items(p, &items, &mut |f| audio::decode_file(Path::new(f)).map(Arc::new)).unwrap();
}

#[test]
fn tagged_files_bring_their_names() {
    let d = folder("songs");
    let mut files = songs(&d);
    files.reverse();
    let mut p = Project::default();
    import(&mut p, &files);
    let got: Vec<(u32, &str)> = p.ordered_tracks().iter().map(|t| (t.number.unwrap(), t.title.as_str())).collect();
    assert_eq!(got, [(1, "First"), (2, "Second"), (3, "Third")]);
    assert_eq!((p.album.artist.as_str(), p.album.album.as_str(), p.album.year.as_str(), p.album.genre.as_str()), ("The Band", "The Album", "1999", "Rock"));

    // what was typed before stays
    let mut p = Project::default();
    p.album.album = "My Name For It".into();
    import(&mut p, &files);
    assert_eq!((p.album.artist.as_str(), p.album.album.as_str()), ("The Band", "My Name For It"));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_song_is_told_from_a_side() {
    let title = |t: &str| FileTags { title: Some(t.into()), ..Default::default() };
    let numbered = FileTags { track: Some(4), ..Default::default() };
    let none = FileTags::default();
    assert!(import_tags::are_songs([(&title("A song"), 200.0)]));
    assert!(import_tags::are_songs([(&numbered, 1500.0)]), "a number makes it a track, however long");
    assert!(!import_tags::are_songs([(&title("Side A"), 1300.0), (&title("Side B"), 1250.0)]));
    assert!(!import_tags::are_songs([(&none, 200.0), (&none, 180.0)]));
    assert!(import_tags::are_songs([(&numbered, 200.0), (&none, 180.0)]), "one that lost its tags does not spoil it");
    assert!(!import_tags::are_songs([(&numbered, 200.0), (&none, 180.0), (&none, 190.0)]));
    assert!(!import_tags::are_songs([]));
}

#[test]
fn a_whole_release_in_one_file_names_the_album() {
    let mut p = Project::default();
    let tags = FileTags { title: Some("The Album".into()), artist: Some("The Band".into()), ..Default::default() };
    import_tags::to_release(&mut p, &tags);
    assert_eq!((p.album.artist.as_str(), p.album.album.as_str()), ("The Band", "The Album"));
    let tags = FileTags { title: Some("x".into()), album: Some("Another".into()), artist: Some("Someone".into()), year: Some("2001".into()), ..Default::default() };
    import_tags::to_release(&mut p, &tags);
    assert_eq!((p.album.artist.as_str(), p.album.album.as_str(), p.album.year.as_str()), ("The Band", "The Album", "2001"), "only what is empty gets filled in");
}

#[test]
fn both_kinds_of_tags_in_a_wav_are_read() {
    let d = folder("wav");
    let f = d.join("x.wav");
    wav(&f, 1.0);
    tag(&f, TagType::RiffInfo, &[(ItemKey::TrackArtist, "The Band"), (ItemKey::AlbumTitle, "The Album")]);
    tag(&f, TagType::Id3v2, &[(ItemKey::TrackTitle, "Song")]);
    let t = project::read_tags(&f);
    assert_eq!((t.title.as_deref(), t.artist.as_deref(), t.album.as_deref()), (Some("Song"), Some("The Band"), Some("The Album")));
    let _ = std::fs::remove_dir_all(d);
}

/// Files straight from the command line, all the way to the exported tags.
#[test]
fn exported_songs_keep_number_title_and_guest() {
    let d = folder("export");
    let files = songs(&d);
    let mut o = batch::JobOptions::default();
    o.batch.export_root = Some(d.join("out").to_string_lossy().into());
    let (mut p, sources) = batch::job_project(&[files[1].clone(), files[2].clone()], &o, None, &|_| {}).unwrap();
    assert!(p.sources.iter().all(|s| s.kind == SourceKind::File));
    let r = export::export(&mut p, Path::new("/"), &sources, &|_, _| {}, &AtomicBool::new(false)).unwrap();
    assert!(r.album_dir.ends_with("The Band - The Album"), "{}", r.album_dir.display());
    let mut out: Vec<PathBuf> = std::fs::read_dir(&r.album_dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "flac")).collect();
    out.sort();
    let tags: Vec<FileTags> = out.iter().map(|f| project::read_tags(f)).collect();
    let got: Vec<_> = tags.iter().map(|t| (t.track.unwrap(), t.title.as_deref().unwrap(), t.artist.as_deref().unwrap(), t.album_artist.as_deref().unwrap())).collect();
    assert_eq!(got, [(2, "Second", "The Band", "The Band"), (3, "Third", "The Band & A Guest", "The Band")]);

    // two songs, but they are number 2 and 3
    let total = lofty::read_from_path(&out[0]).unwrap().primary_tag().unwrap().track_total();
    assert_eq!(total, Some(3));

    // an artist typed for the album goes on every track but the guest's
    p.album.artist = "The Band (UK)".into();
    let t = p.tracks.iter().map(|t| import_tags::guest(&p, &t.tags)).collect::<Vec<_>>();
    assert_eq!(t.iter().filter(|g| g.is_some()).count(), 1);
    let _ = std::fs::remove_dir_all(d);
}
