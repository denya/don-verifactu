//! The agent against a pretend AEAT, power cuts, altered files and a real PKCS#12 file.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test stops at the first surprise"
)]
use std::cell::RefCell;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::answer::read;
use crate::config::{Config, Issuer};
use crate::declaration;
use crate::fail::{Class, Fail};
use crate::input::Env;
use crate::journal::{Entry, Journal, Status};
use crate::send::{Transport, Turn, http_date, message, question, settle, turn};
use crate::{cert, seal};

mod declare;
mod issue;
mod model;
mod upgrade;

const NOW: i64 = 1_798_542_000; // 2026-12-29 11:00 UTC

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("verifactu-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap_or_default();
    }
}

fn config() -> Config {
    Config {
        issuer: Issuer { nif: "89890001K".into(), name: "EMISOR & PRUEBA".into() },
        installation: "1".into(),
        certificate: None,
        live: None,
        declared: None,
        home: PathBuf::new(),
    }
}

fn invoice(number: &str) -> Value {
    json!({
        "requestId": number, "environment": "test",
        "invoice": {
            "issuerNif": "89890001K", "number": number, "issueDate": "2026-12-29", "type": "F1",
            "description": "Servicios", "recipient": { "name": "CLIENTE", "nif": "89890002E" },
            "lines": [{ "treatment": "S1", "baseCents": 10_000, "rateBps": 2100, "taxCents": 2100 }],
            "totalCents": 12_100
        }
    })
}

fn seal_at(dir: &Path, request: Value, now: i64) -> Result<Entry, Fail> {
    seal::alta(&mut Journal::open(dir)?, &config(), serde_json::from_value(request)?, now)
}

fn issue(dir: &Path, number: &str) -> Entry {
    seal_at(dir, invoice(number), NOW).unwrap()
}

fn correct(dir: &Path, number: &str, id: &str) -> Result<Entry, Fail> {
    let mut request = invoice(number);
    request["requestId"] = id.into();
    request["correctsRecord"] = true.into();
    seal_at(dir, request, NOW)
}

fn cancel(dir: &Path, number: &str, id: &str) -> Result<Entry, Fail> {
    let request = json!({ "requestId": id, "environment": "test", "number": number, "issueDate": "2026-12-29" });
    seal::cancel(&mut Journal::open(dir)?, &config(), serde_json::from_value(request)?, NOW)
}

/// Answers with the given verdict for every record of the message, or fails.
struct Pretend {
    verdict: Result<&'static str, (Class, &'static str)>,
    /// A message with this text in it is refused whole.
    unreadable: &'static str,
    /// What it answers when asked about an invoice: the date of issue, the hash (it may be missing) and the state.
    holds: Vec<(&'static str, Option<String>, &'static str)>,
    /// The month under which it files them.
    month: &'static str,
    seen: RefCell<Vec<String>>,
}

impl Pretend {
    fn says(verdict: &'static str) -> Self {
        Self { verdict: Ok(verdict), unreadable: "\0", holds: Vec::new(), month: "", seen: RefCell::default() }
    }

    fn fails(class: Class, code: &'static str) -> Self {
        Self { verdict: Err((class, code)), ..Self::says("") }
    }
}

impl Transport for Pretend {
    fn post(&self, body: &str) -> Result<String, Fail> {
        self.seen.borrow_mut().push(body.to_owned());
        let verdict = self.verdict.map_err(|(class, code)| Fail::new(class, code, "x"))?;
        let doc = roxmltree::Document::parse(body).unwrap();
        let find = |n: roxmltree::Node<'_, '_>, names: &[&str]| {
            n.descendants().find(|d| names.contains(&d.tag_name().name())).unwrap().text().unwrap().to_owned()
        };
        if body.contains(self.unreadable) {
            return Ok("<e:Envelope xmlns:e=\"e\"><e:Body><e:Fault><faultcode>e:Client</faultcode><faultstring>Codigo[4102].El XML no cumple el esquema.</faultstring></e:Fault></e:Body></e:Envelope>".to_owned());
        }
        if body.contains("ConsultaFactuSistemaFacturacion") {
            let number = find(doc.root(), &["NumSerieFactura"]);
            let issuer = find(doc.root(), &["NIF"]);
            let mut found = String::new();
            for (date, hash, state) in self.holds.iter().filter(|_| find(doc.root(), &["Periodo"]).contains(self.month)) {
                let hash = hash.as_ref().map(|h| format!("<R:Huella>{h}</R:Huella>")).unwrap_or_default();
                write!(
                    found,
                    "<R:RegistroRespuestaConsultaFactuSistemaFacturacion><R:IDFactura><f:IDEmisorFactura>{issuer}</f:IDEmisorFactura><f:NumSerieFactura>{number}</f:NumSerieFactura><f:FechaExpedicionFactura>{date}</f:FechaExpedicionFactura></R:IDFactura><R:DatosRegistroFacturacion>{hash}</R:DatosRegistroFacturacion><R:EstadoRegistro><R:EstadoRegistro>{state}</R:EstadoRegistro></R:EstadoRegistro></R:RegistroRespuestaConsultaFactuSistemaFacturacion>"
                )
                .unwrap();
            }
            return Ok(format!(
                "<R:RespuestaConsultaFactuSistemaFacturacion xmlns:R=\"r\" xmlns:f=\"f\">{found}</R:RespuestaConsultaFactuSistemaFacturacion>"
            ));
        }
        let mut lines = String::new();
        for record in doc.descendants().filter(|n| n.tag_name().name() == "RegistroFactura") {
            let issuer = find(record, &["IDEmisorFactura", "IDEmisorFacturaAnulada"]);
            let number = find(record, &["NumSerieFactura", "NumSerieFacturaAnulada"]);
            let date = find(record, &["FechaExpedicionFactura", "FechaExpedicionFacturaAnulada"]);
            let op = if record.descendants().any(|n| n.tag_name().name() == "RegistroAnulacion") { "Anulacion" } else { "Alta" };
            let reference = find(record, &["RefExterna"]);
            write!(
                lines,
                "<R:RespuestaLinea><R:IDFactura><f:IDEmisorFactura>{issuer}</f:IDEmisorFactura><f:NumSerieFactura>{number}</f:NumSerieFactura><f:FechaExpedicionFactura>{date}</f:FechaExpedicionFactura></R:IDFactura><R:Operacion><f:TipoOperacion>{op}</f:TipoOperacion></R:Operacion><R:RefExterna>{reference}</R:RefExterna>{verdict}</R:RespuestaLinea>"
            )
            .unwrap();
        }
        Ok(format!(
            "<e:Envelope xmlns:e=\"e\"><e:Body><R:RespuestaRegFactuSistemaFacturacion xmlns:R=\"r\" xmlns:f=\"f\"><R:CSV>A-TEST</R:CSV><R:TiempoEsperaEnvio>90</R:TiempoEsperaEnvio>{lines}</R:RespuestaRegFactuSistemaFacturacion></e:Body></e:Envelope>"
        ))
    }
}

const OK: &str = "<R:EstadoRegistro>Correcto</R:EstadoRegistro>";
const REJECTED: &str = "<R:EstadoRegistro>Incorrecto</R:EstadoRegistro><R:CodigoErrorRegistro>1110</R:CodigoErrorRegistro>";
const WITH_ERRORS: &str =
    "<R:EstadoRegistro>AceptadoConErrores</R:EstadoRegistro><R:CodigoErrorRegistro>2001</R:CodigoErrorRegistro>";
const DUPLICATE: &str = "<R:EstadoRegistro>Incorrecto</R:EstadoRegistro><R:CodigoErrorRegistro>3000</R:CodigoErrorRegistro>";
const CANCELLED: &str = "<R:EstadoRegistro>Incorrecto</R:EstadoRegistro><R:CodigoErrorRegistro>3001</R:CodigoErrorRegistro>";

fn send(dir: &Path, transport: &Pretend, now: i64) -> Result<Turn, Fail> {
    turn(dir, &config().issuer, transport, now)
}

const TODAY: &str = "29-12-2026";

/// Asks an AEAT that holds this.
fn ask(dir: &Path, holds: Vec<(&'static str, Option<String>, &'static str)>) {
    settle(dir, &config().issuer, &Pretend { holds, ..Pretend::says(OK) }, NOW).unwrap();
}

fn status(dir: &Path, seq: usize) -> Status {
    Journal::open(dir).unwrap().entries[seq].status
}

/// The same numbers in each run (xorshift).
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound).unwrap()).unwrap()
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

#[test]
fn a_request_seals_one_record_however_often_it_is_repeated() {
    let t = Temp::new("repeat");
    let first = issue(&t.0, "F-1");
    let again = seal_at(&t.0, invoice("F-1"), NOW + 500).unwrap();
    assert_eq!(first.record.xml, again.record.xml);
    assert_eq!(Journal::open(&t.0).unwrap().entries.len(), 1);

    let mut changed = invoice("F-1");
    changed["invoice"]["description"] = "Otra cosa".into();
    assert_eq!(seal_at(&t.0, changed, NOW).unwrap_err().code, "request_changed");
    let mut other = invoice("F-1");
    other["requestId"] = "otra".into();
    assert_eq!(seal_at(&t.0, other, NOW).unwrap_err().code, "number_used");
}

#[test]
fn wrong_requests_leave_no_trace() {
    let t = Temp::new("wrong");
    let with = |path: &str, value: Value| {
        let mut r = invoice("F-1");
        *r.pointer_mut(path).unwrap() = value;
        seal_at(&t.0, r, NOW).unwrap_err()
    };
    assert_eq!(with("/invoice/totalCents", 12_101.into()).code, "totalCents");
    assert_eq!(with("/invoice/issuerNif", "89890002E".into()).code, "issuerNif");
    assert_eq!(with("/invoice/issueDate", "2026-12-30".into()).code, "issueDate");
    assert_eq!(with("/invoice/lines/0/rateBps", 1900.into()).code, "rateBps");
    let mut unknown = invoice("F-1");
    unknown["invoice"]["descripcion"] = "x".into();
    assert_eq!(seal_at(&t.0, unknown, NOW).unwrap_err().code, "json");
    let good = serde_json::from_value(invoice("F-1")).unwrap();
    seal::check(&Journal::open(&t.0).unwrap(), &config(), good, NOW).unwrap();
    assert!(Journal::open(&t.0).unwrap().entries.is_empty());
}

#[test]
fn records_chain_across_series_and_a_clock_set_back() {
    let t = Temp::new("chain");
    issue(&t.0, "F-1");
    issue(&t.0, "R-1");
    // A minute keeps the order; a clock that lags more seals nothing, rather than a time before the last one.
    assert_eq!(seal_at(&t.0, invoice("F-2"), NOW - 60).unwrap().record.sealed_at, NOW);
    assert_eq!(seal_at(&t.0, invoice("F-3"), NOW - 3600).unwrap_err().code, "clock");
    let journal = Journal::open(&t.0).unwrap();
    assert!(journal.entries[0].record.xml.contains("<sf:PrimerRegistro>S</sf:PrimerRegistro>"));
    assert!(journal.entries[2].record.xml.contains(&journal.entries[1].record.hash));
    assert_eq!(seal::verify(&journal), []);
}

#[test]
fn a_power_cut_loses_only_what_was_never_acknowledged() {
    let t = Temp::new("cut");
    issue(&t.0, "F-1");
    let whole = fs::read(t.0.join("journal.jsonl")).unwrap();
    issue(&t.0, "F-2");
    let two = fs::read(t.0.join("journal.jsonl")).unwrap();
    // The second line cut at every possible byte.
    for cut in (whole.len()..two.len()).step_by(97).chain([two.len() - 1]) {
        fs::write(t.0.join("journal.jsonl"), &two[..cut]).unwrap();
        assert_eq!(Journal::open(&t.0).unwrap().entries.len(), 1, "cut at {cut}");
        issue(&t.0, "F-2");
        assert_eq!(seal::verify(&Journal::open(&t.0).unwrap()), []);
    }
}

#[test]
fn an_altered_journal_is_noticed() {
    let t = Temp::new("altered");
    for n in ["F-1", "F-2", "F-3"] {
        issue(&t.0, n);
    }
    let file = t.0.join("journal.jsonl");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replacen("CLIENTE", "CLIENTA", 1)).unwrap();
    assert_eq!(Journal::open(&t.0).err().unwrap().code, "journal_broken");
    // The last line too, although no other follows it.
    let last = text.rfind("CLIENTE").unwrap();
    fs::write(&file, format!("{}CLIENTA{}", &text[..last], &text[last + 7..])).unwrap();
    assert_eq!(Journal::open(&t.0).err().unwrap().code, "journal_broken");
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let without_second = [lines[0], lines[2]].concat();
    fs::write(&file, without_second).unwrap();
    assert_eq!(Journal::open(&t.0).err().unwrap().code, "journal_broken");
    // Someone who also rewrites the digests of the lines is caught by the chain of the records.
    fs::write(&file, &text).unwrap();
    let mut journal = Journal::open(&t.0).unwrap();
    journal.entries[1].record.xml = journal.entries[1].record.xml.replace("121.00", "999.00");
    assert_eq!(seal::verify(&journal)[0].problem, "xml_altered");
    // No record is added after it either.
    let next = serde_json::from_value(invoice("F-4")).unwrap();
    assert_eq!(seal::check(&journal, &config(), next, NOW).unwrap_err().code, "chain_broken");
}

#[test]
fn invoices_can_be_issued_from_several_programs_at_once() {
    let t = Temp::new("parallel");
    std::thread::scope(|s| {
        for n in 0..8 {
            let dir = &t.0;
            s.spawn(move || (0..10).for_each(|i| drop(issue(dir, &format!("F-{n}-{i}")))));
        }
    });
    let journal = Journal::open(&t.0).unwrap();
    assert_eq!(journal.entries.len(), 80);
    assert_eq!(seal::verify(&journal), []);
}

#[test]
fn accepted_records_keep_the_receipt_and_the_pace() {
    let t = Temp::new("accepted");
    issue(&t.0, "F-1");
    let aeat = Pretend::says(OK);
    assert_eq!(send(&t.0, &aeat, NOW).unwrap(), Turn::Answered);
    assert_eq!(send(&t.0, &aeat, NOW).unwrap(), Turn::Idle);
    let journal = Journal::open(&t.0).unwrap();
    assert_eq!((journal.entries[0].status, journal.entries[0].csv.as_deref()), (Status::Accepted, Some("A-TEST")));
    drop(journal);
    assert_eq!(fs::read_dir(t.0.join("answers")).unwrap().count(), 1);
    issue(&t.0, "F-2");
    assert_eq!(send(&t.0, &aeat, NOW + 10).unwrap(), Turn::Wait(80));
    assert_eq!(send(&t.0, &aeat, NOW - 30).unwrap(), Turn::Wait(120));
    assert_eq!(send(&t.0, &aeat, NOW + 90).unwrap(), Turn::Answered);
    assert!(!aeat.seen.borrow()[1].contains("Incidencia"));
    issue(&t.0, "F-3");
    assert_eq!(send(&t.0, &aeat, NOW - 9999).unwrap(), Turn::Answered, "a clock set back does not hold the queue");
}

#[test]
fn a_lost_answer_is_settled_by_what_the_aeat_holds() {
    let t = Temp::new("lost");
    let ours = issue(&t.0, "F-1").record.hash;
    let (lost, back) = (Pretend::fails(Class::Network, "no_answer"), Pretend::says(DUPLICATE));
    assert_eq!(send(&t.0, &lost, NOW).unwrap_err().code, "no_answer");
    assert_eq!(status(&t.0, 0), Status::Unknown);
    // Meanwhile the shop goes on: the next invoice is sealed after the one whose fate is unknown.
    issue(&t.0, "F-2");
    assert_eq!(send(&t.0, &back, NOW + 60).unwrap(), Turn::Answered);
    let record =
        |body: &str| body.split("<lr:RegistroFactura>").nth(1).unwrap().split("</lr:RegistroFactura>").next().unwrap().to_owned();
    assert_eq!(record(&lost.seen.borrow()[0]), record(&back.seen.borrow()[0]));
    assert!(!lost.seen.borrow()[0].contains("Incidencia"));
    assert!(back.seen.borrow()[0].contains("<sf:Incidencia>S</sf:Incidencia>"));

    // «Duplicate» alone says nothing of whose record it is.
    assert_eq!((status(&t.0, 0), status(&t.0, 1)), (Status::NeedsReview, Status::NeedsReview));
    let undecided = || assert_eq!((status(&t.0, 0), status(&t.0, 1)), (Status::NeedsReview, Status::NeedsReview));
    ask(&t.0, vec![]);
    undecided();
    // The hash is optional in the answer, and another program may have used the number on another day.
    ask(&t.0, vec![(TODAY, None, "Correcto")]);
    undecided();
    ask(&t.0, vec![("03-12-2026", Some("B".repeat(64)), "Correcto")]);
    undecided();
    // The hash is that of F-1: ours for the first, somebody else's for the second.
    ask(&t.0, vec![("03-12-2026", Some("B".repeat(64)), "Correcto"), (TODAY, Some(ours), "Correcto")]);
    assert_eq!((status(&t.0, 0), status(&t.0, 1)), (Status::Accepted, Status::Rejected));
    let flags = correct(&t.0, "F-2", "c1").unwrap().record.xml;
    assert!(flags.contains("<sf:RechazoPrevio>S</sf:RechazoPrevio>"), "the AEAT does hold a record of F-2");

    cancel(&t.0, "F-1", "x1").unwrap();
    send(&t.0, &Pretend::says(CANCELLED), NOW + 200).unwrap();
    assert_eq!(status(&t.0, 3), Status::NeedsReview);
    ask(&t.0, vec![("03-12-2026", None, "Anulado")]);
    assert_eq!(status(&t.0, 3), Status::NeedsReview, "another invoice is the one cancelled");
    ask(&t.0, vec![(TODAY, None, "Anulado")]);
    assert_eq!(status(&t.0, 3), Status::Accepted);
    assert_eq!(seal::verify(&Journal::open(&t.0).unwrap()), []);
}

#[test]
fn a_record_that_the_aeat_cannot_read_does_not_hold_the_others() {
    let t = Temp::new("poison");
    for n in 1..=5 {
        issue(&t.0, &format!("F-{n}"));
    }
    let aeat = Pretend {
        unreadable: "<sf:NumSerieFactura>F-4</sf:NumSerieFactura><sf:FechaExpedicionFactura>29-12-2026</sf:FechaExpedicionFactura></sf:IDFactura><sf:RefExterna>",
        ..Pretend::says(OK)
    };
    let mut now = NOW;
    while send(&t.0, &aeat, now).unwrap() != Turn::Idle {
        now += 100;
    }
    let journal = Journal::open(&t.0).unwrap();
    let states: Vec<_> = journal.entries.iter().map(|e| e.status).collect();
    assert_eq!(states, [Status::Accepted, Status::Accepted, Status::Accepted, Status::Rejected, Status::Accepted]);
    assert_eq!(journal.entries[3].code.as_deref(), Some("4102"));
}

#[test]
fn a_record_left_out_of_the_answer_is_sent_again() {
    let t = Temp::new("silent");
    issue(&t.0, "F-1");
    let entries = Journal::open(&t.0).unwrap().entries;
    let answer = |line: &str| {
        let xml = format!(
            "<R:RespuestaRegFactuSistemaFacturacion xmlns:R=\"r\"><R:TiempoEsperaEnvio>99999999</R:TiempoEsperaEnvio>{line}</R:RespuestaRegFactuSistemaFacturacion>"
        );
        read(&xml, &[&entries[0]]).unwrap()
    };
    let line = |reference: &str| {
        format!(
            "<R:RespuestaLinea><R:IDFactura><R:IDEmisorFactura>89890001K</R:IDEmisorFactura><R:NumSerieFactura>F-1</R:NumSerieFactura><R:FechaExpedicionFactura>29-12-2026</R:FechaExpedicionFactura></R:IDFactura><R:Operacion><R:TipoOperacion>Alta</R:TipoOperacion></R:Operacion>{reference}{OK}</R:RespuestaLinea>"
        )
    };
    assert_eq!(answer("").results, []);
    assert_eq!(answer("").wait_seconds, 86_400);
    assert_eq!(answer(&line("")).results[0].status, Status::Accepted, "the reference is optional");
    assert_eq!(answer(&line("<R:RefExterna>7</R:RefExterna>")).results, []);
}

#[test]
fn an_answer_matches_only_same_issuer_number_date_and_operation() {
    let t = Temp::new("answer-match");
    issue(&t.0, "F-1");
    let entries = Journal::open(&t.0).unwrap().entries;
    let answer = |lines: &str| {
        let xml = format!(
            "<R:RespuestaRegFactuSistemaFacturacion xmlns:R=\"r\" xmlns:f=\"f\"><R:TiempoEsperaEnvio>60</R:TiempoEsperaEnvio>{lines}</R:RespuestaRegFactuSistemaFacturacion>"
        );
        read(&xml, &[&entries[0]]).unwrap()
    };
    let line = |nif: &str, number: &str, date: &str, op: &str, verdict: &str| {
        format!(
            "<R:RespuestaLinea><R:IDFactura><f:IDEmisorFactura>{nif}</f:IDEmisorFactura><f:NumSerieFactura>{number}</f:NumSerieFactura><f:FechaExpedicionFactura>{date}</f:FechaExpedicionFactura></R:IDFactura><R:Operacion><f:TipoOperacion>{op}</f:TipoOperacion></R:Operacion>{verdict}</R:RespuestaLinea>"
        )
    };
    // Exact match is accepted.
    let exact = line("89890001K", "F-1", "29-12-2026", "Alta", OK);
    assert_eq!(answer(&exact).results[0].status, Status::Accepted);
    // Wrong issuer NIF, wrong date, wrong operation (Anulacion vs Alta), or missing Operacion must NOT match.
    assert_eq!(answer(&line("12345678Z", "F-1", "29-12-2026", "Alta", OK)).results, []);
    assert_eq!(answer(&line("89890001K", "F-1", "28-12-2026", "Alta", OK)).results, []);
    assert_eq!(answer(&line("89890001K", "F-1", "29-12-2026", "Anulacion", OK)).results, []);
    let missing_op = "<R:RespuestaLinea><R:IDFactura><f:IDEmisorFactura>89890001K</f:IDEmisorFactura><f:NumSerieFactura>F-1</f:NumSerieFactura><f:FechaExpedicionFactura>29-12-2026</f:FechaExpedicionFactura></R:IDFactura><R:EstadoRegistro>Correcto</R:EstadoRegistro></R:RespuestaLinea>";
    assert_eq!(answer(missing_op).results, []);
    // Contradictory lines for the same record go to NeedsReview.
    let both = format!("{exact}{}", line("89890001K", "F-1", "29-12-2026", "Alta", REJECTED));
    assert_eq!(answer(&both).results[0].status, Status::NeedsReview);
}

/// Art. 7 of Orden HAC/1177/2024. Each change keeps the digests right: only the identity of the record before is false.
#[test]
fn each_record_names_the_one_before_it_and_only_the_first_says_that_it_is_the_first() {
    let t = Temp::new("named");
    issue(&t.0, "F-1");
    issue(&t.0, "F-2");
    let mut journal = Journal::open(&t.0).unwrap();
    let (first, second) = (journal.entries[0].record.xml.clone(), journal.entries[1].record.xml.clone());
    let mut after = |seq: usize, xml: String| {
        assert_ne!(journal.entries[seq].record.xml, xml);
        let good = std::mem::replace(&mut journal.entries[seq].record.xml, xml);
        let found: Vec<_> = seal::verify(&journal).into_iter().map(|p| (p.seq, p.problem)).collect();
        journal.entries[seq].record.xml = good;
        found
    };
    assert_eq!(after(0, first.replace("<sf:PrimerRegistro>S</sf:PrimerRegistro>", "")), [(0, "xml_altered")]);
    assert_eq!(after(0, first.replace("<sf:PrimerRegistro>S<", "<sf:PrimerRegistro>N<")), [(0, "xml_altered")]);
    let (before, link) = second.split_once("<sf:RegistroAnterior>").unwrap();
    for (own, other) in [("89890001K", "12345678Z"), (">F-1<", ">F-9<"), ("29-12-2026", "28-12-2026")] {
        let wrong = format!("{before}<sf:RegistroAnterior>{}", link.replacen(own, other, 1));
        assert_eq!(after(1, wrong), [(1, "link_mismatch")], "{other}");
    }
    // The journal and the XML that it keeps must speak of the same invoice.
    journal.entries[1].record.number = "F-3".into();
    assert_eq!(seal::verify(&journal), [seal::Problem { seq: 1, problem: "xml_altered" }]);
}

/// Says that it has read the message and nothing about its records.
struct Silent;

impl Transport for Silent {
    fn post(&self, _: &str) -> Result<String, Fail> {
        Ok("<R:RespuestaRegFactuSistemaFacturacion xmlns:R=\"r\"><R:TiempoEsperaEnvio>0</R:TiempoEsperaEnvio></R:RespuestaRegFactuSistemaFacturacion>".to_owned())
    }
}

#[test]
fn an_answer_that_settles_nothing_is_not_followed_at_once() {
    let t = Temp::new("hammer");
    issue(&t.0, "F-1");
    assert_eq!(turn(&t.0, &config().issuer, &Silent, NOW).unwrap(), Turn::Answered);
    assert_eq!(turn(&t.0, &config().issuer, &Silent, NOW).unwrap(), Turn::Wait(60));
}

#[test]
fn a_fault_of_every_message_does_not_empty_the_queue() {
    let t = Temp::new("systemic");
    for n in 1..=5 {
        issue(&t.0, &format!("F-{n}"));
    }
    let mut now = NOW;
    let aeat = Pretend { unreadable: "Envelope", ..Pretend::says(OK) };
    let error = loop {
        now += 100;
        match send(&t.0, &aeat, now) {
            Ok(_) => {}
            Err(e) => break e,
        }
    };
    assert_eq!(error.code, "refused_message");
    let count = |s: Status| Journal::open(&t.0).unwrap().entries.iter().filter(|e| e.status == s).count();
    assert_eq!((count(Status::Rejected), count(Status::Queued)), (2, 3));
    // Once the AEAT reads them again, the rest go on.
    while send(&t.0, &Pretend::says(OK), now + 100).unwrap() != Turn::Idle {
        now += 100;
    }
    assert_eq!((count(Status::Rejected), count(Status::Accepted)), (2, 3));
}

/// Halving finds one bad record among 1000 in at most ten more messages. Any other cut would find it too, only later.
#[test]
fn a_message_that_cannot_be_read_is_halved_each_time() {
    let t = Temp::new("halved");
    let mut bad = invoice("F-1");
    bad["invoice"]["description"] = "ilegible".into();
    seal_at(&t.0, bad, NOW).unwrap();
    (2..=9).for_each(|n| drop(issue(&t.0, &format!("F-{n}"))));
    let aeat = Pretend { unreadable: "ilegible", ..Pretend::says(OK) };
    (0..6).for_each(|n| assert_eq!(send(&t.0, &aeat, NOW + n * 100).unwrap(), Turn::Answered));
    let carried: Vec<_> = aeat.seen.borrow().iter().map(|body| body.matches("<lr:RegistroFactura>").count()).collect();
    assert_eq!(carried, [9, 5, 3, 2, 1, 8]);
    assert_eq!((status(&t.0, 0), status(&t.0, 8)), (Status::Rejected, Status::Accepted));
}

#[test]
fn unreadable_records_in_a_row_do_not_hold_back_the_rest() {
    let t = Temp::new("row");
    let bad = |n: u8| {
        let mut request = invoice(&format!("BAD-{n}"));
        request["invoice"]["description"] = "ilegible".into();
        seal_at(&t.0, request, NOW).unwrap();
    };
    issue(&t.0, "F-1");
    (1..=6).for_each(bad);
    issue(&t.0, "F-2");
    let aeat = Pretend { unreadable: "ilegible", ..Pretend::says(OK) };
    let (mut now, mut errors) = (NOW, 0);
    let mut turns = |n: usize| {
        for _ in 0..n {
            now += 100;
            errors += usize::from(send(&t.0, &aeat, now).is_err_and(|e| e.code == "refused_message"));
        }
        let entries = Journal::open(&t.0).unwrap().entries;
        [Status::Accepted, Status::Rejected, Status::Queued].map(|s| entries.iter().filter(|e| e.status == s).count())
    };
    // With nothing left that can be read, it cannot be known whose fault it is.
    assert_eq!(turns(60), [2, 4, 2]);
    issue(&t.0, "F-3");
    assert_eq!(turns(30), [3, 6, 0]);
    assert!(errors > 0, "a person was told on the way");
}

#[test]
fn a_queue_that_grows_before_each_turn_moves_too() {
    let aeat = Pretend { unreadable: "ilegible", ..Pretend::says(OK) };
    for before in 0..12 {
        let t = Temp::new(&format!("grows-{before}"));
        for n in 0..5 {
            let mut request = invoice(&format!("BAD-{n}"));
            request["invoice"]["description"] = "ilegible".into();
            seal_at(&t.0, request, NOW).unwrap();
        }
        let mut now = NOW;
        let mut turn = || {
            now += 100;
            send(&t.0, &aeat, now).is_ok()
        };
        // Until two are set aside and a third is refused.
        while turn() {}
        for _ in 0..before {
            turn();
        }
        for n in 0..10 {
            issue(&t.0, &format!("F-{n}"));
            turn();
        }
        let entries = Journal::open(&t.0).unwrap().entries;
        assert!(entries.iter().any(|e| e.status == Status::Accepted), "{before} turns before");
    }
}

#[test]
fn a_repeat_refused_for_another_reason_is_asked_about() {
    let t = Temp::new("other-reason");
    let ours = issue(&t.0, "F-1").record.hash;
    send(&t.0, &Pretend::fails(Class::Network, "no_answer"), NOW).unwrap_err();
    send(&t.0, &Pretend::says(REJECTED), NOW + 100).unwrap();
    assert_eq!(status(&t.0, 0), Status::NeedsReview);
    ask(&t.0, vec![(TODAY, Some(ours), "Correcto")]);
    assert_eq!(status(&t.0, 0), Status::Accepted);
    // A cancellation that did not arrive: the invoice still stands.
    cancel(&t.0, "F-1", "x1").unwrap();
    send(&t.0, &Pretend::fails(Class::Network, "no_answer"), NOW + 200).unwrap_err();
    send(&t.0, &Pretend::says(REJECTED), NOW + 300).unwrap();
    ask(&t.0, vec![(TODAY, None, "Correcto")]);
    assert_eq!(status(&t.0, 1), Status::Rejected);
}

#[test]
fn the_pause_is_the_one_that_the_aeat_asks_for() {
    let t = Temp::new("pause");
    issue(&t.0, "F-1");
    let journal = Journal::open(&t.0).unwrap();
    let xml = |wait: &str| {
        format!(
            "<RespuestaRegFactuSistemaFacturacion><TiempoEsperaEnvio>{wait}</TiempoEsperaEnvio></RespuestaRegFactuSistemaFacturacion>"
        )
    };
    let waits = |wait: &str| read(&xml(wait), &[&journal.entries[0]]).unwrap().wait_seconds;
    assert_eq!([waits("7200"), waits("x"), waits("999999999")], [7200, 60, 86_400]);
}

#[test]
fn the_word_of_a_person_does_not_open_the_real_service() {
    let t = Temp::new("gate");
    let dir = t.0.join("test");
    let blocked = || Config { home: t.0.clone(), ..config() }.blockers().iter().any(|b| b.starts_with("test:"));
    issue(&dir, "F-1");
    assert!(blocked());
    send(&dir, &Pretend::says(DUPLICATE), NOW).unwrap();
    let said = serde_json::from_value(json!({ "requestId": "F-1", "environment": "test", "held": true })).unwrap();
    assert!(seal::state(&mut Journal::open(&dir).unwrap(), &said, NOW).unwrap().stated);
    assert_eq!(status(&dir, 0), Status::Accepted);
    assert!(blocked());
    issue(&dir, "F-2");
    send(&dir, &Pretend::says(OK), NOW + 100).unwrap();
    assert!(!blocked());
}

#[test]
fn a_record_that_may_have_arrived_is_not_rejected_unasked() {
    let t = Temp::new("arrived");
    let ours = issue(&t.0, "F-1").record.hash;
    let unreadable = Pretend { unreadable: "Envelope", ..Pretend::says(OK) };
    send(&t.0, &Pretend::fails(Class::Network, "no_answer"), NOW).unwrap_err();
    send(&t.0, &unreadable, NOW + 100).unwrap();
    assert_eq!(status(&t.0, 0), Status::NeedsReview);
    ask(&t.0, vec![(TODAY, Some(ours), "Correcto")]);
    assert_eq!(status(&t.0, 0), Status::Accepted);
    // The same, and the AEAT holds nothing: the first message did not arrive.
    issue(&t.0, "F-2");
    send(&t.0, &Pretend::fails(Class::Network, "no_answer"), NOW + 200).unwrap_err();
    send(&t.0, &unreadable, NOW + 300).unwrap();
    ask(&t.0, vec![]);
    assert_eq!((status(&t.0, 1), Journal::open(&t.0).unwrap().entries[1].code.as_deref()), (Status::Rejected, Some("4102")));
}

#[test]
fn a_cancellation_is_looked_up_in_the_month_of_the_operation_too() {
    let t = Temp::new("month");
    let mut request = invoice("F-1");
    request["invoice"]["operationDate"] = "2026-11-30".into();
    seal_at(&t.0, request, NOW).unwrap();
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    cancel(&t.0, "F-1", "x1").unwrap();
    send(&t.0, &Pretend::says(CANCELLED), NOW + 100).unwrap();
    let aeat = Pretend { holds: vec![(TODAY, None, "Anulado")], month: "11", ..Pretend::says(OK) };
    settle(&t.0, &config().issuer, &aeat, NOW).unwrap();
    assert_eq!(status(&t.0, 1), Status::Accepted);
}

/// Review of 30 December: for a cancellation the person was asked whether the invoice «is there», and a yes made it cancelled.
#[test]
fn the_question_to_the_person_is_that_of_the_operation() {
    let t = Temp::new("question");
    issue(&t.0, "F-1");
    let asked = |seq: usize| crate::describe(&Journal::open(&t.0).unwrap().entries[seq])["question"].clone();
    assert_eq!(asked(0), Value::Null);
    send(&t.0, &Pretend::says(DUPLICATE), NOW).unwrap();
    assert!(asked(0).as_str().unwrap().starts_with("¿Consta la factura F-1 del 2026-12-29 con el mismo total, 121.00 euros?"));
    let mut journal = Journal::open(&t.0).unwrap();
    let said = serde_json::from_value(json!({ "requestId": "F-1", "environment": "test", "held": true })).unwrap();
    seal::state(&mut journal, &said, NOW).unwrap();
    drop(journal);
    correct(&t.0, "F-1", "again").unwrap();
    send(&t.0, &Pretend::fails(Class::Network, "no_answer"), NOW + 100).unwrap_err();
    send(&t.0, &Pretend::says(REJECTED), NOW + 200).unwrap();
    assert!(asked(1).as_str().unwrap().contains("con los datos ya corregidos"), "{}", asked(1));
    let said = serde_json::from_value(json!({ "requestId": "again", "environment": "test", "held": true })).unwrap();
    seal::state(&mut Journal::open(&t.0).unwrap(), &said, NOW).unwrap();
    cancel(&t.0, "F-1", "gone").unwrap();
    send(&t.0, &Pretend::says(CANCELLED), NOW + 400).unwrap();
    assert!(asked(2).as_str().unwrap().starts_with("¿Consta como anulada la factura F-1"), "{}", asked(2));
}

#[test]
fn patience_runs_out() {
    let mut none = crate::Patience::NONE;
    assert!(none.wait(0) && !none.wait(1));
    let mut short = crate::Patience::SHORT;
    assert!(!short.wait(76) && short == crate::Patience::SHORT);
    // The AEAT asks for a minute as a rule, and a message is given another one to be answered.
    assert!(short.wait(1) && short != crate::Patience::SHORT);
}

#[test]
fn a_person_settles_what_the_program_cannot() {
    let t = Temp::new("person");
    issue(&t.0, "F-1");
    let state = |held: bool| {
        let said = serde_json::from_value(json!({ "requestId": "F-1", "environment": "test", "held": held })).unwrap();
        seal::state(&mut Journal::open(&t.0).unwrap(), &said, NOW)
    };
    assert_eq!(state(true).unwrap_err().code, "not_in_review");
    send(&t.0, &Pretend::says(DUPLICATE), NOW).unwrap();
    assert_eq!(state(false).unwrap().status, Status::Rejected);
    assert_eq!(status(&t.0, 0), Status::Rejected);
    assert_eq!(state(true).unwrap_err().code, "not_in_review");
}

/// A person answers while the program is still asking.
struct Meanwhile<'a>(&'a Path);

impl Transport for Meanwhile<'_> {
    fn post(&self, body: &str) -> Result<String, Fail> {
        let said = serde_json::from_value(json!({ "requestId": "F-1", "environment": "test", "held": true }))?;
        seal::state(&mut Journal::open(self.0)?, &said, NOW)?;
        Pretend::says(OK).post(body)
    }
}

#[test]
fn what_was_settled_while_the_program_asked_is_not_settled_again() {
    let t = Temp::new("meanwhile");
    issue(&t.0, "F-1");
    send(&t.0, &Pretend::fails(Class::Network, "no_answer"), NOW).unwrap_err();
    send(&t.0, &Pretend::says(REJECTED), NOW + 100).unwrap();
    assert_eq!(status(&t.0, 0), Status::NeedsReview);
    settle(&t.0, &config().issuer, &Meanwhile(&t.0), NOW + 100).unwrap();
    let entry = Journal::open(&t.0).unwrap().entries.remove(0);
    assert_eq!((entry.status, entry.stated), (Status::Accepted, true));
}

/// Art. 16.4 of the Order: «indicando cuántos faltan por remitir».
#[test]
fn what_is_still_to_be_sent_is_counted() {
    let t = Temp::new("pending");
    let left = || crate::pending(&Journal::open(&t.0).unwrap());
    issue(&t.0, "F-1");
    issue(&t.0, "F-2");
    assert_eq!(left(), 2);
    send(&t.0, &Pretend::fails(Class::Network, "timeout"), NOW).unwrap_err();
    assert_eq!(left(), 2, "a message without an answer is still to be sent");
    send(&t.0, &Pretend::says(OK), NOW + 120).unwrap();
    assert_eq!(left(), 0);
}

#[test]
fn a_refused_certificate_keeps_the_queue() {
    let t = Temp::new("refused");
    issue(&t.0, "F-1");
    send(&t.0, &Pretend::fails(Class::Certificate, "refused_certificate"), NOW).unwrap_err();
    assert!(Journal::open(&t.0).unwrap().entries[0].pending());
    send(&t.0, &Pretend::says(OK), NOW + 60).unwrap();
    assert_eq!(status(&t.0, 0), Status::Accepted);
}

#[test]
fn each_version_opens_the_real_service_anew() {
    let t = Temp::new("versions");
    config().save(&t.0).unwrap();
    declaration::sign(&t.0, serde_json::from_value(person()).unwrap(), NOW).unwrap();
    issue(&t.0.join("test"), "F-1");
    send(&t.0.join("test"), &Pretend::says(OK), NOW).unwrap();
    Config::load(&t.0).unwrap().accept_real_service().unwrap();
    let live = Config::load(&t.0).unwrap();
    assert!(live.admits(Env::Production).is_ok());
    let older = Config { live: Some("0.0.1".to_owned()), ..live };
    assert_eq!(older.admits(Env::Production).unwrap_err().code, "not_live");
    assert!(older.admits(Env::Test).is_ok());
}

/// Made-up data of who signs the declaración responsable.
fn person() -> Value {
    json!({
        "name": "PERSONA DE PRUEBA", "nif": "00000000T", "address": "Calle Inventada 1, 08001 Barcelona",
        "place": "Barcelona, España", "role": "integrator",
    })
}

#[test]
fn corrections_state_what_the_aeat_holds() {
    let t = Temp::new("corrections");
    let flags = |e: &Entry| {
        let cut = |tag: &str| e.record.xml.split(tag).nth(1).map(|s| s[1..2].to_owned()).unwrap_or_default();
        (cut("<sf:Subsanacion"), cut("<sf:RechazoPrevio"), cut("<sf:SinRegistroPrevio"))
    };
    let expect = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    let mut now = NOW;
    let mut settle = |verdict| {
        now += 100;
        send(&t.0, &Pretend::says(verdict), now).unwrap();
    };
    assert_eq!(correct(&t.0, "F-1", "c0").unwrap_err().code, "unknown_invoice");
    issue(&t.0, "F-1");
    assert_eq!(correct(&t.0, "F-1", "c1").unwrap_err().code, "not_settled");
    settle(REJECTED);
    assert_eq!(flags(&correct(&t.0, "F-1", "c1").unwrap()), expect("S", "X", ""));
    settle(WITH_ERRORS);
    assert_eq!(flags(&correct(&t.0, "F-1", "c2").unwrap()), expect("S", "N", ""));
    settle(REJECTED);
    assert_eq!(flags(&correct(&t.0, "F-1", "c3").unwrap()), expect("S", "S", ""));
    settle(OK);
    assert_eq!(flags(&cancel(&t.0, "F-1", "x1").unwrap()), expect("", "", ""));
    settle(REJECTED);
    assert_eq!(flags(&cancel(&t.0, "F-1", "x2").unwrap()), expect("", "S", ""));
    settle(OK);
    assert_eq!(correct(&t.0, "F-1", "c4").unwrap_err().code, "cancelled");
    assert_eq!(
        seal_at(
            &t.0,
            {
                let mut r = invoice("F-1");
                r["requestId"] = "new".into();
                r
            },
            NOW
        )
        .unwrap_err()
        .code,
        "number_used"
    );
    issue(&t.0, "F-2");
    settle(REJECTED);
    assert_eq!(flags(&cancel(&t.0, "F-2", "x3").unwrap()), expect("", "", "S"));
    assert_eq!(seal::verify(&Journal::open(&t.0).unwrap()), []);
}

/// Checks what the body of an envelope carries against one of the AEAT's schemas.
fn satisfies(envelope: &str, schema: &str) {
    let doc = roxmltree::Document::parse(envelope).unwrap();
    let inner = doc.descendants().find(|n| n.tag_name().name() == "Body").unwrap().first_element_child().unwrap();
    let spaces = &envelope[envelope.find(" xmlns:").unwrap()..envelope.find("><s:Header/>").unwrap()];
    let inner = envelope[inner.range()].replacen('>', &format!("{spaces}>"), 1);
    let contracts = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/aeat");
    let mut lint = Command::new("xmllint")
        .args(["--nonet", "--noout", "--schema", &format!("{contracts}/{schema}"), "-"])
        .env("XML_CATALOG_FILES", format!("{contracts}/catalog.xml"))
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    lint.stdin.take().unwrap().write_all(inner.as_bytes()).unwrap();
    let out = lint.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn the_messages_satisfy_the_schemas() {
    let t = Temp::new("schema");
    let entries = vec![issue(&t.0, "F-1"), issue(&t.0, "F-2")];
    satisfies(&message(&config().issuer, None, true, &entries).unwrap(), "SuministroLR.xsd");
    satisfies(&question(&config().issuer, "F-1", "2026", "12").unwrap(), "ConsultaLR.xsd");
}

#[test]
fn the_certificate_stays_out_of_a_repository() {
    let t = Temp::new("place");
    let repository = t.0.join("repository");
    fs::create_dir_all(repository.join(".git")).unwrap();
    fs::create_dir_all(repository.join("documents")).unwrap();
    fs::write(repository.join("documents/me.p12"), "x").unwrap();
    assert_eq!(cert::check_place(&repository.join("documents/me.p12")).unwrap_err().code, "inside_repository");
    // Windows gives a symbolic link only to some users.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(repository.join("documents/me.p12"), t.0.join("link.p12")).unwrap();
        assert_eq!(cert::check_place(&t.0.join("link.p12")).unwrap_err().code, "inside_repository");
    }
    fs::write(t.0.join("me.p12"), "x").unwrap();
    assert!(cert::check_place(&t.0.join("me.p12")).is_ok());
}

#[test]
fn the_clock_of_the_aeat_is_read() {
    assert_eq!(http_date("Tue, 29 Dec 2026 11:00:00 GMT"), Some(NOW));
    assert_eq!(http_date("ayer"), None);
}

/// A throwaway certificate in a server that asks for one: the whole way from the file to the handshake.
#[test]
fn the_certificate_is_presented_in_the_connection() {
    let t = Temp::new("tls");
    make_certificate(&t.0, "x");
    let (identity, _) = cert::open(&t.0.join("me.p12"), "x").unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let mut server = Command::new("openssl")
        .args(["s_server", "-accept", &port, "-cert", "c", "-key", "k", "-CAfile", "c", "-Verify", "1", "-www"])
        .current_dir(&t.0)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let call = |identity| {
        let tls = ureq::tls::TlsConfig::builder().client_cert(identity).disable_verification(true).build();
        let agent: ureq::Agent = ureq::Agent::config_builder().tls_config(tls).build().into();
        agent.get(format!("https://127.0.0.1:{port}/")).call()?.body_mut().read_to_string()
    };
    let answer = (0..50).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        call(Some(identity.clone())).ok()
    });
    let anonymous = call(None);
    server.kill().unwrap();
    server.wait().unwrap();
    assert!(answer.unwrap().contains("IDCES-89890001K"));
    assert!(anonymous.is_err());
}

fn make_certificate(dir: &Path, password: &str) {
    let run = |args: &[&str]| {
        assert!(Command::new("openssl").args(args).current_dir(dir).stderr(Stdio::null()).status().unwrap().success());
    };
    let subject = "/CN=PRUEBA/serialNumber=IDCES-89890001K";
    run(&["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", subject, "-keyout", "k", "-out", "c"]);
    // In a file, not an argument: on Windows `openssl` reads its arguments in the local code page.
    fs::write(dir.join("pw"), password).unwrap();
    run(&["pkcs12", "-export", "-inkey", "k", "-in", "c", "-out", "me.p12", "-passout", "file:pw"]);
}

#[test]
fn a_certificate_file_opens_only_with_its_password() {
    let t = Temp::new("p12");
    make_certificate(&t.0, "contraseña 1");
    let (_, summary) = cert::open(&t.0.join("me.p12"), "contraseña 1").unwrap();
    assert_eq!(summary.tax_ids, ["89890001K"]);
    assert_eq!(cert::open(&t.0.join("me.p12"), "otra").err().unwrap().code, "cannot_open");
}

/// Denis, 30 December 2026: two computers gave out the same number, and nobody noticed.
#[test]
fn a_number_that_the_aeat_has_is_not_used_again() {
    let day = |text: &str| verifactu_core::Date::parse("d", text).unwrap();
    let months = |first: &str, today: &str| -> Vec<String> {
        crate::send::months_since(day(first), day(today)).into_iter().map(|(year, month)| format!("{year}-{month}")).collect()
    };
    assert_eq!(months("2026-12-29", "2026-12-30"), ["2026-12", "2026-11"]);
    assert_eq!(months("2026-12-29", "2027-01-02"), ["2027-01", "2026-12", "2026-11"]);
    let whole = months("2026-01-01", "2026-12-30");
    assert_eq!((whole.len(), whole.last().unwrap().as_str()), (13, "2025-12"));
    assert_eq!(months("2020-01-01", "2026-12-30").len(), 13, "it always ends");

    let issuer = config().issuer;
    let ask = |aeat: &Pretend| {
        crate::send::date_held(&issuer, aeat, "F2026-0004", &crate::send::months_since(day("2026-10-01"), day("2026-12-30")))
    };
    let nothing = Pretend::says(OK);
    assert_eq!(ask(&nothing).unwrap(), None);
    assert_eq!(nothing.seen.borrow().len(), 4);
    // A cancelled invoice has used its number too.
    for state in ["Correcto", "Anulado"] {
        let aeat = Pretend { holds: vec![("05-11-2026", None, state)], month: "11", ..Pretend::says(OK) };
        assert_eq!(ask(&aeat).unwrap().as_deref(), Some("05-11-2026"));
        assert_eq!(aeat.seen.borrow().len(), 2, "it stops when it knows");
    }
    assert_eq!(ask(&Pretend::fails(Class::Network, "no_answer")).unwrap_err().code, "no_answer");
    // An answer about another number says nothing of this one.
    let other = question_answer("F2026-00040");
    assert_eq!(crate::answer::date_held(&other, &issuer.nif, "F2026-0004").unwrap(), None);
    assert!(crate::answer::date_held(&other, &issuer.nif, "F2026-00040").unwrap().is_some());

    let t = Temp::new("used-at-aeat");
    let request = json!({ "requestId": "a", "environment": "test", "simplified": true,
                          "lines": [{ "description": "Café", "unitPriceCents": 150, "rateBps": 1000 }] });
    let settings = Config { home: t.0.clone(), ..config() };
    let journal = Journal::open(&t.0.join("test")).unwrap();
    let document = crate::issue::preview(&journal, &settings, None, &serde_json::from_value(request).unwrap(), NOW).unwrap();
    let mut told = json!({ "warnings": [] });
    crate::free_at_aeat(&document, Ok(None), &mut told).unwrap();
    assert_eq!(told, json!({ "warnings": [], "numberAskedAtAeat": true }));
    let refused = crate::free_at_aeat(&document, Ok(Some("05-11-2026".to_owned())), &mut told).unwrap_err();
    assert!(refused.code == "used_at_aeat" && refused.message.contains("S2026-0001, del 05-11-2026"), "{refused:?}");
    // Without an answer the person decides.
    crate::free_at_aeat(&document, Err(Fail::new(Class::Network, "no_answer", "sin red")), &mut told).unwrap();
    assert!(told["numberAskedAtAeat"] == false && told["warnings"][0].as_str().unwrap().contains("sin red"));
}

fn question_answer(number: &str) -> String {
    let issuer = config().issuer.nif;
    format!(
        "<R:RespuestaConsultaFactuSistemaFacturacion xmlns:R=\"r\" xmlns:f=\"f\"><R:RegistroRespuestaConsultaFactuSistemaFacturacion><R:IDFactura><f:IDEmisorFactura>{issuer}</f:IDEmisorFactura><f:NumSerieFactura>{number}</f:NumSerieFactura><f:FechaExpedicionFactura>05-11-2026</f:FechaExpedicionFactura></R:IDFactura></R:RegistroRespuestaConsultaFactuSistemaFacturacion></R:RespuestaConsultaFactuSistemaFacturacion>"
    )
}

#[test]
fn a_tax_id_is_read_as_people_write_it() {
    for said in ["89890001K", "ES89890001K", " 89890001-k", "89.890.001 K", "es 89890001 k"] {
        assert_eq!(crate::input::tidy_nif(said), "89890001K", "{said}");
    }
    // One that is wrong is named as it was said.
    assert_eq!(crate::input::tidy_nif("ES 89890001-A"), "ES 89890001-A");
}

/// Second look of 30 December: a name with a typing error could not be put right.
#[test]
fn the_name_and_the_address_of_the_issuer_can_be_changed_and_the_tax_id_cannot() {
    let t = Temp::new("rename");
    let set = |nif: &str, name: &str, address: Option<&str>| {
        let said = json!({ "nif": nif, "name": name, "address": address });
        crate::setup(&t.0, serde_json::from_value(said).unwrap()).map_err(|e| e.code)
    };
    let first = set("89890001K", "Certifikado Uno", Some("Calle Mayor 1,\n08001 Barcelona")).unwrap();
    let second = set("89890001K", "Certificado Uno", None).unwrap();
    assert_eq!(first["installation"], second["installation"]);
    assert_eq!(Config::load(&t.0).unwrap().issuer.name, "Certificado Uno");
    assert_eq!(crate::config::address(&t.0).unwrap().as_deref(), Some("Calle Mayor 1, 08001 Barcelona"));
    assert_eq!(set("89890002E", "Certificado Uno", None).unwrap_err(), "already_set_up");
}
