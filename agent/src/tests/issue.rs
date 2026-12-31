//! An invoice from end to end: numbers, sums, interruptions and the paper itself.
use super::*;
use crate::files::pdf_file as document_file;
use crate::fonts::Fonts;
use crate::issue::{Document, IssueRequest, issue as run, preview};
use crate::series::opens;
use crate::{content, pdf, seal};

const ADDRESS: &str = "Calle de la Prueba 1, 08001 Barcelona";
const MARK: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 48 20\"><g fill=\"#006453\">\
                    <path d=\"M2 10a0 0 0 0 0 0 0\" fill=\"none\"/><path d=\"M2 2h16v16H2z\"/>\
                    <path fill=\"#c2410c\" d=\"M34 2c11 0 11 16 0 16s-11-16 0-16z\"/></g></svg>";

fn order(id: &str) -> Value {
    json!({
        "requestId": id, "environment": "test",
        "customer": { "name": "CLIENTE DE PRUEBA", "nif": "89890002E", "address": "Calle del Cliente 2, 28013 Madrid" },
        "lines": [{ "description": "Consultoría: señalética del año", "unitPriceCents": 10_000, "rateBps": 2100 }]
    })
}

fn simple(id: &str) -> Value {
    json!({
        "requestId": id, "environment": "test", "simplified": true,
        "lines": [{ "description": "Café", "quantity": 2, "unitPriceCents": 150, "rateBps": 1000 }]
    })
}

fn credit(id: &str, number: &str, reason: &str) -> Value {
    let mut request = order(id);
    request["lines"][0]["unitPriceCents"] = (-10_000).into();
    if ["R2", "R3"].contains(&reason) {
        request["lines"] = json!([{ "description": "Consultoría", "unpaidBaseCents": 10_000, "rateBps": 2100 }]);
    }
    request["corrects"] = json!({ "number": number, "reason": reason, "explanation": "Devolución" });
    request
}

fn try_issue(dir: &Path, request: &Value, now: i64) -> Result<Entry, Fail> {
    let request: IssueRequest = serde_json::from_value(request.clone())?;
    run(&mut Journal::open(dir)?, &config(), Some(ADDRESS), &request, false, now)
}

/// An invoice of the test environment of an installation whose settings are in `home`.
fn made_in(home: &Path, request: &Value) -> (Entry, Document) {
    let config = Config { home: home.to_owned(), ..config() };
    let request: IssueRequest = serde_json::from_value(request.clone()).unwrap();
    let entry = run(&mut Journal::open(&home.join("test")).unwrap(), &config, Some(ADDRESS), &request, false, NOW).unwrap();
    let document = Document::load(&entry).unwrap().unwrap();
    (entry, document)
}

fn made(dir: &Path, request: &Value) -> (Entry, Document) {
    made_at(dir, request, NOW)
}

fn number(dir: &Path, request: &Value) -> String {
    try_issue(dir, request, NOW).unwrap().record.number
}

fn count(dir: &Path) -> usize {
    Journal::open(dir).unwrap().entries.len()
}

#[test]
fn each_sort_of_invoice_has_its_own_running_number() {
    let t = Temp::new("numbers");
    assert_eq!(number(&t.0, &order("a")), "F2026-0001");
    assert_eq!(number(&t.0, &simple("b")), "S2026-0001");
    assert_eq!(number(&t.0, &order("c")), "F2026-0002");
    assert_eq!(number(&t.0, &credit("d", "F2026-0001", "R1")), "R2026-0001");
    // A record sealed for a program that numbers by itself counts too.
    issue(&t.0, "F2026-0007");
    assert_eq!(number(&t.0, &order("e")), "F2026-0008");
    let mut series = order("f");
    series["series"] = "A/".into();
    assert_eq!(number(&t.0, &series), "A/0001");
    let mut own = order("g");
    own["number"] = "A/0002".into();
    assert_eq!(number(&t.0, &own), "A/0002");
    let mut next = order("h");
    next["series"] = "A/".into();
    assert_eq!(number(&t.0, &next), "A/0003");
}

#[test]
fn a_number_is_never_used_twice_nor_series_mixed() {
    let t = Temp::new("series");
    number(&t.0, &order("a"));
    let with = |id: &str, field: &str, value: &str| {
        let mut request = order(id);
        request[field] = value.into();
        try_issue(&t.0, &request, NOW).map(|e| e.record.number).map_err(|e| e.code)
    };
    assert_eq!(with("b", "number", "F2026-0001"), Err("number_used"));
    assert_eq!(with("c", "number", "f2026-0001"), Err("number_used"), "files do not tell capitals apart");
    let mut simplified = simple("d");
    simplified["series"] = "F2026-".into();
    assert_eq!(try_issue(&t.0, &simplified, NOW).unwrap_err().code, "series_mixed");
    let mut corrective = credit("e", "F2026-0001", "R1");
    corrective["series"] = "F2026-".into();
    assert_eq!(try_issue(&t.0, &corrective, NOW).unwrap_err().code, "series_mixed");
    assert_eq!(count(&t.0), 1);
}

#[test]
fn sums_are_whole_cents_rounded_once_per_rate() {
    let t = Temp::new("sums");
    let mut request = order("a");
    request["lines"] = json!([
        { "description": "Horas", "quantity": "2.5", "unitPriceCents": 8_000, "rateBps": 2100 },
        { "description": "Manual", "quantity": 3, "unitPriceCents": 1_999, "discountCents": 100, "rateBps": 400 },
        // Two halves of a cent of tax make one cent, not two.
        { "description": "Sello", "unitPriceCents": 50, "rateBps": 2100 },
        { "description": "Sello", "unitPriceCents": 50, "rateBps": 2100 },
        { "description": "Exento", "unitPriceCents": 1_000, "treatment": "E1" }
    ]);
    request["irpfRateBps"] = 1500.into();
    let (entry, document) = made(&t.0, &request);
    let totals = document.totals();
    assert_eq!((totals.base_cents, totals.tax_cents, totals.total_cents), (20_000 + 5_897 + 100 + 1_000, 4_221 + 236, 31_454));
    // 15 % of 269.97; the record does not carry the withholding.
    assert_eq!((totals.irpf_cents, totals.payable_cents), (4_050, 27_404));
    assert!(entry.record.xml.contains("<sf:ImporteTotal>314.54</sf:ImporteTotal>"));
    assert_eq!(entry.record.xml.matches("<sf:DetalleDesglose>").count(), 3);

    let mirror = {
        let mut r = credit("b", "F2026-0001", "R1");
        r["lines"] = request["lines"].clone();
        for line in r["lines"].as_array_mut().unwrap() {
            line["unitPriceCents"] = (-line["unitPriceCents"].as_i64().unwrap()).into();
            if let Some(d) = line.get("discountCents").and_then(Value::as_i64) {
                line["discountCents"] = (-d).into();
            }
        }
        r["irpfRateBps"] = 1500.into();
        r
    };
    let credited = made(&t.0, &mirror).1.totals();
    assert_eq!((credited.total_cents, credited.irpf_cents, credited.payable_cents), (-31_454, -4_050, -27_404));
}

#[test]
fn a_request_makes_one_invoice_however_often_it_is_repeated() {
    let t = Temp::new("issue-repeat");
    let first = try_issue(&t.0, &order("a"), NOW).unwrap();
    // The next day too: what the request left out was filled in once.
    let again = try_issue(&t.0, &order("a"), NOW + 90_000).unwrap();
    assert_eq!((again.record.number, again.record.xml), (first.record.number.clone(), first.record.xml));
    assert_eq!(again.record.issue_date, "2026-12-29");
    let mut changed = order("a");
    changed["lines"][0]["unitPriceCents"] = 1.into();
    assert_eq!(try_issue(&t.0, &changed, NOW).unwrap_err().code, "request_changed");
    // An id that «seal» used is not an id of «issue».
    issue(&t.0, "X-1");
    assert_eq!(try_issue(&t.0, &order("X-1"), NOW).unwrap_err().code, "request_changed");
    assert_eq!(count(&t.0), 2);
}

#[test]
fn several_programs_at_once_get_consecutive_numbers() {
    let t = Temp::new("issue-parallel");
    std::thread::scope(|s| {
        for n in 0..6 {
            let dir = &t.0;
            s.spawn(move || (0..5).for_each(|i| drop(number(dir, &order(&format!("{n}-{i}"))))));
        }
    });
    let mut numbers: Vec<_> = Journal::open(&t.0).unwrap().entries.into_iter().map(|e| e.record.number).collect();
    numbers.sort();
    assert_eq!(numbers, (1..=30).map(|n| format!("F2026-{n:04}")).collect::<Vec<_>>());
}

#[test]
fn an_interruption_at_any_step_neither_burns_nor_doubles_a_number() {
    let t = Temp::new("issue-cut");
    let dir = t.0.join("test");
    number(&dir, &order("a"));
    let journal = dir.join("journal.jsonl");
    let before = fs::read(&journal).unwrap();
    number(&dir, &order("b"));
    let after = fs::read(&journal).unwrap();
    // While the record is being written: it was never acknowledged, so its number is free.
    for cut in (before.len()..after.len()).step_by(211).chain([after.len() - 1]) {
        fs::write(&journal, &after[..cut]).unwrap();
        assert_eq!(count(&dir), 1, "cut at {cut}");
        assert_eq!(number(&dir, &order("b")), "F2026-0002");
        assert_eq!(seal::verify(&Journal::open(&dir).unwrap()), []);
    }
    // After the record and before the document, or half-way through the document.
    let (entry, document) = made(&dir, &order("b"));
    let file = document_file(&t.0, Env::Test, &entry, &document).unwrap();
    let written = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    fs::write(file.with_extension("pdf.1.tmp"), &written[..100]).unwrap();
    let (entry, document) = made(&dir, &order("b"));
    assert_eq!(document_file(&t.0, Env::Test, &entry, &document).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), written, "the same line of the journal gives the same file");
    // After sending, before the answer.
    send(&dir, &Pretend::fails(Class::Network, "no_answer"), NOW).unwrap_err();
    assert_eq!(number(&dir, &order("b")), "F2026-0002");
    assert_eq!(status(&dir, 1), Status::Unknown);
    assert_eq!(number(&dir, &order("c")), "F2026-0003");
    send(&dir, &Pretend::says(OK), NOW + 100).unwrap();
    assert_eq!(count(&dir), 3);
    assert_eq!(status(&dir, 2), Status::Accepted);
}

#[test]
fn what_is_missing_leaves_no_trace() {
    let t = Temp::new("issue-wrong");
    let with = |path: &str, value: Value| {
        let mut request = order("a");
        request.pointer_mut(path).map(|v| *v = value).unwrap();
        try_issue(&t.0, &request, NOW).unwrap_err().code
    };
    assert_eq!(with("/customer/address", Value::Null), "customer.address");
    assert_eq!(with("/customer", Value::Null), "customer");
    assert_eq!(with("/customer/nif", "89890002A".into()), "nif");
    assert_eq!(with("/lines/0/rateBps", Value::Null), "rateBps");
    assert_eq!(with("/lines/0/description", "漢".into()), "lines.description");
    assert_eq!(with("/lines", json!([])), "lines");
    let mut request = order("a");
    request["lines"][0]["quantity"] = json!(1.5);
    assert_eq!(try_issue(&t.0, &request, NOW).unwrap_err().code, "quantity", "no fractions in binary");
    let request: IssueRequest = serde_json::from_value(order("a")).unwrap();
    let no_address = run(&mut Journal::open(&t.0).unwrap(), &config(), None, &request, false, NOW).unwrap_err();
    assert_eq!((no_address.class, no_address.code), (Class::Setup, "no_issuer_address"));
    let mut real = order("a");
    real["environment"] = "production".into();
    assert_eq!(try_issue(&t.0, &real, NOW).unwrap_err().code, "not_live");
    // The preview says what would happen.
    let previewed = preview(&Journal::open(&t.0).unwrap(), &config(), Some(ADDRESS), &request, NOW).unwrap();
    assert_eq!((previewed.invoice.number.as_str(), previewed.totals().total_cents), ("F2026-0001", 12_100));
    assert_eq!(count(&t.0), 0);
}

#[test]
fn a_corrective_invoice_names_what_it_corrects() {
    let t = Temp::new("issue-credit");
    number(&t.0, &order("a"));
    number(&t.0, &simple("b"));
    let (entry, _) = made(&t.0, &credit("c", "F2026-0001", "R1"));
    for part in ["<sf:TipoFactura>R1</sf:TipoFactura>", "<sf:TipoRectificativa>I</sf:TipoRectificativa>", "F2026-0001", "-121.00"]
    {
        assert!(entry.record.xml.contains(part), "{part}");
    }
    assert_eq!(try_issue(&t.0, &credit("d", "S2026-0001", "R1"), NOW).unwrap_err().code, "corrects.reason");
    let mut r5 = simple("e");
    r5["corrects"] = json!({ "number": "S2026-0001", "reason": "R5", "explanation": "Devolución" });
    r5["lines"][0]["unitPriceCents"] = (-150).into();
    assert!(try_issue(&t.0, &r5, NOW).unwrap().record.xml.contains("<sf:TipoFactura>R5</sf:TipoFactura>"));
    // One issued elsewhere needs its date.
    assert_eq!(try_issue(&t.0, &credit("f", "OLD-1", "R4"), NOW).unwrap_err().code, "corrects");
    let mut old = credit("f", "OLD-1", "R4");
    old["corrects"]["issueDate"] = "2026-11-30".into();
    assert!(try_issue(&t.0, &old, NOW).unwrap().record.xml.contains("30-11-2026"));
    cancel(&t.0, "F2026-0001", "x").unwrap_err();
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    cancel(&t.0, "F2026-0001", "x").unwrap();
    assert_eq!(try_issue(&t.0, &credit("g", "F2026-0001", "R1"), NOW).unwrap_err().code, "cancelled");
}

/// Review of 30 December: the record gave the day of the correction as that of the operation, and nothing was said.
#[test]
fn a_correction_keeps_the_day_of_the_operation() {
    let t = Temp::new("operation-day");
    let mut first = order("a");
    first["operationDate"] = "2026-11-01".into();
    number(&t.0, &first);
    number(&t.0, &order("b"));
    let day = |e: &Entry| e.record.xml.split("<sf:FechaOperacion>").nth(1).map(|x| x.split('<').next().unwrap().to_owned());
    let warned = |d: &Document| said(&d.warnings, "la de F2026-0001 es 2026-11-01");
    let later = NOW + 86_400;
    let (entry, document) = made_at(&t.0, &credit("c", "F2026-0001", "R1"), later);
    assert_eq!((day(&entry).as_deref(), warned(&document)), (Some("01-11-2026"), false), "{:?}", document.warnings);
    // An invoice of the day before, whose record gives no other day.
    assert_eq!(day(&made_at(&t.0, &credit("d", "F2026-0002", "R1"), later).0).as_deref(), Some("29-12-2026"));
    // The correction of a correction.
    assert_eq!(day(&made_at(&t.0, &credit("e", &entry.record.number, "R4"), later).0).as_deref(), Some("01-11-2026"));
    // Another day is the person's to give, and is told.
    let mut other = credit("f", "F2026-0001", "R1");
    other["operationDate"] = "2026-11-02".into();
    let (entry, document) = made_at(&t.0, &other, later);
    assert_eq!((day(&entry).as_deref(), warned(&document)), (Some("02-11-2026"), true));
    // Of an invoice of elsewhere the program knows only the date that it is given.
    let mut old = credit("g", "OLD-1", "R1");
    old["corrects"]["issueDate"] = "2026-10-05".into();
    let (entry, document) = made_at(&t.0, &old, later);
    assert_eq!(day(&entry).as_deref(), Some("05-10-2026"));
    assert!(said(&document.warnings, "«operationDate»"));

    // A program that prints its own is told the same, and the day that the invoice has is not questioned.
    let mut own = made_at(&t.0, &credit("c", "F2026-0001", "R1"), later).1.invoice;
    let doubts = |own: &crate::input::Invoice| crate::issue::operation_doubts(&Journal::open(&t.0).unwrap(), own);
    assert_eq!(doubts(&own), None);
    own.operation_date = None;
    assert!(doubts(&own).unwrap().contains("2026-11-01"));
}

/// Review of 30 December, and example 3 of the AEAT's FAQ on billing procedures: 1000 + 210 that were not paid.
#[test]
fn an_unpaid_invoice_lowers_the_tax_alone() {
    let t = Temp::new("unpaid");
    let mut sold = order("a");
    sold["lines"][0]["unitPriceCents"] = 100_100.into();
    let book = json!({ "description": "Libro", "unitPriceCents": 1000, "rateBps": 400 });
    sold["lines"].as_array_mut().unwrap().push(book);
    number(&t.0, &sold);
    let mut unpaid = credit("b", "F2026-0001", "R3");
    unpaid["lines"][0]["unpaidBaseCents"] = 100_000.into();
    let (entry, document) = made(&t.0, &unpaid);
    let xml = &entry.record.xml;
    for part in [
        "<sf:TipoFactura>R3</sf:TipoFactura>",
        "<sf:TipoRectificativa>I</sf:TipoRectificativa>",
        "<sf:BaseImponibleOimporteNoSujeto>0.00</sf:BaseImponibleOimporteNoSujeto>",
        "<sf:CuotaRepercutida>-210.00</sf:CuotaRepercutida>",
        "<sf:CuotaTotal>-210.00</sf:CuotaTotal>",
        "<sf:ImporteTotal>-210.00</sf:ImporteTotal>",
    ] {
        assert!(xml.contains(part), "{part} in {xml}");
    }
    assert!(said(&document.warnings, "80.Cuatro"), "{:?}", document.warnings);
    let text = text_of(&paper(&t, &unpaid, Env::Production).0);
    assert!(text.contains("se rebaja solo la cuota de IVA de lo no cobrado, sobre una base de 1.000,00 € al 21 %."), "{text}");

    // Rounded once per rate, as in the invoice; and charged again when it is paid after all.
    let mut halves = credit("c", "F2026-0001", "R2");
    halves["lines"] = json!([
        { "description": "Sello", "unpaidBaseCents": 50, "rateBps": 2100 },
        { "description": "Sello", "unpaidBaseCents": 50, "rateBps": 2100 },
        { "description": "Libro", "unpaidBaseCents": 1000, "rateBps": 400 }
    ]);
    let totals = made(&t.0, &halves).1.totals();
    assert_eq!((totals.base_cents, totals.tax_cents, totals.total_cents), (0, -61, -61));
    let mut again = credit("d", "F2026-0001", "R3");
    again["lines"][0]["unpaidBaseCents"] = (-100_000).into();
    assert_eq!(made(&t.0, &again).1.totals().total_cents, 21_000);

    let refused = |reason: &str, line: Value| {
        let mut request = credit("e", "F2026-0001", reason);
        request["lines"][0] = line;
        try_issue(&t.0, &request, NOW).unwrap_err().code
    };
    for line in [
        json!({ "description": "A", "unitPriceCents": -100_000, "rateBps": 2100 }),
        json!({ "description": "A", "unitPriceCents": 0, "unpaidBaseCents": 100_000, "rateBps": 2100 }),
        json!({ "description": "A", "unpaidBaseCents": 100_000, "quantity": 2, "rateBps": 2100 }),
        json!({ "description": "A", "unpaidBaseCents": 100_000, "treatment": "E1" }),
        json!({ "description": "A", "unpaidBaseCents": 0, "rateBps": 2100 }),
    ] {
        assert_eq!(refused("R3", line.clone()), "lines.unpaidBaseCents", "{line}");
    }
    assert_eq!(refused("R1", json!({ "description": "A", "unpaidBaseCents": 1, "rateBps": 2100 })), "lines.unpaidBaseCents");
    assert_eq!(refused("R1", json!({ "description": "A", "rateBps": 2100 })), "lines.unitPriceCents");
    let mut withheld = credit("f", "F2026-0001", "R3");
    withheld["irpfRateBps"] = 1500.into();
    assert_eq!(try_issue(&t.0, &withheld, NOW).unwrap_err().code, "irpfRateBps");
}

#[test]
fn a_correction_that_is_not_like_its_invoice_is_told() {
    let t = Temp::new("unlike");
    let mut withheld = order("a");
    withheld["irpfRateBps"] = 1500.into();
    number(&t.0, &withheld);
    let mut same = credit("b", "F2026-0001", "R1");
    same["irpfRateBps"] = 1500.into();
    assert_eq!(made(&t.0, &same).1.warnings, Vec::<String>::new());
    let warnings = made(&t.0, &credit("c", "F2026-0001", "R1")).1.warnings;
    assert!(said(&warnings, "la lleva del 15 %; esta no lleva retención"), "{warnings:?}");
    let mut other = same.clone();
    (other["requestId"], other["customer"]["nif"]) = ("d".into(), "00000000T".into());
    let warnings = made(&t.0, &other).1.warnings;
    assert!(said(&warnings, "CLIENTE DE PRUEBA, 89890002E"), "{warnings:?}");
    // An exempt delivery within the EU asks for the customer's VAT number.
    let mut abroad = order("e");
    abroad["lines"] = json!([{ "description": "Libros", "unitPriceCents": 1000, "treatment": "E5" }]);
    abroad["customer"] = json!({ "name": "C", "address": "Paris", "foreign": { "country": "FR", "kind": "other", "id": "1" } });
    assert!(said(&made(&t.0, &abroad).1.warnings, "NIF-IVA"));
}

/// Review of 30 December: a test invoice made with «do not send» left with the first rehearsal.
#[test]
fn a_test_invoice_that_is_to_stay_never_leaves() {
    let t = Temp::new("local");
    let keep = |env: Env| {
        let mut journal = Journal::open(&t.0).unwrap();
        seal::keep_here(&mut journal, env, |e| e.record.document.is_some(), NOW).unwrap();
    };
    number(&t.0, &order("a"));
    // A real one always leaves.
    keep(Env::Production);
    assert_eq!(status(&t.0, 0), Status::Queued);
    keep(Env::Test);
    assert_eq!(status(&t.0, 0), Status::Local);
    assert_eq!(send(&t.0, &Pretend::says(OK), NOW).unwrap(), Turn::Idle);
    // Its cancellation stays too, and nothing is awaited for it.
    cancel(&t.0, "F2026-0001", "x").unwrap();
    assert_eq!(status(&t.0, 1), Status::Local);
    assert_eq!(cancel(&t.0, "F2026-0001", "y").unwrap_err().code, "cancelled");
    assert_eq!(try_issue(&t.0, &credit("b", "F2026-0001", "R1"), NOW).unwrap_err().code, "cancelled");

    // The next one leaves alone, and is chained to what stayed.
    number(&t.0, &order("c"));
    let aeat = Pretend::says(OK);
    send(&t.0, &aeat, NOW).unwrap();
    let body = aeat.seen.borrow()[0].clone();
    assert_eq!(body.matches("<lr:RegistroFactura>").count(), 1);
    assert!(body.contains("F2026-0002") && !body.contains("CLIENTE DE PRUEBA</sf:NombreRazon><sf:NIF>0"));
    assert_eq!(status(&t.0, 2), Status::Accepted);
    keep(Env::Test);
    assert_eq!([0, 1, 2].map(|seq| status(&t.0, seq)), [Status::Local, Status::Local, Status::Accepted]);
    assert_eq!(seal::verify(&Journal::open(&t.0).unwrap()), []);
    // What has left cannot be said to have stayed.
    let event = crate::journal::Event::KeptHere { at: NOW, records: vec![2] };
    assert_eq!(Journal::open(&t.0).unwrap().append(event).unwrap_err().code, "journal_broken");
}

/// Release review of 31 December: a power cut between the record and the line that kept it here left it in the queue.
#[test]
fn a_test_invoice_that_is_to_stay_is_one_line_of_the_journal() {
    let t = Temp::new("local-at-once");
    let stays = |request: &Value| {
        let request: IssueRequest = serde_json::from_value(request.clone()).unwrap();
        run(&mut Journal::open(&t.0).unwrap(), &config(), Some(ADDRESS), &request, true, NOW).unwrap()
    };
    let lines = || std::fs::read_to_string(t.0.join("journal.jsonl")).unwrap().lines().count();
    assert_eq!((stays(&order("a")).status, lines()), (Status::Local, 1));
    cancel(&t.0, "F2026-0001", "x").unwrap();
    assert_eq!((status(&t.0, 1), lines()), (Status::Local, 2));
    assert_eq!(send(&t.0, &Pretend::says(OK), NOW).unwrap(), Turn::Idle);
}

/// Review of 30 December: twelve times the same request at once, and ten answered that the PDF could not be written.
#[test]
fn the_same_request_many_times_at_once_writes_its_files() {
    let t = Temp::new("same-at-once");
    let dir = t.0.join("test");
    let made_files = || {
        let (entry, document) = made(&dir, &order("a"));
        crate::files::handed(&t.0, Env::Test, &entry, &document).unwrap();
        document_file(&t.0, Env::Test, &entry, &document).unwrap()
    };
    let at_once = || {
        std::thread::scope(|s| {
            let all: Vec<_> = (0..12).map(|_| s.spawn(made_files)).collect();
            all.into_iter().map(|one| one.join().unwrap()).collect::<Vec<_>>()
        })
    };
    let files = at_once();
    let written = fs::read(&files[0]).unwrap();
    assert!(written.starts_with(b"%PDF") && files.iter().all(|f| *f == files[0]));
    // The same when something else is in its place and has to be put aside.
    fs::write(&files[0], "other").unwrap();
    at_once();
    assert_eq!(fs::read(&files[0]).unwrap(), written);
    let left: Vec<_> = fs::read_dir(files[0].parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(left.iter().all(|name| Path::new(name).extension().is_none_or(|e| e != "new")), "{left:?}");
}

/// The document of a request, rendered for the given environment.
fn paper(t: &Temp, request: &Value, env: Env) -> (std::path::PathBuf, String) {
    let (entry, document) = made(&t.0, request);
    let url = entry.record.qr_url.unwrap();
    let file = t.0.join("invoice.pdf");
    fs::write(&file, pdf::render(&document, &url, env, None, &Fonts::default()).unwrap()).unwrap();
    (file, url)
}

/// Runs a tool of poppler and gives what it wrote.
fn poppler(tool: &str, args: &[&str]) -> Vec<u8> {
    let out = Command::new(tool).args(args).output().unwrap_or_else(|e| panic!("{tool} (poppler) is needed: {e}"));
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

/// With its lines joined, so that where a paragraph wraps does not matter.
fn text_of(file: &Path) -> String {
    let text = String::from_utf8(poppler("pdftotext", &["-enc", "UTF-8", "-raw", file.to_str().unwrap(), "-"])).unwrap();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_text_of_the_invoice_can_be_read_back() {
    let t = Temp::new("issue-text");
    let mut request = order("a");
    request["lines"][0]["description"] = "Señalética, año próximo: ¿cuánto? 1.000 € — Ça, Żółć, Ελλάδα, Счёт".into();
    request["lines"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "description": "Exportación", "unitPriceCents": 123_456_789, "treatment": "E2" }));
    request["irpfRateBps"] = 700.into();
    request["notes"] = json!(["IBAN de prueba"]);
    let (file, _) = paper(&t, &request, Env::Test);
    let text = text_of(&file);
    for part in [
        "QR tributario:",
        "VERI*FACTU",
        "FACTURA DE PRUEBA",
        "N.º F2026-0001",
        "29/12/2026",
        "EMISOR & PRUEBA",
        "NIF 89890001K",
        ADDRESS,
        "CLIENTE DE PRUEBA",
        "89890002E",
        "Señalética, año próximo: ¿cuánto? 1.000 €",
        "Żółć, Ελλάδα, Счёт",
        "1.234.567,89 €",
        "Operación exenta de IVA (art. 21",
        "IVA 21 %",
        "Retención IRPF 7 %",
        "Total a pagar",
        "IBAN de prueba",
    ] {
        assert!(text.contains(part), "missing «{part}» in:\n{text}");
    }
    let (file, _) = paper(&t, &request, Env::Production);
    assert!(!text_of(&file).contains("PRUEBA —"), "a real invoice has no test mark");
}

#[test]
fn the_mentions_and_titles_follow_the_kind() {
    let t = Temp::new("issue-mentions");
    let mut reverse = order("a");
    reverse["customer"] = json!({
        "name": "Client GmbH", "address": "Teststr. 1, 10115 Berlin",
        "foreign": { "country": "DE", "kind": "vat", "id": "DE000000000" }
    });
    reverse["lines"] = json!([{ "description": "Consulting", "unitPriceCents": 100, "treatment": "N2" }]);
    let text = text_of(&paper(&t, &reverse, Env::Test).0);
    assert!(text.contains("Inversión del sujeto pasivo") && text.contains("NIF-IVA DE000000000 (DE)"), "{text}");
    let text = text_of(&paper(&t, &simple("b"), Env::Test).0);
    assert!(text.contains("FACTURA SIMPLIFICADA") && !text.contains("CLIENTE"), "{text}");
    let text = text_of(&paper(&t, &credit("c", "F2026-0001", "R1"), Env::Test).0);
    for part in ["FACTURA RECTIFICATIVA", "Rectifica la factura F2026-0001, de fecha 29/12/2026", "Devolución", "-121,00 €"] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn the_qr_code_of_the_page_reads_back_at_its_legal_size() {
    let t = Temp::new("issue-qr");
    let mut request = order("a");
    // The longest number that the program takes makes the densest code.
    request["number"] = format!("{}0001", "Z".repeat(56)).into();
    for request in [order("b"), request] {
        let (file, url) = paper(&t, &request, Env::Test);
        let prefix = t.0.join("page");
        poppler("pdftoppm", &["-gray", "-r", "150", "-singlefile", file.to_str().unwrap(), prefix.to_str().unwrap()]);
        let image = fs::read(prefix.with_extension("pgm")).unwrap();
        // «P5», width and height, 255, and then one byte per pixel.
        let header: Vec<&[u8]> = image.splitn(4, |b| *b == b'\n').collect();
        let size: Vec<usize> = std::str::from_utf8(header[1]).unwrap().split(' ').map(|n| n.parse().unwrap()).collect();
        let pixels = header[3];
        let mut picture = rqrr::PreparedImage::prepare_from_greyscale(size[0], size[1], |x, y| pixels[y * size[0] + x]);
        let grids = picture.detect_grids();
        assert_eq!(grids.len(), 1);
        let (meta, content) = grids[0].decode().unwrap();
        assert_eq!(content, url);
        assert_eq!(meta.ecc_level, 0, "level M");
        let width = f64::from(grids[0].bounds[1].x - grids[0].bounds[0].x) / 150.0 * 25.4;
        assert!((30.0..=40.0).contains(&width), "{width} mm");
        // Two millimetres of white all around (section 3 of the AEAT's document on the QR code), and its texts beyond them.
        let (from, to, zone) = (grids[0].bounds[0], grids[0].bounds[2], 12);
        let inside = |v: usize, a: i32, b: i32, by: i32| (a - by..=b + by).contains(&i32::try_from(v).unwrap());
        let around = (0..size[0] * size[1]).map(|i| (i % size[0], i / size[0], pixels[i])).filter(|(x, y, _)| {
            inside(*x, from.x, to.x, zone)
                && inside(*y, from.y, to.y, zone)
                && !(inside(*x, from.x, to.x, 1) && inside(*y, from.y, to.y, 1))
        });
        assert!(around.into_iter().all(|(_, _, shade)| shade > 250), "something is drawn too near the code");
        let words = String::from_utf8(poppler("pdftotext", &["-bbox", file.to_str().unwrap(), "-"])).unwrap();
        let edge = |word: &str, side: &str| -> f64 {
            let line = words.lines().find(|l| l.contains(word)).unwrap();
            line.split(&format!("{side}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap() / 72.0 * 150.0
        };
        assert!(edge(">tributario:<", "yMax") < f64::from(from.y), "«QR tributario:» goes above the code");
        assert!(edge(">VERI*FACTU<", "yMin") > f64::from(to.y), "«VERI*FACTU» goes below the code");
    }
}

#[test]
fn a_long_invoice_takes_more_pages_and_one_code() {
    let t = Temp::new("issue-long");
    let mut request = order("a");
    let line =
        |i: i32| json!({ "description": format!("Trabajo número {i} ").repeat(12), "unitPriceCents": 100, "rateBps": 2100 });
    request["lines"] = (1..=100).map(line).collect();
    request["notes"] = json!(["y".repeat(500)]);
    let (file, _) = paper(&t, &request, Env::Test);
    let text = text_of(&file);
    assert!(text.contains("Trabajo número 100"));
    assert_eq!(text.matches("QR tributario:").count(), 1);
    assert!(text.contains("página 1 de") && text.contains("página 2 de"));
}

#[test]
fn the_examples_of_the_contracts_work() {
    let t = Temp::new("examples");
    let contracts = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts");
    let example = |name: &str| -> Value { serde_json::from_slice(&fs::read(format!("{contracts}/{name}")).unwrap()).unwrap() };
    let examples = [
        ("issue.example.json", "F2026-0001"),
        ("issue-simplified.example.json", "S2026-0001"),
        ("issue-credit-note.example.json", "R2026-0001"),
        ("issue-unpaid.example.json", "R2026-0002"),
    ];
    for (name, given) in examples {
        assert_eq!(number(&t.0, &example(name)), given, "{name}");
    }
    assert!(seal_at(&t.0, example("seal.example.json"), NOW).is_ok());
}

/// Review finding 2: a record corrected to 242 € was accepted while the paper and its QR said 121 €.
#[test]
fn a_record_correction_cannot_change_what_the_paper_says() {
    let t = Temp::new("paper");
    let (entry, document) = made(&t.0, &order("a"));
    send(&t.0, &Pretend::says(REJECTED), NOW).unwrap();
    let again = |change: &dyn Fn(&mut Value)| {
        let mut invoice = serde_json::to_value(&document.invoice).unwrap();
        change(&mut invoice);
        let request = json!({ "requestId": "a-2", "environment": "test", "correctsRecord": true, "invoice": invoice });
        seal_at(&t.0, request, NOW + 100)
    };
    let changes: [&dyn Fn(&mut Value); 4] = [
        &|i| {
            i["lines"][0]["baseCents"] = 20_000.into();
            i["lines"][0]["taxCents"] = 4200.into();
            i["totalCents"] = 24_200.into();
        },
        &|i| i["recipient"]["name"] = "OTRO CLIENTE".into(),
        &|i| i["recipient"]["nif"] = "00000000T".into(),
        &|i| i["operationDate"] = "2026-12-01".into(),
    ];
    for change in changes {
        let refused = again(change).unwrap_err();
        assert_eq!(refused.code, "on_the_invoice");
        assert!(refused.message.contains("art. 15") && refused.message.contains("rectificativa"), "{}", refused.message);
    }
    // What only the record says can be corrected, and the paper and the record still agree.
    let corrected = again(&|i| i["description"] = "Consultoría de diciembre".into()).unwrap();
    assert_eq!(corrected.record.qr_url, entry.record.qr_url);
}

/// Review finding 2: a cancellation that the AEAT had not answered was shown as done.
#[test]
fn an_invoice_is_cancelled_only_when_the_aeat_says_so() {
    let t = Temp::new("cancelling");
    config().save(&t.0).unwrap();
    let dir = t.0.join("test");
    let number = number(&dir, &order("a"));
    send(&dir, &Pretend::says(OK), NOW).unwrap();
    let state = || {
        let told = crate::show(&t.0, Env::Test, &number).unwrap();
        (told["cancelled"].as_bool(), told["cancelling"].as_bool())
    };
    assert_eq!(state(), (Some(false), Some(false)));
    cancel(&dir, &number, "x").unwrap();
    assert_eq!(state(), (Some(false), Some(true)));
    send(&dir, &Pretend::says(REJECTED), NOW + 100).unwrap();
    assert_eq!(state(), (Some(false), Some(false)));
    cancel(&dir, &number, "y").unwrap();
    send(&dir, &Pretend::says(OK), NOW + 200).unwrap();
    assert_eq!(state(), (Some(true), Some(false)));
}

/// Review finding 2: whatever file had the name was taken for the invoice.
#[test]
fn a_file_that_is_not_this_invoice_is_not_reused() {
    let t = Temp::new("stale");
    let (entry, document) = made(&t.0.join("test"), &order("a"));
    let file = document_file(&t.0, Env::Test, &entry, &document).unwrap();
    let right = fs::read(&file).unwrap();
    fs::write(&file, b"another invoice").unwrap();
    assert_eq!(document_file(&t.0, Env::Test, &entry, &document).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), right);
    // What was there is put aside, not destroyed.
    let aside = fs::read_dir(file.parent().unwrap().join("replaced")).unwrap().next().unwrap().unwrap().path();
    assert_eq!(fs::read(aside).unwrap(), b"another invoice");
}

/// Review finding 3: a corrective invoice of itself, of a later one, or towards whom the AEAT does not take.
#[test]
fn the_aeat_and_the_law_refuse_what_they_say_they_refuse() {
    let t = Temp::new("refused-by-source");
    made(&t.0, &order("a"));
    let refused = |request: Value| {
        let e = try_issue(&t.0, &request, NOW).unwrap_err();
        assert_eq!((e.class, count(&t.0)), (Class::InvalidInput, 1), "{}", e.message);
        e.message
    };
    let mut itself = credit("b", "CR-1", "R1");
    itself["number"] = "CR-1".into();
    itself["corrects"]["issueDate"] = "2026-12-29".into();
    assert!(refused(itself).contains("art. 15.4"));
    let mut later = credit("c", "OLD-1", "R1");
    later["corrects"]["issueDate"] = "2029-01-01".into();
    assert!(refused(later).contains("art. 15.4"));
    let passport = json!({ "country": "FR", "kind": "passport", "id": "X123" });
    for (reason, code) in [("R2", "1192"), ("R3", "1191")] {
        let mut request = credit("d", "F2026-0001", reason);
        request["customer"].as_object_mut().unwrap().remove("nif");
        request["customer"]["foreign"] = passport.clone();
        assert!(refused(request).contains(code), "{reason}");
    }
    let mut own = order("e");
    own["customer"]["nif"] = "89890001K".into();
    assert!(refused(own).contains("1193"));
}

/// Review finding 3: a simplified invoice of 3001 euros passed with a warning.
#[test]
fn a_simplified_invoice_stops_at_the_limits_of_art_4() {
    let t = Temp::new("simplified-limit");
    let sale = |id: &str, cents: i64, activity: Option<&str>| {
        let mut request = simple(id);
        request["lines"] = json!([{ "description": "Venta", "unitPriceCents": cents, "treatment": "E1" }]);
        if let Some(activity) = activity {
            request["simplifiedActivity"] = activity.into();
        }
        try_issue(&t.0, &request, NOW)
    };
    assert!(sale("a", 40_000, None).is_ok());
    assert!(sale("b", 40_001, None).unwrap_err().message.contains("art. 4"));
    assert!(sale("c", 300_000, Some("e")).is_ok());
    assert!(sale("d", 300_001, Some("e")).unwrap_err().message.contains("art. 4.2"));
    assert!(sale("f", 50_000, Some("z")).is_err());
    assert_eq!(count(&t.0), 2);
}

/// Review finding 4: numbers given by hand jumped, repeated a number in another shape, or had no number at all.
#[test]
fn a_number_given_by_hand_is_the_next_of_its_series() {
    let t = Temp::new("by-hand");
    let given = |id: &str, number: &str| {
        let mut request = order(id);
        request["number"] = number.into();
        try_issue(&t.0, &request, NOW).map(|e| e.record.number)
    };
    // An empty series starts wherever the issuer had got to elsewhere.
    assert_eq!(given("a", "F2026-0017").unwrap(), "F2026-0017");
    for wrong in ["F2026-0019", "F2026-0016", "F2026-9"] {
        let e = given("b", wrong).unwrap_err();
        assert!(e.message.contains("art. 6.1.a") && e.message.contains("18"), "{wrong}: {}", e.message);
    }
    assert_eq!(given("c", "F2026-0018").unwrap(), "F2026-0018");
    assert!(given("d", "../test/ABC").unwrap_err().message.contains("art. 6.1.a"));
    assert_eq!(count(&t.0), 2);
}

/// Review finding 4: complete and simplified corrective invoices shared one series.
#[test]
fn simplified_corrections_have_a_series_of_their_own() {
    let t = Temp::new("four-series");
    made(&t.0, &order("a"));
    made(&t.0, &simple("b"));
    let mut of_simple = simple("c");
    of_simple["corrects"] = json!({ "number": "S2026-0001", "reason": "R5", "explanation": "Devolución" });
    of_simple["lines"][0]["unitPriceCents"] = (-150).into();
    assert_eq!(number(&t.0, &credit("d", "F2026-0001", "R1")), "R2026-0001");
    assert_eq!(number(&t.0, &of_simple), "RS2026-0001");
    let mut shared = of_simple.clone();
    shared["requestId"] = "e".into();
    shared["series"] = "R2026-".into();
    let refused = try_issue(&t.0, &shared, NOW).unwrap_err();
    assert!(refused.message.contains("art. 7.1.a"), "{}", refused.message);
}

/// Review finding 4: with the clock set back, a December invoice carried a January time.
#[test]
fn nothing_is_sealed_before_the_time_of_the_last_record() {
    let t = Temp::new("clock-back");
    let new_year = 1_798_758_010; // 2027-01-01 00:00:10 in Madrid.
    try_issue(&t.0, &order("a"), new_year).unwrap();
    let back = try_issue(&t.0, &order("b"), new_year - 3600).unwrap_err();
    assert_eq!((back.code, count(&t.0)), ("clock", 1));
    assert!(back.message.contains("salvaguarda"), "{}", back.message);
    // Within a minute, the date follows the time of the record, not the clock that lags.
    let (entry, _) = made_at(&t.0, &order("c"), new_year - 20);
    assert_eq!((entry.record.sealed_at, entry.record.issue_date.as_str()), (new_year, "2027-01-01"));
}

fn made_at(dir: &Path, request: &Value, now: i64) -> (Entry, Document) {
    let entry = try_issue(dir, request, now).unwrap();
    let document = Document::load(&entry).unwrap().unwrap();
    (entry, document)
}

/// A place on the page in thousandths of a point.
fn milli(points: &str) -> i64 {
    let (whole, rest) = points.split_once('.').unwrap_or((points, ""));
    format!("{whole}{rest:0<3.3}").parse().unwrap()
}

/// The words of each page with their boxes, from the top left: left, top, right, bottom.
fn words(file: &Path) -> Vec<Vec<([i64; 4], String)>> {
    let out = poppler("pdftotext", &["-enc", "UTF-8", "-bbox", file.to_str().unwrap(), "-"]);
    let out = String::from_utf8(out).unwrap();
    let page = |page: &str| {
        let word = |word: &str| {
            let (at, rest) = word.split_once('>').unwrap();
            let edge = |name: &str| milli(at.split(&format!("{name}=\"")).nth(1).unwrap().split('"').next().unwrap());
            let text = rest.split("</word>").next().unwrap().to_owned();
            ([edge("xMin"), edge("yMin"), edge("xMax"), edge("yMax")], text)
        };
        page.split("<word ").skip(1).map(word).collect()
    };
    out.split("<page ").skip(1).map(page).collect()
}

/// Whether two boxes share more than a touch: half a point across and a point down.
fn crosses(a: [i64; 4], b: [i64; 4]) -> bool {
    let share = |from: usize, to: usize| a[to].min(b[to]).saturating_sub(a[from].max(b[from]));
    share(0, 2) > 500 && share(1, 3) > 1_000
}

/// Words that lie on one another, or outside the margins, or in the white around the QR code.
fn misplaced(page: &[([i64; 4], String)]) -> Vec<String> {
    let mut wrong = Vec::new();
    // The code is at most 102 points wide from the left margin, with 17 of white around, between its two texts.
    let code = page.iter().find(|w| w.1 == "tributario:").zip(page.iter().find(|w| w.1 == "VERI*FACTU"));
    for (i, (at, text)) in page.iter().enumerate() {
        if at[0] < 45_500 || at[2] > 549_500 {
            wrong.push(format!("outside the margins: {text} {at:?}"));
        }
        if let Some((above, below)) = code
            && !["QR", "tributario:", "VERI*FACTU"].contains(&text.as_str())
            && crosses(*at, [33_000, above.0[3], 169_000, below.0[1]])
        {
            wrong.push(format!("in the white of the code: {text} {at:?}"));
        }
        for (other, second) in page.iter().skip(i.saturating_add(1)) {
            if crosses(*at, *other) {
                wrong.push(format!("{text} {at:?} and {second} {other:?}"));
            }
        }
    }
    wrong
}

/// Review finding 5: a long number ran into the title and large amounts into the column of the tax.
#[test]
fn the_longest_number_and_the_largest_amounts_fit_on_the_page() {
    let t = Temp::new("issue-extreme");
    let mut request = order("a");
    request["number"] = format!("{}0001", "W".repeat(56)).into();
    request["operationDate"] = "2026-12-01".into();
    request["customer"]["name"] = "M".repeat(120).into();
    request["lines"] = json!([
        { "description": "W".repeat(300), "unitPriceCents": 4_000_000_000_i64, "rateBps": 2100 },
        { "description": "Descuento", "quantity": "999999.999", "unitPriceCents": 3_999,
          "discountCents": 3_000_000_000_i64, "rateBps": 400 },
        { "description": "Inversión", "unitPriceCents": 900_000_000, "treatment": "S2" }
    ]);
    request["irpfRateBps"] = 1500.into();
    let (entry, document) = made(&t.0, &request);
    let file = t.0.join("extreme.pdf");
    for env in [Env::Test, Env::Production] {
        fs::write(&file, pdf::render(&document, entry.record.qr_url.as_deref().unwrap(), env, None, &Fonts::default()).unwrap())
            .unwrap();
        for page in words(&file) {
            let wrong = misplaced(&page);
            assert!(wrong.is_empty(), "{env:?}: {wrong:#?}");
        }
        // Every amount is there whole, however small it had to be made.
        let said = text_of(&file);
        let totals = document.totals();
        for cents in [4_000_000_000, totals.total_cents, totals.payable_cents] {
            assert!(said.contains(&crate::content::euros(cents)), "{cents}: {said}");
        }
    }
}

/// The watermark lies under the text and does not mix into what a program copies from the page.
#[test]
fn the_watermark_is_not_part_of_the_text() {
    let t = Temp::new("issue-watermark");
    let (file, _) = paper(&t, &order("a"), Env::Test);
    let said = text_of(&file);
    assert_eq!((said.matches("VALIDEZ").count(), said.matches("PRUEBA —").count()), (1, 1), "{said}");
    assert!(!said.contains("PRUEBA ·"), "{said}");
}

/// Both weights draw the same characters: what passes the check of one is not lost in the other.
#[test]
fn both_weights_have_the_same_characters() {
    let has = |data: &[u8]| {
        let font = read_fonts::FontRef::new(data).unwrap();
        let cmap = read_fonts::TableProvider::cmap(&font).unwrap();
        (' '..='\u{2300}').filter(|c| cmap.map_codepoint(*c).is_some()).collect::<Vec<_>>()
    };
    let regular = has(include_bytes!("../../assets/NotoSans-subset.ttf"));
    assert_eq!(regular, has(include_bytes!("../../assets/NotoSans-SemiBold-subset.ttf")));
}

/// Sends the printed invoice again as a correction of its record, changed as told.
fn record_again(dir: &Path, document: &Document, id: &str, change: &dyn Fn(&mut Value)) -> Result<Entry, Fail> {
    let mut invoice = serde_json::to_value(&document.invoice).unwrap();
    change(&mut invoice);
    let request = json!({ "requestId": id, "environment": "test", "correctsRecord": true, "invoice": invoice });
    seal_at(dir, request, NOW + 100)
}

/// Review round 3: the request was compared, not the paper, so a date that prints nothing was refused.
#[test]
fn a_correction_is_judged_by_what_the_paper_would_say() {
    let t = Temp::new("same-paper");
    let (_, document) = made(&t.0, &order("a"));
    send(&t.0, &Pretend::says(REJECTED), NOW).unwrap();
    record_again(&t.0, &document, "a-2", &|i| i["operationDate"] = "2026-12-29".into()).unwrap();
}

/// Review round 3: after an accepted correction «show» offered the old data again.
#[test]
fn show_offers_the_data_in_force() {
    let t = Temp::new("in-force");
    config().save(&t.0).unwrap();
    let dir = t.0.join("test");
    let (entry, document) = made(&dir, &order("a"));
    send(&dir, &Pretend::says(OK), NOW).unwrap();
    record_again(&dir, &document, "a-2", &|i| i["description"] = "Consultoría <de> diciembre & más".into()).unwrap();
    send(&dir, &Pretend::says(OK), NOW + 100).unwrap();
    let told = crate::show(&t.0, Env::Test, &entry.record.number).unwrap();
    assert_eq!(told["sealRequest"]["invoice"]["description"], "Consultoría <de> diciembre & más");
    assert_eq!(told["mismatch"], Value::Null, "{told}");
    assert_eq!(crate::invoices(&t.0, Env::Test).unwrap()["invoices"].as_array().unwrap().len(), 1);
}

/// Changes the events of a journal as an earlier build could have written them, and chains the lines again.
fn rewrite(dir: &Path, change: &dyn Fn(usize, &mut Value)) {
    let file = dir.join("journal.jsonl");
    let mut previous = String::new();
    let mut out = String::new();
    for (n, line) in fs::read_to_string(&file).unwrap().lines().enumerate() {
        let mut stored: Value = serde_json::from_str(&line[65..]).unwrap();
        change(n, &mut stored);
        stored["prev"] = previous.clone().into();
        let json = stored.to_string();
        previous = crate::journal::sha256(json.as_bytes());
        writeln!(out, "{previous} {json}").unwrap();
    }
    fs::write(file, out).unwrap();
}

/// Review round 3: an earlier build let the record say 242 € for a paper of 121 €, and «show» gave it as fine.
#[test]
fn a_record_that_disagrees_with_the_paper_is_reported() {
    let t = Temp::new("mismatch");
    config().save(&t.0).unwrap();
    let dir = t.0.join("test");
    let (entry, document) = made(&dir, &order("a"));
    send(&dir, &Pretend::says(OK), NOW).unwrap();
    // The earlier build did not compare; without the document there is nothing to compare with.
    let kept = RefCell::new(Value::Null);
    rewrite(&dir, &|n, stored| {
        if n == 0 {
            *kept.borrow_mut() = stored["event"]["record"]["document"].take();
        }
    });
    record_again(&dir, &document, "a-2", &|i| {
        i["lines"][0]["baseCents"] = 20_000.into();
        i["lines"][0]["taxCents"] = 4200.into();
        i["totalCents"] = 24_200.into();
    })
    .unwrap();
    send(&dir, &Pretend::says(OK), NOW + 100).unwrap();
    rewrite(&dir, &|n, stored| {
        if n == 0 {
            stored["event"]["record"]["document"] = kept.borrow().clone();
        }
    });
    let told = crate::show(&t.0, Env::Test, &entry.record.number).unwrap();
    assert_eq!(told["mismatch"]["seq"], 1, "{told}");
    assert!(told["warnings"].to_string().contains("no dice lo mismo"), "{told}");
    // What is offered for «seal» is what the paper says.
    assert_eq!(told["sealRequest"]["invoice"]["totalCents"], 12_100);
}

/// Review round 3: a customer with a tax id that the AEAT does not have in its census could not be named (error 2001, and
/// errors 1126, 1191 and 1192 allow «no censado» for it).
#[test]
fn a_customer_outside_the_census_is_identified_as_07() {
    let t = Temp::new("census");
    let outside = |mut request: Value, country: &str| {
        let customer = request["customer"].as_object_mut().unwrap();
        customer.remove("nif");
        customer.insert("foreign".into(), json!({ "country": country, "kind": "unregistered", "id": "00000000T" }));
        request
    };
    let (entry, document) = made(&t.0, &outside(order("a"), "ES"));
    let xml = &entry.record.xml;
    assert!(xml.contains("<sf:CodigoPais>ES</sf:CodigoPais><sf:IDType>07</sf:IDType>"), "{xml}");
    let file = t.0.join("invoice.pdf");
    fs::write(
        &file,
        pdf::render(&document, entry.record.qr_url.as_deref().unwrap(), Env::Test, None, &Fonts::default()).unwrap(),
    )
    .unwrap();
    let text = text_of(&file);
    assert!(text.contains("NIF 00000000T"), "{text}");
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    for reason in ["R2", "R3"] {
        let mut half = outside(credit(reason, "F2026-0001", reason), "ES");
        half["lines"][0]["unpaidBaseCents"] = 5_000.into();
        made(&t.0, &half);
    }
    assert_eq!(try_issue(&t.0, &outside(order("b"), "FR"), NOW).unwrap_err().code, "recipient");
}

fn said(warnings: &[String], article: &str) -> bool {
    warnings.iter().any(|w| w.contains(article))
}

/// Review round 3: what arts. 2.3 and 4.4 keep out of a simplified invoice passed without a word.
#[test]
fn a_simplified_invoice_that_art_4_4_may_exclude_is_refused_or_told() {
    let t = Temp::new("art-4-4");
    let lines = |treatment: &str| json!([{ "description": "Diseño", "unitPriceCents": 10_000, "treatment": treatment }]);
    let mut named = order("a");
    named["simplified"] = true.into();
    assert_eq!(try_issue(&t.0, &named, NOW).unwrap_err().code, "customer");
    // Without a customer the program cannot know: it says what to look at.
    let mut unknown = simple("b");
    unknown["lines"] = lines("N2");
    let warnings = made(&t.0, &unknown).1.warnings;
    assert!(said(&warnings, "4.4"), "{warnings:?}");
    let mut intra = simple("c");
    intra["lines"] = lines("E5");
    let refused = try_issue(&t.0, &intra, NOW).unwrap_err();
    assert!(refused.message.contains("4.4"), "{}", refused.message);
}

/// Review round 3: a simplified invoice of minus 4,000 euros that corrects nothing passed.
#[test]
fn a_negative_invoice_without_a_supply_is_a_corrective_one() {
    let t = Temp::new("negative");
    for mut request in [simple("a"), order("b")] {
        request["lines"][0]["unitPriceCents"] = (-400_000).into();
        let refused = try_issue(&t.0, &request, NOW).unwrap_err();
        assert!(refused.message.contains("art. 15") && refused.message.contains("rectificativa"), "{}", refused.message);
    }
    // Returns netted against a new supply are the case of art. 15.2.
    let mut netted = order("c");
    netted["lines"] = json!([
        { "description": "Botellas", "unitPriceCents": 1000, "rateBps": 2100 },
        { "description": "Envases devueltos", "unitPriceCents": -3000, "rateBps": 2100 },
    ]);
    let warnings = made(&t.0, &netted).1.warnings;
    assert!(said(&warnings, "15.2"), "{warnings:?}");
}

/// A program that numbers and prints by itself is told, not stopped.
#[test]
fn a_record_of_a_doubtful_simplified_invoice_carries_warnings() {
    let t = Temp::new("seal-doubts");
    config().save(&t.0).unwrap();
    let check = |treatment: &str, cents: i64| {
        let rate = (treatment == "S1").then_some(0);
        let tax = (treatment == "S1").then_some(0);
        let request = json!({
            "requestId": "x", "environment": "test",
            "invoice": {
                "issuerNif": "89890001K", "number": "U-1", "issueDate": "2026-12-29", "type": "F2", "description": "Venta",
                "lines": [{ "treatment": treatment, "baseCents": cents, "rateBps": rate, "taxCents": tax }],
                "totalCents": cents,
            },
        });
        let told = crate::check_record(&t.0, serde_json::from_value(request).unwrap()).unwrap();
        assert_eq!(told["valid"], true);
        told["warnings"].to_string()
    };
    assert!(check("S1", 300_100).contains("3.000"));
    assert!(check("S1", 40_001).contains("400"));
    assert!(check("N2", 400).contains("4.4"));
    assert!(check("S1", -400_000).contains("15"));
    assert_eq!(check("S1", 400), "[]");
}

pub(super) fn ordered(id: &str, series: Option<&str>, number: Option<&str>) -> Value {
    let mut request = order(id);
    for (field, value) in [("series", series), ("number", number)] {
        if let Some(value) = value {
            request[field] = value.into();
        }
    }
    request
}

/// Review round 3: B20250017 and B20260001 were taken for one series, and there was no way to say otherwise.
#[test]
fn a_series_may_be_named_and_may_end_in_a_digit() {
    let t = Temp::new("named-series");
    config().save(&t.0).unwrap();
    let dir = t.0.join("test");
    assert_eq!(number(&dir, &ordered("a", None, Some("B20250017"))), "B20250017");
    let refused = try_issue(&dir, &ordered("b", None, Some("B20260001")), NOW).unwrap_err();
    assert!(refused.code == "not_next" && refused.message.contains("«series»"), "{}", refused.message);
    assert_eq!(number(&dir, &ordered("c", Some("B2026"), Some("B20260001"))), "B20260001");
    // Once named, the series is recognised.
    assert_eq!(number(&dir, &ordered("d", None, Some("B20260002"))), "B20260002");
    assert_eq!(number(&dir, &ordered("e", Some("B2026"), None)), "B20260003");
    assert_eq!(number(&dir, &ordered("f", Some("B"), None)), "B20250018");
    assert_eq!(try_issue(&dir, &ordered("g", Some("C"), Some("D1")), NOW).unwrap_err().code, "number");
    let told = crate::invoices(&t.0, Env::Test).unwrap();
    let series: Vec<&str> = told["invoices"].as_array().unwrap().iter().map(|i| i["series"].as_str().unwrap()).collect();
    assert_eq!(series, ["B", "B2026", "B2026", "B2026", "B"]);
}

/// Review round 3: a number too long for the program was passed over and the series began again at 0001.
#[test]
fn a_series_never_starts_again_behind_the_back() {
    let t = Temp::new("restart");
    issue(&t.0, "Y-18446744073709551615");
    assert_eq!(number(&t.0, &ordered("a", Some("Y-"), None)), "Y-18446744073709551616");
    issue(&t.0, "2026-000017");
    assert_eq!(number(&t.0, &ordered("b", Some("2026-"), None)), "2026-000018");
    issue(&t.0, "A-0007-bis");
    let refused = try_issue(&t.0, &ordered("c", Some("A-"), None), NOW).unwrap_err();
    assert!(refused.message.contains("A-0007-bis") && refused.message.contains("«number»"), "{}", refused.message);
    // A new series beside others of the year is said aloud.
    let warnings = made(&t.0, &ordered("d", None, Some("18/2025"))).1.warnings;
    assert!(said(&warnings, "se abre la serie «18/»"), "{warnings:?}");
}

/// The invoices of another program are not seen here: the first of a series says so, the next ones do not.
#[test]
fn the_first_of_a_series_asks_about_other_programs() {
    let t = Temp::new("first-of-series");
    let told = |series: &str| opens(&Journal::open(&t.0).unwrap(), series, "F2026-0001");
    assert!(told("F2026-").unwrap().contains("no ve las facturas expedidas con otro"));
    let warnings = made(&t.0, &order("a")).1.warnings;
    assert!(!said(&warnings, "expedidas con otro"), "a test invoice need not ask: {warnings:?}");
    assert_eq!(told("F2026-"), None);
    assert!(told("X-").is_some());
}

/// Review round 3: art. 7.1.a only allows a series of their own for simplified corrective invoices; it does not ask for one.
#[test]
fn a_simplified_corrective_invoice_may_share_the_series_of_the_simplified_ones() {
    let t = Temp::new("shared");
    let first = number(&t.0, &simple("a"));
    let mut corrective = simple("b");
    corrective["series"] = "S2026-".into();
    corrective["lines"][0]["unitPriceCents"] = (-150).into();
    corrective["corrects"] = json!({ "number": first, "reason": "R5", "explanation": "Devolución" });
    let (entry, document) = made(&t.0, &corrective);
    assert_eq!(entry.record.number, "S2026-0002");
    assert!(said(&document.warnings, "7.1.a"), "{:?}", document.warnings);
}

/// Review round 3: the refusal of a slow clock cited articles that do not ask for it (art. 3 sets 7.f and 7.i aside).
#[test]
fn a_slow_clock_is_refused_as_this_program_s_own_safeguard() {
    let t = Temp::new("own-clock");
    issue(&t.0, "F-1");
    let refused = try_issue(&t.0, &order("a"), NOW - 600).unwrap_err();
    assert_eq!(refused.code, "clock");
    assert!(refused.message.contains("salvaguarda de este programa"), "{}", refused.message);
    assert!(!refused.message.contains("7."), "{}", refused.message);
}

/// The number that an invoice of this series would take now.
pub(super) fn upcoming(dir: &Path, series: &str, id: &str, now: i64) -> String {
    let request: IssueRequest = serde_json::from_value(ordered(id, Some(series), None)).unwrap();
    preview(&Journal::open(dir).unwrap(), &config(), Some(ADDRESS), &request, now).unwrap().invoice.number
}

fn cancel_at(dir: &Path, number: &str, id: &str, now: i64) -> Result<Entry, Fail> {
    let request = json!({ "requestId": id, "environment": "test", "number": number, "issueDate": "2026-12-29" });
    seal::cancel(&mut Journal::open(dir)?, &config(), serde_json::from_value(request)?, now)
}

/// Closing review: a rejected cancellation of «B20260017» moved the series «B» to «B20260018».
#[test]
fn a_cancellation_or_a_correction_moves_no_counter() {
    let t = Temp::new("counters");
    made(&t.0, &ordered("a", Some("B"), None));
    made(&t.0, &ordered("b", Some("B2026"), Some("B20260017")));
    assert_eq!(upcoming(&t.0, "B", "p1", NOW), "B0002");
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    cancel_at(&t.0, "B20260017", "c", NOW + 100).unwrap();
    send(&t.0, &Pretend::says(REJECTED), NOW + 100).unwrap();
    assert_eq!(upcoming(&t.0, "B", "p2", NOW + 200), "B0002");
    assert_eq!(upcoming(&t.0, "B2026", "p3", NOW + 200), "B20260018");
}

/// Issues, seals, sends, rejects, cancels and corrects at random in series whose numbers read into one another. The model is
/// one counter for each series, and nothing but a new invoice moves it.
#[test]
fn numbers_follow_a_simple_model_whatever_happens_to_invoices() {
    const SERIES: [&str; 3] = ["B", "B2026", "B2026-"];
    for seed in [1_u64, 7, 2026, 99_991] {
        let t = Temp::new(&format!("model-{seed}"));
        let mut dice = Dice(seed);
        let mut roll = |sides| dice.below(sides);
        let mut next = [1_u32; 3];
        // Every invoice made here, as the record of it was written.
        let mut invoices: Vec<Value> = Vec::new();
        let mut clock = NOW;
        for step in 0..70 {
            clock += 100;
            let entries = Journal::open(&t.0).unwrap().entries;
            match roll(7) {
                0 | 1 => {
                    let i = roll(3);
                    let entry = try_issue(&t.0, &ordered(&format!("i{step}"), Some(SERIES[i]), None), clock).unwrap();
                    assert_eq!(entry.record.number, format!("{}{:04}", SERIES[i], next[i]), "seed {seed}, step {step}");
                    invoices.push(serde_json::to_value(Document::load(&entry).unwrap().unwrap().invoice).unwrap());
                    next[i] += 1;
                }
                // The caller keeps the count itself and only seals.
                2 => {
                    let i = roll(3);
                    let number = format!("{}{:04}", SERIES[i], next[i]);
                    let mut request = invoice(&number);
                    request["requestId"] = format!("s{step}").into();
                    request["series"] = SERIES[i].into();
                    seal_at(&t.0, request.clone(), clock).unwrap();
                    invoices.push(request["invoice"].clone());
                    next[i] += 1;
                }
                3 | 4 => {
                    send(&t.0, &Pretend::says([OK, REJECTED][roll(2)]), clock).unwrap();
                }
                5 if !entries.is_empty() => {
                    let number = entries[roll(entries.len())].record.number.clone();
                    let done = cancel_at(&t.0, &number, &format!("c{step}"), clock);
                    assert!(done.map_or_else(|e| ["not_settled", "cancelled"].contains(&e.code), |_| true));
                }
                6 if !invoices.is_empty() => {
                    let invoice = &invoices[roll(invoices.len())];
                    let request = json!({
                        "requestId": format!("r{step}"), "environment": "test", "correctsRecord": true, "invoice": invoice,
                    });
                    let done = seal_at(&t.0, request, clock);
                    assert!(done.map_or_else(|e| ["not_settled", "cancelled"].contains(&e.code), |_| true));
                }
                _ => {}
            }
            for (i, series) in SERIES.iter().enumerate() {
                let said = upcoming(&t.0, series, &format!("p{step}-{i}"), clock);
                assert_eq!(said, format!("{series}{:04}", next[i]), "seed {seed}, step {step}");
            }
        }
        // Each record keeps the series of its invoice, whatever kind of record it is.
        for entry in Journal::open(&t.0).unwrap().entries {
            let series = SERIES.iter().rev().find(|s| entry.record.number.starts_with(*s)).unwrap();
            let kept = serde_json::to_value(&entry.record).unwrap();
            assert_eq!(kept["series"].as_str(), Some(*series), "{}", entry.record.number);
        }
    }
}

/// A number given without its series, whose digits start with the year, can be read in two ways: that is said.
#[test]
fn a_series_read_from_the_number_is_said_to_be_a_guess() {
    let t = Temp::new("guess");
    let warnings = made(&t.0, &ordered("a", None, Some("B20260017"))).1.warnings;
    assert!(said(&warnings, "«B2026»"), "{warnings:?}");
    // Another series reads the same numbers: before starting it, that is said too.
    let warnings = made(&t.0, &ordered("b", Some("B2026"), None)).1.warnings;
    assert!(said(&warnings, "B20260017"), "{warnings:?}");
    let warnings = made(&t.0, &ordered("c", None, Some("F-0001"))).1.warnings;
    assert!(!said(&warnings, "se ha leído"), "{warnings:?}");
}

/// Closing review: «unregistered» took anything as the tax id (errors 1131 and 1290).
#[test]
fn identification_07_is_the_tax_id_of_a_person() {
    let t = Temp::new("census-person");
    for bad in ["NOT-A-NIF", "A00000018", "Q2826000H", "00000000A"] {
        let mut request = order("a");
        request["customer"].as_object_mut().unwrap().remove("nif");
        request["customer"]["foreign"] = json!({ "country": "ES", "kind": "unregistered", "id": bad });
        let refused = try_issue(&t.0, &request, NOW).unwrap_err();
        assert!(refused.message.contains("1131"), "{bad}: {}", refused.message);
    }
    assert_eq!(count(&t.0), 0);
}

/// Errors 1122, 1222 and 1255: a VAT number has the shape of a member state's, and goes with its country.
#[test]
fn a_vat_number_has_the_shape_that_the_aeat_asks_for() {
    let t = Temp::new("vat-shape");
    let with = |id: &str, country: &str, number: &str| {
        let mut request = order(id);
        request["customer"].as_object_mut().unwrap().remove("nif");
        request["customer"]["foreign"] = json!({ "country": country, "kind": "vat", "id": number });
        try_issue(&t.0, &request, NOW)
    };
    for (country, number) in
        [("DE", "FR00000000000"), ("DE", "DE1234"), ("DE", "de000000000"), ("GB", "GB000000000"), ("CH", "CHE000000000")]
    {
        let refused = with("a", country, number).unwrap_err();
        assert!(refused.message.contains("NIF-IVA"), "{number}: {}", refused.message);
    }
    assert_eq!(count(&t.0), 0);
    // Greece and Northern Ireland write another code than their country: the record leaves the country out (error 1122).
    for (id, country, number) in [("b", "GR", "EL000000000"), ("c", "GB", "XI000000000")] {
        let xml = with(id, country, number).unwrap().record.xml;
        assert!(xml.contains("<sf:IDOtro><sf:IDType>02</sf:IDType>"), "{xml}");
    }
    assert!(with("d", "FR", "FRXX000000000").unwrap().record.xml.contains("<sf:CodigoPais>FR</sf:CodigoPais>"));
}

/// Errors 1112, 1133 and 1134: no date in the future, none more than twenty years back.
#[test]
fn dates_stay_between_twenty_years_ago_and_today() {
    let t = Temp::new("dates");
    let dated = |field: &str, date: &str| {
        let mut request = order("a");
        request[field] = date.into();
        try_issue(&t.0, &request, NOW).map(drop)
    };
    assert_eq!(dated("issueDate", "2026-12-30").unwrap_err().code, "issueDate");
    assert!(dated("operationDate", "2006-12-28").unwrap_err().message.contains("1134"));
    assert!(dated("operationDate", "2006-12-29").is_ok());
}

/// Closing review: after an accepted change of identification from NIF to 07 the paper was said to disagree.
#[test]
fn a_change_of_identification_that_prints_the_same_is_no_mismatch() {
    let t = Temp::new("same-print");
    config().save(&t.0).unwrap();
    let dir = t.0.join("test");
    let (entry, document) = made(&dir, &order("a"));
    send(&dir, &Pretend::says(REJECTED), NOW).unwrap();
    record_again(&dir, &document, "a-2", &|invoice| {
        let recipient = &mut invoice["recipient"];
        recipient["nif"] = Value::Null;
        recipient["foreign"] = json!({ "country": "ES", "kind": "unregistered", "id": "89890002E" });
    })
    .unwrap();
    send(&dir, &Pretend::says(OK), NOW + 100).unwrap();
    let told = crate::show(&t.0, Env::Test, &entry.record.number).unwrap();
    assert!(told.get("mismatch").is_none(), "{told}");
    // What would be recorded again is what the AEAT holds, not the identification that it refused.
    let recipient = &told["sealRequest"]["invoice"]["recipient"];
    assert_eq!((recipient["nif"].as_str(), recipient["foreign"]["kind"].as_str()), (None, Some("unregistered")), "{recipient}");
}

/// AEAT, specification of the QR code (v0.5.0, section 3): «QR tributario:» and «VERI*FACTU» are at least as large as
/// anything else on the invoice.
#[test]
fn nothing_is_set_larger_than_the_words_by_the_code() {
    let t = Temp::new("issue-sizes");
    let mut request = order("a");
    request["lines"] =
        (1..=40).map(|i| json!({ "description": format!("Trabajo {i}"), "unitPriceCents": 100, "rateBps": 2100 })).collect();
    request["irpfRateBps"] = 1500.into();
    for env in [Env::Test, Env::Production] {
        let (file, _) = paper(&t, &request, env);
        let pages = words(&file);
        let height = |at: &[i64; 4]| at[3].saturating_sub(at[1]);
        let code = pages[0].iter().find(|w| w.1 == "tributario:").map(|w| height(&w.0)).unwrap();
        for (at, text) in pages.iter().flatten() {
            assert!(height(at) <= code.saturating_add(10), "{env:?}: «{text}» is larger than the words by the code");
        }
    }
}

/// The journal as a version before series were kept in every record would have left it.
fn as_before(dir: &Path) {
    rewrite(dir, &|_, stored| {
        if let Some(record) = stored["event"]["record"].as_object_mut() {
            record.remove("series");
        }
    });
}

/// Second review: a rejected correction of «B20260017», from before records kept their series, moved «B» to «B20260018».
#[test]
fn an_old_correction_takes_the_series_of_its_invoice() {
    let t = Temp::new("old-correction");
    made(&t.0, &ordered("a", Some("B"), None));
    let (_, document) = made(&t.0, &ordered("b", Some("B2026"), Some("B20260017")));
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    record_again(&t.0, &document, "fix", &|i| i["description"] = "Consultoría corregida".into()).unwrap();
    send(&t.0, &Pretend::says(REJECTED), NOW + 100).unwrap();
    as_before(&t.0);
    assert_eq!(upcoming(&t.0, "B", "p1", NOW + 200), "B0002");
    assert_eq!(upcoming(&t.0, "B2026", "p2", NOW + 200), "B20260018");
}

/// Third review: whatever is read from the text of an old number is a guess («B10017» may be 17 of «B1»). None is made: a
/// series that such a number begins with is numbered again once the person has said both the series and the number.
#[test]
fn a_series_that_an_old_invoice_may_be_of_is_asked_about_once() {
    for (old, series, next, then) in [
        ("B10017", "B", "B10018", "B10019"),
        ("B10017", "B1", "B10018", "B10019"),
        ("B20260017", "B2026", "B20260018", "B20260019"),
        ("B1230017", "B", "B1230018", "B1230019"),
        ("F-11999", "F-", "F-12000", "F-12001"),
        ("F-20240", "F-", "F-20241", "F-20242"),
    ] {
        let t = Temp::new(&format!("unsettled-{old}-{series}"));
        made(&t.0, &ordered("a", Some("B"), None));
        issue(&t.0, old);
        as_before(&t.0);
        // Neither the next number nor a number alone: the series too.
        for request in [ordered("p", Some(series), None), ordered("p", None, Some(next))] {
            let refused = try_issue(&t.0, &request, NOW).unwrap_err();
            assert_eq!(refused.code, "ambiguous_series", "{old} {series}: {}", refused.message);
            let said = [old, "«series»", "«number»", "último número"];
            assert!(said.iter().all(|s| refused.message.contains(s)), "{}", refused.message);
        }
        assert_eq!(count(&t.0), 2);
        assert_eq!(number(&t.0, &ordered("b", Some(series), Some(next))), next);
        assert_eq!(upcoming(&t.0, series, "p", NOW), then);
        // A series that no old number begins with is numbered as ever.
        assert_eq!(upcoming(&t.0, "F2026-", "q", NOW), "F2026-0001");
    }
}

#[test]
fn once_said_nothing_about_an_old_invoice_asks_again() {
    let t = Temp::new("said-once");
    made(&t.0, &ordered("a", Some("B"), None));
    issue(&t.0, "B10017");
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    as_before(&t.0);
    let used = try_issue(&t.0, &ordered("p", Some("B"), Some("B0001")), NOW).unwrap_err();
    assert_eq!(used.code, "number_used", "{}", used.message);
    assert_eq!(number(&t.0, &ordered("b", Some("B"), Some("B0002"))), "B0002");
    // What is recorded later about the old invoice does not open the question again.
    cancel(&t.0, "B10017", "c").unwrap();
    assert_eq!(upcoming(&t.0, "B", "p", NOW), "B0003");
}

/// The number that the person gives after an old invoice goes past those that this program numbered in the series: with
/// «series» and «number», one already behind it (even the same one, written «B00005») used to be taken.
#[test]
fn a_number_given_for_an_old_series_does_not_go_back() {
    let t = Temp::new("not-back");
    made(&t.0, &ordered("a", Some("B"), Some("B0005")));
    issue(&t.0, "B10017");
    as_before(&t.0);
    // «as_before» takes the series from every record: this one is numbered and keeps it.
    made(&t.0, &ordered("b", Some("B"), Some("B20001")));
    issue(&t.0, "Bx");
    for back in ["B0006", "B20000", "B020001"] {
        let refused = try_issue(&t.0, &ordered("p", Some("B"), Some(back)), NOW).unwrap_err();
        assert!(refused.code == "not_next" && refused.message.contains("20001"), "{back}: {}", refused.message);
    }
    assert_eq!(number(&t.0, &ordered("c", Some("B"), Some("B20004"))), "B20004");
    assert_eq!(upcoming(&t.0, "B", "p", NOW), "B20005");
}

/// What `contracts/document.example.json` shows is what a program that draws the invoice itself is given: the request of
/// `contracts/issue.example.json` with a logo, an account to pay into and a way to reach the seller.
#[test]
fn the_document_of_the_contract_is_what_is_handed_over() {
    let t = Temp::new("contract");
    let mut request: Value = serde_json::from_str(include_str!("../../../contracts/issue.example.json")).unwrap();
    fs::write(t.0.join("mark.svg"), MARK).unwrap();
    request["print"] = json!({ "logo": t.0.join("mark.svg"), "iban": "ES82 0000 0000 0000 0000 0000", "dueDate": "2027-01-28",
        "reference": "F2026-0001", "email": "hola@example.invalid", "phone": "+34 000 000 000" });
    let (entry, document) = made_in(&t.0, &request);
    let mut handed = crate::files::handed(&t.0, Env::Test, &entry, &document).unwrap();
    let logo = handed["logo"].take();
    assert_eq!(fs::read_to_string(logo.as_str().unwrap()).unwrap(), MARK);
    handed["logo"] = "/…/logos/<sha256>.svg".into();
    let image = handed["qr"]["png"].take();
    assert!(Path::new(image.as_str().unwrap()).is_file());
    handed["qr"]["png"] = "/…/test/invoices/F2026-0001.qr.png".into();
    let contract: Value = serde_json::from_str(include_str!("../../../contracts/document.example.json")).unwrap();
    assert_eq!(handed, contract, "{}", serde_json::to_string_pretty(&handed).unwrap());
}

#[test]
fn the_image_of_the_code_reads_as_the_address_of_the_record() {
    let t = Temp::new("code-image");
    let (entry, document) = made(&t.0.join("test"), &order("a"));
    let handed = crate::files::handed(&t.0, Env::Test, &entry, &document).unwrap();
    let file = std::io::BufReader::new(fs::File::open(handed["qr"]["png"].as_str().unwrap()).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let side = usize::try_from(info.width).unwrap();
    // A reader needs the white around the symbol, which the image leaves to whoever places it.
    let margin = 32;
    let wide = side + 2 * margin;
    let at = |x: usize, y: usize| match (x.checked_sub(margin), y.checked_sub(margin)) {
        (Some(x), Some(y)) if x < side && y < side => pixels[y * side + x],
        _ => u8::MAX,
    };
    let mut image = rqrr::PreparedImage::prepare_from_greyscale(wide, wide, at);
    let (_, text) = image.detect_grids()[0].decode().unwrap();
    assert_eq!(Some(text), entry.record.qr_url);
}

#[test]
fn an_invoice_drawn_elsewhere_gets_no_pdf() {
    let t = Temp::new("drawn-elsewhere");
    config().save(&t.0).unwrap();
    let dir = t.0.join("test");
    let mut request = order("a");
    request["pdf"] = false.into();
    let (entry, document) = made(&dir, &request);
    let told = crate::show(&t.0, Env::Test, &entry.record.number).unwrap();
    assert_eq!((&told["file"], &told["document"]["title"]), (&Value::Null, &json!("FACTURA")), "{told}");
    assert_eq!(crate::invoices(&t.0, Env::Test).unwrap()["invoices"][0]["file"], Value::Null);
    assert!(!crate::files::file_of(&t.0, Env::Test, &entry.record.number).exists());
    // Who draws it is no part of the invoice: the same request without it is the same invoice, approved by the same code.
    assert_eq!(number(&dir, &order("a")), entry.record.number);
    assert_eq!(count(&dir), 1);
    let with_pdf = Document { without_pdf: false, ..document.clone() };
    let approval = |d| crate::issue::approval(Env::Test, d).unwrap();
    assert_eq!(approval(&document), approval(&with_pdf));
}

/// A later version of this program may draw an invoice otherwise: the file that the customer was given stays.
#[test]
fn a_pdf_that_this_program_wrote_is_not_rewritten() {
    let t = Temp::new("kept-pdf");
    let (entry, document) = made(&t.0.join("test"), &order("a"));
    let file = document_file(&t.0, Env::Test, &entry, &document).unwrap();
    let earlier = b"as an earlier layout drew it".to_vec();
    fs::write(&file, &earlier).unwrap();
    let mark = format!("{} {}\n", entry.record.hash, crate::journal::sha256(&earlier));
    fs::write(file.with_extension("pdf.made"), mark).unwrap();
    assert_eq!(document_file(&t.0, Env::Test, &entry, &document).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), earlier);
}

#[test]
fn how_an_invoice_looks_stays_as_it_was_printed() {
    let t = Temp::new("look");
    let home = t.0.as_path();
    let logo = home.join("mark.svg");
    fs::write(&logo, MARK).unwrap();
    let said =
        json!({ "logo": logo, "accent": "#7A1F5C", "iban": "es82 0000 0000 0000 0000 0000", "email": "hola@example.invalid" });
    crate::style::set(home, &serde_json::from_value(said).unwrap()).unwrap();
    let mut request = order("a");
    request["print"] = json!({ "dueDate": "2027-01-28", "reference": "F2026-0001" });
    let (entry, document) = made_in(home, &request);
    let style = document.style.clone().unwrap();
    assert_eq!((style.iban.as_deref(), style.accent.as_deref()), (Some("ES82 0000 0000 0000 0000 0000"), Some("#7a1f5c")));
    // None of it is in the record that goes to the tax agency.
    let xml = entry.record.xml.clone();
    assert!(["ES82", "example.invalid", ".svg", "28-01-2027", "#7a1f5c"].iter().all(|s| !xml.contains(s)), "{xml}");

    let file = document_file(home, Env::Test, &entry, &document).unwrap();
    let text = String::from_utf8(poppler("pdftotext", &["-enc", "UTF-8", "-raw", file.to_str().unwrap(), "-"])).unwrap();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for shown in ["TRANSFERENCIA", "IBAN ES82 0000", "Vencimiento 28/01/2027", "Referencia F2026-0001", "hola@example.invalid"] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    let printed = fs::read(&file).unwrap();

    // Other settings afterwards, and the person's own file gone: the invoice is the same, and can be drawn again.
    crate::style::set(home, &serde_json::from_value(json!({ "accent": "#000" })).unwrap()).unwrap();
    fs::remove_file(&logo).unwrap();
    assert_eq!(document_file(home, Env::Test, &entry, &document).unwrap(), file);
    assert_eq!(fs::read(&file).unwrap(), printed);
    fs::remove_file(&file).unwrap();
    document_file(home, Env::Test, &entry, &document).unwrap();
    assert_eq!(fs::read(&file).unwrap(), printed);
    // A correction downwards asks for no transfer, though the settings have an account.
    crate::style::set(home, &serde_json::from_value(json!({ "iban": "ES82 0000 0000 0000 0000 0000" })).unwrap()).unwrap();
    let mut down = credit("e", "F2026-0001", "R1");
    down["lines"] = json!([{ "description": "Descuento", "unitPriceCents": -1000, "rateBps": 2100 }]);
    let (entry, document) = made_in(home, &down);
    assert_eq!(crate::files::handed(home, Env::Test, &entry, &document).unwrap()["payment"], Value::Null);
    // What is not said stays, an empty text takes it away, and saying nothing only shows.
    let set = |said: Value| crate::style::set(home, &serde_json::from_value(said).unwrap()).unwrap().style;
    let kept = set(json!({ "logo": "", "email": "" }));
    assert_eq!((kept.logo.as_deref(), kept.accent.as_deref(), kept.email.as_deref()), (None, Some("#000"), None));
    assert!(kept.iban.is_some());
    assert_eq!(set(json!({})), kept);
    // The same request again is the same invoice, and a new one is printed as things are now.
    assert_eq!(made_in(home, &request).1.style, Some(style));
    assert_eq!(made_in(home, &order("b")).1.style, Some(kept));
}

#[test]
fn a_picture_is_a_logo_too_and_a_check_writes_nothing() {
    let t = Temp::new("picture");
    let home = t.0.as_path();
    let logo = home.join("mark.png");
    let mut encoder = png::Encoder::new(fs::File::create(&logo).unwrap(), 4, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.write_header().unwrap().write_image_data(&[200, 30, 30, 128].repeat(8)).unwrap();
    let mut request = order("a");
    request["print"] = json!({ "logo": logo });
    let config = Config { home: home.to_owned(), ..config() };
    let journal = Journal::open(&home.join("test")).unwrap();
    preview(&journal, &config, Some(ADDRESS), &serde_json::from_value(request.clone()).unwrap(), NOW).unwrap();
    assert!(!home.join("logos").exists());
    drop(journal);

    let (entry, document) = made_in(home, &request);
    let file = document_file(home, Env::Test, &entry, &document).unwrap();
    let images = String::from_utf8(poppler("pdfimages", &["-list", file.to_str().unwrap()])).unwrap();
    assert!(images.contains("smask"), "{images}");
    // A file that cannot be drawn stops the invoice before it exists.
    fs::write(&logo, "not a picture").unwrap();
    let mut refused = order("b");
    refused["print"] = json!({ "logo": logo });
    let config = Config { home: home.to_owned(), ..config };
    let mut journal = Journal::open(&home.join("test")).unwrap();
    let error = run(&mut journal, &config, Some(ADDRESS), &serde_json::from_value(refused).unwrap(), false, NOW).unwrap_err();
    assert_eq!((error.code, journal.entries.len()), ("logo", 1));
}

#[test]
fn a_pdf_is_compared_with_its_record() {
    use crate::check::{Report, Verdict, check};
    let t = Temp::new("check-pdf");
    let dir = t.0.join("test");
    let of = |entry: &Entry, document: &Document| content::of(document, entry.record.qr_url.as_deref().unwrap(), Env::Test);
    let read = |content: &content::Content, file: &Path| -> Report { check(content, file).unwrap() };

    let mut foreign = order("a");
    foreign["irpfRateBps"] = 1500.into();
    foreign["lines"] = json!([
        { "description": "Diseño: una descripción larga que no cabe en un solo renglón y sigue en el siguiente, año tras año",
          "quantity": "2.5", "unitPriceCents": 800_000, "discountCents": 1000, "rateBps": 2100 },
        { "description": "Экспорт (пример)", "unitPriceCents": 10_000, "treatment": "E2" }
    ]);
    let many: Vec<Value> =
        (1..32).map(|i| json!({ "description": format!("Lámina {i}"), "unitPriceCents": 100 + i, "rateBps": 1000 })).collect();
    let mut long = order("c");
    long["lines"] = many.into();
    let requests = [foreign, simple("b"), long, credit("d", "F2026-0001", "R1")];
    for request in &requests {
        let (entry, document) = made(&dir, request);
        let file = document_file(&t.0, Env::Test, &entry, &document).unwrap();
        let report = read(&of(&entry, &document), &file);
        assert_eq!(report.verdict, Verdict::Ok, "{}: {}", entry.record.number, serde_json::to_string(&report).unwrap());
    }

    let (entry, document) = made(&dir, &requests[0]);
    let right = of(&entry, &document);
    let file = document_file(&t.0, Env::Test, &entry, &document).unwrap();
    // The same file against a record that says something else.
    let mut wrong = right.clone();
    wrong.number = "F2026-000".to_owned();
    wrong.total.cents += 1;
    wrong.seller.lines[0] = "NIF 00000000T".to_owned();
    wrong.qr.url.push('0');
    let report = read(&wrong, &file);
    let what: Vec<&str> = report.differences.iter().map(|d| d.what).collect();
    assert_eq!((report.verdict, what), (Verdict::Differs, vec!["number", "seller", "total", "qr"]));

    // A quantity belongs on an invoice. How to pay and a note are optional: a PDF without them is as good.
    let mut paid = order("p");
    paid["lines"][0]["quantity"] = "1.5".into();
    paid["notes"] = json!(["Pedido 77, entregado en mano."]);
    paid["print"] = json!({ "iban": "ES9121000418450200051332", "dueDate": "2027-01-15", "reference": "PED-77" });
    let (entry, document) = made(&dir, &paid);
    let content = of(&entry, &document);
    let own = document_file(&t.0, Env::Test, &entry, &document).unwrap();
    assert_eq!(read(&content, &own).verdict, Verdict::Ok, "{:?}", read(&content, &own).differences);
    let mut bare = document.clone();
    (bare.style, bare.items[0].quantity) = (None, "1".to_owned());
    bare.notes.clear();
    let drawn = t.0.join("bare.pdf");
    fs::write(&drawn, pdf::render(&bare, &content.qr.url, Env::Test, None, &Fonts::default()).unwrap()).unwrap();
    let what: Vec<&str> = read(&content, &drawn).differences.iter().map(|d| d.what).collect();
    assert_eq!(what, ["quantity"]);

    // What another program drew: here, this one with another amount and without the code.
    let other = t.0.join("other.pdf");
    let mut changed = document.clone();
    changed.irpf_rate_bps = None;
    fs::write(&other, pdf::render(&changed, "https://example.invalid/other", Env::Test, None, &Fonts::default()).unwrap())
        .unwrap();
    let report = read(&right, &other);
    assert_eq!(report.verdict, Verdict::Differs);
    assert!(report.differences.iter().any(|d| d.what == "qr" && d.found.as_deref() == Some("https://example.invalid/other")));
    assert!(report.differences.iter().any(|d| d.what == "total"));

    fs::write(&other, "not a PDF").unwrap();
    let report = read(&right, &other);
    assert_eq!((report.verdict, report.differences.len(), report.unreadable.len()), (Verdict::Unreadable, 0, 2));
    assert_eq!(check(&right, &t.0.join("missing.pdf")).unwrap_err().code, "file");
}

const CHINESE: &[u8] = include_bytes!("fixtures/fonts/chinese.ttf");

#[test]
fn a_script_that_needs_no_shaping_is_drawn_with_a_font_of_the_person() {
    let t = Temp::new("chinese");
    let home = t.0.as_path();
    let font = home.join("chinese.ttf");
    fs::write(&font, CHINESE).unwrap();
    let mut request = order("a");
    request["customer"]["name"] = "示例工作室".into();
    request["lines"][0]["description"] = "设计 · diseño · 漢字".into();
    let config = Config { home: home.to_owned(), ..config() };
    let try_make = |request: &Value| {
        let request: IssueRequest = serde_json::from_value(request.clone()).unwrap();
        run(&mut Journal::open(&home.join("test")).unwrap(), &config, Some(ADDRESS), &request, false, NOW)
    };
    let refused = try_make(&request).unwrap_err();
    assert!(refused.message.contains("«fonts»"), "{}", refused.message);

    request["print"] = json!({ "fonts": [font] });
    let (entry, document) = made_in(home, &request);
    let file = document_file(home, Env::Test, &entry, &document).unwrap();
    let path = file.to_str().unwrap();
    let text = String::from_utf8(poppler("pdftotext", &["-enc", "UTF-8", "-raw", path, "-"])).unwrap();
    assert!(["示例工作室", "设计 · diseño · 漢字"].iter().all(|s| text.contains(s)), "{text}");
    // Only what is drawn goes in, as a part of the font.
    let listed = String::from_utf8(poppler("pdffonts", &[path])).unwrap();
    assert!(listed.contains("DVAAAA+Fuente"), "{listed}");
    let report = crate::check::check(&content::of(&document, entry.record.qr_url.as_deref().unwrap(), Env::Test), &file).unwrap();
    assert_eq!(report.verdict, crate::check::Verdict::Ok, "{}", serde_json::to_string(&report).unwrap());

    // The person's file may go: the copy draws the same bytes again.
    let printed = fs::read(&file).unwrap();
    fs::remove_file(&font).unwrap();
    fs::remove_file(&file).unwrap();
    document_file(home, Env::Test, &entry, &document).unwrap();
    assert_eq!(fs::read(&file).unwrap(), printed);
}

#[test]
fn what_cannot_be_drawn_can_still_be_issued_without_a_pdf() {
    let t = Temp::new("hebrew");
    let mut request = order("a");
    request["customer"]["name"] = "סטודיו לדוגמה".into();
    let refused = try_issue(&t.0, &request, NOW).unwrap_err();
    assert!(refused.code == "customer.name" && refused.message.contains("de derecha a izquierda"), "{}", refused.message);
    request["pdf"] = false.into();
    let (entry, document) = made(&t.0, &request);
    assert_eq!(document.invoice.recipient.as_ref().unwrap().name, "סטודיו לדוגמה");
    // Asked for later, the file is refused rather than drawn wrong.
    let refused = document_file(&t.0, Env::Test, &entry, &document).unwrap_err();
    assert!(refused.code == "pdf_failed" && refused.message.contains("derecha a izquierda"), "{}", refused.message);

    // A font that says it must not be put into documents is not.
    let mut forbidden = CHINESE.to_vec();
    let at = forbidden.windows(4).position(|tag| tag == b"OS/2").unwrap() + 8;
    let table = usize::try_from(u32::from_be_bytes(forbidden[at..at + 4].try_into().unwrap())).unwrap();
    forbidden[table + 8..table + 10].copy_from_slice(&2_u16.to_be_bytes());
    assert!(crate::fonts::check(CHINESE).is_ok());
    assert!(crate::fonts::check(&forbidden).unwrap_err().message.contains("no permite"));
}

#[test]
fn a_date_of_an_earlier_month_is_told() {
    let t = Temp::new("past-month");
    let warned = |date: &str| {
        let mut request = order("a");
        request["issueDate"] = date.into();
        let journal = Journal::open(&t.0.join("test")).unwrap();
        let config = Config { home: t.0.clone(), ..config() };
        let document = preview(&journal, &config, Some(ADDRESS), &serde_json::from_value(request).unwrap(), NOW).unwrap();
        document.warnings.iter().any(|w| w.contains("mes que ya pasó"))
    };
    assert!(!warned("2026-12-29") && !warned("2026-12-01"));
    assert!(warned("2026-11-30") && warned("2025-12-31"));
}

#[test]
fn the_tax_id_of_a_customer_is_tidied_or_named_in_the_refusal() {
    let t = Temp::new("tidy");
    let mut request = order("a");
    request["customer"]["nif"] = "ES 89890002-e".into();
    let (entry, _) = made(&t.0.join("test"), &request);
    assert!(entry.record.xml.contains("<sf:NIF>89890002E</sf:NIF>"));
    let mut wrong = order("b");
    wrong["customer"]["nif"] = "89890002A".into();
    let refused = try_issue(&t.0.join("test"), &wrong, NOW).unwrap_err();
    assert!(refused.code == "nif" && refused.message.contains("«89890002A»") && refused.message.contains("«foreign»"));
}

/// A corrective invoice is filed under the day of the operation that it corrects, whenever that was.
#[test]
fn the_aeat_is_asked_about_the_months_where_a_number_can_be() {
    let t = Temp::new("months");
    let dir = t.0.join("test");
    let months = |request: &Value| {
        let config = Config { home: t.0.clone(), ..config() };
        let journal = Journal::open(&dir).unwrap();
        let request = serde_json::from_value(request.clone()).unwrap();
        let document = preview(&journal, &config, Some(ADDRESS), &request, NOW).unwrap();
        crate::months_of(&journal, &document, NOW).unwrap()
    };
    assert_eq!(months(&order("a")).len(), 13, "the whole year and the month before, when the series starts here");
    made(&dir, &order("a"));
    let of = |year: &str, month: &str| (year.to_owned(), month.to_owned());
    assert_eq!(months(&order("b")), [of("2026", "12"), of("2026", "11")]);
    made(&dir, &credit("c", "F2026-0001", "R1"));
    assert_eq!(months(&credit("d", "F2026-0001", "R1")).len(), 13);
    // The AEAT files it under its operation, which may be older than all of those.
    let mut old = credit("e", "F2025-0001", "R1");
    old["corrects"]["issueDate"] = "2025-01-03".into();
    assert_eq!(months(&old).last(), Some(&of("2025", "01")));
    assert_eq!(months(&old).len(), 14);
    // An old invoice that gives no day of its operation is filed under its issue.
    let mut late = order("f");
    late["issueDate"] = "2025-01-03".into();
    late["series"] = "OLD".into();
    assert_eq!(months(&late).last(), Some(&of("2025", "01")));
}

/// Second look of 30 December: a corrective invoice could take back any amount, and twice.
#[test]
fn a_correction_beyond_its_invoice_is_refused_or_told() {
    let t = Temp::new("beyond");
    number(&t.0, &order("a"));
    let mut unpaid = credit("b", "F2026-0001", "R3");
    unpaid["lines"][0]["unpaidBaseCents"] = 10_001.into();
    let error = try_issue(&t.0, &unpaid, NOW).unwrap_err();
    assert_eq!(error.code, "lines.unpaidBaseCents");
    assert!(error.message.contains("100,00 €") && error.message.contains("100,01 €"), "{}", error.message);
    // A rate that the invoice does not have was not left unpaid either.
    unpaid["lines"][0] = json!({ "description": "Libro", "unpaidBaseCents": 1, "rateBps": 400 });
    assert_eq!(try_issue(&t.0, &unpaid, NOW).unwrap_err().code, "lines.unpaidBaseCents");
    // Release review of 31 December: with the sign or the scale wrong, it asked the customer for any amount of tax.
    let mut of = |id: &str, base: i64| {
        unpaid["requestId"] = id.into();
        unpaid["lines"][0] = json!({ "description": "Impago", "unpaidBaseCents": base, "rateBps": 2100 });
        try_issue(&t.0, &unpaid, NOW).map(|e| e.record.number).map_err(|e| e.code)
    };
    let refused = || Err("lines.unpaidBaseCents");
    assert_eq!(of("u1", -1), refused());
    assert_eq!(of("u2", 6_000), Ok("R2026-0001".to_owned()));
    assert_eq!((of("u3", 4_001), of("u4", -6_001)), (refused(), refused()));
    assert_eq!(of("u5", -6_000), Ok("R2026-0002".to_owned()));
    assert_eq!((of("u6", -1), of("u7", 10_001)), (refused(), refused()));
    // Of an invoice made elsewhere nobody here knows what was lowered: it is told.
    let mut elsewhere = unpaid.clone();
    elsewhere["corrects"] = json!({ "number": "OLD-1", "issueDate": "2026-11-02", "reason": "R3" });
    elsewhere["lines"][0]["unpaidBaseCents"] = (-100).into();
    let warnings = made(&t.0, &elsewhere).1.warnings;
    assert!(said(&warnings, "lo no cobrado va en positivo"), "{warnings:?}");
    // A discount leaves less to be unpaid.
    let t = Temp::new("beyond-discount");
    number(&t.0, &order("a"));
    let mut discount = credit("r", "F2026-0001", "R1");
    discount["lines"][0]["unitPriceCents"] = (-4_000).into();
    number(&t.0, &discount);
    unpaid["lines"][0]["unpaidBaseCents"] = 6_001.into();
    assert_eq!(try_issue(&t.0, &unpaid, NOW).unwrap_err().code, "lines.unpaidBaseCents");
    unpaid["lines"][0]["unpaidBaseCents"] = 6_000.into();
    number(&t.0, &unpaid);
    // A rise in price is left unpaid on the invoice that made it, and only there.
    let t = Temp::new("beyond-rise");
    number(&t.0, &order("a"));
    discount["lines"][0]["unitPriceCents"] = 5_000.into();
    assert_eq!(number(&t.0, &discount), "R2026-0001");
    let mut left = |id: &str, of: &str, base: i64| {
        unpaid["requestId"] = id.into();
        unpaid["corrects"]["number"] = of.into();
        unpaid["lines"][0]["unpaidBaseCents"] = base.into();
        try_issue(&t.0, &unpaid, NOW).map(drop).map_err(|e| e.code)
    };
    let refused = Err("lines.unpaidBaseCents");
    assert_eq!((left("v1", "F2026-0001", 15_000), left("v2", "F2026-0001", 10_000)), (refused, Ok(())));
    assert_eq!((left("v3", "R2026-0001", 5_000), left("v4", "R2026-0001", 1)), (Ok(()), refused));

    let t = Temp::new("beyond-base");
    number(&t.0, &order("a"));

    assert_eq!(made(&t.0, &credit("c", "F2026-0001", "R1")).1.warnings, Vec::<String>::new());
    let warnings = made(&t.0, &credit("d", "F2026-0001", "R1")).1.warnings;
    assert!(said(&warnings, "ya está rectificada por R2026-0001 (-121,00 €)"), "{warnings:?}");
    assert!(said(&warnings, "F2026-0001 es de 121,00 € y con sus rectificativas queda en -121,00 €"), "{warnings:?}");
    // A cancelled correction no longer counts.
    send(&t.0, &Pretend::says(OK), NOW).unwrap();
    for (number, id) in [("R2026-0001", "x"), ("R2026-0002", "y")] {
        cancel(&t.0, number, id).unwrap();
    }
    assert_eq!(made(&t.0, &credit("e", "F2026-0001", "R1")).1.warnings, Vec::<String>::new());
}

#[test]
fn an_invoice_is_not_cancelled_under_its_correction() {
    let t = Temp::new("under");
    number(&t.0, &order("a"));
    number(&t.0, &credit("b", "F2026-0001", "R1"));
    let journal = Journal::open(&t.0).unwrap();
    let cancels = |id: &str, number: &str| {
        let request = json!({ "requestId": id, "environment": "test", "number": number, "issueDate": "2026-12-29" });
        crate::uncorrected(&journal, &serde_json::from_value(request).unwrap()).map_err(|e| (e.code, e.message))
    };
    let (code, message) = cancels("c", "F2026-0001").unwrap_err();
    assert_eq!(code, "corrected");
    assert!(message.contains("anule antes la R2026-0001"), "{message}");
    assert!(cancels("c", "R2026-0001").is_ok());
}

#[test]
fn a_corrected_invoice_is_named_as_it_is_written() {
    let t = Temp::new("named");
    number(&t.0, &order("a"));
    for typed in ["F2026-1", "f2026-0001"] {
        let error = try_issue(&t.0, &credit("b", typed, "R1"), NOW).unwrap_err();
        assert_eq!(error.code, "corrects.number");
        assert!(error.message.contains("¿es la F2026-0001, del 2026-12-29?"), "{}", error.message);
    }
    // Of another day, it is an invoice of another program.
    let mut elsewhere = credit("c", "F2026-1", "R1");
    elsewhere["corrects"]["issueDate"] = "2026-03-02".into();
    made(&t.0, &elsewhere);
}

#[test]
fn a_number_that_ends_in_the_year_is_refused_with_the_right_form() {
    let t = Temp::new("yearlast");
    let with = |id: &str, series: Option<&str>, number: &str| {
        try_issue(&t.0, &ordered(id, series, Some(number)), NOW).map(|e| e.record.number).map_err(|e| (e.code, e.message))
    };
    for (typed, right) in [("15/2026", "«2026/15»"), ("15/26", "«2026/15»"), ("FA-15-2026", "«FA-2026/15»")] {
        let (code, message) = with("a", None, typed).unwrap_err();
        assert_eq!(code, "number");
        assert!(message.contains(right), "{message}");
    }
    // The year first, a year that is not this one, and a series that the person names.
    assert_eq!(with("b", None, "2026/26").unwrap(), "2026/26");
    assert_eq!(with("c", None, "7/2025").unwrap(), "7/2025");
    assert_eq!(with("d", Some("15/"), "15/2026").unwrap(), "15/2026");
}

#[test]
fn pasted_and_empty_fields_do_no_harm() {
    let t = Temp::new("pasted");
    let mut request = order("a");
    request["customer"]["name"] = "Disen\u{303}o\u{A0}y Gra\u{301}ficos\u{200B}".into();
    request["customer"]["address"] = "Calle Mayor 1,\n28013 Madrid".into();
    request["lines"][0]["description"] = "O\u{FB01}cina\nde diciembre".into();
    for empty in ["series", "number", "issueDate", "operationDate", "simplifiedActivity", "description", "approved"] {
        request[empty] = "".into();
    }
    request["notes"] = json!([" ", "Gracias"]);
    let request = serde_json::from_value::<IssueRequest>(request).unwrap().cleared();
    let entry = run(&mut Journal::open(&t.0).unwrap(), &config(), Some(ADDRESS), &request, false, NOW).unwrap();
    let document = Document::load(&entry).unwrap().unwrap();
    assert_eq!(document.invoice.number, "F2026-0001");
    assert_eq!(document.invoice.recipient.unwrap().name, "Diseño y Gráficos");
    assert_eq!(document.customer_address.as_deref(), Some("Calle Mayor 1, 28013 Madrid"));
    assert_eq!(
        (document.items[0].description.as_str(), document.invoice.description.as_str()),
        ("Oficina de diciembre", "Oficina de diciembre")
    );
    assert_eq!(document.notes, ["Gracias"]);
}

#[test]
fn a_refusal_names_the_field_and_the_invoice() {
    let read = |text: &str| crate::input::parsed::<IssueRequest>(text).unwrap_err().message;
    let message = read(
        "{\"requestId\":\"a\",\n\"environment\":\"test\",\"lines\":[{\"description\":\"\u{f1} \\\" b\",\"unitPriceCents\":\"100\"}]}",
    );
    assert!(message.starts_with("«unitPriceCents»: invalid type"), "{message}");
    assert!(read("{\"requestId\":\"a\",\"lineas\":[]}").starts_with("unknown field `lineas`"));
    assert!(read("{\"requestId\"").starts_with("EOF"));

    let t = Temp::new("refusal");
    number(&t.0, &order("a"));
    let mut other = order("a");
    other["lines"][0]["unitPriceCents"] = 1.into();
    let error = try_issue(&t.0, &other, NOW).unwrap_err();
    assert_eq!(error.code, "request_changed");
    assert!(error.message.contains("F2026-0001"), "{}", error.message);
    // 15 is 0.15 %: nobody withholds that.
    let mut withheld = order("b");
    withheld["irpfRateBps"] = 15.into();
    assert!(try_issue(&t.0, &withheld, NOW).unwrap_err().message.contains("1500 es el 15 %"));
}
