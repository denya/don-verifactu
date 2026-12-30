//! What a person may add to the paper of their invoices: a logo, a colour, how to pay them and how to reach them. None of it
//! enters the VERI*FACTU record. What one invoice was printed with is kept in its document, so that a later change does
//! not touch it.
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use verifactu_core::{Date, Text};

use crate::config::write;
use crate::fail::{Class, Fail};
use crate::fonts::{self, Fonts};
use crate::journal::sha256;
use crate::logo;
use crate::tidy;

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
    /// Font files for scripts that the built-in font does not have; files or names of copies, as with the logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) fonts: Option<Vec<String>>,
    /// Of one invoice only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) due_date: Option<String>,
    /// What the payer is to quote. Of one invoice only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reference: Option<String>,
}

/// A copy of a file of the person that is still to be written: its folder, its name and its bytes.
pub(crate) struct Copied {
    folder: &'static str,
    name: String,
    bytes: Vec<u8>,
}

/// A style that was checked, the copies that are still to be written, and what to tell the person.
pub(crate) struct Chosen {
    pub(crate) style: Style,
    pub(crate) copies: Vec<Copied>,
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

/// The fonts of a style, from the copies that were kept of them or are about to be.
pub(crate) fn loaded(home: &Path, style: &Style, copies: &[Copied]) -> Result<Fonts, Fail> {
    let read = |name: &String| {
        if let Some(copy) = copies.iter().find(|c| c.name == *name) {
            return Ok(copy.bytes.clone());
        }
        let file = home.join("fonts").join(name);
        fs::read(&file).map_err(|e| Fail::new(Class::Store, "font", format!("falta «{}»: {e}", file.display())))
    };
    Ok(Fonts(style.fonts.iter().flatten().map(read).collect::<Result<_, _>>()?))
}

/// The fonts that the settings name.
pub(crate) fn fonts(home: &Path) -> Result<Fonts, Fail> {
    loaded(home, &settings(home)?, &[])
}

fn settings(home: &Path) -> Result<Style, Fail> {
    match fs::read(kept_file(home)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Style::default()),
        Err(e) => Err(e.into()),
    }
}

fn text<const MAX: usize>(field: &'static str, value: &str, fonts: &Fonts) -> Result<String, Fail> {
    let value = Text::<MAX>::new(field, &tidy::field(field, value))?.as_str().to_owned();
    fonts.require(field, &value)?;
    Ok(value)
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
    let colour = logo::colour(value).ok_or_else(|| invalid("accent", "un color como «#006453»"))?;
    // The tint is darker than the page: what reads on it reads on white.
    if contrast(colour, logo::tint(colour)) < 4.5 {
        warnings.push(format!("el color «{value}» no se lee bien sobre el papel (contraste menor de 4,5): se usa el de siempre"));
        return Ok(None);
    }
    Ok(Some(value.to_ascii_lowercase()))
}

/// A file of the person, checked by `kind`, with the name that its copy takes.
fn take(
    folder: &'static str,
    field: &'static str,
    path: &str,
    kind: impl Fn(&[u8]) -> Result<&'static str, Fail>,
) -> Result<Copied, Fail> {
    let bytes = fs::read(path).map_err(|e| invalid(field, format!("no se puede leer «{path}»: {e}")))?;
    let extension = kind(&bytes)?;
    Ok(Copied { folder, name: format!("{}.{extension}", sha256(&bytes)), bytes })
}

/// Checks what a person said. An empty text takes a thing away.
fn check(home: &Path, said: &Style, mut base: Style) -> Result<Chosen, Fail> {
    let (mut warnings, mut copies) = (Vec::new(), Vec::new());
    let given = |value: &Option<String>| value.as_deref().filter(|v| !v.is_empty()).map(str::to_owned);
    if let Some(paths) = &said.fonts {
        if paths.len() > fonts::MOST {
            return Err(invalid("fonts", format!("hasta {}", fonts::MOST)));
        }
        for path in paths {
            copies.push(take("fonts", "fonts", path, fonts::check)?);
        }
        base.fonts = Some(copies.iter().map(|c| c.name.clone()).collect()).filter(|names: &Vec<_>| !names.is_empty());
    }
    let drawn = loaded(home, &base, &copies)?;
    if let Some(path) = &said.logo {
        base.logo = match given(&said.logo) {
            Some(_) => {
                let copy = take("logos", "logo", path, |bytes| Ok(logo::read(bytes)?.1))?;
                let name = copy.name.clone();
                copies.push(copy);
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
        base.email = given(&said.email).map(|_| text::<100>("email", value, &drawn)).transpose()?;
    }
    if let Some(value) = &said.phone {
        base.phone = given(&said.phone).map(|_| text::<30>("phone", value, &drawn)).transpose()?;
    }
    if let Some(value) = &said.due_date {
        base.due_date = given(&said.due_date).map(|_| Date::parse("dueDate", value).map(Date::iso)).transpose()?;
    }
    if let Some(value) = &said.reference {
        base.reference = given(&said.reference).map(|_| text::<70>("reference", value, &drawn)).transpose()?;
    }
    // What stays from before still has to be drawn if the fonts are others now.
    for (field, kept) in [("email", &base.email), ("phone", &base.phone)] {
        kept.as_deref().map_or(Ok(()), |kept| drawn.require(field, kept))?;
    }
    Ok(Chosen { style: base, copies, warnings })
}

/// What one invoice is printed with: the settings, and over them what its request says.
pub(crate) fn of(home: &Path, said: Option<&Style>) -> Result<Chosen, Fail> {
    check(home, said.unwrap_or(&Style::default()), settings(home)?)
}

/// Keeps the copies, each under the name of its content.
pub(crate) fn keep(home: &Path, copies: &[Copied]) -> Result<(), Fail> {
    for copy in copies {
        let dir = home.join(copy.folder);
        fs::create_dir_all(&dir)?;
        write(&dir, &copy.name, &copy.bytes)?;
    }
    Ok(())
}

/// `verifactu style`: puts what is said, checked, over the settings. An empty text or list takes a thing away; saying
/// nothing changes nothing and shows them.
pub(crate) fn set(home: &Path, said: &Style) -> Result<Chosen, Fail> {
    if said.due_date.is_some() || said.reference.is_some() {
        return Err(invalid("print", "«dueDate» y «reference» son de una factura: van en «print» de su petición"));
    }
    let chosen = check(home, said, settings(home)?)?;
    keep(home, &chosen.copies)?;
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
