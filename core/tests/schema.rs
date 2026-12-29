//! Every kind of record against the AEAT's own XSD, with `xmllint`, and the rules between fields.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::wildcard_imports,
    reason = "a test stops at the first surprise"
)]
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, Stdio};

use verifactu_core::*;

fn id(number: &str) -> InvoiceId {
    InvoiceId {
        issuer: Nif::new("89890001K").unwrap(),
        number: SeriesNumber::new(number).unwrap(),
        date: Date::parse("d", "2026-12-29").unwrap(),
    }
}

fn cents(n: i64) -> Cents {
    Cents::new(n).unwrap()
}

fn line(regime: Regime, tax: Tax) -> Line {
    Line { regime, base: cents(10_000), tax }
}

fn vat21() -> Line {
    line(Regime::General, Tax::Charged { rate: Rate::General, tax: cents(2100) })
}

fn local() -> Party {
    Party { name: Text::new("n", "Ñandú & <Cía>").unwrap(), id: PartyId::Nif(Nif::new("89890002E").unwrap()) }
}

fn abroad(kind: IdKind) -> Party {
    let (country, id) = (Country::new("DE").unwrap(), Text::new("id", "DE123456789").unwrap());
    Party { name: Text::new("n", "GmbH").unwrap(), id: PartyId::Foreign { country, kind, id } }
}

fn greek() -> Party {
    let (country, id) = (Country::new("GR").unwrap(), Text::new("id", "EL123456789").unwrap());
    Party { name: Text::new("n", "EPE").unwrap(), id: PartyId::Foreign { country, kind: IdKind::Vat, id } }
}

fn parts(kind: Kind, recipient: impl Into<Option<Party>>, lines: Vec<Line>) -> AltaParts {
    AltaParts {
        id: id("F-2026-001"),
        issuer_name: Text::new("n", "EMISOR DE PRUEBA").unwrap(),
        kind,
        operation_date: Some(Date::parse("d", "2026-12-01").unwrap()),
        description: Text::new("d", "Servicios ]]> de consultoría").unwrap(),
        recipient: recipient.into(),
        lines,
    }
}

fn software() -> Software {
    Software {
        producer: Text::new("p", "PRODUCTOR").unwrap(),
        producer_nif: Nif::new("89890001K").unwrap(),
        name: Text::new("n", "Verifactu").unwrap(),
        id: Text::new("i", "V1").unwrap(),
        version: Text::new("v", "0.1.0").unwrap(),
        installation: Text::new("i", "prueba-1").unwrap(),
    }
}

fn corrective(code: RectifyCode, how: Rectified) -> Kind {
    Kind::Corrective { code, how, of: vec![id("F-2026-000")] }
}

#[test]
fn every_kind_of_record_satisfies_the_schema() {
    let exempt = |regime, e| line(regime, Tax::Exempt(e));
    let minus =
        Line { regime: Regime::General, base: cents(-10_000), tax: Tax::Charged { rate: Rate::General, tax: cents(-2100) } };
    let substitution = Rectified::BySubstitution { base: cents(10_000), tax: cents(2100) };
    let place = line(Regime::General, Tax::NotSubject(NoSubject::Place));
    let cases = [
        parts(Kind::Complete, local(), vec![vat21(), line(Regime::General, Tax::Reverse)]),
        parts(Kind::Complete, abroad(IdKind::Vat), vec![place, line(Regime::General, Tax::NotSubject(NoSubject::Law))]),
        parts(Kind::Complete, abroad(IdKind::Vat), vec![exempt(Regime::General, Exemption::Art25)]),
        parts(Kind::Complete, abroad(IdKind::Other), vec![exempt(Regime::Export, Exemption::Art21)]),
        // Greece writes «EL»: the record leaves the country out, which the schema allows for any identification.
        parts(Kind::Complete, greek(), vec![exempt(Regime::General, Exemption::Art25)]),
        parts(Kind::Simplified, None, vec![vat21()]),
        parts(corrective(RectifyCode::R1, Rectified::ByDifference), local(), vec![minus]),
        parts(corrective(RectifyCode::R4, substitution), local(), vec![vat21()]),
        parts(corrective(RectifyCode::R5, Rectified::ByDifference), None, vec![minus]),
    ];
    let (software, reference) = (software(), Text::new("r", "1").unwrap());
    let at = Stamp::new(1_798_542_000);
    let mut records = String::new();
    let mut previous: Option<Link> = None;
    let mut push = |sealed: Sealed| {
        write!(records, "<lr:RegistroFactura>{}</lr:RegistroFactura>", sealed.xml).unwrap();
        Some(sealed.link)
    };
    let corrections = [Correction::None, Correction::OfAccepted, Correction::OfRejected, Correction::OfRejectedCorrection];
    for (case, correction) in cases.into_iter().zip(corrections.into_iter().cycle()) {
        let alta = Alta::new(case).unwrap();
        previous = push(seal(&alta, correction, &software, previous.as_ref(), &reference, at));
    }
    for state in [(Prior::Held, Rejected::No), (Prior::NotHeld, Rejected::Yes)] {
        previous = push(seal_cancellation(&id("F-2026-001"), state, &software, previous.as_ref(), &reference, at));
    }
    let ns = "https://www2.agenciatributaria.gob.es/static_files/common/internet/dep/aplicaciones/es/aeat/tike/cont/ws";
    let message = format!(
        "<lr:RegFactuSistemaFacturacion xmlns:lr=\"{ns}/SuministroLR.xsd\" xmlns:sf=\"{ns}/SuministroInformacion.xsd\"><lr:Cabecera><sf:ObligadoEmision><sf:NombreRazon>E</sf:NombreRazon><sf:NIF>89890001K</sf:NIF></sf:ObligadoEmision></lr:Cabecera>{records}</lr:RegFactuSistemaFacturacion>"
    );
    let schema = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/aeat/SuministroLR.xsd");
    let catalog = concat!(env!("CARGO_MANIFEST_DIR"), "/../contracts/aeat/catalog.xml");
    let mut lint = Command::new("xmllint")
        .args(["--nonet", "--noout", "--schema", schema, "-"])
        .env("XML_CATALOG_FILES", catalog)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    lint.stdin.take().unwrap().write_all(message.as_bytes()).unwrap();
    let out = lint.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn rules_between_fields() {
    let refused = |p: AltaParts, field: &str| assert_eq!(Alta::new(p).unwrap_err().field, field);
    refused(parts(Kind::Complete, None, vec![vat21()]), "recipient");
    refused(parts(Kind::Simplified, local(), vec![vat21()]), "recipient");
    refused(parts(Kind::Complete, local(), vec![]), "lines");
    refused(parts(Kind::Complete, local(), vec![vat21(); 13]), "lines");
    refused(parts(Kind::Complete, local(), vec![line(Regime::Export, Tax::Reverse)]), "lines");
    refused(parts(Kind::Complete, local(), vec![line(Regime::General, Tax::Exempt(Exemption::Art21))]), "lines");
    refused(parts(Kind::Complete, local(), vec![line(Regime::General, Tax::Exempt(Exemption::Art25))]), "lines");
    let wrong = line(Regime::General, Tax::Charged { rate: Rate::General, tax: cents(9000) });
    refused(parts(Kind::Complete, local(), vec![wrong]), "lines");
    let big = Line { regime: Regime::General, base: cents(400_000), tax: Tax::NotSubject(NoSubject::Law) };
    refused(parts(Kind::Simplified, None, vec![big]), "lines");
    let mut late = parts(Kind::Complete, local(), vec![vat21()]);
    late.operation_date = Some(Date::parse("d", "2026-12-30").unwrap());
    refused(late, "operationDate");
    let mut old = parts(Kind::Complete, local(), vec![vat21()]);
    old.id.date = Date::parse("d", "2024-10-27").unwrap();
    old.operation_date = None;
    refused(old, "issueDate");
    // Error 1126: with country ES, only a passport or «not in the census».
    let mut at_home = abroad(IdKind::National);
    at_home.id =
        PartyId::Foreign { country: Country::new("ES").unwrap(), kind: IdKind::National, id: Text::new("id", "1").unwrap() };
    refused(parts(Kind::Complete, at_home, vec![vat21()]), "recipient");
    let good = Alta::new(parts(Kind::Complete, local(), vec![vat21(), vat21()])).unwrap();
    assert_eq!((good.tax().get(), good.total().get()), (4200, 24_200));
}

/// The list in the program is the one in the schema, both ways.
#[test]
fn countries_are_those_of_the_schema() {
    let schema = include_str!("../../contracts/aeat/SuministroInformacion.xsd");
    let list = schema.split("name=\"CountryType2\"").nth(1).unwrap().split("</simpleType>").next().unwrap();
    let admitted: Vec<&str> = list.split("enumeration value=\"").skip(1).map(|rest| &rest[..2]).collect();
    assert!(admitted.len() > 200);
    let letters = || 'A'..='Z';
    for code in letters().flat_map(|a| letters().map(move |b| format!("{a}{b}"))) {
        assert_eq!(Country::new(&code).is_ok(), admitted.contains(&code.as_str()), "{code}");
    }
    assert!(Country::new("").is_err() && Country::new("DE ES").is_err());
}

#[test]
fn amounts_scale_to_the_nearest_cent_halves_away_from_zero() {
    let scaled = |cents: i64, n: u32, d: u32| verifactu_core::Cents::new(cents).unwrap().scaled(n, d).unwrap().get();
    // 21 % of 0.50 is 10.5 cents; 4 % of 58.97 is 235.88 cents.
    assert_eq!([scaled(50, 2100, 10_000), scaled(-50, 2100, 10_000)], [11, -11]);
    assert_eq!([scaled(5_897, 400, 10_000), scaled(2, 1, 4), scaled(-2, 1, 4), scaled(1, 1, 3)], [236, 1, -1, 0]);
    // A quantity of 2.5 units at 0.01 and a whole one.
    assert_eq!([scaled(1, 2_500, 1_000), scaled(1_999, 3_000, 1_000)], [3, 5_997]);
    assert!(verifactu_core::Cents::new(verifactu_core::Cents::MAX).unwrap().scaled(2, 1).is_err());
}

/// Errors 1198, 1237 and 1238: only a charged or reversed line states a rate and a quota, and a reversed one states zero.
#[test]
fn a_line_states_a_rate_only_where_the_aeat_takes_one() {
    let written = |tax| {
        let alta = Alta::new(parts(Kind::Complete, local(), vec![line(Regime::General, tax)])).unwrap();
        let reference = Text::new("r", "1").unwrap();
        seal(&alta, Correction::None, &software(), None, &reference, Stamp::new(1_798_542_000)).xml
    };
    for untaxed in [Tax::NotSubject(NoSubject::Law), Tax::NotSubject(NoSubject::Place), Tax::Exempt(Exemption::Art20)] {
        let xml = written(untaxed);
        assert!(!xml.contains("TipoImpositivo") && !xml.contains("CuotaRepercutida"), "{xml}");
    }
    let reversed = written(Tax::Reverse);
    assert!(reversed.contains("<sf:TipoImpositivo>0.00</sf:TipoImpositivo>"), "{reversed}");
    assert!(reversed.contains("<sf:CuotaRepercutida>0.00</sf:CuotaRepercutida>"), "{reversed}");
}

/// Errors 1254 and 1255: which code a number of Northern Ireland begins with depends on the date of the operation.
#[test]
fn a_uk_vat_number_goes_by_the_date_of_the_operation() {
    let admitted = |number: &str, operation: Option<&str>| {
        let (country, id) = (Country::new("GB").unwrap(), Text::new("id", number).unwrap());
        let party = Party { name: Text::new("n", "Ltd").unwrap(), id: PartyId::Foreign { country, kind: IdKind::Vat, id } };
        let mut p = parts(Kind::Complete, party, vec![vat21()]);
        p.operation_date = operation.map(|d| Date::parse("d", d).unwrap());
        Alta::new(p).is_ok()
    };
    for (operation, gb, xi) in
        [("2020-12-31", true, false), ("2021-01-01", true, true), ("2021-01-31", true, true), ("2021-02-01", false, true)]
    {
        assert_eq!(admitted("GB123456789", Some(operation)), gb, "GB on {operation}");
        assert_eq!(admitted("XI123456789", Some(operation)), xi, "XI on {operation}");
    }
    // With no date of operation, the date of issue counts.
    assert!(!admitted("GB123456789", None) && admitted("XI123456789", None));
    // The old numbers have the same lengths.
    assert!(admitted("GBGD001", Some("2020-06-01")) && !admitted("GB123456", Some("2020-06-01")));
}

/// The codes whose condition names a second field: that field is changed here, the rest stays.
#[test]
fn what_one_field_allows_depends_on_another() {
    let good = |kind: Kind, recipient: Option<Party>, line: Line| Alta::new(parts(kind, recipient, vec![line])).is_ok();
    let exempt = |regime, e| line(regime, Tax::Exempt(e));
    let of = |code| corrective(code, Rectified::ByDifference);
    let at_home = || {
        let (country, id) = (Country::new("ES").unwrap(), Text::new("id", "89890002E").unwrap());
        Party { name: Text::new("n", "SIN CENSO").unwrap(), id: PartyId::Foreign { country, kind: IdKind::Unregistered, id } }
    };
    // 1191 and 1192: the kind of correction limits how the customer is identified.
    for (code, vat, passport) in [(RectifyCode::R1, true, true), (RectifyCode::R2, true, false), (RectifyCode::R3, false, false)]
    {
        assert_eq!(good(of(code), Some(abroad(IdKind::Vat)), vat21()), vat, "{code:?} VAT");
        assert_eq!(good(of(code), Some(abroad(IdKind::Passport)), vat21()), passport, "{code:?} passport");
        assert!(good(of(code), Some(local()), vat21()) && good(of(code), Some(at_home()), vat21()), "{code:?}");
    }
    // 1156: no VAT identification, nor any other, on a simplified invoice.
    assert!(!good(Kind::Simplified, Some(abroad(IdKind::Vat)), vat21()));
    assert!(!good(of(RectifyCode::R5), Some(abroad(IdKind::Vat)), vat21()));
    // 1197: reverse charge by the type of invoice.
    let reverse = || line(Regime::General, Tax::Reverse);
    assert!(good(Kind::Complete, Some(local()), reverse()) && good(of(RectifyCode::R1), Some(local()), reverse()));
    assert!(!good(Kind::Simplified, None, reverse()) && !good(of(RectifyCode::R5), None, reverse()));
    // 1199 and 1286: the exemption by the regime.
    for e in [Exemption::Art21, Exemption::Art22] {
        assert!(!good(Kind::Complete, Some(local()), exempt(Regime::General, e)));
        assert!(good(Kind::Complete, Some(local()), exempt(Regime::Export, e)));
    }
    assert!(!good(Kind::Complete, Some(local()), line(Regime::Export, Tax::NotSubject(NoSubject::Law))));
    assert!(!good(Kind::Complete, Some(local()), line(Regime::Export, vat21().tax)));
    // 1289: E5 by the identification of the customer.
    assert!(good(Kind::Complete, Some(abroad(IdKind::Vat)), exempt(Regime::General, Exemption::Art25)));
    assert!(!good(Kind::Complete, Some(local()), exempt(Regime::General, Exemption::Art25)));
    // 1142: the tax is checked against the rate, except where the kind of correction puts it aside.
    let wrong = || line(Regime::General, Tax::Charged { rate: Rate::General, tax: cents(9000) });
    for (code, admitted) in [(RectifyCode::R1, false), (RectifyCode::R2, true), (RectifyCode::R3, true)] {
        let substitution = corrective(code, Rectified::BySubstitution { base: cents(10_000), tax: cents(2100) });
        assert_eq!(good(substitution, Some(local()), wrong()), admitted, "{code:?}");
    }
    assert!(good(of(RectifyCode::R1), Some(local()), wrong()), "by difference");
    // 1150: the ceiling is that of F2 alone.
    let big = || Line { regime: Regime::General, base: cents(400_000), tax: Tax::NotSubject(NoSubject::Law) };
    assert!(!good(Kind::Simplified, None, big()));
    assert!(good(Kind::Complete, Some(local()), big()) && good(of(RectifyCode::R5), None, big()));
    // 1138: from 100 million the record needs a field that this program does not write.
    let huge = Line { regime: Regime::General, base: cents(10_000_000_000), tax: Tax::NotSubject(NoSubject::Law) };
    assert!(!good(Kind::Complete, Some(local()), huge));
}
