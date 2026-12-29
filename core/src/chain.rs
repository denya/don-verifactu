use core::fmt;

use sha2::{Digest, Sha256};

use crate::{Date, Nif, SeriesNumber};

/// A SHA-256 digest in the form that the AEAT asks for: 64 upper-case hexadecimal digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hash(String);

impl Hash {
    fn of(canonical: &str) -> Self {
        Self(format!("{:X}", Sha256::digest(canonical.as_bytes())))
    }

    /// Reads a stored digest.
    pub fn parse(hex: &str) -> Option<Self> {
        let ok = hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F'));
        ok.then(|| Self(hex.to_owned()))
    }

    /// The digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the next record states about the one before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    /// Issuer of the invoice of the record.
    pub issuer: Nif,
    /// Series and number of that invoice.
    pub number: SeriesNumber,
    /// Date of issue of that invoice.
    pub date: Date,
    /// Digest of the record.
    pub hash: Hash,
}

/// The hashed fields of a record that registers an invoice, as its XML writes them.
///
/// Source: AEAT, «Especificaciones técnicas para generación de la huella», v0.1.2.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs, reason = "the names are those of the specification")]
pub struct AltaFields<'a> {
    pub issuer: &'a str,
    pub number: &'a str,
    pub date: &'a str,
    pub kind: &'a str,
    pub tax: &'a str,
    pub total: &'a str,
    pub previous: &'a str,
    pub at: &'a str,
}

impl AltaFields<'_> {
    /// The string that is hashed.
    pub fn canonical(&self) -> String {
        format!(
            "IDEmisorFactura={}&NumSerieFactura={}&FechaExpedicionFactura={}&TipoFactura={}&CuotaTotal={}&ImporteTotal={}&Huella={}&FechaHoraHusoGenRegistro={}",
            self.issuer.trim(),
            self.number.trim(),
            self.date.trim(),
            self.kind.trim(),
            self.tax.trim(),
            self.total.trim(),
            self.previous.trim(),
            self.at.trim()
        )
    }

    /// The digest of the record.
    pub fn hash(&self) -> Hash {
        Hash::of(&self.canonical())
    }
}

/// The hashed fields of a record that cancels an invoice.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs, reason = "the names are those of the specification")]
pub struct CancelFields<'a> {
    pub issuer: &'a str,
    pub number: &'a str,
    pub date: &'a str,
    pub previous: &'a str,
    pub at: &'a str,
}

impl CancelFields<'_> {
    /// The string that is hashed.
    pub fn canonical(&self) -> String {
        format!(
            "IDEmisorFacturaAnulada={}&NumSerieFacturaAnulada={}&FechaExpedicionFacturaAnulada={}&Huella={}&FechaHoraHusoGenRegistro={}",
            self.issuer.trim(),
            self.number.trim(),
            self.date.trim(),
            self.previous.trim(),
            self.at.trim()
        )
    }

    /// The digest of the record.
    pub fn hash(&self) -> Hash {
        Hash::of(&self.canonical())
    }
}
