//! The program and its Lean model (`formal/`) take the same steps, and after each one they must say the same and their
//! journals must hold the same.
//!
//! The steps call the functions that the commands call (`seal::alta`, `send::turn`, `go_live`…); nothing of the program is
//! written again here. `formal/scripts/diff-test.sh` builds the model and runs this.
use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::process::{Child, ChildStdin, ChildStdout};

use roxmltree::{Document, Node};
use verifactu_core::{AltaFields, CancelFields, Cents, Date, Stamp};

use super::*;
use crate::input::{CancelRequest, SealRequest, StatedRecord};
use crate::journal::{Event, MAX_RECORDS, Operation};
use crate::leave::year_of;
use crate::series::{self, Sort};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const OLD: &str = "0.0.9";
const ISSUER: &str = "89890001K";
const YES: fn(&str, &str) -> Result<(), Fail> = |_, _| Ok(());

struct Model {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Model {
    fn start() -> Self {
        let program = std::env::var("VERIFACTU_ORACLE").expect("run formal/scripts/diff-test.sh");
        let mut child = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Self { child, input, output }
    }

    fn call(&mut self, request: &Value) -> Value {
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert!(answer.get("error").is_none(), "{answer}: {request}");
        answer
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

/// The same numbers in each run (xorshift).
struct Dice(u64);

impl Dice {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound).unwrap()).unwrap()
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

fn text(node: Node<'_, '_>, name: &str) -> Option<String> {
    node.children().find(|n| n.tag_name().name() == name).map(|n| n.text().unwrap_or_default().to_owned())
}

/// A record as its XML says it, read without the program's own reader.
fn read_record(xml: &str) -> Value {
    let xml = format!("<r xmlns:sf=\"x\">{xml}</r>");
    let doc = Document::parse(&xml).unwrap();
    let record = doc.root_element().first_element_child().unwrap();
    let under = |node: Node<'_, '_>, name: &str| node.children().find(|n| n.tag_name().name() == name).map(|n| n.id());
    let node = |id| doc.get_node(id).unwrap();
    let cancel = record.tag_name().name() == "RegistroAnulacion";
    let id = node(under(record, "IDFactura").unwrap());
    let suffix = if cancel { "Anulada" } else { "" };
    let chaining = node(under(record, "Encadenamiento").unwrap());
    let link = under(chaining, "RegistroAnterior").map(node).map(|l| {
        json!({
            "issuer": text(l, "IDEmisorFactura"), "number": text(l, "NumSerieFactura"),
            "date": text(l, "FechaExpedicionFactura"), "digest": text(l, "Huella"),
        })
    });
    let system = node(under(record, "SistemaInformatico").unwrap());
    let flags: Vec<String> = ["Subsanacion", "SinRegistroPrevio", "RechazoPrevio"]
        .iter()
        .filter_map(|name| text(record, name).map(|value| format!("{name}={value}")))
        .collect();
    json!({
        "op": if cancel { "cancel" } else { "alta" }, "issuer": text(id, &format!("IDEmisorFactura{suffix}")),
        "number": text(id, &format!("NumSerieFactura{suffix}")), "date": text(id, &format!("FechaExpedicionFactura{suffix}")),
        "kind": text(record, "TipoFactura"), "tax": text(record, "CuotaTotal"), "total": text(record, "ImporteTotal"),
        "time": text(record, "FechaHoraHusoGenRegistro"), "digest": text(record, "Huella"), "link": link, "flags": flags,
        "version": text(system, "Version"),
    })
}

/// What the program's journal holds, in the words of the model.
fn shown(journal: &Journal) -> Value {
    let entries: Vec<Value> = journal
        .entries
        .iter()
        .map(|e| {
            let r = &e.record;
            let said = read_record(&r.xml);
            assert_eq!(
                (said["number"].as_str(), said["digest"].as_str(), said["issuer"].as_str()),
                (Some(r.number.as_str()), Some(r.hash.as_str()), Some(r.issuer.as_str()))
            );
            let l = &said["link"];
            let link = if l.is_null() { Value::Null } else { json!([l["issuer"], l["number"], l["date"], l["digest"]]) };
            json!({
                "seq": r.seq, "requestId": r.request_id, "op": said["op"], "flags": said["flags"], "sealedAt": r.sealed_at,
                "series": r.series, "issuer": said["issuer"], "number": said["number"], "date": said["date"],
                "time": said["time"], "version": said["version"], "link": link, "digest": said["digest"],
                "status": e.status, "prior": e.prior, "csv": e.csv, "code": e.code, "stated": e.stated,
            })
        })
        .collect();
    let notices: Vec<Value> =
        journal.notices.iter().map(|(year, n)| json!({ "year": year, "carried": n.carried, "confirmed": n.confirmed })).collect();
    let problems: Vec<usize> = seal::verify(journal).iter().map(|p| p.seq).collect();
    json!({
        "entries": entries, "lastSent": journal.last_sent, "wait": journal.wait_seconds, "batch": journal.batch,
        "aside": journal.set_aside, "refused": journal.refused, "notices": notices, "problems": problems,
    })
}

/// The program dies here.
struct Dies;

/// One installation and its model.
struct World {
    home: Temp,
    model: RefCell<Model>,
    dice: RefCell<Dice>,
    now: std::cell::Cell<i64>,
    /// The XML of each record as it was when it was sealed.
    sealed: RefCell<BTreeMap<(bool, usize), String>>,
    /// How often each thing was seen.
    seen: RefCell<BTreeMap<String, usize>>,
    ids: std::cell::Cell<usize>,
    /// The requests made, to repeat some.
    past: RefCell<Vec<(Env, Value)>>,
    /// The bytes of each journal when it was last read, and what it held.
    read: RefCell<BTreeMap<&'static str, (Vec<u8>, Value)>>,
}

fn word(env: Env) -> &'static str {
    if env == Env::Test { "test" } else { "production" }
}

impl World {
    fn new(name: &str, seed: u64) -> Self {
        Self {
            home: Temp::new(name),
            model: RefCell::new(Model::start()),
            dice: RefCell::new(Dice(seed)),
            now: NOW.into(),
            sealed: RefCell::default(),
            seen: RefCell::default(),
            ids: 0.into(),
            past: RefCell::default(),
            read: RefCell::default(),
        }
    }

    /// A new installation in a folder of its own.
    fn restart(&mut self, name: &str) {
        self.home = Temp::new(name);
        self.sealed.borrow_mut().clear();
        self.past.borrow_mut().clear();
        self.read.borrow_mut().clear();
        self.now.set(NOW);
        config().save(&self.home.0).unwrap();
        self.call(&json!({ "do": "reset" }));
    }

    fn call(&self, request: &Value) -> Value {
        self.model.borrow_mut().call(request)
    }

    fn below(&self, n: usize) -> usize {
        self.dice.borrow_mut().below(n)
    }

    fn one_in(&self, n: usize) -> bool {
        self.dice.borrow_mut().one_in(n)
    }

    fn of<T: Copy>(&self, all: &[T]) -> T {
        self.dice.borrow_mut().of(all)
    }

    fn saw(&self, what: &str) {
        *self.seen.borrow_mut().entry(what.to_owned()).or_default() += 1;
    }

    fn dir(&self, env: Env) -> PathBuf {
        self.home.0.join(word(env))
    }

    fn journal(&self, env: Env) -> Journal {
        Journal::open(&self.dir(env)).unwrap()
    }

    fn declared(&self) -> Option<String> {
        declaration::current(&self.home.0).unwrap().map(|d| d.digest)
    }

    /// Both hold the same.
    fn agree(&self, step: &str) {
        let model = self.call(&json!({ "do": "state" }));
        for env in [Env::Test, Env::Production] {
            // Opening a journal waits for the disk: one whose bytes are the same is read once.
            let bytes = fs::read(self.dir(env).join("journal.jsonl")).unwrap_or_default();
            let known = self.read.borrow().get(word(env)).filter(|(before, _)| *before == bytes).map(|(_, held)| held.clone());
            if let Some(held) = known {
                assert_eq!(held, model[word(env)], "{} after {step}", word(env));
                continue;
            }
            let journal = self.journal(env);
            let held = shown(&journal);
            assert_eq!(held, model[word(env)], "{} after {step}", word(env));
            self.read.borrow_mut().insert(word(env), (bytes, held));
            for (seq, xml) in self.sealed.borrow().iter().filter(|((test, _), _)| *test == (env == Env::Test)) {
                assert_eq!(&journal.entries[seq.1].record.xml, xml, "the record changed after {step}");
            }
        }
        let config = Config::load(&self.home.0).unwrap();
        assert_eq!(json!(config.live), model["live"], "after {step}");
        let kept = fs::read(self.home.0.join("go-live.json")).ok().map(|b| serde_json::from_slice::<Value>(&b).unwrap());
        assert_eq!(kept.map_or(Value::Null, |k| json!([k["version"], k["declaration"]])), model["kept"], "after {step}");
        let missing: Vec<String> = config.blockers().iter().map(|b| b.split(':').next().unwrap().to_owned()).collect();
        let request = json!({ "do": "blockers", "version": VERSION, "declared": config.declared.map(|d| d.digest) });
        assert_eq!(json!(missing), self.call(&request)["says"], "blockers after {step}");
        self.saw("states compared");
    }

    fn check(&self, step: &str, ours: &str, model: &Value) {
        assert_eq!(Some(ours), model["says"].as_str(), "{step}: {model}");
        self.saw(&format!("{step}: {ours}"));
        self.agree(step);
    }

    fn tick(&self) {
        let steps = [0, 1, 30, 61, 61, 100, 200, 200, 4000, -30, -61, -200, 86_400 * 9, 86_400 * 200];
        let last = if self.one_in(6) { steps.len() } else { 9 };
        self.now.set(self.now.get() + steps[self.below(last)]);
    }

    /// The request of a new record, for the model.
    fn asked(&self, env: Env, id: &str, request: &str, op: &str, number: &str, date: &str) -> Value {
        let journal = self.journal(env);
        let times = [Some(self.now.get()), journal.entries.last().map(|e| e.record.sealed_at)];
        let clock: Vec<Value> = times.iter().flatten().map(|t| json!({ "at": t, "text": Stamp::new(*t).to_string() })).collect();
        json!({
            "do": "seal", "env": word(env), "version": VERSION, "declared": self.declared(), "year": year_of(self.now.get()),
            "now": self.now.get(), "clock": clock, "requestId": id, "request": request, "op": op, "corrects": false,
            "issuer": ISSUER, "number": number, "date": Date::parse("date", date).unwrap().to_string(),
        })
    }

    /// What `verifactu seal` and `verifactu cancel` do.
    fn record(&self, env: Env, id: &str, asked: &Value, act: impl FnOnce(&mut Journal, &Config, i64) -> Result<Entry, Fail>) {
        let before = self.journal(env).entries.len();
        let model = self.call(asked);
        let (mut journal, config) = crate::locked(&self.home.0, env).unwrap();
        let result = act(&mut journal, &config, self.now.get());
        drop(journal);
        let after = self.journal(env).entries.len();
        let ours = match &result {
            Ok(entry) => {
                assert_eq!((json!(entry.record.seq), entry.record.request_id.as_str()), (model["seq"].clone(), id));
                if after > before { "new" } else { "done" }
            }
            Err(fail) => fail.code,
        };
        if ours == "new" {
            self.sealed.borrow_mut().insert((env == Env::Test, before), result.unwrap().record.xml);
        }
        let op = asked["op"].as_str().unwrap();
        self.check(op, ours, &model);
        if asked["corrects"] == true {
            self.saw(&format!("correction: {ours}"));
        }
        self.saw(&format!("{}: {ours}", word(env)));
    }

    fn request_id(&self) -> String {
        if self.one_in(8) && self.ids.get() > 0 {
            return format!("q{}", self.below(self.ids.get()));
        }
        self.ids.set(self.ids.get() + 1);
        format!("q{}", self.ids.get() - 1)
    }

    fn alta(&self, env: Env, number: &str, series: Option<&str>, corrects: bool) {
        let id = self.request_id();
        let base = i64::try_from(1 + self.below(3)).unwrap() * 10_000;
        let date = if self.one_in(10) { "2026-12-02" } else { "2026-12-01" };
        let mut request = invoice(number);
        request["requestId"] = id.as_str().into();
        request["environment"] = word(env).into();
        request["correctsRecord"] = corrects.into();
        request["series"] = json!(series);
        request["invoice"]["issueDate"] = date.into();
        request["invoice"]["operationDate"] = operation(number).into();
        request["invoice"]["lines"][0]["baseCents"] = base.into();
        request["invoice"]["lines"][0]["taxCents"] = (base * 21 / 100).into();
        request["invoice"]["totalCents"] = (base * 121 / 100).into();
        self.past.borrow_mut().push((env, request.clone()));
        self.send_alta(env, request);
    }

    fn send_alta(&self, env: Env, request: Value) {
        let field = |v: &Value| v.as_str().unwrap().to_owned();
        let (id, invoice) = (field(&request["requestId"]), &request["invoice"]);
        let (number, date) = (field(&invoice["number"]), field(&invoice["issueDate"]));
        let mut asked = self.asked(env, &id, &request.to_string(), "alta", &number, &date);
        let money = |cents: &Value| Cents::new(cents.as_i64().unwrap()).unwrap().to_string();
        asked["corrects"] = request["correctsRecord"].clone();
        asked["series"] = request["series"].clone();
        asked["kind"] = "F1".into();
        asked["tax"] = money(&invoice["lines"][0]["taxCents"]).into();
        asked["total"] = money(&invoice["totalCents"]).into();
        let request: SealRequest = serde_json::from_value(request).unwrap();
        self.record(env, &id, &asked, |journal, config, now| seal::alta(journal, config, request, now));
    }

    fn cancel(&self, env: Env, number: &str) {
        let id = self.request_id();
        let date = if self.one_in(10) { "2026-12-02" } else { "2026-12-01" };
        let request = json!({ "requestId": id, "environment": word(env), "number": number, "issueDate": date });
        self.past.borrow_mut().push((env, request.clone()));
        self.send_cancel(env, request);
    }

    fn send_cancel(&self, env: Env, request: Value) {
        let field = |key: &str| request[key].as_str().unwrap().to_owned();
        let (id, number, date) = (field("requestId"), field("number"), field("issueDate"));
        let asked = self.asked(env, &id, &request.to_string(), "cancel", &number, &date);
        let request: CancelRequest = serde_json::from_value(request).unwrap();
        self.record(env, &id, &asked, |journal, config, now| seal::cancel(journal, config, request, now));
    }

    /// The very same request again, whatever came of it.
    fn repeat(&self) {
        let past = self.past.borrow();
        if past.is_empty() {
            return;
        }
        let (env, request) = past[self.below(past.len())].clone();
        drop(past);
        if request["invoice"].is_null() { self.send_cancel(env, request) } else { self.send_alta(env, request) }
    }

    /// A record that an older version of the program left in the journal of the tests.
    fn old_record(&self, number: &str) {
        let id = format!("old{}", self.ids.replace(self.ids.get() + 1));
        let scratch = self.home.0.join(&id);
        fs::create_dir_all(&scratch).unwrap();
        drop(self.journal(Env::Test));
        fs::copy(self.dir(Env::Test).join("journal.jsonl"), scratch.join("journal.jsonl")).unwrap();
        let mut request = invoice(number);
        request["requestId"] = id.as_str().into();
        request["invoice"]["issueDate"] = "2026-12-01".into();
        request["invoice"]["operationDate"] = operation(number).into();
        let mut asked = self.asked(Env::Test, &id, &request.to_string(), "alta", number, "2026-12-01");
        asked["version"] = OLD.into();
        for (key, value) in [("kind", "F1"), ("tax", "21.00"), ("total", "121.00")] {
            asked[key] = value.into();
        }
        let request: SealRequest = serde_json::from_value(request).unwrap();
        self.record(Env::Test, &id, &asked, |journal, config, now| {
            let mut entry = seal::alta(&mut Journal::open(&scratch)?, config, request, now)?;
            let version = |v: &str| format!("<sf:Version>{v}</sf:Version>");
            entry.record.xml = entry.record.xml.replace(&version(VERSION), &version(OLD));
            journal.append(Event::Sealed { record: entry.record.clone() })?;
            Ok(entry)
        });
    }

    /// One turn of the queue, with an AEAT that answers anything.
    fn turn(&self, env: Env) {
        let (now, year) = (self.now.get(), year_of(self.now.get()));
        let model = self.call(&json!({ "do": "turn", "env": word(env), "now": now, "year": year }));
        let wire = Wire { world: self, env, model: &model, told: RefCell::new(None) };
        let ours = catch_unwind(AssertUnwindSafe(|| turn(&self.dir(env), &config().issuer, &wire, now)));
        let told = wire.told.into_inner();
        let result = match ours {
            Ok(result) => result,
            Err(panic) if panic.is::<Dies>() => {
                self.saw("turn: died");
                self.agree("a crash");
                return;
            }
            Err(panic) => resume_unwind(panic),
        };
        let Some(answer) = told else {
            let ours = match result.unwrap() {
                Turn::Idle => "idle",
                Turn::Wait(seconds) => {
                    assert_eq!(json!(seconds), model["seconds"]);
                    "wait"
                }
                Turn::Answered => panic!("nothing was asked"),
            };
            self.check("turn", ours, &model);
            return;
        };
        self.call(&answer);
        self.saw(&format!("answer: {}", answer["answer"].as_str().unwrap()));
        self.agree(&format!("the answer {answer}"));
    }

    /// `verifactu flush`, first half: the AEAT is asked about the records in review.
    fn settle(&self, env: Env) {
        let journal = self.journal(env);
        let review: Vec<Entry> = journal.entries.iter().filter(|e| e.status == Status::NeedsReview).cloned().collect();
        drop(journal);
        let mut plans = BTreeMap::new();
        for e in &review {
            let months = if operation(&e.record.number).is_some() { vec!["11", "12"] } else { vec!["12"] };
            for month in months {
                let found = (0..self.below(3)).map(|_| self.found(e)).collect::<Vec<Value>>();
                plans.insert((e.record.number.clone(), month.to_owned()), (!self.one_in(12)).then_some(found));
            }
        }
        let asked = Asked { plans: &plans, seen: RefCell::default() };
        let failed = settle(&self.dir(env), &config().issuer, &asked, self.now.get()).is_err();
        let mut fails = false;
        for e in &review {
            let all: Vec<_> = plans.iter().filter(|((n, _), _)| *n == e.record.number).collect();
            // The months are asked in order, until one settles it or fails.
            let known: Vec<&Vec<Value>> = all.iter().map_while(|(_, plan)| plan.as_ref()).collect();
            let look = |months: &[&Vec<Value>]| {
                self.call(&json!({
                    "do": "look", "env": word(env), "requestId": e.record.request_id, "months": months
                }))
            };
            let count = asked.seen.borrow().iter().filter(|n| **n == e.record.number).count();
            if known.len() == all.len() {
                let model = look(&known);
                self.saw(&format!("look: {}", model["says"].as_str().unwrap()));
            } else if count > known.len() {
                fails = true;
            } else {
                // It was settled before the month that fails.
                assert_eq!(look(&known)["says"], "known");
            }
        }
        assert_eq!(failed, fails);
        self.agree("asking the AEAT");
    }

    /// Something that the AEAT may hold under the number of a record.
    fn found(&self, e: &Entry) -> Value {
        let digest = match self.below(4) {
            0 => Value::Null,
            1 => "0".repeat(64).into(),
            _ => e.record.hash.as_str().into(),
        };
        let date = if self.one_in(6) { "02-12-2025".to_owned() } else { spanish(&e.record.issue_date) };
        json!({
            "issuer": if self.one_in(9) { "89890002E" } else { ISSUER }, "number": e.record.number, "date": date, "digest": digest,
            "state": self.of(&["Correcto", "AceptadoConErrores", "Anulado", "Otro"]), "code": self.of(&[None, Some("2001")]),
        })
    }

    fn person(&self, env: Env) {
        let journal = self.journal(env);
        let waiting: Vec<&Entry> = journal.entries.iter().filter(|e| e.status == Status::NeedsReview).collect();
        let any = if waiting.is_empty() || self.one_in(6) { journal.entries.iter().collect() } else { waiting };
        if any.is_empty() {
            return;
        }
        let id = any[self.below(any.len())].record.request_id.clone();
        drop(journal);
        let held = self.one_in(2);
        let model = self.call(&json!({ "do": "person", "env": word(env), "requestId": id, "held": held }));
        let said: StatedRecord =
            serde_json::from_value(json!({ "requestId": id, "environment": word(env), "held": held })).unwrap();
        let ours = seal::state(&mut self.journal(env), &said, self.now.get()).map_or_else(|fail| fail.code, |_| "ok");
        self.check("person", ours, &model);
    }

    fn declare(&self) {
        let model = |digest: Option<String>| self.call(&json!({ "do": "forget", "version": VERSION, "declared": digest }));
        if self.one_in(4) {
            // Somebody deletes it. The yes is ended when the real journal is opened next.
            fs::remove_file(self.home.0.join(format!("declarations/{VERSION}.json"))).unwrap_or_default();
            self.saw("declare: deleted");
        } else {
            let mut who = person();
            who["name"] = self.of(&["PERSONA DE PRUEBA", "OTRA PERSONA"]).into();
            declaration::sign(&self.home.0, serde_json::from_value(who).unwrap(), NOW).unwrap();
            model(self.declared());
            self.saw("declare: signed");
        }
        self.agree("a declaration");
    }

    /// Files of a yes that some version wrote.
    fn keep(&self) {
        let live = self.of(&[None, Some(VERSION), Some(OLD)]);
        let kept = self.of(&[None, Some(VERSION), Some(VERSION), Some(OLD)]);
        let digest = if self.one_in(3) { None } else { self.declared() }.unwrap_or_else(|| "otra".to_owned());
        Config { live: live.map(str::to_owned), ..config() }.save(&self.home.0).unwrap();
        let file = self.home.0.join("go-live.json");
        match kept {
            None => fs::remove_file(file).unwrap_or_default(),
            Some(version) => fs::write(file, json!({ "version": version, "declaration": digest }).to_string()).unwrap(),
        }
        self.call(&json!({ "do": "keep", "live": live, "keptVersion": kept, "keptDigest": digest }));
        self.saw("keep");
        self.agree("other files");
    }

    fn go_live(&self) {
        let (now, year) = (self.now.get(), year_of(self.now.get()));
        let model = self.call(&json!({ "do": "yes", "version": VERSION, "declared": self.declared(), "year": year }));
        let notices = self.journal(Env::Production).notices;
        let ours = crate::go_live(&self.home.0, true, &YES, now).map_or_else(|fail| fail.code, |_| "ok");
        self.check("go-live", ours, &model);
        if ours == "ok" && notices.contains_key(&year) && notices.keys().any(|y| *y < year) {
            self.saw("go-live: a notice of this year stays, one of the past goes");
        }
    }

    fn leave(&self) {
        let now = self.now.get();
        let model = self.call(&json!({ "do": "leave", "year": year_of(now) }));
        let ours = crate::leave_notice(&self.home.0, true, &YES, now).map_or_else(|fail| fail.code, |_| "ok");
        self.check("leave", ours, &model);
    }

    /// The number that `verifactu issue` gives to an invoice, and sometimes the invoice.
    fn issue(&self, env: Env) {
        let stated = self.of(&[None, None, Some("F-"), Some("A/"), Some("B"), Some("B2026"), Some("f-"), Some("Z")]);
        let asked = self.one_in(2).then(|| self.of(&NUMBERS));
        let year = year_of(self.now.get());
        let request =
            json!({ "do": "number", "env": word(env), "usual": format!("F{year}-"), "series": stated, "number": asked });
        let model = self.call(&request);
        let date = Stamp::new(self.now.get()).date();
        let ours = series::number(&self.journal(env), (stated, asked), Sort::Complete, date, &mut Vec::new());
        match ours {
            Err(fail) => self.check("number", fail.code, &model),
            Ok((number, series)) => {
                assert_eq!((json!(number), json!(series)), (model["number"].clone(), model["series"].clone()), "{request}");
                self.check("number", "ok", &model);
                self.saw(if asked.is_some() { "number: by hand" } else { "number: automatic" });
                if self.one_in(2) {
                    self.alta(env, &number, Some(&series), false);
                }
            }
        }
    }

    fn all_seen(&self, wanted: &[&str]) {
        let seen = self.seen.borrow();
        let missing: Vec<_> = wanted.iter().filter(|w| !seen.contains_key(**w)).collect();
        assert!(missing.is_empty(), "never happened: {missing:?}; seen {seen:#?}");
        println!("model cases: {}", seen["states compared"]);
    }
}

const NUMBERS: [&str; 14] =
    ["F-1", "F-2", "F-3", "F-9", "f-1", "F-10", "A/09", "A/10", "B20260017", "B2026-9x", "B18", "7", "Zx", "F-0004"];

/// Some invoices have an operation in the month before, which is where the AEAT may file them.
fn operation(number: &str) -> Option<&'static str> {
    number.ends_with('1').then_some("2026-11-15")
}

fn spanish(iso: &str) -> String {
    Date::parse("date", iso).unwrap().to_string()
}

/// The AEAT, asked what it holds.
struct Asked<'a> {
    plans: &'a BTreeMap<(String, String), Option<Vec<Value>>>,
    seen: RefCell<Vec<String>>,
}

impl Transport for Asked<'_> {
    fn post(&self, body: &str) -> Result<String, Fail> {
        let doc = Document::parse(body).unwrap();
        let find =
            |name: &str| doc.descendants().find(|n| n.tag_name().name() == name).and_then(|n| n.text()).unwrap().to_owned();
        let (number, month) = (find("NumSerieFactura"), find("Periodo"));
        self.seen.borrow_mut().push(number.clone());
        let plan = self.plans[&(number, month)].as_ref();
        let found = plan.ok_or_else(|| Fail::new(Class::Network, "no_answer", "x"))?;
        let mut told = String::new();
        for f in found {
            let leaf = |name: &str, key: &str| f[key].as_str().map(|v| format!("<{name}>{v}</{name}>")).unwrap_or_default();
            write!(
                told,
                "<RegistroRespuestaConsultaFactuSistemaFacturacion><IDFactura>{}{}{}</IDFactura><DatosRegistroFacturacion>{}</DatosRegistroFacturacion><EstadoRegistro>{}{}</EstadoRegistro></RegistroRespuestaConsultaFactuSistemaFacturacion>",
                leaf("IDEmisorFactura", "issuer"),
                leaf("NumSerieFactura", "number"),
                leaf("FechaExpedicionFactura", "date"),
                leaf("Huella", "digest"),
                leaf("EstadoRegistro", "state"),
                leaf("CodigoErrorRegistro", "code"),
            )
            .unwrap();
        }
        Ok(format!("<RespuestaConsultaFactuSistemaFacturacion>{told}</RespuestaConsultaFactuSistemaFacturacion>"))
    }
}

/// The AEAT, taking a message: whatever may come back, and what may happen meanwhile.
struct Wire<'a> {
    world: &'a World,
    env: Env,
    model: &'a Value,
    /// The answer, for the model.
    told: RefCell<Option<Value>>,
}

impl Wire<'_> {
    /// The message is the one that the model chose, with the very bytes that were sealed.
    fn check(&self, body: &str) -> Vec<Entry> {
        assert_eq!(self.model["says"], "send", "{}", self.model);
        let records: Vec<usize> = serde_json::from_value(self.model["records"].clone()).unwrap();
        assert!(!records.is_empty() && records.len() <= MAX_RECORDS);
        let sealed = self.world.sealed.borrow();
        let expected: String = records
            .iter()
            .flat_map(|seq| ["<lr:RegistroFactura>", &sealed[&(self.env == Env::Test, *seq)], "</lr:RegistroFactura>"])
            .collect();
        let (head, rest) = body.split_once("</lr:Cabecera>").unwrap();
        assert_eq!(rest.split("</lr:RegFactuSistemaFacturacion>").next(), Some(expected.as_str()));
        assert_eq!(json!(head.contains("<sf:Incidencia>S</sf:Incidencia>")), self.model["incident"]);
        let end = self.model["leaving"].as_i64().map(|y| format!("<sf:FechaFinVeriFactu>31-12-{y}</sf:FechaFinVeriFactu>"));
        assert_eq!(head.contains("FechaFinVeriFactu"), end.is_some());
        assert!(end.is_none_or(|end| head.contains(&end)));
        let entries = self.world.journal(self.env).entries;
        records.iter().map(|seq| entries[*seq].clone()).collect()
    }

    fn line(&self, e: &Entry) -> Value {
        let w = self.world;
        let (own, other) = match e.record.operation {
            Operation::Alta => ("Alta", "Anulacion"),
            Operation::Cancel => ("Anulacion", "Alta"),
        };
        let (verdict, code) = w.of(&[
            ("Correcto", None),
            ("Correcto", None),
            ("Correcto", None),
            ("AceptadoConErrores", Some("2001")),
            ("Incorrecto", Some("1110")),
            ("Incorrecto", Some("1110")),
            ("Incorrecto", Some("3000")),
            ("Incorrecto", Some("3001")),
            ("Otro", None),
        ]);
        let mut line = json!({
            "issuer": ISSUER, "number": e.record.number, "date": spanish(&e.record.issue_date), "operation": own,
            "ref": e.record.seq.to_string(), "verdict": verdict, "code": code,
        });
        match w.below(24) {
            0 => line["issuer"] = "89890002E".into(),
            1 => line["number"] = "OTRO-1".into(),
            2 => line["date"] = "03-12-2026".into(),
            3 => line["operation"] = other.into(),
            4 => line["ref"] = "777".into(),
            5 | 6 => line["ref"] = Value::Null,
            _ => return line,
        }
        w.saw(if line["ref"].is_null() { "line: no reference" } else { "line: of another record" });
        line
    }

    fn lines(&self, sent: &[Entry]) -> (Value, String) {
        let w = self.world;
        let mut lines = Vec::new();
        for e in sent {
            match w.below(16) {
                0 => w.saw("line: missing"),
                1 => {
                    w.saw("line: twice");
                    lines.extend([self.line(e), self.line(e)]);
                }
                _ => lines.push(self.line(e)),
            }
        }
        if w.one_in(3) {
            lines.reverse();
        }
        let wait = w.of(&[Some(0), Some(60), Some(60), Some(90), Some(7200), Some(999_999_999), Some(-5), None]);
        let csv = w.of(&[None, Some("A-1"), Some("A-2")]);
        let mut xml = String::new();
        for l in &lines {
            let leaf = |name: &str, key: &str| l[key].as_str().map(|v| format!("<{name}>{v}</{name}>")).unwrap_or_default();
            write!(
                xml,
                "<RespuestaLinea><IDFactura>{}{}{}</IDFactura><Operacion>{}</Operacion>{}{}{}</RespuestaLinea>",
                leaf("IDEmisorFactura", "issuer"),
                leaf("NumSerieFactura", "number"),
                leaf("FechaExpedicionFactura", "date"),
                leaf("TipoOperacion", "operation"),
                leaf("RefExterna", "ref"),
                leaf("EstadoRegistro", "verdict"),
                leaf("CodigoErrorRegistro", "code"),
            )
            .unwrap();
        }
        let csv_xml = csv.map(|c| format!("<CSV>{c}</CSV>")).unwrap_or_default();
        let wait_xml = wait.map_or_else(|| "pronto".to_owned(), |w: i64| w.to_string());
        let xml = format!(
            "<RespuestaRegFactuSistemaFacturacion>{csv_xml}<TiempoEsperaEnvio>{wait_xml}</TiempoEsperaEnvio>{xml}</RespuestaRegFactuSistemaFacturacion>"
        );
        (json!({ "answer": "lines", "wait": wait, "csv": csv, "lines": lines }), xml)
    }
}

impl Transport for Wire<'_> {
    fn post(&self, body: &str) -> Result<String, Fail> {
        let w = self.world;
        let sent = self.check(body);
        w.saw("turn: send");
        for (what, is) in [
            ("message: several records", sent.len() > 1),
            ("message: incident", self.model["incident"] == true),
            ("message: leaving", !self.model["leaving"].is_null()),
        ] {
            if is {
                w.saw(what);
            }
        }
        w.agree("a message was noted");
        // The journal is free meanwhile: invoices are issued, and a person speaks.
        for _ in 0..w.below(3) {
            if w.one_in(4) { w.person(self.env) } else { w.alta(self.env, w.of(&NUMBERS), None, false) }
        }
        if w.one_in(12) {
            resume_unwind(Box::new(Dies));
        }
        let fault =
            |code: &str, text: &str| format!("<Fault><faultcode>e:{code}</faultcode><faultstring>{text}</faultstring></Fault>");
        let (told, answer) = match w.below(14) {
            0..=2 => {
                let xml = fault("Client", "Codigo[4102].El XML no cumple el esquema.");
                (json!({ "answer": "unreadable", "code": "4102" }), Ok(xml))
            }
            3 => (json!({ "answer": "message" }), Ok(fault("Client", "Codigo[4109].El NIF no es correcto."))),
            4 => {
                (json!({ "answer": "certificate" }), Err(Fail::new(Class::Certificate, crate::journal::REFUSED_CERTIFICATE, "x")))
            }
            5 => (json!({ "answer": "none" }), Ok(fault("Server", "Codigo[103]."))),
            6 => (json!({ "answer": "none" }), Ok("<otra/>".to_owned())),
            7 => (json!({ "answer": "none" }), Err(Fail::new(Class::Network, "no_answer", "x"))),
            _ => {
                let (told, xml) = self.lines(&sent);
                (told, Ok(xml))
            }
        };
        let mut told = told;
        told["do"] = "answered".into();
        told["env"] = word(self.env).into();
        told["records"] = self.model["records"].clone();
        *self.told.borrow_mut() = Some(told);
        answer
    }
}

/// Records, corrections, cancellations and messages, in the test environment.
fn records(name: &str, seed: u64) {
    let mut w = World::new(name, seed);
    for run in 0..24 {
        w.restart(&format!("{name}-{run}"));
        let numbers = &NUMBERS[..w.of(&[2, 5, 14])];
        for _ in 0..45 {
            w.tick();
            let number = w.of(numbers);
            match w.below(17) {
                16 => w.repeat(),
                0..=3 => w.alta(Env::Test, number, w.of(&[None, None, None, Some("F-"), Some("B")]), false),
                4..=6 => w.alta(Env::Test, number, None, true),
                7 => w.cancel(Env::Test, number),
                8..=12 => w.turn(Env::Test),
                13 | 14 => w.settle(Env::Test),
                _ => w.person(Env::Test),
            }
        }
    }
    w.all_seen(&[
        "alta: new",
        "alta: done",
        "alta: request_changed",
        "alta: number_used",
        "alta: series",
        "alta: clock",
        "correction: new",
        "correction: not_settled",
        "correction: unknown_invoice",
        "cancel: new",
        "cancel: not_settled",
        "cancel: unknown_invoice",
        "turn: idle",
        "turn: wait",
        "turn: send",
        "turn: died",
        "answer: lines",
        "answer: unreadable",
        "answer: message",
        "answer: certificate",
        "answer: none",
        "message: several records",
        "message: incident",
        "line: missing",
        "line: twice",
        "line: no reference",
        "line: of another record",
        "look: known",
        "look: unclear",
        "person: ok",
        "person: not_in_review",
    ]);
}

#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn records_and_messages_as_in_the_model() {
    records("model-a", 0x5645_5249_4641_4354);
}

#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn more_records_and_messages_as_in_the_model() {
    records("model-b", 0x2027_0101_0000_0001);
}

#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn the_real_service_opens_and_closes_as_in_the_model() {
    real_service("model-live", 0x1234_5678_9abc_def1);
}

#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn the_real_service_opens_and_closes_again_as_in_the_model() {
    real_service("model-again", 0x0f0f_1234_0000_4321);
}

/// Both environments, from the first test to leaving.
fn real_service(name: &str, seed: u64) {
    let mut w = World::new(name, seed);
    for run in 0..12 {
        w.restart(&format!("{name}-{run}"));
        for step in 0..60 {
            w.tick();
            let env = if w.one_in(4) { Env::Test } else { Env::Production };
            let number = w.of(&NUMBERS[..6]);
            // Every other run goes the whole way, and what else happens leaves the way open.
            let whole = run % 2 == 0 && step < 40;
            match (step, w.below(24)) {
                (0, _) => w.declare(),
                (1, _) => w.alta(Env::Test, number, None, false),
                (2, _) if run % 4 == 1 => w.old_record("OLD-1"),
                (3..=5, _) => w.turn(Env::Test),
                (6 | 36, _) => w.go_live(),
                (10 | 11 | 21 | 32 | 38, _) if whole => w.alta(Env::Production, &format!("R-{step}"), None, false),
                (20 | 33, _) if whole => w.leave(),
                (22..=28, _) if whole => w.turn(Env::Production),
                (30, _) if whole => w.now.set(w.now.get() + 86_400 * 365),
                (_, 0) if !whole => w.declare(),
                (_, 1 | 2) => w.repeat(),
                (_, 3) if !whole => w.go_live(),
                (_, 4) if !whole => w.keep(),
                (_, 5) if !whole => w.leave(),
                (_, 6..=11) => w.alta(env, number, None, w.one_in(3)),
                (_, 12) => w.cancel(env, number),
                (_, 13) => w.person(env),
                (_, 14) => w.settle(env),
                (_, 15) if w.one_in(3) => w.now.set(w.now.get() + 86_400 * 365),
                _ => w.turn(env),
            }
        }
    }
    // A notice that did not leave in its year, a second one in the next, and then a new yes.
    for run in 0..60 {
        if w.seen.borrow().contains_key("go-live: a notice of this year stays, one of the past goes") {
            break;
        }
        w.restart(&format!("{name}-twice-{run}"));
        w.declare();
        w.alta(Env::Test, "F-1", None, false);
        for _ in 0..3 {
            w.tick();
            w.turn(Env::Test);
        }
        w.go_live();
        w.alta(Env::Production, "F-1", None, false);
        w.leave();
        w.now.set(w.now.get() + 86_400 * 365);
        w.leave();
        w.go_live();
    }
    w.all_seen(&[
        "production: new",
        "production: done",
        "production: not_live",
        "production: left",
        "go-live: ok",
        "go-live: not_ready",
        "go-live: a notice of this year stays, one of the past goes",
        "leave: ok",
        "leave: left",
        "leave: nothing_to_leave",
        "message: leaving",
        "declare: signed",
        "declare: deleted",
        "keep",
    ]);
}

#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn invoices_are_numbered_as_in_the_model() {
    let mut w = World::new("model-numbers", 0x0bad_cafe_0000_0007);
    for run in 0..12 {
        w.restart(&format!("model-numbers-{run}"));
        for _ in 0..50 {
            match w.below(8) {
                0 => w.alta(Env::Test, w.of(&NUMBERS), None, false),
                1 => w.turn(Env::Test),
                2 => w.cancel(Env::Test, w.of(&NUMBERS)),
                _ => w.issue(Env::Test),
            }
            w.now.set(w.now.get() + 100);
        }
    }
    w.all_seen(&[
        "number: ok",
        "number: by hand",
        "number: automatic",
        "number: not_next",
        "number: number_used",
        "number: number",
        "number: ambiguous_series",
        "cancel: new",
    ]);
}

/// Records of earlier versions may not keep their series: the journal is made up here, as no version writes it any more.
#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn numbers_after_records_without_a_series_are_those_of_the_model() {
    const HEADS: [&str; 5] = ["B", "B2026", "F-", "B1", "B20260"];
    const TAILS: [&str; 17] = [
        "20260017", "20260018", "20260019", "0017", "0018", "17", "18", "19", "1", "01", "1000001", "100017", "0001", "19990003",
        "9", "10", "x",
    ];
    let w = World::new("model-old-series", 0x5151_0000_2626_0003);
    let mut journal = w.journal(Env::Test);
    let first = seal::alta(&mut journal, &config(), serde_json::from_value(invoice("F-1")).unwrap(), NOW).unwrap();
    let cases = 6000;
    for _ in 0..cases {
        let mut records = Vec::new();
        journal.entries.clear();
        // Every other journal holds only numbers that read two ways and what may follow them.
        let (heads, tails) = if w.one_in(2) { (&HEADS[..2], &TAILS[..5]) } else { (&HEADS[..], &TAILS[..]) };
        for _ in 0..w.below(6) {
            let mut entry = first.clone();
            let head = w.of(heads);
            entry.record.number = format!("{head}{}", w.of(tails));
            entry.record.series = w.one_in(2).then(|| head.to_owned());
            if w.one_in(6) {
                entry.record.operation = Operation::Cancel;
            }
            records.push(json!({
                "alta": entry.record.operation == Operation::Alta, "number": entry.record.number, "series": entry.record.series
            }));
            journal.entries.push(entry);
        }
        let stated = (!w.one_in(4)).then(|| w.of(heads));
        let asked = w.one_in(2).then(|| format!("{}{}", stated.unwrap_or("B"), w.of(tails)));
        let request = json!({ "do": "number", "records": records, "usual": "F2026-", "series": stated, "number": asked });
        let model = w.call(&request);
        let date = Stamp::new(NOW).date();
        let say = |number: Option<&str>| series::number(&journal, (stated, number), Sort::Complete, date, &mut Vec::new());
        let open = asked.is_some() && stated.is_some() && say(None).is_err_and(|fail| fail.code == "ambiguous_series");
        let said = say(asked.as_deref());
        if open {
            let code = said.as_ref().map_or_else(|fail| fail.code, |_| "ok");
            w.saw(&format!("by hand: {code} where an old invoice begins like the series"));
        }
        match said {
            Err(fail) => {
                assert_eq!(json!(fail.code), model["says"], "{request}");
                w.saw(&format!("{} {}", if asked.is_some() { "by hand:" } else { "automatic:" }, fail.code));
            }
            Ok((number, series)) => {
                assert_eq!(json!({ "says": "ok", "number": number, "series": series }), model, "{request}");
                w.saw(if asked.is_some() { "by hand: ok" } else { "automatic: ok" });
            }
        }
        w.saw("states compared");
    }
    w.all_seen(&[
        "by hand: ok",
        "by hand: not_next",
        "by hand: number",
        "automatic: ok",
        "automatic: ambiguous_series",
        "automatic: number_used",
        "by hand: ambiguous_series",
        "by hand: ok where an old invoice begins like the series",
        "by hand: not_next where an old invoice begins like the series",
    ]);
}

/// Chains that somebody has touched: both name the same places.
#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn an_altered_chain_is_found_where_the_model_finds_it() {
    let mut w = World::new("model-chain", 0x7777_0000_1111_2223);
    for run in 0..6 {
        w.restart(&format!("model-chain-{run}"));
        for n in 0..5 + run {
            w.now.set(w.now.get() + 100);
            w.alta(Env::Test, &format!("C-{n}"), None, false);
        }
        let good: Vec<String> = w.journal(Env::Test).entries.iter().map(|e| e.record.xml.clone()).collect();
        for _ in 0..120 {
            let mut chain = good.clone();
            for _ in 0..=w.below(2) {
                alter(&w, &mut chain);
            }
            let mut journal = w.journal(Env::Test);
            journal.entries.truncate(chain.len());
            while journal.entries.len() < chain.len() {
                journal.entries.push(journal.entries[0].clone());
            }
            let mut records = Vec::new();
            for (seq, (entry, xml)) in journal.entries.iter_mut().zip(&chain).enumerate() {
                let said = read_record(xml);
                let field = |key: &str| said[key].as_str().unwrap().to_owned();
                let (day, year) = (field("date"), 6..10);
                entry.record.seq = seq;
                entry.record.issue_date = format!("{}-{}-{}", &day[year], &day[3..5], &day[..2]);
                (entry.record.issuer, entry.record.number, entry.record.hash) =
                    (field("issuer"), field("number"), field("digest"));
                entry.record.xml.clone_from(xml);
                records.push(said);
            }
            let ours: Vec<usize> = seal::verify(&journal).iter().map(|p| p.seq).collect();
            assert_eq!(json!(ours), w.call(&json!({ "do": "chain", "records": records }))["problems"], "{chain:#?}");
            w.saw(if ours.is_empty() { "chain: good" } else { "chain: altered" });
            w.saw("states compared");
        }
    }
    w.all_seen(&["chain: good", "chain: altered"]);
}

fn own_digest(xml: &str) -> String {
    let said = read_record(xml);
    let field = |key: &str| said[key].as_str().unwrap_or_default().to_owned();
    let (issuer, number, date, at) = (field("issuer"), field("number"), field("date"), field("time"));
    let (kind, tax, total) = (field("kind"), field("tax"), field("total"));
    let previous = said["link"]["digest"].as_str().unwrap_or_default();
    AltaFields { issuer: &issuer, number: &number, date: &date, kind: &kind, tax: &tax, total: &total, previous, at: &at }
        .hash()
        .to_string()
}

/// One change to a chain, of those that somebody could make.
fn alter(w: &World, chain: &mut Vec<String>) {
    let i = w.below(chain.len());
    let said = read_record(&chain[i]);
    let digest = said["digest"].as_str().unwrap().to_owned();
    let link = |name: &str, to: &str| {
        let (head, tail) = chain[i].split_once("<sf:RegistroAnterior>")?;
        let (start, rest) = tail.split_once(&format!("<sf:{name}>"))?;
        let (_, end) = rest.split_once('<')?;
        Some(format!("{head}<sf:RegistroAnterior>{start}<sf:{name}>{to}<{end}"))
    };
    let changed = match w.below(12) {
        0 => Some(chain[i].replacen("<sf:NumSerieFactura>C-", "<sf:NumSerieFactura>D-", 1)),
        1 => Some(chain[i].replacen("<sf:ImporteTotal>", "<sf:ImporteTotal>1", 1)),
        2 => Some(chain[i].replacen("<sf:FechaHoraHusoGenRegistro>2026", "<sf:FechaHoraHusoGenRegistro>2025", 1)),
        // The description is not in the digest.
        3 => Some(chain[i].replacen("Servicios", "Otra cosa", 1)),
        4 => link("NumSerieFactura", "C-77"),
        5 => link("FechaExpedicionFactura", "02-12-2026"),
        6 => link("IDEmisorFactura", "89890002E"),
        // Sealed anew: the record itself is right again, and the next one no longer fits.
        7 => {
            let new = chain[i].replacen("<sf:ImporteTotal>", "<sf:ImporteTotal>1", 1);
            let own = format!("<sf:Huella>{}</sf:Huella>", own_digest(&new));
            let (head, tail) = new.rsplit_once(&format!("<sf:Huella>{digest}</sf:Huella>")).unwrap();
            Some(format!("{head}{own}{tail}"))
        }
        8 => {
            let (head, tail) = chain[i].split_once("<sf:Encadenamiento>").unwrap();
            let (_, tail) = tail.split_once("</sf:Encadenamiento>").unwrap();
            let first = "<sf:Encadenamiento><sf:PrimerRegistro>S</sf:PrimerRegistro></sf:Encadenamiento>";
            Some(format!("{head}{first}{tail}"))
        }
        9 => {
            let k = w.below(chain.len());
            chain.swap(i, k);
            None
        }
        10 if chain.len() > 1 => {
            chain.remove(i);
            None
        }
        _ => {
            let again = chain[i].clone();
            chain.insert(w.below(chain.len()), again);
            None
        }
    };
    if let Some(xml) = changed {
        chain[i] = xml;
    }
}

/// The vectors of the AEAT and made-up fields: the same text and the same digest.
#[test]
#[ignore = "needs the Lean model: formal/scripts/diff-test.sh"]
fn digests_are_those_of_the_model() {
    const FIRST: &str = "3C464DAF61ACB827C65FDA19F352A4E3BDC2C640E9E9FC4CC058073F38F12F60";
    const SECOND: &str = "F7B94CFD8924EDFF273501B01EE5153E4CE8F259766F88CF6ACB8935802A2B97";
    const THIRD: &str = "177547C0D57AC74748561D054A9CEC14B4C4EA23D1BEFD6F2E69E3A388F90C68";
    let mut model = Model::start();
    let mut cases = 0;
    let mut alta = |f: &AltaFields<'_>| {
        let said = model.call(&json!({
            "do": "text", "op": "alta", "issuer": f.issuer, "number": f.number, "date": f.date, "kind": f.kind, "tax": f.tax,
            "total": f.total, "time": f.at, "digest": "",
            "link": (!f.previous.is_empty()).then(|| json!({ "issuer": "", "number": "", "date": "", "digest": f.previous })),
        }));
        assert_eq!((said["text"].as_str(), said["digest"].as_str()), (Some(&*f.canonical()), Some(f.hash().as_str())));
        cases += 1;
        f.hash().to_string()
    };
    let (date, kind, tax, total) = ("01-01-2024", "F1", "12.35", "123.45");
    let one = AltaFields {
        issuer: "89890001K",
        number: "12345678/G33",
        date,
        kind,
        tax,
        total,
        previous: "",
        at: "2024-01-01T19:20:30+01:00",
    };
    let two = AltaFields { number: "12345679/G34", previous: FIRST, at: "2024-01-01T19:20:35+01:00", ..one };
    let blanks = AltaFields { issuer: " 89890001K ", number: " 12345679/G34 ", ..two };
    assert_eq!([alta(&one), alta(&two), alta(&blanks)], [FIRST, SECOND, SECOND]);
    let mut dice = Dice(0x5645_5249_4641_4354);
    let mut previous = String::new();
    for _ in 0..200 {
        let number = format!("{}S{}/{:04}{}", dice.of(&["", " "]), dice.below(100), dice.below(9999), dice.of(&["", " ", "-_"]));
        let cents = i64::try_from(dice.below(500_000)).unwrap() - 50_000;
        let (tax, total) = (Cents::new(cents / 5).unwrap().to_string(), Cents::new(cents).unwrap().to_string());
        let date = Date::from_days(20_000 + i64::try_from(dice.below(1500)).unwrap()).to_string();
        let at = Stamp::new(1_735_689_600 + i64::try_from(dice.below(60_000_000)).unwrap()).to_string();
        let kind = dice.of(&["F1", "F2", "R1", "R4", "R5"]);
        let f = AltaFields {
            issuer: ISSUER,
            number: &number,
            date: &date,
            kind,
            tax: &tax,
            total: &total,
            previous: &previous,
            at: &at,
        };
        previous = if dice.one_in(5) { String::new() } else { alta(&f) };
    }
    let mut cancel = |number: &str, previous: &str, at: &str| {
        let f = CancelFields { issuer: ISSUER, number, date, previous, at };
        let said = model.call(&json!({
            "do": "text", "op": "cancel", "issuer": f.issuer, "number": f.number, "date": f.date, "time": f.at, "digest": "",
            "link": (!previous.is_empty()).then(|| json!({ "issuer": "", "number": "", "date": "", "digest": previous })),
        }));
        assert_eq!((said["text"].as_str(), said["digest"].as_str()), (Some(&*f.canonical()), Some(f.hash().as_str())));
        cases += 1;
        f.hash().to_string()
    };
    assert_eq!(cancel("12345679/G34", SECOND, "2024-01-01T19:20:40+01:00"), THIRD);
    for n in 0..50 {
        cancel(&format!(" X-{n} "), dice.of(&["", FIRST, SECOND]), &Stamp::new(NOW + n).to_string());
    }
    println!("model cases: {cases}");
}
