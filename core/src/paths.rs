//! Every location NorthstarClient reads or writes, plus path validation and crash-safe file writes.
use crate::error::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

/// Root of all launcher data. Defaults to `%LOCALAPPDATA%\Northstar`.
#[derive(Debug, Clone)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    /// `NORTHSTAR_DATA_DIR` overrides the default location (used for portable setups and tests).
    pub fn discover() -> Result<Self> {
        let root = match std::env::var_os("NORTHSTAR_DATA_DIR") {
            Some(p) if !p.is_empty() => PathBuf::from(p),
            _ => PathBuf::from(
                std::env::var_os("LOCALAPPDATA")
                    .ok_or_else(|| Error::Setup("Windows did not report a local app data folder".into()))?,
            )
            .join("Northstar"),
        };
        Self::at(root)
    }
    pub fn at(root: PathBuf) -> Result<Self> {
        if !root.is_absolute() {
            return Err(Error::invalid("The data folder must be an absolute path"));
        }
        let p = Paths { root };
        for d in [p.profiles(), p.versions(), p.libraries(), p.assets(), p.runtimes(), p.staging(), p.cache(), p.logs()] {
            fs::create_dir_all(&d).map_err(|e| Error::io(format!("Could not create {}", d.display()), e))?;
        }
        Ok(p)
    }
    pub fn settings(&self) -> PathBuf { self.root.join("settings.json") }
    pub fn accounts(&self) -> PathBuf { self.root.join("accounts.json") }
    pub fn profiles(&self) -> PathBuf { self.root.join("profiles") }
    pub fn profile(&self, id: Uuid) -> PathBuf { self.profiles().join(id.to_string()) }
    /// Immutable game files shared between profiles. No player data lives here.
    pub fn shared(&self) -> PathBuf { self.root.join("shared") }
    pub fn versions(&self) -> PathBuf { self.shared().join("versions") }
    pub fn libraries(&self) -> PathBuf { self.shared().join("libraries") }
    pub fn assets(&self) -> PathBuf { self.shared().join("assets") }
    pub fn runtimes(&self) -> PathBuf { self.root.join("runtimes") }
    pub fn staging(&self) -> PathBuf { self.root.join("staging") }
    pub fn cache(&self) -> PathBuf { self.root.join("cache") }
    pub fn logs(&self) -> PathBuf { self.root.join("logs") }
    pub fn removed(&self) -> PathBuf { self.root.join("removed") }

    /// A fresh staging folder on the same drive as the data, so finished files can be moved in one step.
    pub fn new_staging(&self) -> Result<Staging> {
        let dir = self.staging().join(Uuid::new_v4().to_string());
        fs::create_dir_all(&dir).map_err(|e| Error::io("Could not create a staging folder", e))?;
        Ok(Staging { dir })
    }
    /// Remove leftovers from interrupted installs. Call once at start-up.
    pub fn clear_staging(&self) {
        if let Ok(rd) = fs::read_dir(self.staging()) {
            for e in rd.flatten() {
                let p = e.path();
                let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
            }
        }
    }
}

/// Deleted when dropped, so a failed or cancelled install never leaves half-finished files around.
pub struct Staging {
    pub dir: PathBuf,
}
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2",
    "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A single path segment that is safe on Windows: no separators, streams, device names or trailing dots.
pub fn check_file_name(name: &str) -> Result<&str> {
    let bad = |why: &str| Err(Error::Blocked(format!("“{}” is not a safe file name ({why})", name.escape_debug())));
    if name.is_empty() || name == "." || name == ".." {
        return bad("empty or a folder reference");
    }
    if name.len() > 200 {
        return bad("too long");
    }
    if name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return bad("contains reserved characters");
    }
    if name.ends_with(['.', ' ']) {
        return bad("ends with a dot or space");
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        return bad("reserved by Windows");
    }
    Ok(name)
}

/// Turn an untrusted relative path (archive entry, pack manifest) into a safe one, or refuse it.
pub fn safe_relative(raw: &str) -> Result<PathBuf> {
    let unified = raw.replace('\\', "/");
    if unified.starts_with('/') || unified.is_empty() {
        return Err(Error::Blocked(format!("“{}” points outside its folder", raw.escape_debug())));
    }
    let mut out = PathBuf::new();
    for seg in unified.trim_end_matches('/').split('/') {
        if seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(Error::Blocked(format!("“{}” points outside its folder", raw.escape_debug())));
        }
        out.push(check_file_name(seg)?);
    }
    if out.as_os_str().is_empty() || out.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(Error::Blocked(format!("“{}” is not a usable path", raw.escape_debug())));
    }
    Ok(out)
}

/// Join an untrusted relative path to a base, refusing to follow links that leave the base.
pub fn join_inside(base: &Path, raw: &str) -> Result<PathBuf> {
    let joined = base.join(safe_relative(raw)?);
    // The nearest existing parent must still resolve inside the base (a junction could redirect it).
    if let Ok(real_base) = base.canonicalize() {
        let mut probe = joined.as_path();
        while let Some(parent) = probe.parent() {
            if let Ok(real) = probe.canonicalize() {
                if !real.starts_with(&real_base) {
                    return Err(Error::Blocked(format!("“{raw}” is redirected outside its folder by a link")));
                }
                break;
            }
            probe = parent;
        }
    }
    Ok(joined)
}

/// Write via a temporary file and rename, so readers see the old or the new content, never a mix.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let ctx = || format!("Could not save {}", path.display());
    let parent = path.parent().ok_or_else(|| Error::invalid("No parent folder"))?;
    fs::create_dir_all(parent).map_err(|e| Error::io(ctx(), e))?;
    let tmp = parent.join(format!(".{}.tmp", Uuid::new_v4().simple()));
    let res = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res.map_err(|e| Error::io(ctx(), e))
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    atomic_write(path, &serde_json::to_vec_pretty(value)?)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let b = fs::read(path).map_err(|e| Error::io(format!("Could not read {}", path.display()), e))?;
    serde_json::from_slice(&b).map_err(|e| Error::Invalid(format!("{} is damaged ({e})", path.display())))
}

/// Marks a file that only the signed-in Windows user can read. Older files are plain JSON.
const SEALED: &[u8] = b"NorthstarClient encrypted file 1\n";
/// Like `write_json`, but encrypted by Windows for this user.
pub fn write_private<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    atomic_write(path, &[SEALED, &crate::sys::seal(&serde_json::to_vec(value)?)?].concat())
}
pub fn read_private<T: DeserializeOwned + Serialize>(path: &Path) -> Result<T> {
    let b = fs::read(path).map_err(|e| Error::io(format!("Could not read {}", path.display()), e))?;
    let damaged = |e: serde_json::Error| Error::Invalid(format!("{} is damaged ({e})", path.display()));
    if let Some(s) = b.strip_prefix(SEALED) { return serde_json::from_slice(&crate::sys::unseal(s)?).map_err(damaged); }
    let v = serde_json::from_slice(&b).map_err(damaged)?;
    // An older plain file is encrypted right away. If that fails, the plain one still works.
    let _ = write_private(path, &v);
    Ok(v)
}

/// Read a JSON file; if it is damaged, keep a copy next to it and use defaults instead of failing.
pub fn read_json_or_recover<T: DeserializeOwned + Default>(path: &Path) -> (T, Option<String>) { or_recover(path, read_json) }
pub fn read_private_or_recover<T: DeserializeOwned + Serialize + Default>(path: &Path) -> (T, Option<String>) { or_recover(path, read_private) }
fn or_recover<T: Default>(path: &Path, read: impl Fn(&Path) -> Result<T>) -> (T, Option<String>) {    if !path.exists() {
        return (T::default(), None);
    }
    match read(path) {
        Ok(v) => (v, None),
        Err(e) => {
            let keep = path.with_extension(format!("damaged-{}.json", now_unix()));
            let _ = fs::copy(path, &keep);
            (T::default(), Some(format!("{e}. Defaults were loaded and the old file was kept as {}.", keep.display())))
        }
    }
}

pub fn now_unix() -> i64 {
    time::OffsetDateTime::now_utc().unix_timestamp()
}

/// Copy a file into a timestamped backup folder before changing it. Keeps the newest 20.
pub fn backup_file(file: &Path, backup_root: &Path) -> Result<Option<PathBuf>> {
    if !file.is_file() {
        return Ok(None);
    }
    fs::create_dir_all(backup_root).map_err(|e| Error::io("Could not create the backup folder", e))?;
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let nanos = time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
    let dest = backup_root.join(format!("{nanos}-{name}"));
    fs::copy(file, &dest).map_err(|e| Error::io("Could not create a backup", e))?;
    let suffix = format!("-{name}");
    let mut old: Vec<_> = fs::read_dir(backup_root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(&suffix)))
        .collect();
    old.sort();
    while old.len() > 20 {
        let _ = fs::remove_file(old.remove(0));
    }
    Ok(Some(dest))
}

/// Copy a folder tree. Links are skipped so a copy can never pull in files from elsewhere.
pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let ctx = |p: &Path| format!("Could not copy {}", p.display());
    fs::create_dir_all(to).map_err(|e| Error::io(ctx(to), e))?;
    for e in fs::read_dir(from).map_err(|e| Error::io(ctx(from), e))? {
        let e = e.map_err(|e| Error::io(ctx(from), e))?;
        let t = e.file_type().map_err(|e| Error::io(ctx(from), e))?;
        let dest = to.join(e.file_name());
        if t.is_symlink() {
            continue;
        } else if t.is_dir() {
            copy_tree(&e.path(), &dest)?;
        } else {
            fs::copy(e.path(), &dest).map_err(|x| Error::io(ctx(&e.path()), x))?;
        }
    }
    Ok(())
}
