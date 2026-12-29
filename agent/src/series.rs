//! Series and running numbers (arts. 6.1.a and 7.1.a of RD 1619/2012).
//!
//! A series is what the person named in «series», or else what goes before the digits at the end of a number. Numbers are
//! compared as strings of digits, so none is too long to be followed.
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

/// The series that the person named for the invoice of a record.
fn named(entry: &Entry) -> Option<&str> {
    entry.record.document.as_ref()?.get("series")?.as_str()
}

/// The digits that follow a series in the number of a record. A record with a series of its own counts in that one, and in a
/// longer one that begins with it: what was «B» before the person said «B2026».
fn counter<'a>(entry: &'a Entry, series: &str) -> Option<&'a str> {
    if named(entry).is_some_and(|own| !series.starts_with(own)) {
        return None;
    }
    entry.record.number.strip_prefix(series).filter(|rest| digits(rest))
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

fn next_in(journal: &Journal, series: &str) -> Option<String> {
    journal.entries.iter().filter_map(|e| counter(e, series)).max_by_key(|c| value(c)).map(after)
}

fn taken(code: &'static str, message: String) -> Fail {
    Fail::new(Class::Conflict, code, message)
}

fn bad_number(message: &str) -> Fail {
    Fail::new(Class::InvalidInput, "number", message)
}

/// A number that the person gives, and its series.
fn by_hand(journal: &Journal, series: Option<&str>, number: &str) -> Result<(String, String), Fail> {
    let series = match series {
        Some(series) => series,
        // The longest series already named that the number continues.
        None => journal
            .entries
            .iter()
            .filter_map(named)
            .filter(|own| number.strip_prefix(own).is_some_and(digits))
            .max_by_key(|own| own.len())
            .unwrap_or_else(|| series_of(number)),
    };
    let asked = number.strip_prefix(series).filter(|rest| digits(rest)).ok_or_else(|| {
        bad_number("«number» es la serie seguida de las cifras de su numeración correlativa (art. 6.1.a RD 1619/2012)")
    })?;
    // A series with nothing here starts where the issuer says; after that only the next one follows. A number that is
    // already there is refused as used, further down and by the journal.
    let used = journal.entries.iter().any(|e| e.record.number.eq_ignore_ascii_case(number));
    if let Some(next) = next_in(journal, series)
        && value(asked) != value(&next)
        && !used
    {
        let message = format!(
            "en la serie «{series}» sigue la {next}: la numeración es correlativa dentro de cada serie (art. 6.1.a RD \
             1619/2012). Si la suya es otra serie, dígala en «series»"
        );
        return Err(taken("not_next", message));
    }
    Ok((number.to_owned(), series.to_owned()))
}

/// The next number of a series, unless a record of it has a number that cannot be read.
fn automatic(journal: &Journal, series: String) -> Result<(String, String), Fail> {
    let unreadable = |e: &&Entry| {
        named(e).is_none()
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
    let next = next_in(journal, &series).unwrap_or_else(|| "0001".to_owned());
    Ok((format!("{series}{next}"), series))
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
        Some(number) => by_hand(journal, series, number)?,
        None => automatic(journal, series.map_or_else(|| format!("{}{year}-", sort.letter()), str::to_owned))?,
    };
    // The documents are files, and the file system may not tell capitals from small letters.
    if let Some(e) = journal.entries.iter().find(|e| e.record.number != number && e.record.number.eq_ignore_ascii_case(&number)) {
        let message = format!("{number} solo se distingue de {} en las mayúsculas", e.record.number);
        return Err(taken("number_used", message));
    }
    let this_year = |e: &Entry| e.record.issue_date.starts_with(&format!("{year:04}-"));
    let same: Vec<&Entry> =
        journal.entries.iter().filter(|e| named(e) == Some(series.as_str()) || counter(e, &series).is_some()).collect();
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
    if same.iter().map(|e| e.record.issue_date.as_str()).max().is_some_and(|last| *last > *date.iso()) {
        warnings.push("la fecha es anterior a la de una factura ya expedida en la misma serie".to_owned());
    }
    Ok((number, series))
}
