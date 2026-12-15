//! Export integrity: the FLAC writer, the read-back check, the checksum file,
//! cuts, and the as-captured defaults.

use runout_engine::audio::SourceAudio;
use runout_engine::export;
use runout_engine::flac_write::{encode_flac_counted, frame_bound, BLOCK_SIZE};
use runout_engine::project::{Project, SourceKind};
use runout_engine::verify::{check_flac, Expect};
use runout_engine::{cuts, ops};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("runout-checks-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// Loud material that used to blow flacenc's frames up: full-scale square
/// waves and full-scale noise at 24 bits.
fn nasty(kind: u8, secs: f64) -> Vec<i32> {
    let (max, min) = ((1i32 << 23) - 1, -(1i32 << 23));
    let n = (48000.0 * secs) as usize;
    let mut r = Rng(0x2545F4914F6CDD1D);
    let mut v = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (a, b) = match kind {
            0 => {
                let x = if (i / 50) % 2 == 0 { max } else { min };
                (x, x)
            }
            1 => {
                let span = (max as i64 - min as i64 + 1) as u64;
                ((min as i64 + (r.next() % span) as i64) as i32, (min as i64 + (r.next() % span) as i64) as i32)
            }
            _ => {
                if (i / 3) % 2 == 0 {
                    (max, min)
                } else {
                    (min, max)
                }
            }
        };
        v.push(a);
        v.push(b);
    }
    v
}

#[test]
fn loud_24_bit_never_comes_out_bigger_than_pcm() {
    let d = tmp("loud");
    for kind in 0..3u8 {
        let s = nasty(kind, 3.0);
        let f = d.join(format!("k{kind}.flac"));
        let w = encode_flac_counted(&f, &s, 2, 24, 48000).unwrap();
        let bound = frame_bound(BLOCK_SIZE, 2, 24);
        assert!(w.max_frame <= bound, "kind {kind}: a {} byte frame, PCM is {bound}", w.max_frame);
        let pcm = s.len() * 3;
        let size = std::fs::metadata(&f).unwrap().len() as usize;
        assert!(size < pcm + pcm / 20, "kind {kind}: {size} bytes for {pcm} bytes of PCM");
        let c = check_flac(&f, Some(&Expect { rate: 48000, channels: 2, bits: 24, samples: Some(&s) })).unwrap();
        assert!(c.md5_ok);
        assert_eq!(c.samples as usize, s.len() / 2);
    }
    let _ = std::fs::remove_dir_all(&d);
}

fn music(secs: f64) -> Vec<i32> {
    let n = (44100.0 * secs) as usize;
    let mut r = Rng(99);
    (0..n)
        .flat_map(|i| {
            let t = i as f64 / 44100.0;
            let s = (t * 440.0 * std::f64::consts::TAU).sin() * 0.4 + ((r.next() % 1000) as f64 / 1000.0 - 0.5) * 0.05;
            let v = (s * 32767.0) as i32;
            [v, v / 2]
        })
        .collect()
}

#[test]
fn the_check_catches_cut_off_damaged_and_padded_files() {
    let d = tmp("damage");
    let s = music(4.0);
    let good = d.join("good.flac");
    encode_flac_counted(&good, &s, 2, 16, 44100).unwrap();
    let ex = Expect { rate: 44100, channels: 2, bits: 16, samples: Some(&s) };
    check_flac(&good, Some(&ex)).unwrap();
    check_flac(&good, None).unwrap();
    let bytes = std::fs::read(&good).unwrap();

    // cut off halfway, the way a write that died partway leaves it
    let cut = d.join("cut.flac");
    std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
    assert!(check_flac(&cut, None).is_err());

    // cut off exactly at a frame boundary still comes up short
    let r = claxon_frames_end(&good);
    let at = d.join("at_frame.flac");
    std::fs::write(&at, &bytes[..r]).unwrap();
    assert!(check_flac(&at, None).is_err());

    // one byte changed in the middle of the audio
    let mut b2 = bytes.clone();
    let mid = b2.len() / 2;
    b2[mid] ^= 0x10;
    let flip = d.join("flip.flac");
    std::fs::write(&flip, &b2).unwrap();
    assert!(check_flac(&flip, None).is_err());

    // junk after the last frame
    let mut b3 = bytes.clone();
    b3.extend_from_slice(&[0x55; 3000]);
    let pad = d.join("pad.flac");
    std::fs::write(&pad, &b3).unwrap();
    assert!(check_flac(&pad, None).is_err());

    // the right file checked against the wrong samples
    let mut other = s.clone();
    other[1000] ^= 1;
    assert!(check_flac(&good, Some(&Expect { rate: 44100, channels: 2, bits: 16, samples: Some(&other) })).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

/// Byte offset of the start of the last frame: a file cut there ends cleanly
/// on a frame boundary but is one frame short.
fn claxon_frames_end(path: &Path) -> usize {
    let bytes = std::fs::read(path).unwrap();
    // frames start with the sync code 0xFFF8 (fixed block size); the last
    // one in the file is the last frame
    let mut last = 0;
    for i in 42..bytes.len() - 1 {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xF8 {
            last = i;
        }
    }
    assert!(last > 0);
    last
}

fn project_with(dir: &Path, a: &SourceAudio, path: &Path) -> Project {
    let mut p = Project::default();
    p.as_captured();
    p.name = "Live".into();
    p.album.artist = "Band".into();
    p.album.album = "Live".into();
    p.export.root = dir.join("out").to_string_lossy().to_string();
    // a digital chain with every stage off, so what comes out can be compared
    // with the capture sample for sample
    p.chain = runout_engine::chain::Chain::passthrough();
    p.chain.digital = true;
    let sid = ops::add_source(&mut p, &path.to_string_lossy(), SourceKind::File, true, "Tape", a);
    ops::whole_source_track(&mut p, sid, a);
    p
}

#[test]
fn a_track_change_plays_straight_through_and_cuts_come_out() {
    let d = tmp("live");
    let rate = 48000u32;
    // steady "crowd" noise at one level for 20 s
    let mut r = Rng(7);
    let n = rate as usize * 20;
    let ch: Vec<Vec<f32>> = (0..2).map(|_| (0..n).map(|_| ((r.next() % 2000) as f32 / 2000.0 - 0.5) * 0.4).collect()).collect();
    let wav = d.join("live.wav");
    runout_engine::audio::write_wav(&wav, rate, 24, &ch).unwrap();
    let a = Arc::new(runout_engine::audio::decode_file(&wav).unwrap());
    let mut p = project_with(&d, &a, &wav);
    ops::mark_boundary(&mut p, 1, 10.0).unwrap();
    assert!(!p.fades.enabled && !p.chain.level.enabled);
    for t in p.tracks.iter_mut() {
        t.title = format!("Song {}", t.number.unwrap());
    }
    // take 2 s out of the second track
    cuts::add(&mut p, 1, 14.0, 16.0, cuts::DEFAULT_XFADE_MS).unwrap();
    p.export.bit_depth = 24;
    p.export.dither = false;
    let sources: export::Sources = [(1u64, a.clone())].into_iter().collect();
    let res = export::export(&mut p, Path::new("/"), &sources, &|_, _| {}, &AtomicBool::new(false)).unwrap();
    let flacs: Vec<&PathBuf> = res.files.iter().filter(|f| f.extension().map(|e| e == "flac").unwrap_or(false)).collect();
    assert_eq!(flacs.len(), 2);
    let one = runout_engine::audio::decode_file(flacs[0]).unwrap();
    let two = runout_engine::audio::decode_file(flacs[1]).unwrap();
    assert_eq!(one.frames, rate as usize * 10);
    // 10 s minus the 2 s cut, minus the crossfade overlap
    let xf = (cuts::DEFAULT_XFADE_MS / 1000.0 * rate as f32) as usize;
    assert_eq!(two.frames, rate as usize * 8 - xf);
    // the last samples of track 1 and the first of track 2 are the capture
    // itself: no fade to silence across the change
    let src = a.read_int_interleaved(0, a.frames, 24);
    let end1 = one.read_int_interleaved(one.frames - 10, one.frames, 24);
    assert_eq!(&end1[..], &src[(rate as usize * 10 - 10) * 2..rate as usize * 10 * 2]);
    let start2 = two.read_int_interleaved(0, 10, 24);
    assert_eq!(&start2[..], &src[rate as usize * 10 * 2..(rate as usize * 10 + 10) * 2]);
    // everything was checked and summed
    assert_eq!(res.verified.len(), res.files.len());
    let v = runout_engine::verify::check_folder(&res.album_dir).unwrap();
    assert!(v.iter().all(|x| x.ok), "{v:?}");
    let report = std::fs::read_to_string(&res.report).unwrap();
    assert!(report.contains("Leveling: off") && report.contains("Track edges: as captured") && report.contains("Cuts: 1 taken out"));
    assert!(report.contains("Artist...............: Band") && report.contains("Runtime..............: 00:00:18"), "{report}");
    // the hash in the info file is the one in checksums.sha256
    let sums = std::fs::read_to_string(res.checksums.clone()).unwrap();
    let h = sums.lines().find(|l| l.ends_with("01. Song 1.flac")).unwrap().split_whitespace().next().unwrap().to_string();
    assert!(report.contains(&format!("01. Song 1 - 0:10\n  SHA256: {h}\n")), "{report}");
    let _ = std::fs::remove_dir_all(&d);
}
