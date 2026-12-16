//! Removes secrets and personal details from any text before it is logged, shown or copied.
use regex_lite::{Captures, Regex};
use std::sync::LazyLock;

static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{4,}(?:\.[A-Za-z0-9_-]*)?", "<token>"),
        (r"(?i)(--(?:accessToken|session|uuid|xuid|clientId)[ =]+)\S+", "${1}<hidden>"),
        (r"(?i)(Session ID is )\S+", "${1}<hidden>)"),
        (r"(?i)(\bBearer\s+)\S+", "${1}<token>"),
        (r"(?i)(XBL3\.0 x=)\S+", "${1}<token>"),
        (r#"(?i)("?(?:access_?token|refresh_?token|id_?token|device_code|client_secret|password)"?\s*[:=]\s*"?)[^\s",&}]+"#, "${1}<hidden>"),
        (r#"(?i)(x-api-key"?\s*[:=]\s*"?)[^\s",}]+"#, "${1}<hidden>"),
        (r"\$2[abxy]\$\d\d\$[A-Za-z0-9./]{20,}", "<key>"),
        (r"\bM\.[A-Z0-9]{2,8}_[A-Za-z0-9._!*$-]{20,}", "<token>"),
        (r"\b[\w.+-]+@[\w-]+(?:\.[\w-]+)+\b", "<email>"),
    ]
    .into_iter()
    .map(|(p, r)| (Regex::new(p).expect("redaction rule"), r))
    .collect()
});
static HOME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)([a-z]:(?:\\\\|\\|/)users(?:\\\\|\\|/))([^\\/\r\n"<>|:]+)"#).unwrap());
static IPV4: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})(:\d{1,5})?\b").unwrap());

pub fn redact(text: &str) -> String {
    let mut s = text.to_owned();
    for (re, rep) in RULES.iter() {
        if re.is_match(&s) {
            s = re.replace_all(&s, *rep).into_owned();
        }
    }
    s = HOME.replace_all(&s, "${1}<user>").into_owned();
    IPV4.replace_all(&s, |c: &Captures| {
        let octets: Vec<u32> = (1..=4).filter_map(|i| c[i].parse().ok()).collect();
        // Leave version-like numbers such as 0.0.0.0/127.0.0.1 and anything that is not an address.
        if octets.iter().any(|o| *o > 255) || octets[0] == 127 || octets[0] < 2 { c[0].to_owned() } else { "<address>".to_owned() }
    })
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hides_tokens_paths_and_addresses() {
        let raw = r#"--username Alex --accessToken eyJhbGciOiJ9.eyJzdWIiOiIx.sig --uuid 1234 at C:\Users\Sam Smith\x; refresh_token=M.C5_BAY.0.U.-abcdefghijklmnopqrstuv mail a.b@example.com Connecting to 203.0.113.9, 25565 (Session ID is token:abc:def) x-api-key: s3cr3tkey and $2a$10$abcdefghijklmnopqrstuvwxyz012345"#;
        let r = redact(raw);
        for secret in ["eyJ", "1234", "Sam Smith", "BAY", "example.com", "203.0.113.9", "abc:def", "s3cr3tkey", "qrstuvwxyz0"] {
            assert!(!r.contains(secret), "{secret} leaked in {r}");
        }
        assert!(r.contains("--username Alex") && r.contains(r"\x;"));
    }
    #[test]
    fn keeps_ordinary_lines() {
        for l in ["Loading Minecraft 1.21.11 with Fabric Loader 0.20.1", "binding 127.0.0.1:80", "java 25.0.4+7"] {
            assert_eq!(redact(l), l);
        }
    }
}
