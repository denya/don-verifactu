//! What a person may add to the paper of their invoices: a logo, a colour, how to pay them and how to reach them. None of it
//! enters the VERI*FACTU record. What one invoice was printed with is kept in its document, so that a later change does
//! not touch it.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use verifactu_core::{Date, Text};

use crate::config::write;
use crate::fail::{Class, Fail};
use crate::journal::sha256;
use crate::logo;
use crate::pdf::printable;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Style {
    /// A file when a person says it; the name of the copy that is kept when the program does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) logo: Option<String>,
    /// `#rrggbb` for the headings, the rule over the table and the total.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) iban: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) phone: Option<String>,
    /// Of one invoice only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) due_date: Option<String>,
    /// What the payer is to quote. Of one invoice only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reference: Option<String>,
}

/// A style that was checked, the copy of its logo that is still to be written, and what to tell the person.
pub(crate) struct Chosen {
    pub(crate) style: Style,
    pub(crate) logo: Option<Vec<u8>>,
    pub(crate) warnings: Vec<String>,
}

fn invalid(field: &'static str, message: impl Into<String>) -> Fail {
    Fail::new(Class::InvalidInput, field, message)
}

fn kept_file(home: &Path) -> PathBuf {
    home.join("style.json")
}

/// Where the copy of a logo is kept.
pub(crate) fn logo_file(home: &Path, name: &str) -> PathBuf {
    home.join("logos").join(name)
}

fn settings(home: &Path) -> Result<Style, Fail> {
    match fs::read(kept_file(home)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Style::default()),
        Err(e) => Err(e.into()),
    }
}

fn text<const MAX: usize>(field: &'static str, value: &str) -> Result<String, Fail> {
    let value = Text::<MAX>::new(field, value)?.as_str().to_owned();
    match value.chars().find(|c| !printable(*c)) {
        Some(c) => Err(invalid(field, format!("la fuente de la factura no tiene el carácter «{c}»"))),
        None => Ok(value),
    }
}

/// An IBAN in groups of four, if its check digits are right (ISO 13616).
fn iban(value: &str) -> Result<String, Fail> {
    let bare: String = value.chars().filter(|c| !c.is_whitespace()).map(|c| c.to_ascii_uppercase()).collect();
    let shaped = (15..=34).contains(&bare.len())
        && bare.chars().all(|c| c.is_ascii_alphanumeric())
        && bare.chars().take(2).all(|c| c.is_ascii_alphabetic())
        && bare.chars().skip(2).take(2).all(|c| c.is_ascii_digit());
    // The first four go to the end, a letter counts from 10, and the whole leaves 1 when divided by 97.
    let rest = bare.chars().skip(4).chain(bare.chars().take(4)).filter_map(|c| c.to_digit(36)).fold(0_u32, |rest, d| {
        let shift = if d > 9 { 100 } else { 10 };
        rest.saturating_mul(shift).saturating_add(d) % 97
    });
    if !shaped || rest != 1 {
        return Err(invalid("iban", "no es un IBAN: los dígitos de control no cuadran"));
    }
    let groups: Vec<String> = bare.chars().collect::<Vec<_>>().chunks(4).map(|g| g.iter().collect()).collect();
    Ok(groups.join(" "))
}

/// How much two colours differ in lightness, from 1 to 21 (WCAG 2, relative luminance of sRGB).
#[allow(clippy::float_arithmetic, reason = "luminance is a fraction")]
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let light = |colour: [f32; 3]| {
        let [r, g, b] = colour.map(|c| if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The accent, if words in it can be read on the white page and on the tint of the total.
fn accent(value: &str, warnings: &mut Vec<String>) -> Result<Option<String>, Fail> {
    const TINT: [f32; 3] = [0.902, 0.9529, 0.9333];
    let colour = logo::colour(value).ok_or_else(|| invalid("accent", "un color como «#006453»"))?;
    // The tint is darker than the page: what reads on it reads on white.
    if contrast(colour, TINT) < 4.5 {
        warnings.push(format!("el color «{value}» no se lee bien sobre el papel (contraste menor de 4,5): se usa el de siempre"));
        return Ok(None);
    }
    Ok(Some(value.to_ascii_lowercase()))
}

/// The logo of a file: the name that its copy takes, and its bytes.
fn take(path: &str) -> Result<(String, Vec<u8>), Fail> {
    let bytes = fs::read(path).map_err(|e| invalid("logo", format!("no se puede leer «{path}»: {e}")))?;
    let (_, extension) = logo::read(&bytes)?;
    Ok((format!("{}.{extension}", sha256(&bytes)), bytes))
}

/// Checks what a person said. An empty text takes a thing away.
fn check(said: &Style, mut base: Style) -> Result<Chosen, Fail> {
    let (mut warnings, mut logo) = (Vec::new(), None);
    let given = |value: &Option<String>| value.as_deref().filter(|v| !v.is_empty()).map(str::to_owned);
    if let Some(path) = &said.logo {
        base.logo = match given(&said.logo) {
            Some(_) => {
                let (name, bytes) = take(path)?;
                logo = Some(bytes);
                Some(name)
            }
            None => None,
        };
    }
    if let Some(value) = &said.accent {
        base.accent = given(&said.accent).map(|_| accent(value, &mut warnings)).transpose()?.flatten();
    }
    if let Some(value) = &said.iban {
        base.iban = given(&said.iban).map(|_| iban(value)).transpose()?;
    }
    if let Some(value) = &said.email {
        base.email = given(&said.email).map(|_| text::<100>("email", value)).transpose()?;
    }
    if let Some(value) = &said.phone {
        base.phone = given(&said.phone).map(|_| text::<30>("phone", value)).transpose()?;
    }
    if let Some(value) = &said.due_date {
        base.due_date = given(&said.due_date).map(|_| Date::parse("dueDate", value).map(Date::iso)).transpose()?;
    }
    if let Some(value) = &said.reference {
        base.reference = given(&said.reference).map(|_| text::<70>("reference", value)).transpose()?;
    }
    Ok(Chosen { style: base, logo, warnings })
}

/// What one invoice is printed with: the settings, and over them what its request says.
pub(crate) fn of(home: &Path, said: Option<&Style>) -> Result<Chosen, Fail> {
    check(said.unwrap_or(&Style::default()), settings(home)?)
}

/// Keeps the copy of a logo, under the name of its content.
pub(crate) fn keep_logo(home: &Path, name: &str, bytes: &[u8]) -> Result<(), Fail> {
    let dir = home.join("logos");
    fs::create_dir_all(&dir)?;
    write(&dir, name, bytes)
}

/// `verifactu style`: replaces the settings by what is said, checked.
pub(crate) fn set(home: &Path, said: &Style) -> Result<Chosen, Fail> {
    if said.due_date.is_some() || said.reference.is_some() {
        return Err(invalid("print", "«dueDate» y «reference» son de una factura: van en «print» de su petición"));
    }
    let chosen = check(said, Style::default())?;
    if let (Some(name), Some(bytes)) = (&chosen.style.logo, &chosen.logo) {
        keep_logo(home, name, bytes)?;
    }
    write(home, "style.json", &serde_json::to_vec_pretty(&chosen.style)?)?;
    Ok(chosen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_digits_of_an_iban_are_checked() {
        // Made up, with the check digits that ISO 13616 asks for.
        assert_eq!(iban("es82 0000 0000 0000 0000 0000").unwrap(), "ES82 0000 0000 0000 0000 0000");
        assert_eq!(iban("GB82WEST12345698765432").unwrap(), "GB82 WEST 1234 5698 7654 32");
        for bad in ["ES81 0000 0000 0000 0000 0000", "ES00", "1282000000000000000", "ES82-0000-0000-0000-0000-0000", ""] {
            assert!(iban(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_accent_that_cannot_be_read_gives_way_to_the_usual_one() {
        let mut warnings = Vec::new();
        assert_eq!(accent("#1A237E", &mut warnings).unwrap().as_deref(), Some("#1a237e"));
        assert_eq!(accent("#ffcc00", &mut warnings).unwrap(), None);
        assert_eq!(warnings.len(), 1);
        assert!(accent("blue", &mut warnings).is_err());
        assert!((contrast([0.0; 3], [1.0; 3]) - 21.0).abs() < 0.01);
    }
}
