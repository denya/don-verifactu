//! Who signs the declaración responsable, and what the signature changes. All data is made up.
use super::*;
use crate::declaration::{Source, WARNINGS, current, draft, sign};
use crate::issue::{IssueRequest, issue as run};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn person() -> Value {
    json!({
        "name": "PERSONA DE PRUEBA", "nif": "00000000T", "address": "Calle Inventada 1, 08001 Barcelona",
        "place": "Barcelona, España",
    })
}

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
    let unsigned = |home: &Path| {
        let blockers = go_live_blockers(home, &Config::load(home).unwrap()).unwrap();
        blockers.iter().any(|b| b.starts_with("declaration:"))
    };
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
fn signing_anew_keeps_what_was_signed_before() {
    let t = installation("again");
    sign(&t.0, signer(person()), NOW).unwrap();
    let mut moved = person();
    moved["address"] = "Calle Inventada 2, 08002 Barcelona".into();
    sign(&t.0, signer(moved), NOW + 100).unwrap();
    let kept = fs::read_to_string(t.0.join(format!("declarations/{VERSION}-replaced-{}.json", NOW + 100))).unwrap();
    assert!(kept.contains("Calle Inventada 1"));
    assert!(current(&t.0).unwrap().unwrap().text.contains("Calle Inventada 2"));
}

#[test]
fn the_declaration_of_the_release_comes_before_the_local_one() {
    let t = installation("release");
    sign(&t.0, signer(person()), NOW).unwrap();
    let declared = declaration::signed_release().or_local(&t.0).unwrap().unwrap();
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
    let warnings = WARNINGS.join(" ");
    assert!(warnings.contains("201 bis") && warnings.contains("Si solo instala") && warnings.contains("no resuelven"));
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
            "customer": { "name": "CLIENTE", "nif": "A28015865", "address": "Calle 2, 28013 Madrid" },
            "lines": [{ "description": "Consultoría", "unitPriceCents": 10_000, "rateBps": 2100 }],
        });
        if let Some(number) = corrects {
            request["corrects"] = json!({ "number": number, "reason": "R1", "explanation": "Descuento" });
            request["lines"][0]["unitPriceCents"] = (-1000).into();
        }
        let config = Config::load(&t.0)?;
        let request: IssueRequest = serde_json::from_value(request)?;
        run(&mut Journal::open(&dir(environment))?, &config, address, &request, NOW)
    };
    let why = |accepted| crate::go_live(&t.0, accepted).unwrap_err();

    assert_eq!(make("production", "a", None).unwrap_err().code, "not_live");
    assert!(why(true).message.contains("declaration:") && why(true).message.contains("test:"));
    sign(&t.0, signer(person()), NOW).unwrap();
    make("test", "rehearsal", None).unwrap();
    send(&dir("test"), &Pretend::says(OK), NOW).unwrap();
    assert_eq!(why(false).code, "not_accepted");
    crate::go_live(&t.0, true).unwrap();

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
    let example = include_str!("../../../contracts/declare.example.json");
    let text = serde_json::from_str::<Signer>(example).unwrap().text(NOW).unwrap();
    assert!(text.contains("NOMBRE Y APELLIDOS DE EJEMPLO"));
    let cancel = include_str!("../../../contracts/cancel.example.json");
    serde_json::from_str::<crate::input::CancelRequest>(cancel).unwrap();
}
