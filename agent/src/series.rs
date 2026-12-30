//! Series and running numbers (arts. 6.1.a and 7.1.a of RD 1619/2012).
//!
//! Every record keeps the series that its invoice was issued in, and only a new invoice moves the count of a series: a
//! correction of a record and a cancellation carry the series of the first one. The series is what the person named in
//! «series», or else what goes before the digits at the end of a number, decided once, when the invoice is recorded.
//! Numbers are compared as strings of digits, so none is too long to be followed.
//!
//! Nothing is read from the number of an invoice that keeps no series: one of an earlier version of this program, or one
//! whose number does not end in digits. It moves no count. A series that its number begins with is numbered again only once
//! the person has said both the series and the number.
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

/// What only the person can know when a series starts here: this program sees no invoice that another one issued.
pub(crate) fn opens(journal: &Journal, series: &str, number: &str) -> Option<String> {
    (!journal.entries.iter().any(|e| kept(e) == Some(series))).then(|| {
        format!(
            "la serie «{series}» empieza aquí en {number}: este programa no ve las facturas expedidas con otro. Si ya hay alguna \
             de esa serie, diga el siguiente número en «number», o abra otra serie con «series» (art. 6.1.a RD 1619/2012)"
        )
    })
}

/// The day of the last invoice of a series that was issued here.
pub(crate) fn last_day<'a>(journal: &'a Journal, series: &str) -> Option<&'a str> {
    journal.entries.iter().filter(|e| kept(e) == Some(series)).map(|e| e.record.issue_date.as_str()).max()
}

/// The digits that follow a series in the number of an invoice that keeps it. Only a record that registers one counts.
fn counter<'a>(entry: &'a Entry, series: &str) -> Option<&'a str> {
    if entry.record.operation != Operation::Alta || kept(entry) != Some(series) {
        return None;
    }
    entry.record.number.strip_prefix(series).filter(|rest| digits(rest))
}

/// The year and more digits can be read as a series that ends in the year: «B20260017» is 20260017 of «B» or 0017 of «B2026».
fn also_read_as(number: &str, year: i64) -> Option<String> {
    let series = series_of(number);
    let year = year.to_string();
    let rest = number.strip_prefix(series)?.strip_prefix(&year)?;
    (!rest.is_empty()).then(|| format!("{series}{year}"))
}

fn guessed(number: &str, series: &str, year: i64) -> Option<String> {
    let other = also_read_as(number, year).filter(|other| other != series)?;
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
    year: i64,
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
        warnings.extend(guessed(number, series, year));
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

/// The digits of the last invoice that keeps this series.
fn last_in<'a>(journal: &'a Journal, series: &str) -> Option<&'a str> {
    journal.entries.iter().filter_map(|e| counter(e, series)).max_by_key(|c| value(c))
}

/// An invoice without a series whose number begins like this one, with no invoice of the series issued after it.
fn unsettled<'a>(journal: &'a Journal, series: &str) -> Option<&'a str> {
    let (mut seen, mut open) = (HashSet::new(), None);
    // The first record of each invoice: what is recorded about it later says nothing of where its series stands.
    for entry in journal.entries.iter().filter(|e| e.record.operation == Operation::Alta) {
        let number = entry.record.number.as_str();
        if !seen.insert(number) {
            continue;
        }
        match kept(entry) {
            Some(own) if own == series => open = None,
            None if number.starts_with(series) => open = Some(number),
            _ => {}
        }
    }
    open
}

fn ask_for_both(old: &str, series: &str) -> Fail {
    let message = format!(
        "«{old}» no tiene serie guardada (es de una versión anterior de este programa, o su número no acaba en cifras) y \
         empieza como la serie «{series}»: no se sabe por qué número va. Pregunte a la persona cuál es el último número usado \
         en esa serie y repita con «series»: «{series}» y «number»: el siguiente a ese"
    );
    taken("ambiguous_series", message)
}

fn taken(code: &'static str, message: String) -> Fail {
    Fail::new(Class::Conflict, code, message)
}

/// How to write a number that ends in the year of the invoice, «15/2026» or «15/26»: its count, read from the end, would never
/// move.
fn year_last(number: &str, series: &str, year: i64) -> Option<String> {
    let (long, short) = (year.to_string(), format!("{:02}", year.rem_euclid(100)));
    let is_year = |digits: &str| digits == long || digits == short;
    let before = series.strip_suffix(['/', '-', '.', '_'])?;
    let prefix = series_of(before);
    let count = before.strip_prefix(prefix).filter(|count| digits(count) && !is_year(count))?;
    number.strip_prefix(series).is_some_and(is_year).then(|| format!("{prefix}{long}/{count}"))
}

/// Refuses a number that ends in the year, unless its series is one that goes on here or that the person names.
pub(crate) fn year_first(journal: &Journal, number: &str, year: i64) -> Result<(), Fail> {
    let series = series_of(number);
    let Some(right) = year_last(number, series, year).filter(|_| last_in(journal, series).is_none()) else {
        return Ok(());
    };
    Err(bad_number(&format!(
        "este programa sigue la numeración que va al final, y «{number}» acaba en el año: ponga el año delante, «{right}». Si \
         «{series}» es de verdad la serie, dígala en «series»"
    )))
}

fn bad_number(message: &str) -> Fail {
    Fail::new(Class::InvalidInput, "number", message)
}

/// A number that the person gives, and its series.
fn by_hand(
    journal: &Journal,
    series: Option<&str>,
    number: &str,
    year: i64,
    warnings: &mut Vec<String>,
) -> Result<(String, String), Fail> {
    let wrong =
        || bad_number("«number» es la serie seguida de las cifras de su numeración correlativa (art. 6.1.a RD 1619/2012)");
    let stated = series.is_some();
    let series = of_number(journal, series, number, year, warnings).map_err(|_| wrong())?;
    let series = series.as_str();
    let asked = number.strip_prefix(series).filter(|rest| digits(rest)).ok_or_else(wrong)?;
    // A series with nothing here starts where the issuer says; after that only the next one follows. A number that is
    // already there is refused as used, further down and by the journal.
    let used = journal.entries.iter().any(|e| e.record.number.eq_ignore_ascii_case(number));
    let old = unsettled(journal, series);
    if let Some(old) = old.filter(|_| !stated) {
        return Err(ask_for_both(old, series));
    }
    if let Some(last) = last_in(journal, series).filter(|_| !used) {
        let next = after(last);
        // Where an old invoice leaves the series open, the person knows its last number, but not one before those kept here.
        if old.is_some() && value(asked) <= value(last) {
            let message = format!(
                "en la serie «{series}» ya está la {last}: la numeración es correlativa dentro de cada serie (art. 6.1.a RD \
                 1619/2012), así que el siguiente al último número usado es posterior a ese"
            );
            return Err(taken("not_next", message));
        }
        if old.is_none() && value(asked) != value(&next) {
            let message = format!(
                "en la serie «{series}» sigue la {next}: la numeración es correlativa dentro de cada serie (art. 6.1.a RD \
                 1619/2012). Si la suya es otra serie, dígala en «series»"
            );
            return Err(taken("not_next", message));
        }
    }
    Ok((number.to_owned(), series.to_owned()))
}

/// The next number of a series.
fn automatic(journal: &Journal, series: String) -> Result<(String, String), Fail> {
    if let Some(old) = unsettled(journal, &series) {
        return Err(ask_for_both(old, &series));
    }
    let next = last_in(journal, &series).map_or_else(|| "0001".to_owned(), after);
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
        Some(number) => by_hand(journal, series, number, year, warnings)?,
        None => automatic(journal, series.map_or_else(|| format!("{}{year}-", sort.letter()), str::to_owned))?,
    };
    // The documents are files, and the file system may not tell capitals from small letters.
    if let Some(e) = journal.entries.iter().find(|e| e.record.number != number && e.record.number.eq_ignore_ascii_case(&number)) {
        let message = format!("{number} solo se distingue de {} en las mayúsculas", e.record.number);
        return Err(taken("number_used", message));
    }
    let this_year = |e: &Entry| e.record.issue_date.starts_with(&format!("{year:04}-"));
    let same: Vec<&Entry> = journal.entries.iter().filter(|e| kept(e) == Some(series.as_str())).collect();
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
        |e: &&Entry| kept(e).is_some_and(|own| own != series) && also_read_as(&e.record.number, year) == Some(series.clone());
    if let Some(e) = journal.entries.iter().find(|e| elsewhere(e) && same.is_empty()) {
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
