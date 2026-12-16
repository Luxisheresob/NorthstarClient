//! Which shader pack Iris uses. Iris keeps that in `config/iris.properties`, one pack at a time.
use crate::error::{Error, Result};
use crate::paths::{Paths, atomic_write, backup_file};
use crate::profile::Profile;
use std::fs;
use std::path::PathBuf;

/// Iris on Modrinth. Minecraft can't use shader packs without it.
pub const IRIS: &str = "iris";

pub fn file(paths: &Paths, p: &Profile) -> PathBuf { p.game_dir(paths).join("config").join("iris.properties") }

/// The pack that is switched on, or `None` when shaders are off.
pub fn active(paths: &Paths, p: &Profile) -> Option<String> {
    let t = fs::read_to_string(file(paths, p)).ok()?;
    if get(&t, "enableShaders").as_deref() == Some("false") { return None; }
    get(&t, "shaderPack").filter(|s| !s.is_empty() && s != "(internal)")
}

/// Choose a pack, or switch shaders off. Other lines of the file stay as they are.
pub fn set(paths: &Paths, p: &Profile, pack: Option<&str>) -> Result<()> {
    if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft first. It would overwrite this change.")); }
    let f = file(paths, p);
    let mut t = fs::read_to_string(&f).unwrap_or_default();
    if f.is_file() { backup_file(&f, &p.backups(paths))?; }
    put(&mut t, "enableShaders", if pack.is_some() { "true" } else { "false" });
    if let Some(n) = pack { crate::paths::check_file_name(n)?; put(&mut t, "shaderPack", n); }
    atomic_write(&f, t.as_bytes())
}

fn split(l: &str) -> Option<(&str, &str)> { let l = l.trim_start(); if l.starts_with(['#', '!']) { None } else { l.split_once('=').map(|(k, v)| (k.trim(), v.trim_start())) } }
fn get(t: &str, key: &str) -> Option<String> { t.lines().rev().filter_map(split).find(|(k, _)| *k == key).map(|(_, v)| unescape(v)) }
fn put(t: &mut String, key: &str, v: &str) {
    let line = format!("{key}={}", escape(v));
    let mut done = false;
    let mut out: Vec<String> = t.lines().map(|l| if split(l).is_some_and(|(k, _)| k == key) { done = true; line.clone() } else { l.to_owned() }).collect();
    if !done { out.push(line); }
    *t = out.join("\n") + "\n";
}
/// The escapes of Java's `.properties` format.
fn escape(v: &str) -> String {
    let mut o = String::new();
    for c in v.chars() {
        match c { '\\' | '=' | ':' | '#' | '!' => { o.push('\\'); o.push(c); } c if c.is_ascii() => o.push(c), c => { let mut b = [0u16; 2]; for u in c.encode_utf16(&mut b) { o += &format!("\\u{u:04X}"); } } }
    }
    o
}
fn unescape(v: &str) -> String {
    let mut units: Vec<u16> = vec![];
    let mut it = v.chars();
    while let Some(c) = it.next() {
        let c = if c != '\\' { c } else {
            match it.next() {
                Some('u') => { let h: String = it.by_ref().take(4).collect(); if let Ok(n) = u16::from_str_radix(&h, 16) { units.push(n); } continue; }
                Some('t') => '\t', Some('n') => '\n', Some(x) => x, None => break,
            }
        };
        let mut b = [0u16; 2];
        units.extend_from_slice(c.encode_utf16(&mut b));
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_properties_round_trip() {
        let mut t = "#Iris\nmaxShadowRenderDistance=32\nshaderPack=Old.zip\n".to_owned();
        put(&mut t, "shaderPack", "Löwe: v1 = #2.zip");
        put(&mut t, "enableShaders", "true");
        assert_eq!(get(&t, "shaderPack").as_deref(), Some("Löwe: v1 = #2.zip"));
        assert!(t.starts_with("#Iris\nmaxShadowRenderDistance=32\nshaderPack=L\\u00F6we\\: v1 \\= \\#2.zip\nenableShaders=true"), "{t}");
    }
}
