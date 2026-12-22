//! The worlds and servers of a profile, so that a game can start right in one of them. Nothing of the game is ever written here.
use crate::launch::Place;
use crate::error::Result;
use crate::paths::{Paths, now_unix, read_json, write_json};
use crate::profile::Profile;
use base64::Engine;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Somewhere to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: String,
    pub place: Place,
    /// When it was last played, in Unix seconds. Minecraft does not note this for servers, so for those the launcher does.
    pub played: Option<i64>,
    /// A picture that belongs to it: a file for a world, PNG data for a server.
    pub icon: Icon,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Icon { #[default] None, File(PathBuf), Png(Vec<u8>) }

/// Everything that was played, the last one first, then the other servers in the player's own order.
pub fn list(paths: &Paths, p: &Profile) -> Vec<Spot> {
    let dir = p.game_dir(paths);
    let mut v = worlds(&dir);
    let seen = joined(paths, p.id);
    v.extend(servers(&dir).into_iter().map(|mut s| { if let Place::Server(a) = &s.place { s.played = seen.get(&same(a)).copied(); } s }));
    v.sort_by_key(|s| std::cmp::Reverse(s.played));
    v
}

/// The game may name a server with or without the usual port.
fn same(a: &str) -> String { let a = a.to_lowercase(); a.strip_suffix(":25565").unwrap_or(&a).into() }
fn joined_file(paths: &Paths, id: Uuid) -> PathBuf { paths.profile(id).join("joined.json") }
fn joined(paths: &Paths, id: Uuid) -> HashMap<String, i64> { read_json(&joined_file(paths, id)).unwrap_or_default() }
/// Note that a server was joined just now. The note stays in the profile's folder on this computer, and only the last 30 are kept.
pub fn remember(paths: &Paths, id: Uuid, at: &Place) -> Result<()> {
    let Place::Server(a) = at else { return Ok(()) };
    if !paths.profile(id).is_dir() { return Ok(()); }
    let mut m = joined(paths, id);
    m.insert(same(a), now_unix());
    while m.len() > 30 { let Some(k) = m.iter().min_by_key(|x| x.1).map(|x| x.0.clone()) else { break }; m.remove(&k); }
    write_json(&joined_file(paths, id), &m)
}

/// Whether this version can go straight to a world or server. Asks the version file, and the version number before the first start.
pub fn supported(paths: &Paths, p: &Profile) -> bool {
    let f = paths.versions().join(&p.game_version).join(format!("{}.json", p.game_version));
    if let Ok(t) = fs::read_to_string(f) { return t.contains("quickPlaySingleplayer"); }
    let mut n = p.game_version.split('.').map(|x| x.parse::<u32>().ok());
    match (n.next().flatten(), n.next().flatten()) { (Some(1), Some(b)) => b >= 20, (Some(a), Some(_)) => a >= 26, _ => false }
}

fn worlds(dir: &Path) -> Vec<Spot> {
    let mut v: Vec<Spot> = fs::read_dir(dir.join("saves")).into_iter().flatten().flatten().take(500).filter_map(|e| {
        let folder = e.file_name().into_string().ok()?;
        let place = Place::read(&serde_json::json!({ "world": folder }))?;
        let f = e.path().join("level.dat");
        let m = fs::metadata(&f).ok().filter(|m| m.is_file())?;
        let data = small(&f, 4 << 20).and_then(|b| unzip(&b)).and_then(|b| read(&b));
        let data = data.as_ref().and_then(|t| t.get("Data"));
        let name = data.and_then(|d| d.get("LevelName")).and_then(Tag::text).map(plain).filter(|s| !s.is_empty()).unwrap_or(folder);
        let changed = || m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64);
        let played = data.and_then(|d| d.get("LastPlayed")).and_then(Tag::number).map(|ms| ms / 1000).filter(|t| *t > 0).or_else(changed);
        let icon = Some(e.path().join("icon.png")).filter(|f| f.is_file()).map(Icon::File).unwrap_or_default();
        Some(Spot { name, place, played, icon })
    }).collect();
    v.sort_by(|a, b| b.played.cmp(&a.played).then_with(|| a.name.cmp(&b.name)));
    v
}

fn servers(dir: &Path) -> Vec<Spot> {
    let Some(t) = small(&dir.join("servers.dat"), 16 << 20).and_then(|b| read(&b)) else { return vec![] };
    let Some(Tag::List(l)) = t.get("servers") else { return vec![] };
    l.iter().take(200).filter_map(|s| {
        // Left over from "Direct connection", and not shown by Minecraft either.
        if s.get("hidden").and_then(Tag::number) == Some(1) { return None; }
        let at = s.get("ip").and_then(Tag::text)?;
        let place = Place::read(&serde_json::json!({ "server": at }))?;
        let name = s.get("name").and_then(Tag::text).map(plain).filter(|n| !n.is_empty()).unwrap_or_else(|| "Minecraft server".into());
        let icon = s.get("icon").and_then(Tag::text).filter(|i| i.len() < 200_000).and_then(|i| base64::engine::general_purpose::STANDARD.decode(i.replace(['\n', '\r'], "")).ok()).map(Icon::Png).unwrap_or_default();
        Some(Spot { name, place, played: None, icon })
    }).collect()
}

/// Names can hold colour codes (`§a`) and line breaks, and can be very long.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut c = s.chars();
    while let Some(x) = c.next() { if x == '\u{a7}' { c.next(); } else if !x.is_control() { out.push(x); } }
    out.trim().chars().take(80).collect()
}
fn small(f: &Path, max: u64) -> Option<Vec<u8>> { fs::metadata(f).ok().filter(|m| m.is_file() && m.len() <= max)?; fs::read(f).ok() }
fn unzip(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(&[0x1f, 0x8b]) { return Some(b.to_vec()); }
    let mut out = vec![];
    // Untrusted: a small file must not unpack into something huge.
    flate2::read::GzDecoder::new(b).take(64 << 20).read_to_end(&mut out).ok()?;
    Some(out)
}

/// The little of Minecraft's NBT format that is needed here.
enum Tag { Number(i64), Text(String), List(Vec<Tag>), Map(HashMap<String, Tag>), Other }
impl Tag {
    fn get(&self, k: &str) -> Option<&Tag> { if let Tag::Map(m) = self { m.get(k) } else { None } }
    fn text(&self) -> Option<&str> { if let Tag::Text(s) = self { Some(s) } else { None } }
    fn number(&self) -> Option<i64> { if let Tag::Number(n) = self { Some(*n) } else { None } }
}
struct Reader<'a> { b: &'a [u8], /// Tags still allowed. Lists of empty tags take no room in the file, but would in memory.
    left: usize }
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> { let (a, r) = self.b.split_at_checked(n)?; self.b = r; Some(a) }
    fn int(&mut self, n: usize) -> Option<i64> { let b = self.take(n)?; let v = b.iter().fold(0u64, |v, x| v << 8 | *x as u64); Some((v << (64 - 8 * n)) as i64 >> (64 - 8 * n)) }
    fn text(&mut self) -> Option<String> { let n = self.int(2)? as u16 as usize; Some(String::from_utf8_lossy(self.take(n)?).into_owned()) }
    fn len(&mut self) -> Option<usize> { usize::try_from(self.int(4)?).ok() }
    fn tag(&mut self, kind: u8, depth: u32) -> Option<Tag> {
        self.left = self.left.checked_sub(1)?;
        if depth > 64 { return None; }
        Some(match kind {
            1 => Tag::Number(self.int(1)?),
            2 => Tag::Number(self.int(2)?),
            3 => Tag::Number(self.int(4)?),
            4 => Tag::Number(self.int(8)?),
            5 => { self.take(4)?; Tag::Other }
            6 => { self.take(8)?; Tag::Other }
            7 | 11 | 12 => { let n = self.len()?; self.take(n.checked_mul(match kind { 7 => 1, 11 => 4, _ => 8 })?)?; Tag::Other }
            8 => Tag::Text(self.text()?),
            9 => { let (k, n) = (self.int(1)? as u8, self.len().unwrap_or(0)); let mut v = vec![]; if k != 0 { for _ in 0..n { v.push(self.tag(k, depth + 1)?); } } Tag::List(v) }
            10 => { let mut m = HashMap::new(); loop { let k = self.int(1)? as u8; if k == 0 { break; } let n = self.text()?; let t = self.tag(k, depth + 1)?; m.insert(n, t); } Tag::Map(m) }
            _ => return None,
        })
    }
}
fn read(b: &[u8]) -> Option<Tag> {
    let mut r = Reader { b, left: 2_000_000 };
    if r.int(1)? != 10 { return None; }
    r.text()?;
    r.tag(10, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn s(t: &str) -> Vec<u8> { let mut v = (t.len() as u16).to_be_bytes().to_vec(); v.extend(t.bytes()); v }
    fn named(k: u8, n: &str, body: &[u8]) -> Vec<u8> { [&[k][..], &s(n), body].concat() }

    #[test]
    fn worlds_and_servers_are_read() {
        let d = std::env::temp_dir().join(format!("northstar-spots-{}", uuid::Uuid::new_v4()));
        let world = |folder: &str, name: &str, ms: i64| {
            let w = d.join("saves").join(folder);
            fs::create_dir_all(&w).unwrap();
            let data = [named(8, "LevelName", &s(name)), named(12, "Seeds", &[&[0, 0, 0, 1][..], &[7; 8]].concat()), named(4, "LastPlayed", &ms.to_be_bytes()), vec![0]].concat();
            let raw = [named(10, "", &[]), named(10, "Data", &data), vec![0]].concat();
            let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
            z.write_all(&raw).unwrap();
            fs::write(w.join("level.dat"), z.finish().unwrap()).unwrap();
        };
        world("Old", "\u{a7}6Old\u{a7}r times", 1_000_000);
        world("New World (2)", "Harbour", 1_790_000_000_000);
        fs::write(d.join("saves/Old/icon.png"), b"x").unwrap();
        // Damaged worlds are still worlds. Folders without one are not.
        fs::create_dir_all(d.join("saves/Broken")).unwrap();
        fs::write(d.join("saves/Broken/level.dat"), [0x1f, 0x8b, 1, 2]).unwrap();
        fs::create_dir_all(d.join("saves/empty")).unwrap();
        let entry = |n: &str, ip: &str, hidden: u8| [named(8, "name", &s(n)), named(8, "ip", &s(ip)), named(8, "icon", &s("eA==")), named(1, "hidden", &[hidden]), vec![0]].concat();
        let list = [vec![10], 4u32.to_be_bytes().to_vec(), entry("Saturday", "play.example.org:25570", 0), entry("Gone", "a.example", 1), entry("Bad", "--demo", 0), entry("", "10.0.0.4", 0)].concat();
        fs::write(d.join("servers.dat"), [named(10, "", &[]), named(9, "servers", &list), vec![0]].concat()).unwrap();

        let w = worlds(&d);
        assert_eq!(w.iter().map(|x| x.name.as_str()).filter(|n| *n != "Broken").collect::<Vec<_>>(), ["Harbour", "Old times"]);
        assert_eq!(w.len(), 3);
        let h = w.iter().find(|x| x.name == "Harbour").unwrap();
        assert_eq!((h.played, &h.place), (Some(1_790_000_000), &Place::World("New World (2)".into())));
        assert!(matches!(w.iter().find(|x| x.name == "Old times").unwrap().icon, Icon::File(_)));
        let v = servers(&d);
        assert_eq!(v.iter().map(|x| (x.name.as_str(), x.place.clone())).collect::<Vec<_>>(), [("Saturday", Place::Server("play.example.org:25570".into())), ("Minecraft server", Place::Server("10.0.0.4".into()))]);
        assert_eq!(v[0].icon, Icon::Png(b"x".to_vec()));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_last_server_comes_first() {
        let paths = Paths::at(std::env::temp_dir().join(format!("northstar-joined-{}", uuid::Uuid::new_v4()))).unwrap();
        let new = crate::profile::NewProfile { name: "A".into(), game_version: "1.21.4".into(), snapshot: false, loader: Default::default(), custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (960, 540), fullscreen: false };
        let p = crate::profile::create(&paths, &[], new).unwrap();
        let entry = |n: &str| [named(8, "name", &s(n)), named(8, "ip", &s(&format!("{n}.example"))), vec![0]].concat();
        fs::create_dir_all(p.game_dir(&paths)).unwrap();
        fs::write(p.game_dir(&paths).join("servers.dat"), [named(10, "", &[]), named(9, "servers", &[vec![10, 0, 0, 0, 2], entry("one"), entry("two")].concat()), vec![0]].concat()).unwrap();
        let names = || list(&paths, &p).into_iter().map(|x| (x.name, x.played.is_some())).collect::<Vec<_>>();
        assert_eq!(names(), [("one".into(), false), ("two".into(), false)]);
        for i in 0..40 { remember(&paths, p.id, &Place::Server(format!("other{i}.example"))).unwrap(); }
        remember(&paths, p.id, &Place::Server("TWO.example:25565".into())).unwrap();
        assert_eq!((names(), joined(&paths, p.id).len()), (vec![("two".into(), true), ("one".into(), false)], 30));
        assert!(supported(&paths, &p));
        for (v, ok) in [("1.19.4", false), ("1.20", true), ("26.4", true), ("1.8.9", false), ("25w02a", false)] { assert_eq!(supported(&paths, &Profile { game_version: v.into(), ..p.clone() }), ok, "{v}"); }
        fs::remove_dir_all(&paths.root).unwrap();
    }

    #[test]
    fn hostile_files_end_quietly() {
        // A list that claims two billion entries, a deep nest, and cut-off data.
        for b in [[named(10, "", &[]), named(9, "servers", &[10, 0x7f, 0xff, 0xff, 0xff])].concat(), [named(10, "", &[]), named(10, "a", &[]).repeat(5000)].concat(), vec![10, 0], vec![]] { assert!(read(&b).is_none()); }
    }
}
