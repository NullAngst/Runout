//! runout: the headless side of Runout.
//!
//!   runout --self-test
//!   runout process [options] PATH...
//!   runout analyze FILE...
//!   runout presets
//!   runout media
//!   runout verify FILE...
//!   runout check PATH...
//!   runout gen-test-clips DIR

use runout_engine::audio;
use runout_engine::export::{self, Sources};
use runout_engine::project::{self, Project};
use runout_engine::{auto, batch, media, presets, selftest};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;

const HELP: &str = "runout - analog and digital media restoration, headless

USAGE
  runout --self-test
      Render generated test signals through the vinyl, tape and digital chains
      and check them: clicks repaired, hum removed, LUFS and true peak, speed
      and wow recovered, azimuth, dropouts, B-type NR round trip, bit-perfect
      digital passthrough. Exits non-zero on failure.

  runout process [OPTIONS] PATH...
      Restore and export. A PATH that is a folder is imported as one album
      (files in tag/track order, subfolders as discs). A PATH that is a file is
      one side and stays one track. Titles, numbers, artist and album come
      from the files' tags. Every file is played as captured: no fades at
      track edges, no leveling, unless asked for. Every exported file is read
      back in full and checked, and checksums.sha256 is written next to them.
      --medium ID       medium preset (default vinyl-lp); see runout media
      --deck NAME       deck profile to apply
      --preset auto     vinyl: measure each album and set the stages from what
                        is there
      --preset NAME     condition preset: clean-modern, light-wear, worn-70s,
                        cassette-clean, cassette-worn, ..., or a saved preset.
                        Used as it is, nothing is measured
      --split           split each file on the medium's split strategy
                        (silence for vinyl, the hiss floor for tape)
      --batch           treat each subfolder of PATH as its own album
      --cleaned         folder files are already cleaned (no restoration, no leveling)
      --out DIR         export root (default ~/Music/Runout)
      --bits 16|24      FLAC bit depth (default: the medium's, 16 for vinyl)
      --level           level each track to the target with a true-peak limiter
      --target LUFS     loudness target for --level (default -14)
      --ceiling DBTP    true-peak ceiling for --level (default -1.0)
      --album-mode      with --level, level the album as one, keeping the quiet
                        songs quiet
      --fades           fade each track in (50 ms) and out (500 ms)
      --artist, --album, --album-artist, --year, --genre TEXT
      --cover FILE      cover image, embedded and saved as cover.jpg
      --format TEXT     release format for the info file: 6LP, 2CD, a Discogs link
      --lineage TEXT    lineage for the info file: deck -> cart -> interface -> Runout

  runout analyze FILE...
      Loudness, true peak, clicks per second, hum, noise floor, reference tone.

  runout presets
      List condition presets.

  runout media
      List medium presets.

  runout verify FILE...
      Bit-perfect check of a digital capture: whether the low bits of a
      24-bit capture of a 16-bit source are all zero, and any runs of zeros or
      held samples that mark a deck's uncorrectable errors.

  runout check PATH...
      Read back FLAC files, or every FLAC under a folder, in full: every frame
      CRC, the length, the frame sizes, the MD5 in STREAMINFO. A folder with a
      checksums.sha256 has every file in it checked against its sum too.
      Exits non-zero if anything fails.

  runout gen-test-clips DIR
      Write the reference clips used by the tests, tape clip included.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let r = match args[0].as_str() {
        "--self-test" | "self-test" => self_test(),
        "process" => process(&args[1..]),
        "analyze" => analyze(&args[1..]),
        "presets" => {
            for p in presets::list() {
                println!("{:<18} {:<9} {}{}", p.id, p.family.label(), p.name, if p.builtin { "" } else { "  (yours)" });
            }
            Ok(())
        }
        "media" => {
            for m in media::list() {
                println!("{:<20} {:<9} {}{}", m.id, m.family.label(), m.name, if m.builtin { "" } else { "  (yours)" });
            }
            Ok(())
        }
        "verify" => verify(&args[1..]),
        "check" => check(&args[1..]),
        "gen-test-clips" => gen_clips(args.get(1).map(String::as_str).unwrap_or("tests")),
        other => Err(format!("unknown command {other}; try runout --help")),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("runout: {e}");
            ExitCode::FAILURE
        }
    }
}

fn self_test() -> Result<(), String> {
    println!("Runout self-test: vinyl sweep with hum, hiss and 40 clicks; a 96 kHz tape clip; a 16-bit digital fixture\n");
    let (checks, secs) = selftest::run_all();
    for c in &checks {
        println!("  {:<28} {:<56} {}", c.name, c.value, if c.pass { "ok" } else { "FAIL" });
    }
    println!("\n  took {secs:.1} s");
    if checks.iter().all(|c| c.pass) {
        println!("  all checks passed");
        Ok(())
    } else {
        Err(format!("{} check(s) failed", checks.iter().filter(|c| !c.pass).count()))
    }
}

struct Opts {
    preset: Option<String>,
    medium: Option<String>,
    deck: Option<String>,
    split: bool,
    batch: bool,
    cleaned: bool,
    out: Option<String>,
    bits: Option<u16>,
    target: Option<f32>,
    ceiling: Option<f32>,
    album_mode: bool,
    level: bool,
    fades: bool,
    artist: Option<String>,
    album: Option<String>,
    album_artist: Option<String>,
    year: Option<String>,
    genre: Option<String>,
    cover: Option<String>,
    format: Option<String>,
    lineage: Option<String>,
    paths: Vec<PathBuf>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        preset: None,
        medium: None,
        deck: None,
        split: false,
        batch: false,
        cleaned: false,
        out: None,
        bits: None,
        target: None,
        ceiling: None,
        album_mode: false,
        level: false,
        fades: false,
        artist: None,
        album: None,
        album_artist: None,
        year: None,
        genre: None,
        cover: None,
        format: None,
        lineage: None,
        paths: Vec::new(),
    };
    let mut i = 0;
    let val = |i: &mut usize| -> Result<String, String> {
        *i += 1;
        args.get(*i).cloned().ok_or_else(|| format!("{} needs a value", args[*i - 1]))
    };
    while i < args.len() {
        match args[i].as_str() {
            "--preset" => o.preset = Some(val(&mut i)?),
            "--medium" => o.medium = Some(val(&mut i)?),
            "--deck" => o.deck = Some(val(&mut i)?),
            "--split" => o.split = true,
            // the default now; still accepted
            "--no-split" => o.split = false,
            "--batch" => o.batch = true,
            "--cleaned" => o.cleaned = true,
            "--out" => o.out = Some(val(&mut i)?),
            "--bits" => o.bits = Some(val(&mut i)?.parse().map_err(|_| "--bits takes 16 or 24")?),
            "--target" => o.target = Some(val(&mut i)?.parse().map_err(|_| "--target takes a number")?),
            "--ceiling" => o.ceiling = Some(val(&mut i)?.parse().map_err(|_| "--ceiling takes a number")?),
            "--album-mode" => o.album_mode = true,
            "--level" => o.level = true,
            // the default now; still accepted
            "--no-level" => o.level = false,
            "--fades" => o.fades = true,
            "--artist" => o.artist = Some(val(&mut i)?),
            "--album" => o.album = Some(val(&mut i)?),
            "--album-artist" => o.album_artist = Some(val(&mut i)?),
            "--year" => o.year = Some(val(&mut i)?),
            "--genre" => o.genre = Some(val(&mut i)?),
            "--cover" => o.cover = Some(val(&mut i)?),
            "--format" => o.format = Some(val(&mut i)?),
            "--lineage" => o.lineage = Some(val(&mut i)?),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => {
                let p = project::expand_home(s);
                o.paths.push(std::fs::canonicalize(&p).unwrap_or(p));
            }
        }
        i += 1;
    }
    if o.paths.is_empty() {
        return Err("process needs at least one file or folder".into());
    }
    if o.bits.map(|b| b != 16 && b != 24).unwrap_or(false) {
        return Err("--bits takes 16 or 24".into());
    }
    Ok(o)
}

fn process(args: &[String]) -> Result<(), String> {
    let o = parse(args)?;
    // Work out the albums to run.
    let mut jobs: Vec<Vec<PathBuf>> = Vec::new();
    for p in &o.paths {
        if p.is_dir() && o.batch {
            for s in batch::album_folders(p) {
                jobs.push(vec![s]);
            }
        } else if p.is_dir() {
            jobs.push(vec![p.clone()]);
        } else if p.is_file() {
            // consecutive files form one record (sides)
            match jobs.last_mut() {
                Some(j) if j.iter().all(|x| x.is_file()) => j.push(p.clone()),
                _ => jobs.push(vec![p.clone()]),
            }
        } else {
            return Err(format!("{} not found", p.display()));
        }
    }
    if jobs.is_empty() {
        return Err("nothing to process".into());
    }
    let preset = match &o.preset {
        Some(n) if n == batch::MATCH => None,
        Some(n) => Some(presets::find(n).ok_or_else(|| format!("no preset called {n}; see runout presets"))?),
        None => None,
    };
    let mut failed = 0;
    // one album on its own has nothing to collide with
    let mut claimed = if jobs.len() > 1 { Some(batch::Claimed::default()) } else { None };
    for (i, job) in jobs.iter().enumerate() {
        println!("[{}/{}] {}", i + 1, jobs.len(), job.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "));
        match run_job(job, &o, preset.as_ref(), claimed.as_mut()) {
            Ok(r) => {
                println!("  -> {}", r.album_dir.display());
                for w in &r.warnings {
                    println!("  note: {w}");
                }
                println!("  checked: {} file(s) read back in full; sums in {}", r.verified.len(), r.checksums.display());
            }
            Err(e) => {
                failed += 1;
                eprintln!("  failed: {e}");
            }
        }
    }
    if failed > 0 {
        Err(format!("{failed} of {} album(s) failed", jobs.len()))
    } else {
        Ok(())
    }
}

fn job_options(o: &Opts) -> batch::JobOptions {
    batch::JobOptions {
        batch: batch::BatchOptions {
            cleaned: o.cleaned,
            export_root: o.out.clone(),
            bit_depth: o.bits,
            target_lufs: o.target,
            ceiling_dbtp: o.ceiling,
            album_mode: o.album_mode,
            level: o.level,
            no_level: false,
            fades: o.fades,
            match_record: o.preset.as_deref() == Some(batch::MATCH) && !o.cleaned,
        },
        medium: o.medium.clone(),
        deck: o.deck.clone(),
        split: o.split,
        artist: o.artist.clone(),
        album: o.album.clone(),
        album_artist: o.album_artist.clone(),
        year: o.year.clone(),
        genre: o.genre.clone(),
        cover: o.cover.clone(),
        format: o.format.clone(),
        lineage: o.lineage.clone(),
    }
}

fn run_job(job: &[PathBuf], o: &Opts, preset: Option<&presets::Preset>, claimed: Option<&mut batch::Claimed>) -> Result<export::ExportResult, String> {
    let (mut p, sources): (Project, Sources) = batch::job_project(job, &job_options(o), preset, &|m| eprintln!("  {m}")).map_err(|e| e.to_string())?;
    if let Some(c) = claimed {
        c.claim(&mut p, &job[0]).map_err(|e| e.to_string())?;
    }
    let cancel = AtomicBool::new(false);
    let last = std::sync::Mutex::new(String::new());
    let progress = |_f: f32, msg: String| {
        let mut l = last.lock().unwrap();
        if *l != msg {
            eprintln!("  {msg}");
            *l = msg;
        }
    };
    export::export(&mut p, Path::new("/"), &sources, &progress, &cancel).map_err(|e| e.to_string())
}

fn analyze(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("analyze needs a file".into());
    }
    for f in args {
        let path = project::expand_home(f);
        let a = audio::decode_file(&path).map_err(|e| e.to_string())?;
        let ch = a.read(0, a.frames as i64);
        let (l, _) = runout_engine::dsp::loudness::measure(&ch, a.rate);
        println!("{}", path.display());
        println!("  {} Hz, {} ch, {}-bit, {:.1} s", a.rate, a.channels, a.bits, a.duration());
        println!("  loudness {:.1} LUFS, LRA {:.1} LU, true peak {:.2} dBTP, sample peak {:.2} dBFS", l.integrated, l.lra, l.true_peak, l.sample_peak);
        println!("  quietest part {:.1} dBFS", runout_engine::dsp::loudness::noise_floor_db(&ch, a.rate));
        println!("  clicks about {:.1} per second", auto::click_density(&a));
        match auto::learn_noise(&a) {
            Some(n) => println!("  bare groove or gap at {:.1} s: noise at {:.1} dBFS above 300 Hz", n.from_s, n.level_above(300.0)),
            None => println!("  no bare groove or gap to measure the noise in"),
        }
        if let Some(r) = runout_engine::rotation::measure(&a) {
            println!("  platter at {:.2} rpm ({:+.2}% off {})", r.rpm, r.err_pct, runout_engine::tune::rpm_name(r.nominal));
            for s in &r.joins_s {
                println!("  record turned over or changed at {}:{:04.1}", *s as u64 / 60, s % 60.0);
            }
        }
        if let Some(b) = runout_engine::channel_balance::from_bass(&a) {
            println!("  left {:+.1} dB against right, from the bass", b.left_db);
        }
        if let Some(w) = runout_engine::mono_record::measure(&a) {
            println!("  mono record: both groove walls hold the same sound, left {:+.1} dB against right, {:.0} us apart", w.left_db, w.lag.mean().abs());
        }
        match auto::detect_hum(&a) {
            Some(f) => println!("  hum at {f} Hz"),
            None => println!("  no mains hum found"),
        }
        if let Some(c) = auto::detect_clipping(&a) {
            println!("  clipped at {c:.2} dBFS");
        }
        let az = auto::detect_azimuth(&a).unwrap_or(0.0);
        println!("  channel offset {az:.0} us");
        let regions = auto::split_on_silence(&a, &project::SplitSettings { threshold_db: auto::auto_split_threshold(&a), min_gap_s: 1.2, ..Default::default() });
        println!("  {} track(s) by silence", regions.len());
        println!("  hiss floor {:.1} dBFS", auto::hiss_floor_db(&a));
        if let Some(t) = auto::detect_tone(&a) {
            println!(
                "  reference tone {:.2} Hz at {:.1} dBFS from {:.0} s{}",
                t.freq_hz,
                t.level_dbfs,
                t.start_s,
                t.speed_err_pct.map(|e| format!(", speed {e:+.2}%")).unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn verify(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("verify needs a file".into());
    }
    let mut bad = 0;
    for f in args {
        let path = project::expand_home(f);
        let r = runout_engine::audio::verify_bit_perfect(&path).map_err(|e| e.to_string())?;
        println!("{}", path.display());
        println!("  {} Hz, {} ch, {}-bit container, {:.1} s", r.rate, r.channels, r.bits, r.seconds);
        match r.low_bits_nonzero {
            None => println!("  16-bit file: nothing below 16 bits to check"),
            Some(0) => println!("  low 8 bits all zero: a clean 16-bit source, nothing in the path touched it"),
            Some(n) => {
                bad += 1;
                println!("  NOT BIT-PERFECT: {n} samples have low bits set. Something in the path is processing the audio (resampling, volume, dither), or the source really is 24-bit.");
            }
        }
        if r.errors.is_empty() {
            println!("  no runs of zeros or held samples");
        } else {
            println!("  {} run(s) of zeros or held samples, the marks of uncorrectable errors:", r.errors.len());
            for (t, ms) in r.errors.iter().take(20) {
                println!("    at {t:.3} s, {ms:.2} ms");
            }
            if r.errors.len() > 20 {
                println!("    and {} more", r.errors.len() - 20);
            }
        }
    }
    if bad > 0 {
        Err(format!("{bad} file(s) not bit-perfect"))
    } else {
        Ok(())
    }
}

fn check(args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("check needs a file or folder".into());
    }
    let mut bad = 0;
    let mut n = 0;
    for a in args {
        let path = project::expand_home(a);
        for v in runout_engine::verify::check_folder(&path).map_err(|e| e.to_string())? {
            n += 1;
            if !v.ok {
                bad += 1;
            }
            println!("{} {}\n     {}", if v.ok { "ok  " } else { "FAIL" }, v.path, v.note);
        }
    }
    if n == 0 {
        return Err("no FLAC files found".into());
    }
    if bad > 0 {
        Err(format!("{bad} of {n} check(s) failed"))
    } else {
        println!("all {n} check(s) passed");
        Ok(())
    }
}

fn gen_clips(dir: &str) -> Result<(), String> {
    let d = PathBuf::from(dir);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let s = selftest::signal(4.0, false, 12);
    audio::write_wav(&d.join("clicks_sweep.wav"), s.rate, 16, &s.dirty).map_err(|e| e.to_string())?;
    audio::write_wav(&d.join("clicks_sweep_clean.wav"), s.rate, 16, &s.clean).map_err(|e| e.to_string())?;
    let positions: Vec<String> = s.click_pos.iter().map(|p| p.to_string()).collect();
    std::fs::write(d.join("clicks_sweep.txt"), positions.join("\n") + "\n").map_err(|e| e.to_string())?;
    let h = selftest::signal(4.0, true, 0);
    audio::write_wav(&d.join("hum_sweep.wav"), h.rate, 16, &h.dirty).map_err(|e| e.to_string())?;
    let t = selftest::tape_signal(selftest::TAPE_CLIP_S);
    audio::write_wav(&d.join("tape_clip.wav"), t.rate, 24, &t.dirty).map_err(|e| e.to_string())?;
    println!("wrote clicks_sweep.wav, clicks_sweep_clean.wav, clicks_sweep.txt, hum_sweep.wav, tape_clip.wav to {}", d.display());
    Ok(())
}
