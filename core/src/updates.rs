//! Launcher updates. The endpoint and the signing key are fixed at build time; a build without them can't
//! check for updates and says so. An update is downloaded, verified and installed only after the player presses the
//! button for it. The running program is renamed, not overwritten, so a failed update leaves the old one in place.
use crate::archive::{Limits, extract};
use crate::error::{Error, Result};
use crate::jobs::JobCtx;
use crate::net::{Expect, Http, Service, check_url, hash_file};
use crate::paths::{Paths, check_file_name};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Makes the launcher print its version and end. A new version has to answer this before it replaces the old one.
pub const VERSION_ARG: &str = "--version";
/// Tells the launcher that it was started by the version before it, which may still be closing.
pub const UPDATED_ARG: &str = "--updated";
const PROGRAM: &str = "NorthstarClient.exe";

/// The release file is on the project's website, the zip on its GitHub page. GitHub hands downloads over to its file servers.
pub const RELEASE_HOSTS: &[&str] = &["northstarclient.web.app", "github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"];
const ENDPOINT: &str = "https://northstarclient.web.app/release.json";
/// The public half of the project's key. The other half never leaves the project: see tools/update-key.ps1 and docs/RELEASING.md.
pub const PUBLIC_KEY: Option<&str> = Some("JEU9mZlXoJSB/jtxCd+vN+cx6pTrXH5Zvnk9GmzsNOQ=");

pub fn configured(http: &Http) -> bool { http.release_key().is_some() }

/// `{"payload": "<JSON text of Release>", "signature": "<base64 Ed25519 over the payload bytes>"}`
#[derive(Deserialize, Serialize)]
pub struct Envelope { pub payload: String, pub signature: String }
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Release { pub version: String, pub notes: String, pub file_name: String, pub url: String, pub size: u64, pub sha256: String }

fn parts(v: &str) -> Option<Vec<u64>> { let p: Option<Vec<u64>> = v.split('.').map(|x| x.parse().ok()).collect(); p.filter(|p| p.len() == 3) }
pub fn is_newer(candidate: &str, current: &str) -> bool { matches!((parts(candidate), parts(current)), (Some(a), Some(b)) if a > b) }

/// Accept release information only with a valid signature from the project's key.
pub fn open(bytes: &[u8], public_key: &str) -> Result<Release> {
    let e: Envelope = serde_json::from_slice(bytes)?;
    let bad = || Error::Integrity("the update information is not signed by the NorthstarClient project".into());
    let key: [u8; 32] = STANDARD.decode(public_key).ok().and_then(|k| k.try_into().ok()).ok_or_else(bad)?;
    let sig: [u8; 64] = STANDARD.decode(&e.signature).ok().and_then(|k| k.try_into().ok()).ok_or_else(bad)?;
    VerifyingKey::from_bytes(&key).map_err(|_| bad())?.verify_strict(e.payload.as_bytes(), &Signature::from_bytes(&sig)).map_err(|_| bad())?;
    let r: Release = serde_json::from_str(&e.payload)?;
    check_file_name(&r.file_name)?;
    if parts(&r.version).is_none() || r.sha256.len() != 64 { return Err(Error::invalid("The update information is incomplete")); }
    Ok(r)
}
pub fn check(http: &Http, ctx: &JobCtx) -> Result<Option<Release>> {
    let Some(key) = http.release_key() else { return Err(Error::Setup("This build has no release channel, so it can't look for launcher updates.".into())) };
    let r = open(&http.get_bytes(Service::LauncherUpdates, ENDPOINT, 1 << 20, &ctx.cancel)?, key)?;
    check_url(Service::LauncherUpdates, &r.url)?;
    Ok(is_newer(&r.version, crate::VERSION).then_some(r))
}
pub fn download(http: &Http, paths: &Paths, r: &Release, ctx: &JobCtx) -> Result<PathBuf> {
    let st = paths.new_staging()?;
    ctx.stage(format!("Downloading NorthstarClient {}", r.version), r.size, 1);
    let dest = paths.root.join("updates").join(&r.file_name);
    http.download(Service::LauncherUpdates, &r.url, &dest, &st.dir, &Expect { size: Some(r.size), sha256: Some(r.sha256.clone()), ..Default::default() }, ctx)?;
    Ok(dest)
}

/// `NorthstarClient.exe` becomes `NorthstarClient.old.exe`.
fn beside(exe: &Path, word: &str) -> PathBuf { exe.with_extension(format!("{word}.exe")) }
/// Ask a program for its version, without a window.
fn version_of(exe: &Path) -> Result<String> {
    let fail = |why: String| Error::Setup(format!("The new version did not start ({why}). Windows or an antivirus program may have stopped it. The version you have was not changed"));
    let mut c = Command::new(exe).arg(VERSION_ARG).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| fail(e.to_string()))?;
    let end = Instant::now() + Duration::from_secs(20);
    while c.try_wait().map_err(|e| fail(e.to_string()))?.is_none() {
        if Instant::now() > end { let _ = c.kill(); let _ = c.wait(); return Err(fail("it gave no answer".into())); }
        std::thread::sleep(Duration::from_millis(50));
    }
    let out = c.wait_with_output().map_err(|e| fail(e.to_string()))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}
/// Put the program from a verified zip in the place of `exe`, which may be running. It is used from the next start on.
/// Whatever goes wrong, `exe` is afterwards either the new version or the one from before.
pub fn install(paths: &Paths, zip: &Path, r: &Release, exe: &Path, ctx: &JobCtx) -> Result<()> {
    ctx.stage("Installing the new version", 0, 0);
    // Once more, right before use: the file may have been lying around since the download.
    let (size, h) = hash_file(zip)?;
    Expect { size: Some(r.size), sha256: Some(r.sha256.clone()), ..Default::default() }.verify(size, &h)?;
    let st = paths.new_staging()?;
    let top = r.file_name.strip_suffix(".zip").unwrap_or(&r.file_name);
    // Windows' own zip tool writes backslashes.
    extract(zip, &st.dir, &Limits::pack(), |n| n.replace('\\', "/").strip_prefix(top).is_some_and(|n| n.starts_with('/')))?;
    let from = st.dir.join(top);
    if !from.join(PROGRAM).is_file() { return Err(Error::invalid("The update does not contain NorthstarClient.exe")); }
    let (new, old) = (beside(exe, "new"), beside(exe, "old"));
    let place = || Error::Setup(format!("NorthstarClient can't change its own folder, {}. Move that folder to a place you may write to, like your documents, or unpack the downloaded zip yourself", exe.parent().unwrap_or(exe).display()));
    let undo = |e: Error| { let _ = fs::remove_file(&new); e };
    fs::copy(from.join(PROGRAM), &new).map_err(|e| undo(if e.kind() == std::io::ErrorKind::PermissionDenied { place() } else { Error::io("Could not save the new version", e) }))?;
    let v = version_of(&new).map_err(undo)?;
    if v != r.version { return Err(undo(Error::Integrity(format!("the update should be version {}, but its program says \"{}\"", r.version, crate::archive::clean(&v))))); }
    ctx.check().map_err(undo)?;
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(|_| undo(place()))?;
    if let Err(e) = fs::rename(&new, exe) {
        let _ = fs::rename(&old, exe);
        return Err(undo(Error::io("Could not put the new version in place", e)));
    }
    // The texts that came with the old version. Only in our own folder: elsewhere a README belongs to someone else.
    if let Some(dir) = exe.parent().filter(|d| fs::read_to_string(d.join("THIRD_PARTY_LICENSES.txt")).is_ok_and(|t| t.starts_with("NorthstarClient includes"))) {
        for f in ["README.md", "LICENSE", "THIRD_PARTY_LICENSES.txt"] { let _ = fs::copy(from.join(f), dir.join(f)); }
        if dir.join("docs").is_dir() { let _ = crate::paths::copy_tree(&from.join("docs"), &dir.join("docs")); }
    }
    let _ = fs::remove_file(zip);
    Ok(())
}
/// Remove the version from before an update. It may need a moment to close.
pub fn tidy(exe: &Path) {
    let old = beside(exe, "old");
    for _ in 0..40 {
        if !old.exists() || fs::remove_file(&old).is_ok() { return; }
        std::thread::sleep(Duration::from_millis(250));
    }
}
/// Start the installed version. This one has to close right afterwards.
pub fn restart(exe: &Path) -> Result<()> {
    Command::new(exe).arg(UPDATED_ARG).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()).map_err(|e| Error::io("NorthstarClient could not start again. Open it yourself", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn only_signed_releases_are_accepted() {
        let k = SigningKey::from_bytes(&[7; 32]);
        let public = STANDARD.encode(k.verifying_key().to_bytes());
        let payload = serde_json::to_string(&Release { version: "0.2.0".into(), notes: "n".into(), file_name: "a.zip".into(), url: "https://x/a.zip".into(), size: 1, sha256: "0".repeat(64) }).unwrap();
        let signature = STANDARD.encode(k.sign(payload.as_bytes()).to_bytes());
        let env = |p: &str| serde_json::to_vec(&Envelope { payload: p.into(), signature: signature.clone() }).unwrap();
        assert_eq!(open(&env(&payload), &public).unwrap().version, "0.2.0");
        assert!(matches!(open(&env(&payload.replace("0.2.0", "9.9.9")), &public), Err(Error::Integrity(_))));
        let other = STANDARD.encode(SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes());
        assert!(open(&env(&payload), &other).is_err());
    }
    #[test]
    fn version_order() { assert!(is_newer("0.10.0", "0.9.9") && !is_newer("0.1.0", "0.1.0") && !is_newer("junk", "0.1.0")); }
}
