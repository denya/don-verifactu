//! `verifactu mcp` and `verifactu connect`, run as an assistant runs them. No window opens: a debug build takes the person's
//! answers from `VERIFACTU_TEST_*`. Nothing reaches the AEAT.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "a test stops at the first surprise"
)]
use std::fs;
use std::io::{BufRead as _, BufReader, ErrorKind, Write as _};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use base64ct::{Base64, Encoding as _};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

const PASSWORD: &str = "clave-que-no-sale-1";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("verifactu-mcp-{}-{name}", std::process::id()));
        fs::remove_dir_all(&dir).unwrap_or_default();
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn program(&self, args: &[&str], said: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_verifactu"));
        command
            .args(args)
            .env_remove("VERIFACTU_CERTIFICATE_FROM_ENV")
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("VERIFACTU_HOME", self.0.join("home"))
            .env("VERIFACTU_PASSWORD_COMMAND", format!("echo {PASSWORD}"))
            .env("VERIFACTU_TEST_CONSENT", said)
            .env("VERIFACTU_TEST_FILE", self.0.join("me.p12"))
            .env("VERIFACTU_TEST_PASSWORD", PASSWORD);
        command
    }

    /// One command with its input; the person says `said` if the program asks.
    fn run(&self, args: &[&str], input: &Value, said: &str) -> Value {
        let mut child = self.program(args, said).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        // A command that takes no input may be done before it is written: what it answered is checked all the same.
        let written = child.stdin.take().unwrap().write_all(input.to_string().as_bytes());
        assert!(written.as_ref().map_or_else(|e| e.kind() == ErrorKind::BrokenPipe, |()| true), "{written:?}");
        serde_json::from_slice(&child.wait_with_output().unwrap().stdout).unwrap()
    }

    /// Calls tools one after another and returns what the program answered to each.
    fn tools(&self, said: &str, calls: &[(&str, Value)]) -> Vec<Value> {
        let lines: Vec<String> = calls
            .iter()
            .enumerate()
            .map(|(id, (name, arguments))| request(id, "tools/call", &json!({ "name": name, "arguments": arguments })))
            .collect();
        let answers = serve(self.program(&["mcp"], said), &lines);
        assert_eq!(answers.len(), calls.len(), "{answers:?}");
        answers.iter().map(told).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap_or_default();
    }
}

/// Sends these lines to a server and returns every line that it wrote.
fn serve(mut command: Command, lines: &[String]) -> Vec<Value> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    for line in lines {
        writeln!(input, "{line}").unwrap();
    }
    drop(input);
    let out = BufReader::new(child.stdout.take().unwrap()).lines().map(|l| serde_json::from_str(&l.unwrap()).unwrap());
    let out = out.collect();
    assert!(child.wait().unwrap().success());
    out
}

fn request(id: usize, method: &str, params: &Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

fn told(answer: &Value) -> Value {
    let text = answer["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{answer}"));
    let told: Value = serde_json::from_str(text).unwrap();
    assert_eq!(answer["result"]["isError"], json!(told["ok"] != json!(true)));
    told
}

fn issuer() -> Value {
    json!({ "nif": "89890001K", "name": "EMISOR DE PRUEBA", "address": "Calle Inventada 1, 08001 Barcelona" })
}

fn order(id: &str, environment: &str) -> Value {
    json!({
        "requestId": id, "environment": environment,
        "customer": { "name": "CLIENTE DE PRUEBA", "nif": "89890002E", "address": "Calle del Cliente 2, 28013 Madrid" },
        "lines": [{ "description": "Consultoría", "unitPriceCents": 10_000, "rateBps": 2100 }]
    })
}

/// The number of the first complete invoice, whatever the year in which the tests run.
fn first_number() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
    format!("F{}-0001", verifactu_core::Stamp::new(now.try_into().unwrap()).date().year())
}

fn code(answer: &Value) -> &str {
    answer["error"]["code"].as_str().unwrap_or_default()
}

#[test]
fn both_kinds_of_client_are_answered() {
    let home = Home::new("handshake");
    let meta = |version: &str| json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": version } });
    let lines = [
        request(1, "initialize", &json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {} })),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
        request(2, "tools/list", &json!({})),
        request(3, "server/discover", &meta("2026-07-28")),
        request(4, "tools/list", &meta("2099-01-01")),
        request(5, "initialize", &json!({ "protocolVersion": "1999-01-01" })),
        request(6, "resources/templates/list", &json!({})),
    ];
    let answers = serve(home.program(&["mcp"], "no"), &lines);
    assert_eq!(answers.len(), 6);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(answers[0]["result"]["instructions"].as_str().unwrap().contains("doctor"));
    let tools = answers[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "issue_invoice" && t["annotations"]["destructiveHint"] == true));
    // What a person decides by a command that asks nobody is not offered.
    assert!(tools.iter().all(|t| !["state", "seal", "flush", "cert"].contains(&t["name"].as_str().unwrap())));
    assert_eq!(answers[2]["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(answers[3]["error"]["code"], -32022);
    assert_eq!(answers[4]["result"]["protocolVersion"], "2025-11-25");
    assert!(answers[5]["result"]["resourceTemplates"][0]["uriTemplate"].as_str().unwrap().starts_with("verifactu://"));
}

#[test]
fn hostile_input_gets_an_error_and_the_server_goes_on() {
    let home = Home::new("hostile");
    let call = |id, name: &str, arguments: Value| request(id, "tools/call", &json!({ "name": name, "arguments": arguments }));
    let lines = [
        "not json".to_owned(),
        "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]".to_owned(),
        "[".repeat(100_000),
        "x".repeat(3 << 20),
        "{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":\"ping\"}".to_owned(),
        "{\"id\":1,\"method\":\"ping\"}".to_owned(),
        request(2, "no/such", &json!({})),
        call(3, "state", json!({})),
        request(4, "tools/call", &json!({ "name": "doctor", "arguments": 7 })),
        request(5, "resources/read", &json!({ "uri": "verifactu://invoice/test/../../config.json" })),
        request(6, "resources/read", &json!({ "uri": "file:///etc/passwd" })),
        call(7, "setup", json!({ "nif": "89890001K", "name": "A", "extra": true })),
        call(8, "status", json!({ "environment": "--accept" })),
        call(9, "invoices", json!({ "environment": "test", "number": "--write" })),
        json!({ "jsonrpc": "2.0", "method": "notifications/unknown", "params": { "x": 1 } }).to_string(),
        String::new(),
        request(10, "ping", &json!({})),
    ];
    let answers = serve(home.program(&["mcp"], "yes"), &lines);
    // A ping is answered at once, maybe before the calls still in their turn.
    assert_eq!(answers.len(), lines.len() - 2);
    assert!(answers.iter().any(|a| a["id"] == 10 && a["result"].is_object()));
    let of = |id: u64| answers.iter().find(|a| a["id"] == id).unwrap();
    for id in [2, 3, 4, 5, 6] {
        assert!(of(id)["error"]["code"].is_i64(), "{id}: {}", of(id));
    }
    for id in [7, 8, 9] {
        assert_eq!(told(of(id))["ok"], false);
    }
    let unnamed: Vec<_> = answers.iter().filter(|a| a["id"].is_null()).map(|a| a["error"]["code"].as_i64().unwrap()).collect();
    assert_eq!(unnamed, [-32700, -32600, -32700, -32600, -32600, -32600]);
    assert!(!home.0.join("home/config.json").exists());
}

#[test]
fn a_cancelled_call_that_has_not_started_does_not_run() {
    let home = Home::new("cancelled");
    let slow = request(1, "tools/call", &json!({ "name": "doctor", "arguments": {} }));
    let unwanted = request(2, "tools/call", &json!({ "name": "setup", "arguments": issuer() }));
    let cancel = json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 2 } }).to_string();
    let answers = serve(home.program(&["mcp"], "no"), &[slow, unwanted, cancel]);
    assert_eq!(answers.len(), 1);
    assert!(!home.0.join("home/config.json").exists());
}

#[test]
fn from_nothing_to_a_test_invoice_and_its_pdf() {
    let home = Home::new("flow");
    let answers = home.tools(
        "no",
        &[
            ("doctor", json!({})),
            ("setup", issuer()),
            ("preview_invoice", order("a", "test")),
            ("issue_invoice", order("a", "test")),
            ("invoices", json!({ "environment": "test", "number": first_number() })),
            ("cancel_invoice", json!({ "requestId": "c", "environment": "test", "number": first_number(), "issueDate": "x" })),
            ("status", json!({ "environment": "test" })),
        ],
    );
    assert_eq!(answers[0]["result"]["missing"], json!(["setup"]));
    let number = answers[3]["result"]["number"].as_str().unwrap().to_owned();
    // What the person is shown before they say yes.
    let shown = &answers[2]["result"];
    assert_eq!(shown["customerDetails"], json!(["NIF 89890002E", "Calle del Cliente 2, 28013 Madrid"]));
    assert_eq!((&shown["lines"][0]["amount"]["cents"], &shown["summary"][1]["cents"]), (&json!(10_000), &json!(2_100)));
    // With no certificate it stays here for good, and nobody is told of an error.
    assert_eq!(answers[3]["result"]["status"], "local", "{}", answers[3]);
    assert_eq!((&answers[3]["result"]["sending"]["skipped"], answers[3]["result"]["sending"].get("error")), (&json!(true), None));
    assert_eq!(answers[6]["result"]["pending"], 0);
    assert_eq!(answers[2]["result"]["number"], json!(number));
    assert!(fs::read(answers[3]["result"]["file"].as_str().unwrap()).unwrap().starts_with(b"%PDF"));
    assert_eq!(answers[6]["result"]["records"].as_array().unwrap().len(), 1);
    let uri = format!("verifactu://invoice/test/{number}");
    let lines = [request(1, "resources/list", &json!({})), request(2, "resources/read", &json!({ "uri": uri }))];
    let answers = serve(home.program(&["mcp"], "no"), &lines);
    assert_eq!(answers[0]["result"]["resources"][0]["uri"], json!(uri));
    let blob = answers[1]["result"]["contents"][0]["blob"].as_str().unwrap();
    assert!(Base64::decode_vec(blob).unwrap().starts_with(b"%PDF"));
}

/// Writes an event into a journal, as if the message had left or the AEAT had answered: no test can ask the AEAT.
fn happened(home: &Home, environment: &str, event: &Value) {
    let file = home.0.join(format!("home/{environment}/journal.jsonl"));
    let journal = fs::read_to_string(&file).unwrap();
    let last = journal.lines().last().unwrap().split_once(' ').unwrap().0.to_owned();
    let line = format!("{{\"prev\":\"{last}\",\"event\":{event}}}");
    fs::write(&file, format!("{journal}{:x} {line}\n", Sha256::digest(line.as_bytes()))).unwrap();
}

/// An installation that is live, with the person's two yeses given to a test build.
fn live(name: &str) -> Home {
    let home = Home::new(name);
    home.run(&["setup"], &issuer(), "no");
    home.run(&["issue", "--no-send"], &order("t", "test"), "no");
    let accepted = json!({ "type": "answered", "at": 1, "waitSeconds": 0, "csv": "A-TEST", "answerSha256": "0",
                           "results": [{ "seq": 0, "status": "accepted", "code": null, "message": null }] });
    happened(&home, "test", &accepted);
    let signer = json!({ "name": "PRODUCTOR DE PRUEBA", "nif": "00000000T", "address": "Calle Inventada 1, 08001 Barcelona",
                         "place": "Barcelona, España", "role": "author" });
    assert_eq!(home.run(&["declare", "--accept"], &signer, "yes")["ok"], true);
    assert_eq!(home.run(&["go-live", "--accept"], &json!(null), "yes")["ok"], true);
    home
}

#[test]
fn a_real_invoice_takes_the_persons_yes_in_the_window() {
    let home = live("real");
    let records = |home: &Home| {
        home.tools("no", &[("status", json!({ "environment": "production" }))])[0]["result"]["records"].as_array().unwrap().len()
    };
    let approved = home.tools("no", &[("preview_invoice", order("r1", "production"))])[0]["result"]["approved"].clone();
    let mut request = order("r1", "production");
    request["send"] = false.into();
    // Without «approved», and with one that does not match, nothing is asked and nothing made: not even with a yes.
    assert_eq!(code(&home.tools("yes", &[("issue_invoice", request.clone())])[0]), "approved");
    request["approved"] = "0000000000000000".into();
    assert_eq!(code(&home.tools("yes", &[("issue_invoice", request.clone())])[0]), "approved");
    request["approved"] = approved;
    // The chat's yes is not enough.
    assert_eq!(code(&home.tools("no", &[("issue_invoice", request.clone())])[0]), "not_confirmed");
    assert_eq!(records(&home), 0);
    let issued = &home.tools("yes", &[("issue_invoice", request.clone())])[0];
    assert_eq!(issued["ok"], true, "{issued}");
    // Repeating the same request records nothing, so nothing is asked.
    assert_eq!(home.tools("no", &[("issue_invoice", request)])[0]["ok"], true);
    assert_eq!(records(&home), 1);

    let shown = &home.tools("no", &[("invoices", json!({ "environment": "production", "number": first_number() }))])[0];
    let mut correction = shown["result"]["sealRequest"].clone();
    correction["correctsRecord"] = false.into();
    assert_eq!(code(&home.tools("no", &[("correct_record", correction)])[0]), "not_confirmed");
    let cancel = json!({ "requestId": "r1-cancel", "environment": "production", "number": first_number(),
                         "issueDate": issued["result"]["issueDate"] });
    assert_eq!(code(&home.tools("no", &[("cancel_invoice", cancel)])[0]), "not_confirmed");
    assert_eq!(records(&home), 1);
    // Nor do go-live and leave go on a flag.
    assert_eq!(code(&home.tools("no", &[("leave", json!({ "accept": true }))])[0]), "not_confirmed");
}

#[test]
fn a_doubtful_number_and_an_unanswered_notice_are_passed_on() {
    let home = live("notice");
    let mut order = order("n1", "production");
    order["number"] = "B20260017".into();
    let previewed = &home.tools("no", &[("preview_invoice", order.clone())])[0]["result"];
    let warnings = previewed["warnings"].to_string();
    assert!(warnings.contains("B2026"), "{previewed}");
    order["approved"] = previewed["approved"].clone();
    order["send"] = false.into();
    let issued = &home.tools("yes", &[("issue_invoice", order)])[0];
    assert_eq!(issued["ok"], true, "{issued}");

    let given = &home.tools("yes", &[("leave", json!({ "accept": true }))])[0]["result"]["leave"];
    assert_eq!(given["state"], "waiting", "{given}");
    let year: i64 = given["endDate"].as_str().unwrap().rsplit('-').next().unwrap().parse().unwrap();
    happened(&home, "production", &json!({ "type": "sending", "at": 2, "records": [0], "incident": false, "leaving": year }));
    let status = &home.tools("no", &[("status", json!({ "environment": "production" }))])[0]["result"]["leave"];
    assert_eq!((&status["state"], &status["sent"]), (&json!("unknown"), &Value::Null), "{status}");
}

/// A throwaway certificate, as `openssl` makes it. `legacy` is how the macOS Keychain and older systems write them.
fn certificate(home: &Home, legacy: bool) -> Vec<u8> {
    let run = |args: &[&str]| {
        assert!(Command::new("openssl").args(args).current_dir(&home.0).stderr(Stdio::null()).status().unwrap().success());
    };
    let subject = "/CN=PRUEBA/serialNumber=IDCES-89890001K";
    run(&["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "30", "-subj", subject, "-keyout", "k", "-out", "c"]);
    let pass = format!("pass:{PASSWORD}");
    let mut export = vec!["pkcs12", "-export", "-inkey", "k", "-in", "c", "-out", "me.p12", "-passout", &pass];
    if legacy {
        export.extend(["-certpbe", "PBE-SHA1-RC2-40", "-keypbe", "PBE-SHA1-3DES", "-macalg", "sha1"]);
        // OpenSSL 3 and later keep RC2 behind this; LibreSSL and OpenSSL 1 do not know the word.
        let out = Command::new("openssl").arg("version").output().unwrap().stdout;
        if out.starts_with(b"OpenSSL ") && !out.starts_with(b"OpenSSL 1") {
            export.push("-legacy");
        }
    }
    run(&export);
    fs::read(home.0.join("me.p12")).unwrap()
}

#[test]
fn the_certificate_is_chosen_in_the_window_and_no_secret_comes_out() {
    for (name, legacy) in [("certificate", false), ("legacy", true)] {
        let home = Home::new(name);
        certificate(&home, legacy);
        let answers = home.tools("no", &[("setup", issuer()), ("choose_certificate", json!({}))]);
        assert_eq!(answers[1]["result"]["ownCertificate"], true, "{}", answers[1]);
        assert_eq!(answers[1]["result"]["password"], "command");
        // It expires in 30 days, and the program says so.
        assert!(answers[1]["result"]["warnings"][0].as_str().unwrap().contains("caduca en"));
        let text = json!(answers).to_string();
        assert!(!text.contains(PASSWORD) && !text.contains("PRIVATE KEY"), "{text}");
        // Once moved, the next step is named.
        fs::remove_file(home.0.join("me.p12")).unwrap();
        let again = &home.tools("no", &[("rehearse", json!({}))])[0];
        assert_eq!(code(again), "not_found");
        assert!(again["error"]["message"].as_str().unwrap().contains("verifactu cert"));
    }
}

#[test]
fn a_certificate_from_the_environment_serves_tests_only_and_is_written_nowhere() {
    let home = Home::new("environment");
    let encoded = Base64::encode_string(&certificate(&home, false));
    fs::remove_file(home.0.join("me.p12")).unwrap();
    home.run(&["setup"], &issuer(), "no");
    // A proxy of this test that notes what it is asked for and hangs up: nothing goes further.
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = proxy.local_addr().unwrap().port();
    let (heard, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for connection in proxy.incoming() {
            let mut line = String::new();
            BufReader::new(connection.unwrap()).read_line(&mut line).unwrap();
            heard.send(line).unwrap();
        }
    });
    let command = || {
        let mut command = home.program(&["mcp"], "yes");
        // Every variable that could name a proxy names this one: a connection that skipped it would leave this computer.
        for name in ["ALL_PROXY", "all_proxy", "HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"] {
            command.env(name, format!("http://127.0.0.1:{port}"));
        }
        command
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .env("VERIFACTU_CERTIFICATE_FROM_ENV", "test")
            .env("VERIFACTU_CERTIFICATE_P12_BASE64", &encoded)
            .env("VERIFACTU_CERTIFICATE_PASSWORD", PASSWORD);
        command
    };
    let lines: Vec<String> = [("doctor", json!({})), ("rehearse", json!({})), ("preview_invoice", order("p", "production"))]
        .iter()
        .enumerate()
        .map(|(id, (name, arguments))| request(id, "tools/call", &json!({ "name": name, "arguments": arguments })))
        .collect();
    let answers: Vec<Value> = serve(command(), &lines).iter().map(told).collect();
    assert_eq!(answers[0]["result"]["certificate"]["taxIds"], json!(["89890001K"]));
    assert!(answers[0]["result"]["warnings"].as_array().unwrap().iter().any(|w| w.as_str().unwrap().contains("variable")));
    assert_eq!(answers[1]["result"]["record"]["status"], "unknown", "{}", answers[1]);
    assert_eq!(code(&answers[2]), "env_certificate");
    assert!(asked.try_iter().any(|line| line.starts_with("CONNECT prewww1.aeat.es:443")));
    let text = json!(answers).to_string();
    assert!(!text.contains(PASSWORD) && !text.contains(&encoded[..64]));
    let mut folders = vec![home.0.join("home")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let kept = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
                assert!(!kept.contains(PASSWORD) && !kept.contains(&encoded[..64]), "{}", path.display());
            }
        }
    }
}

#[test]
fn connect_changes_a_file_only_when_told_and_takes_it_back() {
    let home = Home::new("connect");
    let theirs = "# mine\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"y\"\n";
    let file = home.0.join("config.toml");
    fs::write(&file, theirs).unwrap();
    let file_name = file.to_str().unwrap();
    let dry = home.run(&["connect", "codex", "--file", file_name], &json!(null), "no");
    assert_eq!(dry["result"]["written"], false);
    assert!(dry["result"]["add"].as_str().unwrap().contains("[mcp_servers.verifactu]"));
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
    let done = home.run(&["connect", "codex", "--write", "--file", file_name], &json!(null), "no");
    assert_eq!(done["result"]["written"], true);
    assert!(fs::read_to_string(&file).unwrap().starts_with(theirs));
    assert_eq!(fs::read_to_string(done["result"]["backup"].as_str().unwrap()).unwrap(), theirs);
    let back = home.run(&["connect", "codex", "--remove", "--write", "--file", file_name], &json!(null), "no");
    assert_eq!(back["result"]["written"], true);
    assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
}

/// Somebody's own server of the same name, with what may be secrets in its arguments and variables.
const THEIRS_JSON: &str = "{\n \"mcpServers\": {\"verifactu\": {\"command\": \"/opt/tools/old-server\", \"args\": [\"--key\", \"sk-not-a-real-arg\"],\n   \"env\": {\"API_TOKEN\": \"sk-not-a-real-value\"}}},\n \"theme\":\"dark\"\n}\n";
const THEIRS_TOML: &str = "# mine\n[mcp_servers.verifactu] # keep\ncommand = '/opt/tools/old-server'\nargs = [\"--key\", \"sk-not-a-real-arg\"]\n\n[mcp_servers.verifactu.env]\nAPI_TOKEN = \"sk-not-a-real-value\"\n\n[profiles.a]\nz = 1\n";

#[test]
fn an_entry_that_is_not_ours_stays_unless_told_and_comes_back() {
    for (client, theirs) in
        [("claude-code", THEIRS_JSON), ("claude-desktop", THEIRS_JSON), ("codex", THEIRS_TOML), ("chatgpt", THEIRS_TOML)]
    {
        let home = Home::new(client);
        let file = home.0.join("settings");
        let read = || fs::read_to_string(&file).unwrap();
        let connect = |folder: &str, flags: &[&str]| {
            let args = [&["connect", client, "--file", file.to_str().unwrap()], flags].concat();
            let mut command = home.program(&args, "no");
            command.env("VERIFACTU_HOME", home.0.join(folder));
            let out = command.stdin(Stdio::null()).output().unwrap().stdout;
            let text = String::from_utf8(out).unwrap();
            assert!(!text.contains("sk-not-a-real"), "{client} {flags:?}: {text}");
            serde_json::from_str::<Value>(&text).unwrap()
        };
        fs::write(&file, theirs).unwrap();
        for flags in [&[][..], &["--write"], &["--remove"], &["--remove", "--write"], &["--remove", "--replace", "--write"]] {
            let refused = connect("home", flags);
            assert_eq!(code(&refused), "connect_taken", "{client} {flags:?}: {refused}");
            let message = refused["error"]["message"].as_str().unwrap();
            assert!(message.contains("old-server") && message.contains("API_TOKEN"), "{message}");
            assert_eq!(read(), theirs);
        }
        let shown = connect("home", &["--replace"]);
        assert_eq!(shown["result"]["replaces"], json!({ "command": "old-server", "variables": ["API_TOKEN"] }));
        assert_eq!(read(), theirs);
        // Replace, replace again with another folder, remove: the original, byte for byte.
        assert_eq!(connect("home", &["--replace", "--write"])["result"]["written"], true);
        assert_eq!(connect("home", &["--write"])["result"]["written"], false);
        assert_eq!(code(&connect("other", &["--write"])), "connect_taken");
        assert_eq!(connect("other", &["--replace", "--write"])["result"]["written"], true);
        assert_eq!(connect("home", &["--remove", "--write"])["result"]["written"], true);
        assert_eq!(read(), theirs, "{client}");
        // What others changed meanwhile stays, and the entry comes back as it was.
        connect("home", &["--replace", "--write"]);
        let added = if theirs.starts_with('{') {
            read().replacen('{', "{\n  \"added\": 1,", 1)
        } else {
            format!("{}\n[profiles.b]\ny = 2\n", read())
        };
        fs::write(&file, added).unwrap();
        assert_eq!(connect("home", &["--remove", "--write"])["result"]["written"], true);
        let after = read();
        assert!(after.contains("sk-not-a-real-value") && after.contains("old-server"), "{client}: {after}");
        assert!(after.contains("added") || after.contains("[profiles.b]"), "{after}");
        assert_eq!(code(&connect("home", &["--remove"])), "connect_taken");
    }
}

#[test]
fn connect_says_what_the_assistant_will_be_able_to_read() {
    let home = Home::new("access");
    let file = home.0.join("settings");
    for client in ["claude-code", "claude-desktop", "codex", "chatgpt"] {
        let answer = home.run(&["connect", client, "--file", file.to_str().unwrap()], &json!(null), "no");
        let access = answer["result"]["access"].as_str().unwrap_or_default();
        assert!(["producción", "NIF", "importes", "proveedor"].iter().all(|w| access.contains(w)), "{client}: {answer}");
    }
}

#[test]
fn an_assistant_dresses_the_invoice_or_draws_it_itself() {
    let home = Home::new("look");
    let mut own = order("b", "test");
    own["pdf"] = json!(false);
    let answers = home.tools(
        "no",
        &[
            ("setup", issuer()),
            ("set_style", json!({ "iban": "ES82 0000 0000 0000 0000 0000", "accent": "#1a237e" })),
            ("preview_invoice", order("a", "test")),
            ("issue_invoice", order("a", "test")),
            ("issue_invoice", own),
        ],
    );
    assert!(answers.iter().all(|a| a["ok"] == true), "{answers:?}");
    assert_eq!(answers[2]["result"]["payment"]["lines"][0], "IBAN  ES82 0000 0000 0000 0000 0000");
    let (ours, theirs) = (&answers[3]["result"], &answers[4]["result"]);
    assert_eq!(theirs["file"], Value::Null);
    assert_eq!(theirs["document"]["accent"], "#1a237e");
    // Our own PDF stands for one drawn elsewhere: it is right for its invoice and not for the other.
    let check = |number: &Value| ("check_pdf", json!({ "environment": "test", "number": number, "file": ours["file"] }));
    let checked = home.tools("no", &[check(&ours["number"]), check(&theirs["number"])]);
    assert_eq!(checked[0]["result"]["verdict"], "ok", "{}", checked[0]);
    assert_eq!(checked[1]["result"]["verdict"], "differs", "{}", checked[1]);
    let lines = [request(1, "resources/list", &json!({}))];
    let listed = serve(home.program(&["mcp"], "no"), &lines);
    assert_eq!(listed[0]["result"]["resources"].as_array().unwrap().len(), 1);
}
