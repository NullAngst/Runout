//! Export verification: read every exported file back and prove it is whole.
//!
//! A FLAC is decoded start to finish by claxon, a decoder separate from the
//! encoder that wrote it, which checks the CRC of every frame header and every
//! frame. On top of that:
//!
//! - STREAMINFO has to make sense: rate, channels and depth as written, the
//!   minimum block and frame sizes no bigger than the maximums, no frame
//!   bigger than plain PCM, and a sample count.
//! - Every block but the last is the full block size, and the blocks add up
//!   to the sample count STREAMINFO declares.
//! - The MD5 of the decoded audio matches the one in STREAMINFO.
//! - Right after an export, every decoded sample is compared with the samples
//!   that were meant to go in.
//!
//! A truncated file, a damaged frame, trailing junk, an oversized frame or a
//! wrong length all fail. Raw WAVs are compared byte for byte with the
//! capture they were copied from, or sample for sample with the audio they
//! were written from.

use crate::flac_write::frame_bound;
use crate::{Error, Result};
use md5::{Digest, Md5};
use serde::Serialize;
use std::path::Path;

/// What a FLAC check found.
#[derive(Clone, Debug, Serialize, Default)]
pub struct FlacCheck {
    pub rate: u32,
    pub channels: u32,
    pub bits: u32,
    pub samples: u64,
    pub frames: u64,
    pub max_frame_bytes: u32,
    /// STREAMINFO held an MD5 and it matched.
    pub md5_ok: bool,
}

/// The format the file must have, and optionally the exact samples.
pub struct Expect<'a> {
    pub rate: u32,
    pub channels: usize,
    pub bits: u16,
    /// Interleaved samples that were encoded.
    pub samples: Option<&'a [i32]>,
}

fn bad(path: &Path, why: impl std::fmt::Display) -> Error {
    Error::Verify(format!("{}: {why}", path.display()))
}

/// Decode a FLAC completely and check it. With `expect`, the format and
/// (when given) every sample must match too.
pub fn check_flac(path: &Path, expect: Option<&Expect>) -> Result<FlacCheck> {
    let file_len = std::fs::metadata(path).map_err(|e| bad(path, e))?.len();
    let mut r = claxon::FlacReader::open(path).map_err(|e| bad(path, format!("cannot read the stream: {e}")))?;
    let si = r.streaminfo();
    let mut c = FlacCheck { rate: si.sample_rate, channels: si.channels, bits: si.bits_per_sample, ..Default::default() };
    if si.channels == 0 || si.sample_rate == 0 || si.bits_per_sample < 4 {
        return Err(bad(path, "STREAMINFO is empty or invalid"));
    }
    if si.min_block_size > si.max_block_size {
        return Err(bad(path, format!("STREAMINFO minimum block size {} is over the maximum {}", si.min_block_size, si.max_block_size)));
    }
    let bound = frame_bound(si.max_block_size as usize, si.channels as usize, si.bits_per_sample as u16) as u32;
    if let (Some(lo), Some(hi)) = (si.min_frame_size, si.max_frame_size) {
        if lo > hi {
            return Err(bad(path, format!("STREAMINFO minimum frame size {lo} is over the maximum {hi}: the frame size field overflowed")));
        }
    }
    if let Some(hi) = si.max_frame_size {
        c.max_frame_bytes = hi;
        if hi > bound {
            return Err(bad(path, format!("frames up to {hi} bytes, bigger than plain PCM ({bound} bytes): some players stutter or stop on this")));
        }
    }
    let declared = si.samples.ok_or_else(|| bad(path, "STREAMINFO does not say how long the stream is"))?;
    if let Some(e) = expect {
        if si.sample_rate != e.rate || si.channels as usize != e.channels || si.bits_per_sample != e.bits as u32 {
            return Err(bad(path, format!("written as {} Hz, {} ch, {}-bit; expected {} Hz, {} ch, {}-bit", si.sample_rate, si.channels, si.bits_per_sample, e.rate, e.channels, e.bits)));
        }
        if let Some(s) = e.samples {
            if (s.len() / e.channels.max(1)) as u64 != declared {
                return Err(bad(path, format!("STREAMINFO says {declared} samples, {} were written", s.len() / e.channels.max(1))));
            }
        }
    }
    // A file this short cannot hold the declared audio.
    let min_bytes = declared / si.max_block_size.max(1) as u64 * 10;
    if file_len < min_bytes {
        return Err(bad(path, format!("{file_len} bytes is too short for {declared} samples: the file is cut off")));
    }

    let bps = (si.bits_per_sample as usize).div_ceil(8);
    let chs = si.channels;
    let mut md5 = Md5::new();
    let mut total: u64 = 0;
    let mut short_seen = false;
    let mut buf = Vec::new();
    let mut frames = r.blocks();
    let mut le = Vec::with_capacity(si.max_block_size as usize * chs as usize * bps);
    loop {
        let block = match frames.read_next_or_eof(buf) {
            Ok(Some(b)) => b,
            Ok(None) => break,
            Err(e) => return Err(bad(path, format!("frame {} at sample {total}: {e}", c.frames))),
        };
        let n = block.duration();
        if block.channels() != chs {
            return Err(bad(path, format!("frame {} has {} channels, the stream {chs}", c.frames, block.channels())));
        }
        // claxon works a frame's start out as frame number times that
        // frame's own length, which is wrong for the short last frame
        if n == si.max_block_size as u32 && block.time() != total {
            return Err(bad(path, format!("frame {} starts at sample {}, expected {total}: a frame is missing or repeated", c.frames, block.time())));
        }
        if n > si.max_block_size as u32 || n == 0 {
            return Err(bad(path, format!("frame {} holds {n} samples, over the maximum block size {}", c.frames, si.max_block_size)));
        }
        if short_seen {
            return Err(bad(path, format!("frame {} follows a short frame: a fixed-size stream may only end short", c.frames)));
        }
        if n < si.max_block_size as u32 && si.min_block_size == si.max_block_size {
            short_seen = true;
        }
        if let Some(want) = expect.and_then(|e| e.samples) {
            let ch = chs as usize;
            let base = total as usize * ch;
            for i in 0..n as usize {
                for k in 0..ch {
                    let got = block.sample(k as u32, i as u32);
                    let w = want.get(base + i * ch + k).copied();
                    if w != Some(got) {
                        return Err(bad(path, format!("sample {} channel {k} reads back as {got}, {} was written", total + i as u64, w.map(|v| v.to_string()).unwrap_or_else(|| "nothing".into()))));
                    }
                }
            }
        }
        le.clear();
        for i in 0..n {
            for k in 0..chs {
                let v = block.sample(k, i);
                le.extend_from_slice(&v.to_le_bytes()[..bps]);
            }
        }
        md5.update(&le);
        total += n as u64;
        c.frames += 1;
        buf = block.into_buffer();
    }
    if total != declared {
        return Err(bad(path, format!("decoded {total} samples, STREAMINFO says {declared}: the file is cut off or padded")));
    }
    c.samples = total;
    let got: [u8; 16] = md5.finalize().into();
    if si.md5sum != [0u8; 16] {
        if got != si.md5sum {
            return Err(bad(path, "the decoded audio does not match the MD5 in STREAMINFO"));
        }
        c.md5_ok = true;
    }
    Ok(c)
}

/// Check a written WAV reads back as exactly the source it was written from,
/// sample for sample at `bits`.
pub fn check_wav_of(path: &Path, src: &crate::audio::SourceAudio, bits: u16) -> Result<()> {
    let a = crate::audio::decode_file(path).map_err(|e| bad(path, format!("cannot read it back: {e}")))?;
    if a.rate != src.rate || a.channels != src.channels {
        return Err(bad(path, format!("reads back as {} Hz {} ch, expected {} Hz {} ch", a.rate, a.channels, src.rate, src.channels)));
    }
    if a.frames != src.frames {
        return Err(bad(path, format!("reads back {} samples, {} were written: the file is cut off", a.frames, src.frames)));
    }
    let step = 1 << 16;
    let mut f = 0;
    while f < src.frames {
        let e = (f + step).min(src.frames);
        if a.read_int_interleaved(f, e, bits) != src.read_int_interleaved(f, e, bits) {
            return Err(bad(path, format!("the samples from {f} on differ from what was written")));
        }
        f = e;
    }
    Ok(())
}

/// Byte-for-byte check of a copy.
pub fn check_copy(from: &Path, to: &Path) -> Result<()> {
    let a = crate::checksums::sha256_file(from)?;
    let b = crate::checksums::sha256_file(to)?;
    if a != b {
        return Err(bad(to, format!("the copy differs from {}", from.display())));
    }
    Ok(())
}

/// One line of a folder check.
#[derive(Clone, Debug, Serialize)]
pub struct FileVerdict {
    pub path: String,
    pub ok: bool,
    pub note: String,
}

/// Check every FLAC under `target` (or one file), and every checksum file
/// found on the way. Used for exports made before verification existed, and
/// for checking a folder again later.
pub fn check_folder(target: &Path) -> Result<Vec<FileVerdict>> {
    let mut out = Vec::new();
    let mut flacs = Vec::new();
    let mut sum_dirs = Vec::new();
    if target.is_file() {
        flacs.push(target.to_path_buf());
    } else {
        collect(target, &mut flacs, &mut sum_dirs)?;
        flacs.sort();
        sum_dirs.sort();
    }
    for f in &flacs {
        let v = match check_flac(f, None) {
            Ok(c) => FileVerdict {
                path: f.to_string_lossy().to_string(),
                ok: true,
                note: format!(
                    "{} frames, {} Hz, {}-bit, {} samples, {}",
                    c.frames,
                    c.rate,
                    c.bits,
                    c.samples,
                    if c.md5_ok { "MD5 matches" } else { "no MD5 stored" }
                ),
            },
            Err(e) => FileVerdict { path: f.to_string_lossy().to_string(), ok: false, note: e.to_string() },
        };
        out.push(v);
    }
    for d in sum_dirs {
        for (rel, ok, note) in crate::checksums::check(&d)? {
            out.push(FileVerdict { path: d.join(&rel).to_string_lossy().to_string(), ok, note });
        }
    }
    Ok(out)
}

/// Every FLAC under `dir`, and every folder holding a checksum file.
fn collect(dir: &Path, out: &mut Vec<std::path::PathBuf>, sums: &mut Vec<std::path::PathBuf>) -> Result<()> {
    if dir.join(crate::checksums::SUMS_FILE).is_file() {
        sums.push(dir.to_path_buf());
    }
    for e in std::fs::read_dir(dir).map_err(|e| bad(dir, e))? {
        let p = e.map_err(|e| bad(dir, e))?.path();
        let hidden = p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(false);
        if p.is_dir() {
            collect(&p, out, sums)?;
        } else if !hidden && p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("flac")).unwrap_or(false) {
            out.push(p);
        }
    }
    Ok(())
}
