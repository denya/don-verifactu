//! Who signs the declaración responsable, and what the signature changes. All data is made up.
use super::*;
use crate::declaration::Signer;
use crate::declaration::{Source, current, draft, sign};
use crate::issue::{IssueRequest, approval, issue as run, preview};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The person says yes.
const YES: fn(&str, &str) -> Result<(), Fail> = |_, _| Ok(());

fn signer(value: Value) -> Signer {
    serde_json::from_value(value).unwrap()
}

/// An installation that already said yes to going live: only the declaration is between it and the real service.
fn installation(name: &str) -> Temp {
    let t = Temp::new(name);
    Config { live: Some(VERSION.to_owned()), ..config() }.save(&t.0).unwrap();
    t
}

#[test]
fn a_person_signs_for_themselves_and_the_records_name_them() {
    let t = installation("declare");
    let real = || {
        let config = Config::load(&t.0).unwrap();
        let mut request = invoice("F-1");
        request["environment"] = "production".into();
        seal::alta(&mut Journal::open(&t.0.join("production")).unwrap(), &config, serde_json::from_value(request).unwrap(), NOW)
    };
    let unsigned = |home: &Path| Config::load(home).unwrap().blockers().iter().any(|b| b.starts_with("declaration:"));
    assert!(unsigned(&t.0));
    assert_eq!(real().unwrap_err().code, "not_live");

    // Reading the text stores nothing.
    let text = signer(person()).text(NOW).unwrap();
    assert!(text.contains("PERSONA DE PRUEBA") && text.contains("29-12-2026") && !text.contains("[PENDIENTE]"), "{text}");
    assert!(current(&t.0).unwrap().is_none());

    let file = sign(&t.0, signer(person()), NOW).unwrap();
    assert!(file.ends_with(format!("declarations/{VERSION}.json")));
    let declared = current(&t.0).unwrap().unwrap();
    assert_eq!((declared.source, declared.text.as_str()), (Source::Local, text.as_str()));
    assert!(!unsigned(&t.0));
    assert_eq!(real().unwrap_err().code, "not_live");
    issue(&t.0.join("test"), "F-0");
    send(&t.0.join("test"), &Pretend::says(OK), NOW).unwrap();
    Config::load(&t.0).unwrap().accept_real_service().unwrap();
    let xml = real().unwrap().record.xml;
    let block = xml.split("SistemaInformatico>").nth(1).unwrap();
    assert!(block.contains("PERSONA DE PRUEBA") && block.contains("00000000T"), "{block}");
    // The configuration stays readable by a version that knows nothing of declarations.
    assert!(!fs::read_to_string(t.0.join("config.json")).unwrap().contains("declared"));
}

#[test]
fn a_new_version_needs_a_new_signature() {
    let t = installation("old-version");
    let file = sign(&t.0, signer(person()), NOW).unwrap();
    let old =
        fs::read_to_string(&file).unwrap().replace(&format!("\"signedVersion\": \"{VERSION}\""), "\"signedVersion\": \"0.0.1\"");
    fs::write(&file, old).unwrap();
    assert!(current(&t.0).unwrap().is_none());
    assert!(!Config::load(&t.0).unwrap().is_live());
}

#[test]
fn the_declaration_of_the_release_comes_before_the_local_one() {
    let t = installation("release");
    sign(&t.0, signer(person()), NOW).unwrap();
    let declared = declaration::signed_release().or_local(&t.0).unwrap();
    assert_eq!((declared.source, declared.name.as_str()), (Source::Release, "PRODUCTORA DE PRUEBA"));
    assert!(declared.text.contains("PRODUCTORA DE PRUEBA") && !declared.text.contains("[PENDIENTE]"));
}

#[test]
fn the_signer_states_what_art_15_asks_for() {
    for (field, value) in [("name", ""), ("nif", "00000000A"), ("address", ""), ("place", "Barcelona"), ("place", "Barcelona, ")]
    {
        let mut wrong = person();
        wrong[field] = value.into();
        assert!(signer(wrong).text(NOW).is_err(), "{field}: «{value}»");
    }
    let mut extra = person();
    extra["accept"] = true.into();
    assert!(serde_json::from_value::<Signer>(extra).is_err());
}

#[test]
fn an_unsigned_text_says_so_and_the_signer_is_warned() {
    let text = draft().unwrap();
    assert!(text.starts_with("BORRADOR SIN VALIDEZ") && text.contains("[PENDIENTE]"), "{text}");
    let warnings = signer(person()).warnings().join(" ");
    assert!(warnings.contains("201 bis") && warnings.contains("preguntas-frecuentes"));
}

#[test]
fn the_declaration_names_every_component_that_the_program_is_made_of() {
    let text = draft().unwrap();
    for manifest in [include_str!("../../Cargo.toml"), include_str!("../../../core/Cargo.toml")] {
        let dependencies = manifest.split("\n[dependencies]\n").nth(1).unwrap().split("\n[").next().unwrap();
        for name in dependencies.lines().filter_map(|l| l.split_once('=')).map(|(name, _)| name.trim()) {
            assert!(text.contains(name), "«{name}» falta en declarations/template.txt");
        }
    }
}

/// The order of the skill (`skills/verifactu/SKILL.md`), with the AEAT played by a pretend one.
#[test]
fn from_the_signature_to_a_cancelled_real_invoice() {
    let t = Temp::new("flow");
    config().save(&t.0).unwrap();
    let address = Some("Calle de la Prueba 1, 08001 Barcelona");
    let dir = |environment: &str| t.0.join(environment);
    let make = |environment: &str, id: &str, corrects: Option<&str>| {
        let mut request = json!({
            "requestId": id, "environment": environment,
            "customer": { "name": "CLIENTE", "nif": "89890002E", "address": "Calle 2, 28013 Madrid" },
            "lines": [{ "description": "Consultoría", "unitPriceCents": 10_000, "rateBps": 2100 }],
        });
        if let Some(number) = corrects {
            request["corrects"] = json!({ "number": number, "reason": "R1", "explanation": "Descuento" });
            request["lines"][0]["unitPriceCents"] = (-1000).into();
        }
        let config = Config::load(&t.0)?;
        // For a real invoice: show it first, and send back what was shown.
        if environment == "production" {
            let env = Env::Production;
            let document =
                preview(&Journal::open(&dir(environment))?, &config, address, &serde_json::from_value(request.clone())?, NOW)?;
            request["approved"] = approval(env, &document)?.into();
        }
        let request: IssueRequest = serde_json::from_value(request)?;
        run(&mut Journal::open(&dir(environment))?, &config, address, &request, NOW)
    };
    let why = |accepted| crate::go_live(&t.0, accepted, &YES, NOW).unwrap_err();

    assert_eq!(make("production", "a", None).unwrap_err().code, "not_live");
    assert!(why(true).message.contains("declaration:") && why(true).message.contains("test:"));
    sign(&t.0, signer(person()), NOW).unwrap();
    make("test", "rehearsal", None).unwrap();
    send(&dir("test"), &Pretend::says(OK), NOW).unwrap();
    assert_eq!(why(false).code, "not_accepted");
    crate::go_live(&t.0, true, &YES, NOW).unwrap();

    let number = make("production", "a", None).unwrap().record.number;
    assert_eq!(number, "F2026-0001");
    assert_eq!(make("production", "b", Some(&number)).unwrap().record.number, "R2026-0001");
    let aeat = Pretend::says(OK);
    // A cancellation waits until the AEAT has answered about the invoice.
    send(&dir("production"), &aeat, NOW).unwrap();
    let request = json!({ "requestId": "c", "environment": "production", "number": number, "issueDate": "2026-12-29" });
    let config = Config::load(&t.0).unwrap();
    seal::cancel(&mut Journal::open(&dir("production")).unwrap(), &config, serde_json::from_value(request).unwrap(), NOW)
        .unwrap();
    send(&dir("production"), &aeat, NOW + 100).unwrap();
    let journal = Journal::open(&dir("production")).unwrap();
    assert!(journal.entries.iter().all(|e| e.status == Status::Accepted), "{:?}", aeat.seen);
}

#[test]
fn the_examples_of_contracts_are_accepted() {
    let setup: crate::Setup = serde_json::from_str(include_str!("../../../contracts/setup.example.json")).unwrap();
    assert!(verifactu_core::Nif::new(&setup.nif).is_ok() && setup.address.is_some_and(|a| a.chars().all(crate::pdf::printable)));
    let example = include_str!("../../../contracts/declare.example.json");
    let text = serde_json::from_str::<Signer>(example).unwrap().text(NOW).unwrap();
    assert!(text.contains("NOMBRE Y APELLIDOS DE EJEMPLO"));
    let cancel = include_str!("../../../contracts/cancel.example.json");
    serde_json::from_str::<crate::input::CancelRequest>(cancel).unwrap();
}

/// An installation that has done everything for the real service: signed, tested and accepted.
fn gone_live(name: &str) -> Temp {
    let t = Temp::new(name);
    config().save(&t.0).unwrap();
    sign(&t.0, signer(person()), NOW).unwrap();
    issue(&t.0.join("test"), "F-1");
    send(&t.0.join("test"), &Pretend::says(OK), NOW).unwrap();
    crate::go_live(&t.0, true, &YES, NOW).unwrap();
    t
}

fn open_for_real(home: &Path) -> bool {
    let config = Config::load(home).unwrap();
    assert_eq!(config.admits(Env::Production).is_ok(), config.is_live());
    config.is_live()
}

/// Review finding 1: production stayed open with the stored declaration emptied.
#[test]
fn an_emptied_or_edited_declaration_closes_production() {
    let t = gone_live("emptied");
    assert!(open_for_real(&t.0));
    let file = t.0.join(format!("declarations/{VERSION}.json"));
    let signed = fs::read_to_string(&file).unwrap();
    for (field, value) in [("text", ""), ("signedOn", ""), ("address", ""), ("place", ""), ("name", "OTRA PERSONA")] {
        let mut stored: Value = serde_json::from_str(&signed).unwrap();
        let holder = if stored.get(field).is_some() { &mut stored } else { &mut stored["signer"] };
        holder[field] = value.into();
        fs::write(&file, stored.to_string()).unwrap();
        assert!(!open_for_real(&t.0), "{field}");
    }
    fs::write(&file, "{").unwrap();
    assert!(!open_for_real(&t.0));
    fs::write(&file, signed).unwrap();
    assert!(open_for_real(&t.0));
}

/// Review finding 1: production stayed open without the accepted test.
#[test]
fn without_the_accepted_test_production_closes() {
    let t = gone_live("no-test");
    fs::remove_file(t.0.join("test/journal.jsonl")).unwrap();
    assert!(!open_for_real(&t.0));
}

/// Review finding 1: a new producer inherited the yes given under the old one.
#[test]
fn another_signer_has_to_accept_the_real_service_anew() {
    let t = gone_live("other-signer");
    let mut other = person();
    other["name"] = "OTRA PERSONA DE PRUEBA".into();
    sign(&t.0, signer(other), NOW + 1).unwrap();
    assert!(!open_for_real(&t.0));
    crate::go_live(&t.0, true, &YES, NOW).unwrap();
    assert!(open_for_real(&t.0));
}

fn real(home: &Path, number: &str) -> Result<(), Fail> {
    let (mut journal, config) = crate::locked(home, Env::Production)?;
    let mut request = invoice(number);
    request["environment"] = "production".into();
    seal::alta(&mut journal, &config, serde_json::from_value(request)?, NOW).map(drop)
}

/// Review round 3: the settings were read before the journal was locked, so a request that had to wait was let in by what
/// no longer held.
#[test]
fn what_changes_while_a_request_waits_for_the_journal_counts() {
    let t = gone_live("race");
    let held = Journal::open(&t.0.join("production")).unwrap();
    let home = t.0.clone();
    let waiting = std::thread::spawn(move || real(&home, "F-2"));
    std::thread::sleep(std::time::Duration::from_millis(500));
    let mut other = person();
    other["name"] = "OTRA PERSONA DE PRUEBA".into();
    sign(&t.0, signer(other), NOW).unwrap();
    drop(held);
    assert_eq!(waiting.join().unwrap().unwrap_err().code, "not_live");
}

/// Review round 3: putting the old signature back brought the old yes back with it.
#[test]
fn a_change_of_signer_or_declaration_ends_the_yes_for_good() {
    let t = gone_live("put-back");
    let mut other = person();
    other["name"] = "OTRA PERSONA DE PRUEBA".into();
    sign(&t.0, signer(other), NOW).unwrap();
    sign(&t.0, signer(person()), NOW).unwrap();
    assert!(!open_for_real(&t.0));
    crate::go_live(&t.0, true, &YES, NOW).unwrap();
    real(&t.0, "F-2").unwrap();

    // By hand, and seen by the program when a record was to go in.
    let file = t.0.join(format!("declarations/{VERSION}.json"));
    let signed = fs::read(&file).unwrap();
    fs::write(&file, "{").unwrap();
    assert_eq!(real(&t.0, "F-3").unwrap_err().code, "not_live");
    fs::write(&file, signed).unwrap();
    assert_eq!(real(&t.0, "F-3").unwrap_err().code, "not_live");
}

/// Review round 3: the preview showed one number, somebody else took it, and the approved request issued the next one.
#[test]
fn a_real_invoice_is_issued_only_as_it_was_approved() {
    let t = gone_live("approved");
    let address = Some("Calle de la Prueba 1, 08001 Barcelona");
    let request = |id: &str, cents: i64, approved: Option<&str>| -> IssueRequest {
        let mut request = json!({
            "requestId": id, "environment": "production", "simplified": true,
            "lines": [{ "description": "Café", "unitPriceCents": cents, "rateBps": 1000 }],
        });
        if let Some(approved) = approved {
            request["approved"] = approved.into();
        }
        serde_json::from_value(request).unwrap()
    };
    let check = |id: &str, cents: i64| {
        let (journal, config) = crate::locked(&t.0, Env::Production).unwrap();
        let document = preview(&journal, &config, address, &request(id, cents, None), NOW).unwrap();
        approval(Env::Production, &document).unwrap()
    };
    let make = |id: &str, cents: i64, approved: Option<&str>| {
        let (mut journal, config) = crate::locked(&t.0, Env::Production).unwrap();
        run(&mut journal, &config, address, &request(id, cents, approved), NOW)
    };
    assert_eq!(make("a", 150, None).unwrap_err().code, "approved");
    let first = check("a", 150);
    assert_eq!(make("a", 160, Some(&first)).unwrap_err().code, "not_approved", "another price");
    // Another invoice takes the number that was shown.
    let other = check("b", 150);
    make("b", 150, Some(&other)).unwrap();
    let refused = make("a", 150, Some(&first)).unwrap_err();
    assert!(refused.code == "not_approved" && refused.message.contains("0002"), "{}", refused.message);
    let again = check("a", 150);
    let number = make("a", 150, Some(&again)).unwrap().record.number;
    // A repeat finds its invoice, with the yes or without it.
    for approved in [Some(again.as_str()), None] {
        assert_eq!(make("a", 150, approved).unwrap().record.number, number);
    }
}

/// Review finding 6: a name that looks like a field of the template was filled with that field.
#[test]
fn what_the_signer_writes_stays_as_written() {
    let mut odd = person();
    odd["name"] = "{address} {nif}".into();
    let text = signer(odd).text(NOW).unwrap();
    assert!(text.contains("{address} {nif}"), "{text}");
}

/// Review finding 6: three signatures within one second kept two.
#[test]
fn every_accepted_declaration_is_kept() {
    let t = installation("every");
    for street in ["Calle Uno 1", "Calle Dos 2", "Calle Tres 3"] {
        let mut moved = person();
        moved["address"] = format!("{street}, 08001 Barcelona").into();
        sign(&t.0, signer(moved), NOW).unwrap();
    }
    let kept: String = fs::read_dir(t.0.join("declarations/kept"))
        .into_iter()
        .flatten()
        .chain(fs::read_dir(t.0.join("declarations")).unwrap())
        .filter_map(|file| fs::read_to_string(file.unwrap().path()).ok())
        .collect();
    assert!(["Calle Uno 1", "Calle Dos 2", "Calle Tres 3"].iter().all(|street| kept.contains(street)), "{kept}");
}

/// Review finding 6: a flag was enough to sign and to open the real service.
#[test]
fn only_the_person_signs_and_opens() {
    let t = Temp::new("consent");
    config().save(&t.0).unwrap();
    let asked = RefCell::new(Vec::new());
    let no = |question: &str, _: &str| -> Result<(), Fail> {
        asked.borrow_mut().push(question.to_owned());
        Err(crate::consent::refused())
    };
    // Showing the text asks nothing.
    crate::declare(&t.0, signer(person()), false, &no).unwrap();
    assert!(asked.borrow().is_empty() && current(&t.0).unwrap().is_none());
    assert_eq!(crate::declare(&t.0, signer(person()), true, &no).unwrap_err().code, "not_confirmed");
    assert!(current(&t.0).unwrap().is_none() && !t.0.join("declarations").exists());
    // What the program asks in a test is refused: no dialog ever opens.
    assert_eq!(crate::declare(&t.0, signer(person()), true, &crate::consent::person).unwrap_err().code, "not_confirmed");

    crate::declare(&t.0, signer(person()), true, &YES).unwrap();
    issue(&t.0.join("test"), "F-1");
    send(&t.0.join("test"), &Pretend::says(OK), NOW).unwrap();
    assert_eq!(crate::go_live(&t.0, true, &no, NOW).unwrap_err().code, "not_confirmed");
    assert!(!open_for_real(&t.0));
    let asked = asked.borrow();
    let named = ["PERSONA DE PRUEBA", "00000000T", VERSION];
    assert!(asked.iter().all(|q| named.iter().all(|n| q.contains(n))), "{asked:?}");
    assert!(asked[0].contains("201 bis") && asked[1].contains("31 de diciembre"));
}

/// Review: an installer of an unmodified release was made to state that they integrate its components.
#[test]
fn the_declaration_says_what_is_true_of_the_signer() {
    let of = |role: &str| {
        let mut value = person();
        value["role"] = role.into();
        let signer = signer(value);
        (signer.text(NOW).unwrap(), signer.warnings().join(" "), signer.question())
    };
    let (text, warnings, question) = of("installer");
    assert!(text.contains("sin haberlo programado, modificado ni integrado"), "{text}");
    assert!(!text.contains("integra estos componentes"));
    assert!(warnings.contains("no resuelven") && question.contains("no resuelven"));
    for (role, sentence) in [("author", "ha programado o modificado"), ("integrator", "integra estos componentes")] {
        let (text, warnings, question) = of(role);
        assert!(text.contains(sentence), "{role}: {text}");
        assert!(!warnings.contains("no resuelven") && !question.contains("no resuelven"), "{role}");
    }
    let mut without = person();
    without.as_object_mut().unwrap().remove("role");
    assert!(serde_json::from_value::<Signer>(without).is_err(), "the role is not guessed");
}

#[test]
fn the_system_is_named_as_decided() {
    let text = draft().unwrap();
    let said = ["Don Verifactu", "DV", "0.2.3", "https://github.com/denya/don-verifactu"];
    assert!(said.iter().all(|s| text.contains(s)), "{text}");
}

const NEXT_YEAR: i64 = NOW + 10 * 86_400;

fn production(home: &Path, id: &str, now: i64) -> Result<(), Fail> {
    let (mut journal, config) = crate::locked(home, Env::Production)?;
    let mut request = invoice(id);
    request["environment"] = "production".into();
    request["invoice"]["issueDate"] = verifactu_core::Stamp::new(now).date().iso().into();
    seal::alta(&mut journal, &config, serde_json::from_value(request)?, now).map(drop)
}

/// Sends what is queued to a pretend AEAT and gives the header of the message.
fn header(home: &Path, now: i64) -> String {
    let aeat = Pretend::says(OK);
    send(&home.join("production"), &aeat, now).unwrap();
    let message = aeat.seen.borrow()[0].clone();
    satisfies(&message, "SuministroLR.xsd");
    message.split("</lr:Cabecera>").next().unwrap().split("<lr:Cabecera>").nth(1).unwrap().to_owned()
}

fn left(home: &Path, now: i64) -> Value {
    crate::leave::told(&Journal::open(&home.join("production")).unwrap(), now)
}

/// Art. 17.3 of the Order: without it, nobody who goes live can get out.
#[test]
fn the_notice_to_leave_goes_with_the_next_message() {
    let t = gone_live("leave");
    let no = |_: &str, _: &str| -> Result<(), Fail> { Err(crate::consent::refused()) };
    assert_eq!(crate::leave_notice(&t.0, true, &YES, NOW).unwrap_err().code, "nothing_to_leave");
    production(&t.0, "F-1", NOW).unwrap();
    header(&t.0, NOW);
    let refused = crate::leave_notice(&t.0, false, &YES, NOW).unwrap_err();
    assert!(refused.code == "not_accepted" && refused.message.contains("31-12-2026"), "{}", refused.message);
    assert_eq!(crate::leave_notice(&t.0, true, &no, NOW).unwrap_err().code, "not_confirmed");
    assert_eq!(left(&t.0, NOW), Value::Null);

    let asked = RefCell::new(String::new());
    let yes = |question: &str, _: &str| -> Result<(), Fail> {
        question.clone_into(&mut asked.borrow_mut());
        Ok(())
    };
    let told = crate::leave_notice(&t.0, true, &yes, NOW).unwrap();
    assert!(asked.borrow().contains("31-12-2026") && asked.borrow().contains("17.3"), "{asked:?}");
    // Nothing is pending and a message needs a record: it says so.
    assert!(told["note"].as_str().unwrap().contains("próximo registro"), "{told}");
    assert_eq!(left(&t.0, NOW)["state"], "waiting");

    production(&t.0, "F-2", NOW + 100).unwrap();
    let sent = header(&t.0, NOW + 100);
    assert!(
        sent.ends_with("<sf:RemisionVoluntaria><sf:FechaFinVeriFactu>31-12-2026</sf:FechaFinVeriFactu></sf:RemisionVoluntaria>"),
        "{sent}"
    );
    assert_eq!(left(&t.0, NOW + 100)["state"], "sent");
    // Until the last day everything goes on, and each message says it, next to an incident if there is one.
    production(&t.0, "F-3", NOW + 200).unwrap();
    let late = header(&t.0, NOW + 1000);
    assert!(late.contains("31-12-2026</sf:FechaFinVeriFactu><sf:Incidencia>S</sf:Incidencia>"), "{late}");

    // After it, nothing new is recorded until the person opens the real service again (art. 17.1).
    assert_eq!(left(&t.0, NEXT_YEAR)["state"], "effective");
    assert_eq!(production(&t.0, "F-4", NEXT_YEAR).unwrap_err().code, "left");
    crate::go_live(&t.0, true, &YES, NEXT_YEAR).unwrap();
    assert_eq!(left(&t.0, NEXT_YEAR), Value::Null);
    production(&t.0, "F-4", NEXT_YEAR).unwrap();
}

/// A notice that no record carried before the year ended has no effect (art. 17.3): the system is still VERI*FACTU.
#[test]
fn a_notice_that_did_not_leave_in_time_is_told_and_not_sent() {
    let t = gone_live("leave-late");
    production(&t.0, "F-1", NOW).unwrap();
    header(&t.0, NOW);
    crate::leave_notice(&t.0, true, &YES, NOW).unwrap();
    assert_eq!(left(&t.0, NEXT_YEAR)["state"], "not_sent_in_time");
    production(&t.0, "F-2", NEXT_YEAR).unwrap();
    let sent = header(&t.0, NEXT_YEAR);
    assert!(!sent.contains("FechaFinVeriFactu"), "{sent}");
}

/// Review round 3: «hasta el 31 de diciembre» did not say of which year. The words of both norms, wherever it is said.
#[test]
fn the_commitment_is_said_in_the_words_of_the_norms() {
    let words = [
        // Review of 30 December: until VERI*FACTU is compulsory, nobody has to stay (the AEAT's FAQ).
        "hasta el 6 de octubre de 2028 es un período de prueba: se puede dejar en cualquier momento",
        "hasta el 31 de diciembre del año del primer envío real y de cada año posterior en que se siga usando",
        "«se prolongará, al menos, hasta la finalización del año natural en el que se haya producido, de forma efectiva, el primer envío»",
        "«al menos hasta el final del último año en que haya funcionado como tal»",
    ];
    let t = Temp::new("commitment");
    config().save(&t.0).unwrap();
    sign(&t.0, signer(person()), NOW).unwrap();
    issue(&t.0.join("test"), "F-1");
    send(&t.0.join("test"), &Pretend::says(OK), NOW).unwrap();
    let asked = RefCell::new(String::new());
    let yes = |question: &str, _: &str| -> Result<(), Fail> {
        question.clone_into(&mut asked.borrow_mut());
        Ok(())
    };
    let refused = crate::go_live(&t.0, false, &yes, NOW).unwrap_err().message;
    crate::go_live(&t.0, true, &yes, NOW).unwrap();
    let step = crate::next_step("go-live")["what"].to_string();
    for said in [refused, asked.into_inner(), step] {
        assert!(words.iter().all(|w| said.contains(w)), "{said}");
    }
    assert!(crate::HELP.contains("primer envío real") && crate::HELP.contains("6 de octubre de 2028"));
    // Whom the program is not for is asked before anything is set up.
    assert!(["SII", "Navarra"].iter().all(|w| crate::next_step("setup")["what"].as_str().unwrap().contains(w)));
}

/// Review round 3: a missing «role» was answered in English, as a fault of the JSON.
#[test]
fn a_missing_or_wrong_role_is_asked_for() {
    for role in [None, Some("owner")] {
        let mut value = person();
        value.as_object_mut().unwrap().remove("role");
        if let Some(role) = role {
            value["role"] = role.into();
        }
        let refused = crate::signer_of(value).unwrap_err();
        assert_eq!(refused.code, "role");
        assert!(refused.message.starts_with("falta «role»: «author», «integrator» o «installer»"), "{}", refused.message);
    }
    crate::signer_of(person()).unwrap();
}

/// Review round 3: an installer was told what signing makes them answer for, which the AEAT's answers do not settle.
#[test]
fn an_installer_is_told_no_effect_that_the_aeat_does_not_settle() {
    let mut value = person();
    value["role"] = "installer".into();
    let signer = signer(value);
    for said in [signer.warnings().join(" "), signer.question()] {
        assert!(said.contains("no resuelven"), "{said}");
        assert!(!said.contains("201 bis") && !said.contains("responde de que"), "{said}");
    }
}

/// A second «leave» must not replace a notice that has taken effect, which would open the real service with no go-live.
#[test]
fn leaving_again_does_not_reopen_the_real_service() {
    let t = gone_live("leave-twice");
    production(&t.0, "F-1", NOW).unwrap();
    crate::leave_notice(&t.0, true, &YES, NOW).unwrap();
    header(&t.0, NOW);
    assert_eq!(crate::leave_notice(&t.0, true, &YES, NEXT_YEAR).unwrap_err().code, "left");
    assert_eq!(production(&t.0, "F-2", NEXT_YEAR).unwrap_err().code, "left");
}

const NEW_YEARS_EVE: i64 = 1_798_757_999; // 2026-12-31 23:59:59 in Madrid.

/// A production installation with a record sent and the notice given.
fn leaving(name: &str) -> Temp {
    let t = gone_live(name);
    production(&t.0, "F-1", NOW).unwrap();
    header(&t.0, NOW);
    crate::leave_notice(&t.0, true, &YES, NOW).unwrap();
    production(&t.0, "F-2", NOW + 100).unwrap();
    t
}

/// Closing review: with leave.json lost after the answer, the real service recorded again the next year.
#[test]
fn what_the_journal_says_of_a_notice_is_enough() {
    let t = leaving("leave-lost");
    header(&t.0, NOW + 100);
    fs::remove_file(t.0.join("production/leave.json")).unwrap_or_default();
    assert_eq!(left(&t.0, NEXT_YEAR)["state"], "effective");
    assert_eq!(production(&t.0, "F-3", NEXT_YEAR).unwrap_err().code, "left");
}

/// A batch refused whole, or an answer never received: it is not known whether the AEAT has the notice.
#[test]
fn a_notice_without_an_accepted_record_is_neither_in_effect_nor_lost() {
    let lost: fn() -> Pretend = || Pretend::fails(Class::Network, "no_answer");
    let refused: fn() -> Pretend = || Pretend::says(REJECTED);
    for (name, aeat) in [("leave-silent", lost), ("leave-refused", refused)] {
        let t = leaving(name);
        send(&t.0.join("production"), &aeat(), NOW + 100).unwrap_or(Turn::Idle);
        assert_eq!(left(&t.0, NOW + 200)["state"], "unknown", "{name}");
        assert_eq!(left(&t.0, NOW + 200)["sent"], Value::Null);
        // It goes on being said while the year lasts.
        production(&t.0, "F-3", NOW + 300).unwrap();
        let again = Pretend::says(REJECTED);
        send(&t.0.join("production"), &again, NOW + 1000).unwrap();
        assert!(again.seen.borrow()[0].contains("31-12-2026</sf:FechaFinVeriFactu>"), "{name}");
        assert_eq!(left(&t.0, NEXT_YEAR)["state"], "unknown", "{name}");
        let stopped = production(&t.0, "F-4", NEXT_YEAR).unwrap_err();
        assert!(stopped.code == "left" && stopped.message.contains("no consta"), "{}", stopped.message);
        crate::go_live(&t.0, true, &YES, NEXT_YEAR).unwrap();
        production(&t.0, "F-4", NEXT_YEAR).unwrap();
    }
}

/// Closing review: the answer to the message of 23:59:59 was counted for a notice given at 00:00:01.
#[test]
fn an_answer_counts_for_the_date_that_its_own_message_carried() {
    struct Late<'a>(&'a Path);
    impl Transport for Late<'_> {
        fn post(&self, body: &str) -> Result<String, Fail> {
            // Midnight passes and a notice is asked for while the answer is on its way.
            let refused = crate::leave_notice(self.0, true, &YES, NEW_YEARS_EVE + 2).unwrap_err();
            assert_eq!(refused.code, "left");
            Pretend::says(OK).post(body)
        }
    }
    let t = leaving("leave-midnight");
    turn(&t.0.join("production"), &config().issuer, &Late(&t.0), NEW_YEARS_EVE).unwrap();
    let told = left(&t.0, NEW_YEARS_EVE + 10);
    assert_eq!((told["endDate"].as_str(), told["state"].as_str()), (Some("31-12-2026"), Some("effective")), "{told}");
}

/// Art. 15.1 of the Order: the title, and then letters a to l «en el mismo orden en que se indica».
#[test]
fn the_declaration_has_the_title_and_the_letters_of_art_15_in_their_order() {
    let text = signer(person()).text(NOW).unwrap();
    assert!(text.starts_with("DECLARACIÓN RESPONSABLE DEL SISTEMA INFORMÁTICO DE FACTURACIÓN\n"), "{text}");
    let letters: String = text.lines().filter_map(|l| l.strip_prefix("1.")?.split_once(')')).map(|(letter, _)| letter).collect();
    assert_eq!(letters, "abcdefghijkl");
}
