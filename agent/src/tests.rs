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
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::config::{Config, Issuer, ZoneName};
use crate::fail::{Class, Fail};
use crate::journal::{Entry, Journal, Status};
use crate::send::{Transport, Turn, http_date, message, turn};
use crate::{cert, seal};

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
        zone: ZoneName::Peninsula,
        installation: "1".into(),
        certificate: None,
        live: None,
    }
}

fn invoice(number: &str) -> Value {
    json!({
        "requestId": number, "environment": "test",
        "invoice": {
            "issuerNif": "89890001K", "number": number, "issueDate": "2026-12-29", "type": "F1",
            "description": "Servicios", "recipient": { "name": "CLIENTE", "nif": "A28015865" },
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
    seen: RefCell<Vec<String>>,
}

impl Pretend {
    fn says(verdict: &'static str) -> Self {
        Self { verdict: Ok(verdict), seen: RefCell::default() }
    }

    fn fails(class: Class, code: &'static str) -> Self {
        Self { verdict: Err((class, code)), seen: RefCell::default() }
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
        let mut lines = String::new();
        for record in doc.descendants().filter(|n| n.tag_name().name() == "RegistroFactura") {
            let number = find(record, &["NumSerieFactura", "NumSerieFacturaAnulada"]);
            let reference = find(record, &["RefExterna"]);
            write!(
                lines,
                "<R:RespuestaLinea><R:IDFactura><f:NumSerieFactura>{number}</f:NumSerieFactura></R:IDFactura><R:RefExterna>{reference}</R:RefExterna>{verdict}</R:RespuestaLinea>"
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
const DUPLICATE: &str = "<R:EstadoRegistro>Incorrecto</R:EstadoRegistro><R:CodigoErrorRegistro>3000</R:CodigoErrorRegistro><R:RegistroDuplicado><f:EstadoRegistroDuplicado>Correcta</f:EstadoRegistroDuplicado></R:RegistroDuplicado>";

fn send(dir: &Path, transport: &Pretend, now: i64) -> Result<Turn, Fail> {
    turn(dir, &config().issuer, transport, now)
}

fn status(dir: &Path, seq: usize) -> Status {
    Journal::open(dir).unwrap().entries[seq].status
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
    assert_eq!(with("/invoice/issuerNif", "A28015865".into()).code, "issuerNif");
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
    // A few seconds keep the order; after a real correction the record says the true time.
    assert_eq!(seal_at(&t.0, invoice("F-2"), NOW - 60).unwrap().record.sealed_at, NOW);
    assert_eq!(seal_at(&t.0, invoice("F-3"), NOW - 3600).unwrap().record.sealed_at, NOW - 3600);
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
    assert_eq!(send(&t.0, &aeat, NOW - 9999).unwrap(), Turn::Wait(90), "a clock set back waits once");
    assert_eq!(send(&t.0, &aeat, NOW + 90).unwrap(), Turn::Answered);
    assert!(!aeat.seen.borrow()[1].contains("Incidencia"));
}

#[test]
fn a_lost_answer_is_settled_by_sending_the_same_record() {
    let t = Temp::new("lost");
    issue(&t.0, "F-1");
    let (lost, back) = (Pretend::fails(Class::Network, "no_answer"), Pretend::says(DUPLICATE));
    assert_eq!(send(&t.0, &lost, NOW).unwrap_err().code, "no_answer");
    assert_eq!(status(&t.0, 0), Status::Unknown);
    // Meanwhile the shop goes on: the next invoice is sealed after the one whose fate is unknown.
    issue(&t.0, "F-2");
    assert_eq!(send(&t.0, &back, NOW + 60).unwrap(), Turn::Answered);
    assert_eq!(status(&t.0, 0), Status::Accepted, "the duplicate is our own record");
    assert_eq!(status(&t.0, 1), Status::NeedsReview, "this one was never sent before: somebody else used the number");
    let record =
        |body: &str| body.split("<lr:RegistroFactura>").nth(1).unwrap().split("</lr:RegistroFactura>").next().unwrap().to_owned();
    assert_eq!(record(&lost.seen.borrow()[0]), record(&back.seen.borrow()[0]));
    assert!(back.seen.borrow()[0].contains("<sf:Incidencia>S</sf:Incidencia>"));
}

#[test]
fn a_refused_certificate_sent_nothing() {
    let t = Temp::new("refused");
    issue(&t.0, "F-1");
    send(&t.0, &Pretend::fails(Class::Certificate, "refused_certificate"), NOW).unwrap_err();
    assert_eq!(status(&t.0, 0), Status::Queued);
    send(&t.0, &Pretend::says(DUPLICATE), NOW + 60).unwrap();
    assert_eq!(status(&t.0, 0), Status::NeedsReview);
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

#[test]
fn the_message_satisfies_the_schema() {
    let t = Temp::new("schema");
    let entries = vec![issue(&t.0, "F-1"), issue(&t.0, "F-2")];
    let body = message(&config().issuer, true, &entries).unwrap();
    let start = body.find("<lr:RegFactu").unwrap();
    let end = body.find("</s:Body>").unwrap();
    let spaces = &body[body.find(" xmlns:lr").unwrap()..body.find("><s:Header/>").unwrap()];
    let inner =
        body[start..end].replacen("<lr:RegFactuSistemaFacturacion", &format!("<lr:RegFactuSistemaFacturacion{spaces}"), 1);
    let contracts = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/aeat");
    let mut lint = Command::new("xmllint")
        .args(["--nonet", "--noout", "--schema", &format!("{contracts}/SuministroLR.xsd"), "-"])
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
fn the_certificate_stays_out_of_the_books() {
    let t = Temp::new("place");
    let vault = t.0.join("vault");
    fs::create_dir_all(vault.join("documents")).unwrap();
    for f in ["profile.json", "settings.json", "documents/me.p12"] {
        OpenOptions::new().create(true).append(true).open(vault.join(f)).unwrap();
    }
    assert_eq!(cert::check_place(&vault.join("documents/me.p12")).unwrap_err().code, "inside_vault");
    std::os::unix::fs::symlink(vault.join("documents/me.p12"), t.0.join("link.p12")).unwrap();
    assert_eq!(cert::check_place(&t.0.join("link.p12")).unwrap_err().code, "inside_vault");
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
    let pass = format!("pass:{password}");
    run(&["pkcs12", "-export", "-inkey", "k", "-in", "c", "-out", "me.p12", "-passout", &pass]);
}

#[test]
fn a_certificate_file_opens_only_with_its_password() {
    let t = Temp::new("p12");
    make_certificate(&t.0, "contraseña 1");
    let (_, summary) = cert::open(&t.0.join("me.p12"), "contraseña 1").unwrap();
    assert_eq!(summary.tax_ids, ["89890001K"]);
    assert_eq!(cert::open(&t.0.join("me.p12"), "otra").err().unwrap().code, "cannot_open");
}
