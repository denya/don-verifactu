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

/// This build is of another version, so neither the signature nor the accepted test of these versions counts any longer: the
/// real service is closed until the person signs the new text and the AEAT's test service accepts a record of this build.
fn sign_again(home: &Path) {
    assert!(!Config::load(home).unwrap().is_live(), "a signature of another text still counts");
    let stored: Value = serde_json::from_slice(&fs::read(home.join("declarations/0.2.0.json")).unwrap()).unwrap();
    let signer = serde_json::from_value(stored["signer"].clone()).unwrap();
    crate::declare(home, signer, true, &YES).unwrap();
    assert_eq!(crate::go_live(home, true, &YES, NOW).unwrap_err().code, "not_ready", "a test of another version still counts");
    let test = home.join("test");
    issue(&test, "ENSAYO-1");
    send(&test, &Pretend::says(OK), NOW).unwrap();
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
        // «B10017», «F-11999» and «F-20240» are there too. The later version kept the series that it read for each, and
        // that stands. The oldest kept none: the person is asked, and is told the latest such number.
        for (series, latest, next) in [("B", "B10017", "B20260018"), ("F-", "F-20240", "F-20241")] {
            if version == "44e704a" {
                assert_eq!(upcoming(&test, series, "p3", NOW + 1000), next);
                continue;
            }
            let ask = |request: Value| {
                let request = serde_json::from_value(request).unwrap();
                let journal = Journal::open(&test).unwrap();
                crate::issue::preview(&journal, &config(), Some("Calle 1"), &request, NOW + 1000)
            };
            let refused = ask(ordered("p3", Some(series), None)).err().unwrap();
            assert_eq!(refused.code, "ambiguous_series", "{}", refused.message);
            assert!(refused.message.contains(latest), "{}", refused.message);
            assert_eq!(ask(ordered("p4", Some(series), Some(next))).unwrap().invoice.number, next);
        }
        issue(&test, "F-10");
        send(&test, &Pretend::says(OK), NOW + 1000).unwrap();
        assert_eq!(crate::seal::verify(&Journal::open(&test).unwrap()), []);
    }
}

/// Second review: a notice kept in «leave.json» was passed over, and the real service recorded again the next year.
#[test]
fn a_notice_of_an_earlier_version_holds() {
    // The file of the oldest version does not tell whether the AEAT took the notice, sent or not: it is not known.
    for waiting in [false, true] {
        let t = left_by("ca52f48", waiting, "holds");
        assert_eq!(standing(&t.0, NOW + 1000), ("unknown".to_owned(), None), "{waiting}");
        assert_eq!(standing(&t.0, NEXT_YEAR), ("unknown".to_owned(), Some("left")), "{waiting}");
        assert_eq!(imports(&t.0), 1, "taken in once");
        assert_eq!(crate::seal::verify(&real(&t.0)), []);
    }
    for (waiting, now, then, refused) in [(false, "sent", "effective", Some("left")), (true, "waiting", "not_sent_in_time", None)]
    {
        let t = left_by("44e704a", waiting, "holds");
        assert_eq!(standing(&t.0, NOW + 1000), (now.to_owned(), None), "{waiting}");
        assert_eq!(standing(&t.0, NEXT_YEAR), (then.to_owned(), refused), "{waiting}");
        assert_eq!(imports(&t.0), 0);
    }
}

/// Third review: a notice given in the same second as an earlier message was taken for one that the AEAT had accepted.
#[test]
fn an_imported_notice_is_confirmed_only_by_an_answer_after_it() {
    let t = left_by("ca52f48", true, "same-second");
    let text = format!("{{\"year\":2026,\"acceptedAt\":{NOW},\"sentAt\":null}}");
    fs::write(t.0.join("production/leave.json"), text).unwrap();
    assert_eq!(standing(&t.0, NOW), ("unknown".to_owned(), None));
    // The next message gives the date, and what the AEAT accepts of it is evidence.
    let mut journal = real(&t.0);
    let seq = journal.entries.len() - 1;
    journal.append(Event::Sending { at: NOW + 200, records: vec![seq], incident: false, leaving: Some(2026) }).unwrap();
    let results = vec![RecordResult { seq, status: Status::Accepted, code: None, message: None }];
    let answer = Event::Answered { at: NOW + 200, wait_seconds: 60, csv: None, answer_sha256: "0".repeat(64), results };
    journal.append(answer).unwrap();
    drop(journal);
    assert_eq!(standing(&t.0, NOW + 300), ("sent".to_owned(), None));
}

#[test]
fn the_notice_is_taken_in_again_if_it_was_cut_short() {
    let t = left_by("ca52f48", false, "cut");
    let path = t.0.join("production/journal.jsonl");
    real(&t.0);
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..whole.len() - 7]).unwrap();
    assert_eq!(standing(&t.0, NEXT_YEAR), ("unknown".to_owned(), Some("left")));
    assert_eq!(imports(&t.0), 1);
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

/// The made-up invoice of `rehearse`, sent to a pretend AEAT that answers `verdict`.
fn rehearsed(verdict: &'static str) -> impl Fn(&Path) -> Result<Value, Fail> {
    move |home| {
        let test = home.join("test");
        let before = Journal::open(&test).unwrap().entries.len();
        issue(&test, &format!("ENSAYO-{before}"));
        // Each one after the pause that the AEAT asked for.
        send(&test, &Pretend::says(verdict), NOW + 1000 * i64::try_from(before).unwrap()).unwrap();
        Ok(json!({ "record": { "status": "rejected", "errorMessage": "NIF no identificado" }, "flush": {} }))
    }
}

/// The items of `steps`, for what is missing now.
fn to_do(home: &Path) -> Vec<String> {
    let config = Config::load(home).unwrap();
    crate::steps(&config, &config.blockers()).unwrap().into_iter().map(str::to_owned).collect()
}

/// Denis, 30 December 2026: three steps after every update were too many. The law asks for a declaration for each version; the
/// rest the program does by itself, and asks once.
#[test]
fn an_update_takes_one_question() {
    let t = left_by(VERSIONS[1], true, "update");
    let said = RefCell::new(Vec::new());
    let ask = |question: &str, _: &str| -> Result<(), Fail> {
        said.borrow_mut().push(question.to_owned());
        Ok(())
    };
    assert_eq!(to_do(&t.0), ["update"]);
    let config = Config::load(&t.0).unwrap();
    assert!(config.admits(Env::Production).unwrap_err().message.contains("go-live --accept"));
    // Nothing is signed or asked while the AEAT does not take a record of this version.
    let refused = crate::open_real(&t.0, true, &rehearsed(REJECTED), &ask, NOW).unwrap_err();
    assert_eq!(refused.code, "not_tested");
    assert!(refused.message.contains("NIF no identificado") && said.borrow().is_empty());
    assert_eq!(crate::open_real(&t.0, false, &rehearsed(OK), &ask, NOW).unwrap_err().code, "not_accepted");
    assert!(said.borrow().is_empty() && Config::load(&t.0).unwrap().declared.is_none());
    // A no leaves everything as it was.
    let no = |_: &str, _: &str| -> Result<(), Fail> { Err(crate::consent::refused()) };
    assert_eq!(crate::open_real(&t.0, true, &rehearsed(OK), &no, NOW).unwrap_err().code, "not_confirmed");
    assert!(!Config::load(&t.0).unwrap().is_live() && Config::load(&t.0).unwrap().declared.is_none());

    crate::open_real(&t.0, true, &|_| panic!("it is tested already"), &ask, NOW).unwrap();
    assert!(Config::load(&t.0).unwrap().is_live() && to_do(&t.0).is_empty());
    let stored: Value = serde_json::from_slice(&fs::read(t.0.join("declarations/0.2.0.json")).unwrap()).unwrap();
    let [question] = &said.borrow()[..] else { panic!("{said:?}") };
    let named = |field: &str| question.contains(stored["signer"][field].as_str().unwrap());
    assert!(["name", "nif", "address", "place"].into_iter().all(named), "{question}");
    assert!(question.contains(env!("CARGO_PKG_VERSION")) && question.contains("sigue abierto"), "{question}");
}

/// Whoever never went live, or has left, hears what it commits to; a text that says something else is shown before it is signed.
#[test]
fn an_update_says_what_is_new_to_the_person() {
    let t = left_by(VERSIONS[1], true, "update-news");
    let file = t.0.join("declarations/0.2.0.json");
    let mut stored: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let told = || crate::open_real(&t.0, false, &rehearsed(OK), &YES, NOW).unwrap_err().message;
    let mut write = |text: String| {
        stored["digest"] = crate::journal::sha256(text.as_bytes()).into();
        stored["text"] = text.into();
        fs::write(&file, stored.to_string()).unwrap();
    };
    let signer: crate::declaration::Signer =
        serde_json::from_value(serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap()["signer"].clone()).unwrap();
    let now = signer.text(NOW).unwrap();
    let day = verifactu_core::Stamp::new(NOW).date().to_string();
    let signed_on = serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap()["signedOn"].as_str().unwrap().to_owned();
    write(now.replace(env!("CARGO_PKG_VERSION"), "0.2.0").replace(&day, &signed_on));
    assert!(told().contains("cambian la versión y la fecha") && !told().contains(&now));
    write("OTRO TEXTO".to_owned());
    assert!(told().contains("El texto ha cambiado") && told().contains(&now));

    let mut config = Config::load(&t.0).unwrap();
    config.live = None;
    config.save(&t.0).unwrap();
    assert_eq!(to_do(&t.0), ["go-live"]);
    assert!(told().contains("6 de octubre de 2028") && told().contains("Navarra"));
    // A signature that somebody edited is nobody's.
    fs::write(&file, fs::read_to_string(&file).unwrap().replace("OTRO TEXTO", "OTRO")).unwrap();
    assert_eq!(to_do(&t.0), ["declaration", "go-live"]);
    assert_eq!(crate::open_real(&t.0, true, &|_| panic!("nothing to test yet"), &YES, NOW).unwrap_err().code, "not_ready");
}
