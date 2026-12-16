//! The launcher's own log. Everything passes through redaction before it touches the disk.
use crate::redact::redact;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOG: Mutex<Option<(File, PathBuf)>> = Mutex::new(None);
const MAX: u64 = 2 * 1024 * 1024;

pub fn init(dir: &Path) {
    let path = dir.join("northstar.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX) {
        let _ = fs::rename(&path, dir.join("northstar.previous.log"));
    }
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
        *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some((f, path));
    }
    info(format!("NorthstarClient {} started", crate::VERSION));
}

fn write(level: &str, msg: &str) {
    let now = time::OffsetDateTime::now_utc();
    let stamp = now.format(time::macros::format_description!("[year]-[month]-[day] [hour]:[minute]:[second]Z")).unwrap_or_default();
    if let Some((f, _)) = LOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let _ = writeln!(f, "{stamp} {level:5} {}", redact(msg));
    }
}
pub fn info(m: impl AsRef<str>) { write("INFO", m.as_ref()) }
pub fn warn(m: impl AsRef<str>) { write("WARN", m.as_ref()) }
pub fn error(m: impl AsRef<str>) { write("ERROR", m.as_ref()) }
