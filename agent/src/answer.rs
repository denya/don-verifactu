//! Reads the answers of the AEAT, and the sealed records themselves when the chain is audited.
use roxmltree::{Document, Node};
use verifactu_core::{AltaFields, CancelFields};

use crate::fail::{Class, Fail};
use crate::journal::{Entry, Operation, RecordResult, Status};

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

/// Reads the answer to the message that carried `sent`.
pub(crate) fn read(xml: &str, sent: &[&Entry]) -> Result<Answer, Fail> {
    let doc = Document::parse(xml).map_err(|e| unreadable(format!("la respuesta no es XML: {e}")))?;
    if let Some(fault) = doc.descendants().find(|n| n.tag_name().name() == "Fault") {
        let (code, detail) = (text(fault, "faultcode").unwrap_or(""), text(fault, "faultstring").unwrap_or(""));
        let kind = if code.ends_with("Client") { "refused_message" } else { "service_fault" };
        return Err(Fail::new(Class::Network, kind, detail));
    }
    let root = doc
        .descendants()
        .find(|n| n.tag_name().name() == "RespuestaRegFactuSistemaFacturacion")
        .ok_or_else(|| unreadable("la respuesta no es la del servicio"))?;
    let lines: Vec<_> = root.children().filter(|n| n.tag_name().name() == "RespuestaLinea").collect();
    let results = sent
        .iter()
        .map(|entry| {
            let reference = entry.record.seq.to_string();
            let line = lines.iter().find(|l| text(**l, "RefExterna") == Some(reference.as_str()));
            let number = line.and_then(|l| child(*l, "IDFactura")).and_then(|id| text(id, "NumSerieFactura"));
            match line {
                Some(line) if number == Some(entry.record.number.as_str()) => result(*line, entry),
                _ => RecordResult {
                    seq: entry.record.seq,
                    status: Status::NeedsReview,
                    code: None,
                    message: Some("la respuesta no menciona este registro".to_owned()),
                },
            }
        })
        .collect();
    Ok(Answer {
        csv: text(root, "CSV").map(str::to_owned),
        wait_seconds: text(root, "TiempoEsperaEnvio").and_then(|t| t.parse().ok()).unwrap_or(60),
        results,
    })
}

fn result(line: Node<'_, '_>, entry: &Entry) -> RecordResult {
    let code = text(line, "CodigoErrorRegistro");
    let duplicate = child(line, "RegistroDuplicado").and_then(|d| text(d, "EstadoRegistroDuplicado"));
    let status = match (text(line, "EstadoRegistro"), code) {
        (Some("Correcto"), _) => Status::Accepted,
        (Some("AceptadoConErrores"), _) => Status::AcceptedWithErrors,
        // The first attempt did arrive: the AEAT already holds this record.
        (Some("Incorrecto"), Some("3000")) if entry.attempted => match duplicate {
            Some("Correcta") => Status::Accepted,
            Some("AceptadaConErrores") => Status::AcceptedWithErrors,
            _ => Status::NeedsReview,
        },
        // Already cancelled: by this same record, when an earlier attempt went unanswered.
        (Some("Incorrecto"), Some("3001")) if entry.attempted && entry.record.operation == Operation::Cancel => Status::Accepted,
        (Some("Incorrecto"), Some("3000" | "3001")) => Status::NeedsReview,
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
