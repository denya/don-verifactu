//! Sends the queue to the AEAT: in order, at its pace, and always the same bytes.
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use ureq::tls::{ClientCert, TlsConfig};
use verifactu_core::{Date, Nif, Text};

use crate::answer;
use crate::config::Issuer;
use crate::fail::{Class, Fail};
use crate::input::Env;
use crate::journal::{Entry, Event, Journal, MAX_RECORDS, RecordResult, Status, UNREADABLE, sha256};

/// Seconds after which a record leaves late, and the message says so (art. 16.4 of Orden HAC/1177/2024).
const LATE: i64 = 180;
const NS: &str = "https://www2.agenciatributaria.gob.es/static_files/common/internet/dep/aplicaciones/es/aeat/tike/cont/ws";

/// The only two addresses that this program ever sends records to.
const fn endpoint(env: Env) -> &'static str {
    match env {
        Env::Test => "https://prewww1.aeat.es/wlpl/TIKE-CONT/ws/SistemaFacturacion/VerifactuSOAP",
        Env::Production => "https://www1.agenciatributaria.gob.es/wlpl/TIKE-CONT/ws/SistemaFacturacion/VerifactuSOAP",
    }
}

/// Carries a message and brings the answer back.
pub(crate) trait Transport {
    fn post(&self, body: &str) -> Result<String, Fail>;
}

/// TLS with the taxpayer's certificate, straight to the AEAT.
pub(crate) struct Aeat {
    agent: ureq::Agent,
    url: &'static str,
}

impl Aeat {
    pub(crate) fn new(env: Env, certificate: Option<ClientCert>) -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            // Without this, an environment variable could put somebody in between.
            .proxy(None)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .tls_config(TlsConfig::builder().client_cert(certificate).build())
            .build();
        Self { agent: config.into(), url: endpoint(env) }
    }
}

impl Aeat {
    /// Seconds by which this computer's clock is ahead of the AEAT's; an error when there is no answer.
    pub(crate) fn clock_ahead(&self, now: i64) -> Result<Option<i64>, Fail> {
        let answer = self.agent.get(self.url).call().map_err(|e| Fail::new(Class::Network, "no_answer", e.to_string()))?;
        let date = answer.headers().get("date").and_then(|v| v.to_str().ok()).and_then(http_date);
        Ok(date.map(|theirs| now.saturating_sub(theirs)))
    }
}

/// Reads `Tue, 29 Dec 2026 10:00:00 GMT`.
pub(crate) fn http_date(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let [_, day, month, year, time, "GMT"] = text.split(' ').collect::<Vec<_>>()[..] else { return None };
    let month = MONTHS.iter().position(|m| *m == month)?.checked_add(1)?;
    let days = Date::parse("date", &format!("{year}-{month:02}-{day}")).ok()?.days();
    let seconds = time.split(':').try_fold(0_i64, |sum, part| sum.checked_mul(60)?.checked_add(part.parse().ok()?))?;
    days.checked_mul(86_400)?.checked_add(seconds)
}

impl Transport for Aeat {
    fn post(&self, body: &str) -> Result<String, Fail> {
        let network = |e: ureq::Error| Fail::new(Class::Network, "no_answer", e.to_string());
        let request = self.agent.post(self.url).header("Content-Type", "text/xml; charset=utf-8").header("SOAPAction", "\"\"");
        let mut response = request.send(body).map_err(network)?;
        let status = response.status().as_u16();
        // The AEAT redirects to an error page when it does not take the certificate.
        if (300..400).contains(&status) || status == 401 || status == 403 {
            return Err(Fail::new(
                Class::Certificate,
                "refused_certificate",
                format!("la AEAT no admite el certificado (HTTP {status})"),
            ));
        }
        response.body_mut().read_to_string().map_err(network)
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn obliged(issuer: &Issuer) -> Result<String, Fail> {
    let name = escape(Text::<120>::new("issuerName", &issuer.name)?.as_str());
    let nif = Nif::new(&issuer.nif)?;
    Ok(format!("<sf:ObligadoEmision><sf:NombreRazon>{name}</sf:NombreRazon><sf:NIF>{nif}</sf:NIF></sf:ObligadoEmision>"))
}

/// Asks for the invoice of `number` in one month.
pub(crate) fn question(issuer: &Issuer, number: &str, year: &str, month: &str) -> Result<String, Fail> {
    let (obliged, number) = (obliged(issuer)?, escape(number));
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:con=\"{NS}/ConsultaLR.xsd\" xmlns:sf=\"{NS}/SuministroInformacion.xsd\"><s:Header/><s:Body><con:ConsultaFactuSistemaFacturacion><con:Cabecera><sf:IDVersion>1.0</sf:IDVersion>{obliged}</con:Cabecera><con:FiltroConsulta><con:PeriodoImputacion><sf:Ejercicio>{year}</sf:Ejercicio><sf:Periodo>{month}</sf:Periodo></con:PeriodoImputacion><con:NumSerieFactura>{number}</con:NumSerieFactura></con:FiltroConsulta></con:ConsultaFactuSistemaFacturacion></s:Body></s:Envelope>"
    ))
}

pub(crate) fn message(issuer: &Issuer, incident: bool, records: &[Entry]) -> Result<String, Fail> {
    let obliged = obliged(issuer)?;
    let incident = if incident { "<sf:RemisionVoluntaria><sf:Incidencia>S</sf:Incidencia></sf:RemisionVoluntaria>" } else { "" };
    let records: String =
        records.iter().flat_map(|e| ["<lr:RegistroFactura>", e.record.xml.as_str(), "</lr:RegistroFactura>"]).collect();
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:lr=\"{NS}/SuministroLR.xsd\" xmlns:sf=\"{NS}/SuministroInformacion.xsd\"><s:Header/><s:Body><lr:RegFactuSistemaFacturacion><lr:Cabecera>{obliged}{incident}</lr:Cabecera>{records}</lr:RegFactuSistemaFacturacion></s:Body></s:Envelope>"
    ))
}

/// What is left to do after a turn.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Nothing is queued.
    Idle,
    /// The AEAT asks to wait this many seconds.
    Wait(i64),
    /// A message was answered.
    Answered,
}

/// Keeps an answer as it came, whatever it says: the AEAT does not give the CSV twice.
fn keep(dir: &Path, xml: &str) -> Result<String, Fail> {
    let digest = sha256(xml.as_bytes());
    let answers = dir.join("answers");
    fs::create_dir_all(&answers)?;
    let mut file = File::create(answers.join(format!("{digest}.xml")))?;
    file.write_all(xml.as_bytes())?;
    file.sync_all()?;
    Ok(digest)
}

/// Asks the AEAT what it holds for each record whose number it already knew, and compares the hash.
pub(crate) fn settle(dir: &Path, issuer: &Issuer, transport: &impl Transport, now: i64) -> Result<(), Fail> {
    let open: Vec<Entry> = Journal::open(dir)?.entries.iter().filter(|e| e.status == Status::NeedsReview).cloned().collect();
    for entry in open {
        for (year, month) in months(&entry) {
            let xml = transport.post(&question(issuer, &entry.record.number, &year, &month)?)?;
            let answer_sha256 = keep(dir, &xml)?;
            if let Some(result) = answer::held(&xml, &entry)? {
                Journal::open(dir)?.append(Event::Looked { at: now, answer_sha256, result })?;
                break;
            }
        }
    }
    Ok(())
}

/// The months under which the AEAT may file an invoice: that of its issue and that of the operation.
fn months(entry: &Entry) -> Vec<(String, String)> {
    let operation = entry.record.xml.split("<sf:FechaOperacion>").nth(1).and_then(|rest| rest.split('<').next());
    let month = |parts: Vec<&str>| match parts[..] {
        [year, month, _] if year.len() == 4 => Some((year.to_owned(), month.to_owned())),
        [_, month, year] => Some((year.to_owned(), month.to_owned())),
        _ => None,
    };
    let mut months: Vec<_> = [Some(entry.record.issue_date.as_str()), operation]
        .into_iter()
        .flatten()
        .filter_map(|d| month(d.split('-').collect()))
        .collect();
    months.dedup();
    months
}

/// Sends at most one message. The caller holds the only sender's lock; the journal stays free while the network is in use,
/// so that an invoice can be issued at any moment.
pub(crate) fn turn(dir: &Path, issuer: &Issuer, transport: &impl Transport, now: i64) -> Result<Turn, Fail> {
    let mut journal = Journal::open(dir)?;
    let sent: Vec<Entry> = journal.entries.iter().filter(|e| e.pending()).take(journal.batch).cloned().collect();
    if sent.is_empty() {
        return Ok(Turn::Idle);
    }
    // A last message in the future means that the clock was set back: how long ago it was cannot be known.
    let last = journal.last_sent.filter(|t| t.saturating_sub(now) <= 60);
    let left = last.map_or(0, |t| t.saturating_add(journal.wait_seconds).saturating_sub(now).max(0));
    if left > 0 && sent.len() < MAX_RECORDS {
        return Ok(Turn::Wait(left));
    }
    let incident = sent.iter().any(|e| e.status == Status::Unknown || now.saturating_sub(e.record.sealed_at) > LATE);
    let body = message(issuer, incident, &sent)?;
    let records: Vec<usize> = sent.iter().map(|e| e.record.seq).collect();
    journal.append(Event::Sending { at: now, records: records.clone(), incident })?;
    drop(journal);

    let answer = transport.post(&body).and_then(|xml| Ok((keep(dir, &xml)?, xml)));

    let mut journal = Journal::open(dir)?;
    let read = answer.and_then(|(digest, xml)| {
        let sent: Vec<&Entry> = records.iter().filter_map(|seq| journal.entries.get(*seq)).collect();
        Ok((digest, answer::read(&xml, &sent)?))
    });
    match read {
        Ok((answer_sha256, a)) => {
            journal.append(Event::Answered {
                at: now,
                wait_seconds: a.wait_seconds,
                csv: a.csv,
                answer_sha256,
                results: a.results,
            })?;
            Ok(Turn::Answered)
        }
        // One record that the AEAT cannot read must not hold back the others: the message is halved until it stands alone.
        Err(fail) if fail.code == UNREADABLE => {
            let [seq] = records[..] else {
                journal.append(Event::Failed { at: now, code: fail.code.to_owned(), detail: fail.message })?;
                return Ok(Turn::Answered);
            };
            let code = answer::fault_code(&fail.message).map(str::to_owned);
            let result = RecordResult { seq, status: Status::Rejected, code, message: Some(fail.message) };
            let wait_seconds = journal.wait_seconds;
            let answer_sha256 = String::new();
            journal.append(Event::Answered { at: now, wait_seconds, csv: None, answer_sha256, results: vec![result] })?;
            Ok(Turn::Answered)
        }
        Err(fail) => {
            journal.append(Event::Failed { at: now, code: fail.code.to_owned(), detail: fail.message.clone() })?;
            Err(fail)
        }
    }
}
