use serde::Serialize;

/// What the caller should do about a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Class {
    /// The request is wrong: correct it.
    InvalidInput,
    /// The request contradicts what is already recorded.
    Conflict,
    /// The agent is not set up for this yet.
    Setup,
    /// The certificate cannot be used.
    Certificate,
    /// The local files cannot be read or written.
    Store,
    /// The AEAT did not answer or answered something else. Records stay queued.
    Network,
}

/// A failure, as the caller reads it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Fail {
    pub(crate) class: Class,
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl Fail {
    pub(crate) fn new(class: Class, code: &'static str, message: impl Into<String>) -> Self {
        Self { class, code, message: message.into() }
    }
}

impl From<verifactu_core::Invalid> for Fail {
    fn from(e: verifactu_core::Invalid) -> Self {
        Self::new(Class::InvalidInput, e.field, e.reason)
    }
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Self {
        Self::new(Class::Store, "io", e.to_string())
    }
}

impl From<&serde_json::Error> for Fail {
    fn from(e: &serde_json::Error) -> Self {
        Self::new(Class::InvalidInput, "json", e.to_string())
    }
}

impl From<serde_json::Error> for Fail {
    fn from(e: serde_json::Error) -> Self {
        Self::from(&e)
    }
}
