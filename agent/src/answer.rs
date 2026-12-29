//! Reads the answers of the AEAT, and the sealed records themselves when the chain is audited.
use roxmltree::{Document, Node};
use verifactu_core::{AltaFields, CancelFields, Date};

use crate::fail::{Class, Fail};
use crate::journal::{Entry, Operation, REFUSED_MESSAGE, RecordResult, Status, UNREADABLE};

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
            let seq = entry.record.seq.to_string();
            let date = Date::parse("issueDate", &entry.record.issue_date).ok()?.to_string();
            let op = match entry.record.operation {
                Operation::Alta => "Alta",
                Operation::Cancel => "Anulacion",
            };
            let same = |l: &&Node<'_, '_>| {
                let id_matches = child(**l, "IDFactura").is_some_and(|id| {
                    text(id, "IDEmisorFactura") == Some(entry.record.issuer.as_str())
                        && text(id, "NumSerieFactura") == Some(entry.record.number.as_str())
                        && text(id, "FechaExpedicionFactura") == Some(date.as_str())
                });
                let op_matches = child(**l, "Operacion").and_then(|o| text(o, "TipoOperacion")) == Some(op);
                let ref_matches = text(**l, "RefExterna").is_none_or(|r| r == seq);
                id_matches && op_matches && ref_matches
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
    let date = Date::parse("issueDate", &entry.record.issue_date)?.to_string();
    let same = |n: &Node<'_, '_>| {
        child(*n, "IDFactura").is_some_and(|id| {
            text(id, "NumSerieFactura") == Some(entry.record.number.as_str())
                && text(id, "FechaExpedicionFactura") == Some(date.as_str())
        })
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

/// Recomputes the digest of a sealed record from its XML alone and returns it with the digest that it chains to.
pub(crate) fn recompute(record_xml: &str) -> Option<(String, String)> {
    let doc = format!("<r xmlns:sf=\"x\">{record_xml}</r>");
    let doc = Document::parse(&doc).ok()?;
    let record = doc.root_element().first_element_child()?;
    let id = child(record, "IDFactura")?;
    let previous = match child(child(record, "Encadenamiento")?, "RegistroAnterior") {
        Some(link) => text(link, "Huella")?,
        None => "",
    };
    let at = text(record, "FechaHoraHusoGenRegistro")?;
    let hash = if record.tag_name().name() == "RegistroAlta" {
        AltaFields {
            issuer: text(id, "IDEmisorFactura")?,
            number: text(id, "NumSerieFactura")?,
            date: text(id, "FechaExpedicionFactura")?,
            kind: text(record, "TipoFactura")?,
            tax: text(record, "CuotaTotal")?,
            total: text(record, "ImporteTotal")?,
            previous,
            at,
        }
        .hash()
    } else {
        CancelFields {
            issuer: text(id, "IDEmisorFacturaAnulada")?,
            number: text(id, "NumSerieFacturaAnulada")?,
            date: text(id, "FechaExpedicionFacturaAnulada")?,
            previous,
            at,
        }
        .hash()
    };
    (text(record, "Huella") == Some(hash.as_str())).then(|| (hash.to_string(), previous.to_owned()))
}
