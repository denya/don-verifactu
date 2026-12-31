//! The journal: one event per line, only ever appended to. A line is the digest of its JSON, a space and the JSON, which carries
//! the digest of the line before.
//!
//! A line counts once it ends in a line feed and has reached the disk. All state is what the lines add up to.
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use verifactu_core::{Date, Hash, Link, Nif, SeriesNumber, Stamp};

use crate::fail::{Class, Fail};
use crate::system;

pub(crate) fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Operation {
    Alta,
    Cancel,
}

/// A sealed record. Nothing in it ever changes.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Record {
    pub(crate) seq: usize,
    pub(crate) request_id: String,
    /// Digest of the request: the same id with another content is a conflict.
    pub(crate) request_sha256: String,
    pub(crate) operation: Operation,
    pub(crate) issuer: String,
    pub(crate) number: String,
    pub(crate) issue_date: String,
    /// The series that the invoice was issued in; a correction and a cancellation carry that of the first record. Records of
    /// an earlier version do not say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) series: Option<String>,
    pub(crate) sealed_at: i64,
    pub(crate) hash: String,
    pub(crate) qr_url: Option<String>,
    pub(crate) xml: String,
    /// What the printed invoice says, for those that this program numbered and prints («issue»). Kept as it was written, so
    /// that a version of another shape still reads the journal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) document: Option<serde_json::Value>,
}

impl Record {
    pub(crate) fn link(&self) -> Result<Link, Fail> {
        let hash = Hash::parse(&self.hash).ok_or_else(|| broken("huella ilegible"))?;
        let date = Date::parse("issueDate", &self.issue_date)?;
        Ok(Link { issuer: Nif::new(&self.issuer)?, number: SeriesNumber::new(&self.number)?, date, hash })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum Event {
    Sealed {
        record: Record,
        /// A test record that stays on this computer: said with the record itself, so that no interruption leaves it in the queue.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        here: bool,
    },
    /// Written before the message leaves: from here on, the outcome is unknown until an answer is written.
    Sending {
        at: i64,
        records: Vec<usize>,
        incident: bool,
        /// The year whose 31 December the header of this message gives as the last day as VERI\*FACTU, if it gives one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leaving: Option<i64>,
    },
    /// The person's notice that 31 December of a year is the last day as VERI\*FACTU (art. 17.3 of the Order).
    Leaving {
        at: i64,
        year: i64,
    },
    /// The person has opened the real service again: the notices of past years are done with.
    Resumed {
        at: i64,
    },
    /// The notice that an earlier version of this program kept in «leave.json», taken in once. What the AEAT made of it is
    /// not known.
    LeaveFile {
        year: i64,
        accepted_at: i64,
    },
    Failed {
        at: i64,
        code: String,
        detail: String,
    },
    /// A record that the AEAT could not read, alone in its message. It leaves the queue.
    SetAside {
        at: i64,
        answer_sha256: String,
        result: RecordResult,
    },
    /// What a person has seen at the AEAT, when the program cannot find out.
    Stated {
        at: i64,
        result: RecordResult,
    },
    /// What the AEAT holds, asked record by record when its answer was not enough.
    Looked {
        at: i64,
        answer_sha256: String,
        result: RecordResult,
    },
    /// Test records that stay on this computer: the person said not to send them, or there was no certificate. They never leave,
    /// whatever is sent later. Only the test environment has them.
    KeptHere {
        at: i64,
        records: Vec<usize>,
    },
    Answered {
        at: i64,
        wait_seconds: i64,
        csv: Option<String>,
        answer_sha256: String,
        results: Vec<RecordResult>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Queued,
    /// Sent, and no answer about it was recorded.
    Unknown,
    Accepted,
    AcceptedWithErrors,
    Rejected,
    /// The AEAT already had something under this number: it has to be asked what.
    NeedsReview,
    /// A test record that stays on this computer.
    Local,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecordResult {
    pub(crate) seq: usize,
    pub(crate) status: Status,
    pub(crate) code: Option<String>,
    pub(crate) message: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct StoredLine {
    prev: String,
    event: Event,
}

/// How far a notice to leave VERI\*FACTU got.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Notice {
    pub(crate) accepted_at: i64,
    /// A message with it left, or was about to.
    pub(crate) carried: bool,
    /// The AEAT accepted a record of a message that carried it. Without that, what it did with the date is not known.
    pub(crate) confirmed: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub(crate) record: Record,
    pub(crate) status: Status,
    /// The status before the last message. «Unknown» there means that an earlier one may have arrived.
    pub(crate) prior: Status,
    pub(crate) csv: Option<String>,
    pub(crate) code: Option<String>,
    pub(crate) message: Option<String>,
    /// The status is what a person said, not what the AEAT answered.
    pub(crate) stated: bool,
}

impl Entry {
    pub(crate) fn pending(&self) -> bool {
        matches!(self.status, Status::Queued | Status::Unknown)
    }

    /// Nothing about it has ever left this computer.
    pub(crate) fn never_left(&self) -> bool {
        self.status == Status::Queued && self.prior == Status::Queued
    }
}

/// The open journal of one environment. Holding it holds the lock: there is one writer.
pub(crate) struct Journal {
    file: File,
    last_line: String,
    pub(crate) entries: Vec<Entry>,
    pub(crate) last_sent: Option<i64>,
    pub(crate) wait_seconds: i64,
    /// Records that the next message may carry: fewer after one that the AEAT could not read.
    pub(crate) batch: usize,
    last_message: Vec<usize>,
    /// Records set aside since the AEAT last answered a message.
    pub(crate) set_aside: usize,
    /// The last record refused alone and left in the queue since the AEAT last answered a message.
    pub(crate) refused: Option<usize>,
    /// The notices to leave, by the year that each one ends with.
    pub(crate) notices: BTreeMap<i64, Notice>,
    /// The year that the last message gave: its answer counts for that one only.
    carrying: Option<i64>,
    /// The notice of an earlier version has been taken in: its file says nothing more.
    pub(crate) notice_taken_in: bool,
    /// A notice of an earlier version that cannot be understood.
    pub(crate) unreadable_notice: Option<PathBuf>,
}

/// Records that one message may carry (art. 16.2 of Orden HAC/1177/2024).
pub(crate) const MAX_RECORDS: usize = 1000;
/// The code of a message that the AEAT could not read because of what some record says.
pub(crate) const UNREADABLE: &str = "unreadable_record";
pub(crate) const REFUSED_MESSAGE: &str = "refused_message";
pub(crate) const REFUSED_CERTIFICATE: &str = "refused_certificate";

fn broken(detail: impl Into<String>) -> Fail {
    Fail::new(Class::Store, "journal_broken", detail)
}

impl Journal {
    pub(crate) fn open(dir: &Path) -> Result<Self, Fail> {
        fs::create_dir_all(dir)?;
        // Windows cuts a torn line off only through a handle that may write anywhere; the lock keeps the writing at the end.
        let options = OpenOptions::new().read(true).write(true).create(true).append(!cfg!(windows)).clone();
        let mut file = options.open(dir.join("journal.jsonl"))?;
        file.lock()?;
        // The name of a new file must survive a power cut too.
        system::sync_dir(dir)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let complete = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i.saturating_add(1));
        if complete < bytes.len() {
            // A line without its line feed was never acknowledged to anybody.
            file.set_len(u64::try_from(complete).map_err(|_| broken("demasiado grande"))?)?;
            file.sync_all()?;
            bytes.truncate(complete);
        }
        file.seek(SeekFrom::End(0))?;
        let mut journal = Self {
            file,
            last_line: String::new(),
            entries: Vec::new(),
            last_sent: None,
            wait_seconds: 60,
            batch: MAX_RECORDS,
            last_message: Vec::new(),
            set_aside: 0,
            refused: None,
            notices: BTreeMap::new(),
            carrying: None,
            notice_taken_in: false,
            unreadable_notice: None,
        };
        for (n, line) in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()).enumerate() {
            let place = n.saturating_add(1);
            let altered = || broken(format!("la línea {place} no es la que se escribió"));
            let (digest, json) = line.split_at_checked(64).ok_or_else(altered)?;
            let json = json.strip_prefix(b" ").ok_or_else(altered)?;
            let found = sha256(json);
            if found.as_bytes() != digest {
                return Err(altered());
            }
            let stored: StoredLine = serde_json::from_slice(json).map_err(|e| broken(format!("línea {place}: {e}")))?;
            if stored.prev != journal.last_line {
                return Err(broken(format!("la línea {place} no sigue a la anterior")));
            }
            journal.last_line = found;
            journal.apply(stored.event)?;
        }
        crate::leave::take_in(&mut journal, dir)?;
        Ok(journal)
    }

    /// Writes the event to the disk and then takes it into account.
    pub(crate) fn append(&mut self, event: Event) -> Result<(), Fail> {
        let json = serde_json::to_string(&StoredLine { prev: self.last_line.clone(), event: event.clone() })?;
        let digest = sha256(json.as_bytes());
        self.file.write_all(format!("{digest} {json}\n").as_bytes())?;
        self.file.sync_all()?;
        self.last_line = digest;
        self.apply(event)
    }

    fn apply(&mut self, event: Event) -> Result<(), Fail> {
        match event {
            Event::Sealed { record, here } => {
                if record.seq != self.entries.len() {
                    return Err(broken(format!("el registro {} está fuera de orden", record.seq)));
                }
                let status = if here { Status::Local } else { Status::Queued };
                self.entries.push(Entry { record, status, prior: status, csv: None, code: None, message: None, stated: false });
            }
            Event::Sending { at, records, leaving, .. } => {
                self.last_sent = Some(at);
                self.carrying = leaving;
                if let Some(year) = leaving {
                    self.notice(year, at).carried = true;
                }
                for seq in &records {
                    let entry = self.entry(*seq)?;
                    entry.prior = entry.status;
                    entry.status = Status::Unknown;
                }
                self.last_message = records;
            }
            Event::Failed { code, .. } => {
                if code == UNREADABLE {
                    self.batch = self.last_message.len().div_ceil(2);
                }
                if let ([seq], REFUSED_MESSAGE) = (&self.last_message[..], code.as_str()) {
                    self.refused = Some(*seq);
                }
                // With these answers the AEAT took nothing of the message.
                if [UNREADABLE, REFUSED_MESSAGE, REFUSED_CERTIFICATE].contains(&code.as_str()) {
                    for seq in self.last_message.clone() {
                        let entry = self.entry(seq)?;
                        entry.status = entry.prior;
                    }
                }
            }
            Event::SetAside { result, .. } => {
                self.batch = MAX_RECORDS;
                self.set_aside = self.set_aside.saturating_add(1);
                self.take(result)?;
            }
            Event::Looked { result, .. } => self.take(result)?,
            Event::KeptHere { records, .. } => {
                for seq in records {
                    let entry = self.entry(seq)?;
                    if entry.status != Status::Queued {
                        return Err(broken(format!("el registro {seq} ya salió: no puede quedarse aquí")));
                    }
                    entry.status = Status::Local;
                }
            }
            Event::Leaving { at, year } => {
                self.notice(year, at);
            }
            Event::LeaveFile { year, accepted_at } => {
                self.notice(year, accepted_at).carried = true;
                self.notice_taken_in = true;
            }
            Event::Resumed { at } => {
                let now = Stamp::new(at).date().year();
                self.notices.retain(|year, _| *year >= now);
            }
            Event::Stated { result, .. } => {
                let seq = result.seq;
                self.take(result)?;
                self.entry(seq)?.stated = true;
            }
            Event::Answered { wait_seconds, csv, results, .. } => {
                self.wait_seconds = wait_seconds;
                self.batch = MAX_RECORDS;
                self.set_aside = 0;
                self.refused = None;
                let accepted = |r: &RecordResult| matches!(r.status, Status::Accepted | Status::AcceptedWithErrors);
                // A notice that a new go-live has done with stays done with, however late its answer is taken in.
                if results.iter().any(accepted)
                    && let Some(notice) = self.carrying.and_then(|year| self.notices.get_mut(&year))
                {
                    notice.confirmed = true;
                }
                for result in results {
                    // The receipt of a message is that of the records that it brought in.
                    if accepted(&result) {
                        self.entry(result.seq)?.csv.clone_from(&csv);
                    }
                    self.take(result)?;
                }
            }
        }
        Ok(())
    }

    fn take(&mut self, result: RecordResult) -> Result<(), Fail> {
        let entry = self.entry(result.seq)?;
        entry.status = result.status;
        entry.code = result.code;
        entry.message = result.message;
        entry.stated = false;
        Ok(())
    }

    fn notice(&mut self, year: i64, at: i64) -> &mut Notice {
        self.notices.entry(year).or_insert(Notice { accepted_at: at, carried: false, confirmed: false })
    }

    fn entry(&mut self, seq: usize) -> Result<&mut Entry, Fail> {
        self.entries.get_mut(seq).ok_or_else(|| broken(format!("no existe el registro {seq}")))
    }
}
