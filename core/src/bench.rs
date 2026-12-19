//! Optional benchmark. Minecraft reports its own frames per second to Java's flight recorder once a second, so
//! nothing has to be added to the game. The test runs in a temporary copy of a world with fixed settings.
//!
//! One figure per second can't show single slow frames. Percentiles of frame times therefore come only from a
//! recording made with Intel's PresentMon, which the player can import.
use crate::error::{Error, Result};
use crate::jobs::JobCtx;
use crate::launch::{Extra, Running};
use crate::options::{self, Options};
use crate::paths::{Paths, atomic_write, check_file_name, copy_tree, now_unix, read_json, write_json};
use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use uuid::Uuid;

const EVENT: &str = "minecraft.ClientFps";
const COPY: &str = "northstar-benchmark";
/// Time for chunks to load before anything counts.
pub const WARMUP: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup { pub world: String, pub render_distance: u32, pub window: (u32, u32), pub seconds: u32 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frames { pub count: u64, pub average_fps: f64, pub median_ms: f64, pub p95_ms: f64, pub p99_ms: f64 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: Uuid, pub at: i64, pub setup: Setup, pub game_version: String, pub loader: String, pub renderer: String, pub mods: usize, pub memory_mb: u32,
    /// Frames per second, one value for each second.
    pub fps: Vec<u32>,
    #[serde(default)] pub frames: Option<Frames>,
}
impl Run {
    pub fn average(&self) -> f64 { self.fps.iter().map(|f| *f as f64).sum::<f64>() / self.fps.len().max(1) as f64 }
    /// The value that 95 % of all seconds reach or exceed.
    pub fn slow_seconds(&self) -> u32 { let mut v = self.fps.clone(); v.sort(); v.get(v.len() / 20).copied().unwrap_or(0) }
    pub fn lowest(&self) -> u32 { self.fps.iter().copied().min().unwrap_or(0) }
    /// Differences that make a comparison with another run meaningless.
    pub fn differences(&self, o: &Run) -> Vec<&'static str> {
        let (a, b) = (&self.setup, &o.setup);
        [(a.world != b.world, "world"), (a.render_distance != b.render_distance, "view distance"), (a.window != b.window, "window size"), (a.seconds != b.seconds, "duration"), (self.game_version != o.game_version, "Minecraft version")].into_iter().filter(|x| x.0).map(|x| x.1).collect()
    }
}

fn store(paths: &Paths, p: &Profile) -> PathBuf { p.dir(paths).join("benchmarks.json") }
pub fn runs(paths: &Paths, p: &Profile) -> Vec<Run> { read_json(&store(paths, p)).unwrap_or_default() }
fn add(paths: &Paths, p: &Profile, r: Run) -> Result<()> { let mut v = runs(paths, p); v.push(r); if v.len() > 30 { v.remove(0); } write_json(&store(paths, p), &v) }
pub fn remove(paths: &Paths, p: &Profile, id: Uuid) -> Result<()> { let mut v = runs(paths, p); v.retain(|r| r.id != id); write_json(&store(paths, p), &v) }
pub fn attach_frames(paths: &Paths, p: &Profile, id: Uuid, f: Frames) -> Result<()> {
    let mut v = runs(paths, p);
    v.iter_mut().find(|r| r.id == id).ok_or_else(|| Error::invalid("That benchmark no longer exists"))?.frames = Some(f);
    write_json(&store(paths, p), &v)
}

pub fn worlds(paths: &Paths, p: &Profile) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p.game_dir(paths).join("saves")).into_iter().flatten().flatten().filter(|e| e.path().join("level.dat").is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != COPY).collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}
/// Does this version report frames per second? Readable class names exist since Minecraft 26.1; older files are
/// obfuscated, so the answer for them is no.
pub fn supported(client_jar: &Path) -> bool {
    fs::File::open(client_jar).ok().and_then(|f| zip::ZipArchive::new(f).ok()).is_some_and(|z| z.index_for_name("net/minecraft/util/profiling/jfr/event/ClientFpsEvent.class").is_some())
}

/// Everything that is changed for the test. Dropping it puts the options back and removes the copied world.
pub struct Prepared { options: PathBuf, before: Option<Vec<u8>>, world: PathBuf, work: PathBuf, recording: PathBuf }
impl Drop for Prepared {
    fn drop(&mut self) {
        match &self.before { Some(b) => { let _ = atomic_write(&self.options, b); } None => { let _ = fs::remove_file(&self.options); } }
        let _ = fs::remove_dir_all(&self.world);
        let _ = fs::remove_dir_all(&self.work);
    }
}

pub fn prepare(paths: &Paths, p: &Profile, s: &Setup, data_version: Option<u32>) -> Result<(Prepared, Extra)> {
    check_file_name(&s.world)?;
    let saves = p.game_dir(paths).join("saves");
    if !saves.join(&s.world).join("level.dat").is_file() { return Err(Error::invalid("That world no longer exists")); }
    let work = p.dir(paths).join("benchmark");
    let options = p.options_file(paths);
    let before = fs::read(&options).ok();
    let prep = Prepared { before, world: saves.join(COPY), recording: work.join("recording.jfr"), options, work };
    let _ = fs::remove_dir_all(&prep.world);
    let _ = fs::remove_dir_all(&prep.work);
    copy_tree(&saves.join(&s.world), &prep.world)?;
    let _ = fs::remove_file(prep.world.join("session.lock"));
    let mut o = options::load(paths, p);
    if prep.before.is_none() { if let Some(v) = data_version { let mut n = Options::default(); n.set("version", Some(&v.to_string())); for (k, v) in &p.pending_options { n.set(k, Some(v)); } o = n; } }
    // No frame limit and no pausing in the background. Everything else stays as the player has it.
    for (k, v) in [("renderDistance", s.render_distance.to_string().as_str()), ("maxFps", "260"), ("enableVsync", "false"), ("pauseOnLostFocus", "false"), ("inactivityFpsLimit", "\"minimized\""), ("fullscreen", "false"), ("onboardAccessibility", "false")] { o.set(k, Some(v)); }
    atomic_write(&prep.options, o.render().as_bytes())?;
    let jfc = prep.work.join("settings.jfc");
    atomic_write(&jfc, format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<configuration version=\"2.0\"><event name=\"{EVENT}\"><setting name=\"enabled\">true</setting><setting name=\"period\">1 s</setting></event></configuration>\n").as_bytes())?;
    let extra = Extra { jvm: vec![format!("-XX:StartFlightRecording=filename={},settings={},dumponexit=true", prep.recording.display(), jfc.display())], enter: Some(crate::launch::Place::World(COPY.into())), window: Some(s.window), keep_out: false };
    Ok((prep, extra))
}

/// Wait until the world is loaded, let the test run, then ask the game to close. Returns the start of the
/// measured time in Unix seconds.
pub fn supervise(paths: &Paths, p: &Profile, s: &Setup, ctx: &JobCtx) -> Result<f64> {
    let log = p.game_dir(paths).join("logs").join("latest.log");
    let alive = || crate::launch::running_pid(paths, p.id).is_some();
    let quit = |e: Error| { let _ = Running::kill_pid(paths, p.id); e };
    ctx.stage("Loading the world", 0, 0);
    let t = Instant::now();
    // Every version writes this line in English when the player enters a world.
    while !fs::read(&log).is_ok_and(|b| String::from_utf8_lossy(&b).contains("joined the game")) {
        if !alive() { return Err(Error::invalid("Minecraft closed before the world was loaded")); }
        if t.elapsed() > Duration::from_secs(300) { return Err(quit(Error::invalid("The world did not load within five minutes"))); }
        ctx.cancel.sleep(Duration::from_millis(500)).map_err(quit)?;
    }
    let total = WARMUP + s.seconds;
    ctx.stage("Warming up and measuring. Please don't touch the game.", 0, total as u64);
    let from = now_unix() as f64 + WARMUP as f64;
    for _ in 0..total {
        ctx.cancel.sleep(Duration::from_secs(1)).map_err(quit)?;
        if !alive() { return Err(Error::invalid("Minecraft closed before the test was finished")); }
        ctx.add_item();
    }
    ctx.stage("Closing Minecraft", 0, 0);
    Running::ask_to_close(paths, p.id)?;
    let t = Instant::now();
    while alive() {
        if t.elapsed() > Duration::from_secs(60) { return Err(quit(Error::invalid("Minecraft did not close by itself, so the recording is incomplete"))); }
        ctx.cancel.sleep(Duration::from_millis(300)).map_err(quit)?;
    }
    Ok(from)
}

/// Read the recording with the Java that made it and store the result.
#[allow(clippy::too_many_arguments)]
pub fn finish(paths: &Paths, p: &Profile, s: &Setup, prep: &Prepared, java: &Path, from: f64, renderer: String, mods: usize) -> Result<Run> {
    use std::os::windows::process::CommandExt;
    if !prep.recording.is_file() { return Err(Error::invalid("Java wrote no recording, so there is nothing to evaluate")); }
    let out = Command::new(java).args(["--add-modules", "jdk.jfr", "-m", "jdk.jfr/jdk.jfr.internal.tool.Main", "print", "--json", "--events", EVENT]).arg(&prep.recording).stdin(Stdio::null()).creation_flags(0x0800_0000).output().map_err(|e| Error::io("The recording could not be read", e))?;
    let all = parse_recording(&out.stdout)?;
    let fps: Vec<u32> = all.iter().filter(|(t, _)| *t >= from && *t < from + s.seconds as f64).map(|x| x.1).collect();
    if fps.len() < (s.seconds / 2) as usize { return Err(Error::Invalid(format!("Only {} of {} seconds were recorded, which is too little for a result", fps.len(), s.seconds))); }
    let r = Run { id: Uuid::new_v4(), at: now_unix(), setup: s.clone(), game_version: p.game_version.clone(), loader: p.loader.label(), renderer, mods, memory_mb: p.memory_mb, fps, frames: None };
    add(paths, p, r.clone())?;
    Ok(r)
}

/// Output of `jfr print --json`: pairs of Unix time and frames per second.
pub fn parse_recording(json: &[u8]) -> Result<Vec<(f64, u32)>> {
    let v: serde_json::Value = serde_json::from_slice(json).map_err(|_| Error::invalid("The recording could not be read"))?;
    let time = |s: &str| time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok().map(|t| t.unix_timestamp_nanos() as f64 / 1e9);
    Ok(v["recording"]["events"].as_array().into_iter().flatten().filter(|e| e["type"] == EVENT).filter_map(|e| Some((time(e["values"]["startTime"].as_str()?)?, u32::try_from(e["values"]["fps"].as_i64()?).ok()?))).collect())
}

/// A CSV file recorded with PresentMon 1 or 2: one line per frame.
pub fn parse_presentmon(csv: &str) -> Result<Frames> {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().unwrap_or("").trim_start_matches('\u{feff}').split(',').map(str::trim).collect();
    let col = ["MsBetweenPresents", "msBetweenPresents", "FrameTime", "MsBetweenAppStart"].iter().find_map(|n| head.iter().position(|h| h == n)).ok_or_else(|| Error::invalid("This is not a PresentMon recording: it has no column with frame times"))?;
    let app = ["Application", "ProcessName"].iter().find_map(|n| head.iter().position(|h| h == n));
    let mut ms: Vec<f64> = lines.filter_map(|l| {
        let c: Vec<&str> = l.split(',').collect();
        // A recording of the whole system also contains other programs.
        if let Some(a) = app { if !c.get(a)?.to_ascii_lowercase().contains("java") { return None; } }
        c.get(col)?.trim().parse::<f64>().ok().filter(|m| m.is_finite() && *m > 0.0)
    }).collect();
    if ms.len() < 100 { return Err(Error::invalid("The recording has too few frames of Minecraft (java or javaw) for a result")); }
    ms.sort_by(f64::total_cmp);
    let at = |q: f64| ms[((ms.len() as f64 * q).ceil() as usize).clamp(1, ms.len()) - 1];
    Ok(Frames { count: ms.len() as u64, average_fps: 1000.0 * ms.len() as f64 / ms.iter().sum::<f64>(), median_ms: at(0.5), p95_ms: at(0.95), p99_ms: at(0.99) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recordings_are_read() {
        let j = r#"{"recording":{"events":[{"type":"minecraft.ClientFps","values":{"startTime":"2026-12-15T12:00:01.250000000+01:00","fps":144}},{"type":"jdk.Other","values":{}},{"type":"minecraft.ClientFps","values":{"startTime":"2026-12-15T12:00:02+01:00","fps":-1}}]}}"#;
        let r: Vec<(i64, u32)> = parse_recording(j.as_bytes()).unwrap().iter().map(|x| ((x.0 * 1000.0).round() as i64, x.1)).collect();
        assert_eq!(r, [(1_797_332_401_250, 144)], "the negative value is dropped");
        assert!(parse_recording(b"Error").is_err());
    }
    #[test]
    fn frame_times_and_percentiles() {
        let mut t = "Application,ProcessID,MsBetweenPresents\n".to_owned();
        for n in 1..=200 { t += &format!("javaw.exe,1,{}\nchrome.exe,2,500\n", if n > 196 { 40.0 } else { 10.0 }); }
        let f = parse_presentmon(&t).unwrap();
        assert_eq!((f.count, f.median_ms, f.p95_ms, f.p99_ms), (200, 10.0, 10.0, 40.0));
        assert!((f.average_fps - 94.33).abs() < 0.1);
        assert!(parse_presentmon("a,b\n1,2").is_err() && parse_presentmon("FrameTime\n1\n2").is_err());
    }
    #[test]
    fn only_equal_setups_compare() {
        let s = Setup { world: "A".into(), render_distance: 12, window: (1280, 720), seconds: 60 };
        let a = Run { id: Uuid::nil(), at: 0, setup: s.clone(), game_version: "26.4".into(), loader: String::new(), renderer: String::new(), mods: 0, memory_mb: 1, fps: (1..=100).collect(), frames: None };
        let b = Run { setup: Setup { render_distance: 8, ..s }, ..a.clone() };
        assert_eq!((a.differences(&a).len(), a.differences(&b)), (0, vec!["view distance"]));
        assert_eq!((a.average(), a.slow_seconds(), a.lowest()), (50.5, 6, 1));
    }
}
