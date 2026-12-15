//! The info file written next to an export, `Runout report.txt`:
//!
//! ```text
//! ======================================================================
//!                    Artist - Album
//! ======================================================================
//!
//! Artist...............: Artist
//! Album................: Album
//! Format...............: 4LP 180G Black Vinyl
//! Lineage..............: Technics SL-1200 -> AT-OC9 -> RME ADI-2 -> Runout
//! Runtime..............: 01:12:09
//!
//! ======================================================================
//!                              Tracklisting
//! ======================================================================
//!
//! 01. Song - 4:21
//!   SHA256: 3a7bd3e2...
//!   Chain: rumble 20 Hz 24 dB/oct, declick 13.0 dB/2.0 ms, ...
//!   Clicks repaired: 12, crackle ticks: 3
//!   ...
//! ```
//!
//! Format and Lineage are free text from the Export dialog and are left out
//! when empty. A Notes section after the tracklisting says how the export
//! was made: medium, leveling, output, track edges, verification.

use crate::project::Project;

pub const WIDTH: usize = 70;
const LABEL: usize = 21;

/// One track's block in the tracklisting.
pub struct InfoTrack {
    pub number: Option<u32>,
    pub title: String,
    pub runtime_s: f64,
    /// SHA-256 of the exported file, as in checksums.sha256.
    pub sha256: String,
    /// The lines under the track: Chain, Clicks repaired, Noise floor, ...
    pub lines: Vec<String>,
}

fn rule() -> String {
    "=".repeat(WIDTH)
}

fn centered(t: &str) -> String {
    let n = t.chars().count();
    if n >= WIDTH {
        return t.to_string();
    }
    format!("{}{}", " ".repeat((WIDTH - n) / 2), t)
}

fn banner(out: &mut String, t: &str) {
    out.push_str(&rule());
    out.push('\n');
    out.push_str(&centered(t));
    out.push('\n');
    out.push_str(&rule());
    out.push_str("\n\n");
}

/// "Artist...............: value"
pub fn field(label: &str, value: &str) -> String {
    let dots = LABEL.saturating_sub(label.chars().count());
    format!("{label}{}: {value}", ".".repeat(dots))
}

/// HH:MM:SS, for the whole runtime.
pub fn hms(s: f64) -> String {
    let t = s.max(0.0).round() as u64;
    format!("{:02}:{:02}:{:02}", t / 3600, (t % 3600) / 60, t % 60)
}

/// M:SS, or H:MM:SS past an hour, for a track.
pub fn track_time(s: f64) -> String {
    let t = s.max(0.0).round() as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, (t % 3600) / 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}

/// The artist and album as the info file names them.
fn names(p: &Project) -> (String, String) {
    let pick = |v: &[&str]| v.iter().map(|s| s.trim()).find(|s| !s.is_empty()).unwrap_or("").to_string();
    let artist = pick(&[&p.album.artist, &p.album.album_artist]);
    let album = pick(&[&p.album.album, &p.name]);
    (if artist.is_empty() { "Unknown Artist".into() } else { artist }, album)
}

pub fn render(p: &Project, tracks: &[InfoTrack], notes: &[String], warnings: &[String]) -> String {
    let (artist, album) = names(p);
    let mut out = String::new();
    banner(&mut out, &if album.is_empty() { artist.clone() } else { format!("{artist} - {album}") });
    out.push_str(&field("Artist", &artist));
    out.push('\n');
    out.push_str(&field("Album", &album));
    out.push('\n');
    for (label, v) in [("Format", &p.album.format), ("Lineage", &p.album.lineage)] {
        if !v.trim().is_empty() {
            out.push_str(&field(label, v.trim()));
            out.push('\n');
        }
    }
    let total: f64 = tracks.iter().map(|t| t.runtime_s).sum();
    out.push_str(&field("Runtime", &hms(total)));
    out.push_str("\n\n");

    banner(&mut out, "Tracklisting");
    for t in tracks {
        let n = t.number.map(|n| format!("{n:02}.")).unwrap_or_else(|| "--".into());
        out.push_str(&format!("{n} {} - {}\n", t.title, track_time(t.runtime_s)));
        out.push_str(&format!("  SHA256: {}\n", t.sha256));
        for l in &t.lines {
            out.push_str(l);
            out.push('\n');
        }
    }

    out.push('\n');
    banner(&mut out, "Notes");
    for l in notes {
        out.push_str(l);
        out.push('\n');
    }
    if !warnings.is_empty() {
        out.push_str("\nWarnings:\n");
        for w in warnings {
            out.push_str(&format!("  {w}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lays_out_like_the_template() {
        let mut p = Project::default();
        p.album.artist = "Band".into();
        p.album.album = "Live at the Hall".into();
        p.album.format = "4LP 180G Black Vinyl".into();
        let t = InfoTrack { number: Some(1), title: "Song".into(), runtime_s: 261.4, sha256: "ab".into(), lines: vec!["  Chain: DC removal only".into()] };
        let txt = render(&p, &[t], &["Leveling: off, every track at its captured level".into()], &[]);
        let lines: Vec<&str> = txt.lines().collect();
        assert_eq!(lines[0], "=".repeat(70));
        assert_eq!(lines[1].trim(), "Band - Live at the Hall");
        assert_eq!(lines[4], "Artist...............: Band");
        assert_eq!(lines[5], "Album................: Live at the Hall");
        assert_eq!(lines[6], "Format...............: 4LP 180G Black Vinyl");
        assert_eq!(lines[7], "Runtime..............: 00:04:21");
        assert!(!txt.contains("Lineage"), "an empty lineage is left out");
        assert!(txt.contains("\n01. Song - 4:21\n  SHA256: ab\n  Chain: DC removal only\n"));
        assert_eq!(field("Lineage", "a -> b"), "Lineage..............: a -> b");
    }
}
