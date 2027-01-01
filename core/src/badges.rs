//! Optional: the small path of stars next to the names of players who use NorthstarClient.
//!
//! While someone who switched it on plays on a server, one entry under their player ID says so. It holds the public key
//! that Mojang gave the player, Mojang's signature for it, and a statement signed with that key. The mod in the game
//! makes and checks these proofs. The list itself needs no trust: whoever writes nonsense to it gives nobody a badge.
//! `badges.rules.json` limits the list: nobody can page through it, and entries older than 20 minutes can't be read.
use crate::error::{Error, Result};
use crate::net::{Http, Service};
use serde_json::{Map, Value, json};
use url::Url;

/// The list of this release. Without one, players only see their own badge.
const ADDRESS: Option<&str> = Some("https://northstar-launcher-default-rtdb.europe-west1.firebasedatabase.app");
pub fn address() -> Option<Url> { ADDRESS.and_then(crate::access::parse) }
/// How many players one question may name.
pub const AT_ONCE: usize = 10;

/// Whose names get the badge in the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown { Nobody, /// Only the player's own, for which nothing is sent or looked up: this build has no list.
    Own, Everybody }
pub fn shown(http: &Http) -> Shown { if !http.privacy().badges { Shown::Nobody } else if http.badges().is_some() { Shown::Everybody } else { Shown::Own } }
/// Switched on by the player, in a build that has a list.
pub fn on(http: &Http) -> bool { http.badges().is_some() && http.privacy().badges }

fn entry(http: &Http, id: &str) -> Result<String> {
    if id.len() != 32 || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) { return Err(Error::invalid("That is not a player ID")); }
    let base = http.badges().ok_or_else(|| Error::Setup("This build has no badge list.".into()))?;
    Ok(format!("{base}v1/{id}.json"))
}
fn proof(v: &Value) -> Option<Value> {
    let text = |k: &str, most: usize| v[k].as_str().filter(|s| !s.is_empty() && s.len() <= most && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=')));
    Some(json!({ "e": v["e"].as_i64().filter(|e| *e > 0)?, "k": text("k", 800)?, "m": text("m", 1400)?, "s": text("s", 800)? }))
}
fn refused(http: &Http, status: u16) -> Error { Error::Http { status, host: http.badges().and_then(|u| u.host_str()).unwrap_or("").into() } }

/// Say that this player is here, for the next minutes.
pub fn share(http: &Http, id: &str, with: &Value) -> Result<()> {
    let mut v = proof(with).ok_or_else(|| Error::invalid("The proof for the badge is malformed"))?;
    // The server fills in its own time.
    v["t"] = json!({ ".sv": "timestamp" });
    let r = http.put(Service::Badges, &format!("{}?print=silent", entry(http, id)?), v.to_string().as_bytes())?;
    if (200..300).contains(&r.status) { Ok(()) } else { Err(refused(http, r.status)) }
}
/// Remove the entry again. Also works right after the player has switched the badge off.
pub fn withdraw(http: &Http, id: &str) -> Result<()> { http.delete(Service::Badges, &entry(http, id)?).map(drop) }
/// The proofs of those players who have one. The game has to check them.
pub fn look<'a>(http: &Http, ids: impl Iterator<Item = &'a str>) -> Result<Map<String, Value>> {
    let mut found = Map::new();
    for id in ids.take(AT_ONCE) {
        let r = http.get(Service::Badges, &entry(http, id)?)?;
        match r.status {
            200 => { if let Some(p) = serde_json::from_slice::<Value>(&r.body).ok().as_ref().and_then(proof) { found.insert(id.into(), p); } }
            // An entry that is too old.
            401 => {}
            s => return Err(refused(http, s)),
        }
    }
    Ok(found)
}