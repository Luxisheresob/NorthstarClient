//! Data that NorthstarClient can fetch again at any time: version list, curated list and project images.
//! Profiles, mods, worlds and game files are never part of it.
use crate::error::{Error, Result};
use crate::net::Http;
use crate::paths::{Paths, atomic_write};
use std::fs;
use std::path::{Path, PathBuf};

const IMAGES_MAX: u64 = 100 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage { pub cache: u64, pub game_files: u64, pub java: u64, pub profiles: u64, pub backups: u64 }

fn size(d: &Path) -> u64 {
    fs::read_dir(d).into_iter().flatten().flatten().map(|e| match e.file_type() { Ok(t) if t.is_dir() => size(&e.path()), Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0), _ => 0 }).sum()
}
pub fn usage(paths: &Paths, http: &Http) -> Usage {
    Usage { cache: size(&paths.cache()) + http.recent_bytes(), game_files: size(&paths.shared()), java: size(&paths.runtimes()), profiles: size(&paths.profiles()), backups: size(&crate::backup::folder(paths)) }
}
pub fn clear(paths: &Paths, http: &Http) -> Result<()> {
    http.forget_recent();
    for e in fs::read_dir(paths.cache()).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) }.map_err(|e| Error::io("Could not clear the cache", e))?;
    }
    Ok(())
}

fn image_file(paths: &Paths, url: &str) -> PathBuf { use sha2::Digest; paths.cache().join("images").join(hex::encode(&sha2::Sha256::digest(url.as_bytes())[..16])) }
pub fn image(paths: &Paths, url: &str) -> Option<Vec<u8>> { fs::read(image_file(paths, url)).ok() }
pub fn keep_image(paths: &Paths, url: &str, b: &[u8]) { let _ = atomic_write(&image_file(paths, url), b); }
/// Keep the newest images within the limit. Called once at start-up.
pub fn trim_images(paths: &Paths) {
    let mut v: Vec<_> = fs::read_dir(paths.cache().join("images")).into_iter().flatten().flatten().filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    let mut sum = 0;
    for (_, n, p) in v { sum += n; if sum > IMAGES_MAX { let _ = fs::remove_file(p); } }
}
