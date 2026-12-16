//! Everything is set through environment variables. The mail password can also come from a file, which is how
//! most secret stores hand over a secret. Nothing here is ever printed.
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tls { StartTls, Tls }

#[derive(Clone)]
pub struct Smtp { pub host: String, pub port: u16, pub tls: Tls, pub user: String, pub password: String }
impl std::fmt::Debug for Smtp { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Smtp({}:{})", self.host, self.port) } }

#[derive(Clone, Debug)]
pub enum Delivery {
    Smtp(Smtp),
    /// Development only: messages become text files in `<data>/outbox`.
    Preview,
    /// Why no mail can be sent. The service then accepts no requests.
    Unavailable(String),
}

#[derive(Clone, Debug)]
pub struct Config { pub bind: String, pub public_url: String, pub data: PathBuf, pub from: String, pub admin: String, pub delivery: Delivery, pub trust_proxy: bool }

pub const PREFIX: &str = "NORTHSTAR_ACCESS_";

impl Config {
    /// `get` looks up a variable without its prefix.
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let get = |k: &str| get(k).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        let on = |k: &str| get(k).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        let bind = get("BIND").unwrap_or_else(|| "127.0.0.1:8787".into());
        let local = bind.parse::<std::net::SocketAddr>().map_err(|_| format!("{PREFIX}BIND must look like 127.0.0.1:8787"))?.ip().is_loopback();
        let public_url = get("PUBLIC_URL").unwrap_or_else(|| format!("http://{bind}")).trim_end_matches('/').to_owned();
        let own = ["http://127.0.0.1:", "http://localhost:", "http://[::1]:"].iter().any(|p| public_url.starts_with(p));
        if !public_url.starts_with("https://") && !own { return Err(format!("{PREFIX}PUBLIC_URL must start with https://, because its links carry one-time secrets")); }
        let dev = on("DEV");
        if dev && !(local && own) { return Err(format!("{PREFIX}DEV only works on this computer: remove it, or keep BIND and PUBLIC_URL on 127.0.0.1")); }
        let (from, admin) = (get("FROM").unwrap_or_default(), get("ADMIN").unwrap_or_default());
        for (k, v) in [("FROM", &from), ("ADMIN", &admin)] { if !v.is_empty() && crate::address(v).is_none() { return Err(format!("{PREFIX}{k} is not a valid email address")); } }
        let password = match (get("SMTP_PASSWORD"), get("SMTP_PASSWORD_FILE")) {
            (Some(p), _) => Some(p),
            (None, Some(f)) => Some(std::fs::read_to_string(&f).map_err(|_| format!("The file named in {PREFIX}SMTP_PASSWORD_FILE can't be read"))?.trim().to_owned()),
            _ => None,
        };
        let tls = match get("SMTP_TLS").as_deref() { None | Some("starttls") => Tls::StartTls, Some("tls") => Tls::Tls, Some(_) => return Err(format!("{PREFIX}SMTP_TLS must be starttls or tls")) };
        let port = match get("SMTP_PORT") { Some(p) => p.parse().map_err(|_| format!("{PREFIX}SMTP_PORT must be a number"))?, None => if tls == Tls::Tls { 465 } else { 587 } };
        let delivery = match (get("SMTP_HOST"), get("SMTP_USER"), password) {
            (Some(host), Some(user), Some(password)) if !from.is_empty() && !admin.is_empty() => Delivery::Smtp(Smtp { host, port, tls, user, password }),
            _ if dev => Delivery::Preview,
            (h, u, p) => {
                let missing: Vec<_> = [("SMTP_HOST", h.is_none()), ("SMTP_USER", u.is_none()), ("SMTP_PASSWORD", p.is_none()), ("FROM", from.is_empty()), ("ADMIN", admin.is_empty())].into_iter().filter(|x| x.1).map(|x| format!("{PREFIX}{}", x.0)).collect();
                Delivery::Unavailable(format!("not set: {}", missing.join(", ")))
            }
        };
        let (from, admin) = if matches!(delivery, Delivery::Preview) { (if from.is_empty() { "northstar@example.invalid".into() } else { from }, if admin.is_empty() { "admin@example.invalid".into() } else { admin }) } else { (from, admin) };
        Ok(Config { bind, public_url, data: get("DATA").map(PathBuf::from).unwrap_or_else(|| "access-data".into()), from, admin, delivery, trust_proxy: on("TRUST_PROXY") })
    }
    pub fn from_env() -> Result<Config, String> { Self::read(|k| std::env::var(format!("{PREFIX}{k}")).ok()) }
}
