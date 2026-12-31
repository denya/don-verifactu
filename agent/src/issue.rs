//! An invoice from end to end: this program numbers it, computes it, seals it and prints it (`pdf.rs`).
//!
//! The number is taken, the record sealed and the printed data kept in one line of the journal, under its lock. So a number
//! is never burnt or used twice, and the same request finds its invoice again after any interruption.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use verifactu_core::{Cents, Date, Nif, Text};

use crate::config::Config;
use crate::content::{euros, percent};
use crate::fail::{Class, Fail};
use crate::fonts::Fonts;
use crate::input::{
    Env, Foreign, ForeignKind, InputLine, Invoice, InvoiceType, Recipient, Rectifies, Reference, SealRequest, Treatment, tidy_nif,
};
use crate::journal::{Entry, Journal, Operation, Record, sha256};
use crate::paper::{self, Correction};
use crate::seal;
use crate::series::{self, Sort, number, opens};
use crate::style::{self, Copied, Style};
use crate::tidy;

/// Limits of this program, not of the law: they keep the document readable.
const MAX_ITEMS: usize = 100;
const MAX_NOTES: usize = 10;

/// `verifactu issue`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct IssueRequest {
    pub(crate) request_id: String,
    pub(crate) environment: Env,
    /// What goes before the running number, and may end in a digit. By default F, S or R and the year: complete,
    /// simplified, corrective.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    series: Option<String>,
    /// The whole series and number, for a caller that keeps its own count. With «series», it begins with it.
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
    /// What «issue --check» answered in «approved» for what the person said yes to. A real invoice is not made without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    approved: Option<String>,
    /// `false` when another program draws the invoice from the «document» of the answer: no PDF is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pdf: Option<bool>,
    /// The look of this invoice, over what «verifactu style» keeps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    print: Option<Style>,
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
    /// Without tax. Negative in a discount line or a corrective invoice. Left out only with `unpaidBaseCents`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unit_price_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    discount_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    treatment: Option<Treatment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate_bps: Option<u32>,
    /// Only in an R2 or R3: the base, without tax, of what the customer has not paid. The invoice lowers its tax alone.
    /// Negative when that tax is charged again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unpaid_base_cents: Option<i64>,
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
    /// What goes before the running number. Documents of an earlier version do not say it.
    #[serde(default)]
    pub(crate) series: Option<String>,
    /// Somebody else draws this invoice: `show` writes no PDF of its own for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) without_pdf: bool,
    /// The look that it was printed with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) style: Option<Style>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) unpaid_base_cents: Option<i64>,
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

fn invalid(code: &'static str, message: impl Into<String>) -> Fail {
    Fail::new(Class::InvalidInput, code, message)
}

/// Text that goes on paper: within its length, and with a glyph for every character where this program draws the paper, so
/// that printing cannot fail after sealing.
pub(crate) fn printed<const MAX: usize>(drawn: Option<&Fonts>, field: &'static str, value: &str) -> Result<String, Fail> {
    let value = Text::<MAX>::new(field, &tidy::field(field, value))?.as_str().to_owned();
    if let Some(fonts) = drawn {
        fonts.require(field, &value)?;
    }
    Ok(value)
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

/// Takes away a field that is there and says nothing.
fn unsaid(field: &mut Option<String>) {
    if field.as_deref().is_some_and(|said| said.trim().is_empty()) {
        *field = None;
    }
}

impl IssueRequest {
    /// The request without its empty texts: an assistant may fill in every field that it knows of, and an empty series is
    /// not a series.
    pub(crate) fn cleared(mut self) -> Self {
        [
            &mut self.series,
            &mut self.number,
            &mut self.issue_date,
            &mut self.operation_date,
            &mut self.simplified_activity,
            &mut self.description,
            &mut self.approved,
        ]
        .into_iter()
        .for_each(unsaid);
        if let Some(customer) = &mut self.customer {
            [&mut customer.address, &mut customer.nif].into_iter().for_each(unsaid);
        }
        if let Some(corrects) = &mut self.corrects {
            [&mut corrects.issue_date, &mut corrects.explanation].into_iter().for_each(unsaid);
        }
        self.notes.retain(|note| !note.trim().is_empty());
        self
    }
}

struct Computed {
    items: Vec<PrintItem>,
    lines: Vec<InputLine>,
    total: i64,
}

/// A debt that is not paid (R2, R3) changes the tax and not the base (FAQ of the AEAT, billing procedures, example 3): each
/// line says the base that it was charged on, and nothing else.
fn unpaid(item: &Item) -> Result<i64, Fail> {
    let Some(base) = item.unpaid_base_cents.filter(|base| *base != 0) else {
        let message = "en una R2 o R3 la base no cambia, solo la cuota: diga en cada línea «unpaidBaseCents», la base sin IVA de \
                       lo no cobrado, y «rateBps», sin «unitPriceCents» (ejemplo 3 de «Procedimientos de facturación», \
                       preguntas frecuentes de la AEAT)";
        return Err(invalid("lines.unpaidBaseCents", message));
    };
    let priced = item.unit_price_cents.is_some() || item.quantity.is_some() || item.discount_cents.is_some();
    if priced || item.rate_bps.is_none_or(|rate| rate == 0) {
        let message = "con «unpaidBaseCents» la línea lleva solo «description» y «rateBps»";
        return Err(invalid("lines.unpaidBaseCents", message));
    }
    Ok(base)
}

/// Each line without tax, rounded to the cent; then the tax once on the sum of each treatment and rate. `tax_alone`: the
/// invoice lowers the tax of what was not paid, and every base is nought.
fn compute(drawn: Option<&Fonts>, request: &[Item], tax_alone: bool) -> Result<Computed, Fail> {
    if request.is_empty() || request.len() > MAX_ITEMS {
        return Err(invalid("lines", format!("entre 1 y {MAX_ITEMS} líneas")));
    }
    let mut items = Vec::new();
    let mut lines: Vec<InputLine> = Vec::new();
    let mut owed: Vec<Cents> = Vec::new();
    for item in request {
        let treatment = item.treatment.unwrap_or(Treatment::S1);
        if (treatment == Treatment::S1) != item.rate_bps.is_some() {
            return Err(invalid("rateBps", "las líneas S1 dicen su tipo («rateBps»: 2100 es el 21 %); las demás no lo llevan"));
        }
        let not_paid = if tax_alone { Some(unpaid(item)?) } else { None };
        if !tax_alone && item.unpaid_base_cents.is_some() {
            return Err(invalid("lines.unpaidBaseCents", "solo en una rectificativa R2 (concurso) o R3 (impago)"));
        }
        let price = match item.unit_price_cents {
            Some(price) => price,
            None if tax_alone => 0,
            None => return Err(invalid("lines.unitPriceCents", "falta el precio sin IVA, en céntimos")),
        };
        let (milli, shown) = quantity(item.quantity.as_ref())?;
        let discount = item.discount_cents.unwrap_or(0);
        let gross = Cents::new(price)?.scaled(milli, 1000)?;
        let base = Cents::sum([gross, Cents::new(discount.checked_neg().ok_or_else(|| invalid("discountCents", "rango"))?)?])?;
        let base = base.get();
        items.push(PrintItem {
            description: printed::<500>(drawn, "lines.description", &item.description)?,
            quantity: shown,
            unit_price_cents: price,
            discount_cents: discount,
            base_cents: base,
            treatment,
            rate_bps: item.rate_bps,
            unpaid_base_cents: not_paid,
        });
        let not_paid = Cents::new(not_paid.unwrap_or(0))?;
        let same = lines.iter().position(|l| l.treatment == treatment && l.rate_bps == item.rate_bps);
        if let Some((line, owed)) = same.and_then(|at| Some((lines.get_mut(at)?, owed.get_mut(at)?))) {
            line.base_cents = Cents::sum([Cents::new(line.base_cents)?, Cents::new(base)?])?.get();
            *owed = Cents::sum([*owed, not_paid])?;
        } else {
            owed.push(not_paid);
            // Art. 21 and 22 exemptions cannot go under the general regime: the AEAT asks for that of exports.
            let export = matches!(treatment, Treatment::E2 | Treatment::E3);
            lines.push(InputLine { treatment, export, base_cents: base, rate_bps: item.rate_bps, tax_cents: None });
        }
    }
    let mut total = Vec::new();
    for (line, owed) in lines.iter_mut().zip(owed) {
        let base = Cents::new(line.base_cents)?;
        total.push(base);
        if let Some(rate) = line.rate_bps {
            let of = if tax_alone { Cents::new(owed.get().saturating_neg())? } else { base };
            let tax = of.scaled(rate, 10_000)?;
            line.tax_cents = Some(tax.get());
            total.push(tax);
        }
    }
    Ok(Computed { items, lines, total: Cents::sum(total)?.get() })
}

/// The corrected invoice: what the journal knows of it, or what the request says.
struct Original {
    reference: Reference,
    simplified: Option<bool>,
    /// The day of its operation: that of its issue when its record gives no other. `None` for an invoice of elsewhere.
    operated: Option<String>,
    /// What it was printed with, if this program printed it.
    printed: Option<Document>,
    /// Its total, in cents.
    total: Option<i64>,
}

/// The day of the operation of an invoice, as its record gives it.
fn operated(entry: &Entry) -> String {
    let said = entry.record.xml.split("<sf:FechaOperacion>").nth(1).and_then(|rest| rest.split('<').next());
    let iso = said.map(|day| day.split('-').rev().collect::<Vec<_>>().join("-"));
    iso.unwrap_or_else(|| entry.record.issue_date.clone())
}

/// The first record of an invoice.
fn registered<'a>(journal: &'a Journal, number: &str) -> Option<&'a Entry> {
    journal.entries.iter().find(|e| e.record.number == number && e.record.operation == Operation::Alta)
}

/// The invoice of this journal whose number is this one but for its capitals or the noughts of its count: «f2026-1» for
/// «F2026-0001».
fn meant<'a>(journal: &'a Journal, number: &str) -> Option<&'a Entry> {
    let read = |number: &str| {
        let series = series::series_of(number);
        let count = number.strip_prefix(series).unwrap_or_default().trim_start_matches('0');
        (series.to_ascii_uppercase(), count.to_owned())
    };
    journal.entries.iter().find(|e| e.record.operation == Operation::Alta && read(&e.record.number) == read(number))
}

fn original(journal: &Journal, corrects: &Corrects) -> Result<Original, Fail> {
    let Some(entry) = registered(journal, &corrects.number) else {
        let same_day = |e: &&Entry| corrects.issue_date.as_ref().is_none_or(|day| *day == e.record.issue_date);
        if let Some(e) = meant(journal, &corrects.number).filter(same_day) {
            let Record { number, issue_date, .. } = &e.record;
            let message = format!(
                "«{}» no está en este registro; ¿es la {number}, del {issue_date}? Escriba el número tal cual",
                corrects.number
            );
            return Err(invalid("corrects.number", message));
        }
        let issue_date = corrects.issue_date.clone().ok_or_else(|| {
            invalid("corrects", "esa factura no está en este registro: diga su fecha de expedición en «issueDate»")
        })?;
        let reference = Reference { number: corrects.number.clone(), issue_date };
        return Ok(Original { reference, simplified: None, operated: None, printed: None, total: None });
    };
    if paper::cancelled(journal, &corrects.number) {
        return Err(Fail::new(Class::Conflict, "cancelled", "la factura que se rectifica está anulada"));
    }
    let issue_date = entry.record.issue_date.clone();
    if corrects.issue_date.as_ref().is_some_and(|d| *d != issue_date) {
        return Err(Fail::new(Class::Conflict, "number_used", format!("{} se expidió el {issue_date}", corrects.number)));
    }
    let xml = &entry.record.xml;
    let simplified = xml.contains("<sf:TipoFactura>F2</sf:TipoFactura>") || xml.contains("<sf:TipoFactura>R5</sf:TipoFactura>");
    Ok(Original {
        reference: Reference { number: corrects.number.clone(), issue_date },
        simplified: Some(simplified),
        operated: Some(operated(entry)),
        printed: Document::load(entry)?,
        total: paper::total(xml),
    })
}

/// The day of the operation of a corrective invoice is that of the invoice that it corrects (FAQ of the AEAT, billing
/// procedures). It is filled in when the request leaves it out.
fn operation_date(
    request: &IssueRequest,
    original: Option<&Original>,
    issue_date: &str,
    warnings: &mut Vec<String>,
) -> Option<String> {
    let Some(original) = original else {
        return request.operation_date.clone();
    };
    let of = &original.reference;
    let own = original.operated.as_ref().unwrap_or(&of.issue_date);
    match (&request.operation_date, &original.operated) {
        (Some(said), Some(own)) if said != own => warnings.push(not_its_day(&of.number, own)),
        (None, None) => warnings.push(format!(
            "{} no está en este registro: se pone como fecha de la operación la de su expedición, {own}. Si la operación fue \
             otro día, dígalo en «operationDate»",
            of.number
        )),
        _ => {}
    }
    // A corrective invoice dated before the original is refused for that, not for its day of operation.
    request.operation_date.clone().or_else(|| Some(own.clone()).filter(|day| day.as_str() < issue_date))
}

fn not_its_day(number: &str, own: &str) -> String {
    format!(
        "la fecha de la operación de una rectificativa es la de la factura que rectifica: la de {number} es {own} (preguntas \
         frecuentes de la AEAT, «Procedimientos de facturación»)"
    )
}

/// The same, for a program that numbers and prints its own corrective invoice: it is told, not stopped.
pub(crate) fn operation_doubts(journal: &Journal, invoice: &Invoice) -> Option<String> {
    let known = invoice.rectifies.as_ref()?.invoices.iter().filter_map(|of| registered(journal, &of.number));
    // With several invoices, the most recent one.
    let (own, number) = known.map(|e| (operated(e), &e.record.number)).max()?;
    let said = invoice.operation_date.as_ref().unwrap_or(&invoice.issue_date);
    (*said != own).then(|| not_its_day(number, &own))
}

/// What a corrective invoice repeats from the invoice that it corrects, and does not here.
fn unlike(original: &Document, recipient: Option<&Recipient>, irpf: Option<u32>, tax_alone: bool) -> Vec<String> {
    let id = |of: Option<&Recipient>| of.and_then(|r| r.nif.clone().or_else(|| r.foreign.as_ref().map(|f| f.id.clone())));
    let mut said = Vec::new();
    let number = &original.invoice.number;
    let theirs = original.invoice.recipient.as_ref();
    if id(theirs) != id(recipient) {
        said.push(format!(
            "el cliente no es el de {number}, que se rectifica: {}",
            theirs.map_or("no tiene destinatario".to_owned(), |r| format!("{}, {}", r.name, id(theirs).unwrap_or_default()))
        ));
    }
    if !tax_alone && original.irpf_rate_bps != irpf {
        let rate =
            |of: Option<u32>| of.map_or("no lleva retención de IRPF".to_owned(), |r| format!("la lleva del {}", percent(r)));
        said.push(format!("{number}, que se rectifica, {}; esta {}", rate(original.irpf_rate_bps), rate(irpf)));
    }
    said
}

/// How much of its invoice a corrective one takes back, the earlier ones counted. More tax than was charged cannot be left
/// unpaid, nor more charged again than was lowered; anything else that looks too much is told.
fn taken_back(journal: &Journal, original: &Original, items: &[PrintItem], total: i64) -> Result<Vec<String>, Fail> {
    let number = &original.reference.number;
    let sum = |all: &mut dyn Iterator<Item = i64>| all.fold(0_i64, i64::saturating_add);
    let others = paper::corrections(journal, number);
    let mut said = Vec::new();
    let before = journal.entries.iter().filter(|e| others.iter().any(|c| c.number == e.record.number));
    let before = before.filter_map(|e| Document::load(e).transpose()).collect::<Result<Vec<_>, _>>()?;
    let unpaid = |items: &[PrintItem], rate: u32| {
        sum(&mut items.iter().filter(|i| i.rate_bps == Some(rate)).filter_map(|i| i.unpaid_base_cents))
    };
    let mut rates: Vec<u32> = items.iter().filter(|i| i.unpaid_base_cents.is_some()).filter_map(|i| i.rate_bps).collect();
    rates.sort_unstable();
    rates.dedup();
    for rate in rates {
        let lowered = sum(&mut before.iter().map(|of| unpaid(&of.items, rate)));
        let own = unpaid(items, rate);
        let after = lowered.saturating_add(own);
        if own < 0 && after < 0 {
            let message = format!(
                "lo no cobrado va en positivo; en negativo solo se vuelve a cargar el IVA que rebajaron otras rectificativas de \
                 {number}, y las de esta instalación rebajan al {} el de una base de {}",
                percent(rate),
                euros(lowered)
            );
            if original.printed.is_some() {
                return Err(invalid("lines.unpaidBaseCents", message));
            }
            // Another program may have made the invoice and what lowered it.
            said.push(message);
        }
        if let Some(printed) = &original.printed {
            let at_rate = |of: &Document| -> Vec<i64> {
                of.invoice.lines.iter().filter(|l| l.rate_bps == Some(rate)).map(|l| l.base_cents).collect()
            };
            // Less the discounts. What a corrective invoice adds is left unpaid on that one, or it would count twice.
            let discounts = before.iter().flat_map(at_rate).filter(|base| *base < 0);
            let charged = sum(&mut at_rate(printed).into_iter().chain(discounts));
            if own > 0 && after > charged {
                let message = format!(
                    "la base de {number} al {} es de {}: no puede quedar sin cobrar una de {}, contadas sus rectificativas",
                    percent(rate),
                    euros(charged),
                    euros(after)
                );
                return Err(invalid("lines.unpaidBaseCents", message));
            }
        }
    }
    if !others.is_empty() {
        let of = |c: &Correction| c.adds.map_or_else(|| c.number.clone(), |adds| format!("{} ({})", c.number, euros(adds)));
        let names = others.iter().map(of).collect::<Vec<_>>().join(", ");
        said.push(format!("{number} ya está rectificada por {names}: compruebe que esta no corrige lo mismo otra vez"));
    }
    let earlier: Option<Vec<i64>> = others.iter().map(|c| c.adds).collect();
    if let (Some(charged), Some(earlier)) = (original.total.filter(|charged| *charged >= 0), earlier) {
        let left = sum(&mut [charged, total].into_iter().chain(earlier));
        if total < 0 && left < 0 {
            said.push(format!(
                "se devuelve más de lo que se facturó: {number} es de {} y con sus rectificativas queda en {}",
                euros(charged),
                euros(left)
            ));
        }
    }
    Ok(said)
}

/// When the law lets the tax of an unpaid invoice be lowered. The program cannot know whether it is so.
const UNPAID: &str = "R3 (impago): solo cuando han pasado seis meses o un año sin cobrar y se ha reclamado el pago de forma que \
                      conste, y dentro de los seis meses siguientes (art. 80.Cuatro de la Ley 37/1992); en el mes que sigue a \
                      su expedición se comunica a la AEAT (art. 24.2 RD 1624/1992). Compruébelo con su gestor";
const INSOLVENT: &str = "R2 (concurso): solo tras el auto de declaración de concurso del cliente y dentro de su plazo (art. \
                         80.Tres de la Ley 37/1992); la factura va también a la administración concursal y en el mes que sigue \
                         a su expedición se comunica a la AEAT (art. 24 RD 1624/1992). Compruébelo con su gestor";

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

/// An exempt delivery within the EU to a customer who is not identified by the VAT number of another member state.
fn no_vat_number(lines: &[InputLine], recipient: Option<&Recipient>) -> Option<&'static str> {
    let vat = recipient.and_then(|r| r.foreign.as_ref()).is_some_and(|f| matches!(f.kind, ForeignKind::Vat));
    (lines.iter().any(|l| l.treatment == Treatment::E5) && !vat).then_some(
        "una entrega intracomunitaria exenta (E5) pide que el cliente haya dado su NIF-IVA de otro Estado miembro (art. 25.Uno de \
         la Ley 37/1992): identifíquelo con «kind»: «vat»",
    )
}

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
    said.extend(no_vat_number(&invoice.lines, invoice.recipient.as_ref()));
    let by_difference = invoice.rectifies.as_ref().is_some_and(|r| r.replaces.is_none());
    if by_difference
        && matches!(invoice.kind, InvoiceType::R2 | InvoiceType::R3)
        && invoice.lines.iter().any(|l| l.base_cents != 0)
    {
        said.push(
            "una R2 o R3 por diferencias lleva la base a cero y solo la cuota que se rebaja (ejemplo 3 de «Procedimientos de \
             facturación», preguntas frecuentes de la AEAT)",
        );
    }
    said
}

/// The customer of a complete invoice, with the address that goes on it; a simplified one has none.
fn customer(
    drawn: Option<&Fonts>,
    request: &IssueRequest,
    simplified: bool,
    has_address: bool,
) -> Result<(Option<Recipient>, Option<String>), Fail> {
    Ok(match &request.customer {
        Some(_) if simplified => {
            return Err(invalid("customer", "el registro de una simplificada no lleva destinatario: emita una completa"));
        }
        None if simplified => (None, None),
        None => return Err(invalid("customer", "falta; para una factura simplificada diga «simplified»: true")),
        Some(c) => {
            // Art. 6.1.e RD 1619/2012: a complete invoice has the address of both.
            if !has_address {
                let message = "una factura completa lleva su domicilio (art. 6.1.e RD 1619/2012): repita «verifactu setup» con «nif», «name» y «address»";
                return Err(Fail::new(Class::Setup, "no_issuer_address", message));
            }
            let address = c.address.as_deref().ok_or_else(|| {
                invalid("customer.address", "una factura completa lleva el domicilio del cliente (art. 6.1.e RD 1619/2012)")
            })?;
            let name = printed::<120>(drawn, "customer.name", &c.name)?;
            let mut foreign = c.foreign.clone();
            if let Some(f) = &mut foreign {
                f.id = printed::<20>(drawn, "customer.id", &f.id)?;
            }
            let nif = c.nif.as_deref().map(tidy_nif);
            if let Some(nif) = nif.as_deref().filter(|nif| Nif::new(nif).is_err()) {
                let message = format!(
                    "«{nif}» no es un NIF válido: su letra o cifra de control no cuadra. Que la persona lo compruebe; si el cliente \
                     es de otro país, va en «foreign», no en «nif»"
                );
                return Err(invalid("nif", message));
            }
            let recipient = Recipient { name, nif, foreign };
            (Some(recipient), Some(printed::<250>(drawn, "customer.address", address)?))
        }
    })
}

/// A date of issue that belongs to an earlier month, and so perhaps to a tax return that has been filed.
fn past_month(issued: &str, today: &str) -> Option<String> {
    // «AAAA-MM» of both: dates of this form are in order as texts.
    (issued.get(..7) < today.get(..7)).then(|| {
        format!(
            "la fecha de expedición, {issued}, es de un mes que ya pasó: es la del día en que se expide la factura (art. 6.1.b RD \
             1619/2012); la del servicio o la entrega va en «operationDate»"
        )
    })
}

/// The IRPF that the customer withholds, if any.
fn withheld(said: Option<u32>, tax_alone: bool) -> Result<Option<u32>, Fail> {
    let rate = said.filter(|r| *r != 0);
    // Below 1 % it is a percentage written as it is.
    if rate.is_some_and(|r| !(100..=10_000).contains(&r)) {
        return Err(invalid("irpfRateBps", "en centésimas de punto, de 100 a 10000: 1500 es el 15 %"));
    }
    if tax_alone && rate.is_some() {
        return Err(invalid("irpfRateBps", "una R2 o R3 cambia solo la cuota de IVA: no lleva retención"));
    }
    Ok(rate)
}

/// The record and the document that the request makes today.
fn draft(
    journal: &Journal,
    config: &Config,
    address: Option<&str>,
    request: &IssueRequest,
    now: i64,
) -> Result<(SealRequest, Document, Vec<Copied>), Fail> {
    let original = request.corrects.as_ref().map(|c| original(journal, c)).transpose()?;
    let (kind, sort) = kind(request, original.as_ref())?;
    let simplified = matches!(kind, InvoiceType::F2 | InvoiceType::R5);
    // Today is the day of the time that the record will carry.
    let today = seal::stamp(journal, now)?.date().iso();
    let issue_date = request.issue_date.clone().unwrap_or_else(|| today.clone());
    let date = Date::parse("issueDate", &issue_date)?;
    let mut warnings = Vec::new();
    warnings.extend(past_month(&issue_date, &today));
    let asked = (request.series.as_deref(), request.number.as_deref());
    if let (None, Some(typed)) = asked {
        series::year_first(journal, typed, date.year())?;
    }
    let (number, series) = number(journal, asked, sort, date, &mut warnings)?;
    if request.environment == Env::Production && request.number.is_none() {
        warnings.extend(opens(journal, &series, &number));
    }
    let look = style::of(&config.home, request.print.as_ref())?;
    let fonts = style::loaded(&config.home, &look.style, &look.copies)?;
    // Where another program draws the paper, its fonts are its own affair.
    let drawn = (request.pdf != Some(false)).then_some(&fonts);
    let tax_alone = matches!(kind, InvoiceType::R2 | InvoiceType::R3);
    let Computed { items, lines, total } = compute(drawn, &request.lines, tax_alone)?;

    let seller_address = address.map(|a| printed::<250>(drawn, "address", a)).transpose()?;
    let (recipient, customer_address) = customer(drawn, request, simplified, seller_address.is_some())?;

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
    warnings.extend(no_vat_number(&lines, recipient.as_ref()).map(str::to_owned));
    let rate = withheld(request.irpf_rate_bps, tax_alone)?;
    match kind {
        InvoiceType::R2 => warnings.push(INSOLVENT.to_owned()),
        InvoiceType::R3 => warnings.push(UNPAID.to_owned()),
        _ => {}
    }
    let operation_date = operation_date(request, original.as_ref(), &issue_date, &mut warnings);
    if let Some(original) = &original {
        warnings.extend(taken_back(journal, original, &items, total)?);
        warnings.extend(original.printed.iter().flat_map(|of| unlike(of, recipient.as_ref(), rate, tax_alone)));
    }
    let base = Cents::sum(lines.iter().map(|l| Cents::new(l.base_cents)).collect::<Result<Vec<_>, _>>()?)?;
    let irpf_cents = base.scaled(rate.unwrap_or(0), 10_000)?.get();

    let notes = if request.notes.len() > MAX_NOTES {
        return Err(invalid("notes", format!("hasta {MAX_NOTES}")));
    } else {
        request.notes.iter().map(|n| printed::<500>(drawn, "notes", n)).collect::<Result<Vec<_>, _>>()?
    };
    let explanation = request.corrects.as_ref().and_then(|c| c.explanation.as_deref());
    let explanation = explanation.map(|e| printed::<500>(drawn, "corrects.explanation", e)).transpose()?;
    let of_lines = || items.iter().map(|i| i.description.as_str()).collect::<Vec<_>>().join("; ").chars().take(500).collect();
    let description = request.description.as_deref().map_or_else(of_lines, |said| tidy::field("description", said));
    let invoice = Invoice {
        issuer_nif: config.issuer.nif.clone(),
        number,
        issue_date,
        operation_date,
        kind,
        description,
        recipient,
        lines,
        total_cents: total,
        rectifies: original.map(|o| Rectifies { invoices: vec![o.reference], replaces: None }),
    };
    let seller_name = printed::<120>(drawn, "issuerName", &config.issuer.name)?;
    warnings.extend(look.warnings);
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
        series: Some(series),
        without_pdf: request.pdf == Some(false),
        style: Some(look.style).filter(|style| *style != Style::default()),
    };
    let request_id = request.request_id.clone();
    let series = document.series.clone();
    let record = SealRequest { request_id, environment: request.environment, corrects_record: false, series, invoice };
    Ok((record, document, look.copies))
}

/// The request without the person's yes: the same invoice is asked for, approved or not.
fn digest(request: &IssueRequest) -> Result<String, Fail> {
    Ok(sha256(&serde_json::to_vec(&IssueRequest { approved: None, pdf: None, ..request.clone() })?))
}

/// What a person says yes to: the invoice as it would be made now, with its number, its date, the customer, the lines, the
/// total and everything else that goes on the paper and into the record.
pub(crate) fn approval(env: Env, document: &Document) -> Result<String, Fail> {
    // Who draws the paper is not part of what it says.
    let shown = Document { warnings: Vec::new(), without_pdf: false, ..document.clone() };
    Ok(sha256(&serde_json::to_vec(&(env, shown))?).chars().take(16).collect())
}

/// A real invoice is made only as the person approved it, its number included.
fn as_approved(request: &IssueRequest, document: &Document) -> Result<(), Fail> {
    let Some(said) = &request.approved else {
        if request.environment == Env::Test {
            return Ok(());
        }
        let message = "una factura real se expide como la aprobó la persona: ejecute «issue --check», enséñele el resultado y, \
                       tras su sí, repita la petición con el «approved» que devolvió";
        return Err(invalid("approved", message));
    };
    if *said == approval(request.environment, document)? {
        return Ok(());
    }
    let message = format!(
        "ya no es lo que se aprobó (ahora sería la {}, por un total de {} céntimos): repita «issue --check», enséñelo y pida un sí",
        document.invoice.number, document.invoice.total_cents
    );
    Err(Fail::new(Class::Conflict, "not_approved", message))
}

/// The invoice of this request: the one already sealed, or a new one. `here`: a test invoice that is never to leave.
pub(crate) fn issue(
    journal: &mut Journal,
    config: &Config,
    address: Option<&str>,
    request: &IssueRequest,
    here: bool,
    now: i64,
) -> Result<Entry, Fail> {
    let digest = digest(request)?;
    if let Some(done) = seal::repeated(journal, &request.request_id, &digest)? {
        return Ok(done.clone());
    }
    config.admits(request.environment)?;
    let (record, document, copies) = draft(journal, config, address, request, now)?;
    as_approved(request, &document)?;
    // The copies of the logo and the fonts are there before the record that names them.
    style::keep(&config.home, &copies)?;
    seal::issued(journal, config, record, digest, serde_json::to_value(document)?, here, now)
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
    let (record, document, _) = draft(journal, config, address, request, now)?;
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
