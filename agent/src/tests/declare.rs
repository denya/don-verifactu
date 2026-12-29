//! Who signs the declaración responsable, and what the signature changes. All data is made up.
use super::*;
use crate::declaration::{Source, WARNINGS, current, draft, sign};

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
