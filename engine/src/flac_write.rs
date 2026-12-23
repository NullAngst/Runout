//! FLAC encoding, written straight to disk one batch of frames at a time.
//!
//! flacenc picks the fixed predictor order by an entropy estimate that
//! assumes the Rice parameter can grow as large as it likes. FLAC caps it at
//! 14, so on loud 24-bit material (crowd noise, cymbals, clipped peaks) the
//! estimate says "small" while the real frame comes out many times larger
//! than plain PCM. A 1 second 24-bit full-scale square wave came out 235 MB,
//! with a maximum frame size too big for the STREAMINFO field to hold, and a
//! minute of loud 24-bit noise ran the machine out of memory. Some players
//! choke on such files and some don't.
//!
//! Even then, the stereo and LPC choices can still land on a frame many
//! times bigger than PCM. So every frame's size is checked before it is
//! written (and written into a sink that stops at the size of plain PCM), and
//! a frame over that limit is encoded again with simpler settings, and
//! verbatim if even those overshoot. The STREAMINFO block is filled in at
//! the end from what was really written.

use crate::{Error, Result};
use flacenc::component::{BitRepr, Stream, StreamInfo};
use flacenc::config::{Encoder, OrderSel};
use flacenc::error::Verify;
use flacenc::source::{Context, FrameBuf, MemSource, Source};
use rayon::prelude::*;
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

/// Samples per channel in every frame but the last.
pub const BLOCK_SIZE: usize = 4096;
/// Frames encoded in parallel before they are written out.
const BATCH: usize = 64;
/// "fLaC", the STREAMINFO header and its 34 bytes.
const HEAD_BYTES: usize = 4 + 4 + 34;
/// The 20-bit sample rate starts here, after the block and frame sizes.
const RATE_AT: usize = 4 + 4 + 10;
/// flacenc refuses to work above this rate.
const FLACENC_MAX_RATE: u32 = 96_000;
/// Highest rate FLAC itself has room for.
const FLAC_MAX_RATE: u32 = (1 << 20) - 1;
/// A rate no FLAC frame header has a code for. flacenc then leaves the rate
/// out of the frame headers, which tells a decoder to take it from STREAMINFO.
const STAND_IN_RATE: u32 = 95_999;

fn enc_err<E: std::fmt::Debug>(e: E) -> Error {
    Error::Encode(format!("{e:?}"))
}

/// The encoder settings Runout uses.
pub fn config() -> Result<flacenc::error::Verified<Encoder>> {
    let mut cfg = Encoder::default();
    cfg.block_size = BLOCK_SIZE;
    // frames are already encoded in parallel here
    cfg.multithread = false;
    cfg.subframe_coding.fixed.order_sel = OrderSel::BitCount;
    cfg.into_verified().map_err(enc_err)
}

/// The first fallback: each channel on its own, fixed predictors only, the
/// order by exact bit count. Small and predictable.
fn simple_config() -> Result<flacenc::error::Verified<Encoder>> {
    let mut cfg = Encoder::default();
    cfg.block_size = BLOCK_SIZE;
    cfg.multithread = false;
    cfg.stereo_coding.use_leftside = false;
    cfg.stereo_coding.use_rightside = false;
    cfg.stereo_coding.use_midside = false;
    cfg.subframe_coding.use_lpc = false;
    cfg.subframe_coding.fixed.order_sel = OrderSel::BitCount;
    cfg.into_verified().map_err(enc_err)
}

/// Settings that never predict: every frame is plain PCM. The last resort
/// for a frame the other settings made bigger than PCM.
fn verbatim_config() -> Result<flacenc::error::Verified<Encoder>> {
    let mut cfg = Encoder::default();
    cfg.block_size = BLOCK_SIZE;
    cfg.multithread = false;
    cfg.stereo_coding.use_leftside = false;
    cfg.stereo_coding.use_rightside = false;
    cfg.stereo_coding.use_midside = false;
    cfg.subframe_coding.use_fixed = false;
    cfg.subframe_coding.use_lpc = false;
    cfg.into_verified().map_err(enc_err)
}

/// The largest a frame of `block` samples can sensibly be: plain PCM for
/// every channel plus the frame header, subframe headers, padding and CRC.
pub fn frame_bound(block: usize, channels: usize, bits: u16) -> usize {
    // a side channel carries one bit more
    let per_ch = block * (bits as usize + 1);
    (channels * per_ch).div_ceil(8) + 16 + channels * 2 + 2
}

/// What `encode_flac` wrote.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub frames: usize,
    pub total_samples: u64,
    pub min_frame: usize,
    pub max_frame: usize,
    /// Frames that had to be written as plain PCM.
    pub verbatim_frames: usize,
    pub md5: [u8; 16],
}

/// Encode interleaved integer samples to a FLAC file.
pub fn encode_flac(path: &Path, samples: &[i32], channels: usize, bits: u16, rate: u32) -> Result<()> {
    encode_flac_counted(path, samples, channels, bits, rate).map(|_| ())
}

pub fn encode_flac_counted(path: &Path, samples: &[i32], channels: usize, bits: u16, rate: u32) -> Result<Written> {
    if channels == 0 || samples.len() % channels != 0 {
        return Err(Error::Encode(format!("{} samples do not divide into {channels} channels", samples.len())));
    }
    let cfg = config()?;
    let simple = simple_config()?;
    let plain = verbatim_config()?;
    if rate == 0 || rate > FLAC_MAX_RATE {
        return Err(Error::Encode(format!("FLAC cannot hold a sample rate of {rate} Hz")));
    }
    // 176.4 and 192 kHz go through under a stand-in rate, and the real one is
    // put into STREAMINFO at the end
    let enc_rate = if rate > FLACENC_MAX_RATE { STAND_IN_RATE } else { rate };
    let mut src = MemSource::from_samples(samples, channels, bits as usize, enc_rate as usize);
    let info = StreamInfo::new(enc_rate as usize, channels, bits as usize).map_err(enc_err)?;
    let mut ctx = Context::new(bits as usize, channels);
    let file = std::fs::File::create(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
    out.write_all(&[0u8; HEAD_BYTES]).map_err(|e| Error::Io(e.to_string()))?;

    let bound = frame_bound(BLOCK_SIZE, channels, bits);
    let mut w = Written { min_frame: usize::MAX, ..Default::default() };
    loop {
        // fill a batch of frame buffers in order (this also feeds the MD5)
        let mut batch: Vec<(usize, FrameBuf)> = Vec::with_capacity(BATCH);
        for _ in 0..BATCH {
            let mut fb = FrameBuf::with_size(channels, BLOCK_SIZE).map_err(enc_err)?;
            let n = src.read_samples(BLOCK_SIZE, &mut (&mut fb, &mut ctx)).map_err(enc_err)?;
            if n == 0 {
                break;
            }
            let number = ctx.current_frame_number().ok_or_else(|| Error::Encode("frame counter".into()))?;
            batch.push((number, fb));
        }
        if batch.is_empty() {
            break;
        }
        let encoded: Vec<Result<(Vec<u8>, bool)>> = batch
            .par_iter()
            .map(|(number, fb)| {
                if let Some(bytes) = frame_bytes(&cfg, fb, *number, &info, bound)? {
                    return Ok((bytes, false));
                }
                if let Some(bytes) = frame_bytes(&simple, fb, *number, &info, bound)? {
                    return Ok((bytes, false));
                }
                let bytes = frame_bytes(&plain, fb, *number, &info, bound)?.ok_or_else(|| Error::Encode(format!("frame {number} is over {bound} bytes even as plain PCM")))?;
                Ok((bytes, true))
            })
            .collect();
        for r in encoded {
            let (bytes, verbatim) = r?;
            if bytes.len() > bound {
                return Err(Error::Encode(format!("a frame came out {} bytes, over the {bound} byte limit, even as plain PCM", bytes.len())));
            }
            w.frames += 1;
            w.min_frame = w.min_frame.min(bytes.len());
            w.max_frame = w.max_frame.max(bytes.len());
            if verbatim {
                w.verbatim_frames += 1;
            }
            out.write_all(&bytes).map_err(|e| Error::Io(e.to_string()))?;
        }
    }
    if w.frames == 0 {
        w.min_frame = 0;
    }
    w.total_samples = ctx.total_samples() as u64;
    w.md5 = ctx.md5_digest();

    // the real STREAMINFO, over the placeholder
    let mut si = info.clone();
    si.set_block_sizes(BLOCK_SIZE, BLOCK_SIZE).map_err(enc_err)?;
    if w.frames > 0 {
        si.set_frame_sizes(w.min_frame, w.max_frame).map_err(enc_err)?;
    }
    si.set_total_samples(ctx.total_samples());
    si.set_md5_digest(&w.md5);
    let head = Stream::with_stream_info(si);
    let mut sink = flacenc::bitsink::ByteSink::new();
    head.write(&mut sink).map_err(enc_err)?;
    let mut head = sink.as_slice().to_vec();
    if head.len() != HEAD_BYTES {
        return Err(Error::Encode(format!("STREAMINFO came out {} bytes, expected {HEAD_BYTES}", head.len())));
    }
    if enc_rate != rate {
        head[RATE_AT] = (rate >> 12) as u8;
        head[RATE_AT + 1] = (rate >> 4) as u8;
        head[RATE_AT + 2] = (head[RATE_AT + 2] & 0x0f) | ((rate & 0x0f) << 4) as u8;
    }
    out.flush().map_err(|e| Error::Io(e.to_string()))?;
    let mut file = out.into_inner().map_err(|e| Error::Io(e.to_string()))?;
    file.seek(SeekFrom::Start(0)).map_err(|e| Error::Io(e.to_string()))?;
    file.write_all(&head).map_err(|e| Error::Io(e.to_string()))?;
    file.sync_all().map_err(|e| Error::Io(e.to_string()))?;
    Ok(w)
}

/// Encode one frame. Returns None when its bitstream runs past `cap` bytes:
/// the writer stops there instead of building a runaway frame in memory.
fn frame_bytes(cfg: &flacenc::error::Verified<Encoder>, fb: &FrameBuf, number: usize, info: &StreamInfo, cap: usize) -> Result<Option<Vec<u8>>> {
    let frame = flacenc::encode_fixed_size_frame(cfg, fb, number, info).map_err(enc_err)?;
    // flacenc's frame writer reserves the whole frame up front, so a runaway
    // frame has to be caught by its bit count before it is written
    if frame.count_bits().div_ceil(8) > cap {
        return Ok(None);
    }
    let mut sink = CappedSink { inner: flacenc::bitsink::ByteSink::with_capacity(cap.min(1 << 20) * 8), cap_bits: cap * 8 };
    match frame.write(&mut sink) {
        Ok(()) => Ok(Some(sink.inner.into_inner())),
        Err(_) if sink.inner.len() > sink.cap_bits || sink.over() => Ok(None),
        Err(e) => Err(enc_err(e)),
    }
}

/// A byte sink that refuses to grow past a size.
struct CappedSink {
    inner: flacenc::bitsink::ByteSink,
    cap_bits: usize,
}

#[derive(Debug)]
struct OverCap;
impl std::fmt::Display for OverCap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "frame over its size limit")
    }
}
impl std::error::Error for OverCap {}

impl CappedSink {
    fn over(&self) -> bool {
        self.inner.len() >= self.cap_bits
    }
    fn room(&self, n: usize) -> std::result::Result<(), OverCap> {
        if self.inner.len() + n > self.cap_bits {
            Err(OverCap)
        } else {
            Ok(())
        }
    }
}

impl flacenc::bitsink::BitSink for CappedSink {
    type Error = OverCap;
    fn align_to_byte(&mut self) -> std::result::Result<usize, OverCap> {
        self.room(8)?;
        Ok(self.inner.align_to_byte().unwrap_or(0))
    }
    fn write_bytes_aligned(&mut self, bytes: &[u8]) -> std::result::Result<usize, OverCap> {
        self.room(bytes.len() * 8)?;
        Ok(self.inner.write_bytes_aligned(bytes).unwrap_or(0))
    }
    fn write_lsbs<T: flacenc::bitsink::Bits>(&mut self, val: T, n: usize) -> std::result::Result<(), OverCap> {
        self.room(n)?;
        let _ = self.inner.write_lsbs(val, n);
        Ok(())
    }
    fn write_msbs<T: flacenc::bitsink::Bits>(&mut self, val: T, n: usize) -> std::result::Result<(), OverCap> {
        self.room(n)?;
        let _ = self.inner.write_msbs(val, n);
        Ok(())
    }
    fn write<T: flacenc::bitsink::Bits>(&mut self, val: T) -> std::result::Result<(), OverCap> {
        self.room(std::mem::size_of::<T>() * 8)?;
        let _ = self.inner.write(val);
        Ok(())
    }
    fn write_zeros(&mut self, n: usize) -> std::result::Result<(), OverCap> {
        self.room(n)?;
        let _ = self.inner.write_zeros(n);
        Ok(())
    }
}
