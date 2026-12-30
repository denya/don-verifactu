//! Decides what a request means for the chain, and seals it. No network.
use serde::Serialize;
use verifactu_core::{Correction, Date, InvoiceId, Prior, Rejected, Sealed, Stamp, Text, qr_url, seal, seal_cancellation};

use crate::answer::{DUPLICATE, Named, recompute};
use crate::config::Config;
use crate::fail::{Class, Fail};
use crate::input::{CancelRequest, Env, SealRequest, StatedRecord, invoice_id};
use crate::journal::{Entry, Event, Journal, Operation, Record, RecordResult, Status, sha256};
use crate::{leave, paper, series};

fn conflict(code: &'static str, message: impl Into<String>) -> Fail {
    Fail::new(Class::Conflict, code, message)
}

/// What the journal knows of one invoice.
struct History {
    held: bool,
    cancelled: bool,
    last: Option<(Operation, Status)>,
}

fn history(journal: &Journal, id: &InvoiceId) -> Result<History, Fail> {
    let mut h = History { held: false, cancelled: false, last: None };
    for e in journal.entries.iter().filter(|e| e.record.number == id.number.as_str()) {
        if e.record.issue_date != id.date.iso() {
            return Err(conflict("number_used", format!("{} ya se expidió con fecha {}", id.number, e.record.issue_date)));
        }
        if matches!(e.status, Status::Accepted | Status::AcceptedWithErrors) {
            h.held = e.record.operation == Operation::Alta;
            h.cancelled = e.record.operation == Operation::Cancel;
        }
        // Nobody is to be asked about a test record that stays here.
        if e.status == Status::Local {
            h.cancelled = e.record.operation == Operation::Cancel;
        }
        // Refused because the AEAT holds another record of the same invoice.
        if e.code.as_deref() == Some(DUPLICATE) {
            h.held = true;
        }
        h.last = Some((e.record.operation, e.status));
    }
    Ok(h)
}

impl History {
    /// Its records stay on this computer: those that follow stay too.
    fn here(&self) -> bool {
        matches!(self.last, Some((_, Status::Local)))
    }

    /// The state of the invoice, once the AEAT has answered about all its records.
    fn settled(&self) -> Result<(Operation, Status), Fail> {
        match self.last {
            None => Err(conflict("unknown_invoice", "no hay ningún registro de esa factura")),
            Some((_, Status::Queued | Status::Unknown | Status::NeedsReview)) => {
                Err(conflict("not_settled", "la AEAT aún no ha respondido sobre el registro anterior de esa factura"))
            }
            Some(_) if self.cancelled => Err(conflict("cancelled", "la factura está anulada y su número no se reutiliza")),
            Some(last) => Ok(last),
        }
    }
}

/// Keeps test records on this computer for good: those of `which` that have not left. The real environment has none.
pub(crate) fn keep_here(journal: &mut Journal, env: Env, which: impl Fn(&Entry) -> bool, now: i64) -> Result<(), Fail> {
    let records: Vec<usize> =
        journal.entries.iter().filter(|e| env == Env::Test && e.never_left() && which(e)).map(|e| e.record.seq).collect();
    if records.is_empty() { Ok(()) } else { journal.append(Event::KeptHere { at: now, records }) }
}

/// The record already sealed for this request, if any.
pub(crate) fn repeated<'a>(journal: &'a Journal, request_id: &str, digest: &str) -> Result<Option<&'a Entry>, Fail> {
    match journal.entries.iter().find(|e| e.record.request_id == request_id) {
        Some(e) if e.record.request_sha256 == digest => Ok(Some(e)),
        Some(e) => {
            let what = if e.record.operation == Operation::Cancel { "anuló" } else { "registró" };
            let message = format!(
                "la petición {request_id} ya {what} la factura {} con otros datos: para otra factura, otro «requestId»",
                e.record.number
            );
            Err(conflict("request_changed", message))
        }
        None => Ok(None),
    }
}

/// What is to be written, once every check has passed.
struct New {
    request_id: String,
    digest: String,
    operation: Operation,
    qr_url: Option<String>,
    series: Option<String>,
    stamp: Stamp,
    sealed: Sealed,
    document: Option<serde_json::Value>,
    /// It follows a test record that stays on this computer, and stays too.
    here: bool,
}

fn store(journal: &mut Journal, new: New) -> Result<Entry, Fail> {
    let record = Record {
        seq: journal.entries.len(),
        request_id: new.request_id,
        request_sha256: new.digest,
        operation: new.operation,
        issuer: new.sealed.link.issuer.to_string(),
        number: new.sealed.link.number.to_string(),
        issue_date: new.sealed.link.date.iso(),
        series: new.series,
        sealed_at: new.stamp.unix(),
        hash: new.sealed.link.hash.to_string(),
        qr_url: new.qr_url,
        xml: new.sealed.xml,
        document: new.document,
    };
    // The record is recomputed from its own XML before it is written: what is sent is what was hashed.
    if recompute(&record.xml).map(|(own, _)| own) != Named::of(&record) {
        return Err(Fail::new(Class::Store, "self_check", "el registro no reproduce su huella; no se ha guardado"));
    }
    let seq = record.seq;
    journal.append(Event::Sealed { record })?;
    if new.here {
        journal.append(Event::KeptHere { at: new.stamp.unix(), records: vec![seq] })?;
    }
    journal.entries.last().cloned().ok_or_else(|| Fail::new(Class::Store, "io", "el registro no se ha guardado"))
}

/// The exact time of a new record (art. 7.e of Orden HAC/1177/2024), once the last ones are seen to be in order.
///
/// A safeguard of this program, not a rule that it quotes: records follow one another in the order in which they are made,
/// so a clock that lags more than a minute behind the last one stops the sealing until it is right. A smaller lag takes the
/// time of the last record.
pub(crate) fn stamp(journal: &Journal, now: i64) -> Result<Stamp, Fail> {
    if let Some(problem) = check_chain(journal.entries.get(journal.entries.len().saturating_sub(2)..).unwrap_or_default()).first()
    {
        return Err(Fail::new(Class::Store, "chain_broken", format!("registro {}: {}", problem.seq, problem.problem)));
    }
    let last = journal.entries.last().map_or(now, |e| e.record.sealed_at);
    let lag = last.saturating_sub(now);
    if lag > 60 {
        let message = format!(
            "el reloj de este equipo va {lag} s por detrás del último registro: corríjalo antes de registrar. Es una \
             salvaguarda de este programa, para que ningún registro lleve una hora anterior a la del que le precede"
        );
        return Err(Fail::new(Class::Setup, "clock", message));
    }
    Ok(Stamp::new(now.max(last)))
}

fn reference(journal: &Journal) -> Result<Text<60>, Fail> {
    Ok(Text::new("reference", &journal.entries.len().to_string())?)
}

/// No date of an invoice is more than twenty years before today (errors 1133 and 1134 of the AEAT).
fn old_enough(today: Date, dates: [Option<Date>; 2]) -> Result<(), Fail> {
    let oldest = format!("{:04}{}", today.year().saturating_sub(20), today.iso().get(4..).unwrap_or_default());
    match dates.into_iter().zip(["issueDate", "operationDate"]).find(|(d, _)| d.is_some_and(|d| d.iso() < oldest)) {
        Some((_, field)) => {
            Err(Fail::new(Class::InvalidInput, field, "de hace más de veinte años (errores 1133 y 1134 de la AEAT)"))
        }
        None => Ok(()),
    }
}

/// Nothing new for real after the last day of which the AEAT was told.
fn still_here(journal: &Journal, env: Env, now: i64) -> Result<(), Fail> {
    match env {
        Env::Test => Ok(()),
        Env::Production => leave::admits(journal, now),
    }
}

/// Seals the record of an invoice, or returns the one that this request already sealed.
pub(crate) fn alta(journal: &mut Journal, config: &Config, request: SealRequest, now: i64) -> Result<Entry, Fail> {
    let digest = sha256(&serde_json::to_vec(&request)?);
    match prepare(journal, config, request, digest, now)? {
        Prepared::Done(entry) => Ok(*entry),
        Prepared::New(fresh) => store(journal, *fresh),
    }
}

/// `alta` for an invoice that this program prints: the record and its document are one line of the journal, so neither
/// exists without the other. The digest is that of the request that made the invoice.
pub(crate) fn issued(
    journal: &mut Journal,
    config: &Config,
    request: SealRequest,
    digest: String,
    document: serde_json::Value,
    now: i64,
) -> Result<Entry, Fail> {
    match prepare(journal, config, request, digest, now)? {
        Prepared::Done(entry) => Ok(*entry),
        Prepared::New(mut fresh) => {
            fresh.document = Some(document);
            store(journal, *fresh)
        }
    }
}

/// Everything that `alta` checks, and nothing written.
pub(crate) fn check(journal: &Journal, config: &Config, request: SealRequest, now: i64) -> Result<(), Fail> {
    let digest = sha256(&serde_json::to_vec(&request)?);
    prepare(journal, config, request, digest, now).map(drop)
}

enum Prepared {
    Done(Box<Entry>),
    New(Box<New>),
}

fn prepare(journal: &Journal, config: &Config, request: SealRequest, digest: String, now: i64) -> Result<Prepared, Fail> {
    if let Some(done) = repeated(journal, &request.request_id, &digest)? {
        return Ok(Prepared::Done(Box::new(done.clone())));
    }
    config.admits(request.environment)?;
    still_here(journal, request.environment, now)?;
    let alta = request.invoice.check(&config.issuer)?;
    let stamp = stamp(journal, now)?;
    let operation = request.invoice.operation_date.as_deref().map(|d| Date::parse("operationDate", d)).transpose()?;
    old_enough(stamp.date(), [Some(alta.id().date), operation])?;
    if alta.id().date > stamp.date() {
        return Err(Fail::new(Class::InvalidInput, "issueDate", "la fecha de expedición es posterior a hoy"));
    }
    if request.corrects_record {
        paper::keeps(journal, &request.invoice, request.environment)?;
    }
    let history = history(journal, alta.id())?;
    // Decided once, with the first record of the invoice: every later one carries it.
    let number = alta.id().number.as_str();
    let series = if history.last.is_none() {
        let read = series::of_number(journal, request.series.as_deref(), number, alta.id().date.year(), &mut Vec::new())?;
        // A number that does not end in digits has no series to read off it: it is left unsaid.
        Some(read).filter(|series| series != number)
    } else {
        let own = series::of_invoice(journal, number);
        if request.series.as_ref().is_some_and(|stated| own.as_ref() != Some(stated)) {
            return Err(Fail::new(Class::InvalidInput, "series", "una corrección no cambia la serie de la factura"));
        }
        own
    };
    let correction = match (request.corrects_record, history.last) {
        (false, None) => Correction::None,
        (false, Some(_)) => return Err(conflict("number_used", format!("{} ya tiene registro", alta.id().number))),
        (true, _) => match history.settled()? {
            (Operation::Alta, Status::Rejected) if history.held => Correction::OfRejectedCorrection,
            _ if history.held => Correction::OfAccepted,
            _ => Correction::OfRejected,
        },
    };
    let previous = journal.entries.last().map(|e| e.record.link()).transpose()?;
    let software = config.software(request.environment)?;
    let sealed = seal(&alta, correction, &software, previous.as_ref(), &reference(journal)?, stamp);
    let qr_url = Some(qr_url(request.environment.into(), alta.id(), alta.total()));
    let request_id = request.request_id;
    let (operation, here) = (Operation::Alta, history.here());
    Ok(Prepared::New(Box::new(New { request_id, digest, operation, qr_url, series, stamp, sealed, document: None, here })))
}

/// Seals the cancellation of an invoice that should not have been issued.
pub(crate) fn cancel(journal: &mut Journal, config: &Config, request: CancelRequest, now: i64) -> Result<Entry, Fail> {
    let digest = sha256(&serde_json::to_vec(&request)?);
    if let Some(done) = repeated(journal, &request.request_id, &digest)? {
        return Ok(done.clone());
    }
    config.admits(request.environment)?;
    still_here(journal, request.environment, now)?;
    let id = invoice_id(&config.issuer, &request.number, &request.issue_date)?;
    let history = history(journal, &id)?;
    let last = history.settled()?;
    let prior = if history.held { Prior::Held } else { Prior::NotHeld };
    let rejected = if last == (Operation::Cancel, Status::Rejected) { Rejected::Yes } else { Rejected::No };
    let stamp = stamp(journal, now)?;
    let previous = journal.entries.last().map(|e| e.record.link()).transpose()?;
    let software = config.software(request.environment)?;
    let sealed = seal_cancellation(&id, (prior, rejected), &software, previous.as_ref(), &reference(journal)?, stamp);
    let request_id = request.request_id;
    let (operation, here) = (Operation::Cancel, history.here());
    let series = series::of_invoice(journal, &request.number);
    store(journal, New { request_id, digest, operation, qr_url: None, series, stamp, sealed, document: None, here })
}

/// Settles a record that the program cannot settle, with what a person has seen at the AEAT.
pub(crate) fn state(journal: &mut Journal, said: &StatedRecord, now: i64) -> Result<Entry, Fail> {
    let entry = journal.entries.iter().find(|e| e.record.request_id == said.request_id);
    let entry = entry.ok_or_else(|| conflict("unknown_request", "no hay ningún registro con ese requestId"))?;
    if entry.status != Status::NeedsReview {
        return Err(conflict("not_in_review", "el estado de ese registro ya se conoce"));
    }
    let status = if said.held { Status::Accepted } else { Status::Rejected };
    let (seq, code) = (entry.record.seq, entry.code.clone());
    let result =
        RecordResult { seq, status, code, message: Some("según la persona, que lo ha consultado en la AEAT".to_owned()) };
    journal.append(Event::Stated { at: now, result })?;
    journal.entries.get(seq).cloned().ok_or_else(|| Fail::new(Class::Store, "io", "el registro no se ha guardado"))
}

/// A record that does not fit in the chain.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Problem {
    pub(crate) seq: usize,
    pub(crate) problem: &'static str,
}

/// Recomputes the whole chain from the XML of the records.
pub(crate) fn verify(journal: &Journal) -> Vec<Problem> {
    check_chain(&journal.entries)
}

/// Some consecutive records. The link of the first one is checked only when it starts the chain.
///
/// Art. 7 of Orden HAC/1177/2024: the first record says that it is the first; every other one names the invoice of the record
/// before it (issuer, number and date) and gives its digest.
fn check_chain(entries: &[Entry]) -> Vec<Problem> {
    let mut previous: Option<Named> = None;
    let mut problems = Vec::new();
    for Entry { record, .. } in entries {
        let named = Named::of(record);
        let problem = match recompute(&record.xml) {
            None => Some("xml_altered"),
            Some((own, _)) if own.hash != record.hash => Some("hash_mismatch"),
            // The journal says of the invoice something else than its own XML.
            Some((own, _)) if Some(&own) != named.as_ref() => Some("xml_altered"),
            Some((_, link)) if link.is_none() != (record.seq == 0) => Some("link_mismatch"),
            Some((_, link)) if previous.is_some() && link != previous => Some("link_mismatch"),
            Some(_) => None,
        };
        problems.extend(problem.map(|problem| Problem { seq: record.seq, problem }));
        previous = named;
    }
    problems
}
