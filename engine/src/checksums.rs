//! The checksum file written next to a verified export.
//!
//! `checksums.sha256` in the album folder, one line per file in the format
//! `sha256sum` reads, paths relative to the album folder:
//!
//! ```text
//! 3a7bd3e2360a3d...  01. Song.flac
//! 9f86d081884c7d...  Raw/Side A.wav
//! ```
//!
//! So `cd` into the album folder and run `sha256sum -c checksums.sha256`, or
//! `runout check` on the folder, to know nothing has changed since export.

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const SUMS_FILE: &str = "checksums.sha256";

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = std::fs::File::open(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex(&h.finalize()))
}

/// The path written in the checksum file: relative to `dir`, forward slashes.
fn rel(dir: &Path, p: &Path) -> Result<String> {
    let r = p.strip_prefix(dir).map_err(|_| Error::Project(format!("{} is not inside {}", p.display(), dir.display())))?;
    Ok(r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"))
}

/// Hash `files` (all inside `dir`) and write the checksum file. Returns its path.
pub fn write(dir: &Path, files: &[PathBuf]) -> Result<PathBuf> {
    write_known(dir, files, &Default::default())
}

/// `write`, reusing hashes already taken for some of the files.
pub fn write_known(dir: &Path, files: &[PathBuf], known: &std::collections::HashMap<PathBuf, String>) -> Result<PathBuf> {
    let mut lines = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for f in files {
        let r = rel(dir, f)?;
        if r == SUMS_FILE || !seen.insert(r.clone()) {
            continue;
        }
        let h = match known.get(f) {
            Some(h) => h.clone(),
            None => sha256_file(f)?,
        };
        lines.push(format!("{h}  {r}"));
    }
    let out = dir.join(SUMS_FILE);
    let tmp = dir.join(format!(".{SUMS_FILE}.tmp"));
    std::fs::write(&tmp, lines.join("\n") + "\n").map_err(|e| Error::Io(e.to_string()))?;
    std::fs::rename(&tmp, &out).map_err(|e| Error::Io(e.to_string()))?;
    Ok(out)
}

/// Check every line of `dir`'s checksum file: (relative path, ok, note).
pub fn check(dir: &Path) -> Result<Vec<(String, bool, String)>> {
    let txt = std::fs::read_to_string(dir.join(SUMS_FILE)).map_err(|e| Error::Io(format!("{}: {e}", dir.join(SUMS_FILE).display())))?;
    let mut out = Vec::new();
    for line in txt.lines().filter(|l| !l.trim().is_empty()) {
        let Some((want, name)) = line.split_once("  ").or_else(|| line.split_once(" *")) else {
            out.push((line.to_string(), false, "not a checksum line".into()));
            continue;
        };
        let p = dir.join(name);
        match sha256_file(&p) {
            Ok(got) if got.eq_ignore_ascii_case(want.trim()) => out.push((name.to_string(), true, "checksum matches".into())),
            Ok(_) => out.push((name.to_string(), false, "checksum differs: the file changed since export".into())),
            Err(e) => out.push((name.to_string(), false, e.to_string())),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_sha256sum_reads_and_catches_a_change() {
        let d = std::env::temp_dir().join(format!("runout-sums-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("Raw")).unwrap();
        std::fs::write(d.join("01. A.flac"), b"abc").unwrap();
        std::fs::write(d.join("Raw/Side A.wav"), b"").unwrap();
        let f = write(&d, &[d.join("01. A.flac"), d.join("Raw/Side A.wav")]).unwrap();
        let txt = std::fs::read_to_string(&f).unwrap();
        assert_eq!(
            txt,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  01. A.flac\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  Raw/Side A.wav\n"
        );
        assert!(check(&d).unwrap().iter().all(|(_, ok, _)| *ok));
        std::fs::write(d.join("01. A.flac"), b"abd").unwrap();
        let r = check(&d).unwrap();
        assert!(!r[0].1 && r[1].1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
