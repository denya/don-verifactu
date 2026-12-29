//! Fonts that a person names for what the built-in Noto Sans does not have: Chinese, Japanese, Korean and the other scripts
//! whose letters stand one after another as they are. A script that has to be shaped, or that runs from right to left, is
//! not drawn: letter by letter it would come out wrong.
use read_fonts::{FontRef, TableProvider as _};
use subsetter::GlyphRemapper;

use crate::fail::{Class, Fail};
use crate::pdf::{glyph_of, printable};

pub(crate) const MOST: usize = 3;
const MOST_BYTES: usize = 40 * 1024 * 1024;

/// Whether each character of its script is drawn by itself, left to right.
pub(crate) fn plain(c: char) -> bool {
    matches!(u32::from(c),
        // Latin, Greek, Cyrillic, Armenian
        0x20..=0x58F
        // Georgian, Ethiopic, Cherokee
        | 0x10A0..=0x10FF | 0x1200..=0x13FF | 0x1C90..=0x1CBF
        // More Latin and Greek, punctuation and symbols, without the marks that turn the direction
        | 0x1E00..=0x200A | 0x2010..=0x2029 | 0x202F..=0x205F | 0x2070..=0x20CF | 0x2100..=0x2BFF
        // Chinese, Japanese, Korean, Yi
        | 0x2E80..=0x3029 | 0x3030..=0x4DBF | 0x4E00..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE10..=0xFE6F | 0xFF00..=0xFFEF | 0x2_0000..=0x3_FFFF)
}

fn refused(reason: impl std::fmt::Display) -> Fail {
    Fail::new(Class::InvalidInput, "font", format!("la fuente {reason}"))
}

/// Checks a font file, the first of its collection where it holds several, and gives the end of the name of its copy.
pub(crate) fn check(bytes: &[u8]) -> Result<&'static str, Fail> {
    if bytes.len() > MOST_BYTES {
        return Err(refused("pasa de 40 MiB"));
    }
    let unreadable = || refused("no es un fichero TrueType u OpenType que se pueda incluir en un PDF");
    let font = FontRef::from_index(bytes, 0).map_err(|_| unreadable())?;
    let complete = font.head().is_ok() && font.hhea().is_ok() && font.hmtx().is_ok() && font.cmap().is_ok();
    // What the font itself says about being put into documents (OpenType, «OS/2», fsType).
    if font.os2().is_ok_and(|table| table.fs_type() & 0xF == 2) {
        return Err(refused("no permite que se incluya en documentos, según ella misma"));
    }
    let letter = glyph_of(&font, 'a').or_else(|| glyph_of(&font, '一')).unwrap_or(0);
    let mut cut = GlyphRemapper::new();
    cut.remap(letter);
    if !complete || subsetter::subset(bytes, 0, &cut).is_err() {
        return Err(unreadable());
    }
    Ok(match bytes.get(..4) {
        Some(b"ttcf") => "ttc",
        Some(b"OTTO") => "otf",
        _ => "ttf",
    })
}

/// The fonts that an invoice is drawn with, after the built-in one.
#[derive(Default)]
pub(crate) struct Fonts(pub(crate) Vec<Vec<u8>>);

impl Fonts {
    pub(crate) fn draws(&self, c: char) -> bool {
        let found = |data: &Vec<u8>| FontRef::from_index(data, 0).is_ok_and(|f| glyph_of(&f, c).is_some());
        printable(c) || (!c.is_control() && plain(c) && self.0.iter().any(found))
    }

    /// Refuses a text with a character that no font can put on paper.
    pub(crate) fn require(&self, field: &'static str, value: &str) -> Result<(), Fail> {
        let Some(c) = value.chars().find(|c| !self.draws(*c)) else {
            return Ok(());
        };
        let why = if plain(c) {
            "ninguna fuente de la factura tiene este carácter: indique una que lo tenga en «fonts», con «verifactu style» o en «print»"
        } else {
            "es de una escritura que hay que componer o que va de derecha a izquierda (árabe, hebreo, índicas, tailandés…), \
             y este programa no la dibuja"
        };
        let message =
            format!("«{c}» (U+{:04X}): {why}; o expida con «pdf»: false y dibuje la factura desde «document»", u32::from(c));
        Err(Fail::new(Class::InvalidInput, field, message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_scripts_that_need_no_shaping_are_plain() {
        for c in ['A', 'ż', 'Ω', 'Ж', 'Ա', 'ქ', 'ሀ', '€', '→', '漢', 'か', 'カ', '한', '，', '𠀋'] {
            assert!(plain(c), "{c}");
        }
        for c in ['א', 'ع', 'ܐ', 'क', 'ক', 'த', 'ไ', 'ཀ', 'က', 'ក', '\u{200f}', '\u{202e}', '\u{1100}', '🙂'] {
            assert!(!plain(c), "{c:?}");
        }
    }

    #[test]
    fn without_a_font_that_has_it_a_character_is_refused_with_the_reason() {
        let none = Fonts::default();
        assert!(none.require("notes", "Año, Ça, Ж").is_ok());
        assert!(none.require("notes", "漢").unwrap_err().message.contains("«fonts»"));
        assert!(none.require("notes", "שלום").unwrap_err().message.contains("derecha a izquierda"));
        assert!(check(b"not a font").is_err());
    }
}
