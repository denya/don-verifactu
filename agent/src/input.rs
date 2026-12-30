//! The invoice as the caller sends it. Unknown fields are refused, so a misspelt one never goes unnoticed.
use serde::{Deserialize, Serialize};
use verifactu_core::{
    Alta, AltaParts, Cents, Country, Date, Exemption, IdKind, InvoiceId, Kind, Line, Nif, NoSubject, Party, PartyId, Rate,
    Rectified, RectifyCode, Regime, SeriesNumber, Tax, Text,
};

use crate::config::Issuer;
use crate::fail::{Class, Fail};

/// `verifactu seal`.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SealRequest {
    pub(crate) request_id: String,
    pub(crate) environment: Env,
    /// Corrects the record of an invoice that is already recorded; the invoice itself does not change.
    #[serde(default)]
    pub(crate) corrects_record: bool,
    /// The series of a new invoice, for a caller that keeps its own count. Without it, what goes before its last digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) series: Option<String>,
    pub(crate) invoice: Invoice,
}

/// `verifactu cancel`.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CancelRequest {
    pub(crate) request_id: String,
    pub(crate) environment: Env,
    pub(crate) number: String,
    pub(crate) issue_date: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Env {
    Test,
    Production,
}

impl From<Env> for verifactu_core::Environment {
    fn from(env: Env) -> Self {
        match env {
            Env::Test => Self::Test,
            Env::Production => Self::Production,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Invoice {
    pub(crate) issuer_nif: String,
    pub(crate) number: String,
    pub(crate) issue_date: String,
    pub(crate) operation_date: Option<String>,
    #[serde(rename = "type")]
    pub(crate) kind: InvoiceType,
    pub(crate) description: String,
    pub(crate) recipient: Option<Recipient>,
    pub(crate) lines: Vec<InputLine>,
    /// What the printed invoice says. It must equal the sum of the lines.
    pub(crate) total_cents: i64,
    pub(crate) rectifies: Option<Rectifies>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) enum InvoiceType {
    F1,
    F2,
    R1,
    R2,
    R3,
    R4,
    R5,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Recipient {
    pub(crate) name: String,
    pub(crate) nif: Option<String>,
    pub(crate) foreign: Option<Foreign>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Foreign {
    pub(crate) country: String,
    pub(crate) kind: ForeignKind,
    pub(crate) id: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ForeignKind {
    Vat,
    Passport,
    National,
    Residence,
    Other,
    /// A Spanish tax id that the AEAT does not have in its census («no censado»). With country `ES` only.
    Unregistered,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct InputLine {
    /// S1, S2, N1, N2 or E1 to E6.
    pub(crate) treatment: Treatment,
    #[serde(default)]
    pub(crate) export: bool,
    pub(crate) base_cents: i64,
    pub(crate) rate_bps: Option<u32>,
    pub(crate) tax_cents: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) enum Treatment {
    S1,
    S2,
    N1,
    N2,
    E1,
    E2,
    E3,
    E4,
    E5,
    E6,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Rectifies {
    pub(crate) invoices: Vec<Reference>,
    /// Present: the invoice replaces these amounts. Absent: its amounts are the differences.
    pub(crate) replaces: Option<Amounts>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Reference {
    pub(crate) number: String,
    pub(crate) issue_date: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Amounts {
    pub(crate) base_cents: i64,
    pub(crate) tax_cents: i64,
}

fn invalid(code: &'static str, message: &str) -> Fail {
    Fail::new(Class::InvalidInput, code, message)
}

/// Identifies an invoice of the taxpayer of this installation.
pub(crate) fn invoice_id(issuer: &Issuer, number: &str, date: &str) -> Result<InvoiceId, Fail> {
    Ok(InvoiceId { issuer: Nif::new(&issuer.nif)?, number: SeriesNumber::new(number)?, date: Date::parse("issueDate", date)? })
}

impl Invoice {
    /// Checks the invoice and turns it into the types of the core.
    pub(crate) fn check(&self, issuer: &Issuer) -> Result<Alta, Fail> {
        if self.issuer_nif != issuer.nif {
            return Err(invalid("issuerNif", "la factura es de otro emisor; esta instalación sirve a uno solo"));
        }
        let alta = Alta::new(AltaParts {
            id: invoice_id(issuer, &self.number, &self.issue_date)?,
            issuer_name: Text::new("issuerName", &issuer.name)?,
            kind: self.kind(issuer)?,
            operation_date: self.operation_date.as_deref().map(|d| Date::parse("operationDate", d)).transpose()?,
            description: Text::new("description", &self.description)?,
            recipient: self.recipient.as_ref().map(Recipient::party).transpose()?,
            lines: self.lines.iter().map(InputLine::line).collect::<Result<_, _>>()?,
        })?;
        if alta.total().get() != self.total_cents {
            return Err(invalid("totalCents", &format!("las líneas suman {} céntimos", alta.total().get())));
        }
        Ok(alta)
    }

    fn kind(&self, issuer: &Issuer) -> Result<Kind, Fail> {
        let code = match self.kind {
            InvoiceType::F1 | InvoiceType::F2 if self.rectifies.is_some() => {
                return Err(invalid("rectifies", "solo lo lleva una factura rectificativa (R1 a R5)"));
            }
            InvoiceType::F1 => return Ok(Kind::Complete),
            InvoiceType::F2 => return Ok(Kind::Simplified),
            InvoiceType::R1 => RectifyCode::R1,
            InvoiceType::R2 => RectifyCode::R2,
            InvoiceType::R3 => RectifyCode::R3,
            InvoiceType::R4 => RectifyCode::R4,
            InvoiceType::R5 => RectifyCode::R5,
        };
        let r = self.rectifies.as_ref().ok_or_else(|| invalid("rectifies", "falta en una factura rectificativa"))?;
        let of = r.invoices.iter().map(|i| invoice_id(issuer, &i.number, &i.issue_date)).collect::<Result<Vec<_>, _>>()?;
        let how = match &r.replaces {
            None => Rectified::ByDifference,
            Some(a) => Rectified::BySubstitution { base: Cents::new(a.base_cents)?, tax: Cents::new(a.tax_cents)? },
        };
        Ok(Kind::Corrective { code, how, of })
    }
}

impl Recipient {
    fn party(&self) -> Result<Party, Fail> {
        let id = match (&self.nif, &self.foreign) {
            (Some(nif), None) => PartyId::Nif(Nif::new(nif)?),
            (None, Some(f)) => PartyId::Foreign {
                country: Country::new(&f.country)?,
                kind: match f.kind {
                    ForeignKind::Vat => IdKind::Vat,
                    ForeignKind::Passport => IdKind::Passport,
                    ForeignKind::National => IdKind::National,
                    ForeignKind::Residence => IdKind::Residence,
                    ForeignKind::Other => IdKind::Other,
                    ForeignKind::Unregistered => IdKind::Unregistered,
                },
                id: Text::new("recipient.id", &f.id)?,
            },
            _ => return Err(invalid("recipient", "exactamente uno de «nif» y «foreign»")),
        };
        Ok(Party { name: Text::new("recipient.name", &self.name)?, id })
    }
}

impl InputLine {
    fn line(&self) -> Result<Line, Fail> {
        let tax = match (self.treatment, self.rate_bps, self.tax_cents) {
            (Treatment::S1, Some(rate), Some(tax)) => Tax::Charged { rate: Rate::from_bps(rate)?, tax: Cents::new(tax)? },
            (Treatment::S1, ..) => return Err(invalid("lines", "S1 necesita «rateBps» y «taxCents»")),
            (_, Some(_), _) | (_, _, Some(_)) => return Err(invalid("lines", "solo S1 lleva tipo y cuota")),
            (Treatment::S2, ..) => Tax::Reverse,
            (Treatment::N1, ..) => Tax::NotSubject(NoSubject::Law),
            (Treatment::N2, ..) => Tax::NotSubject(NoSubject::Place),
            (Treatment::E1, ..) => Tax::Exempt(Exemption::Art20),
            (Treatment::E2, ..) => Tax::Exempt(Exemption::Art21),
            (Treatment::E3, ..) => Tax::Exempt(Exemption::Art22),
            (Treatment::E4, ..) => Tax::Exempt(Exemption::Art23And24),
            (Treatment::E5, ..) => Tax::Exempt(Exemption::Art25),
            (Treatment::E6, ..) => Tax::Exempt(Exemption::Other),
        };
        let regime = if self.export { Regime::Export } else { Regime::General };
        Ok(Line { regime, base: Cents::new(self.base_cents)?, tax })
    }
}

/// What a person has seen of a record at the AEAT's own site.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct StatedRecord {
    pub(crate) request_id: String,
    pub(crate) environment: Env,
    /// Whether this very record is there.
    pub(crate) held: bool,
}

/// The field that was being read at this place of a JSON text: the last one named before it.
fn field_at(text: &str, line: usize, column: usize) -> Option<&str> {
    let before = text.split_inclusive('\n').take(line.saturating_sub(1)).fold(0_usize, |all, l| all.saturating_add(l.len()));
    let end = before.saturating_add(column).min(text.len());
    let read = (0..=end).rev().find_map(|end| text.get(..end))?;
    let (mut open, mut escaped, mut closed, mut last) = (None, false, None, None);
    for (at, c) in read.char_indices() {
        match (open, c) {
            (Some(_), _) if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(from), '"') => (open, closed) = (None, read.get(from..at)),
            (None, '"') => open = at.checked_add(1),
            (None, ':') => last = closed.take(),
            _ => {}
        }
    }
    last
}

/// A request from its JSON. A value of the wrong type is refused by the name of its field.
pub(crate) fn parsed<T: for<'a> Deserialize<'a>>(text: &str) -> Result<T, Fail> {
    serde_json::from_str(text).map_err(|e| {
        let refused = Fail::from(&e);
        // A field that is missing, unknown or repeated is in the message.
        let named = !e.is_data() || refused.message.contains(" field `");
        let field = field_at(text, e.line(), e.column()).filter(|_| !named);
        let message = field.map(|field| format!("«{field}»: {}", refused.message));
        Fail { message: message.unwrap_or_else(|| refused.message.clone()), ..refused }
    })
}

/// A Spanish tax id as people write it, «ES B-1234567 4», as the law writes it. What is not one stays as it was said, for the
/// refusal to name it.
pub(crate) fn tidy_nif(said: &str) -> String {
    let bare: String = said.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_uppercase();
    let right = [bare.as_str(), bare.strip_prefix("ES").unwrap_or_default()].into_iter().find(|nif| Nif::new(nif).is_ok());
    right.unwrap_or(said).to_owned()
}
