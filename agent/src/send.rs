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
use crate::journal::{Entry, Event, Journal, sha256};

/// Records that one message may carry.
const MAX_RECORDS: usize = 1000;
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

pub(crate) fn message(issuer: &Issuer, incident: bool, records: &[Entry]) -> Result<String, Fail> {
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let name = escape(Text::<120>::new("issuerName", &issuer.name)?.as_str());
    let nif = Nif::new(&issuer.nif)?;
    let incident = if incident { "<sf:RemisionVoluntaria><sf:Incidencia>S</sf:Incidencia></sf:RemisionVoluntaria>" } else { "" };
    let records: String =
        records.iter().flat_map(|e| ["<lr:RegistroFactura>", e.record.xml.as_str(), "</lr:RegistroFactura>"]).collect();
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:lr=\"{NS}/SuministroLR.xsd\" xmlns:sf=\"{NS}/SuministroInformacion.xsd\"><s:Header/><s:Body><lr:RegFactuSistemaFacturacion><lr:Cabecera><sf:ObligadoEmision><sf:NombreRazon>{name}</sf:NombreRazon><sf:NIF>{nif}</sf:NIF></sf:ObligadoEmision>{incident}</lr:Cabecera>{records}</lr:RegFactuSistemaFacturacion></s:Body></s:Envelope>"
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

/// Sends at most one message. The caller holds the only sender's lock; the journal stays free while the network is in use,
/// so that an invoice can be issued at any moment.
pub(crate) fn turn(dir: &Path, issuer: &Issuer, transport: &impl Transport, now: i64) -> Result<Turn, Fail> {
    let mut journal = Journal::open(dir)?;
    let sent: Vec<Entry> = journal.entries.iter().filter(|e| e.pending()).take(MAX_RECORDS).cloned().collect();
    if sent.is_empty() {
        return Ok(Turn::Idle);
    }
    let due = journal.last_sent.map_or(now, |t| t.saturating_add(journal.wait_seconds));
    // A clock set back must not stop the queue for longer than one wait.
    let left = due.saturating_sub(now).min(journal.wait_seconds);
    if left > 0 && sent.len() < MAX_RECORDS {
        return Ok(Turn::Wait(left));
    }
    let incident = journal.incident;
    let body = message(issuer, incident, &sent)?;
    let records: Vec<usize> = sent.iter().map(|e| e.record.seq).collect();
    journal.append(Event::Sending { at: now, records: records.clone(), incident })?;
    drop(journal);

    let answer = transport.post(&body).and_then(|xml| {
        // The answer is kept as it came, whatever it says: the AEAT does not give the CSV twice.
        let digest = sha256(xml.as_bytes());
        let answers = dir.join("answers");
        fs::create_dir_all(&answers)?;
        let mut file = File::create(answers.join(format!("{digest}.xml")))?;
        file.write_all(xml.as_bytes())?;
        file.sync_all()?;
        Ok((digest, xml))
    });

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
        Err(fail) => {
            journal.append(Event::Failed { at: now, code: fail.code.to_owned(), detail: fail.message.clone() })?;
            Err(fail)
        }
    }
}
