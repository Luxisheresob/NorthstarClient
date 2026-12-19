//! Microsoft sign-in with the OAuth 2.0 device authorization flow, then Xbox Live, XSTS and Minecraft
//! services. The player types a code on Microsoft's own page; NorthstarClient never sees a password.
//! Refresh tokens live in Windows Credential Manager, access tokens only in memory.
use crate::error::{Error, Result};
use crate::jobs::JobCtx;
use crate::launch::Session;
use crate::net::{Http, Reply, Service};
use crate::paths::{Paths, now_unix, read_private_or_recover, write_private};
use crate::sys::SecretStore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const AUTHORITY: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account { pub uuid: String, pub name: String, pub added: i64, pub last_verified: i64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts { pub list: Vec<Account>, pub selected: Option<String> }
impl Accounts {
    pub fn load(paths: &Paths) -> (Self, Option<String>) { read_private_or_recover(&paths.accounts()) }
    pub fn save(&self, paths: &Paths) -> Result<()> { write_private(&paths.accounts(), self) }
    pub fn current(&self) -> Option<&Account> { self.list.iter().find(|a| Some(&a.uuid) == self.selected.as_ref()) }
    pub fn upsert(&mut self, a: Account) {
        self.selected = Some(a.uuid.clone());
        match self.list.iter_mut().find(|x| x.uuid == a.uuid) { Some(x) => { x.name = a.name; x.last_verified = a.last_verified } None => self.list.push(a) }
    }
    pub fn remove(&mut self, uuid: &str) {
        self.list.retain(|a| a.uuid != uuid);
        if self.selected.as_deref() == Some(uuid) { self.selected = self.list.first().map(|a| a.uuid.clone()); }
    }
}

/// NorthstarClient's own registration at Microsoft. It only names the app, so it can be public.
pub const APP_ID: &str = "dabbc00a-66e6-4c22-829b-e2f474443f20";

/// Client IDs are GUIDs. They identify the app and are not secret.
pub fn check_client_id(id: &str) -> Result<String> {
    let id = id.trim();
    if id.is_empty() {
        return Err(Error::Setup("Sign-in is not set up yet. NorthstarClient needs the Application (client) ID of a Microsoft Entra app that Mojang has approved for Minecraft services. Add it in Settings › Accounts.".into()));
    }
    uuid::Uuid::parse_str(id).map(|u| u.hyphenated().to_string()).map_err(|_| Error::invalid("A client ID looks like 00000000-0000-0000-0000-000000000000"))
}

#[derive(Clone, Debug, Deserialize)]
pub struct DeviceCode { device_code: String, pub user_code: String, pub verification_uri: String, pub expires_in: u64, #[serde(default = "five")] interval: u64 }
fn five() -> u64 { 5 }
#[derive(Deserialize)]
struct TokenReply { access_token: String, #[serde(default)] refresh_token: Option<String> }

fn form(pairs: &[(&str, &str)]) -> Vec<u8> { url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish().into_bytes() }
fn post_form(http: &Http, path: &str, pairs: &[(&str, &str)]) -> Result<Reply> { http.post(Service::Microsoft, &format!("{AUTHORITY}/{path}"), "application/x-www-form-urlencoded", &form(pairs)) }
fn err_code(r: &Reply) -> (String, String) {
    let v: Value = serde_json::from_slice(&r.body).unwrap_or_default();
    (v["error"].as_str().unwrap_or("").into(), v["error_description"].as_str().unwrap_or("").lines().next().unwrap_or("").into())
}
fn oauth_error(r: &Reply) -> Error {
    let (code, desc) = err_code(r);
    Error::Auth(match code.as_str() {
        _ if desc.contains("AADSTS700016") || desc.contains("AADSTS90002") || code == "invalid_client" && desc.contains("not found") => "Microsoft does not know this client ID. Check the Application (client) ID in Settings › Accounts.".into(),
        "unauthorized_client" | "invalid_client" => "Microsoft refused this app registration. In Microsoft Entra, it must allow personal Microsoft accounts and have “Allow public client flows” turned on.".into(),
        "authorization_declined" | "access_denied" => "Sign-in was declined on the Microsoft page.".into(),
        "expired_token" | "code_expired" => "The code expired before it was used. Start sign-in again for a new one.".into(),
        "invalid_grant" => "Your saved sign-in has expired or was revoked. Sign in again.".into(),
        "" => format!("Microsoft answered with error {}", r.status),
        c => format!("Microsoft sign-in failed ({c})"),
    })
}

pub fn begin(http: &Http, client_id: &str) -> Result<DeviceCode> {
    let id = check_client_id(client_id)?;
    let r = post_form(http, "devicecode", &[("client_id", &id), ("scope", SCOPE)])?;
    if r.status != 200 { return Err(oauth_error(&r)); }
    let d: DeviceCode = serde_json::from_slice(&r.body)?;
    let host = url::Url::parse(&d.verification_uri).ok().filter(|u| u.scheme() == "https").and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default();
    if !["www.microsoft.com", "microsoft.com", "login.microsoftonline.com", "login.live.com"].contains(&host.as_str()) {
        return Err(Error::Blocked("the sign-in page is not on a Microsoft address".into()));
    }
    Ok(d)
}

fn poll(http: &Http, client_id: &str, d: &DeviceCode, ctx: &JobCtx) -> Result<TokenReply> {
    let deadline = std::time::Instant::now() + Duration::from_secs(d.expires_in);
    let mut every = d.interval.max(1);
    loop {
        ctx.cancel.sleep(Duration::from_secs(every))?;
        if std::time::Instant::now() > deadline { return Err(Error::Auth("The code expired before it was used. Start sign-in again for a new one.".into())); }
        let r = match post_form(http, "token", &[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", client_id), ("device_code", &d.device_code)]) { Ok(r) => r, Err(Error::Network(_)) => continue, Err(e) => return Err(e) };
        if r.status == 200 { return Ok(serde_json::from_slice(&r.body)?); }
        match err_code(&r).0.as_str() { "authorization_pending" => {} "slow_down" => every += 5, _ => return Err(oauth_error(&r)) }
    }
}

fn post_json(http: &Http, url: &str, body: &Value) -> Result<Reply> { http.post(Service::Microsoft, url, "application/json", body.to_string().as_bytes()) }

pub fn xsts_message(code: u64) -> String {
    match code {
        2148916227 => "This account is banned from Xbox Live.".into(),
        2148916229 => "A parent or guardian has to allow online play for this account at account.microsoft.com/family.".into(),
        2148916233 => "This Microsoft account has no Xbox profile yet. Create one at xbox.com, then sign in again.".into(),
        2148916235 => "Xbox Live is not available in this account's country or region.".into(),
        2148916236 | 2148916237 => "This account needs adult verification on xbox.com first.".into(),
        2148916238 => "This is a child account. An adult has to add it to a Microsoft family before it can be used.".into(),
        c => format!("Xbox Live refused the sign-in (code {c})"),
    }
}

/// Microsoft token to verified Minecraft session, including the ownership check.
fn minecraft_session(http: &Http, ms_token: &str, ctx: &JobCtx) -> Result<(Session, u64)> {
    let bad = |what: &str| Error::Auth(format!("{what} sent an unexpected answer. Try again later."));
    ctx.stage("Signing in to Xbox Live", 0, 0);
    let r = post_json(http, "https://user.auth.xboxlive.com/user/authenticate", &json!({"Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_token}")}, "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"}))?;
    if r.status != 200 { return Err(Error::Auth(format!("Xbox Live did not accept the sign-in (error {})", r.status))); }
    let xbl: Value = serde_json::from_slice(&r.body)?;
    ctx.check()?;
    let r = post_json(http, "https://xsts.auth.xboxlive.com/xsts/authorize", &json!({"Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl["Token"].as_str().ok_or_else(|| bad("Xbox Live"))?]}, "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"}))?;
    let xsts: Value = serde_json::from_slice(&r.body).unwrap_or_default();
    if r.status != 200 { return Err(Error::Auth(xsts_message(xsts["XErr"].as_u64().unwrap_or(r.status as u64)))); }
    let (token, claims) = (xsts["Token"].as_str().ok_or_else(|| bad("Xbox Live"))?, &xsts["DisplayClaims"]["xui"][0]);
    let uhs = claims["uhs"].as_str().ok_or_else(|| bad("Xbox Live"))?;
    ctx.check()?;
    ctx.stage("Signing in to Minecraft", 0, 0);
    let r = post_json(http, "https://api.minecraftservices.com/authentication/login_with_xbox", &json!({"identityToken": format!("XBL3.0 x={uhs};{token}")}))?;
    if r.status == 403 {
        return Err(Error::Setup("Minecraft's service did not accept this launcher. Mojang has to approve the app registration that a launcher uses. This is not a problem with your account. Try again later, or look for news at https://northstarclient.web.app".into()));
    }
    if r.status != 200 { return Err(Error::Auth(format!("Minecraft services did not accept the sign-in (error {})", r.status))); }
    #[derive(Deserialize)]
    struct Mc { access_token: String, #[serde(default)] expires_in: u64 }
    let mc: Mc = serde_json::from_slice(&r.body)?;
    ctx.stage("Checking game ownership", 0, 0);
    let own = http.get_authorized(Service::Microsoft, "https://api.minecraftservices.com/entitlements/mcstore", &mc.access_token)?;
    let items: Value = serde_json::from_slice(&own.body).unwrap_or_default();
    let owns = own.status == 200 && items["items"].as_array().is_some_and(|a| a.iter().any(|i| matches!(i["name"].as_str(), Some("game_minecraft" | "product_minecraft"))));
    let prof = http.get_authorized(Service::Microsoft, "https://api.minecraftservices.com/minecraft/profile", &mc.access_token)?;
    // Game Pass players have a profile although the entitlement list can be empty.
    if prof.status == 404 {
        return Err(Error::Auth(if owns { "This account owns Minecraft but has no player name yet. Choose one at minecraft.net, then sign in again.".into() } else { "This Microsoft account does not own Minecraft: Java Edition.".to_string() }));
    }
    if prof.status != 200 { return Err(Error::Auth(format!("The Minecraft profile could not be loaded (error {})", prof.status))); }
    let p: Value = serde_json::from_slice(&prof.body)?;
    let (Some(id), Some(name)) = (p["id"].as_str(), p["name"].as_str()) else { return Err(bad("Minecraft services")) };
    if uuid::Uuid::parse_str(id).is_err() || name.is_empty() || name.len() > 32 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') { return Err(bad("Minecraft services")); }
    let s = Session { name: name.into(), uuid: id.into(), access_token: mc.access_token, xuid: claims["xid"].as_str().unwrap_or("").into(), demo: false };
    Ok((s, mc.expires_in))
}

fn finish(http: &Http, secrets: &dyn SecretStore, t: TokenReply, ctx: &JobCtx) -> Result<(Account, Session, u64)> {
    let (s, expires) = minecraft_session(http, &t.access_token, ctx)?;
    if let Some(r) = &t.refresh_token { secrets.set(&s.uuid, r)?; }
    Ok((Account { uuid: s.uuid.clone(), name: s.name.clone(), added: now_unix(), last_verified: now_unix() }, s, expires))
}

/// Wait for the player to finish on Microsoft's page, then verify the account.
pub fn complete(http: &Http, secrets: &dyn SecretStore, client_id: &str, d: &DeviceCode, ctx: &JobCtx) -> Result<(Account, Session, u64)> {
    ctx.stage("Waiting for you to enter the code on Microsoft's page", 0, 0);
    let t = poll(http, &check_client_id(client_id)?, d, ctx)?;
    finish(http, secrets, t, ctx)
}

/// Renew the session of a known account from its stored refresh token.
pub fn refresh(http: &Http, secrets: &dyn SecretStore, client_id: &str, uuid: &str, ctx: &JobCtx) -> Result<(Account, Session, u64)> {
    let id = check_client_id(client_id)?;
    ctx.stage("Renewing your sign-in", 0, 0);
    let token = secrets.get(uuid)?.ok_or_else(|| Error::Auth("No saved sign-in was found for this account. Sign in again.".into()))?;
    let r = post_form(http, "token", &[("grant_type", "refresh_token"), ("client_id", &id), ("refresh_token", &token), ("scope", SCOPE)])?;
    if r.status != 200 { return Err(oauth_error(&r)); }
    let (a, s, e) = finish(http, secrets, serde_json::from_slice(&r.body)?, ctx)?;
    if a.uuid != uuid { return Err(Error::Auth("Microsoft returned a different account. Remove this account and sign in again.".into())); }
    Ok((a, s, e))
}
