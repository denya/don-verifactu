//! The printed invoice against the records of it: a record may be corrected, but never into something else than the paper.
use roxmltree::{Document as Xml, Node};
use serde::Deserialize as _;

use crate::content;
use crate::fail::{Class, Fail};
use crate::input::{Env, Foreign, ForeignKind, Invoice};
use crate::issue::Document;
use crate::journal::{Entry, Journal, Operation, Status};

/// Parts of a record that the paper does not show: the chain, the system, the flags of a correction, what the invoice is
/// for and the regime of its lines.
const NOT_PRINTED: [&str; 10] = [
    "RefExterna",
    "Subsanacion",
    "RechazoPrevio",
    "DescripcionOperacion",
    "ClaveRegimen",
    "Encadenamiento",
    "SistemaInformatico",
    "FechaHoraHusoGenRegistro",
    "TipoHuella",
    "Huella",
];

/// The records that register an invoice, the first one first.
fn altas<'a>(journal: &'a Journal, number: &'a str) -> impl DoubleEndedIterator<Item = &'a Entry> {
    journal.entries.iter().filter(move |e| e.record.number == number && e.record.operation == Operation::Alta)
}

/// Lets a corrected record through only if the invoice would print as it did. What a record states of the invoices that it
/// corrects is not all on paper, so it is compared apart.
pub(crate) fn keeps(journal: &Journal, invoice: &Invoice, env: Env) -> Result<(), Fail> {
    let Some((entry, document)) = altas(journal, &invoice.number).find_map(|e| Some((e, e.record.document.as_ref()?))) else {
        return Ok(());
    };
    let printed = Document::deserialize(document)?;
    let corrected = Document { invoice: invoice.clone(), ..printed.clone() };
    let url = entry.record.qr_url.as_deref().unwrap_or_default();
    let same = serde_json::to_value(&printed.invoice.rectifies)? == serde_json::to_value(&invoice.rectifies)?
        && content::of(&printed, url, env) == content::of(&corrected, url, env);
    if same {
        return Ok(());
    }
    let message = "eso consta en la factura expedida: se cambia con una factura rectificativa, no en el registro (art. 15.1 \
                   RD 1619/2012). Si la factura no llegó a entregarse, anúlela con «cancel» y expida otra";
    Err(Fail::new(Class::Conflict, "on_the_invoice", message))
}

fn name<'a>(node: Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

/// The customer of a record under the name that the paper gives their number: «NIF», whether it is stated as the tax id in
/// force or as one that the census does not have (identification 07).
fn customer(part: Node<'_, '_>) -> String {
    let said = |wanted: &str| part.descendants().find(|n| name(*n) == wanted).and_then(|n| n.text());
    if said("IDType") != Some("07") {
        return fields(part);
    }
    ["NombreRazon", "=", said("NombreRazon").unwrap_or_default(), ";NIF=", said("ID").unwrap_or_default(), ";"].concat()
}

/// The fields under a part of a record, as text that can be compared.
fn fields(part: Node<'_, '_>) -> String {
    let leaf = |n: &Node<'_, '_>| n.is_element() && n.first_element_child().is_none() && !NOT_PRINTED.contains(&name(*n));
    let said = part.descendants().filter(leaf).flat_map(|n| [name(n), "=", n.text().unwrap_or_default(), ";"]);
    said.collect()
}

fn wrapped(record_xml: &str) -> String {
    format!("<r xmlns:sf=\"x\">{record_xml}</r>")
}

/// What a record says of its invoice that the paper says too.
fn on_record(record_xml: &str) -> Option<Vec<String>> {
    let xml = wrapped(record_xml);
    let xml = Xml::parse(&xml).ok()?;
    let record = xml.root_element().first_element_child()?;
    let mut said = Vec::new();
    for part in record.children().filter(|n| n.is_element() && !NOT_PRINTED.contains(&name(*n))) {
        if name(part) == "Desglose" {
            let mut lines: Vec<String> = part.children().filter(Node::is_element).map(fields).collect();
            lines.sort();
            said.append(&mut lines);
        } else if name(part) == "Destinatarios" {
            said.push(customer(part));
        } else {
            said.push(fields(part));
        }
    }
    Some(said)
}

fn held(e: &Entry) -> bool {
    matches!(e.status, Status::Accepted | Status::AcceptedWithErrors)
}

/// The place in the journal of a record that says other than the paper and that the AEAT holds or may yet take. An earlier
/// version of this program let such a correction through.
pub(crate) fn mismatch(journal: &Journal, number: &str) -> Option<usize> {
    let printed = altas(journal, number).find(|e| e.record.document.is_some())?;
    let paper = on_record(&printed.record.xml);
    let records: Vec<&Entry> = altas(journal, number).collect();
    let in_force = records.iter().rposition(|e| held(e)).unwrap_or(0);
    let other = |e: &&&Entry| e.status != Status::Rejected && on_record(&e.record.xml) != paper;
    records.iter().skip(in_force).find(other).map(|e| e.record.seq)
}

/// A corrective invoice, and what it adds to the total of the one that it corrects when it states the differences.
pub(crate) struct Correction {
    pub(crate) number: String,
    pub(crate) adds: Option<i64>,
}

/// The total of a record, in cents.
pub(crate) fn total(record_xml: &str) -> Option<i64> {
    let said = record_xml.split("<sf:ImporteTotal>").nth(1)?.split('<').next()?;
    said.replace('.', "").parse().ok()
}

/// Whether an invoice is cancelled, or on its way to it.
pub(crate) fn cancelled(journal: &Journal, number: &str) -> bool {
    let cancels = |e: &Entry| e.record.operation == Operation::Cancel && e.status != Status::Rejected;
    journal.entries.iter().any(|e| e.record.number == number && cancels(e))
}

/// The corrective invoices of this one that stand.
pub(crate) fn corrections(journal: &Journal, number: &str) -> Vec<Correction> {
    // The records are of this program: their tags are always written the same way, and a number needs no escape.
    let named = format!("<sf:NumSerieFactura>{number}</sf:NumSerieFactura>");
    let corrects = |xml: &str| {
        let list = xml.split("<sf:FacturasRectificadas>").nth(1).and_then(|rest| rest.split("</sf:FacturasRectificadas>").next());
        list.is_some_and(|list| list.contains(&named))
    };
    let mut all: Vec<Correction> = Vec::new();
    for Entry { record, .. } in journal.entries.iter().filter(|e| e.record.operation == Operation::Alta) {
        let seen = all.iter().any(|c| c.number == record.number);
        if !seen && corrects(&record.xml) && !cancelled(journal, &record.number) {
            let by_difference = record.xml.contains("<sf:TipoRectificativa>I<");
            all.push(Correction { number: record.number.clone(), adds: total(&record.xml).filter(|_| by_difference) });
        }
    }
    all
}

/// The printed invoice with what only the records say, taken from the record in force: the last one that the AEAT holds,
/// or else the last one that it has not refused.
pub(crate) fn in_force(journal: &Journal, mut invoice: Invoice) -> Invoice {
    let number = invoice.number.clone();
    let last = altas(journal, &number)
        .rev()
        .find(|e| held(e))
        .or_else(|| altas(journal, &number).rev().find(|e| e.status != Status::Rejected));
    let Some(xml) = last.map(|e| wrapped(&e.record.xml)) else {
        return invoice;
    };
    let Ok(xml) = Xml::parse(&xml) else {
        return invoice;
    };
    let named = |wanted: &'static str| xml.descendants().filter(move |n| name(*n) == wanted);
    if let Some(description) = named("DescripcionOperacion").find_map(|n| n.text()) {
        description.clone_into(&mut invoice.description);
    }
    // How the customer is identified may have changed behind the same print: as the tax id, or as one not in the census.
    if let Some(party) = named("IDDestinatario").next()
        && let Some(recipient) = invoice.recipient.as_mut()
    {
        let said = |wanted: &str| party.descendants().find(|n| name(*n) == wanted).and_then(|n| n.text()).map(str::to_owned);
        if let Some(nif) = said("NIF") {
            (recipient.nif, recipient.foreign) = (Some(nif), None);
        } else if said("IDType").as_deref() == Some("07")
            && let Some(id) = said("ID")
        {
            let foreign = Foreign { country: "ES".to_owned(), kind: ForeignKind::Unregistered, id };
            (recipient.nif, recipient.foreign) = (None, Some(foreign));
        }
    }
    for (line, detail) in invoice.lines.iter_mut().zip(named("DetalleDesglose")) {
        line.export = detail.children().any(|n| name(n) == "ClaveRegimen" && n.text() == Some("02"));
    }
    invoice
}
