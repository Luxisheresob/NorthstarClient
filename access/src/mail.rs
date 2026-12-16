//! Sending mail. Errors are reduced to a short reason without addresses or message text.
use crate::config::{Config, Delivery, Smtp, Tls};
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Mail { pub to: String, pub subject: String, pub text: String }

pub trait Mailer: Send + Sync {
    /// "smtp", "preview" or "unavailable".
    fn kind(&self) -> &'static str;
    fn send(&self, m: &Mail) -> Result<(), String>;
}

struct Server { from: String, transport: SmtpTransport }
impl Mailer for Server {
    fn kind(&self) -> &'static str { "smtp" }
    fn send(&self, m: &Mail) -> Result<(), String> {
        let msg = Message::builder().from(format!("NorthstarClient <{}>", self.from).parse().map_err(|_| "the sender address is not valid")?).to(m.to.parse().map_err(|_| "the address is not valid")?)
            .subject(&m.subject).header(ContentType::TEXT_PLAIN).body(m.text.clone()).map_err(|_| "the message could not be written")?;
        self.transport.send(&msg).map(drop).map_err(|e| if e.is_timeout() { "the mail server did not answer in time" } else if e.is_permanent() { "the mail server refused the message" } else { "the mail server could not be used" }.into())
    }
}

/// Development: messages are written to a folder instead of being sent.
struct Preview(PathBuf);
impl Mailer for Preview {
    fn kind(&self) -> &'static str { "preview" }
    fn send(&self, m: &Mail) -> Result<(), String> {
        let n = time::OffsetDateTime::now_utc().unix_timestamp_nanos();
        std::fs::create_dir_all(&self.0).and_then(|_| std::fs::write(self.0.join(format!("{n}.txt")), format!("NOT SENT. Local preview.\nTo: {}\nSubject: {}\n\n{}", m.to, m.subject, m.text))).map_err(|_| "the preview folder can't be written".into())
    }
}
struct Nobody;
impl Mailer for Nobody { fn kind(&self) -> &'static str { "unavailable" } fn send(&self, _: &Mail) -> Result<(), String> { Err("no mail provider is configured".into()) } }

pub fn mailer(c: &Config) -> Result<Box<dyn Mailer>, String> {
    Ok(match &c.delivery {
        Delivery::Smtp(Smtp { host, port, tls, user, password }) => {
            // Both variants refuse to continue without encryption.
            let b = match tls { Tls::StartTls => SmtpTransport::starttls_relay(host), Tls::Tls => SmtpTransport::relay(host) }.map_err(|_| "the mail server name is not valid")?;
            Box::new(Server { from: c.from.clone(), transport: b.port(*port).credentials(Credentials::new(user.clone(), password.clone())).timeout(Some(Duration::from_secs(20))).build() })
        }
        Delivery::Preview => Box::new(Preview(c.data.join("outbox"))),
        Delivery::Unavailable(_) => Box::new(Nobody),
    })
}
