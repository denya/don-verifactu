//! The rules against the AEAT's published examples and against exhaustive or generated inputs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::wildcard_imports,
    reason = "a test stops at the first surprise"
)]
use verifactu_core::*;

const V1: &str = "3C464DAF61ACB827C65FDA19F352A4E3BDC2C640E9E9FC4CC058073F38F12F60";
const V2: &str = "F7B94CFD8924EDFF273501B01EE5153E4CE8F259766F88CF6ACB8935802A2B97";
const V3: &str = "177547C0D57AC74748561D054A9CEC14B4C4EA23D1BEFD6F2E69E3A388F90C68";

fn alta<'a>(number: &'a str, previous: &'a str, at: &'a str) -> AltaFields<'a> {
    let (issuer, date, kind) = ("89890001K", "01-01-2024", "F1");
    AltaFields { issuer, number, date, kind, tax: "12.35", total: "123.45", previous, at }
}

#[test]
fn official_hash_vectors() {
    assert_eq!(alta("12345678/G33", "", "2024-01-01T19:20:30+01:00").hash().as_str(), V1);
    assert_eq!(alta("12345679/G34", V1, "2024-01-01T19:20:35+01:00").hash().as_str(), V2);
    assert_eq!(alta(" 12345679/G34 ", V1, "2024-01-01T19:20:35+01:00").hash().as_str(), V2, "values are trimmed");
    let cancel = CancelFields {
        issuer: "89890001K",
        number: "12345679/G34",
        date: "01-01-2024",
        previous: V2,
        at: "2024-01-01T19:20:40+01:00",
    };
    assert_eq!(cancel.hash().as_str(), V3);
}

#[test]
fn every_date_from_1970_to_2200_round_trips() {
    let mut last = String::new();
    for days in 0..84_371 {
        let date = Date::from_days(days);
        assert_eq!(date.days(), days);
        assert_eq!(Date::parse("d", &date.iso()).unwrap(), date);
        assert!(date.iso() > last);
        last = date.iso();
    }
    assert_eq!(last, "2200-12-31");
    for bad in ["2025-02-29", "2025-13-01", "2025-00-10", "2025-04-31", "25-01-01", "2025/01/01", "+025-01-01", "é025-01-0"] {
        assert!(Date::parse("d", bad).is_err(), "{bad}");
    }
}

#[test]
fn stamps_follow_summer_time() {
    let at = |unix, zone| Stamp::new(unix, zone).to_string();
    // 2026: summer time from 29 March to 25 October, 01:00 UTC.
    assert_eq!(at(1_774_745_999, Zone::Peninsula), "2026-03-29T01:59:59+01:00");
    assert_eq!(at(1_774_746_000, Zone::Peninsula), "2026-03-29T03:00:00+02:00");
    assert_eq!(at(1_792_889_999, Zone::Peninsula), "2026-10-25T02:59:59+02:00");
    assert_eq!(at(1_792_890_000, Zone::Peninsula), "2026-10-25T02:00:00+01:00");
    assert_eq!(at(1_774_745_999, Zone::Canarias), "2026-03-29T00:59:59+00:00");
    // The local date, not the one of UTC.
    assert_eq!(Stamp::new(1_798_758_000, Zone::Peninsula).date().iso(), "2027-01-01");
    assert_eq!(Stamp::new(1_798_758_000, Zone::Canarias).date().iso(), "2026-12-31");
}

#[test]
fn money_is_exact() {
    for (cents, text) in [(0, "0.00"), (5, "0.05"), (-5, "-0.05"), (-12_345, "-123.45"), (Cents::MAX, "999999999999.99")] {
        assert_eq!(Cents::new(cents).unwrap().to_string(), text);
    }
    assert!(Cents::new(Cents::MAX + 1).is_err());
    assert!(Cents::new(i64::MIN).is_err());
    assert!(Cents::sum([Cents::new(Cents::MAX).unwrap(), Cents::new(1).unwrap()]).is_err());
}

#[test]
fn tax_ids() {
    for good in ["89890001K", "12345678Z", "X1234567L", "Y1234567X", "Z1234567R", "A28015865", "Q2826000H", "B65410011"] {
        assert!(Nif::new(good).is_ok(), "{good}");
    }
    for bad in ["", "12345678A", "12345678z", "1234567Z", "A28015866", "Q28260008", "ñ2345678Z", "I1234567L"] {
        assert!(Nif::new(bad).is_err(), "{bad}");
    }
}

#[test]
fn numbers_cannot_forge_the_hashed_string() {
    for bad in ["", "A&FechaExpedicionFactura=01-01-2024", "A=1", "A 1", "Ñ1", "<x>", &"9".repeat(61)] {
        assert!(SeriesNumber::new(bad).is_err(), "{bad}");
    }
    assert!(SeriesNumber::new("F-2026/001").is_ok());
}

#[test]
fn qr_address() {
    let id = InvoiceId {
        issuer: Nif::new("89890001K").unwrap(),
        number: SeriesNumber::new("12345678/G33").unwrap(),
        date: Date::parse("d", "2025-01-01").unwrap(),
    };
    let total = Cents::new(24_140).unwrap();
    let query = "/wlpl/TIKE-CONT/ValidarQR?nif=89890001K&numserie=12345678%2FG33&fecha=01-01-2025&importe=241.40";
    assert_eq!(qr_url(Environment::Test, &id, total), format!("https://prewww2.aeat.es{query}"));
    assert_eq!(qr_url(Environment::Production, &id, total), format!("https://www2.agenciatributaria.gob.es{query}"));
}
