//! One error type for the whole launcher. Messages are written for players, not developers.
use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Cancelled,
    /// Could not reach a server, or the connection dropped.
    Network(String),
    /// The server answered with an error status.
    Http { status: u16, host: String },
    /// A request or file was refused by one of NorthstarClient's own safety rules.
    Blocked(String),
    /// A download or file did not match its published size or checksum.
    Integrity(String),
    /// Data that could not be understood or is not allowed.
    Invalid(String),
    Io(String),
    DiskFull(String),
    /// Sign-in problem with an explanation of the exact requirement.
    Auth(String),
    /// Something the player has to do or set up first.
    Setup(String),
}

impl Error {
    pub fn io(context: impl fmt::Display, e: std::io::Error) -> Self {
        // ERROR_HANDLE_DISK_FULL (39) and ERROR_DISK_FULL (112)
        if matches!(e.raw_os_error(), Some(39 | 112)) || e.kind() == std::io::ErrorKind::StorageFull {
            Error::DiskFull(format!("{context}: the drive is full"))
        } else {
            Error::Io(format!("{context}: {e}"))
        }
    }
    pub fn invalid(m: impl Into<String>) -> Self {
        Error::Invalid(m.into())
    }
    pub fn is_transient(&self) -> bool {
        match self {
            Error::Network(_) | Error::Integrity(_) => true,
            Error::Http { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }
    /// What the player can do next.
    pub fn hint(&self) -> &'static str {
        match self {
            Error::Cancelled => "Nothing was changed. You can start it again at any time.",
            Error::Network(_) => "Check your internet connection, then retry.",
            Error::Http { status: 429, .. } => "The service is asking us to slow down. Wait a minute, then retry.",
            Error::Http { status, .. } if *status >= 500 => "The service is having problems. Try again later.",
            Error::Http { .. } => "The service refused the request. Retrying may not help.",
            Error::Blocked(_) => "NorthstarClient stopped this to keep your files safe. Nothing was installed.",
            Error::Integrity(_) => "The file was discarded. Retry to download a fresh copy.",
            Error::Invalid(_) => "Nothing was changed. Check the file or value and try again.",
            Error::Io(_) => "Make sure the file is not open in another program and that you can write to the folder.",
            Error::DiskFull(_) => "Free up some space on the drive, then retry.",
            Error::Auth(_) => "You can try signing in again from Settings › Accounts.",
            Error::Setup(_) => "Complete the step above, then retry.",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Cancelled => f.write_str("Cancelled"),
            Error::Network(m) => write!(f, "Connection problem: {m}"),
            Error::Http { status, host } => write!(f, "{host} answered with error {status}"),
            Error::Blocked(m) => write!(f, "Blocked: {m}"),
            Error::Integrity(m) => write!(f, "Verification failed: {m}"),
            Error::Invalid(m) | Error::Io(m) | Error::DiskFull(m) | Error::Auth(m) | Error::Setup(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for Error {}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Invalid(format!("Unexpected data format ({e})"))
    }
}
impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Invalid(format!("The archive is damaged or not a ZIP file ({e})"))
    }
}
