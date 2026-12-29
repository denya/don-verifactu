//! The notice that the system stops working as VERI\*FACTU (art. 17.3 of Orden HAC/1177/2024).
//!
//! It has no message of its own: it is `FechaFinVeriFactu`, a field of the header of the messages that carry records, and
//! such a message has at least one record (`SuministroLR.xsd`). It has to leave before the year ends.
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use verifactu_core::Stamp;

use crate::config::write;
use crate::fail::{Class, Fail};

const FILE: &str = "leave.json";

/// Kept next to the journal of the real service, and written under its lock.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Notice {
    /// The year whose 31 December is the last day as VERI\*FACTU.
    year: i64,
    accepted_at: i64,
    /// When the AEAT first answered a message that carried it.
    sent_at: Option<i64>,
}

pub(crate) fn year_of(now: i64) -> i64 {
    Stamp::new(now).date().year()
}

/// The only date that the AEAT takes from 2027 on (error 4120) and that art. 17.2 of the Order allows.
pub(crate) fn end_date(year: i64) -> String {
    format!("31-12-{year}")
}

fn read(dir: &Path) -> Result<Option<Notice>, Fail> {
    match fs::read(dir.join(FILE)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn keep(dir: &Path, notice: &Notice) -> Result<(), Fail> {
    write(dir, FILE, &serde_json::to_vec_pretty(notice)?)
}

/// Keeps the person's notice for this year, unless it is there already.
pub(crate) fn request(dir: &Path, year: i64, now: i64) -> Result<(), Fail> {
    if read(dir)?.is_some_and(|n| n.year == year) {
        return Ok(());
    }
    keep(dir, &Notice { year, accepted_at: now, sent_at: None })
}

/// Whether the notice of this year is kept already.
pub(crate) fn given(dir: &Path, year: i64) -> Result<bool, Fail> {
    Ok(read(dir)?.is_some_and(|n| n.year == year))
}

/// What a message that leaves now says in its header: the notice goes with every one until the year ends.
pub(crate) fn field(dir: &Path, now: i64) -> Result<Option<String>, Fail> {
    Ok(read(dir)?.filter(|n| n.year == year_of(now)).map(|n| end_date(n.year)))
}

/// The AEAT has answered a message that carried it.
pub(crate) fn sent(dir: &Path, now: i64) -> Result<(), Fail> {
    match read(dir)? {
        Some(notice) if notice.sent_at.is_none() => keep(dir, &Notice { sent_at: Some(now), ..notice }),
        _ => Ok(()),
    }
}

/// After the last day as VERI\*FACTU this program, which works in no other way, records nothing new for real until the
/// person opens the real service again (art. 17.1 of the Order).
pub(crate) fn admits(dir: &Path, now: i64) -> Result<(), Fail> {
    match read(dir)? {
        Some(n) if n.sent_at.is_some() && n.year < year_of(now) => {
            let message = format!(
                "se comunicó a la AEAT que el último día como VERI*FACTU era el {}: para volver a registrar, la persona tiene \
                 que abrir de nuevo el entorno real con «verifactu go-live --accept»",
                end_date(n.year)
            );
            Err(Fail::new(Class::Setup, "left", message))
        }
        _ => Ok(()),
    }
}

/// A new go-live starts VERI\*FACTU again: a notice of a past year is done with. That of this year stays.
pub(crate) fn restart(dir: &Path, now: i64) -> Result<(), Fail> {
    if read(dir)?.is_some_and(|n| n.year < year_of(now)) {
        fs::remove_file(dir.join(FILE))?;
    }
    Ok(())
}

/// What `info`, `status` and `leave` say: nothing, or the notice and how far it got.
pub(crate) fn told(dir: &Path, now: i64) -> Result<Value, Fail> {
    let Some(notice) = read(dir)? else {
        return Ok(Value::Null);
    };
    let over = notice.year < year_of(now);
    let state = match (notice.sent_at, over) {
        (None, false) => "waiting",
        (Some(_), false) => "sent",
        (Some(_), true) => "effective",
        (None, true) => "not_sent_in_time",
    };
    Ok(json!({
        "endDate": end_date(notice.year), "acceptedAt": notice.accepted_at, "sent": notice.sent_at.is_some(), "state": state,
    }))
}
