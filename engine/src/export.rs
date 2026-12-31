//! Export: tagged FLAC per track, raw captures as WAV, cover art, report.

use crate::audio::{self, SourceAudio};
use crate::dsp::loudness;
use crate::project::{expand_home, ExportKind, Project, SourceKind, Track};
use crate::{import_tags, render};
use crate::{Error, Result};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub type Sources = HashMap<u64, Arc<SourceAudio>>;

#[derive(Debug, Clone, serde::Serialize)]
pub struct ExportResult {
    pub album_dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub report: PathBuf,
    pub warnings: Vec<String>,
    /// One line per file that was read back and checked.
    pub verified: Vec<String>,
    /// The checksum file, written once every file checked out.
    pub checksums: PathBuf,
}

/// Characters that cannot appear in a file name.
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let mut t = t.trim().trim_matches('.').to_string();
    // Linux takes 255 bytes for a name. What is left covers an extension, a
    // disc number and the temporary name a track is written under.
    if t.len() > MAX_NAME_BYTES {
        let end = (0..=MAX_NAME_BYTES).rev().find(|i| t.is_char_boundary(*i)).unwrap_or(0);
        t.truncate(end);
        t = t.trim_end().to_string();
    }
    if t.is_empty() {
        "Untitled".into()
    } else {
        t
    }
}

const MAX_NAME_BYTES: usize = 210;

/// Where an export goes:
///
/// - Album: {root}/{artist}/{album artist} - {album}/ where the artist folder
///   is the album's artist, falling back to the album artist, then Unknown
///   Artist.
/// - Mixtape: {root}/Mixtapes/{title}/
/// - Recording: {root}/Recordings/{date} {title}/ (date from the year field,
///   left out when empty).
pub fn album_dir(p: &Project) -> PathBuf {
    // a cleared field means the default folder, not whatever folder the app
    // happened to start in
    let root = expand_home(if p.export.root.trim().is_empty() { crate::project::DEFAULT_ROOT } else { &p.export.root });
    let title = || if p.album.album.trim().is_empty() { p.name.trim().to_string() } else { p.album.album.trim().to_string() };
    match p.export.kind {
        ExportKind::Album => {
            let aa = if !p.album.album_artist.trim().is_empty() { &p.album.album_artist } else { &p.album.artist };
            let name = format!("{} - {}", if aa.trim().is_empty() { "Unknown Artist" } else { aa.trim() }, if p.album.album.trim().is_empty() { "Unknown Album" } else { p.album.album.trim() });
            let artist = [&p.album.artist, &p.album.album_artist].into_iter().map(|s| s.trim()).find(|s| !s.is_empty()).unwrap_or("Unknown Artist");
            root.join(safe_name(artist)).join(safe_name(&name))
        }
        ExportKind::Mixtape => root.join("Mixtapes").join(safe_name(&title())),
        ExportKind::Recording => {
            let date = p.album.year.trim();
            let name = if date.is_empty() { title() } else { format!("{date} {}", title()) };
            root.join("Recordings").join(safe_name(&name))
        }
    }
}

/// A track's artist: its own tag, else the album's.
fn track_artist(p: &Project, t: &Track) -> String {
    t.tags.artist.clone().filter(|a| !a.trim().is_empty()).unwrap_or_else(|| if p.album.artist.trim().is_empty() { "Unknown Artist".into() } else { p.album.artist.clone() })
}

/// A track's title, with Recording's automatic "Part N" when it has none.
pub fn track_title(p: &Project, t: &Track) -> String {
    if t.title.trim().is_empty() && p.export.kind == ExportKind::Recording {
        format!("Part {}", t.number.unwrap_or(1))
    } else {
        t.title.trim().to_string()
    }
}

/// File name for a track in this project's layout.
pub fn track_file_name_in(p: &Project, t: &Track) -> String {
    match p.export.kind {
        ExportKind::Album => track_file_name(t),
        ExportKind::Mixtape => {
            if let Some(f) = t.file_name.as_ref().filter(|f| !f.trim().is_empty()) {
                return safe_name(f);
            }
            safe_name(&format!("{:02}. {} - {}", t.number.unwrap_or(0), track_artist(p, t).trim(), t.title.trim()))
        }
        ExportKind::Recording => safe_name(&format!("{:02}. {}", t.number.unwrap_or(0), track_title(p, t))),
    }
}

pub fn track_file_name(t: &Track) -> String {
    if let Some(f) = t.file_name.as_ref().filter(|f| !f.trim().is_empty()) {
        return safe_name(f);
    }
    match t.number {
        Some(n) => safe_name(&format!("{:02}. {}", n, t.title.trim())),
        None => safe_name(t.title.trim()),
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32) / (1u64 << 24) as f32
    }
}

/// Float to integer with TPDF dither.
pub fn to_int_dithered(ch: &[Vec<f32>], bits: u16, seed: u64) -> Vec<i32> {
    let n = ch.first().map(|c| c.len()).unwrap_or(0);
    let scale = (1i64 << (bits - 1)) as f32;
    let (lo, hi) = (-scale, scale - 1.0);
    let mut rng = Lcg(seed | 1);
    let mut out = Vec::with_capacity(n * ch.len());
    for i in 0..n {
        for c in ch {
            let d = rng.next() - rng.next();
            out.push((c[i] * scale + d).round().clamp(lo, hi) as i32);
        }
    }
    out
}

fn ints_to_planar(v: &[i32], chs: usize, bits: u16) -> Vec<Vec<f32>> {
    let scale = 1.0 / (1i64 << (bits - 1)) as f32;
    let n = v.len() / chs;
    (0..chs).map(|c| (0..n).map(|i| v[i * chs + c] as f32 * scale).collect()).collect()
}

/// Encode to FLAC. See `flac_write` for why this is not flacenc's own
/// stream writer.
pub fn encode_flac(path: &Path, samples: &[i32], channels: usize, bits: u16, rate: u32) -> Result<()> {
    crate::flac_write::encode_flac(path, samples, channels, bits, rate)
}

pub struct TagSet {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: String,
    pub genre: String,
    pub track: Option<u32>,
    pub track_total: Option<u32>,
    pub disc: Option<u32>,
}

/// Set extra Vorbis comment fields (MEDIA, RUNOUT_*) on a FLAC, replacing any
/// already there.
pub fn write_fields(path: &Path, fields: &[(String, String)]) -> Result<()> {
    use lofty::config::{ParseOptions, WriteOptions};
    use lofty::file::AudioFile;
    use lofty::ogg::tag::VorbisComments;
    if fields.is_empty() {
        return Ok(());
    }
    let mut f = std::fs::File::open(path).map_err(|e| Error::Io(e.to_string()))?;
    let mut ff = lofty::flac::FlacFile::read_from(&mut f, ParseOptions::new()).map_err(|e| Error::Encode(format!("tags: {e}")))?;
    drop(f);
    if ff.vorbis_comments().is_none() {
        ff.set_vorbis_comments(VorbisComments::default());
    }
    let vc = ff.vorbis_comments_mut().ok_or_else(|| Error::Encode("tags: no vorbis comments".into()))?;
    for (k, v) in fields {
        vc.insert(k.clone(), v.clone());
    }
    ff.save_to_path(path, WriteOptions::default()).map_err(|e| Error::Encode(format!("tags: {e}")))
}

/// The MEDIA and RUNOUT_* fields for this project, only the ones that say
/// something: no NR line on vinyl, no deck line without a deck.
pub fn media_fields(p: &Project, t: &Track) -> Vec<(String, String)> {
    let mut v = Vec::new();
    let m = &p.medium.preset;
    if !m.media_tag.trim().is_empty() {
        v.push(("MEDIA".to_string(), m.media_tag.clone()));
    }
    if p.medium.id != "vinyl-lp" {
        v.push(("RUNOUT_MEDIUM".to_string(), m.name.clone()));
    }
    let chain = p.effective_chain(t);
    if let Some(s) = p.source(t.source_id) {
        let r = s.fx.speed.ratio();
        let wow = s.fx.wow_map(chain).is_some();
        if r != 1.0 || wow {
            let unit = match s.fx.speed.unit {
                crate::chain::SpeedUnit::Rpm => " rpm",
                crate::chain::SpeedUnit::Cms => " cm/s",
                crate::chain::SpeedUnit::Ips => " ips",
                crate::chain::SpeedUnit::None => "",
            };
            let mut txt = if s.fx.speed.unit == crate::chain::SpeedUnit::None { format!("x{r:.4}") } else { format!("{}{unit}, x{r:.4}", trim_num(s.fx.speed.correct)) };
            if wow {
                txt.push_str(&format!(", wow corrected from the {}", if chain.wow.reference == crate::chain::WowRef::Hum { "hum" } else { "tone" }));
            }
            v.push(("RUNOUT_SPEED".to_string(), txt));
        }
    }
    if chain.nr.enabled && !chain.digital {
        v.push(("RUNOUT_NR".to_string(), match chain.nr.kind {
            crate::dsp::nr::NrKind::Btype => format!("B-type decode, reference {:.1} dBFS", chain.nr.ref_dbfs),
            crate::dsp::nr::NrKind::Dbx2 => "dbx II decode".into(),
        }));
    }
    if let Some(d) = p.deck.as_deref() {
        let name = crate::media::find_deck(d).map(|d| d.name).unwrap_or_else(|| d.to_string());
        v.push(("RUNOUT_DECK".to_string(), name));
    }
    v
}

fn trim_num(v: f32) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn write_tags(path: &Path, tags: &TagSet, cover: Option<&[u8]>, keep_from: Option<&Path>) -> Result<()> {
    use lofty::config::WriteOptions;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::prelude::*;
    use lofty::tag::{ItemKey, Tag, TagType};

    let mut tag = Tag::new(TagType::VorbisComments);
    let mut old_pictures = Vec::new();
    if let Some(orig) = keep_from {
        if let Ok(f) = lofty::read_from_path(orig) {
            if let Some(t) = f.primary_tag().or_else(|| f.first_tag()) {
                for item in t.items() {
                    tag.insert(item.clone());
                }
                old_pictures = t.pictures().to_vec();
            }
        }
    }
    let mut set = |k: ItemKey, v: &str| {
        if !v.trim().is_empty() {
            tag.remove_key(k.clone());
            tag.insert_text(k, v.trim().to_string());
        }
    };
    set(ItemKey::TrackTitle, &tags.title);
    set(ItemKey::TrackArtist, &tags.artist);
    set(ItemKey::AlbumTitle, &tags.album);
    set(ItemKey::AlbumArtist, &tags.album_artist);
    set(ItemKey::RecordingDate, &tags.year);
    set(ItemKey::Genre, &tags.genre);
    if let Some(n) = tags.track {
        tag.set_track(n);
    }
    if let Some(n) = tags.track_total {
        tag.set_track_total(n);
    }
    if let Some(d) = tags.disc {
        tag.set_disk(d);
    }
    if let Some(c) = cover {
        tag.push_picture(Picture::unchecked(c.to_vec()).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build());
    } else {
        for p in old_pictures {
            tag.push_picture(p);
        }
    }
    tag.save_to_path(path, WriteOptions::default()).map_err(|e| Error::Encode(format!("tags: {e}")))
}

/// Read a cover image; returns JPEG bytes (converting PNG and others).
pub fn load_cover(path: &Path) -> Result<Vec<u8>> {
    let bytes = std::fs::read(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    if bytes.len() > 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        return Ok(bytes);
    }
    let img = image::load_from_memory(&bytes).map_err(|e| Error::Decode(format!("cover: {e}")))?;
    let mut out = Vec::new();
    let rgb = img.to_rgb8();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    enc.encode_image(&rgb).map_err(|e| Error::Encode(format!("cover: {e}")))?;
    Ok(out)
}

/// Make sure every track has a fresh analysis (needed for leveling gains).
pub fn ensure_analysis(p: &mut Project, sources: &Sources, progress: &(dyn Fn(f32, String) + Sync), cancel: &AtomicBool) -> Result<()> {
    let stale: Vec<u64> = p.ordered_tracks().iter().filter(|t| !p.analysis_fresh(t)).map(|t| t.id).collect();
    let n = stale.len().max(1);
    for (i, id) in stale.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let t = p.track(*id).cloned().ok_or(Error::Project("track vanished".into()))?;
        progress(i as f32 / n as f32, format!("Analyzing {}", if t.title.is_empty() { "track" } else { &t.title }));
        let src = sources.get(&t.source_id).ok_or(Error::Project("source not loaded".into()))?;
        if let Some(a) = render::analyze_track(p, &t, src) {
            if let Some(tt) = p.tracks.iter_mut().find(|x| x.id == *id) {
                tt.analysis = Some(a.analysis);
            }
        }
    }
    Ok(())
}

pub fn export(p: &mut Project, project_dir: &Path, sources: &Sources, progress: &(dyn Fn(f32, String) + Sync), cancel: &AtomicBool) -> Result<ExportResult> {
    if p.tracks.is_empty() {
        return Err(Error::Project("there are no tracks to export".into()));
    }
    if p.export.kind != ExportKind::Recording {
        if let Some(t) = p.tracks.iter().find(|t| t.title.trim().is_empty()) {
            return Err(Error::Project(format!("track {} has no title", t.number.map(|n| n.to_string()).unwrap_or_else(|| "?".into()))));
        }
    }
    for s in &p.sources {
        if !sources.contains_key(&s.id) && (s.raw || p.tracks.iter().any(|t| t.source_id == s.id)) {
            return Err(Error::Project(format!("the audio of {} is missing ({}), so it cannot be exported", s.name, p.resolve(project_dir, &s.path).display())));
        }
    }
    let dir = album_dir(p);
    let order: Vec<Track> = p.ordered_tracks().into_iter().cloned().collect();
    let names = crate::export_names::plan(p, project_dir, &dir, &order)?;
    progress(0.0, "Analyzing".into());
    ensure_analysis(p, sources, &|f, m| progress(f * 0.3, m), cancel)?;

    // again, now that the tracks carry their analysis
    let order: Vec<Track> = p.ordered_tracks().into_iter().cloned().collect();
    std::fs::create_dir_all(&dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
    let cover = match p.album.cover_path.as_ref().filter(|c| !c.is_empty()) {
        Some(c) => {
            let jpg = load_cover(Path::new(c))?;
            std::fs::write(dir.join("cover.jpg"), &jpg).map_err(|e| Error::Io(e.to_string()))?;
            Some(jpg)
        }
        None => None,
    };

    let mut files = Vec::new();
    let mut warnings = Vec::new();
    let mut verified: Vec<String> = Vec::new();
    let total = order.len();
    let mut info: Vec<crate::info_file::InfoTrack> = Vec::new();
    // file hashes taken once, for the info file and checksums.sha256
    let mut sums: HashMap<PathBuf, String> = HashMap::new();
    for (i, t) in order.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        progress(0.3 + 0.6 * i as f32 / total as f32, format!("Exporting {}", t.title));
        let src = sources.get(&t.source_id).ok_or(Error::Project("source not loaded".into()))?;
        let srcmeta = p.source(t.source_id).cloned().ok_or(Error::Project("source missing".into()))?;
        let chain = p.effective_chain(t).clone();
        let pass = p.is_passthrough(t);
        let name = &names.tracks[i];
        let path = dir.join(format!("{name}.flac"));
        let title = track_title(p, t);

        let (ints, bits, after, gr, out_rate, out_ch) = if pass {
            let bits = if src.bits <= 16 { 16 } else { 24 };
            let (start, len) = p.track_range(t).unwrap_or((0, src.frames));
            let ints = src.read_int_interleaved(start as usize, start as usize + len, bits);
            let after = loudness::measure(&ints_to_planar(&ints, src.channels, bits), src.rate).0;
            (ints, bits, after, 0.0, src.rate, src.channels)
        } else {
            // digital sources keep their depth and are rounded, never dithered,
            // so samples no stage touched come out exactly as they went in
            let bits = if chain.digital { if src.bits <= 16 { 16 } else { 24 } } else if p.export.bit_depth >= 24 { 24 } else { 16 };
            let dither = p.export.dither && !chain.digital;
            let mut fix = t.analysis.as_ref().map(|a| a.ceiling_fix_db).unwrap_or(0.0);
            let mut tries = 0;
            loop {
                let (audio, gr, rate) = render::render_final_at(p, t, src, fix).ok_or(Error::Project("render failed".into()))?;
                let chs = audio.len();
                let ints = if dither { to_int_dithered(&audio, bits, t.id.wrapping_mul(7919) + tries) } else { to_int_rounded(&audio, bits) };
                let after = loudness::measure(&ints_to_planar(&ints, chs, bits), rate).0;
                // Re-check: the integer file must not read over the ceiling.
                if chain.level.enabled && after.true_peak > chain.level.ceiling_dbtp && tries < 3 {
                    fix += after.true_peak - chain.level.ceiling_dbtp + 0.05;
                    tries += 1;
                    continue;
                }
                if chain.level.enabled && after.true_peak > chain.level.ceiling_dbtp {
                    warnings.push(format!("{}: true peak {:.2} dBTP still over the ceiling after 3 tries", title, after.true_peak));
                }
                if let Some(tt) = p.tracks.iter_mut().find(|x| x.id == t.id) {
                    if let Some(a) = tt.analysis.as_mut() {
                        a.ceiling_fix_db = fix;
                        a.after = Some(after);
                        a.limiter_gr_db = gr;
                    }
                }
                break (ints, bits, after, gr, rate, chs);
            }
        };
        let mixtape = p.export.kind == ExportKind::Mixtape;
        let album_artist = if mixtape { "Various Artists".to_string() } else if p.album.album_artist.trim().is_empty() { p.album.artist.clone() } else { p.album.album_artist.clone() };
        let tags = TagSet {
            title: title.clone(),
            artist: if mixtape { track_artist(p, t) } else if let Some(a) = import_tags::guest(p, &t.tags) { a } else if p.album.artist.trim().is_empty() { t.tags.artist.clone().unwrap_or_default() } else { p.album.artist.clone() },
            album: if mixtape {
                if p.album.album.trim().is_empty() { p.name.clone() } else { p.album.album.clone() }
            } else if p.album.album.trim().is_empty() {
                t.tags.album.clone().unwrap_or_default()
            } else {
                p.album.album.clone()
            },
            album_artist,
            year: if p.album.year.trim().is_empty() { t.tags.year.clone().unwrap_or_default() } else { p.album.year.clone() },
            genre: if p.album.genre.trim().is_empty() { t.tags.genre.clone().unwrap_or_default() } else { p.album.genre.clone() },
            track: t.number,
            track_total: {
                // part of an album still has the numbers of the whole
                let disc: Vec<u32> = order.iter().filter(|x| x.disc.unwrap_or(1) == t.disc.unwrap_or(1)).map(|x| x.number.unwrap_or(0)).collect();
                disc.iter().copied().max().max(Some(disc.len() as u32))
            },
            disc: t.disc,
        };
        let keep = if srcmeta.kind == SourceKind::Folder { Some(p.resolve(project_dir, &srcmeta.path)) } else { None };
        // Written under a temporary name, tagged, read back in full and
        // checked against the samples that went in; only then does it take
        // its real name. A failed check gets one more try from scratch.
        progress(0.3 + 0.6 * (i as f32 + 0.7) / total as f32, format!("Checking {}", t.title));
        let tmp = dir.join(format!(".{name}.partial.flac"));
        let mut tries = 0;
        let (check, plain_frames) = loop {
            let r = (|| -> Result<(crate::verify::FlacCheck, usize)> {
                let w = crate::flac_write::encode_flac_counted(&tmp, &ints, out_ch, bits, out_rate)?;
                write_tags(&tmp, &tags, cover.as_deref(), keep.as_deref())?;
                write_fields(&tmp, &media_fields(p, t))?;
                let c = crate::verify::check_flac(&tmp, Some(&crate::verify::Expect { rate: out_rate, channels: out_ch, bits, samples: Some(&ints) }))?;
                Ok((c, w.verbatim_frames))
            })();
            match r {
                Ok(c) => break c,
                Err(e) if tries == 0 && !matches!(e, Error::Cancelled) => {
                    warnings.push(format!("{}: first write failed its check ({e}); written again", title));
                    tries += 1;
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(e);
                }
            }
        };
        std::fs::rename(&tmp, &path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        verified.push(format!("{name}.flac: decoded in full, {} frames, every sample as written{}", check.frames, if check.md5_ok { ", MD5 matches" } else { "" }));
        let sha = crate::checksums::sha256_file(&path)?;
        sums.insert(path.clone(), sha.clone());
        files.push(path);

        // the track's block in the info file
        let an = p.track(t.id).and_then(|x| x.analysis.clone()).unwrap_or_default();
        let gain = p.gain_for(t);
        let mut l: Vec<String> = Vec::new();
        if pass {
            l.push("  Cleaned import: passed through untouched, tags only".into());
        } else {
            l.push(format!("  Chain: {}", describe_chain(&chain, &srcmeta.fx)));
            l.push(format!("  Clicks repaired: {}, crackle ticks: {}", an.clicks, an.crackles));
            for extra in tape_report_lines(&chain, &srcmeta.fx, &an) {
                l.push(extra);
            }
            let floor = !srcmeta.raw || srcmeta.fx.noise.as_ref().is_some_and(|n| reaches_the_noise(an.noise_after_db, src, &srcmeta.fx, &chain, n));
            l.push(format!(
                "  {}: {:.1} -> {:.1} dBFS ({:.1} dB lower)",
                if floor { "Noise floor" } else { "Quietest part" },
                an.noise_before_db,
                an.noise_after_db,
                an.noise_before_db - an.noise_after_db
            ));
            if let (false, Some(n)) = (floor, &srcmeta.fx.noise) {
                l.push(format!("  Surface noise: {:.1} dBFS above 300 Hz, before cleaning", n.level_above(300.0)));
            }
            l.push(format!("  Loudness: {:.1} LUFS -> {:.1} LUFS (gain {:+.1} dB), LRA {:.1} LU", an.before.integrated, after.integrated, gain.gain_db, after.lra));
            l.push(format!("  True peak: {:.2} dBTP -> {:.2} dBTP, limiter at most {:.1} dB", an.before.true_peak, after.true_peak, gr));
            if gain.short_db > 0.05 {
                l.push(format!("  NOTE: stopped {:.1} dB short of the {:.1} LUFS target; reaching it needs more than {:.1} dB of limiting", gain.short_db, chain.level.target_lufs, chain.level.max_gr_db));
                warnings.push(format!("{}: {:.1} dB short of target", title, gain.short_db));
            }
        }
        if !t.joins.is_empty() {
            l.push(format!("  Cuts: {} taken out, {:.2} s in all", t.joins.len(), crate::cuts::cut_seconds(t)));
        }
        if plain_frames > 0 {
            l.push(format!("  Stored: {plain_frames} frames uncompressed, since compressing them made them bigger"));
        }
        info.push(crate::info_file::InfoTrack { number: t.number, title: title.clone(), runtime_s: check.samples as f64 / out_rate.max(1) as f64, sha256: sums[&dir.join(format!("{name}.flac"))].clone(), lines: l });
    }

    // Raw captures
    progress(0.92, "Writing raw captures".into());
    for raw in names.raws {
        let Some(s) = p.source(raw.source_id) else { continue };
        let (from, dest) = (raw.from, raw.to);
        std::fs::create_dir_all(dir.join("Raw")).map_err(|e| Error::Io(e.to_string()))?;
        let is_wav = from.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("wav")).unwrap_or(false);
        let rel = format!("Raw/{}", dest.file_name().unwrap_or_default().to_string_lossy());
        if raw.in_place {
            // copying a file onto itself empties it
            verified.push(format!("{rel}: the raw itself, already in place and left alone"));
        } else if s.kind == SourceKind::Folder || is_wav {
            std::fs::copy(&from, &dest).map_err(|e| Error::Io(format!("{}: {e}", from.display())))?;
            crate::verify::check_copy(&from, &dest)?;
            verified.push(format!("{rel}: byte for byte the same as {}", from.file_name().unwrap_or_default().to_string_lossy()));
        } else if let Some(a) = sources.get(&s.id) {
            audio::write_source_wav(&dest, a)?;
            crate::verify::check_wav_of(&dest, a, if a.bits <= 16 { 16 } else { 24 })?;
            verified.push(format!("{rel}: read back, every sample as captured"));
        } else {
            continue;
        }
        files.push(dest);
    }

    // Info file: the header and tracklisting, then how the export was made
    let album_lufs = p.album_lufs();
    let mut notes: Vec<String> = Vec::new();
    // a complete capture holds records of any speed: say which it was
    let rpm = p.sources.iter().find_map(|s| s.fx.analysis.rotation.as_ref()).map(|r| format!(", {} rpm", crate::tune::rpm_name(r.nominal)));
    let medium = if p.medium.preset.side_naming == crate::media::SideNaming::Complete { format!("{}{}, complete capture", p.medium.preset.family.label(), rpm.unwrap_or_default()) } else { p.medium.preset.name.clone() };
    notes.push(format!(
        "Medium: {medium}{}{}",
        p.medium.condition.as_ref().and_then(|c| crate::presets::find(c)).map(|c| format!(", condition: {}", c.name)).unwrap_or_default(),
        p.deck.as_ref().map(|d| format!(", deck: {}", crate::media::find_deck(d).map(|x| x.name).unwrap_or_else(|| d.clone()))).unwrap_or_default()
    ));
    let lv = &p.chain.level;
    if lv.enabled {
        notes.push(format!(
            "Leveling: {} mode, target {:.1} LUFS, ceiling {:.1} dBTP, limiter cap {:.1} dB{}",
            if lv.mode == crate::chain::LevelMode::Album { "album" } else { "track" },
            lv.target_lufs,
            lv.ceiling_dbtp,
            lv.max_gr_db,
            album_lufs.map(|a| format!(", album loudness {:.1} LUFS (duration weighted)", a)).unwrap_or_default()
        ));
    } else {
        notes.push("Leveling: off, every track at its captured level".into());
    }
    if p.chain.digital {
        notes.push("Output: FLAC at the source rate and depth, rounded without dither (untouched samples are bit-identical)".into());
    } else if p.export.rate > 0 || p.export.channels > 0 || !p.export.dither {
        notes.push(format!(
            "Output: FLAC, {}-bit{}{}",
            p.export.bit_depth,
            if p.export.dither { " with TPDF dither" } else { "" },
            if p.export.rate > 0 { format!(", {} Hz", p.export.rate) } else { String::new() }
        ));
    } else {
        notes.push(format!("Output: FLAC, {}-bit{}", p.export.bit_depth, if p.export.bit_depth == 16 { " with TPDF dither" } else { "" }));
    }
    notes.push(if p.fades.enabled { "Track edges: each track fades in and out by its own fade times".into() } else { "Track edges: as captured, no fades".into() });
    notes.push(format!("Verification: every file was read back in full and checked; SHA-256 sums in {}", crate::checksums::SUMS_FILE));
    notes.push(format!("Exported: {} UTC with Runout {}", utc_now(), env!("CARGO_PKG_VERSION")));
    let rep = crate::info_file::render(p, &info, &notes, &warnings);
    let report = dir.join("Runout report.txt");
    std::fs::write(&report, rep).map_err(|e| Error::Io(e.to_string()))?;
    // the fully resolved medium, condition and deck, next to the report
    let resolved = serde_json::json!({
        "medium": p.medium,
        "condition": p.medium.condition.as_ref().and_then(|c| crate::presets::find(c)),
        "deck": p.deck.as_ref().and_then(|d| crate::media::find_deck(d)),
        "chain": p.chain,
        "split": p.split,
        "export": p.export,
    });
    std::fs::write(dir.join("preset.json"), serde_json::to_string_pretty(&resolved).unwrap_or_default()).map_err(|e| Error::Io(e.to_string()))?;
    // Checksums last, over everything this export wrote, once it all checked out.
    progress(0.97, "Writing checksums".into());
    let mut summed = files.clone();
    if dir.join("cover.jpg").exists() && cover.is_some() {
        summed.push(dir.join("cover.jpg"));
    }
    summed.push(report.clone());
    summed.push(dir.join("preset.json"));
    let checksums = crate::checksums::write_known(&dir, &summed, &sums)?;
    progress(1.0, "Done".into());
    Ok(ExportResult { album_dir: dir, files, report, warnings, verified, checksums })
}

/// Float to integer by plain rounding (digital sources: no dither).
pub fn to_int_rounded(ch: &[Vec<f32>], bits: u16) -> Vec<i32> {
    let n = ch.first().map(|c| c.len()).unwrap_or(0);
    let scale = (1i64 << (bits - 1)) as f64;
    let mut out = Vec::with_capacity(n * ch.len());
    for i in 0..n {
        for c in ch {
            out.push((c[i] as f64 * scale).round().clamp(-scale, scale - 1.0) as i32);
        }
    }
    out
}

fn summarize(v: &[f32]) -> (f32, f32, f32) {
    let mn = v.iter().cloned().fold(f32::MAX, f32::min);
    let mx = v.iter().cloned().fold(f32::MIN, f32::max);
    let mean = v.iter().sum::<f32>() / v.len().max(1) as f32;
    (mn, mx, mean)
}

/// Report lines for the tape and digital stages, only when they did something.
pub fn tape_report_lines(c: &crate::chain::Chain, fx: &crate::chain::SourceFx, an: &crate::project::TrackAnalysis) -> Vec<String> {
    let mut l = Vec::new();
    if let (true, Some(t)) = (fx.wow_map(c).is_some(), fx.analysis.wow_track()) {
        let m = t.mean() as f32;
        let speeds: Vec<f32> = t.freq.iter().map(|f| f / m).collect();
        let (a, b, mean) = summarize(&speeds);
        l.push(format!("  Speed curve: x{a:.4} to x{b:.4}, mean x{mean:.4}{}", fx.analysis.wow_weighted_pct.map(|w| format!(", weighted wow and flutter before {w:.3}%")).unwrap_or_default()));
    }
    if c.azimuth.enabled {
        match fx.analysis.azimuth() {
            Some(curve) => {
                let (a, b, mean) = summarize(&curve.us);
                l.push(format!("  Azimuth: {a:.1} to {b:.1} us, mean {mean:.1} us ({})", if c.azimuth.mode == crate::chain::AzimuthMode::Static || (c.azimuth.mode == crate::chain::AzimuthMode::Auto && curve.is_static()) { "static" } else { "tracked" }));
            }
            None => l.push(format!("  Azimuth: {:.1} us static", c.azimuth.static_us)),
        }
    }
    if c.dropout.enabled {
        l.push(format!("  Dropouts repaired: {}{}", an.dropouts, if an.dropouts_flagged > 0 { format!(", {} flagged for manual repair", an.dropouts_flagged) } else { String::new() }));
    }
    if c.digital && c.error_repair.enabled {
        l.push(format!("  Digital errors repaired: {}{}", an.errors, if an.errors_flagged > 0 { format!(", {} flagged for manual repair", an.errors_flagged) } else { String::new() }));
    }
    if c.nr.enabled && !c.digital {
        l.push(match c.nr.kind {
            crate::dsp::nr::NrKind::Btype => format!("  NR: B-type decode, reference {:.1} dBFS{}", c.nr.ref_dbfs, if c.nr.ref_measured { " (from the tape's level tone)" } else { "" }),
            crate::dsp::nr::NrKind::Dbx2 => "  NR: dbx II decode".into(),
        });
    }
    l
}

/// Is the quietest part of a cleaned track noise? Well above what the bare
/// groove itself plays at, cleaned the same way, it is still music or
/// audience, and calling it a noise floor would be wrong.
pub fn reaches_the_noise(quietest_db: f32, src: &crate::audio::SourceAudio, fx: &crate::chain::SourceFx, chain: &crate::chain::Chain, noise: &crate::dsp::denoise::NoiseProfile) -> bool {
    let at = |s: f64| fx.to_processed(chain, s * src.rate as f64).max(0.0) as usize;
    let (from, to) = (at(noise.from_s), at(noise.to_s));
    if to <= from {
        return false;
    }
    let x = crate::render::render_range(src, fx, chain, from as i64, to - from, false, false, false).out;
    let n: usize = x.iter().map(|c| c.len()).sum();
    let power = x.iter().flatten().map(|v| (*v as f64).powi(2)).sum::<f64>() / n.max(1) as f64;
    quietest_db <= 10.0 * power.max(1e-20).log10() as f32 + 6.0
}

pub fn describe_chain(c: &crate::chain::Chain, fx: &crate::chain::SourceFx) -> String {
    let mut v = Vec::new();
    if c.digital {
        if c.error_repair.enabled {
            v.push("error repair".to_string());
        }
        if c.deemphasis.enabled {
            v.push("de-emphasis 50/15 us".to_string());
        }
        if !fx.repairs.is_empty() {
            v.push(format!("{} manual repairs on this side", fx.repairs.len()));
        }
        return if v.is_empty() { "nothing: bit-identical".into() } else { v.join(", ") };
    }
    let r = fx.speed.ratio();
    if r != 1.0 {
        v.push(format!("speed x{r:.4}"));
    }
    if fx.wow_map(c).is_some() {
        v.push("wow corrected".into());
    }
    if c.azimuth.enabled {
        v.push("azimuth".into());
    }
    if c.channel_mode.enabled && c.channel_mode.mode != crate::chain::ChannelModeKind::Stereo {
        v.push(
            match c.channel_mode.mode {
                crate::chain::ChannelModeKind::MonoSum => "mono sum",
                crate::chain::ChannelModeKind::BothWalls => "mono, both groove walls",
                crate::chain::ChannelModeKind::MonoLeft => "mono, left channel",
                crate::chain::ChannelModeKind::MonoRight => "mono, right channel",
                _ => "mono, best channel",
            }
            .to_string(),
        );
    }
    if c.playback_eq.enabled && c.playback_eq.from.curve != c.playback_eq.to.curve {
        v.push(format!("playback EQ {} to {}", c.playback_eq.from.id, c.playback_eq.to.id));
    }
    if c.nr.enabled {
        v.push(match c.nr.kind {
            crate::dsp::nr::NrKind::Btype => format!("B-type decode at {:.1} dBFS", c.nr.ref_dbfs),
            crate::dsp::nr::NrKind::Dbx2 => "dbx II decode".into(),
        });
    }
    if c.rumble.enabled {
        v.push(format!("rumble {} Hz {} dB/oct{}", c.rumble.freq_hz, c.rumble.slope_db_oct, if c.rumble.linear_phase { " linear phase" } else { "" }));
        if c.rumble.mono_below_hz > 0.0 {
            v.push(format!("mono below {:.0} Hz", c.rumble.mono_below_hz));
        }
    }
    if c.hum.enabled {
        v.push(format!("hum {} Hz x{} {} Hz wide", c.hum.mains_hz, c.hum.harmonics, c.hum.width_hz));
    }
    if c.declick.enabled {
        let spare = if c.declick.isolation_db > 0.0 { format!(" standing out {:.0} dB{}", c.declick.isolation_db, if c.declick.treble { ", past 17 kHz" } else { "" }) } else { String::new() };
        v.push(format!("declick {:.1} dB/{:.1} ms{spare}", c.declick.threshold_db, c.declick.max_len_ms));
    }
    if c.decrackle.enabled {
        v.push(format!("decrackle {:.1} dB", c.decrackle.threshold_db));
    }
    if !fx.repairs.is_empty() {
        v.push(format!("{} manual repairs on this side", fx.repairs.len()));
    }
    if c.declip.enabled {
        v.push(format!("declip at {:.2} dBFS", c.declip.level_db));
    }
    if c.dropout.enabled {
        v.push(format!("dropout repair at {:.0} dB", c.dropout.depth_db));
    }
    if c.denoise.enabled {
        v.push(format!("denoise {:.1} dB, smoothing {:.0}%{}", c.denoise.reduction_db, c.denoise.smoothing_pct, if fx.noise.is_none() { " (no profile, skipped)" } else { "" }));
    }
    if c.band_limit.enabled {
        v.push(format!("band limit {:.0} Hz to {:.0} Hz", c.band_limit.low_hz, c.band_limit.high_hz));
    }
    if c.channel.enabled {
        v.push(format!("balance {:+.1} dB{}, azimuth {:.0} us", c.channel.balance_db, if c.channel.swap { ", swapped" } else { "" }, c.channel.azimuth_us));
    }
    if c.eq.enabled {
        v.push(format!("EQ low {:+.1} dB high {:+.1} dB, {} bands", c.eq.low_shelf_db, c.eq.high_shelf_db, c.eq.bands.len()));
    }
    if v.is_empty() {
        "DC removal only".into()
    } else {
        v.join(", ")
    }
}

/// "YYYY-MM-DD HH:MM" in UTC without a date library.
pub fn utc_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    // civil from days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", rem / 3600, (rem % 3600) / 60)
}
