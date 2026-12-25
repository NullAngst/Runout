//! Batch mode: load a folder, apply a preset, export. No listening required.

use crate::audio;
use crate::chain::LevelMode;
use crate::export::{self, ExportResult, Sources};
use crate::ops;
use crate::presets::{self, Preset};
use crate::project::{self, Project, SourceKind};
use crate::{album_match, auto, import_tags, media, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct BatchOptions {
    /// Files are already cleaned: no restoration, no leveling.
    pub cleaned: bool,
    pub export_root: Option<String>,
    pub bit_depth: Option<u16>,
    pub target_lufs: Option<f32>,
    pub ceiling_dbtp: Option<f32>,
    pub album_mode: bool,
    /// Level to the target. Off by default: files keep their captured level.
    pub level: bool,
    /// Older name for leveling off; still wins when set.
    pub no_level: bool,
    /// Fade every track in and out at its edges. Off by default.
    pub fades: bool,
    /// Vinyl: measure each album and set the stages from what is there,
    /// instead of a preset. See `tune`.
    pub match_record: bool,
}

/// The name that asks for it where a condition preset goes.
pub const MATCH: &str = "auto";

fn match_record(p: &mut Project, sources: &Sources, log: &(dyn Fn(String) + Sync)) -> Result<()> {
    if p.medium.preset.family != media::Family::Vinyl {
        return Err(crate::Error::Project(format!("the {MATCH} preset is for vinyl, and this is set to {}", p.medium.preset.name)));
    }
    let raw: Vec<u64> = p.sources.iter().filter(|s| s.raw).map(|s| s.id).collect();
    let files: Vec<Arc<audio::SourceAudio>> = raw.iter().map(|sid| sources[sid].clone()).collect();
    if files.is_empty() {
        return Ok(());
    }
    let found = album_match::measure(&files, &mut |i| {
        if files.len() > 1 {
            log(format!("Measuring {} of {}", i + 1, files.len()));
        }
    });
    for n in album_match::apply(p, &raw.into_iter().zip(found).collect::<Vec<_>>()) {
        log(n);
    }
    Ok(())
}

/// Build a project from a folder the way the app's folder import does.
pub fn folder_project(dir: &Path, opts: &BatchOptions, preset: Option<&Preset>, log: &(dyn Fn(String) + Sync)) -> Result<(Project, Sources)> {
    folder_project_in(Project::default(), dir, opts, preset, log)
}

/// `folder_project` starting from a project already set up (a medium, say).
pub fn folder_project_in(mut p: Project, dir: &Path, opts: &BatchOptions, preset: Option<&Preset>, log: &(dyn Fn(String) + Sync)) -> Result<(Project, Sources)> {
    let mut sources: Sources = Default::default();
    let mut items = project::plan_folder_import(dir)?;
    if items.is_empty() {
        return Err(crate::Error::Project(format!("{}: no audio files", dir.display())));
    }
    for it in items.iter_mut() {
        it.raw = !opts.cleaned;
    }
    let added = ops::import_items(&mut p, &items, &mut |path| {
        log(format!("Reading {}", Path::new(path).file_name().unwrap_or_default().to_string_lossy()));
        audio::decode_file(Path::new(path)).map(Arc::new)
    })?;
    if !opts.cleaned {
        if let Some((sid, a)) = added.first() {
            ops::auto_new_source(&mut p, *sid, a);
        }
        if let Some(pr) = preset {
            p.chain = presets::apply(&p.chain, pr);
        }
    }
    for (sid, a) in added {
        sources.insert(sid, a);
    }
    if opts.match_record {
        match_record(&mut p, &sources, log)?;
    }
    apply_options(&mut p, opts);
    Ok((p, sources))
}

pub fn apply_options(p: &mut Project, opts: &BatchOptions) {
    if let Some(v) = opts.target_lufs {
        p.chain.level.target_lufs = v;
    }
    if let Some(v) = opts.ceiling_dbtp {
        p.chain.level.ceiling_dbtp = v.min(0.0);
    }
    if opts.album_mode {
        p.chain.level.mode = LevelMode::Album;
    }
    // asked for by name, so it also goes on for a medium or a preset that
    // comes with leveling off
    p.chain.level.enabled = opts.level && !opts.no_level;
    p.fades.enabled = opts.fades;
    if let Some(b) = opts.bit_depth {
        p.export.bit_depth = if b >= 24 { 24 } else { 16 };
    }
    if let Some(r) = &opts.export_root {
        p.export.root = r.clone();
    }
    let lvl = p.chain.level.clone();
    for t in p.tracks.iter_mut() {
        if let (Some(c), false) = (t.chain.as_mut(), t.cleaned) {
            c.level = lvl.clone();
        }
    }
}

/// Where each album of one run over several went. Untagged folders would all
/// land in one "Unknown Album", and two rips of the same record carry the same
/// tags, each written over the last.
#[derive(Default)]
pub struct Claimed(HashMap<PathBuf, PathBuf>);

impl Claimed {
    /// Take this project's album folder for `from`, or say who has it already.
    /// An album with no name takes the name of its folder.
    pub fn claim(&mut self, p: &mut Project, from: &Path) -> Result<()> {
        if p.album.album.trim().is_empty() {
            let full = std::fs::canonicalize(from).unwrap_or_else(|_| from.to_path_buf());
            p.album.album = full.file_name().unwrap_or_default().to_string_lossy().to_string();
        }
        let dir = export::album_dir(p);
        if let Some(other) = self.0.get(&dir) {
            return Err(crate::Error::Project(format!("{} already went to {} in this run, under the same artist and album name. Export this one by itself with another album name.", other.display(), dir.display())));
        }
        self.0.insert(dir, from.to_path_buf());
        Ok(())
    }
}

/// Folder in, finished album out.
pub fn process_folder(dir: &Path, opts: &BatchOptions, preset: Option<&Preset>, progress: &(dyn Fn(f32, String) + Sync), cancel: &AtomicBool) -> Result<ExportResult> {
    let (mut p, sources) = folder_project(dir, opts, preset, &|m| progress(0.0, m))?;
    export::export(&mut p, Path::new("/"), &sources, progress, cancel)
}

/// Subfolders of `root` that hold audio (directly or in disc subfolders).
pub fn album_folders(root: &Path) -> Vec<std::path::PathBuf> {
    let has_audio = |d: &Path| std::fs::read_dir(d).map(|rd| rd.filter_map(|e| e.ok()).any(|e| project::is_audio(&e.path()) && !project::is_hidden(&e.path()))).unwrap_or(false);
    let mut subs: Vec<std::path::PathBuf> = std::fs::read_dir(root)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|d| d.is_dir() && !project::is_hidden(d)).collect())
        .unwrap_or_default();
    subs.sort_by(|a, b| project::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    subs.into_iter()
        .filter(|s| {
            has_audio(s) || std::fs::read_dir(s).map(|rd| rd.filter_map(|e| e.ok()).any(|e| e.path().is_dir() && has_audio(&e.path()))).unwrap_or(false)
        })
        .collect()
}

/// Everything `runout process` takes for one job.
#[derive(Clone, Debug, Default)]
pub struct JobOptions {
    pub batch: BatchOptions,
    /// Medium preset id; None keeps Vinyl LP.
    pub medium: Option<String>,
    pub deck: Option<String>,
    /// Split each file on the medium's strategy. Off by default: every file
    /// stays one track.
    pub split: bool,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub year: Option<String>,
    pub genre: Option<String>,
    pub cover: Option<String>,
    /// For the info file: "6LP", a Discogs link.
    pub format: Option<String>,
    /// For the info file: deck -> cart -> interface -> Runout.
    pub lineage: Option<String>,
}

/// Build the project for one headless job: a folder (one album) or a run of
/// files (one side each). Files stay one track each unless `split` asks for
/// the medium's split strategy.
pub fn job_project(job: &[PathBuf], o: &JobOptions, preset: Option<&Preset>, log: &(dyn Fn(String) + Sync)) -> Result<(Project, Sources)> {
    let mut p = Project::default();
    let mut sources: Sources = Default::default();
    if let Some(id) = &o.medium {
        let m = media::find(id).ok_or_else(|| crate::Error::Project(format!("no medium called {id}; see runout media")))?;
        let deck = match &o.deck {
            Some(d) => Some(media::find_deck(d).ok_or_else(|| crate::Error::Project(format!("no deck profile called {d}")))?),
            None => None,
        };
        media::apply_to_project(&mut p, &m, None, deck.as_ref());
    } else if let Some(d) = &o.deck {
        let deck = media::find_deck(d).ok_or_else(|| crate::Error::Project(format!("no deck profile called {d}")))?;
        let m = p.medium.preset.clone();
        media::apply_to_project(&mut p, &m, None, Some(&deck));
    }
    if job.len() == 1 && job[0].is_dir() {
        let (fp, fs) = folder_project_in(p, &job[0], &o.batch, preset, log)?;
        p = fp;
        sources = fs;
    } else {
        if let Some(pr) = preset {
            p.chain = presets::apply(&p.chain, pr);
        }
        let mut tracks = Vec::new();
        for (n, f) in job.iter().enumerate() {
            log(format!("reading {}", f.display()));
            let tags = project::read_tags(f);
            let a = Arc::new(audio::decode_file(f)?);
            let name = p.medium.preset.side_naming.name(n);
            let sid = ops::add_source(&mut p, &f.to_string_lossy(), SourceKind::File, true, &name, &a);
            ops::auto_new_source(&mut p, sid, &a);
            if !o.split {
                tracks.push((ops::new_track(&mut p, sid, 0.0, a.duration()), tags));
                ops::renumber(&mut p);
            } else {
                // one of several sides: its title is not the release's
                let title = tags.title.clone().filter(|_| job.len() == 1);
                import_tags::to_release(&mut p, &project::FileTags { title, ..tags });
                if p.split.mode == project::SplitMode::Absolute {
                    p.split.threshold_db = auto::auto_split_threshold(&a);
                }
                ops::split_source(&mut p, sid, &a);
            }
            sources.insert(sid, a);
        }
        for (id, tags) in &tracks {
            import_tags::to_track(&mut p, *id, tags);
        }
        if let Some(pr) = preset {
            p.chain = presets::apply(&p.chain, pr);
        }
        if o.batch.match_record {
            match_record(&mut p, &sources, log)?;
        }
        // tape and digital measurements (wow, azimuth, best channel, errors)
        let mut ids: Vec<u64> = sources.keys().copied().collect();
        ids.sort();
        for sid in ids {
            let a = sources[&sid].clone();
            for n in auto::analyze_media(&mut p, sid, &a) {
                log(n);
            }
        }
        let stem = job[0].file_stem().unwrap_or_default().to_string_lossy().to_string();
        if p.album.album.is_empty() {
            p.album.album = stem;
        }
        for t in p.tracks.iter_mut() {
            if t.title.is_empty() {
                t.title = format!("Track {}", t.number.unwrap_or(0));
            }
        }
    }
    apply_options(&mut p, &o.batch);
    let set = |dst: &mut String, v: &Option<String>| {
        if let Some(v) = v {
            *dst = v.clone();
        }
    };
    set(&mut p.album.artist, &o.artist);
    set(&mut p.album.album, &o.album);
    set(&mut p.album.album_artist, &o.album_artist);
    set(&mut p.album.year, &o.year);
    set(&mut p.album.genre, &o.genre);
    set(&mut p.album.format, &o.format);
    set(&mut p.album.lineage, &o.lineage);
    if let Some(c) = &o.cover {
        let cp = project::expand_home(c);
        p.album.cover_path = Some(std::fs::canonicalize(&cp).unwrap_or(cp).to_string_lossy().to_string());
    }
    Ok((p, sources))
}
