//! Settings read straight from the config files that mods wrote themselves.
//!
//! Mods have no common interface that a launcher could call without running their code. What does exist is
//! their files: JSON, TOML and .properties have documented formats, and TOML files from common config
//! libraries carry descriptions, ranges and allowed values in comments. NorthstarClient shows exactly those
//! values, with types taken from the file, and never makes up a control. Anything else is linked as a file.
use crate::content::{ContentItem, ContentKind};
use crate::error::{Error, Result};
use crate::paths::{Paths, atomic_write, backup_file};
use crate::profile::Profile;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub enum Val { Bool(bool), Int(i64), Float(f64), Text(String) }
impl Val { pub fn kind(&self) -> &'static str { match self { Val::Bool(_) => "On/off", Val::Int(_) => "Whole number", Val::Float(_) => "Number", Val::Text(_) => "Text" } } }
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub path: Vec<String>, pub value: Val, pub about: String, pub range: Option<(f64, f64)>, pub allowed: Vec<String> }
impl Entry {
    pub fn label(&self) -> String {
        let k = self.path.last().map(String::as_str).unwrap_or("");
        let mut out = String::new();
        for (i, c) in k.chars().enumerate() {
            if c == '_' || c == '-' { out.push(' ') } else if c.is_uppercase() && i > 0 && !out.ends_with(' ') && !out.ends_with(char::is_uppercase) { out.push(' '); out.extend(c.to_lowercase()) } else if i == 0 { out.extend(c.to_uppercase()) } else { out.push(c) }
        }
        out
    }
    pub fn section(&self) -> String { self.path[..self.path.len().saturating_sub(1)].join(" › ") }
    pub fn check(&self, v: &Val) -> Result<()> {
        let n = match v { Val::Int(i) => Some(*i as f64), Val::Float(f) => Some(*f), _ => None };
        if std::mem::discriminant(v) != std::mem::discriminant(&self.value) { return Err(Error::invalid(format!("{} has to be: {}", self.label(), self.value.kind().to_lowercase()))); }
        if let (Some(n), Some((lo, hi))) = (n, self.range) { if n < lo || n > hi { return Err(Error::invalid(format!("{} has to be between {lo} and {hi}", self.label()))); } }
        if n.is_some_and(|n| !n.is_finite()) { return Err(Error::invalid("That is not a usable number")); }
        if let Val::Text(t) = v { if !self.allowed.is_empty() && !self.allowed.contains(t) { return Err(Error::invalid(format!("{} has to be one of: {}", self.label(), self.allowed.join(", ")))); } }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format { Json, Toml, Properties }
#[derive(Clone, Debug)]
pub struct ConfigFile { pub file: PathBuf, pub rel: String, pub owner: Option<String>, pub format: Option<Format>, pub entries: Vec<Entry>, pub problem: Option<String> }

fn json_entries(v: &Value, at: &mut Vec<String>, out: &mut Vec<Entry>) {
    let Value::Object(o) = v else { return };
    for (k, v) in o {
        at.push(k.clone());
        let val = match v { Value::Bool(b) => Some(Val::Bool(*b)), Value::Number(n) => n.as_i64().map(Val::Int).or(n.as_f64().map(Val::Float)), Value::String(s) => Some(Val::Text(s.clone())), _ => None };
        match val { Some(value) => out.push(Entry { path: at.clone(), value, about: String::new(), range: None, allowed: vec![] }), None => json_entries(v, at, out) }
        at.pop();
    }
}
/// Comments above a key: free text, plus the `Range:` and `Allowed Values:` lines written by config libraries.
fn read_comment(c: &str) -> (String, Option<(f64, f64)>, Vec<String>) {
    let (mut about, mut range, mut allowed) = (vec![], None, vec![]);
    for l in c.lines().map(|l| l.trim().trim_start_matches('#').trim()).filter(|l| !l.is_empty()) {
        let low = l.to_ascii_lowercase();
        if let Some(r) = low.strip_prefix("range:") {
            let r = r.trim();
            range = if let Some((a, b)) = r.split_once('~') { a.trim().parse().ok().zip(b.trim().parse().ok()) } else if let Some(a) = r.strip_prefix('>') { a.trim().parse().ok().map(|a| (a, f64::MAX)) } else if let Some(b) = r.strip_prefix('<') { b.trim().parse().ok().map(|b| (f64::MIN, b)) } else { None };
        } else if low.starts_with("allowed values:") { allowed = l[15..].split(',').map(|s| s.trim().to_owned()).collect() } else { about.push(l.to_owned()) }
    }
    (about.join(" "), range, allowed)
}
fn toml_entries(t: &toml_edit::Table, at: &mut Vec<String>, out: &mut Vec<Entry>) {
    for (k, item) in t.iter() {
        at.push(k.to_owned());
        if let Some(v) = item.as_value() {
            let value = v.as_bool().map(Val::Bool).or(v.as_integer().map(Val::Int)).or(v.as_float().map(Val::Float)).or(v.as_str().map(|s| Val::Text(s.into())));
            if let Some(value) = value {
                let c = t.key(k).and_then(|k| k.leaf_decor().prefix()).and_then(|p| p.as_str()).unwrap_or("");
                let (about, range, allowed) = read_comment(c);
                out.push(Entry { path: at.clone(), value, about, range, allowed });
            }
        } else if let Some(t) = item.as_table() { toml_entries(t, at, out); }
        at.pop();
    }
}
fn prop_val(s: &str) -> Val { match s { "true" => Val::Bool(true), "false" => Val::Bool(false), _ => s.parse().map(Val::Int).or(s.parse::<f64>().map(Val::Float)).unwrap_or(Val::Text(s.into())) } }

pub fn parse(format: Format, text: &str) -> Result<Vec<Entry>> {
    let mut out = vec![];
    match format {
        Format::Json => json_entries(&serde_json::from_str(text)?, &mut vec![], &mut out),
        Format::Toml => toml_entries(text.parse::<toml_edit::DocumentMut>().map_err(|e| Error::Invalid(format!("not valid TOML ({})", e.message())))?.as_table(), &mut vec![], &mut out),
        Format::Properties => {
            let mut note = String::new();
            for l in text.lines().map(str::trim) {
                if l.starts_with(['#', '!']) { note.push_str(l); note.push('\n'); continue; }
                if let Some((k, v)) = l.split_once('=') { let (about, range, allowed) = read_comment(&note); out.push(Entry { path: vec![k.trim().into()], value: prop_val(v.trim()), about, range, allowed }); }
                note.clear();
            }
        }
    }
    Ok(out)
}

/// Change one value and leave everything else in the file as it is.
pub fn edit(format: Format, text: &str, e: &Entry, v: &Val) -> Result<String> {
    e.check(v)?;
    let gone = || Error::invalid("The config file changed. Refresh and try again.");
    match format {
        Format::Json => {
            let mut doc: Value = serde_json::from_str(text)?;
            let mut at = &mut doc;
            for k in &e.path { at = at.get_mut(k).ok_or_else(gone)?; }
            *at = match v { Val::Bool(b) => (*b).into(), Val::Int(i) => (*i).into(), Val::Float(f) => (*f).into(), Val::Text(s) => s.clone().into() };
            Ok(serde_json::to_string_pretty(&doc)? + "\n")
        }
        Format::Toml => {
            let mut doc: toml_edit::DocumentMut = text.parse().map_err(|_| gone())?;
            let mut at = doc.as_item_mut();
            for k in &e.path { at = at.get_mut(k.as_str()).ok_or_else(gone)?; }
            let old = at.as_value_mut().ok_or_else(gone)?;
            let decor = old.decor().clone();
            *old = match v { Val::Bool(b) => (*b).into(), Val::Int(i) => (*i).into(), Val::Float(f) => (*f).into(), Val::Text(s) => s.as_str().into() };
            *old.decor_mut() = decor;
            Ok(doc.to_string())
        }
        Format::Properties => {
            let new = match v { Val::Bool(b) => b.to_string(), Val::Int(i) => i.to_string(), Val::Float(f) => f.to_string(), Val::Text(s) if !s.contains(['\n', '\r']) => s.clone(), _ => return Err(Error::invalid("Text has to fit on one line")) };
            let mut hit = false;
            let out: String = text.lines().map(|l| match l.split_once('=') { Some((k, _)) if !hit && !l.trim_start().starts_with(['#', '!']) && k.trim() == e.path[0] => { hit = true; format!("{k}={new}\n") } _ => format!("{l}\n") }).collect();
            if hit { Ok(out) } else { Err(gone()) }
        }
    }
}

fn visit(dir: &Path, base: &Path, depth: u32, out: &mut Vec<(PathBuf, String)>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if out.len() >= 400 { return; }
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() && depth < 3 { visit(&e.path(), base, depth + 1, out) } else if t.is_file() { out.push((e.path(), e.path().strip_prefix(base).unwrap_or(&e.path()).to_string_lossy().replace('\\', "/"))) }
    }
}
fn squash(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase() }
/// Match a file to an installed mod by the mod ID in its name, longest ID first.
fn owner_of(rel: &str, mods: &[&ContentItem]) -> Option<String> {
    let parts: Vec<String> = rel.split('/').map(|p| squash(p.split('.').next().unwrap_or(p))).collect();
    let mut c: Vec<_> = mods.iter().filter_map(|m| m.mod_id.as_deref().map(|id| (squash(id), &m.title))).filter(|(id, _)| id.len() > 2).collect();
    c.sort_by_key(|(id, _)| std::cmp::Reverse(id.len()));
    c.into_iter().find(|(id, _)| parts.iter().any(|p| p.strip_prefix(id.as_str()).is_some_and(|r| ["", "client", "common", "server", "options", "config", "settings", "mixins", "properties"].contains(&r)))).map(|(_, t)| t.clone())
}

pub fn scan(paths: &Paths, p: &Profile, content: &[ContentItem]) -> Vec<ConfigFile> {
    let base = p.game_dir(paths).join("config");
    let mut files = vec![];
    visit(&base, &base, 0, &mut files);
    let mods: Vec<&ContentItem> = content.iter().filter(|c| c.kind == ContentKind::Mod).collect();
    let mut out: Vec<ConfigFile> = files.into_iter().map(|(file, rel)| {
        let format = match file.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase().as_str() { "json" => Some(Format::Json), "toml" => Some(Format::Toml), "properties" => Some(Format::Properties), _ => None };
        let big = fs::metadata(&file).is_ok_and(|m| m.len() > 256 * 1024);
        let (entries, problem) = match format {
            None => (vec![], Some("This format can only be edited in a text editor.".into())),
            Some(_) if big => (vec![], Some("The file is too large to show here.".into())),
            Some(f) => match fs::read_to_string(&file).map_err(|e| Error::io("Could not read the file", e)).and_then(|t| parse(f, &t)) { Ok(e) if e.is_empty() => (e, Some("It has no simple values to edit.".into())), Ok(e) => (e, None), Err(e) => (vec![], Some(e.to_string())) },
        };
        ConfigFile { owner: owner_of(&rel, &mods), file, rel, format, entries, problem }
    }).collect();
    out.sort_by_key(|c| (c.owner.is_none(), c.owner.clone().unwrap_or_default().to_lowercase(), c.rel.clone()));
    out
}
pub fn save(paths: &Paths, p: &Profile, c: &ConfigFile, e: &Entry, v: &Val) -> Result<()> {
    if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft first. Mods overwrite their config files while the game runs.")); }
    let t = fs::read_to_string(&c.file).map_err(|x| Error::io("Could not read the config file", x))?;
    let new = edit(c.format.ok_or_else(|| Error::invalid("This file can't be edited here"))?, &t, e, v)?;
    backup_file(&c.file, &p.backups(paths))?;
    atomic_write(&c.file, new.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toml_keeps_comments_and_enforces_ranges() {
        let t = "[render]\n# How far fog starts\n# Range: 1 ~ 10\nfogStart = 4 # note\n#Allowed Values: LOW, HIGH\nquality = \"LOW\"\n";
        let e = parse(Format::Toml, t).unwrap();
        assert_eq!((e[0].label().as_str(), e[0].section().as_str(), e[0].about.as_str(), e[0].range), ("Fog start", "render", "How far fog starts", Some((1.0, 10.0))));
        assert!(edit(Format::Toml, t, &e[0], &Val::Int(11)).is_err());
        assert!(edit(Format::Toml, t, &e[1], &Val::Text("MAX".into())).is_err());
        assert_eq!(edit(Format::Toml, t, &e[0], &Val::Int(7)).unwrap(), t.replace("= 4 ", "= 7 "));
    }
    #[test]
    fn json_and_properties_round_trip() {
        let t = r#"{"z":true,"a":{"b":1.5,"list":[1]}}"#;
        let e = parse(Format::Json, t).unwrap();
        assert_eq!(e.len(), 2);
        let n = edit(Format::Json, t, &e[1], &Val::Float(2.5)).unwrap();
        assert!(n.find("\"z\"").unwrap() < n.find("\"a\"").unwrap() && n.contains("2.5"));
        assert!(edit(Format::Json, t, &e[0], &Val::Int(1)).is_err());
        let p = "#about\nmode=fast\nsize=3\n";
        let e = parse(Format::Properties, p).unwrap();
        assert_eq!(edit(Format::Properties, p, &e[1], &Val::Int(9)).unwrap(), "#about\nmode=fast\nsize=9\n");
    }
}
