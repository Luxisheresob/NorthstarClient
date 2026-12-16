//! The web server around the service. It speaks plain HTTP and belongs behind a reverse proxy with HTTPS.
use northstar_access::config::{Config, Delivery};
use northstar_access::{Request, Service, mail};
use std::io::Read;
use std::sync::Arc;
use tiny_http::{Header, Method, Response, Server};

fn main() {
    if let Err(e) = run() { eprintln!("northstar-access can't start: {e}"); std::process::exit(1); }
}

fn run() -> Result<(), String> {
    let cfg = Config::from_env()?;
    let (bind, url, trust, data) = (cfg.bind.clone(), cfg.public_url.clone(), cfg.trust_proxy, cfg.data.clone());
    match &cfg.delivery {
        Delivery::Smtp(_) => eprintln!("Email: sent through the configured provider."),
        Delivery::Preview => eprintln!("Email: DEVELOPMENT PREVIEW. Nothing is sent. Messages are written to {}", data.join("outbox").display()),
        Delivery::Unavailable(why) => eprintln!("Email: NOT AVAILABLE ({why}). Requests are refused until it is set up."),
    }
    let mailer = mail::mailer(&cfg)?;
    let service = Arc::new(Service::new(cfg, mailer, Box::new(|| time::OffsetDateTime::now_utc().unix_timestamp()))?);
    let server = Arc::new(Server::http(&bind).map_err(|e| format!("{bind} can't be used: {e}"))?);
    eprintln!("Listening on {bind}. Admin page: {url}/admin");
    let threads: Vec<_> = (0..8).map(|_| { let (s, v) = (server.clone(), service.clone()); std::thread::spawn(move || while let Ok(r) = s.recv() { answer(&v, r, trust); }) }).collect();
    for t in threads { let _ = t.join(); }
    Ok(())
}

fn answer(service: &Service, mut r: tiny_http::Request, trust_proxy: bool) {
    let head = |n: &str| r.headers().iter().find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(n)).map(|h| h.value.as_str().to_owned());
    let method = match r.method() { Method::Get => "GET", Method::Post => "POST", _ => "" };
    let path = r.url().split('?').next().unwrap_or("").to_owned();
    // The last entry is the one our own proxy added; earlier ones can be made up by the visitor.
    let ip = head("X-Forwarded-For").filter(|_| trust_proxy).and_then(|v| v.rsplit(',').next().map(|x| x.trim().to_owned())).or_else(|| r.remote_addr().map(|a| a.ip().to_string())).unwrap_or_default();
    let cookie = head("Cookie").and_then(|c| c.split(';').find_map(|p| p.trim().strip_prefix("ns_admin=").map(str::to_owned)));
    let origin = head("Origin");
    let mut body = vec![];
    let read = r.as_reader().take(8193).read_to_end(&mut body);
    let reply = if read.is_err() || body.len() > 8192 { northstar_access::Reply { status: 413, kind: "application/json", body: br#"{"error":"The request is too large."}"#.to_vec(), cookie: None } } else { service.handle(&Request { method, path: &path, body: &body, ip: &ip, cookie: cookie.as_deref(), origin: origin.as_deref() }) };
    let mut res = Response::from_data(reply.body).with_status_code(reply.status);
    let mut add = |k: &str, v: &str| if let Ok(h) = Header::from_bytes(k, v) { res.add_header(h); };
    for (k, v) in [("Content-Type", reply.kind), ("Cache-Control", "no-store"), ("X-Content-Type-Options", "nosniff"), ("Referrer-Policy", "no-referrer"), ("X-Frame-Options", "DENY"), ("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")] { add(k, v); }
    if service.https() { add("Strict-Transport-Security", "max-age=31536000"); }
    if let Some(c) = &reply.cookie { add("Set-Cookie", &service.set_cookie(c)); }
    let _ = r.respond(res);
}
