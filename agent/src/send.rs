//! Sends the queue to the AEAT: in order, at its pace, and always the same bytes.
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use ureq::tls::{ClientCert, TlsConfig};
use verifactu_core::{Date, Nif, Text};

use crate::answer::{self, Held};
use crate::cert;
use crate::config::Issuer;
use crate::fail::{Class, Fail};
use crate::input::Env;
use crate::journal::{Entry, Event, Journal, REFUSED_CERTIFICATE, REFUSED_MESSAGE, RecordResult, Status, UNREADABLE, sha256};
use crate::leave;

/// Seconds after which a record leaves late, and the message says so (art. 16.4 of Orden HAC/1177/2024).
const LATE: i64 = 180;
/// Records set aside in a row before the fault is taken for one of the whole message.
const MAX_SET_ASIDE: usize = 2;
const NS: &str = "https://www2.agenciatributaria.gob.es/static_files/common/internet/dep/aplicaciones/es/aeat/tike/cont/ws";

/// The only two addresses that this program ever sends records to.
const fn endpoint(env: Env) -> &'static str {
    match env {
        Env::Test => "https://prewww1.aeat.es/wlpl/TIKE-CONT/ws/SistemaFacturacion/VerifactuSOAP",
        Env::Production => "https://www1.agenciatributaria.gob.es/wlpl/TIKE-CONT/ws/SistemaFacturacion/VerifactuSOAP",
    }
}

/// No proxy, except for the test service on a cloud machine that was handed its certificate in a variable: such machines let
/// nothing out but through their own. It only carries the connection: TLS still ends at the AEAT, checked against the Mozilla
/// roots, so one that opens the traffic gets a failed connection and reads nothing.
fn tunnel(env: Env) -> Option<ureq::Proxy> {
    let asked = env == Env::Test && cert::from_env_asked().unwrap_or(false);
    asked.then(ureq::Proxy::try_from_env).flatten()
}

/// Carries a message and brings the answer back.
pub(crate) trait Transport {
    fn post(&self, body: &str) -> Result<String, Fail>;
}

/// TLS with the taxpayer's certificate, straight to the AEAT.
pub(crate) struct Aeat {
    agent: ureq::Agent,
    url: &'static str,
    /// What one exchange may take.
    limit: Duration,
}

impl Aeat {
    pub(crate) fn new(env: Env, certificate: Option<ClientCert>) -> Self {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            // Without this, an environment variable could put somebody in between.
            .proxy(tunnel(env))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .tls_config(TlsConfig::builder().client_cert(certificate).build())
            .build();
        Self { agent: config.into(), url: endpoint(env), limit: Duration::from_secs(60) }
    }

    /// The same, for a question that somebody waits for.
    pub(crate) fn within(self, limit: Duration) -> Self {
        Self { limit, ..self }
    }
}

impl Aeat {
    /// Seconds by which this computer's clock is ahead of the AEAT's; an error when there is no answer.
    pub(crate) fn clock_ahead(&self, now: i64) -> Result<Option<i64>, Fail> {
        let request = self.agent.get(self.url).config().timeout_global(Some(self.limit)).build();
        let answer = request.call().map_err(|e| Fail::new(Class::Network, "no_answer", e.to_string()))?;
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
        let request = request.config().timeout_global(Some(self.limit)).build();
        let mut response = request.send(body).map_err(network)?;
        let status = response.status().as_u16();
        // The AEAT redirects to an error page when it does not take the certificate.
        if (300..400).contains(&status) || status == 401 || status == 403 {
            return Err(Fail::new(
                Class::Certificate,
                REFUSED_CERTIFICATE,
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

/// Months under which the AEAT may have filed an invoice issued between `first` and `today`, the latest first. It files by the
/// day of the operation, which may be of the month before.
pub(crate) fn months_since(first: Date, today: Date) -> Vec<(String, String)> {
    const MOST: usize = 13;
    let split = |date: Date| -> Option<(i64, i64)> {
        let iso = date.iso();
        let (year, rest) = iso.split_once('-')?;
        Some((year.parse().ok()?, rest.split_once('-')?.0.parse().ok()?))
    };
    let (Some(first), Some((mut year, mut month))) = (split(first), split(today)) else { return Vec::new() };
    let mut months = Vec::new();
    while months.len() < MOST {
        months.push((format!("{year:04}"), format!("{month:02}")));
        // The month before the first one is the last to be asked about.
        if (year, month) < first {
            break;
        }
        (year, month) = if month > 1 { (year, month.saturating_sub(1)) } else { (year.saturating_sub(1), 12) };
    }
    months
}

/// The date of the invoice with this number that the AEAT holds in those months, if there is one.
pub(crate) fn date_held(
    issuer: &Issuer,
    transport: &impl Transport,
    number: &str,
    months: &[(String, String)],
) -> Result<Option<String>, Fail> {
    for (year, month) in months {
        let xml = transport.post(&question(issuer, number, year, month)?)?;
        if let Some(date) = answer::date_held(&xml, &issuer.nif, number)? {
            return Ok(Some(date));
        }
    }
    Ok(None)
}

/// `end` is the last day as VERI\*FACTU, when the person has given notice of it (art. 17.3 of the Order).
pub(crate) fn message(issuer: &Issuer, end: Option<&str>, incident: bool, records: &[Entry]) -> Result<String, Fail> {
    let obliged = obliged(issuer)?;
    let end = end.map(|date| format!("<sf:FechaFinVeriFactu>{date}</sf:FechaFinVeriFactu>"));
    let incident = incident.then_some("<sf:Incidencia>S</sf:Incidencia>");
    let voluntary: String = end.as_deref().into_iter().chain(incident).collect();
    let voluntary =
        if voluntary.is_empty() { voluntary } else { format!("<sf:RemisionVoluntaria>{voluntary}</sf:RemisionVoluntaria>") };
    let records: String =
        records.iter().flat_map(|e| ["<lr:RegistroFactura>", e.record.xml.as_str(), "</lr:RegistroFactura>"]).collect();
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" xmlns:lr=\"{NS}/SuministroLR.xsd\" xmlns:sf=\"{NS}/SuministroInformacion.xsd\"><s:Header/><s:Body><lr:RegFactuSistemaFacturacion><lr:Cabecera>{obliged}{voluntary}</lr:Cabecera>{records}</lr:RegFactuSistemaFacturacion></s:Body></s:Envelope>"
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

/// Asks the AEAT what it holds for each record that needs it, and compares the hash. One that fails does not stop the others.
pub(crate) fn settle(dir: &Path, issuer: &Issuer, transport: &impl Transport, now: i64) -> Result<(), Fail> {
    let entries = Journal::open(dir)?.entries;
    let mut failed = Ok(());
    for entry in entries.iter().filter(|e| e.status == Status::NeedsReview) {
        match look(dir, issuer, transport, &entries, entry) {
            Ok(Some((answer_sha256, result))) => {
                let mut journal = Journal::open(dir)?;
                // A person may have settled it meanwhile, and a later record may already rest on that.
                if journal.entries.get(result.seq).is_some_and(|e| e.status == Status::NeedsReview) {
                    journal.append(Event::Looked { at: now, answer_sha256, result })?;
                }
            }
            Ok(None) => {}
            Err(e) => failed = Err(e),
        }
    }
    failed
}

/// The answer that settles one record, if there is one.
fn look(
    dir: &Path,
    issuer: &Issuer,
    transport: &impl Transport,
    entries: &[Entry],
    entry: &Entry,
) -> Result<Option<(String, RecordResult)>, Fail> {
    let (mut nothing, mut last) = (true, String::new());
    for (year, month) in months(entries, entry) {
        let xml = transport.post(&question(issuer, &entry.record.number, &year, &month)?)?;
        last = keep(dir, &xml)?;
        match answer::held(&xml, entry)? {
            Held::Known(result) => return Ok(Some((last, result))),
            Held::Unclear => nothing = false,
            Held::Nothing => {}
        }
    }
    // Refused for another reason, and an earlier message did not arrive either. A «duplicate» that is nowhere stays for a person.
    let refused = nothing && !answer::already_held(entry.code.as_deref());
    let (code, message) = (entry.code.clone(), entry.message.clone());
    Ok(refused.then_some((last, RecordResult { seq: entry.record.seq, status: Status::Rejected, code, message })))
}

/// The months under which the AEAT may file an invoice: that of its issue and those of the operation, which only the records of
/// the invoice itself give, not that of its cancellation.
fn months(entries: &[Entry], entry: &Entry) -> Vec<(String, String)> {
    let same = entries.iter().filter(|e| e.record.number == entry.record.number);
    let operations = same.filter_map(|e| e.record.xml.split("<sf:FechaOperacion>").nth(1)?.split('<').next());
    let of_operation = operations.filter_map(|d| match d.split('-').collect::<Vec<_>>()[..] {
        [_, month, year] => Some((year.to_owned(), month.to_owned())),
        _ => None,
    });
    let of_issue = entry.record.issue_date.split_once('-').and_then(|(year, rest)| Some((year, rest.split_once('-')?.0)));
    let mut months: Vec<_> = of_issue.map(|(y, m)| (y.to_owned(), m.to_owned())).into_iter().chain(of_operation).collect();
    months.sort();
    months.dedup();
    months
}

/// Sends at most one message. The caller holds the only sender's lock; the journal stays free while the network is in use,
/// so that an invoice can be issued at any moment.
pub(crate) fn turn(dir: &Path, issuer: &Issuer, transport: &impl Transport, now: i64) -> Result<Turn, Fail> {
    let mut journal = Journal::open(dir)?;
    let queue: Vec<&Entry> = journal.entries.iter().filter(|e| e.pending()).collect();
    // While lone records are refused one after another, each turn tries the next one: a record that is read shows that the
    // fault was in the others, and then they are set aside too.
    let after = journal.refused.filter(|_| journal.set_aside >= MAX_SET_ASIDE);
    let skip = queue.iter().position(|e| Some(e.record.seq) > after).unwrap_or(0);
    let sent: Vec<Entry> = queue.into_iter().skip(skip).take(journal.batch).cloned().collect();
    if sent.is_empty() {
        return Ok(Turn::Idle);
    }
    // A last message in the future means that the clock was set back: how long ago it was cannot be known.
    let last = journal.last_sent.filter(|t| t.saturating_sub(now) <= 60);
    let left = last.map_or(0, |t| t.saturating_add(journal.wait_seconds).saturating_sub(now).max(0));
    if left > 0 {
        return Ok(Turn::Wait(left));
    }
    let incident = sent.iter().any(|e| e.status == Status::Unknown || now.saturating_sub(e.record.sealed_at) > LATE);
    let leaving = leave::carried(&journal, now);
    let body = message(issuer, leaving.map(leave::end_date).as_deref(), incident, &sent)?;
    let records: Vec<usize> = sent.iter().map(|e| e.record.seq).collect();
    journal.append(Event::Sending { at: now, records: records.clone(), incident, leaving })?;
    drop(journal);

    let answer = transport.post(&body).and_then(|xml| Ok((keep(dir, &xml)?, xml)));

    let mut journal = Journal::open(dir)?;
    let (answer_sha256, read) = match answer {
        Ok((digest, xml)) => {
            let sent: Vec<&Entry> = records.iter().filter_map(|seq| journal.entries.get(*seq)).collect();
            (digest, answer::read(&xml, &sent))
        }
        Err(fail) => (String::new(), Err(fail)),
    };
    let mut fail = match read {
        Ok(a) => {
            // Records that the answer leaves out go again, but never at once.
            let wait_seconds = if a.results.len() < records.len() { a.wait_seconds.max(60) } else { a.wait_seconds };
            journal.append(Event::Answered { at: now, wait_seconds, csv: a.csv, answer_sha256, results: a.results })?;
            return Ok(Turn::Answered);
        }
        Err(fail) => fail,
    };
    // One record that the AEAT cannot read must not hold back the others: the message is halved until it stands alone.
    if fail.code == UNREADABLE {
        match records[..] {
            [seq] if journal.set_aside < MAX_SET_ASIDE => {
                let arrived = journal.entries.get(seq).is_some_and(|e| e.prior == Status::Unknown);
                let status = if arrived { Status::NeedsReview } else { Status::Rejected };
                let code = answer::fault_code(&fail.message).map(str::to_owned);
                let result = RecordResult { seq, status, code, message: Some(fail.message) };
                journal.append(Event::SetAside { at: now, answer_sha256, result })?;
                return Ok(Turn::Answered);
            }
            // One after another: it may not be the records. The queue stays as it is and a person is told.
            [_] => fail.code = REFUSED_MESSAGE,
            _ => {}
        }
    }
    let halved = fail.code == UNREADABLE;
    journal.append(Event::Failed { at: now, code: fail.code.to_owned(), detail: fail.message.clone() })?;
    if halved { Ok(Turn::Answered) } else { Err(fail) }
}
