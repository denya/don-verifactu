//! `check-pdf`: whether a PDF that something else drew says what the record says. The text is read with `pdftotext` and the
//! image of the first page, for the code, with `pdftoppm`, both of poppler. What is looked for is that everything is there.
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::content::{Content, Dated};
use crate::fail::{Class, Fail};

const MOST_BYTES: u64 = 20 * 1024 * 1024;
/// The longer side of the image of the first page, in pixels: enough for a code of 30 mm on an A4 sheet.
const SIDE: &str = "2000";

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Verdict {
    Ok,
    Differs,
    /// Something could not be read, and nothing of what could is wrong.
    Unreadable,
}

#[derive(Debug, Serialize)]
pub(crate) struct Difference {
    pub(crate) what: &'static str,
    expected: String,
    /// What the PDF has instead, where that can be said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) found: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    pub(crate) verdict: Verdict,
    pub(crate) differences: Vec<Difference>,
    /// Why something could not be read.
    pub(crate) unreadable: Vec<String>,
    pub(crate) not_checked: [&'static str; 4],
}

const NOT_CHECKED: [&str; 4] = [
    "el logotipo, los colores y los datos de contacto del emisor",
    "que la página no diga además algo que contradiga lo comprobado: solo se mira que cada cosa esté",
    "el tamaño, la posición y el margen del código QR, ni que las palabras junto a él no sean menores que las demás",
    "que el código QR esté una sola vez: solo se lee la primera página",
];

/// Text as it is compared: without case, spaces or soft hyphens, and with one kind of dash.
fn squashed(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{ad}')
        .map(|c| if matches!(c, '‐'..='―' | '−') { '-' } else { c })
        .flat_map(char::to_lowercase)
        .collect()
}

/// A number or a tax id as a whole word: «F2026-1» is not in «F2026-10».
fn whole(text: &str, wanted: &str) -> bool {
    let (text, wanted) = (text.to_lowercase(), wanted.to_lowercase());
    let joins = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '/');
    text.match_indices(&wanted).any(|(at, found)| {
        let before = text.get(..at).and_then(|t| t.chars().next_back());
        let after = text.get(at.saturating_add(found.len())..).and_then(|t| t.chars().next());
        !before.is_some_and(joins) && !after.is_some_and(joins)
    })
}

/// The amounts with two decimals that a text shows, in cents: «1.234,56», «1,234.56», «-50,00», «1 234,56» with a space
/// that does not break.
fn amounts(text: &str) -> BTreeSet<i64> {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or(' ');
    let within = |c: char| matches!(c, '.' | ',' | '\'' | '\u{a0}' | '\u{202f}' | '\u{2009}');
    let mut found = BTreeSet::new();
    let mut i = 0;
    while i < chars.len() {
        if !at(i).is_ascii_digit() {
            i = i.saturating_add(1);
            continue;
        }
        let start = i;
        while at(i).is_ascii_digit() || (within(at(i)) && at(i.saturating_add(1)).is_ascii_digit()) {
            i = i.saturating_add(1);
        }
        let run = chars.get(start..i).unwrap_or_default();
        let Some(mark) = run.len().checked_sub(3).filter(|m| matches!(run.get(*m), Some('.' | ','))) else {
            continue;
        };
        let digits: String = run.iter().filter(|c| c.is_ascii_digit()).collect();
        let Ok(cents) = digits.parse::<i64>() else {
            continue;
        };
        // The sign may stand before the currency: «-€50,00».
        let mut sign = start.checked_sub(1);
        while sign.is_some_and(|s| matches!(at(s), '€' | '\u{a0}')) {
            sign = sign.and_then(|s| s.checked_sub(1));
        }
        let negative = sign.is_some_and(|s| matches!(at(s), '-' | '−' | '–'));
        // «1.234,56» has its decimal mark once.
        let once = run.get(..mark).is_some_and(|whole| !whole.contains(&at(start.saturating_add(mark))));
        if once {
            found.insert(if negative { cents.saturating_neg() } else { cents });
        }
    }
    found
}

/// A date as an invoice may write it.
fn dates(date: &Dated) -> Vec<String> {
    let mut parts = date.date.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return vec![date.date.clone()];
    };
    ['/', '-', '.'].map(|by| format!("{day}{by}{month}{by}{year}")).into_iter().chain([date.date.clone()]).collect()
}

/// A quantity as an invoice may write it: «2,5», «2.50», «1.000». `shown` has a decimal comma.
fn quantities(shown: &str) -> Vec<String> {
    let (whole, decimals) = shown.split_once(',').unwrap_or((shown, ""));
    let decimals = decimals.trim_end_matches('0');
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && whole.len().saturating_sub(i) % 3 == 0 {
            grouped.push(' ');
        }
        grouped.push(digit);
    }
    let mut said = Vec::new();
    for whole in [whole.to_owned(), grouped.clone(), grouped.replace(' ', "."), grouped.replace(' ', ",")] {
        for length in decimals.len()..=3 {
            let ending = format!("{decimals:0<length$}");
            let marks: &[char] = if ending.is_empty() { &[' '] } else { &[',', '.'] };
            said.extend(marks.iter().map(|mark| format!("{whole}{mark}{ending}").trim_end().to_owned()));
        }
    }
    said.sort();
    said.dedup();
    said
}

/// The date in «Vencimiento  29/12/2026», as `dates` takes it.
fn due(text: &str) -> Dated {
    let date = text.split('/').rev().collect::<Vec<_>>().join("-");
    Dated { date, text: text.to_owned() }
}

/// What of the record the texts of a PDF do not have. Each of the texts is one way of reading the same file.
fn compare(content: &Content, texts: &[String]) -> Vec<Difference> {
    let squashed_texts: Vec<String> = texts.iter().map(|t| squashed(t)).collect();
    let has = |wanted: &str| {
        let wanted = squashed(wanted);
        squashed_texts.iter().any(|text| text.contains(&wanted))
    };
    let has_word = |wanted: &str| texts.iter().any(|text| whole(text, wanted));
    let shown: BTreeSet<i64> = texts.iter().flat_map(|t| amounts(t)).collect();
    let mut differences = Vec::new();
    let mut missing = |there: bool, what: &'static str, expected: &str| {
        if !there {
            differences.push(Difference { what, expected: expected.to_owned(), found: None });
        }
    };
    missing(has(content.title), "title", content.title);
    missing(has_word(&content.number), "number", &content.number);
    for (what, date) in [("issueDate", Some(&content.issue_date)), ("operationDate", content.operation_date.as_ref())] {
        if let Some(date) = date {
            missing(dates(date).iter().any(|d| has_word(d)), what, &date.text);
        }
    }
    for (party, what) in [(Some(&content.seller), "seller"), (content.customer.as_ref(), "customer")] {
        let Some(party) = party else { continue };
        missing(has(&party.name), what, &party.name);
        for line in &party.lines {
            // A tax id is compared alone, whatever word goes before it.
            match line.split_once(' ').filter(|_| Some(line) == party.lines.first()) {
                Some((_, rest)) => {
                    let id = rest.split(" (").next().unwrap_or(rest);
                    missing(has_word(id) || has_word(&format!("ES{id}")), what, line);
                }
                None => missing(has(line), what, line),
            }
        }
    }
    for row in &content.lines {
        missing(has(&row.description), "line", &row.description);
        for money in [Some(&row.unit_price), row.discount.as_ref(), Some(&row.amount)].into_iter().flatten() {
            missing(shown.contains(&money.cents), "lineAmount", &money.text);
        }
        if row.tax.ends_with('%') {
            missing(has(&row.tax), "rate", &row.tax);
        }
        // One of something goes without saying.
        if row.quantity != "1" {
            missing(quantities(&row.quantity).iter().any(|q| has_word(q)), "quantity", &row.quantity);
        }
    }
    for line in content.payment.iter().flat_map(|payment| &payment.lines) {
        let (label, said) = line.split_once("  ").unwrap_or(("", line));
        let there = if label == "Vencimiento" { dates(&due(said)).iter().any(|d| has_word(d)) } else { has(said) };
        missing(there, "payment", line);
    }
    for note in &content.notes {
        missing(has(note), "note", note);
    }
    for sum in content.summary.iter().chain([&content.total]) {
        missing(shown.contains(&sum.cents), "total", &format!("{}: {}", sum.label, sum.text));
    }
    for paragraph in &content.paragraphs {
        missing(has(&paragraph.text), "mention", &paragraph.text);
    }
    if let Some(marks) = &content.test_marks {
        missing(has(marks.banner), "testMark", marks.banner);
    }
    for words in [content.qr.text_above, content.qr.text_below] {
        missing(has(words), "qrText", words);
    }
    differences
}

/// What a program of poppler writes. That it is not there at all is told apart from a file that it cannot read.
fn poppler(program: &str, arguments: &[&str], file: &Path, output_to: Option<&str>) -> Result<Vec<u8>, String> {
    let output = Command::new(program).args(arguments).arg(file).args(output_to).output().map_err(|e| {
        format!(
            "no se puede ejecutar «{program}», de poppler (macOS: brew install poppler; Linux: apt install poppler-utils): {e}"
        )
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(format!("«{program}» no puede leer el fichero: {}", String::from_utf8_lossy(&output.stderr).trim()))
}

/// The sides and the pixels of the grey image (PGM) that `pdftoppm` writes.
fn grey(image: &[u8]) -> Option<(usize, usize, &[u8])> {
    let mut parts = image.splitn(4, |byte| *byte == b'\n');
    let (kind, sides, most, pixels) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let (width, height) = std::str::from_utf8(sides).ok()?.split_once(' ')?;
    let (width, height) = (width.parse().ok()?, height.parse::<usize>().ok()?);
    (kind == b"P5" && most == b"255" && height.checked_mul(width) == Some(pixels.len())).then_some((width, height, pixels))
}

/// Every code on the first page.
fn codes(file: &Path) -> Result<Vec<String>, String> {
    let arguments = ["-gray", "-singlefile", "-f", "1", "-l", "1", "-scale-to", SIDE];
    // With no root of a name, the image goes to the output.
    let image = poppler("pdftoppm", &arguments, file, None)?;
    let (width, height, pixels) = grey(&image).ok_or("no se puede leer la imagen de la primera página")?;
    let mut reader = quircs::Quirc::default();
    let found = reader.identify(width, height, pixels);
    Ok(found
        .filter_map(Result::ok)
        .filter_map(|code| code.decode().ok())
        .filter_map(|data| String::from_utf8(data.payload).ok())
        .collect())
}

fn absolute(file: &Path) -> Result<PathBuf, Fail> {
    let cannot = |why: &str| Fail::new(Class::InvalidInput, "file", format!("no se puede leer «{}»: {why}", file.display()));
    let about = std::fs::metadata(file).map_err(|e| cannot(&e.to_string()))?;
    if !about.is_file() || about.len() > MOST_BYTES {
        return Err(cannot("no es un fichero de 20 MiB como mucho"));
    }
    // A whole path cannot be taken for an option of the programs that read it.
    Ok(std::path::absolute(file)?)
}

/// Compares the PDF in `file` with what the paper of an invoice has to say.
pub(crate) fn check(content: &Content, file: &Path) -> Result<Report, Fail> {
    let file = absolute(file)?;
    let (mut differences, mut unreadable) = (Vec::new(), Vec::new());
    // Two orders of reading: as laid out, and as written.
    let read: Result<Vec<_>, _> = [&["-enc", "UTF-8", "-layout"][..], &["-enc", "UTF-8", "-raw"][..]]
        .into_iter()
        .map(|how| poppler("pdftotext", how, &file, Some("-")))
        .collect();
    match read {
        Ok(read) => {
            let texts: Vec<String> = read.iter().map(|t| String::from_utf8_lossy(t).into_owned()).collect();
            if texts.iter().all(|t| squashed(t).is_empty()) {
                unreadable.push("el PDF no tiene texto que se pueda copiar (¿es una imagen?)".to_owned());
            } else {
                differences = compare(content, &texts);
            }
        }
        Err(why) => unreadable.push(why),
    }
    match codes(&file) {
        Ok(codes) if codes.contains(&content.qr.url) => {}
        Ok(codes) => match codes.into_iter().next() {
            Some(found) => {
                differences.push(Difference { what: "qr", expected: content.qr.url.clone(), found: Some(found) });
            }
            None => unreadable.push("no se ha podido leer ningún código QR en la primera página".to_owned()),
        },
        Err(why) => unreadable.push(why),
    }
    let verdict = match (differences.is_empty(), unreadable.is_empty()) {
        (false, _) => Verdict::Differs,
        (true, false) => Verdict::Unreadable,
        (true, true) => Verdict::Ok,
    };
    Ok(Report { verdict, differences, unreadable, not_checked: NOT_CHECKED })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_read_in_the_ways_they_are_written() {
        let read = amounts("1.234,56 € | 1,234.56 | -50,00 | −0,05 € | -€7,00 | 12\u{a0}345,00 | 21 % | 2.026 | 1.5 | 3,000");
        assert_eq!(read, BTreeSet::from([123_456, -5000, -5, -700, 1_234_500]));
        assert!(amounts("1.234.56 y 29.12.2026").is_empty());
    }

    #[test]
    fn a_quantity_is_read_in_the_ways_it_is_written() {
        for (shown, written) in [("2,5", "2,5 h"), ("2,5", "x 2.50"), ("1000", "1.000 uds"), ("1000", "1,000.00"), ("3", "3")] {
            assert!(quantities(shown).iter().any(|q| whole(written, q)), "{shown} in {written}: {:?}", quantities(shown));
        }
        assert!(!quantities("2,5").iter().any(|q| whole("12,5 y 2,75", q)));
    }

    #[test]
    fn a_number_is_a_whole_word() {
        assert!(whole("N.º F2026-1, de hoy", "F2026-1"));
        for other in ["N.º F2026-10", "XF2026-1", "F2026-1/2", "F2026-1-bis"] {
            assert!(!whole(other, "F2026-1"), "{other}");
        }
    }
}
