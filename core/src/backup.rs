//! Full copies of a profile in one ZIP file. Restoring always creates a new profile, so it can't overwrite anything.
use crate::archive::{self, Limits};
use crate::content::Manifest;
use crate::error::{Error, Result};
use crate::jobs::JobCtx;
use crate::paths::{Paths, check_file_name, now_unix, read_json, write_json};
use crate::profile::{self, Profile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const INFO: &str = "northstar-backup.json";
const DIRS: [&str; 4] = ["mods", "config", "resourcepacks", "shaderpacks"];
const FILES: [&str; 2] = ["options.txt", "servers.dat"];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info { pub format: u32, pub profile: Uuid, pub name: String, pub game_version: String, pub loader: String, pub created: i64, pub worlds: bool }
#[derive(Clone, Debug)]
pub struct Found { pub file: PathBuf, pub size: u64, pub info: Info }

pub fn folder(paths: &Paths) -> PathBuf { paths.root.join("backups") }
fn limits() -> Limits { Limits { entries: 500_000, total: 200 << 30, file: 16 << 30, ratio: 2000 } }

fn files_below(d: &Path, rel: &str, out: &mut Vec<(PathBuf, String)>) -> Result<()> {
    for e in fs::read_dir(d).map_err(|e| Error::io("Could not read a profile folder", e))?.flatten() {
        let name = format!("{rel}/{}", e.file_name().to_string_lossy());
        match e.file_type() { Ok(t) if t.is_dir() => files_below(&e.path(), &name, out)?, Ok(t) if t.is_file() && e.file_name() != "session.lock" => out.push((e.path(), name)), _ => {} }
    }
    Ok(())
}

/// Screenshots, logs and game files are left out: the first are yours to keep, the others are downloaded again.
pub fn create(paths: &Paths, p: &Profile, worlds: bool, ctx: &JobCtx) -> Result<PathBuf> {
    if worlds && crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft first, so that the worlds are complete.")); }
    ctx.stage("Collecting files", 0, 0);
    let game = p.game_dir(paths);
    let mut list = vec![];
    for d in DIRS.iter().chain(worlds.then_some(&"saves")) { if game.join(d).is_dir() { files_below(&game.join(d), &format!("game/{d}"), &mut list)?; } }
    for f in FILES { if game.join(f).is_file() { list.push((game.join(f), format!("game/{f}"))); } }
    for f in ["profile.json", "content.json"] { if p.dir(paths).join(f).is_file() { list.push((p.dir(paths).join(f), f.into())); } }
    let total: u64 = list.iter().filter_map(|f| fs::metadata(&f.0).ok()).map(|m| m.len()).sum();
    crate::install::need_space(&paths.root, total)?;
    let io = |e| Error::io("Could not write the backup", e);
    fs::create_dir_all(folder(paths)).map_err(io)?;
    let safe: String = p.name.chars().map(|c| if c.is_alphanumeric() || " -_()".contains(c) { c } else { '_' }).collect();
    let dest = folder(paths).join(format!("{} {}.zip", safe.trim(), time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000));
    let tmp = dest.with_extension("part");
    let res = (|| {
        let mut z = zip::ZipWriter::new(fs::File::create(&tmp).map_err(io)?);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file(INFO, opt)?;
        z.write_all(&serde_json::to_vec_pretty(&Info { format: 1, profile: p.id, name: p.name.clone(), game_version: p.game_version.clone(), loader: p.loader.label(), created: now_unix(), worlds })?).map_err(io)?;
        ctx.stage("Saving the backup", total, list.len() as u64);
        for (f, name) in &list {
            ctx.check()?;
            let n = fs::metadata(f).map(|m| m.len()).unwrap_or(0);
            z.start_file(name.as_str(), opt.large_file(n > 3 << 30))?;
            std::io::copy(&mut fs::File::open(f).map_err(io)?, &mut z).map_err(io)?;
            ctx.add_bytes(n);
            ctx.add_item();
        }
        z.finish()?.sync_all().map_err(io)?;
        fs::rename(&tmp, &dest).map_err(io)
    })();
    if res.is_err() { let _ = fs::remove_file(&tmp); }
    res.map(|_| dest)
}

pub fn inspect(file: &Path) -> Result<Info> {
    let i: Info = serde_json::from_str(&archive::read_text(file, INFO, 64 << 10).map_err(|_| Error::invalid("This is not a NorthstarClient backup"))?)?;
    if i.format != 1 { return Err(Error::invalid("This backup was made by a newer version of NorthstarClient")); }
    Ok(i)
}
/// Backups in NorthstarClient's own folder, newest first.
pub fn list(paths: &Paths) -> Vec<Found> {
    let mut v: Vec<Found> = fs::read_dir(folder(paths)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "zip")).filter_map(|f| Some(Found { size: fs::metadata(&f).ok()?.len(), info: inspect(&f).ok()?, file: f })).collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.info.created));
    v
}

/// Unpack a backup into a new profile. It appears in the list only when everything went well.
pub fn restore(paths: &Paths, all: &[Profile], file: &Path, ctx: &JobCtx) -> Result<Profile> {
    let info = inspect(file)?;
    ctx.stage("Unpacking the backup", 0, 0);
    let st = paths.new_staging()?;
    let new = st.dir.join("new");
    let ok = |n: &str| !archive::is_program(n) && (matches!(n, "profile.json" | "content.json") || n.strip_prefix("game/").is_some_and(|r| FILES.contains(&r) || DIRS.iter().chain(&["saves"]).any(|d| r.starts_with(&format!("{d}/")))));
    archive::extract(file, &new, &limits(), |n| !ctx.cancel.is_cancelled() && ok(n))?;
    ctx.check()?;
    let mut p: Profile = read_json(&new.join("profile.json"))?;
    check_file_name(&p.game_version)?;
    if !p.loader.version.is_empty() { check_file_name(&p.loader.version)?; }
    if crate::settings::validate_jvm_args(&p.jvm_args).is_err() { p.jvm_args.clear(); }
    if new.join("content.json").is_file() { for i in read_json::<Manifest>(&new.join("content.json"))?.items { check_file_name(&i.file_name)?; } }
    p.id = Uuid::new_v4();
    p.name = profile::unique_name(all, &profile::check_name(&archive::clean(&info.name).chars().take(60).collect::<String>())?);
    (p.custom_dir, p.renderer_trial, p.java) = (None, None, Default::default());
    p.memory_mb = crate::settings::clamp_memory(p.memory_mb, crate::sys::total_memory_mb());
    for d in DIRS { let _ = fs::create_dir_all(new.join("game").join(d)); }
    write_json(&new.join("profile.json"), &p)?;
    fs::rename(&new, p.dir(paths)).map_err(|e| Error::io("Could not finish restoring the backup", e))?;
    Ok(p)
}
