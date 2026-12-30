use core::fmt;

use crate::Invalid;

macro_rules! display_inner {
    ($($t:ty),*) => {$(
        impl fmt::Display for $t {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.0) }
        }
    )*};
}
display_inner!(Nif, SeriesNumber, Country);

/// Free text of 1 to `MAX` characters, trimmed and without control characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text<const MAX: usize>(String);

impl<const MAX: usize> Text<MAX> {
    /// Checks and trims the text.
    pub fn new(field: &'static str, value: &str) -> Result<Self, Invalid> {
        let value = value.trim();
        if value.is_empty() {
            return Err(Invalid::new(field, "vacío"));
        }
        if value.chars().count() > MAX {
            return Err(Invalid::new(field, format!("más de {MAX} caracteres")));
        }
        if value.chars().any(|c| c.is_control() || matches!(c, '\u{FFFE}' | '\u{FFFF}')) {
            return Err(Invalid::new(field, "caracteres de control"));
        }
        Ok(Self(value.to_owned()))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Series and number of an invoice, from an alphabet that keeps the hashed string unambiguous.
///
/// The AEAT admits printable ASCII but for `"`, `'`, `<`, `>` and `=`. This program admits less: what is as safe in the name of
/// a file and in an address as on paper. `&` and `=`, which separate the fields of the hashed string, are out in any case.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeriesNumber(String);

impl SeriesNumber {
    /// Checks a series and number.
    pub fn new(value: &str) -> Result<Self, Invalid> {
        let ok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-');
        if (1..=60).contains(&value.len()) && value.bytes().all(ok) {
            Ok(Self(value.to_owned()))
        } else {
            Err(Invalid::new("number", "de 1 a 60 caracteres entre A-Z, a-z, 0-9, «/», «.», «_» y «-» (límite de este programa)"))
        }
    }

    /// The series and number.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A Spanish tax id whose control character is right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nif(String);

impl Nif {
    /// Checks a DNI, NIE, or the id of an entity.
    pub fn new(value: &str) -> Result<Self, Invalid> {
        if nif_is_valid(value.as_bytes()) {
            Ok(Self(value.to_owned()))
        } else {
            Err(Invalid::new("nif", format!("«{value}» no es un NIF válido")))
        }
    }

    /// The tax id.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether it is that of a natural person: a DNI, a NIE, or a K, L or M id; the others are of entities.
    pub fn is_person(&self) -> bool {
        self.0.starts_with(|c: char| c.is_ascii_digit() || matches!(c, 'K' | 'L' | 'M' | 'X' | 'Y' | 'Z'))
    }
}

fn digit(b: u8) -> Option<u32> {
    char::from(b).to_digit(10)
}

pub(crate) fn nif_is_valid(nif: &[u8]) -> bool {
    let [first, middle @ .., last] = nif else { return false };
    let Ok(middle) = <[u8; 7]>::try_from(middle) else { return false };
    let Some(number) = middle.iter().try_fold(0u32, |n, b| Some(n.wrapping_mul(10).wrapping_add(digit(*b)?))) else {
        return false;
    };
    let person = |lead: u32| {
        let index = usize::try_from(lead.wrapping_mul(10_000_000).wrapping_add(number) % 23).unwrap_or(usize::MAX);
        b"TRWAGMYFPDXBNJZSQVHLCKE".get(index) == Some(last)
    };
    match first {
        b'0'..=b'9' => digit(*first).is_some_and(person),
        // K, L, M: persons without a DNI or NIE; their letter follows the seven digits.
        b'X' | b'K' | b'L' | b'M' => person(0),
        b'Y' => person(1),
        b'Z' => person(2),
        b'A'..=b'H' | b'J' | b'N' | b'P'..=b'S' | b'U'..=b'W' => entity_control(middle, *first, *last),
        _ => false,
    }
}

fn entity_control(digits: [u8; 7], kind: u8, control: u8) -> bool {
    let sum = digits.iter().enumerate().fold(0u32, |sum, (i, b)| {
        let d = digit(*b).unwrap_or(0);
        let doubled = d.wrapping_mul(2);
        sum.wrapping_add(if i % 2 == 0 { (doubled / 10).wrapping_add(doubled % 10) } else { d })
    });
    let value = 10u32.wrapping_sub(sum % 10) % 10;
    let as_digit = char::from_digit(value, 10).is_some_and(|c| control == u8::try_from(c).unwrap_or(0));
    let letter = usize::try_from(value).ok().and_then(|i| b"JABCDEFGHI".get(i).copied());
    let as_letter = letter == Some(control);
    match kind {
        b'N' | b'P' | b'Q' | b'R' | b'S' | b'W' => as_letter,
        b'A' | b'B' | b'E' | b'H' => as_digit,
        _ => as_digit || as_letter,
    }
}

/// `CountryType2` of the AEAT's schema. Greece is `GR` and the United Kingdom `GB`, not `EL` and `UK`.
const COUNTRIES: &str = "\
    AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AZ BA BB BD BE BF BG BH BI BJ BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD \
    CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG ER ES ET FI FJ FK FM FO FR GA GB GD GE \
    GG GH GI GL GM GN GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM \
    KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MG MH MK ML MM MN MO MP MR MS MT MU MV MW MX MY MZ \
    NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA QU RE RO RS RU RW SA SB SC SD \
    SE SG SH SI SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ \
    VA VC VE VG VI VN VU WF WS XB XG XN XU YE YT ZA ZM ZW";

/// A country code that the AEAT admits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Country(String);

impl Country {
    /// Looks the code up in the list of the AEAT.
    pub fn new(value: &str) -> Result<Self, Invalid> {
        if COUNTRIES.split(' ').any(|code| code == value) {
            Ok(Self(value.to_owned()))
        } else {
            Err(Invalid::new("country", "no está en la lista de países de la AEAT (Grecia es GR; Reino Unido, GB)"))
        }
    }

    /// The code.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
