//! Reads the answers of the AEAT, and the sealed records themselves when the chain is audited.
use roxmltree::{Document, Node};
use verifactu_core::{AltaFields, CancelFields, Date};

use crate::fail::{Class, Fail};
use crate::journal::{Entry, Operation, REFUSED_MESSAGE, Record, RecordResult, Status, UNREADABLE};

/// What the AEAT says of a message.
#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) csv: Option<String>,
    pub(crate) wait_seconds: i64,
    pub(crate) results: Vec<RecordResult>,
}

fn child<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|n| n.tag_name().name() == name)
}

fn text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name).and_then(|n| n.text())
}

fn unreadable(detail: impl Into<String>) -> Fail {
    Fail::new(Class::Network, "unexpected_answer", detail)
}

/// The longest wait that is believed: one day.
const MAX_WAIT: i64 = 86_400;
/// The AEAT already holds a record of this invoice.
pub(crate) const DUPLICATE: &str = "3000";
/// The AEAT already holds the cancellation of this invoice.
const ALREADY_CANCELLED: &str = "3001";
/// Refusals of a whole message that some record of it can cause: schema, structure, dates and characters. The meaning of each
/// is in `contracts/aeat/errores.properties`.
const RECORD_FAULTS: [&str; 6] = ["4102", "4103", "4106", "4119", "4136", "4137"];

/// The first number of four digits: `Codigo[4102].El XML no cumple el esquema`.
pub(crate) fn fault_code(text: &str) -> Option<&str> {
    text.split(|c: char| !c.is_ascii_digit()).find(|digits| digits.len() == 4)
}

fn parse(xml: &str) -> Result<Document<'_>, Fail> {
    let doc = Document::parse(xml).map_err(|e| unreadable(format!("la respuesta no es XML: {e}")))?;
    if let Some(fault) = doc.descendants().find(|n| n.tag_name().name() == "Fault") {
        let (code, detail) = (text(fault, "faultcode").unwrap_or(""), text(fault, "faultstring").unwrap_or(""));
        let kind = match fault_code(detail) {
            _ if !code.ends_with("Client") => "service_fault",
            Some(number) if RECORD_FAULTS.contains(&number) => UNREADABLE,
            _ => REFUSED_MESSAGE,
        };
        return Err(Fail::new(Class::Network, kind, detail));
    }
    Ok(doc)
}

/// Reads the answer to the message that carried `sent`. A record that it does not mention has no result.
///
/// Per `contracts/aeat/RespuestaSuministro.xsd`, `IDFactura` (issuer NIF, series+number, issue date) and
/// `Operacion/TipoOperacion` (`Alta` or `Anulacion`) are mandatory on every `RespuestaLinea`; `RefExterna` is optional.
/// A line counts only when all of those match the record. Contradictory matching lines for one record go to `NeedsReview`.
pub(crate) fn read(xml: &str, sent: &[&Entry]) -> Result<Answer, Fail> {
    let doc = parse(xml)?;
    let root = doc
        .descendants()
        .find(|n| n.tag_name().name() == "RespuestaRegFactuSistemaFacturacion")
        .ok_or_else(|| unreadable("la respuesta no es la del servicio"))?;
    let lines: Vec<_> = root.children().filter(|n| n.tag_name().name() == "RespuestaLinea").collect();
    let results = sent
        .iter()
        .filter_map(|entry| {
            let ours = Named::of(&entry.record)?;
            let reference = entry.record.seq.to_string();
            let operation = match entry.record.operation {
                Operation::Alta => "Alta",
                Operation::Cancel => "Anulacion",
            };
            let same = |l: &&Node<'_, '_>| {
                child(**l, "IDFactura").and_then(|id| Named::read(id, "", &ours.hash)).as_ref() == Some(&ours)
                    && child(**l, "Operacion").and_then(|o| text(o, "TipoOperacion")) == Some(operation)
                    && text(**l, "RefExterna").is_none_or(|r| r == reference)
            };
            let mut matched = lines.iter().filter(same).map(|line| result(*line, entry));
            let first = matched.next()?;
            if matched.any(|other| other.status != first.status || other.code != first.code) {
                Some(RecordResult {
                    seq: entry.record.seq,
                    status: Status::NeedsReview,
                    code: None,
                    message: Some("la AEAT devolvió respuestas contradictorias para este registro".to_owned()),
                })
            } else {
                Some(first)
            }
        })
        .collect();
    Ok(Answer {
        csv: text(root, "CSV").map(str::to_owned),
        wait_seconds: text(root, "TiempoEsperaEnvio").and_then(|t| t.parse().ok()).unwrap_or(60).clamp(0, MAX_WAIT),
        results,
    })
}

fn result(line: Node<'_, '_>, entry: &Entry) -> RecordResult {
    let code = text(line, "CodigoErrorRegistro");
    let status = match (text(line, "EstadoRegistro"), code) {
        (Some("Correcto"), _) => Status::Accepted,
        (Some("AceptadoConErrores"), _) => Status::AcceptedWithErrors,
        // It may be this same record, from an attempt whose answer was lost, or another one.
        (Some("Incorrecto"), Some(DUPLICATE | ALREADY_CANCELLED)) => Status::NeedsReview,
        // Refused now, but an earlier message whose answer was lost may have brought it in.
        (Some("Incorrecto"), _) if entry.prior == Status::Unknown => Status::NeedsReview,
        (Some("Incorrecto"), _) => Status::Rejected,
        _ => Status::NeedsReview,
    };
    RecordResult {
        seq: entry.record.seq,
        status,
        code: code.map(str::to_owned),
        message: text(line, "DescripcionErrorRegistro").map(str::to_owned),
    }
}

/// Whether the AEAT refused the record because of what it already holds.
pub(crate) fn already_held(code: Option<&str>) -> bool {
    matches!(code, Some(DUPLICATE | ALREADY_CANCELLED))
}

/// What the AEAT holds of one invoice.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Held {
    Nothing,
    /// Something, and the answer does not say enough to know whose record it is.
    Unclear,
    Known(RecordResult),
}

/// Reads what the AEAT holds under the number and the date of `entry`.
pub(crate) fn held(xml: &str, entry: &Entry) -> Result<Held, Fail> {
    let doc = parse(xml)?;
    let root = doc
        .descendants()
        .find(|n| n.tag_name().name() == "RespuestaConsultaFactuSistemaFacturacion")
        .ok_or_else(|| unreadable("la respuesta no es la de la consulta"))?;
    let ours = Named::of(&entry.record);
    let same = |n: &Node<'_, '_>| {
        ours.is_some() && child(*n, "IDFactura").and_then(|id| Named::read(id, "", &entry.record.hash)) == ours
    };
    let Some(found) =
        root.children().filter(|n| n.tag_name().name() == "RegistroRespuestaConsultaFactuSistemaFacturacion").find(same)
    else {
        return Ok(Held::Nothing);
    };
    let state = child(found, "EstadoRegistro").ok_or_else(|| unreadable("la consulta no dice el estado"))?;
    // The hash is optional in this answer: without it nothing can be said of an invoice.
    let hash = child(found, "DatosRegistroFacturacion").and_then(|d| text(d, "Huella"));
    let ours = hash == Some(entry.record.hash.as_str());
    let said = |status, code: Option<&str>, message: Option<&str>| {
        let (code, message) = (code.map(str::to_owned), message.map(str::to_owned));
        Ok(Held::Known(RecordResult { seq: entry.record.seq, status, code, message }))
    };
    match (text(state, "EstadoRegistro"), entry.record.operation) {
        // The invoice is cancelled, which is all that this record asks for.
        (Some("Anulado"), Operation::Cancel) => said(Status::Accepted, None, None),
        // The invoice stands, so the cancellation did not arrive, unless the AEAT itself said that it had it.
        (Some("Correcto" | "AceptadoConErrores"), Operation::Cancel) if !already_held(entry.code.as_deref()) => {
            said(Status::Rejected, entry.code.as_deref(), entry.message.as_deref())
        }
        (Some("Correcto"), Operation::Alta) if ours => said(Status::Accepted, None, None),
        (Some("AceptadoConErrores"), Operation::Alta) if ours => {
            said(Status::AcceptedWithErrors, text(state, "CodigoErrorRegistro"), text(state, "DescripcionErrorRegistro"))
        }
        (Some("Correcto" | "AceptadoConErrores" | "Anulado"), Operation::Alta) if hash.is_some() && !ours => {
            said(Status::Rejected, Some(DUPLICATE), Some("la AEAT tiene otro registro con este número de factura"))
        }
        _ => Ok(Held::Unclear),
    }
}

/// The date of the invoice of this number that the AEAT holds, whoever recorded it and whether or not it was cancelled later.
pub(crate) fn date_held(xml: &str, issuer: &str, number: &str) -> Result<Option<String>, Fail> {
    let doc = parse(xml)?;
    let root = doc
        .descendants()
        .find(|n| n.tag_name().name() == "RespuestaConsultaFactuSistemaFacturacion")
        .ok_or_else(|| unreadable("la respuesta no es la de la consulta"))?;
    let found = root.children().filter_map(|n| Named::read(child(n, "IDFactura")?, "", ""));
    Ok(found.into_iter().find(|n| n.issuer == issuer && n.number == number).map(|n| n.date))
}

/// A record as the next one names it (art. 7 of Orden HAC/1177/2024): its invoice and its digest, as the XML writes them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) issuer: String,
    pub(crate) number: String,
    pub(crate) date: String,
    pub(crate) hash: String,
}

impl Named {
    /// What the journal says of a record; `None` when its date is not one.
    pub(crate) fn of(record: &Record) -> Option<Self> {
        let date = Date::parse("issueDate", &record.issue_date).ok()?.to_string();
        Some(Self { issuer: record.issuer.clone(), number: record.number.clone(), date, hash: record.hash.clone() })
    }

    /// Reads `IDFactura`, or `RegistroAnterior`, whose elements end in `suffix`.
    fn read(node: Node<'_, '_>, suffix: &str, hash: &str) -> Option<Self> {
        let field = |name: &str| text(node, &format!("{name}{suffix}")).map(str::to_owned);
        Some(Self {
            issuer: field("IDEmisorFactura")?,
            number: field("NumSerieFactura")?,
            date: field("FechaExpedicionFactura")?,
            hash: hash.to_owned(),
        })
    }
}

/// Recomputes the digest of a sealed record from its XML alone. Returns the record and the one that it says is before it: none
/// if it says that it is the first. A record that says neither, or both, or whose digest is another, is not one.
pub(crate) fn recompute(record_xml: &str) -> Option<(Named, Option<Named>)> {
    let doc = format!("<r xmlns:sf=\"x\">{record_xml}</r>");
    let doc = Document::parse(&doc).ok()?;
    let record = doc.root_element().first_element_child()?;
    let chaining = child(record, "Encadenamiento")?;
    let previous = match (text(chaining, "PrimerRegistro"), child(chaining, "RegistroAnterior")) {
        (Some("S"), None) => None,
        (None, Some(link)) => Some(Named::read(link, "", text(link, "Huella")?)?),
        _ => return None,
    };
    let previous_hash = previous.as_ref().map_or("", |p| p.hash.as_str());
    let at = text(record, "FechaHoraHusoGenRegistro")?;
    let suffix = match record.tag_name().name() {
        "RegistroAlta" => "",
        "RegistroAnulacion" => "Anulada",
        _ => return None,
    };
    let own = Named::read(child(record, "IDFactura")?, suffix, text(record, "Huella")?)?;
    let (issuer, number, date) = (own.issuer.as_str(), own.number.as_str(), own.date.as_str());
    let hash = if suffix.is_empty() {
        let (kind, tax, total) = (text(record, "TipoFactura")?, text(record, "CuotaTotal")?, text(record, "ImporteTotal")?);
        AltaFields { issuer, number, date, kind, tax, total, previous: previous_hash, at }.hash()
    } else {
        CancelFields { issuer, number, date, previous: previous_hash, at }.hash()
    };
    (own.hash == hash.as_str()).then_some((own, previous))
}
