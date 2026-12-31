//! Match to this record: measure a side and set the vinyl stages from what is
//! there. Measuring takes seconds and changes nothing, so it can run without
//! holding up the project; applying is instant.

use crate::audio::SourceAudio;
use crate::chain::{Chain, ChannelMode, ChannelModeKind, Declick, Decrackle, Rumble, Speed};
use crate::channel_balance::{self, Bass};
use crate::dsp::{declick, denoise::NoiseProfile, loudness, ticks};
use crate::media::{Family, MediumPreset, SideNaming};
use crate::mono_record::{self, Walls};
use crate::project::Project;
use crate::rotation::{self, Rotation};
use crate::groove_noise::Levels;
use crate::{auto, groove_noise, low_end};

/// Edges per second and channel in the quietest music above which a record
/// counts as crackly.
const CRACKLY: f32 = 30.0;
/// Surface noise above 300 Hz below which taking it down cannot be heard, dBFS,
/// at the level it ends up at.
const SILENT_GROOVE_DB: f32 = -70.0;
/// How much easier it is heard next to a voice alone, dB: between the words
/// there is nothing for it to hide behind.
const ALONE_DB: f32 = 6.0;
/// Where the rumble filter usually sits, and where there is no bass to lose.
const RUMBLE_HZ: f32 = 20.0;
pub const NO_BASS_HZ: f32 = 45.0;
/// How far apart the channels may be before it is worth correcting, dB.
const LEVEL_ENOUGH_DB: f32 = 0.3;

pub struct Found {
    pub rotation: Option<Rotation>,
    pub bass: Option<Bass>,
    /// Learned from bare groove, if the side has any.
    pub noise: Option<NoiseProfile>,
    pub hum_hz: Option<f32>,
    pub clip_db: Option<f32>,
    /// Sharp edges per second in the calmest music that are in one channel only.
    pub edges: f32,
    /// Clicks in the quietest music, and how many of those reach past 17 kHz.
    pub clicks: (usize, usize),
    /// How the two walls line up, for a mono record.
    pub walls: Option<Walls>,
    /// Nothing but rumble under 50 Hz, as on spoken word.
    pub no_bass: bool,
    /// Integrated loudness, LUFS.
    pub loudness: Option<f32>,
}

impl Found {
    pub fn treble(&self) -> bool {
        reach_past_17k(self.clicks)
    }
}

pub fn measure(a: &SourceAudio) -> Found {
    let levels = groove_noise::levels(a);
    Found {
        noise: auto::learn_noise(a),
        rotation: rotation::measure(a),
        bass: channel_balance::from_bass(a),
        hum_hz: auto::detect_hum(a),
        clip_db: auto::detect_clipping(a),
        edges: edges(a, &levels),
        clicks: clicks(a, &levels),
        walls: mono_record::measure(a),
        no_bass: low_end::is_empty(a),
        loudness: loudness::integrated(a),
    }
}

/// Sharp edges per second. Counted where the music is quietest, since that is
/// where dirt can be told from guitars, and only what the other channel does not
/// have: dirt sits in one wall, a synth is in both. A record that crackles does
/// so everywhere, so the calmest of those spots decide.
fn edges(a: &SourceAudio, levels: &Levels) -> f32 {
    let rate = a.rate as usize;
    let len = rate * 5;
    let order = (rate / 2000).clamp(16, 48);
    let near = rate * 3 / 10000;
    let mut counts: Vec<usize> = levels
        .quiet_music(len, 5)
        .iter()
        .map(|s| {
            let mut x = a.read(*s as i64, (s + len) as i64);
            // a mono file with two channels cannot tell
            x.dedup();
            let mut at = x.iter_mut().map(|x| -> Vec<usize> {
                declick::process(x, *s as i64, &declick::ClickParams { threshold_db: 13.0, max_len: rate / 1000, order, passes: 1 }).iter().map(|c| c.pos).collect()
            });
            let first = at.next().unwrap_or_default();
            let other = at.next().unwrap_or_default();
            first.iter().filter(|p| !other.iter().any(|q| q.abs_diff(**p) <= near)).count()
        })
        .collect();
    counts.sort_unstable();
    counts.get(counts.len() / 4).map(|n| *n as f32 / 5.0).unwrap_or(0.0)
}

/// Clicks in the quietest music, and how many of those reach past 17 kHz.
fn clicks(a: &SourceAudio, levels: &Levels) -> (usize, usize) {
    let rate = a.rate as usize;
    let order = (rate / 2000).clamp(16, 48);
    let len = rate * 5;
    let (mut found, mut past) = (0, 0);
    for s in levels.quiet_music(len, 8) {
        let x = a.read(s as i64, (s + len) as i64);
        let n = ticks::past_17k(&x, s as i64, &ticks::TickParams { threshold_db: 11.0, max_len: rate / 500, order, isolation_db: 4.0, treble: false, rate: a.rate });
        found += n.0;
        past += n.1;
    }
    (found, past)
}

/// Do clicks reach past 17 kHz here? They do with a decent cartridge, and then
/// anything that stops short of that was on the recording.
fn reach_past_17k((n, past): (usize, usize)) -> bool {
    const ENOUGH: usize = 20;
    n >= ENOUGH && past * 5 >= n * 2
}

pub fn clicks_have_treble(a: &SourceAudio) -> bool {
    reach_past_17k(clicks(a, &groove_noise::levels(a)))
}

pub fn is_crackly(a: &SourceAudio) -> bool {
    edges(a, &groove_noise::levels(a)) > CRACKLY
}

/// Spare the music, unless the record crackles all the time: then clicks do
/// not stand alone any more, and the bar for that comes down. It can also come
/// down where treble tells dirt from music.
pub fn set_declick(chain: &mut Chain, crackly: bool, treble: bool) {
    chain.declick = Declick { enabled: true, threshold_db: 11.0, max_len_ms: 2.0, isolation_db: if crackly || treble { 3.0 } else { 4.0 }, treble };
}

pub fn set_decrackle(chain: &mut Chain, crackly: bool) {
    chain.decrackle = Decrackle { enabled: crackly, ..Default::default() };
}

/// How much a recording this loud gets lifted, dB: by leveling, or by whoever
/// sits at the volume knob.
pub fn lift(chain: &Chain, loudness: Option<f32>) -> f32 {
    loudness.map_or(0.0, |l| (chain.level.target_lufs - l).max(0.0))
}

/// Returns the level of the noise above 300 Hz, `lift` dB up from where it is on
/// the record. `alone`: a voice and no band around it.
pub fn set_denoise(chain: &mut Chain, noise: Option<&NoiseProfile>, lift: f32, alone: bool) -> Option<f32> {
    let level = noise.map(|n| n.level_above(300.0) + lift);
    let l = level.map(|l| l + if alone { ALONE_DB } else { 0.0 });
    chain.denoise.enabled = l.is_some_and(|l| l > SILENT_GROOVE_DB);
    if let (true, Some(l)) = (chain.denoise.enabled, l) {
        chain.denoise.reduction_db = ((l + 78.0) / 2.5).clamp(3.0, 10.0).round();
        chain.denoise.smoothing_pct = 50.0;
    }
    level
}

/// Balance from the bass, in tenths of a dB. False when the bass does not say.
pub fn set_balance(chain: &mut Chain, bass: Option<&Bass>) -> bool {
    let Some(b) = bass else { return false };
    chain.channel.balance_db = if b.left_db.abs() >= LEVEL_ENOUGH_DB { (b.left_db * 10.0).round() / 10.0 } else { 0.0 };
    chain.channel.enabled = chain.channel.swap || chain.channel.balance_db != 0.0 || chain.channel.azimuth_us != 0.0;
    true
}

/// A mono record is read from both walls of the groove. One that is not goes
/// back to what its medium says.
pub fn set_walls(chain: &mut Chain, medium: &MediumPreset, walls: Option<&Walls>) -> Option<String> {
    let Some(w) = walls else {
        if chain.channel_mode.both_walls() {
            chain.channel_mode = medium.chain.channel_mode.clone();
        }
        return None;
    };
    chain.channel_mode = ChannelMode { enabled: true, mode: ChannelModeKind::BothWalls };
    chain.channel.balance_db = (w.left_db * 10.0).round() / 10.0;
    chain.channel.enabled = true;
    Some("Both walls of the groove hold the same sound, so this is a mono recording: what is in one wall only is dirt and comes out. The export is mono.".into())
}

/// Point the side's speed at what the platter did.
pub fn set_speed(s: &mut Speed, r: &Rotation) {
    // played at another speed than the project says
    if (r.nominal / s.captured - 1.0).abs() > 0.05 {
        if s.correct == s.captured {
            s.correct = r.nominal;
        }
        s.captured = r.nominal;
    }
    let err = (r.rpm / s.captured - 1.0) * 100.0;
    s.trim_pct = if err.abs() < 0.05 { 0.0 } else { (err * 100.0).round() / 100.0 };
}

/// Set the stages of `chain` and the side's noise profile. Returns what was
/// found and done, one line each.
pub fn apply(chain: &mut Chain, noise: &mut Option<NoiseProfile>, f: &Found) -> Vec<String> {
    let mut notes = Vec::new();

    let crackly = f.edges > CRACKLY;
    set_declick(chain, crackly, f.treble());
    set_decrackle(chain, crackly);
    if crackly {
        notes.push("Crackly all the way through: Decrackle is on.".into());
    } else {
        notes.push("Clicks here and there, no steady crackle: Declick spares the music, Decrackle is off.".into());
    }
    if f.treble() {
        notes.push("Clicks on it reach past 17 kHz, so Declick leaves alone what does not: that was on the recording.".into());
    }

    chain.rumble.enabled = true;
    if f.no_bass {
        chain.rumble.freq_hz = chain.rumble.freq_hz.max(NO_BASS_HZ);
        notes.push(format!("Nothing but rumble under 50 Hz: the rumble filter goes up to {:.0} Hz.", chain.rumble.freq_hz));
    } else if chain.rumble.freq_hz == NO_BASS_HZ {
        // that was for another record
        chain.rumble.freq_hz = RUMBLE_HZ;
    }
    chain.rumble.freq_hz = chain.rumble.freq_hz.max(RUMBLE_HZ);
    chain.rumble.slope_db_oct = chain.rumble.slope_db_oct.max(24);
    chain.rumble.mono_below_hz = 0.0;
    // a record played as mono has no channels left to compare
    let bass = f.bass.as_ref().filter(|_| chain.out_channels(2) == 2);
    set_balance(chain, bass);
    if let Some(b) = bass {
        if chain.channel.balance_db != 0.0 {
            notes.push(format!("The {} channel is {:.1} dB louder in the bass, which records have in the middle: balanced.", if b.left_db > 0.0 { "left" } else { "right" }, b.left_db.abs()));
        }
        if b.side_db < -15.0 {
            chain.rumble.mono_below_hz = 80.0;
            notes.push("The bass is in the middle, so below 80 Hz only warp and rumble differ between the channels: folded to mono there.".into());
        }
    }

    *noise = f.noise.clone();
    let up = lift(chain, f.loudness);
    let once = if up >= 3.0 { " once the record is turned up to a normal loudness" } else { "" };
    notes.push(match set_denoise(chain, noise.as_ref(), up, f.no_bass) {
        Some(l) if chain.denoise.enabled => format!("Surface noise at {l:.0} dBFS{once}: Denoise takes it down {:.0} dB.", chain.denoise.reduction_db),
        Some(l) => format!("Surface noise at {l:.0} dBFS{once}, too quiet to hear: Denoise is off."),
        None => "No bare groove in here to learn the noise from: Denoise is off. If you know where there is some, select it and press Learn.".into(),
    });

    chain.hum.enabled = f.hum_hz.is_some();
    if let Some(hz) = f.hum_hz {
        chain.hum.mains_hz = hz;
        notes.push(format!("Mains hum at {hz:.0} Hz: notched out."));
    }
    chain.declip.enabled = f.clip_db.is_some();
    if let Some(l) = f.clip_db {
        chain.declip.level_db = l;
        notes.push(format!("Clipped at {l:.1} dBFS: Declip is on. Recording it again lower beats any repair."));
    }
    notes
}

/// "33 1/3", "45", "78.26"
pub fn rpm_name(v: f32) -> String {
    if (v - 33.333).abs() < 0.1 {
        "33 1/3".into()
    } else {
        format!("{v}")
    }
}

/// What the platter did, against the speed the project says.
pub(crate) fn rotation_notes(r: &Rotation, project_rpm: f32) -> Vec<String> {
    let mut v = Vec::new();
    v.push(if r.err_pct.abs() < 0.1 {
        format!("The platter ran at {:.2} rpm: right on speed.", r.rpm)
    } else {
        format!("The platter ran at {:.2} rpm, {:.2}% {}: Auto on Speed corrects it.", r.rpm, r.err_pct.abs(), if r.err_pct > 0.0 { "fast" } else { "slow" })
    });
    if (r.nominal / project_rpm - 1.0).abs() > 0.02 {
        v.push(format!("This project is set to {} rpm and the record turned at {}. If that was the right speed for it, pick a {} rpm medium so the info file says so.", rpm_name(project_rpm), rpm_name(r.nominal), rpm_name(r.nominal)));
    }
    if !r.joins_s.is_empty() {
        let at: Vec<String> = r.joins_s.iter().map(|s| format!("{}:{:02}", *s as u64 / 60, *s as u64 % 60)).collect();
        v.push(format!("The record was turned over or changed at {}. The marks are on the timeline; [ and ] hop to them.", at.join(", ")));
    }
    v
}

/// Does a side landing in this project get matched by itself? The first one of
/// a vinyl project does, as long as nobody has changed a setting yet. Picking a
/// condition is not that: it says how worn the record looks, and the record
/// says the rest. Settings somebody saved as their own condition are left alone.
pub fn on_arrival(p: &Project) -> bool {
    let m = &p.medium;
    let deck = p.deck.as_deref().and_then(crate::media::find_deck);
    let condition = match &m.condition {
        None => None,
        Some(id) => match crate::presets::find(id).filter(crate::presets::is_vinyl_condition) {
            Some(c) => Some(c),
            None => return false,
        },
    };
    // a medium with cleaning settings of its own, like a 78, keeps them
    let own = crate::media::resolve_chain(&m.preset, None, deck.as_ref());
    let plain = own.declick == Declick::default() && own.rumble == Rumble::default();
    let mut fresh = crate::media::resolve_chain(&m.preset, condition.as_ref(), deck.as_ref());
    fresh.level = p.chain.level.clone();
    plain && m.preset.family == Family::Vinyl && !p.sources.iter().any(|s| s.raw) && p.chain == fresh
}

/// The whole thing on a project: the stages every track uses, from this side.
pub fn match_project(p: &mut Project, sid: u64, f: &Found) -> Vec<String> {
    let mut chain = p.chain.clone();
    let medium = p.medium.preset.clone();
    let complete = medium.side_naming == SideNaming::Complete;
    let Some(s) = p.source_mut(sid) else { return Vec::new() };
    if let (true, Some(r)) = (complete, &f.rotation) {
        // it does not say what speed the records are for, so they do
        s.fx.speed.captured = r.nominal;
        s.fx.speed.correct = r.nominal;
    }
    let mut notes = f.rotation.as_ref().map(|r| rotation_notes(r, s.fx.speed.captured)).unwrap_or_default();
    s.fx.analysis.rotation = f.rotation.clone();
    notes.extend(set_walls(&mut chain, &medium, f.walls.as_ref()));
    if let Some(w) = &f.walls {
        s.fx.analysis.set_azimuth(sid, Some(w.lag.clone()));
    }
    notes.extend(apply(&mut chain, &mut s.fx.noise, f));
    p.chain = chain;
    notes
}
