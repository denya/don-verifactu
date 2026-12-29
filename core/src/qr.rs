use core::fmt::Write as _;

use crate::{Cents, Environment, InvoiceId};

/// The address that the QR code of the invoice carries (AEAT, QR specification v0.5.0, section 5.1).
pub fn qr_url(environment: Environment, id: &InvoiceId, total: Cents) -> String {
    let host = match environment {
        Environment::Test => "https://prewww2.aeat.es",
        Environment::Production => "https://www2.agenciatributaria.gob.es",
    };
    let mut url = format!("{host}/wlpl/TIKE-CONT/ValidarQR?nif={}&numserie=", id.issuer);
    for b in id.number.as_str().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_') {
            url.push(char::from(b));
        } else {
            // Writing to a String never fails.
            write!(url, "%{b:02X}").unwrap_or_default();
        }
    }
    write!(url, "&fecha={}&importe={total}", id.date).unwrap_or_default();
    url
}
