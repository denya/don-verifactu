//! The shape of the VAT number of each member state (AEAT, «Validaciones y errores» v1.2.2, note 1 of section 3.1.3).

/// The code that begins the number, whether only digits follow it, and how many.
const SHAPES: [(&str, bool, &[usize]); 27] = [
    ("AT", false, &[9]),
    ("BE", true, &[10]),
    ("BG", true, &[9, 10]),
    ("CY", false, &[9]),
    ("CZ", true, &[8, 9, 10]),
    ("DE", true, &[9]),
    ("DK", true, &[8]),
    ("EE", true, &[9]),
    ("EL", true, &[9]),
    ("FI", true, &[8]),
    ("FR", false, &[11]),
    ("HR", true, &[11]),
    ("HU", true, &[8]),
    ("IE", false, &[8, 9]),
    ("IT", true, &[11]),
    ("LT", true, &[9, 12]),
    ("LU", true, &[8]),
    ("LV", true, &[11]),
    ("MT", true, &[8]),
    ("NL", false, &[12]),
    ("PL", true, &[10]),
    ("PT", true, &[9]),
    ("RO", true, &[2, 3, 4, 5, 6, 7, 8, 9, 10]),
    ("SE", true, &[12]),
    ("SI", true, &[8]),
    ("SK", true, &[10]),
    // Northern Ireland; «GB» stopped being a VAT number here on 1 February 2021, before any date that a record may have.
    ("XI", false, &[5, 9, 12]),
];

/// Whether `id` is a VAT number of the country: capitals and digits, as that state writes them.
pub(crate) fn fits(country: &str, id: &str) -> bool {
    let code = match country {
        "GR" => "EL",
        "GB" => "XI",
        other => other,
    };
    let Some(rest) = id.strip_prefix(code) else {
        return false;
    };
    SHAPES.iter().any(|(state, digits, lengths)| {
        let allowed = |b: u8| b.is_ascii_digit() || (!digits && b.is_ascii_uppercase());
        *state == code && lengths.contains(&rest.len()) && rest.bytes().all(allowed) && !(code == "RO" && rest.starts_with('0'))
    })
}
