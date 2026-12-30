//! `verifactu mcp`: the Model Context Protocol over standard input and output, one JSON-RPC message a line.
//!
//! Each tool is one command of this program, run as a process of its own, so what is allowed is what the command allows. The
//! one thing added: an assistant's «yes» in a chat cannot be checked, so before a real invoice, cancellation or correction the
//! program asks the person in its own window. What runs from here never asks in a terminal.
//!
//! It answers both kinds of client: those that open with `initialize` (protocol 2025-11-25 and earlier) and those that send
//! the protocol version with each request (2026-07-28).
use std::collections::HashSet;
use std::io::{BufRead as _, Read as _, Write as _};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use base64ct::{Base64, Encoding as _};
use serde_json::{Map, Value, json};
use verifactu_core::SeriesNumber;

use crate::consent;
use crate::window;

const STATELESS: &str = "2026-07-28";
const SESSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// The longest line that is read. An invoice of a hundred lines is far shorter.
const MAX_LINE: u64 = 1 << 20;
const URI: &str = "verifactu://invoice/";

const PARSE: i64 = -32700;
const REQUEST: i64 = -32600;
const METHOD: i64 = -32601;
const PARAMS: i64 = -32602;
const VERSION_UNKNOWN: i64 = -32022;

const INSTRUCTIONS: &str = "\
verifactu numbers Spanish invoices on this computer, records them in VERI*FACTU, writes the PDF with the QR code and sends the \
record to the AEAT with the user's certificate. Every tool answers {\"ok\":true,\"result\":…} or {\"ok\":false,\"error\":…}. \
Messages are in Spanish: explain them in the user's language. Amounts are integer cents; 2100 is 21 %.

Start with `doctor` and follow its `steps` (their commands are these tools: setup, choose_certificate, declare, \
go_live). After `setup` a test invoice already works, with no certificate: issue one with environment \"test\" and give the user \
the PDF at `file`. A test invoice made without a certificate, or with send=false, is never sent. None is ever given to a customer.

Rules. Never ask for the certificate's password or accept it in the chat: the program asks in its own window. Never invent a \
tax id, address, amount, rate or tax treatment: ask. A real invoice: preview_invoice, show the user number, date, customer \
with tax id, lines and total, wait for their yes, then issue_invoice with the same arguments plus `approved`. The program then asks them \
once more in a window. Use declare with accept=true and go_live only after you have explained them and the user has clearly \
said yes. The user's logo, colour, IBAN and contacts go on the PDF with set_style, or `print` on one invoice: never invent an \
IBAN. To draw the invoice yourself, pass pdf=false, take everything from `document` and compare your file with check_pdf. A \
call that opens a window waits for the person: tell them to look at it. ChatGPT or Claude in a browser cannot run \
this program on the user's computer.";

struct Tool {
    name: &'static str,
    description: &'static str,
    /// The properties of its arguments and those that must be there.
    input: (Value, &'static [&'static str]),
    reads_only: bool,
    destructive: bool,
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn integer(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

fn flag(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn environment() -> Value {
    json!({ "type": "string", "enum": ["test", "production"], "description": "«production» is real; «test» is not" })
}

fn customer() -> Value {
    json!({
        "type": "object", "description": "Left out on a simplified invoice",
        "properties": {
            "name": text("Name or company name"), "address": text("Postal address; required on a complete invoice"),
            "nif": text("Spanish tax id; or give «foreign»"),
            "foreign": { "type": "object", "properties": {
                "country": text("ISO 3166 code, «FR»"),
                "kind": { "type": "string", "enum": ["vat", "passport", "national", "residence", "other", "unregistered"] },
                "id": text("The identification") } },
        },
    })
}

/// What a person may add to the paper.
fn look() -> Value {
    json!({
        "logo": text("Path of a PNG, or of an SVG of filled paths; empty takes it away"),
        "accent": text("«#rrggbb» for the headings and the total"),
        "iban": text("Where the customer is to pay; only as the user gives it"),
        "email": text("Printed under the seller"), "phone": text("Printed under the seller"),
        "fonts": { "type": "array", "items": { "type": "string" }, "description": "Up to 3 font files for Chinese, Japanese, Korean and other scripts that the built-in font lacks" },
    })
}

/// The arguments of `issue` (see `contracts/issue*.example.json`). The command checks them and refuses what it does not know.
fn invoice_request() -> Value {
    json!({
        "requestId": text("Yours, one per invoice; repeating the same request finishes the same invoice, never a second one"),
        "environment": environment(),
        "customer": customer(),
        "lines": { "type": "array", "description": "Prices without VAT", "items": { "type": "object", "properties": {
            "description": text("What was sold"),
            "quantity": { "type": ["integer", "string"], "description": "1 when left out; «2.5» as a string" },
            "unitPriceCents": integer("Without VAT, in cents; negative on a discount or credit note. Required, except with unpaidBaseCents"),
            "unpaidBaseCents": integer("Only for reason R2 or R3, in place of unitPriceCents: the unpaid base without VAT, positive. The invoice lowers the VAT alone"),
            "discountCents": integer("In cents"),
            "rateBps": integer("VAT rate, 2100 is 21 %; only for S1"),
            "treatment": { "type": "string", "description": "S1 taxed (default); S2 reverse charge; N1, N2 not subject; E1-E6 exempt",
                           "enum": ["S1", "S2", "N1", "N2", "E1", "E2", "E3", "E4", "E5", "E6"] },
        }, "required": ["description"] } },
        "simplified": flag("A factura simplificada: no customer"),
        "simplifiedActivity": text("Letter a-n of art. 4.2 RD 1619/2012, for more than 400 euros"),
        "irpfRateBps": integer("IRPF withheld, only if the user applies it: 1500 is 15 %"),
        "corrects": { "type": "object", "description": "For a credit note: the lines carry the differences", "properties": {
            "number": text("Invoice corrected"), "issueDate": text("Only if this program did not issue it"),
            "reason": { "type": "string", "enum": ["R1", "R2", "R3", "R4", "R5"],
                        "description": "R1 discount, return, price, void, error of law; R2 the customer is in insolvency; R3 unpaid debt that meets art. 80.Cuatro LIVA (ask); R4 other; R5 any correction of a simplified one" },
            "explanation": text("What changes and why") } },
        "series": text("What goes before the running number; by default F, S or R and the year. If the user has a series of their own, give it every time"),
        "number": text("Whole series and number, only if the user keeps their own count; the running number goes last, «2026/15»"),
        "issueDate": text("AAAA-MM-DD; today when left out"),
        "operationDate": text("AAAA-MM-DD, if the supply was on another day. On a credit note leave it out: it is that of the invoice corrected"),
        "description": text("What the record says the invoice is for"),
        "notes": { "type": "array", "items": { "type": "string" }, "description": "Printed at the foot: payment, due date" },
        "approved": text("From preview_invoice, only after the user's yes to exactly what it showed; required in production"),
        "pdf": flag("false: no PDF is written; draw the invoice from `document`, then check_pdf it"),
        "print": { "type": "object", "description": "The look of this invoice, over set_style",
                   "properties": with(look(), json!({ "dueDate": text("AAAA-MM-DD"), "reference": text("What the payer is to quote") })) },
    })
}

fn with(mut properties: Value, extra: Value) -> Value {
    if let (Some(properties), Value::Object(extra)) = (properties.as_object_mut(), extra) {
        properties.extend(extra);
    }
    properties
}

const REQUEST_NEEDS: &[&str] = &["requestId", "environment", "lines"];

fn tool(
    name: &'static str,
    description: &'static str,
    input: Value,
    required: &'static [&'static str],
    reads_only: bool,
    destructive: bool,
) -> Tool {
    Tool { name, description, input: (input, required), reads_only, destructive }
}

/// Setting up, once or rarely.
fn onboarding() -> Vec<Tool> {
    vec![
        tool(
            "doctor",
            "What is missing before test and real invoices, who has to do it, and the certificate's expiry. Start here.",
            json!({}),
            &[],
            true,
            false,
        ),
        tool(
            "setup",
            "Set who issues, once per installation (repeating with the same nif changes the name or the address of the invoices from then on). Ask the user; never guess. Ask first whether they keep their VAT books through the SII or are taxed by the Basque Country or Navarre, the Canary Islands, Ceuta or Melilla: this program is not for them.",
            json!({ "nif": text("Tax id"), "name": text("Exactly as the AEAT has it"), "address": text("Postal address") }),
            &["nif", "name"],
            false,
            false,
        ),
        tool(
            "choose_certificate",
            "Opens the program's own windows: the user picks their .p12/.pfx file and types its password. Use again to change the certificate.",
            json!({}),
            &[],
            false,
            false,
        ),
        tool(
            "declare",
            "The producer's declaración responsable. With signer data and no accept: shows the text and warnings, stores nothing; show them to the user in full. With accept=true, only after their yes: they confirm in the program's window. With no arguments: the declaration in force.",
            json!({
                "name": text("Who signs"), "nif": text("Their tax id"), "address": text("Their postal address"),
                "place": text("Town and country, «Barcelona, España»"),
                "role": { "type": "string", "enum": ["author", "integrator", "installer"], "description": "The user says which is true; do not choose it" },
                "contact": text("Optional"), "accept": flag("Ask the user in a window to sign"),
            }),
            &[],
            false,
            true,
        ),
        tool(
            "set_style",
            "Logo, colour, IBAN and contacts for the invoices issued from now on. What you leave out stays as it is, an empty text (or list of fonts) takes it away, and no arguments shows what is set.",
            look(),
            &[],
            false,
            false,
        ),
        tool(
            "rehearse",
            "Sends a made-up invoice of 1.21 euros to the AEAT's test service with the certificate. No legal effect. go_live does it by itself.",
            json!({}),
            &[],
            false,
            false,
        ),
        tool(
            "go_live",
            "Opens the real service. Without accept: says what it commits to (nothing until 6 October 2028, a trial period; from then on, until 31 December of each year of use); tell the user. With accept=true, only after their yes: it tries this version on the AEAT's test service and they confirm in the program's window. After an update (step `update` of doctor) call it with accept=true at once, telling them that a window will open: one question signs the new version's declaration and keeps the real service open.",
            json!({ "accept": flag("Ask the user in a window") }),
            &[],
            false,
            true,
        ),
        tool(
            "leave",
            "Only when the user asks to notify the AEAT that they stop using VERI*FACTU: 31 December becomes the last day. Until 6 October 2028 they can simply stop, with no notice. With accept=true they confirm in a window. The answer's `state`: waiting (goes with the next record sent), sent, unknown (it left, but no record of its message was accepted: say exactly that, neither sent nor failed), effective.",
            json!({ "accept": flag("Ask the user in a window") }),
            &[],
            false,
            true,
        ),
    ]
}

/// Every day.
fn invoicing() -> Vec<Tool> {
    vec![
        tool(
            "preview_invoice",
            "Computes number, taxes and total, asks the AEAT whether a real number is already used (`used_at_aeat`), and records nothing. Show the user number, date, customer with `customerDetails`, lines, `summary`, total and warnings. Returns «approved», to pass to issue_invoice after their yes.",
            invoice_request(),
            REQUEST_NEEDS,
            true,
            false,
        ),
        tool(
            "issue_invoice",
            "Issues an invoice or a credit note: numbers it, records it, writes the PDF (`file`) and sends it. If the AEAT asks for a pause, it answers at once and goes on sending by itself (`sending.continues`): look at `status` a minute later. In production the user also confirms in the program's window. The invoice exists even if sending failed: never issue it again under another requestId.",
            with(
                invoice_request(),
                json!({
                    "send": flag("false: a real invoice is recorded and waits for `send`; a test invoice stays on this computer and is never sent"),
                    "wait": flag("Wait out the AEAT's pause before answering"),
                }),
            ),
            REQUEST_NEEDS,
            false,
            true,
        ),
        tool(
            "invoices",
            "The issued invoices; with number, one of them with its records, data, PDF path (`file`) and the request to correct its record.",
            json!({ "environment": environment(), "number": text("One invoice") }),
            &["environment"],
            true,
            false,
        ),
        tool(
            "check_pdf",
            "Compares a PDF that you or another program drew with the record: «ok», «differs» (read `differences`) or «unreadable». Never hand out one that is not «ok».",
            json!({ "environment": environment(), "number": text("The invoice"), "file": text("Path of the PDF on this computer") }),
            &["environment", "number", "file"],
            true,
            false,
        ),
        tool(
            "cancel_invoice",
            "Cancels an invoice that should never have existed (made by mistake, not delivered); a wrong or refunded one takes a credit note with issue_invoice. In production the user confirms in a window. Then call send.",
            json!({ "requestId": text("Yours, new for this cancellation"), "environment": environment(), "number": text("Invoice"), "issueDate": text("Its date, AAAA-MM-DD, as `invoices` shows it") }),
            &["requestId", "environment", "number", "issueDate"],
            false,
            true,
        ),
        tool(
            "correct_record",
            "Only for a record that the AEAT refused or took with errors while the printed invoice is right: pass `sealRequest` from `invoices`, changing only what the error names. In production the user confirms in a window. Then call send.",
            json!({ "requestId": text("From sealRequest"), "environment": environment(), "correctsRecord": flag("true"), "invoice": { "type": "object", "description": "From sealRequest" } }),
            &["requestId", "environment", "invoice"],
            false,
            true,
        ),
        tool(
            "status",
            "Every record and how far it got: pending, problems; in production also the notice to leave (`leave.state`).",
            json!({ "environment": environment() }),
            &["environment"],
            true,
            false,
        ),
        tool(
            "send",
            "Sends what is pending to the AEAT. Answers ok also when the AEAT was not reached: read pending, problems and error. With `continues` it goes on by itself after the AEAT's pause. While anything is pending, repeat at least every hour.",
            json!({ "environment": environment(), "wait": flag("Wait out the AEAT's pause") }),
            &["environment"],
            false,
            false,
        ),
    ]
}

fn tool_list() -> Value {
    let list = onboarding().into_iter().chain(invoicing()).map(|t| {
        let (properties, required) = t.input;
        json!({
            "name": t.name, "description": t.description,
            "inputSchema": { "type": "object", "properties": properties, "required": required },
            "annotations": { "readOnlyHint": t.reads_only, "destructiveHint": t.destructive, "openWorldHint": true },
        })
    });
    json!({ "tools": list.collect::<Vec<_>>() })
}

/// Runs one command of this program and reads its one JSON answer.
fn command(args: &[&str], input: Option<&Value>) -> Value {
    let run = || -> std::io::Result<Vec<u8>> {
        let mut child = Command::new(std::env::current_exe()?)
            .args(args)
            .env(window::WINDOWS_ONLY, "1")
            .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin.write_all(input.to_string().as_bytes())?;
        }
        Ok(child.wait_with_output()?.stdout)
    };
    let answer = run().ok().and_then(|out| serde_json::from_slice(&out).ok());
    answer.unwrap_or_else(|| refusal("store", "no_answer", "el programa no ha respondido; repita la misma petición"))
}

/// Whether this answer says that the AEAT, or another sender, only asks to wait.
fn on_hold(sending: &Value) -> bool {
    sending.get("retryAfterSeconds").is_some_and(Value::is_i64) || sending.get("alreadySending") == Some(&Value::Bool(true))
}

/// The AEAT asks for a pause between messages, of a minute as a rule: too long for a client that waits for its answer. So the
/// answer goes out now, and a process of its own sends the rest. `path` is where the answer tells of the sending.
fn go_on(environment: &str, path: &str, mut answer: Value) -> Value {
    let Some(sending) = answer.pointer_mut(path).filter(|sending| on_hold(sending)) else { return answer };
    let started = std::env::current_exe().and_then(|program| {
        let quiet = [Stdio::null(), Stdio::null(), Stdio::null()];
        let [stdin, stdout, stderr] = quiet;
        let mut command = Command::new(program);
        command.args(["flush", environment, "--wait"]).env(window::WINDOWS_ONLY, "1");
        command.stdin(stdin).stdout(stdout).stderr(stderr).spawn()
    });
    if let (Ok(mut child), Some(sending)) = (started, sending.as_object_mut()) {
        sending.insert("continues".to_owned(), Value::Bool(true));
        // Somebody has to take its end in; the server does not wait for it.
        std::thread::spawn(move || child.wait().map(drop).unwrap_or_default());
    }
    answer
}

fn refusal(class: &str, code: &str, message: &str) -> Value {
    json!({ "contract": 1, "ok": false, "error": { "class": class, "code": code, "message": message } })
}

fn ok(answer: &Value) -> bool {
    answer.get("ok") == Some(&Value::Bool(true))
}

fn field<'a>(value: &'a Value, path: &str) -> &'a str {
    value.pointer(path).and_then(Value::as_str).unwrap_or_default()
}

fn euros(value: &Value, path: &str) -> String {
    let Some(cents) = value.pointer(path).and_then(Value::as_i64) else { return "?".to_owned() };
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{},{:02} €", cents / 100, cents % 100)
}

/// Whether the journal already holds a record of this request: repeating it records nothing, so nothing is asked.
fn recorded(list: &Value, path: &str, request: &str, operation: Option<&str>) -> bool {
    let entries = list.pointer(path).and_then(Value::as_array);
    !request.is_empty()
        && entries.is_some_and(|entries| {
            entries.iter().any(|e| {
                field(e, "/requestId") == request && operation.is_none_or(|operation| field(e, "/operation") == operation)
            })
        })
}

/// The person's yes in the program's own window.
fn asked(question: &str, yes: &str) -> Result<(), Value> {
    consent::person(question, yes).map_err(|e| json!({ "contract": 1, "ok": false, "error": e }))
}

fn real(arguments: &Value) -> bool {
    field(arguments, "/environment") == "production"
}

/// Lines of the invoice that the window has room for.
const MOST_LINES: usize = 8;

/// Notes and the like that the window has room for.
const MOST_WORDS: usize = 5;

/// The beginning of a long text.
fn short(text: &str, most: usize) -> String {
    let cut: String = text.chars().take(most).collect();
    if cut.len() == text.len() { cut } else { format!("{cut}…") }
}

/// What the person reads before a real invoice: what `issue --check` computed, its warnings included.
fn to_issue(check: &Value, arguments: &Value, send: bool) -> String {
    let customer = check.pointer("/result/customer").and_then(Value::as_str).unwrap_or("sin cliente (simplificada)");
    let list = |path: &str| check.pointer(path).and_then(Value::as_array).cloned().unwrap_or_default();
    // The identification alone: the address is in the preview.
    let id = field(check, "/result/customerDetails/0");
    let customer = if id.is_empty() { customer.to_owned() } else { format!("{customer}, {id}") };
    let operated = field(check, "/result/operationDate");
    let operated = if operated.is_empty() { String::new() } else { format!("\nFecha de la operación: {operated}") };
    let lines = list("/result/lines");
    let mut shown: Vec<String> = lines
        .iter()
        .take(MOST_LINES)
        .map(|line| {
            let (quantity, amount) = (field(line, "/quantity"), field(line, "/amount/text"));
            format!("· {quantity} × {}: {amount}", short(field(line, "/description"), 60))
        })
        .collect();
    let more = lines.len().saturating_sub(MOST_LINES);
    shown.extend((more > 0).then(|| format!("· y {more} más")));
    let sums = list("/result/summary");
    let sums = sums.iter().filter(|sum| field(sum, "/label") != "Total factura");
    let sums: Vec<String> = sums.map(|sum| format!("{}: {}", field(sum, "/label"), field(sum, "/text"))).collect();
    let (shown, sums) = (shown.join("\n"), sums.join("\n"));
    let corrects = arguments.pointer("/corrects/number").and_then(Value::as_str);
    let corrects = corrects.map(|n| format!("\nRectifica: {n}")).unwrap_or_default();
    // The person's own words on the paper: why it corrects, and the notes.
    let paragraphs = list("/result/paragraphs");
    let explained = paragraphs.iter().filter(|p| field(p, "/kind") == "explanation").map(|p| field(p, "/text").to_owned());
    let notes = list("/result/notes").into_iter().filter_map(|note| note.as_str().map(|note| format!("Nota: {note}")));
    let said: Vec<String> = explained.chain(notes).collect();
    let more = said.len().saturating_sub(MOST_WORDS);
    let mut words: String = said.iter().take(MOST_WORDS).flat_map(|said| ["\n".to_owned(), short(said, 160)]).collect();
    words.extend((more > 0).then(|| format!("\nY {more} notas más")));
    let pay = check.pointer("/result/payment/lines").and_then(Value::as_array).into_iter().flatten();
    let pay: String = pay.filter_map(Value::as_str).flat_map(|line| ["\n", line]).collect();
    let mut question = format!(
        "Expedir una factura REAL\n\nNúmero: {}\nFecha: {}{operated}\nCliente: {customer}{corrects}\n\n{shown}\n\n{sums}\nTotal: {}\nA \
         pagar: {}{pay}{words}\n\nQueda registrada en VERI*FACTU{}.",
        field(check, "/result/number"),
        field(check, "/result/issueDate"),
        euros(check, "/result/totals/totalCents"),
        euros(check, "/result/totals/payableCents"),
        if send { " y se envía a la AEAT" } else { ", pendiente de envío" },
    );
    let warnings = check.pointer("/result/warnings").and_then(Value::as_array).into_iter().flatten();
    for warning in warnings.filter_map(Value::as_str) {
        question.push_str("\n\nAtención: ");
        question.push_str(warning);
    }
    question
}

/// `issue`, and before a real invoice the question with what `issue --check` computes now.
fn issue(mut arguments: Map<String, Value>) -> Value {
    // «"false"» is not false: an invoice that was to wait would leave.
    let flag = |said: Option<Value>, default: bool| match said {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(said)) => Ok(said),
        Some(_) => Err(refusal("invalid_input", "json", "«send» y «wait» son true o false, sin comillas")),
    };
    let (send, wait) = (flag(arguments.remove("send"), true), flag(arguments.remove("wait"), false));
    let (send, wait) = match (send, wait) {
        (Ok(send), Ok(wait)) => (send, wait),
        (Err(no), _) | (_, Err(no)) => return no,
    };
    let mut args = vec!["issue"];
    args.extend((!send).then_some("--no-send"));
    args.push(if wait { "--wait" } else { "--no-wait" });
    let mut arguments = Value::Object(arguments);
    let listed = || command(&["invoices", "production"], None);
    if real(&arguments) && !recorded(&listed(), "/result/invoices", field(&arguments, "/requestId"), None) {
        let check = command(&["issue", "--check"], Some(&arguments));
        if !ok(&check) {
            return check;
        }
        if field(&arguments, "/approved").is_empty() || field(&arguments, "/approved") != field(&check, "/result/approved") {
            // Without «approved» the command refuses a real invoice, and says why.
            if let Some(arguments) = arguments.as_object_mut() {
                arguments.remove("approved");
            }
            return command(&args, Some(&arguments));
        }
        let question = to_issue(&check, &arguments, send);
        if let Err(no) = asked(&question, "Expedir") {
            return no;
        }
    }
    let answer = command(&args, Some(&arguments));
    go_on(field(&arguments, "/environment"), "/result/sending", answer)
}

fn cancel(arguments: &Value) -> Value {
    let records = || command(&["status", "production"], None);
    let request = field(arguments, "/requestId");
    if real(arguments) && !recorded(&records(), "/result/records", request, Some("cancel")) {
        let number = field(arguments, "/number");
        let shown = command(&["show", "production", number], None);
        let of = if ok(&shown) {
            let customer = shown.pointer("/result/customer").and_then(Value::as_str).unwrap_or("sin cliente (simplificada)");
            let id = field(&shown, "/result/document/customer/lines/0");
            let id = if id.is_empty() { String::new() } else { format!(", {id}") };
            format!("Cliente: {customer}{id}\nTotal: {}", euros(&shown, "/result/totals/totalCents"))
        } else {
            "Esta factura no la ha impreso este programa: no tiene aquí su cliente ni su total.".to_owned()
        };
        let question = format!(
            "Anular una factura REAL\n\nNúmero: {number}\nFecha: {}\n{of}\n\nLa anulación se registra en VERI*FACTU y el número \
             no se vuelve a usar.",
            field(arguments, "/issueDate"),
        );
        if let Err(no) = asked(&question, "Anular") {
            return no;
        }
    }
    command(&["cancel"], Some(arguments))
}

fn correct(mut arguments: Map<String, Value>) -> Value {
    arguments.insert("correctsRecord".to_owned(), Value::Bool(true));
    let arguments = Value::Object(arguments);
    let records = || command(&["status", "production"], None);
    if real(&arguments) && !recorded(&records(), "/result/records", field(&arguments, "/requestId"), Some("alta")) {
        let customer = arguments.pointer("/invoice/recipient/name").and_then(Value::as_str);
        let question = format!(
            "Corregir el registro de una factura REAL\n\nNúmero: {}\nFecha: {}\nCliente: {}\nTotal: {}\n\nLa factura impresa no \
             cambia; se registra la corrección en VERI*FACTU.",
            field(&arguments, "/invoice/number"),
            field(&arguments, "/invoice/issueDate"),
            customer.unwrap_or("sin cliente (simplificada)"),
            euros(&arguments, "/invoice/totalCents"),
        );
        if let Err(no) = asked(&question, "Corregir") {
            return no;
        }
    }
    command(&["seal"], Some(&arguments))
}

/// What a tool answers, or `None` when there is no tool of that name.
fn call(name: &str, mut arguments: Map<String, Value>) -> Option<Value> {
    let accept = |arguments: &mut Map<String, Value>| arguments.remove("accept") == Some(Value::Bool(true));
    let environment =
        |arguments: &Map<String, Value>| arguments.get("environment").and_then(Value::as_str).unwrap_or_default().to_owned();
    Some(match name {
        "doctor" => command(&["doctor"], None),
        "setup" => command(&["setup"], Some(&Value::Object(arguments))),
        "choose_certificate" => command(&["cert"], None),
        "rehearse" => command(&["rehearse"], None),
        "set_style" => command(&["style"], Some(&Value::Object(arguments))),
        "check_pdf" => {
            let said = |name: &str| arguments.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
            command(&["check-pdf", &said("number"), &said("file"), &said("environment")], None)
        }
        "declare" => {
            let accepted = accept(&mut arguments);
            if arguments.is_empty() && !accepted {
                command(&["declaration"], None)
            } else {
                let args: &[&str] = if accepted { &["declare", "--accept"] } else { &["declare"] };
                command(args, Some(&Value::Object(arguments)))
            }
        }
        "go_live" | "leave" => {
            let program = if name == "leave" { "leave" } else { "go-live" };
            let args = if accept(&mut arguments) { vec![program, "--accept"] } else { vec![program] };
            command(&args, None)
        }
        "preview_invoice" => command(&["issue", "--check"], Some(&Value::Object(arguments))),
        "issue_invoice" => issue(arguments),
        "invoices" => match arguments.get("number").and_then(Value::as_str) {
            Some(number) => command(&["show", &environment(&arguments), number], None),
            None => command(&["invoices", &environment(&arguments)], None),
        },
        "cancel_invoice" => cancel(&Value::Object(arguments)),
        "correct_record" => correct(arguments),
        "status" => command(&["status", &environment(&arguments)], None),
        "send" => {
            let environment = environment(&arguments);
            let wait = (arguments.get("wait") == Some(&Value::Bool(true))).then_some("--wait");
            let args: Vec<&str> = ["flush", &environment].into_iter().chain(wait).collect();
            go_on(&environment, "/result", command(&args, None))
        }
        _ => return None,
    })
}

/// The PDFs of the issued invoices.
fn resources() -> Value {
    let mut list = Vec::new();
    for environment in ["production", "test"] {
        let told = command(&["invoices", environment], None);
        for invoice in told.pointer("/result/invoices").and_then(Value::as_array).into_iter().flatten() {
            // An invoice that another program draws has none here.
            if field(invoice, "/file").is_empty() {
                continue;
            }
            let number = field(invoice, "/number");
            list.push(json!({
                "uri": format!("{URI}{environment}/{number}"), "name": format!("{number}.pdf"), "mimeType": "application/pdf",
                "description": format!("{environment}: {}, {}", field(invoice, "/customer"), euros(invoice, "/totals/totalCents")),
            }));
        }
    }
    json!({ "resources": list })
}

fn resource(uri: &str) -> Option<Value> {
    let (environment, number) = uri.strip_prefix(URI)?.split_once('/')?;
    if !["test", "production"].contains(&environment) || SeriesNumber::new(number).is_err() {
        return None;
    }
    let shown = command(&["show", environment, number], None);
    let file = shown.pointer("/result/file").and_then(Value::as_str)?;
    let blob = Base64::encode_string(&std::fs::read(file).ok()?);
    Some(json!({ "contents": [{ "uri": uri, "mimeType": "application/pdf", "blob": blob }] }))
}

fn result(id: &Value, mut result: Value) -> Value {
    if let Some(result) = result.as_object_mut() {
        result.insert("resultType".to_owned(), json!("complete"));
    }
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// A list that a client of 2026-07-28 may keep for this long.
fn cacheable(mut list: Value, milliseconds: u32) -> Value {
    if let Some(list) = list.as_object_mut() {
        list.insert("ttlMs".to_owned(), json!(milliseconds));
        list.insert("cacheScope".to_owned(), json!("private"));
    }
    list
}

fn server() -> Value {
    json!({ "name": "verifactu", "title": "VERI*FACTU", "version": env!("CARGO_PKG_VERSION") })
}

fn capabilities() -> Value {
    json!({ "tools": {}, "resources": {} })
}

/// A request that takes the commands, answered in its turn.
struct Job {
    id: Value,
    method: String,
    params: Value,
}

impl Job {
    fn answer(self) -> Value {
        match self.method.as_str() {
            "tools/call" => {
                let name = field(&self.params, "/name").to_owned();
                let arguments = match self.params.get("arguments") {
                    None | Some(Value::Null) => Map::new(),
                    Some(Value::Object(arguments)) => arguments.clone(),
                    Some(_) => return error(&self.id, PARAMS, "«arguments» must be an object"),
                };
                match call(&name, arguments) {
                    Some(answer) => {
                        let text = answer.to_string();
                        result(&self.id, json!({ "content": [{ "type": "text", "text": text }], "isError": !ok(&answer) }))
                    }
                    None => error(&self.id, PARAMS, "unknown tool"),
                }
            }
            "resources/list" => result(&self.id, cacheable(resources(), 0)),
            _ => match resource(field(&self.params, "/uri")) {
                Some(contents) => result(&self.id, cacheable(contents, 0)),
                None => error(&self.id, PARAMS, "resource not found"),
            },
        }
    }
}

enum Message {
    Answer(Value),
    Job(Job),
    /// The id of a request that the client no longer wants.
    Cancel(String),
    Nothing,
}

fn read(line: &[u8]) -> Message {
    if line.iter().all(u8::is_ascii_whitespace) {
        return Message::Nothing;
    }
    let Ok(message) = serde_json::from_slice::<Value>(line) else {
        return Message::Answer(error(&Value::Null, PARSE, "not JSON"));
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // A response to a request of ours: there are none.
        if message.get("result").is_some() || message.get("error").is_some() {
            return Message::Nothing;
        }
        return Message::Answer(error(&Value::Null, REQUEST, "not a JSON-RPC 2.0 request"));
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let Some(id) = message.get("id") else {
        return match params.get("requestId") {
            Some(id) if method == "notifications/cancelled" => Message::Cancel(id.to_string()),
            _ => Message::Nothing,
        };
    };
    if !(id.is_string() || id.is_number()) || message.get("jsonrpc") != Some(&json!("2.0")) {
        return Message::Answer(error(&Value::Null, REQUEST, "not a JSON-RPC 2.0 request"));
    }
    let stated = params.get("_meta").and_then(|m| m.get("io.modelcontextprotocol/protocolVersion"));
    if let Some(version) = stated.filter(|v| v.as_str() != Some(STATELESS)) {
        let mut refused = error(id, VERSION_UNKNOWN, "unsupported protocol version");
        if let Some(refused) = refused.get_mut("error").and_then(Value::as_object_mut) {
            refused.insert("data".to_owned(), json!({ "supported": [STATELESS], "requested": version }));
        }
        return Message::Answer(refused);
    }
    Message::Answer(match method {
        "initialize" => {
            let asked = field(&params, "/protocolVersion");
            let version = SESSIONS.into_iter().find(|v| *v == asked).unwrap_or(SESSIONS[0]);
            result(
                id,
                json!({ "protocolVersion": version, "capabilities": capabilities(), "serverInfo": server(),
                        "instructions": INSTRUCTIONS }),
            )
        }
        "server/discover" => result(
            id,
            cacheable(
                json!({ "supportedVersions": [STATELESS], "capabilities": capabilities(), "instructions": INSTRUCTIONS,
                        "_meta": { "io.modelcontextprotocol/serverInfo": server() } }),
                0,
            ),
        ),
        "ping" => result(id, json!({})),
        "tools/list" => result(id, cacheable(tool_list(), 0)),
        "resources/templates/list" => result(
            id,
            cacheable(
                json!({ "resourceTemplates": [{ "uriTemplate": format!("{URI}{{environment}}/{{number}}"),
                        "name": "PDF de una factura", "mimeType": "application/pdf" }] }),
                0,
            ),
        ),
        "tools/call" | "resources/list" | "resources/read" => {
            return Message::Job(Job { id: id.clone(), method: method.to_owned(), params });
        }
        _ => error(id, METHOD, "method not found"),
    })
}

fn send(message: &Value) {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{message}").and_then(|()| out.flush()).unwrap_or_default();
}

/// Serves until standard input closes. Calls run one at a time, in order, beside the reading, so that a ping or a
/// cancellation is heard while a window waits for the person.
pub(crate) fn serve() -> ExitCode {
    window::only_windows();
    let cancelled = Arc::new(Mutex::new(HashSet::<String>::new()));
    let (jobs, queue) = mpsc::channel::<Job>();
    let unwanted = Arc::clone(&cancelled);
    let worker = std::thread::spawn(move || {
        for job in queue {
            if !unwanted.lock().unwrap_or_else(PoisonError::into_inner).remove(&job.id.to_string()) {
                send(&job.answer());
            }
        }
    });
    let mut input = std::io::stdin().lock();
    loop {
        let mut line = Vec::new();
        match (&mut input).take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(length) => {
                if u64::try_from(length).is_ok_and(|l| l == MAX_LINE) && !line.ends_with(b"\n") {
                    if input.skip_until(b'\n').is_err() {
                        break;
                    }
                    send(&error(&Value::Null, REQUEST, "message too long"));
                    continue;
                }
            }
        }
        match read(&line) {
            Message::Answer(answer) => send(&answer),
            Message::Job(job) => {
                if jobs.send(job).is_err() {
                    break;
                }
            }
            Message::Cancel(id) => {
                cancelled.lock().unwrap_or_else(PoisonError::into_inner).insert(id);
            }
            Message::Nothing => {}
        }
    }
    drop(jobs);
    if worker.join().is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_shows_the_warnings_of_the_check() {
        let check = json!({ "result": { "number": "B20260017", "issueDate": "2026-12-29", "warnings": ["se lee de dos maneras"],
                                        "totals": { "totalCents": 12100, "payableCents": 12100 },
                                        "customer": "CLIENTE", "customerDetails": ["NIF 89890002E", "Calle Inventada 2"],
                                        "operationDate": "2026-12-01",
                                        "lines": [{ "description": "Consultoría", "quantity": "2,5", "amount": { "text": "100,00 €" } }],
                                        "summary": [{ "label": "IVA 21 %", "text": "21,00 €" }],
                                        "paragraphs": [{ "kind": "cause", "text": "por diferencias" },
                                                       { "kind": "explanation", "text": "Descuento acordado" }],
                                        "notes": ["Pago en 30 días"],
                                        "payment": { "lines": ["IBAN  ES82 0000 0000 0000 0000 0000"] } } });
        let question = to_issue(&check, &json!({}), true);
        for said in
            ["B20260017", "CLIENTE, NIF 89890002E", "operación: 2026-12-01", "· 2,5 × Consultoría: 100,00 €", "IVA 21 %: 21"]
        {
            assert!(question.contains(said), "{said} in {question}");
        }
        assert!(to_issue(&json!({}), &json!({}), true).contains("sin cliente"));
        assert!(question.ends_with("Atención: se lee de dos maneras"), "{question}");
        assert!(question.contains("\nIBAN  ES82 0000"), "{question}");
        assert!(question.contains("\nDescuento acordado\nNota: Pago en 30 días\n"), "{question}");
        assert!(!question.contains("por diferencias"), "{question}");
    }

    #[test]
    fn a_flag_that_is_not_one_is_refused() {
        for (name, value) in [("send", json!("false")), ("wait", json!(1))] {
            let answer = issue(Map::from_iter([(name.to_owned(), value)]));
            assert_eq!(answer.pointer("/error/class"), Some(&json!("invalid_input")), "{answer}");
        }
    }

    #[test]
    fn only_a_pause_is_waited_out_after_the_answer() {
        for (sending, hold) in [
            (json!({ "retryAfterSeconds": 40, "pending": 1 }), true),
            (json!({ "alreadySending": true, "pending": 1 }), true),
            (json!({ "retryAfterSeconds": null, "pending": 0 }), false),
            (json!({ "error": { "class": "network" }, "pending": 1 }), false),
            (json!({ "skipped": true }), false),
        ] {
            assert_eq!(on_hold(&sending), hold, "{sending}");
        }
    }
}
