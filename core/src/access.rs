//! Optional: ask the project for access with an email address. The server part is the `access` crate.
//!
//! This is no Minecraft sign-in. Nothing in this file is read when a game starts, and no answer from the
//! service can replace the Microsoft sign-in or the ownership check in `account`.
use crate::error::{Error, Result};
use crate::net::{Http, Reply, Service};
use crate::paths::now_unix;
use crate::sys::SecretStore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

/// Set when the project builds a release with its own access service: `NORTHSTAR_ACCESS_URL=https://…`.
const ADDRESS: Option<&str> = option_env!("NORTHSTAR_ACCESS_URL");
const KEY: &str = "access";

/// The service of this build. Only a plain HTTPS address counts.
pub fn address() -> Option<Url> { ADDRESS.and_then(parse) }
pub fn parse(raw: &str) -> Option<Url> {
    Url::parse(raw.trim()).ok().filter(|u| u.scheme() == "https" && u.port().is_none() && u.username().is_empty() && u.password().is_none() && u.path() == "/" && u.query().is_none() && u.host_str().is_some_and(|h| h.contains('.')))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status { Pending, Approved, Rejected }

/// Kept in the operating system's credential store, because it holds an address and a secret.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Confirmed { session: String, pub email: String, pub status: Status, pub checked: i64 }
impl std::fmt::Debug for Confirmed { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Confirmed({:?})", self.status) } }

/// A code is on its way.
#[derive(Clone)]
pub struct Ticket { secret: String, pub email: String, /// The service runs in development mode and sends nothing.
    pub preview: bool }

fn call(http: &Http, path: &str, body: Value) -> Result<Value> {
    let base = http.access().ok_or_else(|| Error::Setup("This build has no access service.".into()))?;
    let url = base.join(path).map_err(|_| Error::invalid("The address of the access service is malformed"))?;
    let Reply { status, body } = http.post(Service::Access, url.as_str(), "application/json", body.to_string().as_bytes())?;
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if (200..300).contains(&status) { return Ok(v); }
    // The service explains itself in one sentence. It is shown as plain text and kept short.
    match v["error"].as_str() {
        Some(e) => Err(if status == 401 { Error::Auth(tidy(e)) } else { Error::Invalid(tidy(e)) }),
        None => Err(Error::Http { status, host: base.host_str().unwrap_or("").into() }),
    }
}
fn tidy(s: &str) -> String { s.chars().filter(|c| !c.is_control()).take(240).collect() }
fn text(v: &Value, k: &str) -> Result<String> { v[k].as_str().filter(|s| !s.is_empty() && s.len() <= 300).map(str::to_owned).ok_or_else(|| Error::invalid("The access service sent an answer that NorthstarClient doesn't understand")) }
fn read(v: &Value, session: String) -> Result<Confirmed> {
    Ok(Confirmed { session, email: tidy(&text(v, "email")?), status: serde_json::from_value(v["status"].clone()).map_err(|_| Error::invalid("The access service sent an unknown status"))?, checked: now_unix() })
}

/// Ask for a code. `before` is the previous request; its code stops working.
pub fn request(http: &Http, email: &str, before: Option<&Ticket>) -> Result<Ticket> {
    let email = email.trim();
    let v = call(http, "/api/request", json!({ "email": email, "replace": before.map(|t| t.secret.as_str()).unwrap_or("") }))?;
    Ok(Ticket { secret: text(&v, "ticket")?, email: email.into(), preview: v["delivery"] == "preview" })
}
/// Confirm the address with the code, and remember the confirmation on this computer.
pub fn verify(http: &Http, store: &dyn SecretStore, t: &Ticket, code: &str) -> Result<Confirmed> {
    let v = call(http, "/api/verify", json!({ "ticket": t.secret, "code": code.trim() }))?;
    let c = read(&v, text(&v, "session")?)?;
    save(store, &c)?;
    Ok(c)
}
pub fn load(store: &dyn SecretStore) -> Option<Confirmed> { store.get(KEY).ok().flatten().and_then(|s| serde_json::from_str(&s).ok()) }
fn save(store: &dyn SecretStore, c: &Confirmed) -> Result<()> { store.set(KEY, &serde_json::to_string(c)?) }

/// Ask for the current status. A confirmation that the service no longer knows is removed here as well.
pub fn refresh(http: &Http, store: &dyn SecretStore, c: &Confirmed) -> Result<Confirmed> {
    match call(http, "/api/status", json!({ "session": c.session })) {
        Ok(v) => { let c = read(&v, c.session.clone())?; save(store, &c)?; Ok(c) }
        Err(e) => { if matches!(e, Error::Auth(_)) { store.delete(KEY)?; } Err(e) }
    }
}
/// Delete the address from the service, then from this computer.
pub fn forget(http: &Http, store: &dyn SecretStore, c: &Confirmed) -> Result<()> {
    match call(http, "/api/forget", json!({ "session": c.session })) { Ok(_) | Err(Error::Auth(_)) => store.delete(KEY), Err(e) => Err(e) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_plain_https_address_counts() {
        assert!(parse("https://access.example.org").is_some());
        for bad in ["", "http://access.example.org", "https://access.example.org:8443", "https://u:p@access.example.org", "https://access.example.org/x", "https://localhost"] { assert!(parse(bad).is_none(), "{bad}"); }
    }
}
