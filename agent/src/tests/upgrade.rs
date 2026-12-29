//! Journals written by the versions published on main before this one, opened by this one (fixtures/README.md).
//! All data is made up.
use super::issue::{ordered, upcoming};
use super::*;
use crate::journal::{Event, RecordResult};
use crate::leave;

const VERSIONS: [&str; 2] = ["ca52f48", "44e704a"];
const NEXT_YEAR: i64 = NOW + 10 * 86_400;
const YES: fn(&str, &str) -> Result<(), Fail> = |_, _| Ok(());

/// A copy of what a version left behind: after the AEAT accepted its notice to leave, or before the notice left.
fn left_by(version: &str, waiting: bool, name: &str) -> Temp {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/fixtures").join(version);
    let t = Temp::new(&format!("{name}-{version}-{waiting}"));
    let copy = |source: &str, target: &str| {
        fs::create_dir_all(t.0.join(target).parent().unwrap()).unwrap();
        if from.join(source).exists() {
            fs::copy(from.join(source), t.0.join(target)).unwrap();
        }
    };
    let files = ["config.json", "go-live.json", "declarations/0.2.0.json", "test/journal.jsonl"];
    for file in files {
        copy(file, file);
    }
    let real = if waiting { "waiting" } else { "production" };
    copy(&format!("{real}/journal.jsonl"), "production/journal.jsonl");
    copy(&format!("{real}/leave.json"), "production/leave.json");
    t
}

/// This build names more components in the declaration than these versions did, so their signature no longer counts and the
/// real service is closed until the person signs the new text, as after any change of the program.
fn sign_again(home: &Path) {
    assert!(!Config::load(home).unwrap().is_live(), "a signature of another text still counts");
    let stored: Value = serde_json::from_slice(&fs::read(home.join("declarations/0.2.0.json")).unwrap()).unwrap();
    let signer = serde_json::from_value(stored["signer"].clone()).unwrap();
    crate::declare(home, signer, true, &YES).unwrap();
}

fn real(home: &Path) -> Journal {
    Journal::open(&home.join("production")).unwrap()
}

/// What is said about the notice, and the code of the refusal to record for real.
fn standing(home: &Path, now: i64) -> (String, Option<&'static str>) {
    let journal = real(home);
    let told = leave::told(&journal, now);
    (told["state"].as_str().unwrap_or("none").to_owned(), leave::admits(&journal, now).err().map(|e| e.code))
}

fn imports(home: &Path) -> usize {
    fs::read_to_string(home.join("production/journal.jsonl")).unwrap().matches("\"type\":\"leaveFile\"").count()
}

#[test]
fn every_earlier_journal_opens_and_goes_on() {
    for version in VERSIONS {
        let t = left_by(version, false, "goes-on");
        let test = t.0.join("test");
        assert_eq!(crate::seal::verify(&Journal::open(&test).unwrap()), []);
        assert_eq!(crate::seal::verify(&real(&t.0)), []);
        sign_again(&t.0);
        crate::go_live(&t.0, true, &YES, NOW).unwrap();
        assert!(Config::load(&t.0).unwrap().is_live(), "{version}");
        assert_eq!(upcoming(&test, "B2026-", "p1", NOW + 1000), "B2026-0029");
        assert_eq!(upcoming(&test, "F2026-", "p2", NOW + 1000), "F2026-0002");
        // What the oldest version did not keep is asked; what the later one decided stands.
        if version == "ca52f48" {
            let request = serde_json::from_value(ordered("p3", Some("B"), None)).unwrap();
            let journal = Journal::open(&test).unwrap();
            let refused = crate::issue::preview(&journal, &config(), Some("Calle 1"), &request, NOW + 1000).err().unwrap();
            assert_eq!(refused.code, "ambiguous_series", "{}", refused.message);
        } else {
            assert_eq!(upcoming(&test, "B", "p3", NOW + 1000), "B20260018");
        }
        issue(&test, "F-10");
        send(&test, &Pretend::says(OK), NOW + 1000).unwrap();
        assert_eq!(crate::seal::verify(&Journal::open(&test).unwrap()), []);
    }
}

/// Second review: a notice kept in «leave.json» was passed over, and the real service recorded again the next year.
#[test]
fn a_notice_of_an_earlier_version_holds() {
    for version in VERSIONS {
        let t = left_by(version, false, "holds");
        assert_eq!(standing(&t.0, NOW + 1000), ("sent".to_owned(), None), "{version}");
        assert_eq!(standing(&t.0, NEXT_YEAR), ("effective".to_owned(), Some("left")), "{version}");
        assert_eq!(imports(&t.0), usize::from(version == "ca52f48"), "taken in once");
        assert_eq!(crate::seal::verify(&real(&t.0)), []);

        let t = left_by(version, true, "holds");
        assert_eq!(standing(&t.0, NOW + 100), ("waiting".to_owned(), None), "{version}");
        assert_eq!(standing(&t.0, NEXT_YEAR), ("not_sent_in_time".to_owned(), None), "{version}");
    }
}

#[test]
fn the_notice_is_taken_in_again_if_it_was_cut_short() {
    let t = left_by("ca52f48", false, "cut");
    let path = t.0.join("production/journal.jsonl");
    real(&t.0);
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..whole.len() - 7]).unwrap();
    assert_eq!(standing(&t.0, NEXT_YEAR), ("effective".to_owned(), Some("left")));
    assert_eq!(imports(&t.0), 1);
}

#[test]
fn a_notice_without_a_known_outcome_is_not_taken_as_accepted() {
    // A message left after the person's yes and the journal holds no answer to it; the file may say that one came.
    for sent_at in ["null", "1798542999"] {
        let t = left_by("ca52f48", false, &format!("unknown-{sent_at}"));
        let path = t.0.join("production/journal.jsonl");
        let journal = fs::read_to_string(&path).unwrap();
        let (unanswered, answer) = journal.trim_end().rsplit_once('\n').unwrap();
        assert!(answer.contains("\"type\":\"answered\""));
        fs::write(&path, format!("{unanswered}\n")).unwrap();
        let text = format!("{{\"year\":2026,\"acceptedAt\":1798542100,\"sentAt\":{sent_at}}}");
        fs::write(t.0.join("production/leave.json"), text).unwrap();
        assert_eq!(standing(&t.0, NEXT_YEAR), ("unknown".to_owned(), Some("left")), "{sent_at}");
    }
}

#[test]
fn a_notice_that_cannot_be_read_closes_the_real_service() {
    for (case, text) in [("cut", "{\"year\":2026,"), ("other", "{\"year\":2026,\"acceptedAt\":1,\"until\":2}")] {
        let t = left_by("ca52f48", true, case);
        let file = t.0.join("production/leave.json");
        fs::write(&file, text).unwrap();
        sign_again(&t.0);
        assert_eq!(standing(&t.0, NOW + 100).1, Some("notice_unreadable"), "{case}");
        assert_eq!(leave::told(&real(&t.0), NOW)["state"], "unreadable");
        let refused = crate::go_live(&t.0, true, &YES, NOW + 100).unwrap_err();
        assert!(refused.code == "notice_unreadable" && refused.message.contains("leave.json"), "{}", refused.message);
        // Once the person has looked at the AEAT and moved the file away, the service is open again.
        fs::rename(&file, t.0.join("production/leave.json.seen")).unwrap();
        assert_eq!(standing(&t.0, NOW + 100), ("none".to_owned(), None), "{case}");
    }
}

/// Second review: the answer of December, taken in after the person opened the service again, brought the old notice back.
#[test]
fn a_late_answer_does_not_bring_an_old_notice_back() {
    let t = left_by("44e704a", true, "late");
    let mut journal = real(&t.0);
    let seq = journal.entries.len() - 1;
    journal.append(Event::Sending { at: NOW + 200, records: vec![seq], incident: false, leaving: Some(2026) }).unwrap();
    leave::restart(&mut journal, NEXT_YEAR).unwrap();
    let results = vec![RecordResult { seq, status: Status::Accepted, code: None, message: None }];
    let answer = Event::Answered { at: NEXT_YEAR + 1, wait_seconds: 60, csv: None, answer_sha256: "0".repeat(64), results };
    journal.append(answer).unwrap();
    drop(journal);
    assert_eq!(standing(&t.0, NEXT_YEAR + 2), ("none".to_owned(), None));
}
