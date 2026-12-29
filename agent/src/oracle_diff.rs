//! Differential tests linking the Lean 4 model (`formal/Oracle/Main.lean`) to the real Rust code.
//!
//! Run via `formal/scripts/diff-test.sh`, which builds `verifactu-oracle` and invokes:
//! `VERIFACTU_ORACLE=... cargo test --locked -p verifactu oracle_diff -- --ignored`
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test stops at the first surprise"
)]
use std::fs;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};
use verifactu_core::{
    Alta, AltaFields, AltaParts, CancelFields, Cents, Correction, Date, InvoiceId, Kind, Line, Nif, Prior, Rate, Regime,
    Rejected, SeriesNumber, Software, Stamp, Tax, Text, seal, seal_cancellation,
};

use crate::journal::{Event, Journal, Operation, REFUSED_CERTIFICATE, REFUSED_MESSAGE, Record, RecordResult, Status, UNREADABLE};
use crate::seal::verify;

struct Oracle {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Oracle {
    fn spawn() -> Self {
        let bin = std::env::var("VERIFACTU_ORACLE").unwrap_or_else(|_| "../formal/.lake/build/bin/verifactu-oracle".to_owned());
        let mut child = Command::new(&bin)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap_or_else(|e| panic!("failed to start Lean oracle at {bin}: {e}"));
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self { child, stdin, stdout }
    }

    fn call(&mut self, req: &Value) -> Value {
        let line = serde_json::to_string(req).unwrap();
        writeln!(self.stdin, "{line}").unwrap();
        self.stdin.flush().unwrap();
        let mut out = String::new();
        let n = self.stdout.read_line(&mut out).unwrap();
        assert!(n > 0, "Lean oracle exited unexpectedly");
        let v: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("invalid JSON from oracle: {e}: {out}"));
        assert!(v.get("error").is_none(), "oracle returned error: {v}");
        v
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// Deterministic xorshift64 PRNG so differential test cases are 100% reproducible.
struct Rng(u64);

impl Rng {
    const fn new(seed: u64) -> Self {
        Self(seed)
    }

    const fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    const fn range(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("verifactu-lean-diff-{}-{tag}-{n}", std::process::id()));
        drop(fs::remove_dir_all(&dir));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn check_alta_hash(oracle: &mut Oracle, f: &AltaFields<'_>, rust_canon: &str, rust_hash: &str) -> Result<(), String> {
    let res = oracle.call(&json!({
        "op": "alta_hash",
        "issuer": f.issuer,
        "number": f.number,
        "date": f.date,
        "kind": f.kind,
        "tax": f.tax,
        "total": f.total,
        "previous": f.previous,
        "at": f.at,
    }));
    let lean_canon = res["canonical"].as_str().unwrap();
    let lean_hash = res["hash"].as_str().unwrap();
    if rust_canon != lean_canon {
        return Err(format!("canonical mismatch: rust={rust_canon} lean={lean_canon}"));
    }
    if rust_hash != lean_hash {
        return Err(format!("hash mismatch: rust={rust_hash} lean={lean_hash}"));
    }
    Ok(())
}

fn check_cancel_hash(oracle: &mut Oracle, f: &CancelFields<'_>, rust_canon: &str, rust_hash: &str) -> Result<(), String> {
    let res = oracle.call(&json!({
        "op": "cancel_hash",
        "issuer": f.issuer,
        "number": f.number,
        "date": f.date,
        "previous": f.previous,
        "at": f.at,
    }));
    let lean_canon = res["canonical"].as_str().unwrap();
    let lean_hash = res["hash"].as_str().unwrap();
    if rust_canon != lean_canon {
        return Err(format!("canonical mismatch: rust={rust_canon} lean={lean_canon}"));
    }
    if rust_hash != lean_hash {
        return Err(format!("hash mismatch: rust={rust_hash} lean={lean_hash}"));
    }
    Ok(())
}

#[test]
#[ignore = "requires Lean verifactu-oracle; run formal/scripts/diff-test.sh"]
fn official_vectors_and_generated_hashes() {
    let mut oracle = Oracle::spawn();
    let v1 = "3C464DAF61ACB827C65FDA19F352A4E3BDC2C640E9E9FC4CC058073F38F12F60";
    let v2 = "F7B94CFD8924EDFF273501B01EE5153E4CE8F259766F88CF6ACB8935802A2B97";
    let v3 = "177547C0D57AC74748561D054A9CEC14B4C4EA23D1BEFD6F2E69E3A388F90C68";

    // Official AEAT vectors (including whitespace trimming on vector 2).
    let official_alta = [
        (
            AltaFields {
                issuer: "89890001K",
                number: "12345678/G33",
                date: "01-01-2024",
                kind: "F1",
                tax: "12.35",
                total: "123.45",
                previous: "",
                at: "2024-01-01T19:20:30+01:00",
            },
            v1,
        ),
        (
            AltaFields {
                issuer: "89890001K",
                number: "12345679/G34",
                date: "01-01-2024",
                kind: "F1",
                tax: "12.35",
                total: "123.45",
                previous: v1,
                at: "2024-01-01T19:20:35+01:00",
            },
            v2,
        ),
        (
            AltaFields {
                issuer: " 89890001K ",
                number: " 12345679/G34 ",
                date: "01-01-2024",
                kind: "F1",
                tax: "12.35",
                total: "123.45",
                previous: v1,
                at: "2024-01-01T19:20:35+01:00",
            },
            v2,
        ),
    ];
    for (f, expected) in official_alta {
        let rc = f.canonical();
        let rh = f.hash();
        assert_eq!(rh.as_str(), expected);
        check_alta_hash(&mut oracle, &f, &rc, rh.as_str()).unwrap();
    }
    let cancel = CancelFields {
        issuer: "89890001K",
        number: "12345679/G34",
        date: "01-01-2024",
        previous: v2,
        at: "2024-01-01T19:20:40+01:00",
    };
    assert_eq!(cancel.hash().as_str(), v3);
    check_cancel_hash(&mut oracle, &cancel, &cancel.canonical(), cancel.hash().as_str()).unwrap();

    // 200 generated Alta cases + 100 generated Cancel cases.
    let mut rng = Rng::new(0x5645_5249_4641_4354);
    let nifs = ["89890001K", "12345678Z", "X1234567L", "B65410011", "A28015865"];
    let kinds = ["F1", "F2", "R1", "R2", "R3", "R4", "R5"];
    let mut prev = String::new();
    for i in 0..200_u64 {
        let issuer = nifs[usize::try_from(rng.range(5)).unwrap()];
        let number = format!("S{}/{:04}-_{}", rng.range(100), i, rng.range(999));
        let date = Date::from_days(20_024 + i64::try_from(rng.range(1500)).unwrap()).to_string();
        let kind = kinds[usize::try_from(rng.range(7)).unwrap()];
        let base = i64::try_from(rng.range(500_000)).unwrap() - 50_000;
        let tax = Cents::new(base * 21 / 100).unwrap().to_string();
        let total = Cents::new(base + base * 21 / 100).unwrap().to_string();
        let at = Stamp::new(1_735_689_600 + i64::try_from(rng.range(60_000_000)).unwrap()).to_string();
        let f = AltaFields { issuer, number: &number, date: &date, kind, tax: &tax, total: &total, previous: &prev, at: &at };
        let rc = f.canonical();
        let rh = f.hash();
        check_alta_hash(&mut oracle, &f, &rc, rh.as_str()).unwrap();
        if i % 5 == 0 {
            prev.clear();
        } else {
            prev = rh.to_string();
        }
    }
    for i in 0..100_u64 {
        let issuer = nifs[usize::try_from(rng.range(5)).unwrap()];
        let number = format!("C-{i}/{}", rng.range(999));
        let date = Date::from_days(20_024 + i64::try_from(rng.range(1500)).unwrap()).to_string();
        let at = Stamp::new(1_735_689_600 + i64::try_from(rng.range(60_000_000)).unwrap()).to_string();
        let f = CancelFields { issuer, number: &number, date: &date, previous: &prev, at: &at };
        let rc = f.canonical();
        let rh = f.hash();
        check_cancel_hash(&mut oracle, &f, &rc, rh.as_str()).unwrap();
        prev = rh.to_string();
    }
}

fn test_software() -> Software {
    Software {
        producer: Text::new("producer", "Altodoma").unwrap(),
        producer_nif: Nif::new("89890001K").unwrap(),
        name: Text::new("name", "Verifactu").unwrap(),
        id: Text::new("id", "AV").unwrap(),
        version: Text::new("version", "0.1.0").unwrap(),
        installation: Text::new("inst", "inst-T").unwrap(),
    }
}

#[derive(Clone)]
struct SealedItem {
    record: Record,
    lean_json: Value,
}

fn build_valid_chain(len: usize, seed: u64) -> Vec<SealedItem> {
    let mut rng = Rng::new(seed);
    let sw = test_software();
    let issuer = Nif::new("89890001K").unwrap();
    let issuer_name = Text::new("issuerName", "Emisor de Prueba").unwrap();
    let mut items: Vec<SealedItem> = Vec::with_capacity(len);
    let mut prev_link = None;
    for seq in 0..len {
        let number = SeriesNumber::new(&format!("F-{seed}-{seq}")).unwrap();
        let date = Date::from_days(20_100 + i64::try_from(seq).unwrap());
        let id = InvoiceId { issuer: issuer.clone(), number: number.clone(), date };
        let at_unix = 1_760_000_000 + i64::try_from(seq * 10).unwrap();
        let stamp = Stamp::new(at_unix);
        let reference = Text::new("ref", &seq.to_string()).unwrap();
        let prev_hash = prev_link.as_ref().map_or_else(String::new, |l: &verifactu_core::Link| l.hash.to_string());
        let is_cancel = seq > 0 && rng.range(3) == 0;
        let (operation, sealed, lean_json) = if is_cancel {
            let s = seal_cancellation(&id, (Prior::Held, Rejected::No), &sw, prev_link.as_ref(), &reference, stamp);
            let j = json!({
                "recordKind": "cancel",
                "issuer": issuer.as_str(),
                "number": number.as_str(),
                "date": date.to_string(),
                "previous": prev_hash,
                "at": stamp.to_string(),
                "storedHash": s.link.hash.as_str(),
            });
            (Operation::Cancel, s, j)
        } else {
            let base = Cents::new(100 + i64::try_from(rng.range(20_000)).unwrap()).unwrap();
            let tax = Cents::new(base.get() * 21 / 100).unwrap();
            let alta = Alta::new(AltaParts {
                id: id.clone(),
                issuer_name: issuer_name.clone(),
                kind: Kind::Simplified,
                operation_date: None,
                description: Text::new("desc", "Servicio").unwrap(),
                recipient: None,
                lines: vec![Line { regime: Regime::General, base, tax: Tax::Charged { rate: Rate::General, tax } }],
            })
            .unwrap();
            let s = seal(&alta, Correction::None, &sw, prev_link.as_ref(), &reference, stamp);
            let j = json!({
                "recordKind": "alta",
                "issuer": issuer.as_str(),
                "number": number.as_str(),
                "date": date.to_string(),
                "kind": "F2",
                "tax": alta.tax().to_string(),
                "total": alta.total().to_string(),
                "previous": prev_hash,
                "at": stamp.to_string(),
                "storedHash": s.link.hash.as_str(),
            });
            (Operation::Alta, s, j)
        };
        let record = Record {
            seq,
            request_id: format!("req-{seed}-{seq}"),
            request_sha256: format!("{seq:064x}"),
            operation,
            issuer: issuer.to_string(),
            number: number.to_string(),
            issue_date: date.iso(),
            sealed_at: at_unix,
            hash: sealed.link.hash.to_string(),
            qr_url: None,
            xml: sealed.xml,
            document: None,
        };
        prev_link = Some(sealed.link);
        items.push(SealedItem { record, lean_json });
    }
    items
}

fn verify_both(oracle: &mut Oracle, items: &[SealedItem], expected: bool) {
    let dir = ScratchDir::new("chain");
    let mut journal = Journal::open(&dir.0).unwrap();
    for (idx, item) in items.iter().enumerate() {
        let mut r = item.record.clone();
        r.seq = idx;
        journal.append(Event::Sealed { record: r }).unwrap();
    }
    let rust_valid = verify(&journal).is_empty();
    let payload: Vec<Value> = items.iter().map(|i| i.lean_json.clone()).collect();
    let response = oracle.call(&json!({ "op": "verify_chain", "records": payload }));
    let lean_valid = response["valid"].as_bool().unwrap();
    assert_eq!(rust_valid, expected, "Rust verify mismatch (expected {expected})");
    assert_eq!(lean_valid, expected, "Lean verify mismatch (expected {expected})");
}

#[test]
#[ignore = "requires Lean verifactu-oracle; run formal/scripts/diff-test.sh"]
fn chain_verification_valid_and_tampered() {
    let mut oracle = Oracle::spawn();
    for seed in 1..=25_u64 {
        let len = usize::try_from(2 + seed % 6).unwrap();
        let valid = build_valid_chain(len, seed);
        verify_both(&mut oracle, &valid, true);

        // 1. Modify record 0's number (in XML and Lean JSON) without recomputing hash.
        let mut modified = valid.clone();
        modified[0].record.xml = modified[0].record.xml.replace(&modified[0].record.number, "TAMPERED-0");
        modified[0].lean_json["number"] = json!("TAMPERED-0");
        verify_both(&mut oracle, &modified, false);

        // 2. Remove record 0 (breaks PrimerRegistro / previous hash rule).
        let removed_first = valid[1..].to_vec();
        verify_both(&mut oracle, &removed_first, false);

        // 3. Remove a middle record when len >= 3 (breaks link of successor).
        if len >= 3 {
            let mut removed_mid = valid.clone();
            removed_mid.remove(1);
            verify_both(&mut oracle, &removed_mid, false);
        }

        // 4. Insert a duplicate record into the middle.
        let mut inserted = valid.clone();
        inserted.insert(1, valid[0].clone());
        verify_both(&mut oracle, &inserted, false);

        // 5. Reorder (swap records 0 and 1).
        let mut swapped = valid.clone();
        swapped.swap(0, 1);
        verify_both(&mut oracle, &swapped, false);
    }
}

fn rust_select_batch(j: &Journal) -> Vec<usize> {
    let queue: Vec<_> = j.entries.iter().filter(|e| e.pending()).collect();
    let after = j.refused.filter(|_| j.set_aside >= 2);
    let skip = queue.iter().position(|e| Some(e.record.seq) > after).unwrap_or(0);
    queue.into_iter().skip(skip).take(j.batch).map(|e| e.record.seq).collect()
}

fn compare_queue_trace(oracle: &mut Oracle, events: &[Event], tag: &str) -> Result<(), String> {
    let dir = ScratchDir::new(tag);
    let mut journal = Journal::open(&dir.0).unwrap();
    let mut lean_events = Vec::with_capacity(events.len());
    for ev in events {
        journal.append(ev.clone()).unwrap();
        lean_events.push(serde_json::to_value(ev).unwrap());
    }
    let res = oracle.call(&json!({ "op": "queue_replay", "events": lean_events }));
    if !res["ok"].as_bool().unwrap_or(false) {
        return Err(format!("Lean rejected valid trace {tag}: {res}"));
    }
    let lean_entries = res["entries"].as_array().unwrap();
    if lean_entries.len() != journal.entries.len() {
        return Err(format!("entry count mismatch: rust={} lean={}", journal.entries.len(), lean_entries.len()));
    }
    for (r, l) in journal.entries.iter().zip(lean_entries.iter()) {
        let rust_status = serde_json::to_value(r.status).unwrap();
        if l["status"] != rust_status {
            return Err(format!("seq {} status mismatch: rust={rust_status} lean={}", r.record.seq, l["status"]));
        }
        if l["stated"].as_bool().unwrap() != r.stated {
            return Err(format!("seq {} stated mismatch: rust={} lean={}", r.record.seq, r.stated, l["stated"]));
        }
        if l["hash"].as_str().unwrap() != r.record.hash {
            return Err(format!("seq {} hash mismatch", r.record.seq));
        }
    }
    let lean_batch = usize::try_from(res["batch"].as_u64().unwrap()).unwrap();
    if lean_batch != journal.batch {
        return Err(format!("batch mismatch: rust={} lean={lean_batch}", journal.batch));
    }
    let lean_sa = usize::try_from(res["setAside"].as_u64().unwrap()).unwrap();
    if lean_sa != journal.set_aside {
        return Err(format!("setAside mismatch: rust={} lean={lean_sa}", journal.set_aside));
    }
    let lean_refused = res["refused"].as_u64().map(|n| usize::try_from(n).unwrap());
    if lean_refused != journal.refused {
        return Err(format!("refused mismatch: rust={:?} lean={lean_refused:?}", journal.refused));
    }
    let rust_sel = rust_select_batch(&journal);
    let lean_sel: Vec<usize> =
        res["selectedBatch"].as_array().unwrap().iter().map(|v| usize::try_from(v.as_u64().unwrap()).unwrap()).collect();
    if rust_sel != lean_sel {
        return Err(format!("selectedBatch mismatch: rust={rust_sel:?} lean={lean_sel:?}"));
    }
    Ok(())
}

fn dummy_record(seq: usize) -> Record {
    Record {
        seq,
        request_id: format!("req-{seq}"),
        request_sha256: format!("{seq:064x}"),
        operation: Operation::Alta,
        issuer: "89890001K".to_owned(),
        number: format!("N-{seq}"),
        issue_date: "2026-12-29".to_owned(),
        sealed_at: 1_798_542_000 + i64::try_from(seq).unwrap(),
        hash: format!("{seq:064X}"),
        qr_url: None,
        xml: format!("<sf:RegistroAlta><sf:Version>0.1.0</sf:Version><seq>{seq}</seq></sf:RegistroAlta>"),
        document: None,
    }
}

#[test]
#[ignore = "requires Lean verifactu-oracle; run formal/scripts/diff-test.sh"]
fn queue_transitions_match_lean() {
    let mut oracle = Oracle::spawn();

    // Trace 1: lost answer, retry, partial answer, duplicate -> Looked, Stated.
    let t1 = vec![
        Event::Sealed { record: dummy_record(0) },
        Event::Sealed { record: dummy_record(1) },
        Event::Sealed { record: dummy_record(2) },
        Event::Sending { at: 100, records: vec![0, 1, 2], incident: false },
        Event::Failed { at: 105, code: "no_answer".to_owned(), detail: "timeout".to_owned() },
        Event::Sending { at: 170, records: vec![0, 1, 2], incident: true },
        Event::Answered {
            at: 172,
            wait_seconds: 60,
            csv: Some("CSV123".to_owned()),
            answer_sha256: "a".repeat(64),
            results: vec![
                RecordResult { seq: 0, status: Status::Accepted, code: None, message: None },
                RecordResult { seq: 1, status: Status::NeedsReview, code: Some("3000".to_owned()), message: None },
                RecordResult { seq: 2, status: Status::NeedsReview, code: Some("3000".to_owned()), message: None },
            ],
        },
        Event::Looked {
            at: 180,
            answer_sha256: "b".repeat(64),
            result: RecordResult { seq: 1, status: Status::Accepted, code: None, message: None },
        },
        Event::Stated {
            at: 200,
            result: RecordResult { seq: 2, status: Status::Accepted, code: None, message: Some("person".to_owned()) },
        },
    ];
    compare_queue_trace(&mut oracle, &t1, "t1").unwrap();

    // Trace 2: unreadable halving, set-aside x2, 3rd refused_message triggers rotation, later accepted clears rotation.
    let t2 = vec![
        Event::Sealed { record: dummy_record(0) },
        Event::Sealed { record: dummy_record(1) },
        Event::Sealed { record: dummy_record(2) },
        Event::Sealed { record: dummy_record(3) },
        Event::Sending { at: 100, records: vec![0, 1, 2, 3], incident: false },
        Event::Failed { at: 101, code: UNREADABLE.to_owned(), detail: "4102".to_owned() },
        Event::Sending { at: 102, records: vec![0, 1], incident: false },
        Event::Failed { at: 103, code: UNREADABLE.to_owned(), detail: "4102".to_owned() },
        Event::Sending { at: 104, records: vec![0], incident: false },
        Event::SetAside {
            at: 105,
            answer_sha256: "c".repeat(64),
            result: RecordResult { seq: 0, status: Status::Rejected, code: Some("4102".to_owned()), message: None },
        },
        Event::Sending { at: 106, records: vec![1], incident: false },
        Event::SetAside {
            at: 107,
            answer_sha256: "d".repeat(64),
            result: RecordResult { seq: 1, status: Status::Rejected, code: Some("4102".to_owned()), message: None },
        },
        Event::Sending { at: 108, records: vec![2], incident: false },
        Event::Failed { at: 109, code: REFUSED_MESSAGE.to_owned(), detail: "4102".to_owned() },
    ];
    compare_queue_trace(&mut oracle, &t2, "t2").unwrap();

    // Trace 3: certificate refused restores prior status.
    let t3 = vec![
        Event::Sealed { record: dummy_record(0) },
        Event::Sending { at: 100, records: vec![0], incident: false },
        Event::Failed { at: 101, code: REFUSED_CERTIFICATE.to_owned(), detail: "403".to_owned() },
    ];
    compare_queue_trace(&mut oracle, &t3, "t3").unwrap();
    run_generated_queue_traces(&mut oracle);
}

fn run_generated_queue_traces(oracle: &mut Oracle) {
    // 25 generated randomized traces.
    let mut rng = Rng::new(0x00C0_FFEE_1234_5678);
    for case in 0..25_u64 {
        let mut events = Vec::new();
        let n_records = usize::try_from(2 + rng.range(6)).unwrap();
        for seq in 0..n_records {
            events.push(Event::Sealed { record: dummy_record(seq) });
        }
        let dir = ScratchDir::new(&format!("gen-{case}"));
        let mut sim = Journal::open(&dir.0).unwrap();
        for ev in &events {
            sim.append(ev.clone()).unwrap();
        }
        for step in 0..12_i64 {
            let batch = rust_select_batch(&sim);
            if batch.is_empty() {
                if let Some(nr) = sim.entries.iter().find(|e| e.status == Status::NeedsReview) {
                    let seq = nr.record.seq;
                    let ev = if rng.range(2) == 0 {
                        Event::Looked {
                            at: 500 + step,
                            answer_sha256: "e".repeat(64),
                            result: RecordResult { seq, status: Status::Accepted, code: None, message: None },
                        }
                    } else {
                        Event::Stated {
                            at: 500 + step,
                            result: RecordResult {
                                seq,
                                status: if rng.range(2) == 0 { Status::Accepted } else { Status::Rejected },
                                code: None,
                                message: None,
                            },
                        }
                    };
                    sim.append(ev.clone()).unwrap();
                    events.push(ev);
                }
                continue;
            }
            let send_ev = Event::Sending { at: 200 + step * 10, records: batch.clone(), incident: step > 3 };
            sim.append(send_ev.clone()).unwrap();
            events.push(send_ev);
            let outcome_ev = match rng.range(5) {
                0 => Event::Failed { at: 201 + step * 10, code: "no_answer".to_owned(), detail: "lost".to_owned() },
                1 => Event::Failed { at: 201 + step * 10, code: UNREADABLE.to_owned(), detail: "4102".to_owned() },
                2 if batch.len() == 1 && sim.set_aside < 2 => Event::SetAside {
                    at: 201 + step * 10,
                    answer_sha256: "f".repeat(64),
                    result: RecordResult {
                        seq: batch[0],
                        status: Status::Rejected,
                        code: Some("4102".to_owned()),
                        message: None,
                    },
                },
                2 if batch.len() == 1 => {
                    Event::Failed { at: 201 + step * 10, code: REFUSED_MESSAGE.to_owned(), detail: "4102".to_owned() }
                }
                3 => Event::Failed { at: 201 + step * 10, code: REFUSED_CERTIFICATE.to_owned(), detail: "403".to_owned() },
                _ => {
                    let results = batch
                        .iter()
                        .map(|&seq| {
                            let status = match rng.range(4) {
                                0 => Status::Accepted,
                                1 => Status::AcceptedWithErrors,
                                2 => Status::Rejected,
                                _ => Status::NeedsReview,
                            };
                            RecordResult { seq, status, code: None, message: None }
                        })
                        .collect();
                    Event::Answered {
                        at: 201 + step * 10,
                        wait_seconds: 60,
                        csv: Some("CSV".to_owned()),
                        answer_sha256: "1".repeat(64),
                        results,
                    }
                }
            };
            sim.append(outcome_ev.clone()).unwrap();
            events.push(outcome_ev);
        }
        compare_queue_trace(oracle, &events, &format!("cmp-{case}")).unwrap();
    }
}

#[test]
#[ignore = "requires Lean verifactu-oracle; run formal/scripts/diff-test.sh"]
fn negative_controls_catch_mutations() {
    let mut oracle = Oracle::spawn();

    // Control 1: mutated canonical string must be caught.
    let f = AltaFields {
        issuer: "89890001K",
        number: "12345678/G33",
        date: "01-01-2024",
        kind: "F1",
        tax: "12.35",
        total: "123.45",
        previous: "",
        at: "2024-01-01T19:20:30+01:00",
    };
    let mutated_canon = f.canonical().replace("12.35", "12.36");
    assert!(
        check_alta_hash(&mut oracle, &f, &mutated_canon, f.hash().as_str()).is_err(),
        "negative control 1 failed: mutated canonical text was not caught"
    );

    // Control 2: mutated hash digest must be caught.
    let mut mutated_hash = f.hash().to_string();
    mutated_hash.replace_range(0..1, "0");
    assert!(
        check_alta_hash(&mut oracle, &f, &f.canonical(), &mutated_hash).is_err(),
        "negative control 2 failed: mutated hash digest was not caught"
    );

    // Control 3: flipped chain-verification verdict must be caught.
    let valid = build_valid_chain(3, 99);
    let mut tampered = valid.clone();
    tampered[0].lean_json["number"] = json!("FORGED");
    let chain_payload: Vec<Value> = tampered.iter().map(|i| i.lean_json.clone()).collect();
    let lean_valid = oracle.call(&json!({ "op": "verify_chain", "records": chain_payload }))["valid"].as_bool().unwrap();
    assert!(!lean_valid, "negative control 3 failed: tampered chain was accepted by Lean");

    // Control 4: mutated queue response (claiming Accepted after lost answer) must be caught.
    let lost_trace = [
        Event::Sealed { record: dummy_record(0) },
        Event::Sending { at: 100, records: vec![0], incident: false },
        Event::Failed { at: 105, code: "no_answer".to_owned(), detail: "lost".to_owned() },
    ];
    let lean_events: Vec<Value> = lost_trace.iter().map(|e| serde_json::to_value(e).unwrap()).collect();
    let queue_response = oracle.call(&json!({ "op": "queue_replay", "events": lean_events }));
    let lean_status = queue_response["entries"][0]["status"].as_str().unwrap();
    assert_eq!(lean_status, "unknown");
    assert_ne!(lean_status, "accepted", "negative control 4 failed: lost answer reported accepted");

    // Control 5: person-stated test record must NOT open go-live in Lean or Rust.
    let stated_test = [
        Event::Sealed { record: dummy_record(0) },
        Event::Sending { at: 100, records: vec![0], incident: false },
        Event::Answered {
            at: 101,
            wait_seconds: 60,
            csv: None,
            answer_sha256: "a".repeat(64),
            results: vec![RecordResult { seq: 0, status: Status::NeedsReview, code: Some("3000".to_owned()), message: None }],
        },
        Event::Stated { at: 102, result: RecordResult { seq: 0, status: Status::Accepted, code: None, message: None } },
    ];
    let stated_json: Vec<Value> = stated_test.iter().map(|e| serde_json::to_value(e).unwrap()).collect();
    let complete_decl = json!({
        "nif": "89890001K",
        "address": "Calle Mayor 1, Madrid",
        "signedOn": "2026-12-29",
        "place": "Madrid",
        "signedVersion": "0.1.0",
    });
    let gl = oracle.call(&json!({
        "op": "go_live",
        "currentVersion": "0.1.0",
        "declaration": complete_decl,
        "testEvents": stated_json,
        "live": null,
        "accepted": true,
    }));
    assert!(!gl["goLiveOk"].as_bool().unwrap(), "negative control 5 failed: person-stated test opened go-live");
    assert!(!gl["admitsProduction"].as_bool().unwrap());
    assert!(gl["admitsTest"].as_bool().unwrap());
}
