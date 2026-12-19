//! Turns an installed profile into a running game, and watches it until it exits.
use crate::archive;
use crate::error::{Error, Result};
use crate::install::Installed;
use crate::mojang::{Env, expand};
use crate::net::Service;
use crate::paths::{Paths, join_inside, now_unix, read_json, write_json};
use crate::profile::Profile;
use crate::redact::redact;
use crate::settings::{clamp_memory, validate_jvm_args};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use uuid::Uuid;

/// Who is playing. Only a verified Microsoft session can be constructed outside of smoke tests.
#[derive(Clone)]
pub struct Session { pub name: String, pub uuid: String, pub access_token: String, pub xuid: String, pub(crate) demo: bool }
impl Session {
    #[cfg(feature = "smoke-test")]
    pub fn demo_for_smoke_test() -> Self { Session { name: "SmokeTest".into(), uuid: Uuid::nil().simple().to_string(), access_token: "0".into(), xuid: String::new(), demo: true } }
}

pub struct LaunchSpec { pub program: PathBuf, pub args: Vec<String>, pub cwd: PathBuf, pub natives: PathBuf, /// Handed to the game only. Never shown or logged.
    pub env: Vec<(String, String)>, /// Close the process to other programs as soon as it runs.
    pub keep_out: bool }
impl LaunchSpec {
    /// Safe to show or log.
    pub fn display(&self) -> String { redact(&format!("{} {}", self.program.display(), self.args.join(" "))) }
}

/// Heap options are set by the memory slider, so version defaults for them are dropped.
fn useful_default(a: &str) -> bool { !["MaxRAMPercentage", "ErgoHeapSizeLimit", "AlwaysPreTouch", "InitialRAMPercentage"].iter().any(|k| a.contains(k)) && !a.starts_with("-Xm") }

/// Where a game goes right after its start, instead of the title screen: a world by its folder name, or a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place { World(String), Server(String) }
impl Place {
    /// As the game reports it. It ends up in a command line, so anything but a plain name or address is left out.
    pub fn read(v: &serde_json::Value) -> Option<Self> {
        let plain = |s: &&str| !s.is_empty() && s.len() <= 255 && !s.starts_with('-');
        let world = v["world"].as_str().filter(plain).filter(|s| *s != "." && *s != ".." && !s.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c)));
        let server = v["server"].as_str().filter(plain).filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b".-_:[]".contains(&b)));
        world.map(|w| Place::World(w.into())).or(server.map(|s| Place::Server(s.into())))
    }
}

/// Additions for a single start, used by the benchmark, the in-game screen and a restart.
#[derive(Clone, Debug, Default)]
pub struct Extra { pub jvm: Vec<String>, pub enter: Option<Place>, pub window: Option<(u32, u32)>, /// Refuse code from other programs.
    pub keep_out: bool }

pub fn build_spec(paths: &Paths, p: &Profile, inst: &Installed, java: &Path, s: &Session, client_id: &str) -> Result<LaunchSpec> { build_spec_with(paths, p, inst, java, s, client_id, &Extra::default()) }
pub fn build_spec_with(paths: &Paths, p: &Profile, inst: &Installed, java: &Path, s: &Session, client_id: &str, extra: &Extra) -> Result<LaunchSpec> {
    let mut p = p.clone();
    if let Some(w) = extra.window { (p.window, p.fullscreen) = (w, false); }
    let p = &p;
    let mut env = Env::current();
    if let Some(e) = &extra.enter {
        let (feature, key, what) = match e { Place::World(_) => ("is_quick_play_singleplayer", "quickPlaySingleplayer", "open a world"), Place::Server(_) => ("is_quick_play_multiplayer", "quickPlayMultiplayer", "join a server") };
        env.features.push(feature);
        if !inst.version.arguments.as_ref().is_some_and(|a| expand(&a.game, &env).iter().any(|x| x.contains(key))) { return Err(Error::Invalid(format!("This Minecraft version can't {what} directly"))); }
    }
    if !p.fullscreen { env.features.push("has_custom_resolution"); }
    if s.demo { env.features.push("is_demo_user"); }
    let game_dir = p.game_dir(paths);
    let natives = p.dir(paths).join("natives");
    let assets_root = if inst.assets.r#virtual || inst.assets.map_to_resources { paths.assets().join("virtual").join(&inst.asset_index_id) } else { paths.assets() };

    let mut cp: Vec<String> = inst.libs.iter().filter(|l| l.unpack.is_none()).map(|l| paths.libraries().join(&l.rel).to_string_lossy().into_owned()).collect();
    cp.push(inst.client_jar.to_string_lossy().into_owned());

    let value = |k: &str| -> Option<String> {
        Some(match k {
            "auth_player_name" => s.name.clone(),
            "auth_uuid" => s.uuid.clone(),
            "auth_access_token" => s.access_token.clone(),
            "auth_session" => format!("token:{}:{}", s.access_token, s.uuid),
            "auth_xuid" => s.xuid.clone(),
            "clientid" => client_id.to_owned(),
            "user_type" => "msa".into(),
            "user_properties" => "{}".into(),
            "version_name" => inst.version.id.clone(),
            "version_type" => "NorthstarClient".into(),
            "game_directory" => game_dir.to_string_lossy().into_owned(),
            "assets_root" => paths.assets().to_string_lossy().into_owned(),
            "game_assets" => assets_root.to_string_lossy().into_owned(),
            "assets_index_name" => inst.asset_index_id.clone(),
            "natives_directory" => natives.to_string_lossy().into_owned(),
            "launcher_name" => "NorthstarClient".into(),
            "launcher_version" => crate::VERSION.into(),
            "classpath" => cp.join(";"),
            "library_directory" => paths.libraries().to_string_lossy().into_owned(),
            "classpath_separator" => ";".into(),
            "resolution_width" => p.window.0.to_string(),
            "resolution_height" => p.window.1.to_string(),
            "quickPlaySingleplayer" => match &extra.enter { Some(Place::World(w)) => w.clone(), _ => return None },
            "quickPlayMultiplayer" => match &extra.enter { Some(Place::Server(s)) => s.clone(), _ => return None },
            _ => return None,
        })
    };
    let fill = |a: String| -> Result<String> {
        let mut out = String::new();
        let mut rest = a.as_str();
        while let Some(i) = rest.find("${") {
            let end = rest[i..].find('}').ok_or_else(|| Error::invalid("The version file has a malformed argument"))? + i;
            out.push_str(&rest[..i]);
            let key = &rest[i + 2..end];
            out.push_str(&value(key).ok_or_else(|| Error::Invalid(format!("This version needs “{key}”, which NorthstarClient does not know yet")))?);
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    };

    let mem = clamp_memory(p.memory_mb, crate::sys::total_memory_mb());
    let mut args = vec![format!("-Xmx{mem}M"), format!("-Xms{}M", mem.min(1024))];
    let custom = validate_jvm_args(&p.jvm_args)?;
    let defaults = inst.version.arguments.as_ref().map(|a| expand(&a.default_user_jvm, &env)).unwrap_or_default();
    args.extend(if custom.is_empty() { defaults.into_iter().filter(|a| useful_default(a)).collect() } else { custom });
    args.extend(extra.jvm.iter().cloned());
    // Java's own door for loading agents into a running game.
    if extra.keep_out { args.push("-XX:+DisableAttachMechanism".into()); }
    if let Some((arg, file)) = &inst.log_config { args.push(arg.replace("${path}", &file.to_string_lossy())); }

    let a = inst.version.arguments.as_ref();
    let jvm = a.map(|a| expand(&a.jvm, &env)).filter(|j| !j.is_empty());
    let has_cp = jvm.as_ref().is_some_and(|j| j.iter().any(|x| x == "-cp"));
    for x in jvm.unwrap_or_default() { args.push(fill(x)?); }
    if !has_cp {
        // Versions before 1.13 leave the JVM arguments to the launcher.
        for x in ["-Djava.library.path=${natives_directory}", "-Dminecraft.launcher.brand=${launcher_name}", "-Dminecraft.launcher.version=${launcher_version}", "-cp", "${classpath}"] { args.push(fill(x.into())?); }
    }
    args.push(inst.version.main_class.clone());
    if let Some(old) = &inst.version.minecraft_arguments {
        for x in old.split_whitespace() { args.push(fill(x.into())?); }
        if s.demo { args.push("--demo".into()); }
        if !p.fullscreen { args.extend(["--width".into(), p.window.0.to_string(), "--height".into(), p.window.1.to_string()]); }
    }
    if let Some(a) = a { for x in expand(&a.game, &env) { args.push(fill(x)?); } }
    if p.fullscreen { args.push("--fullscreen".into()); }
    Ok(LaunchSpec { program: java.to_path_buf(), args, cwd: game_dir, natives, env: vec![], keep_out: extra.keep_out })
}

/// Unpack DLLs and lay out old-style assets.
pub fn prepare(paths: &Paths, inst: &Installed, spec: &LaunchSpec) -> Result<()> {
    let _ = fs::remove_dir_all(&spec.natives);
    for d in [&spec.natives, &spec.cwd] { fs::create_dir_all(d).map_err(|e| Error::io("Could not prepare the game folder", e))?; }
    for d in ["java", "jna", "lwjgl", "netty"] { let _ = fs::create_dir_all(spec.natives.join(d)); }
    for l in &inst.libs {
        let Some(exclude) = &l.unpack else { continue };
        archive::extract(&paths.libraries().join(&l.rel), &spec.natives, &archive::Limits::pack(), |n| !exclude.iter().any(|e| n.starts_with(e.as_str())) && n.to_ascii_lowercase().ends_with(".dll"))?;
    }
    if inst.assets.r#virtual || inst.assets.map_to_resources {
        let base = if inst.assets.map_to_resources { spec.cwd.join("resources") } else { paths.assets().join("virtual").join(&inst.asset_index_id) };
        for (name, o) in &inst.assets.objects {
            let dest = join_inside(&base, name)?;
            if fs::metadata(&dest).is_ok_and(|m| m.len() == o.size) { continue; }
            if let Some(d) = dest.parent() { fs::create_dir_all(d).map_err(|e| Error::io("Could not lay out assets", e))?; }
            fs::copy(paths.assets().join("objects").join(&o.hash[..2]).join(&o.hash), &dest).map_err(|e| Error::io("Could not lay out assets", e))?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Lock { pid: u32, created: u64 }
fn lock_file(paths: &Paths, id: Uuid) -> PathBuf { paths.profile(id).join("running.json") }

/// The game process of a profile, also when it was started before the launcher was reopened.
pub fn running_pid(paths: &Paths, id: Uuid) -> Option<u32> {
    let l: Lock = read_json(&lock_file(paths, id)).ok()?;
    let s = crate::sys::sample_process(l.pid)?;
    (s.created == l.created && crate::sys::process_is_java(l.pid)).then_some(l.pid)
}

pub struct Running { child: Child, /// Why the game could not be closed to other programs, if that was asked for.
    pub open: Option<Error>, pub pid: u32, profile: Uuid, output: PathBuf, pub started: i64 }

pub fn output_file(paths: &Paths, id: Uuid) -> PathBuf { paths.profile(id).join("last-output.log") }

pub fn start(paths: &Paths, p: &Profile, spec: &LaunchSpec) -> Result<Running> {
    if running_pid(paths, p.id).is_some() { return Err(Error::invalid("This profile is already running")); }
    let output = output_file(paths, p.id);
    let out = fs::File::create(&output).map_err(|e| Error::io("Could not create the output log", e))?;
    let err = out.try_clone().map_err(|e| Error::io("Could not create the output log", e))?;
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args).current_dir(&spec.cwd).stdin(Stdio::null()).stdout(out).stderr(err);
    // These would inject options into the game behind the player's back.
    for k in ["JAVA_TOOL_OPTIONS", "_JAVA_OPTIONS", "JDK_JAVA_OPTIONS", "CLASSPATH", crate::ipc::ENV_PIPE, crate::ipc::ENV_KEY] { cmd.env_remove(k); }
    cmd.envs(spec.env.iter().map(|(k, v)| (k, v)));
    let child = cmd.spawn().map_err(|e| Error::io("Java could not be started", e))?;
    let open = if spec.keep_out { crate::sys::keep_out(&child).err() } else { None };
    let pid = child.id();
    let created = crate::sys::sample_process(pid).map(|s| s.created).unwrap_or(0);
    let _ = write_json(&lock_file(paths, p.id), &Lock { pid, created });
    Ok(Running { child, open, pid, profile: p.id, output, started: now_unix() })
}

#[derive(Clone, Debug)]
pub struct Exit { pub code: i32, pub seconds: u64, pub crash_report: Option<PathBuf> }
impl Exit { pub fn crashed(&self) -> bool { self.code != 0 || self.crash_report.is_some() } }

impl Running {
    /// Blocks until the game closes, then looks for a crash report written during this session.
    pub fn wait(mut self, paths: &Paths, game_dir: &Path) -> Exit {
        let code = self.child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
        let _ = fs::remove_file(lock_file(paths, self.profile));
        // Very old versions print the session token; never keep it.
        if let Ok(b) = fs::read(&self.output) { let _ = fs::write(&self.output, redact(&String::from_utf8_lossy(&b))); }
        let crash_report = fs::read_dir(game_dir.join("crash-reports")).into_iter().flatten().flatten()
            .filter_map(|e| { let t = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64; (t >= self.started).then(|| (t, e.path())) })
            .max().map(|x| x.1);
        Exit { code, seconds: (now_unix() - self.started).max(0) as u64, crash_report }
    }
    /// Like clicking the window's close button: the game saves and ends by itself.
    pub fn ask_to_close(paths: &Paths, id: Uuid) -> Result<()> {
        let pid = running_pid(paths, id).ok_or_else(|| Error::invalid("The game is not running"))?;
        if crate::sys::close_windows(pid) > 0 { Ok(()) } else { Err(Error::Io("Windows could not ask the game to close".into())) }
    }
    /// Ask Windows to end the game process. Only used when the player presses “Force close”.
    pub fn kill_pid(paths: &Paths, id: Uuid) -> Result<()> {
        let pid = running_pid(paths, id).ok_or_else(|| Error::invalid("The game is not running"))?;
        use std::os::windows::process::CommandExt;
        let ok = Command::new(crate::sys::windows_tool("taskkill.exe")).args(["/PID", &pid.to_string(), "/F"]).creation_flags(0x0800_0000).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
        if ok { Ok(()) } else { Err(Error::Io("Windows could not close the game".into())) }
    }
}

/// Services a launch may contact, for the privacy page.
pub const LAUNCH_SERVICES: [Service; 3] = [Service::Mojang, Service::Loaders, Service::Microsoft];
