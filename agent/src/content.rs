//! What the printed invoice says: every string of it, in one place. The painter (`pdf.rs`) puts them on the page and says
//! nothing of its own, and `issue` and `show` give the same to a program that draws the invoice itself.
use serde::Serialize;

use crate::input::{Env, ForeignKind, InvoiceType, Treatment};
use crate::issue::{Document, PrintItem, id_name};

/// The accent of the headings, the top rule and the total.
pub(crate) const ACCENT: &str = "#006453";

/// `1.234,56 €`.
pub(crate) fn euros(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let whole = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len().saturating_sub(i)) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    format!("{sign}{grouped},{:02} €", abs % 100)
}

/// `29/12/2026` from `2026-12-29`.
fn day(iso: &str) -> String {
    iso.split('-').rev().collect::<Vec<_>>().join("/")
}

/// `21 %` or `7,5 %` from basis points.
pub(crate) fn percent(bps: u32) -> String {
    let (whole, rest) = (bps / 100, bps % 100);
    if rest == 0 { format!("{whole} %") } else { format!("{whole},{} %", format!("{rest:02}").trim_end_matches('0')) }
}

/// An amount as a number and as the invoice writes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Money {
    pub(crate) cents: i64,
    pub(crate) text: String,
}

fn money(cents: i64) -> Money {
    Money { cents, text: euros(cents) }
}

/// An amount with its words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Sum {
    pub(crate) label: String,
    pub(crate) cents: i64,
    pub(crate) text: String,
}

fn sum(label: impl Into<String>, cents: i64) -> Sum {
    Sum { label: label.into(), cents, text: euros(cents) }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Dated {
    pub(crate) date: String,
    /// The label and the date.
    pub(crate) text: String,
}

fn dated(label: &str, date: &str) -> Dated {
    Dated { date: date.to_owned(), text: format!("{label}: {}", day(date)) }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TestMarks {
    pub(crate) banner: &'static str,
    pub(crate) watermark: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Party {
    pub(crate) heading: &'static str,
    pub(crate) name: String,
    pub(crate) lines: Vec<String>,
    /// How to reach the seller.
    pub(crate) contact: Option<String>,
}

/// How to pay, as far as it was said.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Payment {
    pub(crate) heading: &'static str,
    pub(crate) lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Row {
    pub(crate) description: String,
    pub(crate) quantity: String,
    pub(crate) unit_price: Money,
    pub(crate) discount: Option<Money>,
    /// The rate, or why there is no tax.
    pub(crate) tax: String,
    /// Without tax.
    pub(crate) amount: Money,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Rectifies,
    Cause,
    Explanation,
    Mention,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Paragraph {
    pub(crate) kind: Kind,
    pub(crate) text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Code {
    pub(crate) url: String,
    pub(crate) text_above: &'static str,
    pub(crate) text_below: &'static str,
    pub(crate) size_mm: u8,
    pub(crate) quiet_zone_mm: u8,
    /// Where it goes and how large the words by it are.
    pub(crate) rules: &'static str,
}

const QR_RULES: &str = "Al principio de la factura, antes de su contenido, centrado arriba o arriba a la izquierda; una sola \
                        vez, en la primera página. «QR tributario:» justo encima y «VERI*FACTU» justo debajo, con letra de \
                        tamaño igual o mayor que el de cualquier otro dato. Lado de 30 a 40 mm, corrección de errores M, al \
                        menos 2 mm en blanco alrededor (recomendado 6). AEAT, especificación del QR v0.5.0, apartado 3; art. 21 \
                        Orden HAC/1177/2024.";

/// The invoice as it is printed. The order of the fields is the order of reading.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Content {
    pub(crate) qr: Code,
    pub(crate) title: &'static str,
    pub(crate) number: String,
    pub(crate) number_text: String,
    pub(crate) issue_date: Dated,
    pub(crate) operation_date: Option<Dated>,
    /// Only on a test invoice, on every page.
    pub(crate) test_marks: Option<TestMarks>,
    pub(crate) seller: Party,
    pub(crate) customer: Option<Party>,
    pub(crate) columns: [&'static str; 6],
    pub(crate) lines: Vec<Row>,
    /// Bases and tax by treatment and rate, and what comes before the total.
    pub(crate) summary: Vec<Sum>,
    /// What stands out: what is to be paid.
    pub(crate) total: Sum,
    pub(crate) payment: Option<Payment>,
    /// The name of the copy of the seller's logo.
    pub(crate) logo: Option<String>,
    /// In this order, word for word.
    pub(crate) paragraphs: Vec<Paragraph>,
    pub(crate) notes_heading: &'static str,
    pub(crate) notes: Vec<String>,
    /// At the foot of every page, next to the page number.
    pub(crate) footer: String,
    /// `{page}` and `{pages}` are the numbers.
    pub(crate) page_label: &'static str,
    pub(crate) accent: String,
}

/// The mentions that art. 6.1.j and 6.1.m of RD 1619/2012 ask for.
fn mentions(document: &Document) -> Vec<&'static str> {
    const EU: &str = "AT BE BG CY CZ DE DK EE FI FR GR HR HU IE IT LT LU LV MT NL PL PT RO SE SI SK";
    let european_business = document
        .invoice
        .recipient
        .as_ref()
        .and_then(|r| r.foreign.as_ref())
        .is_some_and(|f| matches!(f.kind, ForeignKind::Vat) && EU.split(' ').any(|country| country == f.country));
    let mut said = Vec::new();
    for line in &document.invoice.lines {
        let mention = match line.treatment {
            Treatment::S1 => continue,
            Treatment::S2 => "Inversión del sujeto pasivo.",
            Treatment::N1 => "Operación no sujeta a IVA.",
            // The customer of another member state accounts for the tax there.
            Treatment::N2 if european_business => "Operación no sujeta a IVA en España. Inversión del sujeto pasivo.",
            Treatment::N2 => "Operación no sujeta a IVA en España por las reglas de localización.",
            Treatment::E1 => "Operación exenta de IVA (art. 20 de la Ley 37/1992).",
            Treatment::E2 => "Operación exenta de IVA (art. 21 de la Ley 37/1992).",
            Treatment::E3 => "Operación exenta de IVA (art. 22 de la Ley 37/1992).",
            Treatment::E4 => "Operación exenta de IVA (arts. 23 y 24 de la Ley 37/1992).",
            Treatment::E5 => "Operación exenta de IVA (art. 25 de la Ley 37/1992).",
            Treatment::E6 => "Operación exenta de IVA.",
        };
        if !said.contains(&mention) {
            said.push(mention);
        }
    }
    said
}

fn title(kind: InvoiceType) -> &'static str {
    match kind {
        InvoiceType::F1 => "FACTURA",
        InvoiceType::F2 => "FACTURA SIMPLIFICADA",
        InvoiceType::R5 => "FACTURA RECTIFICATIVA SIMPLIFICADA",
        InvoiceType::R1 | InvoiceType::R2 | InvoiceType::R3 | InvoiceType::R4 => "FACTURA RECTIFICATIVA",
    }
}

fn reason(kind: InvoiceType) -> &'static str {
    match kind {
        InvoiceType::R1 => "art. 80.Uno, Dos y Seis de la Ley 37/1992 o error fundado en derecho",
        InvoiceType::R2 => "art. 80.Tres de la Ley 37/1992",
        InvoiceType::R3 => "art. 80.Cuatro de la Ley 37/1992",
        InvoiceType::R4 => "otras causas",
        InvoiceType::R5 => "factura simplificada",
        InvoiceType::F1 | InvoiceType::F2 => "",
    }
}

fn parties(document: &Document) -> (Party, Option<Party>) {
    let mut lines = vec![format!("NIF {}", document.seller_nif)];
    lines.extend(document.seller_address.clone());
    let style = document.style.clone().unwrap_or_default();
    let contact = [style.email, style.phone].into_iter().flatten().collect::<Vec<_>>().join("  ·  ");
    let contact = Some(contact).filter(|c| !c.is_empty());
    let seller = Party { heading: "EMISOR", name: document.seller_name.clone(), lines, contact };
    let customer = document.invoice.recipient.as_ref().map(|r| {
        let id = match (&r.nif, &r.foreign) {
            (Some(nif), _) => Some(format!("NIF {nif}")),
            // A Spanish tax id stays one, though the record identifies it apart.
            (None, Some(f)) if matches!(f.kind, ForeignKind::Unregistered) => Some(format!("NIF {}", f.id)),
            (None, Some(f)) => Some(format!("{} {} ({})", id_name(f.kind), f.id, f.country)),
            (None, None) => None,
        };
        let lines = id.into_iter().chain(document.customer_address.clone()).collect();
        Party { heading: "CLIENTE", name: r.name.clone(), lines, contact: None }
    });
    (seller, customer)
}

fn row(item: &PrintItem) -> Row {
    let tax = match (item.treatment, item.rate_bps) {
        (_, Some(rate)) => percent(rate),
        (Treatment::S2, None) => "ISP".to_owned(),
        (Treatment::N1 | Treatment::N2, None) => "No suj.".to_owned(),
        _ => "Exento".to_owned(),
    };
    Row {
        description: item.description.clone(),
        quantity: item.quantity.replace('.', ","),
        unit_price: money(item.unit_price_cents),
        discount: (item.discount_cents != 0).then(|| money(item.discount_cents)),
        tax,
        amount: money(item.base_cents),
    }
}

/// Bases and tax apart by treatment and rate (art. 6.2), the total, and what the customer withholds.
fn totals(document: &Document) -> (Vec<Sum>, Sum) {
    let sums = document.totals();
    let mut summary = Vec::new();
    for line in &document.invoice.lines {
        if let (Some(rate), Some(tax)) = (line.rate_bps, line.tax_cents) {
            summary.push(sum(format!("Base imponible al {}", percent(rate)), line.base_cents));
            summary.push(sum(format!("IVA {}", percent(rate)), tax));
        } else {
            let label = match line.treatment {
                Treatment::S2 => "Base con inversión del sujeto pasivo",
                Treatment::N1 | Treatment::N2 => "Importe no sujeto",
                _ => "Base exenta",
            };
            summary.push(sum(label, line.base_cents));
        }
    }
    let Some(rate) = document.irpf_rate_bps else {
        return (summary, sum("Total factura", sums.total_cents));
    };
    summary.push(sum("Total factura", sums.total_cents));
    summary.push(sum(format!("Retención IRPF {}", percent(rate)), sums.irpf_cents.saturating_neg()));
    (summary, sum("Total a pagar", sums.payable_cents))
}

fn payment(document: &Document) -> Option<Payment> {
    let style = document.style.as_ref()?;
    let due = style.due_date.as_deref().map(|d| format!("Vencimiento  {}", day(d)));
    let iban = style.iban.as_ref().map(|i| format!("IBAN  {i}"));
    let heading = if iban.is_some() { "TRANSFERENCIA" } else { "PAGO" };
    let reference = style.reference.as_ref().map(|r| format!("Referencia  {r}"));
    let lines: Vec<String> = [iban, due, reference].into_iter().flatten().collect();
    (!lines.is_empty()).then_some(Payment { heading, lines })
}

fn paragraphs(document: &Document) -> Vec<Paragraph> {
    let invoice = &document.invoice;
    let said = |kind, text: String| Paragraph { kind, text };
    let mut all = Vec::new();
    if let Some(rectifies) = &invoice.rectifies {
        for of in &rectifies.invoices {
            let text = format!("Rectifica la factura {}, de fecha {}.", of.number, day(&of.issue_date));
            all.push(said(Kind::Rectifies, text));
        }
        all.push(said(Kind::Cause, format!("Rectificación por diferencias ({}).", reason(invoice.kind))));
        all.push(said(Kind::Cause, "Los importes de esta factura se suman a los de la factura rectificada.".to_owned()));
    }
    for item in &document.items {
        if let (Some(base), Some(rate)) = (item.unpaid_base_cents, item.rate_bps) {
            let what = if base > 0 {
                "La base no cambia: se rebaja solo la cuota de IVA de lo no cobrado, sobre una base de"
            } else {
                "La base no cambia: se repercute de nuevo solo la cuota de IVA, sobre una base de"
            };
            let base = euros(base.saturating_abs());
            all.push(said(Kind::Cause, format!("{what} {base} al {}.", percent(rate))));
        }
    }
    all.extend(document.explanation.clone().map(|text| said(Kind::Explanation, text)));
    all.extend(mentions(document).into_iter().map(|text| said(Kind::Mention, text.to_owned())));
    all
}

/// What the paper of this document says. `url` is that of its record.
pub(crate) fn of(document: &Document, url: &str, env: Env) -> Content {
    let invoice = &document.invoice;
    let (seller, customer) = parties(document);
    let (summary, total) = totals(document);
    let operation = invoice.operation_date.as_deref().filter(|d| *d != invoice.issue_date);
    let test =
        TestMarks { banner: "FACTURA DE PRUEBA — NO ES REAL — SIN VALIDEZ FISCAL", watermark: "PRUEBA · SIN VALIDEZ" };
    Content {
        qr: Code {
            url: url.to_owned(),
            text_above: "QR tributario:",
            text_below: "VERI*FACTU",
            size_mm: 35,
            quiet_zone_mm: 6,
            rules: QR_RULES,
        },
        title: title(invoice.kind),
        number: invoice.number.clone(),
        number_text: format!("N.º {}", invoice.number),
        issue_date: dated("Fecha de expedición", &invoice.issue_date),
        operation_date: operation.map(|d| dated("Fecha de la operación", d)),
        test_marks: (env == Env::Test).then_some(test),
        seller,
        customer,
        columns: ["DESCRIPCIÓN", "CANT.", "PRECIO", "DTO.", "IVA", "IMPORTE"],
        lines: document.items.iter().map(row).collect(),
        summary,
        // Nobody is asked to pay an invoice that leaves nothing to pay, such as a correction downwards.
        payment: payment(document).filter(|_| total.cents > 0),
        total,
        logo: document.style.as_ref().and_then(|s| s.logo.clone()),
        paragraphs: paragraphs(document),
        notes_heading: "NOTAS",
        notes: document.notes.clone(),
        footer: format!("Factura {}", invoice.number),
        page_label: "página {page} de {pages}",
        accent: document.style.as_ref().and_then(|s| s.accent.clone()).unwrap_or_else(|| ACCENT.to_owned()),
    }
}
