//! An invoice from end to end: this program numbers it, computes it, seals it and prints it (`pdf.rs`).
//!
//! The number is taken, the record sealed and the printed data kept in one line of the journal, under its lock. So a number
//! is never burnt or used twice, and the same request finds its invoice again after any interruption.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use verifactu_core::{Cents, Date, Text};

use crate::config::Config;
use crate::fail::{Class, Fail};
use crate::input::{
    Env, Foreign, ForeignKind, InputLine, Invoice, InvoiceType, Recipient, Rectifies, Reference, SealRequest, Treatment,
};
use crate::journal::{Entry, Journal, Operation, Status, sha256};
use crate::{pdf, seal};

/// Limits of this program, not of the law: they keep the document readable.
const MAX_ITEMS: usize = 100;
const MAX_NOTES: usize = 10;

/// `verifactu issue`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct IssueRequest {
    pub(crate) request_id: String,
    pub(crate) environment: Env,
    /// What goes before the running number. By default F, S or R and the year: complete, simplified, corrective.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    series: Option<String>,
    /// The whole series and number, for a caller that keeps its own count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    number: Option<String>,
    /// Today when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    issue_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    operation_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    customer: Option<Customer>,
    /// A simplified invoice, which names no customer (art. 4 RD 1619/2012).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    simplified: bool,
    /// The activity of art. 4.2 RD 1619/2012 (`a` to `n`) that lets a simplified invoice pass 400 euros.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    simplified_activity: Option<String>,
    lines: Vec<Item>,
    /// IRPF that the customer withholds, as the issuer states it: `1500` is 15 %. Not part of the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    irpf_rate_bps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    corrects: Option<Corrects>,
    /// What the record says the invoice is for. By default, the descriptions of the lines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    /// Printed at the foot: how to pay, a due date, anything else.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Customer {
    name: String,
    address: Option<String>,
    nif: Option<String>,
    foreign: Option<Foreign>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Item {
    description: String,
    /// A whole number, or a string with up to three decimals: `"1.5"`. One when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quantity: Option<Value>,
    /// Without tax. Negative in a discount line or a corrective invoice.
    unit_price_cents: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    discount_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    treatment: Option<Treatment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate_bps: Option<u32>,
}

/// The invoice that a corrective one corrects.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Corrects {
    number: String,
    /// Needed only for an invoice that this program did not issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    issue_date: Option<String>,
    reason: InvoiceType,
    /// What changes and why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    explanation: Option<String>,
}

/// What the printed invoice says. `invoice` is the request of `seal`; the rest is only on paper.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Document {
    pub(crate) invoice: Invoice,
    pub(crate) seller_name: String,
    pub(crate) seller_nif: String,
    pub(crate) seller_address: Option<String>,
    pub(crate) customer_address: Option<String>,
    pub(crate) items: Vec<PrintItem>,
    pub(crate) irpf_rate_bps: Option<u32>,
    pub(crate) irpf_cents: i64,
    pub(crate) explanation: Option<String>,
    pub(crate) notes: Vec<String>,
    pub(crate) warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PrintItem {
    pub(crate) description: String,
    pub(crate) quantity: String,
    pub(crate) unit_price_cents: i64,
    pub(crate) discount_cents: i64,
    pub(crate) base_cents: i64,
    pub(crate) treatment: Treatment,
    pub(crate) rate_bps: Option<u32>,
}

impl Document {
    pub(crate) fn load(entry: &Entry) -> Result<Option<Self>, Fail> {
        entry.record.document.as_ref().map(|d| Self::deserialize(d).map_err(Into::into)).transpose()
    }

    /// Bases, tax, total, withholding and what is left to pay.
    pub(crate) fn totals(&self) -> Totals {
        let lines = &self.invoice.lines;
        let base = lines.iter().fold(0_i64, |sum, l| sum.saturating_add(l.base_cents));
        let tax = lines.iter().fold(0_i64, |sum, l| sum.saturating_add(l.tax_cents.unwrap_or(0)));
        let total = self.invoice.total_cents;
        let payable = total.saturating_sub(self.irpf_cents);
        Totals { base_cents: base, tax_cents: tax, total_cents: total, irpf_cents: self.irpf_cents, payable_cents: payable }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_field_names, reason = "the names are those of the JSON")]
pub(crate) struct Totals {
    pub(crate) base_cents: i64,
    pub(crate) tax_cents: i64,
    pub(crate) total_cents: i64,
    pub(crate) irpf_cents: i64,
    pub(crate) payable_cents: i64,
}

/// Art. 6.1.a and 7.1.a of RD 1619/2012 keep these apart: corrective invoices from the rest, and those made under art. 7
/// (simplified, corrective ones included) from those made under art. 6.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Complete,
    Simplified,
    Corrective,
    SimplifiedCorrective,
}

impl Sort {
    fn corrects(self) -> bool {
        matches!(self, Self::Corrective | Self::SimplifiedCorrective)
    }
}

fn invalid(code: &'static str, message: impl Into<String>) -> Fail {
    Fail::new(Class::InvalidInput, code, message)
}

/// Text that goes on paper: within its length, and with a glyph for every character, so that printing cannot fail after sealing.
fn printed<const MAX: usize>(field: &'static str, value: &str) -> Result<String, Fail> {
    let value = Text::<MAX>::new(field, value)?.as_str().to_owned();
    match value.chars().find(|c| !pdf::printable(*c)) {
        Some(c) => Err(invalid(field, format!("la fuente de la factura no tiene el carácter «{c}» (U+{:04X})", u32::from(c)))),
        None => Ok(value),
    }
}

/// Thousandths, from a whole number or a string with up to three decimals.
fn quantity(value: Option<&Value>) -> Result<(u32, String), Fail> {
    let bad = || invalid("quantity", "un entero, o un texto como \"1.5\" con hasta tres decimales, mayor que cero");
    let text = match value {
        None => "1".to_owned(),
        Some(Value::Number(n)) => n.as_u64().ok_or_else(bad)?.to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err(bad()),
    };
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 6 || decimals.len() > 3 || !digits(whole) || !digits(decimals) {
        return Err(bad());
    }
    let milli: u32 = format!("{whole}{decimals:0<3}").parse().map_err(|_| bad())?;
    if milli == 0 {
        return Err(bad());
    }
    Ok((milli, text))
}

struct Computed {
    items: Vec<PrintItem>,
    lines: Vec<InputLine>,
    total: i64,
}

/// Each line without tax, rounded to the cent; then the tax once on the sum of each treatment and rate.
fn compute(request: &[Item]) -> Result<Computed, Fail> {
    if request.is_empty() || request.len() > MAX_ITEMS {
        return Err(invalid("lines", format!("entre 1 y {MAX_ITEMS} líneas")));
    }
    let mut items = Vec::new();
    let mut lines: Vec<InputLine> = Vec::new();
    for item in request {
        let treatment = item.treatment.unwrap_or(Treatment::S1);
        if (treatment == Treatment::S1) != item.rate_bps.is_some() {
            return Err(invalid("rateBps", "las líneas S1 dicen su tipo («rateBps»: 2100 es el 21 %); las demás no lo llevan"));
        }
        let (milli, shown) = quantity(item.quantity.as_ref())?;
        let discount = item.discount_cents.unwrap_or(0);
        let gross = Cents::new(item.unit_price_cents)?.scaled(milli, 1000)?;
        let base = Cents::sum([gross, Cents::new(discount.checked_neg().ok_or_else(|| invalid("discountCents", "rango"))?)?])?;
        let base = base.get();
        items.push(PrintItem {
            description: printed::<500>("lines.description", &item.description)?,
            quantity: shown,
            unit_price_cents: item.unit_price_cents,
            discount_cents: discount,
            base_cents: base,
            treatment,
            rate_bps: item.rate_bps,
        });
        if let Some(line) = lines.iter_mut().find(|l| l.treatment == treatment && l.rate_bps == item.rate_bps) {
            line.base_cents = Cents::sum([Cents::new(line.base_cents)?, Cents::new(base)?])?.get();
        } else {
            // Art. 21 and 22 exemptions cannot go under the general regime: the AEAT asks for that of exports.
            let export = matches!(treatment, Treatment::E2 | Treatment::E3);
            lines.push(InputLine { treatment, export, base_cents: base, rate_bps: item.rate_bps, tax_cents: None });
        }
    }
    let mut total = Vec::new();
    for line in &mut lines {
        let base = Cents::new(line.base_cents)?;
        total.push(base);
        if let Some(rate) = line.rate_bps {
            let tax = base.scaled(rate, 10_000)?;
            line.tax_cents = Some(tax.get());
            total.push(tax);
        }
    }
    Ok(Computed { items, lines, total: Cents::sum(total)?.get() })
}

/// The kind of an invoice already in the journal, from its own record.
fn sort_of(xml: &str) -> Option<Sort> {
    let kind = xml.split("<sf:TipoFactura>").nth(1)?.split('<').next()?;
    Some(match kind {
        "F1" => Sort::Complete,
        "F2" => Sort::Simplified,
        "R5" => Sort::SimplifiedCorrective,
        _ => Sort::Corrective,
    })
}

/// What goes before the running number.
fn series_of(number: &str) -> &str {
    number.trim_end_matches(|c: char| c.is_ascii_digit())
}

/// The number that a record holds in a series.
fn count(number: &str, series: &str) -> Option<u64> {
    number.strip_prefix(series)?.parse().ok().filter(|_| series_of(number) == series)
}

fn last_of(journal: &Journal, series: &str) -> Option<u64> {
    journal.entries.iter().filter_map(|e| count(&e.record.number, series)).max()
}

/// The corrected invoice: what the journal knows of it, or what the request says.
struct Original {
    reference: Reference,
    simplified: Option<bool>,
}

fn original(journal: &Journal, corrects: &Corrects) -> Result<Original, Fail> {
    let records = || journal.entries.iter().filter(|e| e.record.number == corrects.number);
    let Some(entry) = records().find(|e| e.record.operation == Operation::Alta) else {
        let issue_date = corrects.issue_date.clone().ok_or_else(|| {
            invalid("corrects", "esa factura no está en este registro: diga su fecha de expedición en «issueDate»")
        })?;
        return Ok(Original { reference: Reference { number: corrects.number.clone(), issue_date }, simplified: None });
    };
    if records().any(|e| e.record.operation == Operation::Cancel && e.status != Status::Rejected) {
        return Err(Fail::new(Class::Conflict, "cancelled", "la factura que se rectifica está anulada"));
    }
    let issue_date = entry.record.issue_date.clone();
    if corrects.issue_date.as_ref().is_some_and(|d| *d != issue_date) {
        return Err(Fail::new(Class::Conflict, "number_used", format!("{} se expidió el {issue_date}", corrects.number)));
    }
    let xml = &entry.record.xml;
    let simplified = xml.contains("<sf:TipoFactura>F2</sf:TipoFactura>") || xml.contains("<sf:TipoFactura>R5</sf:TipoFactura>");
    Ok(Original { reference: Reference { number: corrects.number.clone(), issue_date }, simplified: Some(simplified) })
}

fn kind(request: &IssueRequest, original: Option<&Original>) -> Result<(InvoiceType, Sort), Fail> {
    let Some(corrects) = &request.corrects else {
        return Ok(if request.simplified { (InvoiceType::F2, Sort::Simplified) } else { (InvoiceType::F1, Sort::Complete) });
    };
    let reason = corrects.reason;
    if matches!(reason, InvoiceType::F1 | InvoiceType::F2) {
        return Err(invalid("corrects.reason", "R1, R2, R3, R4 o R5"));
    }
    let simplified = reason == InvoiceType::R5;
    if original.and_then(|o| o.simplified).is_some_and(|s| s != simplified) {
        return Err(invalid("corrects.reason", "R5 es la rectificativa de una simplificada; R1 a R4, la de una completa"));
    }
    if request.simplified && !simplified {
        return Err(invalid("simplified", "una rectificativa simplificada es R5"));
    }
    // Art. 7.1.h RD 1619/2012: a simplified corrective invoice says what it changes.
    if simplified && corrects.explanation.is_none() {
        return Err(invalid("corrects.explanation", "diga qué se rectifica"));
    }
    Ok((reason, if simplified { Sort::SimplifiedCorrective } else { Sort::Corrective }))
}

/// The number that the invoice takes, and what is odd about it.
fn number(journal: &Journal, request: &IssueRequest, sort: Sort, date: Date, warnings: &mut Vec<String>) -> Result<String, Fail> {
    let year = date.year();
    let number = match (&request.number, &request.series) {
        (Some(_), Some(_)) => return Err(invalid("number", "o «number» o «series», no los dos")),
        (Some(number), None) => {
            let series = series_of(number);
            let asked = count(number, series).ok_or_else(|| {
                invalid("number", "acaba en las cifras de la numeración correlativa de su serie (art. 6.1.a RD 1619/2012)")
            })?;
            // A series with nothing here starts where the issuer says; after that only the next one follows.
            // A number that is already there is refused as used, further down and by the journal.
            let used = journal.entries.iter().any(|e| e.record.number.eq_ignore_ascii_case(number));
            if let Some(next) = last_of(journal, series).map(|n| n.saturating_add(1))
                && asked != next
                && !used
            {
                let message = format!(
                    "en la serie «{series}» sigue la {next}: la numeración es correlativa dentro de cada serie (art. 6.1.a RD 1619/2012)"
                );
                return Err(Fail::new(Class::Conflict, "not_next", message));
            }
            number.clone()
        }
        (None, series) => {
            let letter = match sort {
                Sort::Complete => "F",
                Sort::Simplified => "S",
                Sort::Corrective => "R",
                Sort::SimplifiedCorrective => "RS",
            };
            let series = series.clone().unwrap_or_else(|| format!("{letter}{year}-"));
            if series.ends_with(|c: char| c.is_ascii_digit()) {
                return Err(invalid("series", "no puede acabar en cifra: tras ella va el número"));
            }
            format!("{series}{:04}", last_of(journal, &series).map_or(1, |n| n.saturating_add(1)))
        }
    };
    // The documents are files, and the file system may not tell capitals from small letters.
    if let Some(e) = journal.entries.iter().find(|e| e.record.number != number && e.record.number.eq_ignore_ascii_case(&number)) {
        let message = format!("{number} solo se distingue de {} en las mayúsculas", e.record.number);
        return Err(Fail::new(Class::Conflict, "number_used", message));
    }
    let series = series_of(&number);
    let same = journal.entries.iter().filter(|e| series_of(&e.record.number) == series);
    let mixed = same.clone().any(|e| {
        let this_year = e.record.issue_date.starts_with(&format!("{year:04}-"));
        sort_of(&e.record.xml).is_some_and(|s| s != sort && (this_year || s.corrects() != sort.corrects()))
    });
    if mixed {
        let message = "las rectificativas van en series propias (art. 6.1.a RD 1619/2012) y las simplificadas, rectificativas \
                       incluidas, en series distintas de las completas (art. 7.1.a)";
        return Err(Fail::new(Class::Conflict, "series_mixed", message));
    }
    if same.map(|e| e.record.issue_date.as_str()).max().is_some_and(|last| *last > *date.iso()) {
        warnings.push("la fecha es anterior a la de una factura ya expedida en la misma serie".to_owned());
    }
    Ok(number)
}

/// The limits of a simplified invoice, in cents with VAT (art. 4 RD 1619/2012).
fn within_art_4(total: i64, activity: Option<&str>) -> Result<(), Fail> {
    const ACTIVITIES: &str = "abcdefghijklmn";
    if activity.is_some_and(|a| a.len() != 1 || !ACTIVITIES.contains(a)) {
        return Err(invalid("simplifiedActivity", "la letra, de «a» a «n», de la actividad del art. 4.2 RD 1619/2012"));
    }
    if total > 300_000 {
        return Err(invalid(
            "simplified",
            "una factura simplificada no pasa de 3.000 euros (art. 4.2 RD 1619/2012): expida una completa",
        ));
    }
    if total > 40_000 && activity.is_none() {
        let message = "más de 400 euros con IVA solo cabe en las actividades del art. 4.2 RD 1619/2012 (art. 4.1.a): diga cuál en \
                       «simplifiedActivity» (a a n) o expida una completa";
        return Err(invalid("simplified", message));
    }
    Ok(())
}

/// Art. 4.4 RD 1619/2012 keeps some operations out of a simplified invoice; a record with N2 does not say which it is.
const NOT_PLACED_HERE: &str = "simplificada con operaciones no sujetas por localización (N2): no cabe si la operación tributa \
                               en otro Estado miembro con inversión del sujeto pasivo o se entiende fuera de la Comunidad \
                               (art. 4.4.d y 2.3.b b') RD 1619/2012) ni en ventas a distancia (art. 4.4.b). Compruébelo o \
                               expida una completa";
/// Art. 15.2, second paragraph, of RD 1619/2012.
const NEGATIVE: &str = "total negativo en una factura que no es rectificativa: solo cabe al restar, en la factura de un \
                        suministro posterior al mismo destinatario, las mercancías o envases que devuelve y ya se \
                        facturaron, al mismo tipo (art. 15.2 RD 1619/2012)";

/// What is doubtful in an invoice that its own program numbers and prints: it is told, not stopped.
pub(crate) fn doubts(invoice: &Invoice) -> Vec<&'static str> {
    let mut said = Vec::new();
    if invoice.kind == InvoiceType::F2 {
        if invoice.total_cents > 300_000 {
            said.push("una factura simplificada no pasa de 3.000 euros con IVA (art. 4.2 RD 1619/2012)");
        } else if invoice.total_cents > 40_000 {
            said.push("una simplificada de más de 400 euros solo cabe en las actividades del art. 4.2 RD 1619/2012 (art. 4.1.a)");
        }
        if invoice.lines.iter().any(|l| l.treatment == Treatment::N2) {
            said.push(NOT_PLACED_HERE);
        }
    }
    if invoice.total_cents < 0 && matches!(invoice.kind, InvoiceType::F1 | InvoiceType::F2) {
        said.push(NEGATIVE);
    }
    said
}

/// Why a customer cannot be on a simplified invoice, and what art. 4.4 says where the lines show it too.
fn no_customer(customer: &Customer, lines: &[Item]) -> Fail {
    let abroad = customer.foreign.as_ref().is_some_and(|f| f.country != "ES");
    let excluded = lines.iter().any(|l| matches!(l.treatment, Some(Treatment::N2 | Treatment::E5)));
    let message = if abroad && excluded {
        "esta operación con un cliente extranjero no admite factura simplificada (art. 4.4 y 2.3 RD 1619/2012): expida una \
         completa, sin «simplified»"
    } else {
        "el registro de una simplificada no lleva destinatario: emita una completa"
    };
    invalid("customer", message)
}

/// The record and the document that the request makes today.
fn draft(
    journal: &Journal,
    config: &Config,
    address: Option<&str>,
    request: &IssueRequest,
    now: i64,
) -> Result<(SealRequest, Document), Fail> {
    let original = request.corrects.as_ref().map(|c| original(journal, c)).transpose()?;
    let (kind, sort) = kind(request, original.as_ref())?;
    let simplified = matches!(kind, InvoiceType::F2 | InvoiceType::R5);
    // Today is the day of the time that the record will carry.
    let issue_date = match &request.issue_date {
        Some(date) => date.clone(),
        None => seal::stamp(journal, now)?.date().iso(),
    };
    let date = Date::parse("issueDate", &issue_date)?;
    let mut warnings = Vec::new();
    let number = number(journal, request, sort, date, &mut warnings)?;
    let Computed { items, lines, total } = compute(&request.lines)?;

    let seller_address = address.map(|a| printed::<250>("address", a)).transpose()?;
    let (recipient, customer_address) = match &request.customer {
        Some(c) if simplified => return Err(no_customer(c, &request.lines)),
        None if simplified => (None, None),
        None => return Err(invalid("customer", "falta; para una factura simplificada diga «simplified»: true")),
        Some(c) => {
            // Art. 6.1.e RD 1619/2012: a complete invoice has the address of both.
            if seller_address.is_none() {
                let message = "una factura completa lleva su domicilio (art. 6.1.e RD 1619/2012): repita «verifactu setup» con «nif», «name» y «address»";
                return Err(Fail::new(Class::Setup, "no_issuer_address", message));
            }
            let address = c.address.as_deref().ok_or_else(|| {
                invalid("customer.address", "una factura completa lleva el domicilio del cliente (art. 6.1.e RD 1619/2012)")
            })?;
            let name = printed::<120>("customer.name", &c.name)?;
            let foreign = c.foreign.clone();
            if let Some(f) = &foreign {
                printed::<20>("customer.id", &f.id)?;
            }
            let recipient = Recipient { name, nif: c.nif.clone(), foreign };
            (Some(recipient), Some(printed::<250>("customer.address", address)?))
        }
    };

    // A corrective invoice may be simplified whatever its amount (art. 4.1.b).
    if kind == InvoiceType::F2 {
        within_art_4(total, request.simplified_activity.as_deref())?;
    }
    if total < 0 && request.corrects.is_none() {
        if !items.iter().any(|i| i.base_cents > 0) {
            let message = "sin ningún suministro, un importe negativo es una rectificación: expida una factura rectificativa \
                           con «corrects» (art. 15.1, 15.2 y 15.6 RD 1619/2012)";
            return Err(invalid("total", message));
        }
        warnings.push(NEGATIVE.to_owned());
    }
    if kind == InvoiceType::F2 && lines.iter().any(|l| l.treatment == Treatment::N2) {
        warnings.push(NOT_PLACED_HERE.to_owned());
    }
    let rate = request.irpf_rate_bps.filter(|r| *r != 0);
    if rate.is_some_and(|r| r > 10_000) {
        return Err(invalid("irpfRateBps", "de 0 a 10000"));
    }
    let base = Cents::sum(lines.iter().map(|l| Cents::new(l.base_cents)).collect::<Result<Vec<_>, _>>()?)?;
    let irpf_cents = base.scaled(rate.unwrap_or(0), 10_000)?.get();

    let notes = if request.notes.len() > MAX_NOTES {
        return Err(invalid("notes", format!("hasta {MAX_NOTES}")));
    } else {
        request.notes.iter().map(|n| printed::<500>("notes", n)).collect::<Result<Vec<_>, _>>()?
    };
    let explanation = request.corrects.as_ref().and_then(|c| c.explanation.as_deref());
    let explanation = explanation.map(|e| printed::<500>("corrects.explanation", e)).transpose()?;
    let description = request.description.clone().unwrap_or_else(|| {
        items.iter().map(|i| i.description.as_str()).collect::<Vec<_>>().join("; ").chars().take(500).collect()
    });
    let invoice = Invoice {
        issuer_nif: config.issuer.nif.clone(),
        number,
        issue_date,
        operation_date: request.operation_date.clone(),
        kind,
        description,
        recipient,
        lines,
        total_cents: total,
        rectifies: original.map(|o| Rectifies { invoices: vec![o.reference], replaces: None }),
    };
    let seller_name = printed::<120>("issuerName", &config.issuer.name)?;
    let document = Document {
        invoice: invoice.clone(),
        seller_name,
        seller_nif: config.issuer.nif.clone(),
        seller_address,
        customer_address,
        items,
        irpf_rate_bps: rate,
        irpf_cents,
        explanation,
        notes,
        warnings,
    };
    let request_id = request.request_id.clone();
    let record = SealRequest { request_id, environment: request.environment, corrects_record: false, invoice };
    Ok((record, document))
}

fn digest(request: &IssueRequest) -> Result<String, Fail> {
    Ok(sha256(&serde_json::to_vec(request)?))
}

/// The invoice of this request: the one already sealed, or a new one.
pub(crate) fn issue(
    journal: &mut Journal,
    config: &Config,
    address: Option<&str>,
    request: &IssueRequest,
    now: i64,
) -> Result<Entry, Fail> {
    let digest = digest(request)?;
    if let Some(done) = seal::repeated(journal, &request.request_id, &digest)? {
        return Ok(done.clone());
    }
    config.admits(request.environment)?;
    let (record, document) = draft(journal, config, address, request, now)?;
    seal::issued(journal, config, record, digest, serde_json::to_value(document)?, now)
}

/// What `issue` would do, and nothing written.
pub(crate) fn preview(
    journal: &Journal,
    config: &Config,
    address: Option<&str>,
    request: &IssueRequest,
    now: i64,
) -> Result<Document, Fail> {
    if let Some(done) = seal::repeated(journal, &request.request_id, &digest(request)?)? {
        return Document::load(done)?.ok_or_else(|| Fail::new(Class::Conflict, "request_changed", "esa petición es de «seal»"));
    }
    config.admits(request.environment)?;
    let (record, document) = draft(journal, config, address, request, now)?;
    seal::check(journal, config, record, now)?;
    Ok(document)
}

/// The foreign identification in words, for the paper.
pub(crate) fn id_name(kind: ForeignKind) -> &'static str {
    match kind {
        ForeignKind::Vat => "NIF-IVA",
        ForeignKind::Passport => "Pasaporte",
        ForeignKind::National => "Documento oficial",
        ForeignKind::Residence => "Certificado de residencia",
        ForeignKind::Other => "Identificación",
        ForeignKind::Unregistered => "NIF",
    }
}
