//! Launcher updates. The endpoint and the signing key are fixed at build time; a build without them can't
//! check for updates and says so. Updates are downloaded and verified, then handed to the player. NorthstarClient
//! never runs a downloaded program by itself.
use crate::error::{Error, Result};
use crate::jobs::JobCtx;
use crate::net::{Expect, Http, Service, check_url};
use crate::paths::{Paths, check_file_name};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
