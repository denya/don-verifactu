//! Properties proved for every input with Kani: `cargo kani -p verifactu-core`.
use crate::{Cents, Date, Rate, text::nif_is_valid};

fn cents() -> Cents {
    let any = Cents::new(kani::any());
    kani::assume(any.is_ok());
    any.unwrap_or_default()
}

/// An amount never leaves the range of the schema, and a sum is exact or an error.
#[kani::proof]
#[kani::unwind(4)]
fn a_sum_is_exact_or_an_error() {
    let (a, b) = (cents(), cents());
    assert!(a.get().abs() <= Cents::MAX);
    let exact = i128::from(a.get()) + i128::from(b.get());
    match Cents::sum([a, b]) {
        Ok(sum) => assert!(i128::from(sum.get()) == exact),
        Err(_) => assert!(exact.abs() > i128::from(Cents::MAX)),
    }
}

/// A tax that is accepted has the sign of its base and is never more than 10.00 EUR away from the rate.
#[kani::proof]
fn an_accepted_tax_is_near_its_rate() {
    let (base, tax) = (cents(), cents());
    if Rate::General.matches(base, tax) {
        assert!(tax.get() == 0 || (tax.get() > 0) == (base.get() > 0));
        let distance = i128::from(base.get()) * 21 - i128::from(tax.get()) * 100;
        assert!(distance.abs() < 100_100);
    }
}

/// No nine bytes make the check of a tax id panic, and what it accepts is printable ASCII.
#[kani::proof]
#[kani::unwind(10)]
fn a_valid_nif_is_ascii() {
    let nif: [u8; 9] = kani::any();
    if nif_is_valid(&nif) {
        assert!(nif.iter().all(u8::is_ascii_alphanumeric));
    }
}

/// Every day from 1970 to 9999 is a real date that leads back to the same day.
#[kani::proof]
fn a_day_leads_to_one_date() {
    let days: i64 = kani::any();
    kani::assume((0..=2_932_896).contains(&days));
    let date = Date::from_days(days);
    assert!((1970..=9999).contains(&date.year()));
    assert!(date.days() == days);
}
