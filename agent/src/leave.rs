//! The notice that the system stops working as VERI\*FACTU (art. 17.3 of Orden HAC/1177/2024).
//!
//! It has no message of its own: it is `FechaFinVeriFactu`, a field of the header of the messages that carry records, and
//! such a message has at least one record (`SuministroLR.xsd`). It has to leave before the year ends.
//!
//! The notice, the messages that carried it and their answers are all events of the journal of the real service. What the
//! AEAT did with the date is known only when it accepted a record of a message that gave it: a message refused whole, or
//! never answered, leaves it unknown.
//!
//! Earlier versions kept the notice in a file next to the journal, «leave.json». It is taken into the journal the first
//! time that the journal is opened; the file stays. While one cannot be understood, nothing new is recorded for real.
use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};
use verifactu_core::Stamp;

use crate::fail::{Class, Fail};
use crate::journal::{Event, Journal};

/// What «leave.json» held.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Filed {
    year: i64,
    accepted_at: i64,
    /// When the first message that gave the date was answered, whatever the answer said.
    sent_at: Option<i64>,
}

/// Takes the notice of an earlier version into the journal, once: one event, so that a cut leaves all of it or nothing.
pub(crate) fn take_in(journal: &mut Journal, dir: &Path) -> Result<(), Fail> {
    if journal.notice_taken_in {
        return Ok(());
    }
    let file = dir.join("leave.json");
    let filed: Option<Filed> = match std::fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => None,
    };
    let Some(Filed { year, accepted_at, sent_at }) = filed else {
        journal.unreadable_notice = Some(file);
        return Ok(());
    };
    // Every message of that year that left after the person's yes gave the date.
    let gave: Vec<bool> = journal
        .messages
        .iter()
        .filter(|(at, _)| *at >= accepted_at && year_of(*at) == year)
        .map(|(_, accepted)| *accepted)
        .collect();
    let carried = sent_at.is_some() || !gave.is_empty();
    journal.append(Event::LeaveFile { year, accepted_at, carried, confirmed: gave.contains(&true) })
}

/// Refuses while the notice of an earlier version cannot be understood: it may have closed the real service.
pub(crate) fn readable(journal: &Journal) -> Result<(), Fail> {
    let Some(file) = &journal.unreadable_notice else {
        return Ok(());
    };
    let message = format!(
        "no se entiende «{}», donde una versión anterior de este programa guardó la renuncia a VERI*FACTU. Hasta entonces no \
         se registra nada nuevo para real: la persona comprueba en la AEAT si tomó el aviso y aparta el fichero (cambiándole \
         el nombre, sin borrarlo)",
        file.display()
    );
    Err(Fail::new(Class::Setup, "notice_unreadable", message))
}

pub(crate) fn year_of(now: i64) -> i64 {
    Stamp::new(now).date().year()
}

/// The only date that the AEAT takes from 2027 on (error 4120) and that art. 17.2 of the Order allows.
pub(crate) fn end_date(year: i64) -> String {
    format!("31-12-{year}")
}

/// Keeps the person's notice for this year, unless it is there already.
pub(crate) fn request(journal: &mut Journal, year: i64, now: i64) -> Result<(), Fail> {
    if journal.notices.contains_key(&year) {
        return Ok(());
    }
    journal.append(Event::Leaving { at: now, year })
}

/// The year whose end a message that leaves now gives in its header: the notice goes with every one until the year ends.
pub(crate) fn carried(journal: &Journal, now: i64) -> Option<i64> {
    Some(year_of(now)).filter(|year| journal.notices.contains_key(year))
}

/// After the last day as VERI\*FACTU this program, which works in no other way, records nothing new for real until the
/// person opens the real service again (art. 17.1 of the Order). Where it is not known whether the AEAT took the notice,
/// it is for the person to find out or to open it again: nothing is assumed.
pub(crate) fn admits(journal: &Journal, now: i64) -> Result<(), Fail> {
    readable(journal)?;
    let this = year_of(now);
    let gone = journal.notices.iter().find(|(year, n)| **year < this && n.carried);
    let Some((year, notice)) = gone else {
        return Ok(());
    };
    let end = end_date(*year);
    let message = if notice.confirmed {
        format!(
            "se comunicó a la AEAT que el último día como VERI*FACTU era el {end}: para volver a registrar, la persona tiene \
             que abrir de nuevo el entorno real con «verifactu go-live --accept»"
        )
    } else {
        format!(
            "el aviso de que el {end} era el último día como VERI*FACTU salió en un mensaje, pero no consta que la AEAT lo \
             tomara: compruébelo en la AEAT. Para volver a registrar, la persona tiene que abrir de nuevo el entorno real con \
             «verifactu go-live --accept»"
        )
    };
    Err(Fail::new(Class::Setup, "left", message))
}

/// A new go-live starts VERI\*FACTU again: the notices of past years are done with. That of this year stays.
pub(crate) fn restart(journal: &mut Journal, now: i64) -> Result<(), Fail> {
    if journal.notices.keys().any(|year| *year < year_of(now)) {
        journal.append(Event::Resumed { at: now })?;
    }
    Ok(())
}

/// What `info`, `status` and `leave` say: nothing, or the last notice and how far it got.
pub(crate) fn told(journal: &Journal, now: i64) -> Value {
    if journal.unreadable_notice.is_some() {
        return json!({ "state": "unreadable" });
    }
    let Some((year, notice)) = journal.notices.last_key_value() else {
        return Value::Null;
    };
    let over = *year < year_of(now);
    let (state, sent) = match (notice.carried, notice.confirmed, over) {
        (false, _, false) => ("waiting", Some(false)),
        (false, _, true) => ("not_sent_in_time", Some(false)),
        (true, false, _) => ("unknown", None),
        (true, true, false) => ("sent", Some(true)),
        (true, true, true) => ("effective", Some(true)),
    };
    json!({ "endDate": end_date(*year), "acceptedAt": notice.accepted_at, "sent": sent, "state": state })
}
