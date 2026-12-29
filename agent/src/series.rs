//! Series and running numbers (arts. 6.1.a and 7.1.a of RD 1619/2012).
//!
//! The series of an invoice is that of its first record, and only that record moves the count of the series: corrections
//! and cancellations of it move nothing. The series is what the person named in «series», or else what goes before the
//! digits at the end of a number, decided once, when the invoice is recorded. Records of earlier versions of this program
//! may not keep it: where the number of one reads two ways and later invoices do not tell which, no number is given until
//! the person says one. Numbers are compared as strings of digits, so none is too long to be followed.
use std::collections::HashSet;

use verifactu_core::Date;

use crate::fail::{Class, Fail};
use crate::journal::{Entry, Journal, Operation};

/// Art. 6.1.a and 7.1.a keep these apart: corrective invoices from the rest, and those made under art. 7 (simplified,
/// corrective ones included) from those made under art. 6.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sort {
    Complete,
    Simplified,
    Corrective,
    SimplifiedCorrective,
}

impl Sort {
    fn corrects(self) -> bool {
        matches!(self, Self::Corrective | Self::SimplifiedCorrective)
    }

    fn simplified(self) -> bool {
        matches!(self, Self::Simplified | Self::SimplifiedCorrective)
    }

    fn letter(self) -> &'static str {
        match self {
            Self::Complete => "F",
            Self::Simplified => "S",
            Self::Corrective => "R",
            Self::SimplifiedCorrective => "RS",
        }
    }
}

/// The kind of an invoice already in the journal, from its own record.
fn sort_of(xml: &str) -> Option<Sort> {
    let kind = xml.split("<sf:TipoFactura>").nth(1)?.split('<').next()?;
    Some(match kind {
        "F1" => Sort::Complete,
        "F2" => Sort::Simplified,
        "R5" => Sort::SimplifiedCorrective,
        _ => Sort::Corrective,
    })
}

/// What goes before the digits at the end of a number: its series when nobody has named one.
pub(crate) fn series_of(number: &str) -> &str {
    number.trim_end_matches(|c: char| c.is_ascii_digit())
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// The series that the invoice of a record was issued in. Records of an earlier version of this program may not keep it.
fn kept(entry: &Entry) -> Option<&str> {
    let in_document = || entry.record.document.as_ref()?.get("series")?.as_str();
    entry.record.series.as_deref().or_else(in_document)
}

/// The first record of each invoice.
fn originals(journal: &Journal) -> Vec<&Entry> {
    let mut seen = HashSet::new();
    let alta = journal.entries.iter().filter(|e| e.record.operation == Operation::Alta);
    alta.filter(|e| seen.insert(e.record.number.as_str())).collect()
}

/// Every series that a number can be of: what goes before its last digits and, unless those begin with a zero, what ends
/// among them in a year or before a run of zeros. «B20260017» is 20260017 of «B» or 0017 of «B2026».
fn readings(number: &str) -> Vec<&str> {
    let base = series_of(number);
    let mut found = vec![base];
    let rest = number.strip_prefix(base).unwrap_or_default();
    if rest.starts_with('0') {
        return found;
    }
    for (at, next) in rest.char_indices().skip(1) {
        let head = rest.get(..at).unwrap_or_default();
        let year = at == 4 && (head.starts_with("19") || head.starts_with("20"));
        let filled = at > 1 && next == '0' && !head.ends_with('0') && rest.len().saturating_sub(at) > 2;
        if year || filled {
            found.extend(number.get(..base.len().saturating_add(at)));
        }
    }
    found
}

/// The series that an invoice whose records keep none can be of, as far as the invoices after it tell: one that was given
/// the number following it settles it, and one that was given a number not after it rules that series out.
fn possible<'a>(old: &'a Entry, later: &[&Entry]) -> Vec<&'a str> {
    let number = old.record.number.as_str();
    let (mut open, mut followed) = (Vec::new(), Vec::new());
    for series in readings(number) {
        let Some(own) = number.strip_prefix(series).filter(|rest| digits(rest)) else {
            continue;
        };
        let theirs: Vec<&str> = later
            .iter()
            .filter(|e| kept(e) == Some(series))
            .filter_map(|e| e.record.number.strip_prefix(series).filter(|rest| digits(rest)))
            .collect();
        let next = after(own);
        if theirs.iter().any(|c| value(c) == value(&next)) {
            followed.push(series);
        }
        if !theirs.iter().any(|c| value(c) <= value(own)) {
            open.push(series);
        }
    }
    if followed.is_empty() { open } else { followed }
}

/// An old invoice that may or may not be of a series.
struct Doubt<'a> {
    number: &'a str,
    other: &'a str,
}

/// The invoices of a series, by their digits: the last one that is of it for certain, and those that may be and would
/// come after it.
struct Count<'a> {
    members: HashSet<&'a str>,
    last: Option<&'a str>,
    doubts: Vec<Doubt<'a>>,
}

fn count<'a>(journal: &'a Journal, series: &str) -> Count<'a> {
    let originals = originals(journal);
    let mut count = Count { members: HashSet::new(), last: None, doubts: Vec::new() };
    for (place, entry) in originals.iter().enumerate() {
        let number = entry.record.number.as_str();
        let mut other = None;
        match kept(entry) {
            Some(own) if own != series => continue,
            Some(_) => {}
            None => {
                let later = originals.get(place.saturating_add(1)..).unwrap_or_default();
                let among = possible(entry, later);
                if !among.contains(&series) {
                    continue;
                }
                other = among.into_iter().find(|one| *one != series);
            }
        }
        count.members.insert(number);
        let Some(rest) = number.strip_prefix(series).filter(|rest| digits(rest)) else {
            continue;
        };
        match other {
            Some(other) => count.doubts.push(Doubt { number, other }),
            None if count.last.is_none_or(|last| value(rest) > value(last)) => count.last = Some(rest),
            None => {}
        }
    }
    let last = count.last.map(value);
    let beyond = |d: &Doubt| d.number.strip_prefix(series).is_some_and(|rest| last.is_none_or(|last| value(rest) > last));
    count.doubts.retain(beyond);
    count
}

fn guessed(number: &str, series: &str) -> Option<String> {
    let other = readings(number).into_iter().find(|other| *other != series)?;
    Some(format!(
        "sin «series», «{number}» se ha leído como de la serie «{series}»: si es de la serie «{other}», dígalo en «series»"
    ))
}

/// The series of a number that somebody else chose: the one that they state, or else the longest one known here that the
/// number continues, or else what goes before its last digits.
pub(crate) fn of_number(
    journal: &Journal,
    stated: Option<&str>,
    number: &str,
    warnings: &mut Vec<String>,
) -> Result<String, Fail> {
    let series = match stated {
        Some(series) => series,
        None => journal
            .entries
            .iter()
            .filter_map(kept)
            .filter(|own| number.strip_prefix(own).is_some_and(digits))
            .max_by_key(|own| own.len())
            .unwrap_or_else(|| series_of(number)),
    };
    if stated.is_some() && !number.strip_prefix(series).is_some_and(digits) {
        return Err(Fail::new(Class::InvalidInput, "series", "«number» es la serie seguida de las cifras de su numeración"));
    }
    if stated.is_none() {
        warnings.extend(guessed(number, series));
    }
    Ok(series.to_owned())
}

/// The series that the first record of this invoice keeps, for a later record of it.
pub(crate) fn of_invoice(journal: &Journal, number: &str) -> Option<String> {
    let first = journal.entries.iter().find(|e| e.record.number == number && e.record.operation == Operation::Alta)?;
    kept(first).map(str::to_owned)
}

fn value(counter: &str) -> (usize, &str) {
    let significant = counter.trim_start_matches('0');
    (significant.len(), significant)
}

/// The digits after these, at least as wide.
fn after(counter: &str) -> String {
    let mut carry = true;
    let mut next: Vec<char> = counter
        .chars()
        .rev()
        .map(|digit| match digit.to_digit(10) {
            Some(9) if carry => '0',
            Some(n) if carry => {
                carry = false;
                char::from_digit(n.saturating_add(1), 10).unwrap_or(digit)
            }
            _ => digit,
        })
        .collect();
    if carry {
        next.push('1');
    }
    next.into_iter().rev().collect()
}

fn taken(code: &'static str, message: String) -> Fail {
    Fail::new(Class::Conflict, code, message)
}

fn bad_number(message: &str) -> Fail {
    Fail::new(Class::InvalidInput, "number", message)
}

/// A number that the person gives, and its series.
fn by_hand(journal: &Journal, series: Option<&str>, number: &str, warnings: &mut Vec<String>) -> Result<(String, String), Fail> {
    let wrong =
        || bad_number("«number» es la serie seguida de las cifras de su numeración correlativa (art. 6.1.a RD 1619/2012)");
    let series = of_number(journal, series, number, warnings).map_err(|_| wrong())?;
    let series = series.as_str();
    let asked = number.strip_prefix(series).filter(|rest| digits(rest)).ok_or_else(wrong)?;
    // A series with nothing here starts where the issuer says; after that only the next one follows. A number that is
    // already there is refused as used, further down and by the journal.
    let used = journal.entries.iter().any(|e| e.record.number.eq_ignore_ascii_case(number));
    let count = count(journal, series);
    let doubtful = count.doubts.iter().filter_map(|d| d.number.strip_prefix(series));
    let next: Vec<String> = count.last.into_iter().chain(doubtful).map(after).collect();
    if count.last.is_some() && !used && next.iter().all(|next| value(asked) != value(next)) {
        let next: Vec<String> = next.iter().map(|next| format!("{series}{next}")).collect();
        let message = format!(
            "en la serie «{series}» sigue la {}: la numeración es correlativa dentro de cada serie (art. 6.1.a RD \
             1619/2012). Si la suya es otra serie, dígala en «series»",
            next.join(" o la ")
        );
        return Err(taken("not_next", message));
    }
    Ok((number.to_owned(), series.to_owned()))
}

/// The next number of a series, unless a record of it has a number that cannot be read.
fn automatic(journal: &Journal, series: String) -> Result<(String, String), Fail> {
    let unreadable = |e: &&Entry| {
        kept(e).is_none()
            && e.record.number.strip_prefix(&series).is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_ascii_digit()) && !rest.ends_with(|c: char| c.is_ascii_digit())
            })
    };
    if let Some(e) = journal.entries.iter().find(unreadable) {
        let message = format!(
            "el registro «{}» empieza como la serie «{series}», pero su número no se puede leer: diga «number»",
            e.record.number
        );
        return Err(taken("not_next", message));
    }
    let count = count(journal, &series);
    if let Some(Doubt { number, other }) = count.doubts.last() {
        let as_of = |series: &str| format!("el {} de la serie «{series}»", number.strip_prefix(series).unwrap_or_default());
        let message = format!(
            "«{number}» es de una versión de este programa que no guardaba la serie: puede ser {} o {}. Para no saltar ni \
             repetir un número, diga «number» (el número completo) esta vez",
            as_of(&series),
            as_of(other)
        );
        return Err(taken("ambiguous_series", message));
    }
    let next = count.last.map_or_else(|| "0001".to_owned(), after);
    let number = format!("{series}{next}");
    if let Some(e) = journal.entries.iter().find(|e| e.record.number == number) {
        let other = kept(e).map_or_else(String::new, |own| format!(" en la serie «{own}»"));
        let message = format!(
            "en la serie «{series}» tocaría la {number}, que ya está usada{other}: si «{series}» sigue esa numeración, diga \
             «number»"
        );
        return Err(taken("number_used", message));
    }
    Ok((number, series))
}

/// The number that an invoice takes, its series, and what is odd about them.
pub(crate) fn number(
    journal: &Journal,
    (series, number): (Option<&str>, Option<&str>),
    sort: Sort,
    date: Date,
    warnings: &mut Vec<String>,
) -> Result<(String, String), Fail> {
    let year = date.year();
    let (number, series) = match number {
        Some(number) => by_hand(journal, series, number, warnings)?,
        None => automatic(journal, series.map_or_else(|| format!("{}{year}-", sort.letter()), str::to_owned))?,
    };
    // The documents are files, and the file system may not tell capitals from small letters.
    if let Some(e) = journal.entries.iter().find(|e| e.record.number != number && e.record.number.eq_ignore_ascii_case(&number)) {
        let message = format!("{number} solo se distingue de {} en las mayúsculas", e.record.number);
        return Err(taken("number_used", message));
    }
    let this_year = |e: &Entry| e.record.issue_date.starts_with(&format!("{year:04}-"));
    let members = count(journal, &series).members;
    let same: Vec<&Entry> = journal.entries.iter().filter(|e| members.contains(e.record.number.as_str())).collect();
    let others =
        |wanted: &dyn Fn(Sort, &Entry) -> bool| same.iter().any(|e| sort_of(&e.record.xml).is_some_and(|s| wanted(s, e)));
    // Art. 6.1.a: corrective invoices made under it have series of their own. Art. 7.1.a: in one year, those made under
    // art. 7 and under art. 6 go apart.
    let forbidden = |s: Sort, e: &Entry| {
        (this_year(e) && s.simplified() != sort.simplified())
            || (s == Sort::Corrective && !sort.corrects())
            || (sort == Sort::Corrective && !s.corrects())
    };
    if others(&forbidden) {
        let message = "las rectificativas van en series propias (art. 6.1.a RD 1619/2012) y, en un mismo año, las simplificadas \
                       en series distintas de las completas (art. 7.1.a)";
        return Err(taken("series_mixed", message.to_owned()));
    }
    // Art. 7.1.a only allows simplified corrective invoices a series of their own.
    if others(&|s, _| s.simplified() && sort.simplified() && s.corrects() != sort.corrects()) {
        warnings.push(format!(
            "la serie «{series}» junta simplificadas y sus rectificativas: el art. 7.1.a RD 1619/2012 permite llevarlas aparte"
        ));
    }
    let beside = |e: &Entry| e.record.operation == Operation::Alta && this_year(e) && sort_of(&e.record.xml) == Some(sort);
    if same.is_empty() && journal.entries.iter().any(beside) {
        warnings.push(format!(
            "se abre la serie «{series}» en {number} y ya hay facturas de este año en otra: si sigue una de ellas, diga «series»"
        ));
    }
    let elsewhere =
        |e: &&Entry| kept(e).is_some_and(|own| own != series) && readings(&e.record.number).contains(&series.as_str());
    if let Some(e) = originals(journal).into_iter().find(|e| elsewhere(e) && same.is_empty()) {
        warnings.push(format!(
            "«{}», de la serie «{}», también se lee como de la serie «{series}»: si «{series}» sigue esa numeración, diga «number»",
            e.record.number,
            kept(e).unwrap_or_default()
        ));
    }
    if same.iter().map(|e| e.record.issue_date.as_str()).max().is_some_and(|last| *last > *date.iso()) {
        warnings.push("la fecha es anterior a la de una factura ya expedida en la misma serie".to_owned());
    }
    Ok((number, series))
}
