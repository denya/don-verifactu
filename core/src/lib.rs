//! Pure rules of VERI\*FACTU billing records.
//!
//! Nothing here reads a clock, a file, a socket or a certificate. Every value that reaches a record has a type that can
//! only hold what the AEAT accepts, so sealing a record cannot fail.

mod chain;
mod money;
#[cfg(kani)]
mod proofs;
mod qr;
mod record;
mod text;
mod time;
mod vat;
mod xml;

pub use chain::{AltaFields, CancelFields, Hash, Link};
pub use money::{Cents, Rate};
pub use qr::qr_url;
pub use record::{
    Alta, AltaParts, Correction, Exemption, IdKind, InvoiceId, Kind, Line, NoSubject, Party, PartyId, Prior, Rectified,
    RectifyCode, Regime, Rejected, Sealed, Software, Tax, seal, seal_cancellation,
};
pub use text::{Country, Nif, SeriesNumber, Text};
pub use time::{Date, Stamp};

/// Where records go. The two never share a chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    /// The AEAT's external test portal.
    Test,
    /// The real service: every record is legally binding.
    Production,
}

/// Why a value cannot be part of a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invalid {
    /// Name of the offending field.
    pub field: &'static str,
    /// What is wrong, in words for the person who issues the invoice.
    pub reason: String,
}

impl Invalid {
    pub(crate) fn new(field: &'static str, reason: impl Into<String>) -> Self {
        Self { field, reason: reason.into() }
    }
}

impl core::fmt::Display for Invalid {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.field, self.reason)
    }
}

impl core::error::Error for Invalid {}
