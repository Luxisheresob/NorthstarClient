//! The project's side of launcher updates: keeps the signing key and writes the signed release file.
//! Used through tools\update-key.ps1 and tools\site.ps1. Not part of the launcher.
//!
//!   new                                  makes a key in Windows Credential Manager, unless there is one
//!   public                               shows the public half
//!   sign <zip> <url> <notes.txt> <out>   writes the release file for this version
//!   backup <file> / restore <file>       a copy locked with a password, which is read from standard input
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use northstar_core::net::{Service, check_url, hash_file};
use northstar_core::sys::{SecretStore, WindowsCredentials};
use northstar_core::updates::{Envelope, PUBLIC_KEY, Release, open};
use serde_json::{Value, json};
use std::path::Path;
use windows_sys::Win32::Security::Cryptography::*;

type Res<T> = Result<T, Box<dyn std::error::Error>>;
const ROUNDS: u64 = 1_000_000;

/// Another name is only for trying this tool out.
fn name() -> String { std::env::var("NORTHSTAR_KEY_NAME").unwrap_or("release-key".into()) }
fn public(k: &SigningKey) -> String { STANDARD.encode(k.verifying_key().to_bytes()) }
fn load() -> Res<SigningKey> {
    let s = WindowsCredentials.get(&name())?.ok_or("There is no update key on this computer. Make one with tools\\update-key.ps1 -New, or bring yours back with -Restore.")?;
    Ok(SigningKey::from_bytes(&STANDARD.decode(s)?.try_into().map_err(|_| "The stored update key is damaged.")?))
}
fn store(k: &SigningKey) -> Res<()> {
    WindowsCredentials.set(&name(), &STANDARD.encode(k.to_bytes()))?;
    if load()?.to_bytes() != k.to_bytes() { return Err("Windows did not keep the key.".into()); }
    Ok(())
}
fn random<const N: usize>() -> Res<[u8; N]> {
    let mut b = [0u8; N];
    // SAFETY: the buffer and its length belong together.
    if unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } != 0 { return Err("Windows gave no random numbers.".into()); }
    Ok(b)
}
/// PBKDF2 with SHA-256. The salt is new for each copy, so the result covers one key only and never repeats.
fn stretch(password: &[u8], salt: &[u8], rounds: u64) -> Res<[u8; 32]> {
    let mut out = [0u8; 32];
    // SAFETY: live buffers with their lengths; the algorithm handle is a constant of Windows.
    let r = unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, password.as_ptr(), password.len() as u32, salt.as_ptr(), salt.len() as u32, rounds, out.as_mut_ptr(), 32, 0) };
    if r != 0 { return Err("Windows could not work with the password.".into()); }
    Ok(out)
}
fn password() -> Res<Vec<u8>> {
    let mut s = String::new();
    std::io::stdin().read_line(&mut s)?;
    let s = s.trim_start_matches('\u{feff}').trim_end_matches(['\r', '\n']);
    if s.chars().count() < 12 { return Err("The password needs at least 12 characters.".into()); }
    Ok(s.as_bytes().to_vec())
}
fn xor(a: [u8; 32], b: [u8; 32]) -> [u8; 32] { std::array::from_fn(|i| a[i] ^ b[i]) }
fn unlock(file: &Path, password: &[u8]) -> Res<SigningKey> {
    let v: Value = serde_json::from_slice(&std::fs::read(file)?)?;
    let part = |n: &str| STANDARD.decode(v[n].as_str().unwrap_or(""));
    let locked: [u8; 32] = part("locked")?.try_into().map_err(|_| "This is not a copy of an update key.")?;
    let rounds = v["rounds"].as_u64().filter(|r| (100_000..=10_000_000).contains(r)).ok_or("This is not a copy of an update key.")?;
    let k = SigningKey::from_bytes(&xor(locked, stretch(password, &part("salt")?, rounds)?));
    // A wrong password gives a different key, and that has a different public half.
    if v["public"] != public(&k) { return Err("The password is wrong, or the file was changed.".into()); }
    Ok(k)
}

fn run() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["new"] => {
            if WindowsCredentials.get(&name())?.is_some() { return Err("There is already an update key. A new one would shut out every launcher that knows the old one.".into()); }
            let k = SigningKey::from_bytes(&random()?);
            store(&k)?;
            println!("{}", public(&k));
        }
        ["public"] => println!("{}", public(&load()?)),
        ["backup", file] => {
            let (k, p, salt) = (load()?, password()?, random::<16>()?);
            let v = json!({"what": "Update key of NorthstarClient, locked with a password. Bring it back with tools\\update-key.ps1 -Restore.", "public": public(&k), "rounds": ROUNDS, "salt": STANDARD.encode(salt), "locked": STANDARD.encode(xor(k.to_bytes(), stretch(&p, &salt, ROUNDS)?))});
            // Never over an older copy.
            std::io::Write::write_all(&mut std::fs::OpenOptions::new().write(true).create_new(true).open(file)?, serde_json::to_string_pretty(&v)?.as_bytes())?;
            if unlock(Path::new(file), &p)?.to_bytes() != k.to_bytes() { return Err("The copy can't be read back.".into()); }
            println!("Saved and read back: {file}");
        }
        ["restore", file] => {
            let k = unlock(Path::new(file), &password()?)?;
            if WindowsCredentials.get(&name())?.is_some() && load()?.to_bytes() != k.to_bytes() { return Err("This computer already has a different update key. It was left alone.".into()); }
            store(&k)?;
            println!("The update key is back: {}", public(&k));
        }
        ["sign", zip, url, notes, out] => {
            let (k, zip) = (load()?, Path::new(zip));
            let known = PUBLIC_KEY.ok_or("This version has no public key in core\\src\\updates.rs.")?;
            if public(&k) != known { return Err("The update key on this computer is not the one that this version of the launcher knows.".into()); }
            check_url(Service::LauncherUpdates, url)?;
            let file_name = zip.file_name().and_then(|n| n.to_str()).ok_or("The zip has no name.")?.to_owned();
            if !url.ends_with(&format!("/{file_name}")) { return Err("The address does not end with the name of the zip.".into()); }
            let (size, h) = hash_file(zip)?;
            let r = Release { version: northstar_core::VERSION.into(), notes: std::fs::read_to_string(notes)?.trim_start_matches('\u{feff}').trim().replace("\r\n", "\n"), file_name, url: url.to_owned(), size, sha256: h.sha256 };
            let payload = serde_json::to_string(&r)?;
            let signature = STANDARD.encode(k.sign(payload.as_bytes()).to_bytes());
            let file = serde_json::to_vec_pretty(&Envelope { payload, signature })?;
            // Read it the way the launcher will.
            if open(&file, known)? != r { return Err("The release file does not say what it should.".into()); }
            std::fs::write(out, file)?;
            println!("{out}: version {}, {size} bytes, signed", r.version);
        }
        _ => return Err("Use: new | public | sign <zip> <url> <notes.txt> <out> | backup <file> | restore <file>".into()),
    }
    Ok(())
}
fn main() { if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); } }
