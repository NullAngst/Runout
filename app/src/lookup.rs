//! Tracklist lookup on MusicBrainz. The only network access in the app, and it
//! only happens when the Look up tracklist button is pressed.
//!
//! MusicBrainz answers one request per second and address. Past that, or when
//! its servers are full, it says 503 to everything until it calms down. So
//! requests keep their distance, and a 503 is waited out a few times.

use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const UA: &str = concat!("Runout/", env!("CARGO_PKG_VERSION"), " ( https://github.com/NullAngst/Runout )");

#[derive(Serialize)]
pub struct ReleaseHit {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub date: String,
    pub country: String,
    pub format: String,
    pub tracks: u32,
}

#[derive(Serialize)]
pub struct LookupTrack {
    /// "A1", "B3" or "4"
    pub number: String,
    pub title: String,
    pub length_s: Option<f64>,
    /// Side letter if the number has one
    pub side: Option<String>,
}

#[derive(Serialize)]
pub struct Release {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub date: String,
    pub genre: String,
    pub tracks: Vec<LookupTrack>,
}

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

const HOST: &str = "https://musicbrainz.org";
/// Least time between two requests.
const APART: Duration = Duration::from_millis(1100);
/// How long to wait after each 503 before asking again. After the last one it
/// is up to the person at the button.
const WAITS: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(4), Duration::from_secs(8)];
/// A server that wants more time than this gets left alone.
const LONGEST_WAIT: Duration = Duration::from_secs(15);

fn get(path: &str) -> Result<Value, String> {
    // one at a time, so a double click does not make two at once
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(t) = *last {
        std::thread::sleep(APART.saturating_sub(t.elapsed()));
    }
    let r = ask(&format!("{HOST}{path}"), &WAITS);
    *last = Some(Instant::now());
    r
}

/// Fetch `url`, asking again after each of `waits` while the server is busy.
fn ask(url: &str, waits: &[Duration]) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build().into();
    let mut waits = waits.iter();
    loop {
        let mut r = agent.get(url).header("User-Agent", UA).header("Accept", "application/json").call().map_err(|e| format!("MusicBrainz could not be reached: {e}"))?;
        let code = r.status().as_u16();
        if code == 200 {
            return r.body_mut().read_json::<Value>().map_err(|e| format!("MusicBrainz sent something that is not a tracklist: {e}"));
        }
        if !matches!(code, 429 | 502 | 503 | 504) {
            return Err(format!("MusicBrainz answered with error {code}."));
        }
        let asked = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok()).map(Duration::from_secs);
        match waits.next() {
            Some(w) if asked.unwrap_or_default() <= LONGEST_WAIT => std::thread::sleep(asked.unwrap_or_default().max(*w)),
            _ => return Err(busy(code)),
        }
    }
}

fn busy(code: u16) -> String {
    format!("MusicBrainz is turning requests away right now (error {code}). Either its servers are full, or too many requests came from your internet address: Picard, Jellyfin and other programs on your network count too. Try again in a minute. Files that have tags do not need this.")
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn credit(v: &Value) -> String {
    v.get("artist-credit")
        .and_then(|a| a.as_array())
        .map(|a| a.iter().map(|c| format!("{}{}", s(&c["name"]), s(&c["joinphrase"]))).collect::<String>())
        .unwrap_or_default()
}

/// Text for inside a quoted search term. A quote would end the term early and
/// a backslash would escape the quote that ends it.
fn quote(x: &str) -> String {
    x.replace(['"', '\\'], "")
}

/// Search releases. `format` (the medium's MusicBrainz format: Vinyl,
/// Cassette, DAT, ...) narrows the results to that format; empty searches all.
pub fn search(artist: &str, album: &str, format: &str) -> Result<Vec<ReleaseHit>, String> {
    let mut q = Vec::new();
    if !artist.trim().is_empty() {
        q.push(format!("artist:\"{}\"", quote(artist.trim())));
    }
    if !album.trim().is_empty() {
        q.push(format!("release:\"{}\"", quote(album.trim())));
    }
    if q.is_empty() {
        return Err("enter an artist or album to search for".into());
    }
    if !format.trim().is_empty() {
        q.push(format!("format:\"{}\"", quote(format.trim())));
    }
    let url = format!("/ws/2/release/?query={}&fmt=json&limit=15", enc(&q.join(" AND ")));
    let v = get(&url)?;
    let mut out = Vec::new();
    for r in v["releases"].as_array().cloned().unwrap_or_default() {
        let formats: Vec<String> = r["media"].as_array().map(|m| m.iter().map(|x| s(&x["format"])).filter(|f| !f.is_empty()).collect()).unwrap_or_default();
        out.push(ReleaseHit {
            id: s(&r["id"]),
            title: s(&r["title"]),
            artist: credit(&r),
            date: s(&r["date"]),
            country: s(&r["country"]),
            format: formats.join(" + "),
            tracks: r["track-count"].as_u64().unwrap_or(0) as u32,
        });
    }
    // the medium's format only; MusicBrainz names tapes "Cassette", reels
    // "Reel-to-reel", and so on, so a plain substring match fits
    if !format.trim().is_empty() {
        let f = format.trim().to_lowercase();
        out.retain(|h| h.format.to_lowercase().contains(&f));
    }
    Ok(out)
}

pub fn release(id: &str) -> Result<Release, String> {
    if !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err("bad release id".into());
    }
    let url = format!("/ws/2/release/{id}?inc=recordings+artist-credits+genres&fmt=json");
    let v = get(&url)?;
    let mut tracks = Vec::new();
    for m in v["media"].as_array().cloned().unwrap_or_default() {
        for t in m["tracks"].as_array().cloned().unwrap_or_default() {
            let number = s(&t["number"]);
            let side = number.chars().next().filter(|c| c.is_ascii_alphabetic()).map(|c| c.to_ascii_uppercase().to_string());
            tracks.push(LookupTrack {
                title: s(&t["title"]),
                length_s: t["length"].as_f64().map(|ms| ms / 1000.0),
                side,
                number,
            });
        }
    }
    let genre = v["genres"].as_array().and_then(|g| g.first()).map(|g| s(&g["name"])).unwrap_or_default();
    Ok(Release { id: s(&v["id"]), title: s(&v["title"]), artist: credit(&v), date: s(&v["date"]).chars().take(4).collect(), genre, tracks })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A server that gives these answers, one per request, and counts them.
    fn server(answers: Vec<&'static str>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/ws/2/release/", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            answers
                .into_iter()
                .map(|a| {
                    let (mut c, _) = l.accept().unwrap();
                    let mut b = [0u8; 4096];
                    let n = c.read(&mut b).unwrap();
                    c.write_all(a.as_bytes()).unwrap();
                    String::from_utf8_lossy(&b[..n]).to_lowercase()
                })
                .collect()
        });
        (url, h)
    }

    const BUSY: &str = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    const GOOD: &str = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 10\r\nConnection: close\r\n\r\n{\"id\":\"x\"}";
    const SOON: [Duration; 2] = [Duration::from_millis(5); 2];

    #[test]
    fn a_busy_server_is_asked_again() {
        let (url, h) = server(vec![BUSY, BUSY, GOOD]);
        assert_eq!(ask(&url, &SOON).unwrap()["id"], "x");
        let asked = h.join().unwrap();
        assert_eq!(asked.len(), 3);
        assert!(asked[0].contains("user-agent: runout/"), "{}", asked[0]);
    }

    #[test]
    fn it_gives_up_and_says_why() {
        let (url, h) = server(vec![BUSY, BUSY, BUSY]);
        let e = ask(&url, &SOON).unwrap_err();
        assert!(e.contains("503") && e.contains("Try again in a minute"), "{e}");
        h.join().unwrap();
    }

    #[test]
    fn a_server_that_wants_an_hour_is_left_alone() {
        let (url, h) = server(vec!["HTTP/1.1 503 Service Unavailable\r\nRetry-After: 3600\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"]);
        assert!(ask(&url, &SOON).is_err());
        assert_eq!(h.join().unwrap().len(), 1);
    }

    #[test]
    fn other_errors_are_not_repeated() {
        let (url, h) = server(vec!["HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"]);
        assert!(ask(&url, &SOON).unwrap_err().contains("404"));
        assert_eq!(h.join().unwrap().len(), 1);
    }
}
