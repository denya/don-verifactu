//! `verifactu`: chains VERI\*FACTU records on the taxpayer's own computer and sends them to the AEAT with their certificate.
//!
//! Each command reads at most one JSON object from standard input and writes one to standard output.
mod answer;
mod cert;
mod check;
mod config;
mod connect;
mod consent;
mod content;
mod declaration;
mod fail;
mod files;
mod fonts;
mod input;
mod issue;
mod journal;
mod keystore;
mod leave;
mod logo;
mod mcp;
mod paper;
mod pdf;
mod seal;
mod send;
mod series;
mod style;
mod system;
#[cfg(test)]
mod tests;
mod tidy;
mod window;

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use qrcodegen::{QrCode, QrCodeEcc};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use config::{Config, Issuer};
use consent::Ask;
use declaration::Signer;
use fail::{Class, Fail};
use input::Env;
use issue::{Document, IssueRequest};
use journal::{Entry, Journal, Operation, Status};
use send::{Aeat, Turn};

/// What going live commits to: until VERI\*FACTU is compulsory, what the AEAT says of the trial period (its FAQ, 10 December
/// 2026; the day is that of RDL 43/2026); then, art. 16.5 RD 1007/2023 and art. 17.2 Orden HAC/1177/2024 in their words.
const COMMITMENT: &str = "hasta el 6 de octubre de 2028 es un período de prueba: se puede dejar en cualquier momento y facturar con \
                          otro programa (preguntas frecuentes de la AEAT, 10-12-2026). Desde esa fecha, el sistema se usa como \
                          VERI*FACTU hasta el 31 de diciembre del año del primer envío real y de cada año posterior en que se siga \
                          usando: la opción «se prolongará, al menos, hasta la finalización del año natural en el que se haya \
                          producido, de forma efectiva, el primer envío» (art. 16.5 RD 1007/2023) y se mantiene «al menos hasta \
                          el final del último año en que haya funcionado como tal» (art. 17.2 Orden HAC/1177/2024)";

/// Who this program is not for. The first two are outside VERI\*FACTU itself (FAQ of the AEAT, scope); the last three have
/// taxes that this program does not know.
const NOT_FOR: &str = "Este programa no es para quien lleva los libros de IVA por el SII, ni para quien tributa al País Vasco o a \
                       Navarra, ni para Canarias, Ceuta o Melilla";

const HELP: &str = "\
verifactu <comando>      (--version: la versión)

  setup            lee {\"nif\",\"name\",\"address\"}; una vez por instalación (repetirlo con el mismo NIF cambia el nombre o
                   el domicilio de las facturas que se expidan desde entonces)
  cert [fichero]   elige el certificado .p12/.pfx (sin ruta, en la ventana del sistema); la contraseña la escribe la
                   persona, no el asistente
  doctor           qué falta para el entorno de pruebas y para el real
  info             versión, emisor y si el entorno real está abierto; no usa la red ni el certificado
  issue [--check] [--no-send] [--wait | --no-wait]   numera, calcula, registra, escribe el PDF y remite una factura
                   (contracts/issue.example.json); con --check solo la comprueba y calcula, pregunta a la AEAT si el
                   número de una factura real ya está usado y da «approved», que una factura real tiene que llevar.
                   Si la AEAT pide una pausa corta entre envíos, la espera; --wait espera
                   lo que haga falta y --no-wait nada. Con --no-send una factura real queda pendiente de envío; una de
                   prueba, como cualquiera hecha sin certificado, se queda en este equipo y no se envía nunca
  style            lee {\"logo\",\"accent\",\"iban\",\"email\",\"phone\",\"fonts\"} y con ello viste las facturas que se expidan desde ahora
                   (lo que no se dice sigue como está, \"\" lo quita y {} solo muestra lo que hay). Nada de esto entra en
                   el registro VERI*FACTU
  invoices <test|production>         las facturas expedidas con «issue»
  show <test|production> <número>    una de ellas: datos, registros, PDF y la petición para corregir su registro
  check-pdf <número> <fichero> [test|production]   compara con su registro un PDF hecho por otro programa: número,
                   fechas, partes, líneas, totales, menciones y código QR («ok», «differs» o «unreadable»); necesita poppler
  rehearse         registra una factura ficticia de 1,21 euros en el entorno de pruebas y la remite
  seal [--check]   registra una factura (contracts/seal.example.json); con --check solo la comprueba; no usa la red
  cancel           registra la anulación de una factura expedida por error
  flush <test|production> [--wait]   remite lo pendiente a la AEAT
  state            lee {\"requestId\",\"environment\",\"held\"}: lo que la persona ha visto en la AEAT de un registro en «needs_review»
  status <test|production>           estado de los registros
  verify <test|production>           recalcula la cadena completa
  declare [--accept]   lee {\"name\",\"nif\",\"address\",\"place\",\"role\",\"contact\"} del productor y muestra la declaración responsable;
                   con --accept el programa pregunta a la persona en un diálogo (o en el terminal) si la firma
  go-live --accept                   prueba esta versión en el entorno de pruebas (rehearse) si falta y pregunta a la persona
                   si abre el entorno real; tras actualizar, esa única pregunta firma además la declaración de la versión
                   nueva con los datos de la anterior. Hasta el 6 de octubre de 2028 es un período de prueba y se puede
                   dejar en cualquier momento; desde entonces, compromete hasta el 31 de diciembre del año del
                   primer envío real y de cada año posterior en que se siga usando
  leave [--accept]                   pregunta a la persona y comunica a la AEAT que el 31 de diciembre de este año es el
                   último día como VERI*FACTU; el aviso viaja con el próximo registro que se envíe
  declaration      declaración responsable de esta versión
  mcp              servidor MCP por la entrada y salida estándar, para un asistente
  connect <claude-code|claude-desktop|codex|chatgpt> [--write] [--remove] [--replace] [--file <fichero>]
                   conecta «verifactu mcp» con ese programa; sin --write solo dice qué cambiaría. Una entrada
                   «verifactu» ajena solo se sustituye con --replace, y --remove la devuelve
";

/// Where this installation keeps its settings and its journals: never inside the books.
fn home() -> Result<PathBuf, Fail> {
    if let Some(dir) = std::env::var_os("VERIFACTU_HOME") {
        return Ok(dir.into());
    }
    let user = system::user_home().ok_or_else(|| Fail::new(Class::Setup, "no_home", "defina VERIFACTU_HOME"))?;
    Ok(system::default_home(&user))
}

fn now() -> Result<Duration, Fail> {
    SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| Fail::new(Class::Setup, "clock", e.to_string()))
}

fn unix() -> Result<i64, Fail> {
    i64::try_from(now()?.as_secs()).map_err(|e| Fail::new(Class::Setup, "clock", e.to_string()))
}

fn read_input<T: for<'a> Deserialize<'a>>() -> Result<T, Fail> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text)?;
    input::parsed(&text)
}

fn dir(home: &Path, env: Env) -> PathBuf {
    home.join(if env == Env::Test { "test" } else { "production" })
}

fn open(home: &Path, env: Env) -> Result<Journal, Fail> {
    Journal::open(&dir(home, env))
}

/// The journal of an environment, locked, and the settings as they are while it is locked: what lets a new record in is
/// what is on the disk when it goes in, not what was there before a wait.
fn locked(home: &Path, env: Env) -> Result<(Journal, Config), Fail> {
    // A certificate from a variable marks a machine that does not keep what it is given: no real record starts there.
    if env == Env::Production && cert::from_env_asked()? {
        let message = "con un certificado de variable de entorno no se registra nada en el entorno real";
        return Err(Fail::new(Class::Setup, "env_certificate", message));
    }
    // A folder that is not set up gets no journal.
    Config::load(home)?;
    let journal = open(home, env)?;
    let config = Config::load(home)?;
    if env == Env::Production {
        config.forget_stale_yes()?;
    }
    Ok((journal, config))
}

fn set_style(home: &Path, said: &style::Style) -> Result<Value, Fail> {
    Config::load(home)?;
    let chosen = style::set(home, said)?;
    Ok(json!({ "style": chosen.style, "warnings": chosen.warnings }))
}

/// The code as one SVG path in units of one module, so that any PDF library can draw it.
fn qr(url: &str) -> Result<Value, Fail> {
    let code = QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|e| Fail::new(Class::InvalidInput, "qr", e.to_string()))?;
    let mut path = String::new();
    for y in 0..code.size() {
        let dark = |x: &i32| code.get_module(*x, y);
        let mut x = 0;
        while x < code.size() {
            let run = i32::try_from((x..code.size()).take_while(dark).count()).unwrap_or(0);
            if run > 0 {
                write!(path, "M{x},{y}h{run}v1h-{run}z").unwrap_or_default();
            }
            x = x.saturating_add(run).saturating_add(1);
        }
    }
    Ok(json!({
        "url": url, "modules": code.size(), "svgPath": path, "sizeMm": 35, "quietZoneMm": 6,
        "textAbove": "QR tributario:", "textBelow": "VERI*FACTU",
    }))
}

/// What a person is to look up at the AEAT about a record that the program cannot settle, and what each answer means.
fn question(e: &Entry) -> String {
    let r = &e.record;
    let of = format!("la factura {} del {}", r.number, r.issue_date);
    let total = r.xml.split("<sf:ImporteTotal>").nth(1).and_then(|rest| rest.split('<').next());
    let total = total.map(|t| format!(", {t} euros")).unwrap_or_default();
    let (looked, held) = if r.operation == Operation::Cancel {
        (format!("¿Consta como anulada {of}?"), "solo si aparece «Anulada»; si aparece sin anular, o no aparece, «held»: false")
    } else if r.xml.contains("<sf:Subsanacion>S</sf:Subsanacion>") {
        (
            format!("¿Consta {of} con los datos ya corregidos?"),
            "solo si aparecen los datos corregidos; con los de antes, o si no aparece, «held»: false",
        )
    } else {
        (
            format!("¿Consta {of} con el mismo total{total}?"),
            "solo si es esta misma factura; si no aparece, o es otra con ese número, «held»: false",
        )
    };
    format!("{looked} Lo mira la persona en la sede de la AEAT, en la consulta de registros de VERI*FACTU. «held»: true, {held}")
}

fn describe(e: &Entry) -> Value {
    let r = &e.record;
    let mut told = json!({
        "seq": r.seq, "requestId": r.request_id, "operation": r.operation, "number": r.number, "issueDate": r.issue_date,
        "sealedAt": r.sealed_at, "hash": r.hash, "qrUrl": r.qr_url,
        "status": e.status, "csv": e.csv, "errorCode": e.code, "errorMessage": e.message, "statedByPerson": e.stated,
    });
    if let (Some(told), Status::NeedsReview) = (told.as_object_mut(), e.status) {
        told.insert("question".to_owned(), json!(question(e)));
    }
    told
}

fn sealed(e: &Entry) -> Result<Value, Fail> {
    let qr = e.record.qr_url.as_deref().map(qr).transpose()?;
    Ok(json!({ "record": describe(e), "xml": e.record.xml, "qr": qr }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Setup {
    nif: String,
    name: String,
    address: Option<String>,
}

fn setup(home: &Path, said: Setup) -> Result<Value, Fail> {
    let (nif, name) = (input::tidy_nif(&said.nif), tidy::field("name", &said.name));
    let address = said.address.map(|address| tidy::field("address", &address)).filter(|address| !address.is_empty());
    verifactu_core::Nif::new(&nif)?;
    verifactu_core::Text::<120>::new("name", &name)?;
    if let Some(address) = &address {
        verifactu_core::Text::<250>::new("address", address)?;
        style::fonts(home)?.require("address", address)?;
    }
    match Config::load(home) {
        Ok(mut old) if old.issuer.nif == nif => {
            if old.issuer.name != name {
                old.issuer.name = name;
                old.save(home)?;
            }
            address.map_or(Ok(()), |address| config::save_address(home, &address))?;
            return Ok(json!({ "issuer": old.issuer, "installation": old.installation, "home": home }));
        }
        Ok(old) => {
            let message =
                format!("ya configurado para {}: otro emisor lleva su propia carpeta, en VERIFACTU_HOME", old.issuer.nif);
            return Err(Fail::new(Class::Conflict, "already_set_up", message));
        }
        Err(e) if e.code == "not_set_up" => {}
        Err(e) => return Err(e),
    }
    let now = now()?;
    let installation = format!("{}-{:09}", now.as_secs(), now.subsec_nanos());
    let issuer = Issuer { nif, name };
    let config = Config { issuer, installation, certificate: None, live: None, declared: None, home: home.to_owned() };
    config.save(home)?;
    if let Some(address) = &address {
        config::save_address(home, address)?;
    }
    Ok(json!({ "issuer": config.issuer, "installation": config.installation, "home": home }))
}

fn choose_certificate(home: &Path, path: Option<&str>) -> Result<Value, Fail> {
    let installation = Config::load(home)?.installation;
    let path = match path {
        Some(path) => PathBuf::from(path),
        None => cert::pick()?,
    };
    let path = cert::check_place(&path)?;
    let (summary, kept) = cert::choose(&path, &installation)?;
    cert::note(home, &path, &summary)?;
    // Read again: the person may have taken their time in the windows.
    let mut config = Config::load(home)?;
    config.certificate = Some(path.clone());
    config.save(home)?;
    let now = unix()?;
    let warnings: Vec<String> = summary.warning(now).into_iter().chain(summary.in_date(now).err().map(|e| e.message)).collect();
    let own = summary.tax_ids.contains(&config.issuer.nif);
    Ok(json!({ "certificate": summary, "ownCertificate": own, "file": path, "password": kept, "warnings": warnings }))
}

fn client(config: &Config, env: Env) -> Result<(Aeat, cert::Summary), Fail> {
    if let Some((identity, summary)) = cert::from_env()? {
        if env != Env::Test {
            let message = "el certificado de una variable de entorno solo sirve para el entorno de pruebas";
            return Err(Fail::new(Class::Certificate, "env_certificate", message));
        }
        summary.in_date(unix()?)?;
        return Ok((Aeat::new(env, Some(identity)), summary));
    }
    let missing = || Fail::new(Class::Certificate, "no_certificate", "elija el certificado con «verifactu cert»");
    let path = config.certificate.as_deref().ok_or_else(missing)?;
    cert::present(path)?;
    let (identity, summary) = cert::open(path, &cert::recall(path, &config.installation)?)?;
    summary.in_date(unix()?)?;
    Ok((Aeat::new(env, Some(identity)), summary))
}

/// What `doctor` says of the certificate. It asks nobody for a password.
fn certificate_seen(config: &Config) -> Result<cert::Summary, Fail> {
    if cert::from_env_asked()? {
        return client(config, Env::Test).map(|(_, summary)| summary);
    }
    let missing = || Fail::new(Class::Certificate, "no_certificate", "elija el certificado con «verifactu cert»");
    let path = config.certificate.as_deref().ok_or_else(missing)?;
    let summary = cert::look(&config.home, path, &config.installation)?;
    summary.in_date(unix()?)?;
    Ok(summary)
}

/// Messages that one `flush` sends at most, so that it always ends.
const MAX_TURNS: usize = 30;

/// Seconds that a command waits for the AEAT's pause, or for another sender, to be over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Patience(u64);

impl Patience {
    const NONE: Self = Self(0);
    /// The pause that the AEAT usually asks for is of a minute. Longer than this, whoever called might give up.
    const SHORT: Self = Self(75);
    const LONG: Self = Self(u64::MAX);

    /// Waits if there is patience left for it, and says whether it did.
    fn wait(&mut self, seconds: u64) -> bool {
        let Some(left) = self.0.checked_sub(seconds) else { return false };
        if *self != Self::LONG {
            self.0 = left;
        }
        std::thread::sleep(Duration::from_secs(seconds));
        true
    }
}

/// Sends what is pending. Whatever goes wrong with the AEAT is told next to what is still pending.
fn flush(home: &Path, env: Env, mut patience: Patience) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let dir = dir(home, env);
    let tell = |extra: Value| -> Result<Value, Fail> {
        let journal = open(home, env)?;
        let mut told = json!({ "pending": pending(&journal), "problems": problems(&journal) });
        if let (Some(told), Value::Object(extra)) = (told.as_object_mut(), extra) {
            told.extend(extra);
        }
        Ok(told)
    };
    if !open(home, env)?.entries.iter().any(|e| e.pending() || e.status == Status::NeedsReview) {
        return tell(json!({}));
    }
    let sender = File::options().write(true).create(true).truncate(false).open(dir.join("sender.lock"))?;
    while sender.try_lock().is_err() {
        if !patience.wait(1) {
            return tell(json!({ "alreadySending": true }));
        }
    }
    match send_all(&config, &dir, env, patience) {
        Ok(retry_after) => tell(json!({ "retryAfterSeconds": retry_after })),
        Err(e) => tell(json!({ "error": e })),
    }
}

/// Seconds to wait before going on, if something is left.
fn send_all(config: &Config, dir: &Path, env: Env, mut patience: Patience) -> Result<Option<i64>, Fail> {
    let (transport, _) = client(config, env)?;
    let mut turns = 0;
    let sent = loop {
        if turns >= MAX_TURNS {
            break Ok(Some(60));
        }
        match send::turn(dir, &config.issuer, &transport, unix()?) {
            Ok(Turn::Idle) => break Ok(None),
            Ok(Turn::Answered) => turns = usize::saturating_add(turns, 1),
            Ok(Turn::Wait(seconds)) if patience.wait(seconds.unsigned_abs()) => {}
            Ok(Turn::Wait(seconds)) => break Ok(Some(seconds)),
            // The AEAT is there and refuses the message: it can still be asked about the others.
            Err(e) if e.code == journal::REFUSED_MESSAGE => break Err(e),
            Err(e) => return Err(e),
        }
    };
    let settled = send::settle(dir, &config.issuer, &transport, unix()?);
    sent.and_then(|retry_after| settled.map(|()| retry_after))
}

fn pending(journal: &Journal) -> usize {
    journal.entries.iter().filter(|e| e.pending()).count()
}

/// Records on which a person has to act, latest word per invoice.
fn problems(journal: &Journal) -> Vec<Value> {
    let superseded =
        |e: &Entry| journal.entries.iter().any(|o| o.record.number == e.record.number && o.record.seq > e.record.seq);
    let bad = |e: &&Entry| matches!(e.status, Status::Rejected | Status::AcceptedWithErrors | Status::NeedsReview);
    journal.entries.iter().filter(bad).filter(|e| !superseded(e)).map(describe).collect()
}

/// The last record about a number, and how far a cancellation of it got: done once the AEAT has taken it.
fn state_of<'a>(journal: &'a Journal, number: &str) -> (Option<&'a Entry>, bool, bool) {
    let records = || journal.entries.iter().filter(|e| e.record.number == number);
    let cancellations = || records().filter(|e| e.record.operation == Operation::Cancel);
    let cancelled = cancellations().any(|e| matches!(e.status, Status::Accepted | Status::AcceptedWithErrors | Status::Local));
    let waiting = |e: &Entry| matches!(e.status, Status::Queued | Status::Unknown | Status::NeedsReview);
    (records().next_back(), cancelled, !cancelled && cancellations().any(waiting))
}

fn printed(document: &Document) -> Value {
    let invoice = &document.invoice;
    json!({
        "number": invoice.number,
        "series": document.series.as_deref().unwrap_or_else(|| series::series_of(&invoice.number)),
        "issueDate": invoice.issue_date, "type": invoice.kind,
        "customer": invoice.recipient.as_ref().map(|r| &r.name), "totals": document.totals(), "warnings": document.warnings,
    })
}

/// What `issue`, `invoices` and `show` tell of one invoice.
fn summary(journal: &Journal, env: Env, entry: &Entry, document: &Document, file: Option<&Path>) -> Value {
    let (last, cancelled, cancelling) = state_of(journal, &entry.record.number);
    let mut told = printed(document);
    if let Value::Object(told) = &mut told {
        told.extend([
            ("environment".to_owned(), json!(env)),
            ("requestId".to_owned(), json!(entry.record.request_id)),
            ("file".to_owned(), json!(file)),
            ("qrUrl".to_owned(), json!(entry.record.qr_url)),
            ("status".to_owned(), json!(last.map(|e| e.status))),
            ("cancelled".to_owned(), json!(cancelled)),
            ("cancelling".to_owned(), json!(cancelling)),
        ]);
        // A record that says other than the paper is never shown as fine.
        if let Some(seq) = paper::mismatch(journal, &entry.record.number).filter(|_| !cancelled) {
            let message = format!(
                "el registro {seq} no dice lo mismo que la factura impresa. Si vale lo impreso, pase a «seal» el \
                 «sealRequest» de «show»; si la factura impresa está mal, expida una rectificativa o anúlela (art. 15 RD \
                 1619/2012)"
            );
            let mut warnings = document.warnings.clone();
            warnings.push(message.clone());
            told.insert("warnings".to_owned(), json!(warnings));
            told.insert("mismatch".to_owned(), json!({ "seq": seq, "message": message }));
        }
    }
    told
}

/// Whether a certificate has been chosen, here or in a variable. It is not opened.
fn has_certificate(config: &Config) -> bool {
    config.certificate.is_some() || cert::from_env_asked().unwrap_or(true)
}

/// What a person needs to see before they say yes, over number, date, customer and totals: what the paper would say.
fn to_approve(document: &Document, env: Env) -> Result<Map<String, Value>, Fail> {
    let paper = content::of(document, "", env);
    let customer = paper.customer.map(|c| c.lines).unwrap_or_default();
    let told = json!({
        "valid": true,
        // The identification and the address.
        "customerDetails": customer,
        "operationDate": document.invoice.operation_date,
        "lines": paper.lines, "summary": paper.summary, "toPay": paper.total,
        "paragraphs": paper.paragraphs, "notes": paper.notes,
        // Where the money is asked to go is part of what a person says yes to.
        "payment": paper.payment,
        // What the person says yes to; a real «issue» asks for it back.
        "approved": issue::approval(env, document)?,
    });
    Ok(match told {
        Value::Object(told) => told,
        _ => Map::new(),
    })
}

/// What one question about a number may take: the person is waiting for the preview.
const BRIEF: Duration = Duration::from_secs(8);

/// The months in which another computer or program may have sent an invoice with the number of this one. Whoever took it did so
/// after the last one of the series here, or the AEAT would have shown that one as taken. A corrective invoice is filed under the
/// day of the operation that it corrects, which may be long past: for those, all the months that are ever asked about.
fn months_of(journal: &Journal, document: &Document, now: i64) -> Result<Vec<(String, String)>, Fail> {
    let year = document.invoice.issue_date.split('-').next().unwrap_or_default();
    let last = document.series.as_deref().and_then(|series| series::last_day(journal, series));
    let first = match last.filter(|_| document.invoice.rectifies.is_none()) {
        Some(day) => day.to_owned(),
        None if document.invoice.rectifies.is_some() => "2025-01-01".to_owned(),
        None => format!("{year}-01-01"),
    };
    let mut months =
        send::months_since(verifactu_core::Date::parse("issueDate", &first)?, verifactu_core::Stamp::new(now).date());
    // The month of its own operation, however long ago.
    let invoice = &document.invoice;
    let day = verifactu_core::Date::parse("operationDate", invoice.operation_date.as_ref().unwrap_or(&invoice.issue_date))?;
    let own = send::months_since(day, day).into_iter().next().filter(|own| !months.contains(own));
    months.extend(own);
    Ok(months)
}

/// A number that the AEAT already has is not used again. When it cannot be asked, the person is told and decides.
fn free_at_aeat(document: &Document, held: Result<Option<String>, Fail>, told: &mut Value) -> Result<(), Fail> {
    let number = &document.invoice.number;
    let known = match held {
        Ok(Some(date)) => {
            let message = format!(
                "la AEAT ya tiene la factura {number}, del {date}, y no se expidió con esta instalación: ese número se usó en otro \
                 equipo o con otro programa. Siga en otra serie con «series» o, si esta empieza aquí, diga en «number» el siguiente \
                 al último número usado"
            );
            return Err(Fail::new(Class::Conflict, "used_at_aeat", message));
        }
        Ok(None) => true,
        Err(e) => {
            let warning = format!("no se ha podido preguntar a la AEAT si el número {number} ya está usado: {}", e.message);
            if let Some(warnings) = told.get_mut("warnings").and_then(Value::as_array_mut) {
                warnings.push(json!(warning));
            }
            false
        }
    };
    if let Some(told) = told.as_object_mut() {
        told.insert("numberAskedAtAeat".to_owned(), json!(known));
    }
    Ok(())
}

fn issue_invoice(home: &Path, check: bool, send: bool, patience: Patience) -> Result<Value, Fail> {
    let request = read_input::<IssueRequest>()?.cleared();
    let env = request.environment;
    // The journal is free again before the network is used.
    let (mut journal, config) = locked(home, env)?;
    let address = config::address(home)?;
    if check {
        let document = issue::preview(&journal, &config, address.as_deref(), &request, unix()?)?;
        let mut told = printed(&document);
        if let Value::Object(told) = &mut told {
            told.extend(to_approve(&document, env)?);
        }
        let number = &document.invoice.number;
        // An invoice that is already here is only shown again.
        if env == Env::Production && !journal.entries.iter().any(|e| &e.record.number == number) {
            let months = months_of(&journal, &document, unix()?)?;
            // The journal is free while the network is in use.
            drop(journal);
            let held =
                client(&config, env).and_then(|(aeat, _)| send::date_held(&config.issuer, &aeat.within(BRIEF), number, &months));
            free_at_aeat(&document, held, &mut told)?;
        }
        return Ok(told);
    }
    // A test invoice that is not to be sent, or that no certificate can send, never leaves: not with a later one either.
    let stays = env == Env::Test && (!send || !has_certificate(&config));
    let entry = issue::issue(&mut journal, &config, address.as_deref(), &request, stays, unix()?)?;
    let seq = entry.record.seq;
    if stays {
        // One that an earlier call left in the queue.
        seal::keep_here(&mut journal, env, |e| e.record.seq == seq, unix()?)?;
    }
    let here = journal.entries.get(seq).is_some_and(|e| e.status == Status::Local);
    drop(journal);
    let other = || Fail::new(Class::Conflict, "request_changed", "esa petición se registró con «seal», no con «issue»");
    let document = Document::load(&entry)?.ok_or_else(other)?;
    let file = (request.pdf != Some(false)).then(|| files::pdf_file(home, env, &entry, &document)).transpose()?;
    let handed = files::handed(home, env, &entry, &document)?;
    let sending = if here {
        json!({ "skipped": true, "note": "esta factura de prueba se queda en este equipo: no se envía a la AEAT, tampoco con otras" })
    } else if send {
        // The invoice exists whatever happens now: trouble in sending is told beside it.
        flush(home, env, patience).unwrap_or_else(|e| json!({ "error": e }))
    } else {
        json!({ "skipped": true })
    };
    let mut told = summary(&open(home, env)?, env, &entry, &document, file.as_deref());
    if let Value::Object(told) = &mut told {
        told.insert("document".to_owned(), handed);
        told.insert("sending".to_owned(), sending);
    }
    Ok(told)
}

fn invoices(home: &Path, env: Env) -> Result<Value, Fail> {
    Config::load(home)?;
    let journal = open(home, env)?;
    let mut told = Vec::new();
    for entry in &journal.entries {
        if let Some(document) = Document::load(entry)? {
            let file = Some(files::file_of(home, env, &entry.record.number)).filter(|f| !document.without_pdf || f.exists());
            told.push(summary(&journal, env, entry, &document, file.as_deref()));
        }
    }
    Ok(json!({ "invoices": told }))
}

fn show(home: &Path, env: Env, number: &str) -> Result<Value, Fail> {
    Config::load(home)?;
    let journal = open(home, env)?;
    let unknown = || Fail::new(Class::Conflict, "unknown_invoice", "no hay ninguna factura expedida con «issue» y ese número");
    let records: Vec<&Entry> = journal.entries.iter().filter(|e| e.record.number == number).collect();
    let entry = records.iter().find(|e| e.record.document.is_some()).ok_or_else(unknown)?;
    let document = Document::load(entry)?.ok_or_else(unknown)?;
    let wanted = !document.without_pdf || files::file_of(home, env, number).exists();
    let file = wanted.then(|| files::pdf_file(home, env, entry, &document)).transpose()?;
    let mut told = summary(&journal, env, entry, &document, file.as_deref());
    if let Value::Object(told) = &mut told {
        told.insert("records".to_owned(), records.iter().map(|e| describe(e)).collect());
        told.insert("document".to_owned(), files::handed(home, env, entry, &document)?);
        // For a record that the AEAT refused: give it a new requestId, correct it and pass it to «seal».
        // With a mismatch, what to record again is what the paper says.
        let invoice = match paper::mismatch(&journal, number) {
            None => paper::in_force(&journal, document.invoice.clone()),
            Some(_) => document.invoice.clone(),
        };
        let again = json!({
            "requestId": format!("{}-{}", entry.record.request_id, records.len().saturating_add(1)),
            "environment": env, "correctsRecord": true, "invoice": invoice,
        });
        told.insert("sealRequest".to_owned(), again);
    }
    Ok(told)
}

/// Compares a PDF that another program drew with the invoice of that number.
fn check_pdf(home: &Path, number: &str, file: &str, only: Option<Env>) -> Result<Value, Fail> {
    Config::load(home)?;
    let mut found = Vec::new();
    for env in only.map_or_else(|| vec![Env::Test, Env::Production], |env| vec![env]) {
        let journal = open(home, env)?;
        if let Some(entry) = journal.entries.iter().find(|e| e.record.number == number && e.record.document.is_some())
            && let Some(document) = Document::load(entry)?
        {
            let url = entry.record.qr_url.clone().unwrap_or_default();
            found.push((env, content::of(&document, &url, env)));
        }
    }
    let (env, content) = match found.len() {
        0 => {
            return Err(Fail::new(
                Class::Conflict,
                "unknown_invoice",
                "no hay ninguna factura expedida con «issue» y ese número",
            ));
        }
        1 => found.remove(0),
        _ => {
            return Err(Fail::new(
                Class::InvalidInput,
                "environment",
                "ese número está en los dos entornos: diga «test» o «production»",
            ));
        }
    };
    let report = check::check(&content, Path::new(file))?;
    let mut told = serde_json::to_value(report)?;
    if let Value::Object(told) = &mut told {
        told.insert("environment".to_owned(), json!(env));
        told.insert("number".to_owned(), json!(number));
    }
    Ok(told)
}

/// What is doubtful in a record that its caller numbers: the invoice itself, and the series read from its number.
fn said_of(journal: &Journal, request: &input::SealRequest) -> Vec<String> {
    let mut said: Vec<String> = issue::doubts(&request.invoice).into_iter().map(str::to_owned).collect();
    if !request.corrects_record {
        said.extend(issue::operation_doubts(journal, &request.invoice));
    }
    let number = &request.invoice.number;
    if let Ok(date) = verifactu_core::Date::parse("issueDate", &request.invoice.issue_date)
        && !journal.entries.iter().any(|e| &e.record.number == number)
    {
        // A series that does not fit is refused by the sealing itself.
        series::of_number(journal, request.series.as_deref(), number, date.year(), &mut said).map(drop).unwrap_or_default();
    }
    said
}

/// An invoice is not cancelled under a corrective one that stands: that one would correct an invoice that never was.
fn uncorrected(journal: &Journal, request: &input::CancelRequest) -> Result<(), Fail> {
    if journal.entries.iter().any(|e| e.record.request_id == request.request_id) {
        return Ok(());
    }
    let Some(paper::Correction { number, .. }) = paper::corrections(journal, &request.number).pop() else {
        return Ok(());
    };
    let message = format!("la {number} rectifica esta factura: si ninguna de las dos debió expedirse, anule antes la {number}");
    Err(Fail::new(Class::Conflict, "corrected", message))
}

/// `seal --check`.
fn check_record(home: &Path, request: input::SealRequest) -> Result<Value, Fail> {
    let (journal, config) = locked(home, request.environment)?;
    let warnings = said_of(&journal, &request);
    seal::check(&journal, &config, request, unix()?)?;
    Ok(json!({ "valid": true, "warnings": warnings }))
}

/// A made-up invoice without a customer, all the way to the AEAT's test service.
fn rehearse(home: &Path) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let now = unix()?;
    let today = verifactu_core::Stamp::new(now).date().iso();
    let request = serde_json::from_value(json!({
        "requestId": format!("rehearsal-{now}"), "environment": "test",
        "invoice": {
            "issuerNif": config.issuer.nif, "number": format!("PRUEBA-{now}"), "issueDate": today, "type": "F2",
            "description": "Factura ficticia para probar el sistema",
            "lines": [{ "treatment": "S1", "baseCents": 100, "rateBps": 2100, "taxCents": 21 }], "totalCents": 121,
        },
    }))?;
    // A certificate that does not work leaves no invoice behind.
    client(&config, Env::Test)?;
    let mut journal = open(home, Env::Test)?;
    // Before anything was ever sent, what `issue` left here was made without a certificate or was not to be sent. This version
    // marks it at once; an earlier one left it in the queue.
    if journal.last_sent.is_none() {
        seal::keep_here(&mut journal, Env::Test, |e| e.record.document.is_some(), now)?;
    }
    let seq = seal::alta(&mut journal, &config, request, now)?.record.seq;
    drop(journal);
    let sent = flush(home, Env::Test, Patience::LONG)?;
    let journal = open(home, Env::Test)?;
    Ok(json!({ "record": journal.entries.get(seq).map(describe), "flush": sent }))
}

fn info(home: &Path) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let (production, now) = (dir(home, Env::Production), unix()?);
    // Looking at an installation writes nothing into it.
    let journal = if production.join("journal.jsonl").exists() { Some(Journal::open(&production)?) } else { None };
    let left = journal.as_ref().is_some_and(|j| leave::admits(j, now).is_err());
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"), "issuer": config.issuer,
        "live": config.is_live() && !left, "wentLive": config.live,
        "certificateChosen": config.certificate.is_some(), "leave": journal.map(|j| leave::told(&j, now)),
    }))
}

fn doctor(home: &Path) -> Result<Value, Fail> {
    let config = match Config::load(home) {
        Ok(config) => config,
        Err(e) if e.code == "not_set_up" => {
            return Ok(json!({
                "ready": { "local": false, "test": false, "production": false }, "missing": ["setup"], "steps": [next_step("setup")],
            }));
        }
        Err(e) => return Err(e),
    };
    let mut missing: Vec<String> = Vec::new();
    let certificate = match certificate_seen(&config) {
        Ok(summary) => Some(summary),
        Err(e) => {
            missing.push(format!("certificate: {}", e.message));
            None
        }
    };
    let test = certificate.is_some();
    let clock = Aeat::new(Env::Test, None).clock_ahead(unix()?);
    missing.extend(config.blockers());
    if dir(home, Env::Production).join("journal.jsonl").exists()
        && let Err(e) = leave::admits(&open(home, Env::Production)?, unix()?)
    {
        missing.push(format!("{}: {}", e.code, e.message));
    }
    let now = unix()?;
    let mut warnings: Vec<String> = certificate.as_ref().and_then(|c| c.warning(now)).into_iter().collect();
    // The AEAT takes such a record with a warning (error 2004), so it closes nothing here either.
    if let Ok(Some(ahead)) = clock
        && ahead.unsigned_abs() > 60
    {
        warnings.push(format!("el reloj de este equipo difiere {ahead} s del de la AEAT: active la hora automática"));
    }
    warnings.extend(waiting(home)?);
    if cert::from_env_asked().unwrap_or(false) {
        warnings.push(cert::ENV_WARNING.to_owned());
    }
    let mut steps: Vec<Value> = steps(&config, &missing)?.into_iter().map(next_step).collect();
    let address = config::address(home)?.is_some();
    if !address {
        steps.insert(0, next_step("address"));
    }
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"), "issuer": config.issuer, "certificate": certificate,
        "aeatReachable": clock.is_ok(), "clockAheadSeconds": clock.ok().flatten(), "live": config.live,
        "declaration": config.declared.as_ref().map(|d| json!({ "producer": d.name, "source": "local" })),
        // «local»: test invoices that stay on this computer. «test»: sending to the AEAT's test service.
        "ready": { "local": address, "test": test, "production": test && missing.is_empty() },
        "missing": missing, "steps": steps,
        "warnings": warnings,
    }))
}

/// Real records that nothing sends until somebody runs `flush`.
fn waiting(home: &Path) -> Result<Option<String>, Fail> {
    if !dir(home, Env::Production).join("journal.jsonl").exists() {
        return Ok(None);
    }
    let left = pending(&open(home, Env::Production)?);
    let text =
        format!("registros reales pendientes de envío a la AEAT: {left}. Envíelos con «verifactu flush production --wait»");
    Ok((left > 0).then_some(text))
}

/// The items of what is missing that somebody has to act on: `go-live` sends the test invoice by itself and, after an update,
/// signs again too.
fn steps<'a>(config: &Config, missing: &'a [String]) -> Result<Vec<&'a str>, Fail> {
    let items = || missing.iter().map(|m| m.split(':').next().unwrap_or(m));
    let opens = items().any(|item| item == "go-live");
    let signs = opens && config.declared.is_none() && declaration::earlier(&config.home)?.is_some();
    let done = |item: &&str| (*item == "test" && opens) || (*item == "declaration" && signs);
    let name = |item| if item == "go-live" && signs && config.live.is_some() { "update" } else { item };
    Ok(items().filter(|item| !done(item)).map(name).collect())
}

/// Who has to do what about one missing item, and with which command.
fn next_step(missing: &str) -> Value {
    let item = missing.split(':').next().unwrap_or(missing);
    let set_up = "echo '{\"nif\":\"<NIF>\",\"name\":\"<nombre y apellidos o razón social>\",\"address\":\"<domicilio>\"}' | verifactu setup";
    let (who, blocks, what, command) = match item {
        "setup" => (
            "assistant",
            "test",
            "pedir a la persona su NIF, nombre y domicilio y configurar. Antes, preguntarle si está en el SII o tributa al País \
             Vasco o a Navarra.",
            set_up,
        ),
        "address" => ("assistant", "completeInvoices", "pedir a la persona su domicilio: lo lleva toda factura completa", set_up),
        "certificate" => (
            "person",
            "test",
            "elegir su certificado .p12 o .pfx en la ventana del programa; la contraseña la escribe allí, nunca en el chat",
            "verifactu cert",
        ),
        "test" => (
            "assistant",
            "production",
            "remitir una factura ficticia al entorno de pruebas; hace falta el certificado",
            "verifactu rehearse",
        ),
        "go-live" => (
            "person",
            "production",
            "decir a la persona a qué se compromete y, solo tras su sí, ejecutar el comando, que antes remite una factura ficticia \
             al entorno de pruebas de la AEAT. El compromiso:",
            "verifactu go-live --accept",
        ),
        "update" => (
            "person",
            "production",
            "el programa se ha actualizado: decírselo a la persona en una frase y ejecutar el comando. Prueba la versión nueva en \
             la AEAT y pregunta una sola vez, en su ventana: firma la declaración de esta versión con los datos de la anterior y \
             el entorno real sigue abierto",
            "verifactu go-live --accept",
        ),
        "left" => (
            "person",
            "production",
            "tras la renuncia a VERI*FACTU, abrir de nuevo el entorno real solo si la persona quiere volver (art. 17.1)",
            "verifactu go-live --accept",
        ),
        "notice_unreadable" => (
            "person",
            "production",
            "comprobar en la AEAT si tomó el aviso de renuncia y apartar el fichero leave.json, sin borrarlo",
            "verifactu doctor",
        ),
        _ => (
            "person",
            "production",
            "firmar como productor la declaración responsable de esta versión: el comando muestra el texto y lo que implica, \
             y solo tras su sí se repite con --accept. Si solo instala una versión publicada sin modificarla, las preguntas \
             frecuentes de la AEAT no resuelven si le corresponde: lo decide la persona",
            "echo '{\"name\":\"<nombre>\",\"nif\":\"<NIF>\",\"address\":\"<domicilio>\",\"place\":\"<localidad, país>\",\"role\":\"<author|integrator|installer>\"}' | verifactu declare",
        ),
    };
    let what = match item {
        "go-live" => format!("{what} {COMMITMENT}"),
        "setup" => format!("{what} {NOT_FOR}"),
        _ => what.to_owned(),
    };
    json!({ "item": item, "who": who, "blocks": blocks, "what": what, "command": command })
}

/// `go-live`: does what the program can do by itself and asks the person once. A version that the AEAT's test service has not
/// seen sends it a made-up invoice first. One that an update brought is signed with the data of the last signature.
fn open_real(
    home: &Path,
    accepted: bool,
    rehearse: &dyn Fn(&Path) -> Result<Value, Fail>,
    ask: &Ask<'_>,
    now: i64,
) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let earlier = if config.declared.is_none() { declaration::earlier(home)? } else { None };
    // Without anything signed, `go_live` says what is missing.
    if config.declared.is_none() && earlier.is_none() {
        return go_live(home, accepted, ask, now);
    }
    let journal = open(home, Env::Production)?;
    leave::readable(&journal)?;
    // Whoever has left VERI*FACTU comes back to it: that is not going on.
    let goes_on = config.live.is_some() && leave::admits(&journal, now).is_ok();
    drop(journal);
    if !accepted {
        let news = earlier.as_ref().map(|e| e.news(now)).transpose()?.flatten();
        let text = match &earlier {
            Some(e) if goes_on => {
                format!("versión nueva. {}\n\nRepita con --accept: el entorno real sigue abierto", e.question())
            }
            Some(e) => format!("{}\n\n{}", e.question(), not_accepted()),
            None => not_accepted(),
        };
        let text = news.map_or(text.clone(), |news| format!("{text}\n\nEl texto que se firma:\n\n{news}"));
        return Err(Fail::new(Class::Setup, "not_accepted", text));
    }
    if !config.tested() {
        let told = rehearse(home)?;
        if !config.tested() {
            let said = |path: &str| told.pointer(path).and_then(Value::as_str);
            let why = said("/flush/error/message").or_else(|| said("/record/errorMessage"));
            let why = why.or_else(|| said("/record/status")).unwrap_or_default();
            let message =
                format!("el entorno de pruebas de la AEAT no ha aceptado aún la factura ficticia de esta versión: {why}");
            return Err(Fail::new(Class::Setup, "not_tested", message));
        }
    }
    let Some(earlier) = earlier else {
        return go_live(home, true, ask, now);
    };
    let issuer = &config.issuer;
    let version = env!("CARGO_PKG_VERSION");
    let (title, commits) = if goes_on {
        ("Seguir facturando", "El entorno real sigue abierto como hasta ahora.".to_owned())
    } else {
        let commits =
            format!("Desde la primera factura real, todas se registran y se envían a la AEAT; {COMMITMENT}.\n\n{NOT_FOR}.");
        ("Abrir el entorno REAL de VERI*FACTU", commits)
    };
    let question = format!(
        "{title} con la versión {version}\n\nEmisor: {} (NIF {})\n\n{}\n\n{commits}",
        issuer.name,
        issuer.nif,
        earlier.question()
    );
    ask(&question, "Firmar y seguir")?;
    // Somebody may have signed otherwise while the question waited: that is not what this yes was about.
    if Config::load(home)?.declared.is_some() {
        let text = "la declaración ha cambiado mientras se preguntaba: repita el comando";
        return Err(Fail::new(Class::Setup, "not_ready", text));
    }
    // From here on, what `declare` and `go-live` do, with the yes that has just been given to both.
    declare(home, earlier.signer, true, &|_, _| Ok(()))?;
    go_live(home, true, &|_, _| Ok(()), now)
}

/// What the person is told when nothing is accepted yet.
fn not_accepted() -> String {
    format!(
        "desde la primera factura real, todas se registran y se envían a la AEAT; {COMMITMENT}. {NOT_FOR}. Repita con --accept"
    )
}

fn go_live(home: &Path, accepted: bool, ask: &Ask<'_>, now: i64) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let blockers: Vec<_> = config.blockers().into_iter().filter(|b| !b.starts_with("go-live")).collect();
    if !blockers.is_empty() {
        return Err(Fail::new(Class::Setup, "not_ready", blockers.join("; ")));
    }
    if !accepted {
        return Err(Fail::new(Class::Setup, "not_accepted", not_accepted()));
    }
    leave::readable(&open(home, Env::Production)?)?;
    let declared = config.declared.as_ref().map(|d| format!("{} (NIF {})", d.name, d.nif)).unwrap_or_default();
    let issuer = &config.issuer;
    let question = format!(
        "Abrir el entorno REAL de VERI*FACTU\n\nEmisor: {} (NIF {})\nProductor: {declared}\nVersión: {}\n\nDesde la primera \
         factura real, todas se registran y se envían a la AEAT; {COMMITMENT}. Entonces se deja con \
         «verifactu leave --accept».\n\n{NOT_FOR}.",
        issuer.name,
        issuer.nif,
        env!("CARGO_PKG_VERSION")
    );
    ask(&question, "Abrir el entorno real")?;
    // The question may have waited: the yes is kept only for what it was asked about, and no record goes in meanwhile.
    let asked = config.declared.map(|d| d.digest);
    let (mut journal, mut config) = locked(home, Env::Production)?;
    if config.declared.as_ref().map(|d| &d.digest) != asked.as_ref() {
        let text = "la declaración ha cambiado mientras se preguntaba: repita el comando";
        return Err(Fail::new(Class::Setup, "not_ready", text));
    }
    config.accept_real_service()?;
    leave::restart(&mut journal, now)?;
    Ok(json!({ "live": config.live }))
}

/// The notice to leave VERI\*FACTU (art. 17.3 of the Order), with the person's yes.
fn leave_notice(home: &Path, accepted: bool, ask: &Ask<'_>, now: i64) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let year = leave::year_of(now);
    let end = leave::end_date(year);
    let journal = open(home, Env::Production)?;
    // A notice that has left and whose year is over stands until a new go-live.
    leave::admits(&journal, now)?;
    if journal.notices.contains_key(&year) {
        drop(journal);
    } else {
        if journal.entries.is_empty() {
            let text = "no hay ningún registro real: no hay nada a lo que renunciar";
            return Err(Fail::new(Class::Conflict, "nothing_to_leave", text));
        }
        if !accepted {
            let text = format!(
                "hasta el 6 de octubre de 2028 no hace falta este aviso para dejarlo: es un período de prueba y basta con \
                 facturar con otro programa (preguntas frecuentes de la AEAT, 10-12-2026). Si aun así se da, se comunicará a la \
                 AEAT que el {end} es el último día como VERI*FACTU; hasta entonces todo se sigue registrando y enviando (art. \
                 17.2 y 17.3 Orden HAC/1177/2024): repita con --accept"
            );
            return Err(Fail::new(Class::Setup, "not_accepted", text));
        }
        let question = format!(
            "Comunicar a la AEAT que se deja VERI*FACTU\n\nEmisor: {} (NIF {})\nÚltimo día como VERI*FACTU: {end}\n\nHasta \
             ese día todo se sigue registrando y enviando; después, este programa no registra más facturas reales hasta que \
             se abra de nuevo el entorno real. El aviso viaja con el próximo registro que se envíe: si no sale ninguno antes \
             de que acabe {year}, no surte efecto (art. 17.3 Orden HAC/1177/2024).",
            config.issuer.name, config.issuer.nif
        );
        // The question may wait long: nothing is held meanwhile.
        drop(journal);
        ask(&question, "Comunicar la renuncia")?;
    }
    let mut journal = open(home, Env::Production)?;
    leave::request(&mut journal, year, now)?;
    let (notice, waiting) = (leave::told(&journal, now), pending(&journal));
    let unsent = notice.get("sent") == Some(&Value::Bool(false));
    let mut told = json!({ "leave": notice, "pending": waiting });
    if let Some(told) = told.as_object_mut()
        && unsent
        && waiting == 0
    {
        let note = format!(
            "no hay nada pendiente y un mensaje lleva al menos un registro: el aviso irá con el próximo registro que se \
             envíe; si ninguno sale antes de que acabe {year}, no surte efecto"
        );
        told.insert("note".to_owned(), json!(note));
    }
    Ok(told)
}

/// The declaration that counts here, or a draft that says that it is one.
fn declaration_of(home: &Path) -> Value {
    match declaration::current(home) {
        Some(d) => json!({ "valid": true, "missing": [], "source": "local", "text": d.text }),
        None => json!({
            "valid": false, "missing": ["producer", "nif", "address", "signedOn", "place", "signedVersion"],
            "text": declaration::draft(),
        }),
    }
}

/// What the person says of themselves. «role» is theirs to say: it is asked for, never guessed.
fn signer_of(said: Value) -> Result<Signer, Fail> {
    if !matches!(said.get("role").and_then(Value::as_str), Some("author" | "integrator" | "installer")) {
        let message = "falta «role»: «author», «integrator» o «installer», según lo que sea cierto de quien firma";
        return Err(Fail::new(Class::InvalidInput, "role", message));
    }
    let mut signer: Signer = serde_json::from_value(said)?;
    signer.nif = input::tidy_nif(&signer.nif);
    Ok(signer)
}

/// Shows the declaration that these data would make; keeps it only when the person says yes to the program itself.
fn declare(home: &Path, signer: Signer, accepted: bool, ask: &Ask<'_>) -> Result<Value, Fail> {
    Config::load(home)?;
    let now = unix()?;
    let (text, warnings) = (signer.text(now)?, signer.warnings());
    let file = if accepted {
        ask(&signer.question(), "Firmar")?;
        // Not while a real record goes in under the declaration that this one replaces.
        let _journal = open(home, Env::Production)?;
        Some(declaration::sign(home, signer, now)?)
    } else {
        None
    };
    Ok(json!({ "accepted": accepted, "file": file, "warnings": warnings, "text": text }))
}

fn run(args: &[&str]) -> Result<Value, Fail> {
    let env = |name: &str| match name {
        "test" => Ok(Env::Test),
        "production" => Ok(Env::Production),
        _ => Err(Fail::new(Class::InvalidInput, "environment", "«test» o «production»")),
    };
    let home = home()?;
    match args {
        ["setup"] => setup(&home, read_input()?),
        ["cert"] => choose_certificate(&home, None),
        ["cert", path] => choose_certificate(&home, Some(path)),
        ["connect", rest @ ..] => connect::run(rest),
        ["doctor"] => doctor(&home),
        ["info"] => info(&home),
        ["issue", flags @ ..] if flags.iter().all(|f| matches!(*f, "--check" | "--no-send" | "--wait" | "--no-wait")) => {
            let patience = match (flags.contains(&"--wait"), flags.contains(&"--no-wait")) {
                (true, _) => Patience::LONG,
                (false, true) => Patience::NONE,
                (false, false) => Patience::SHORT,
            };
            issue_invoice(&home, flags.contains(&"--check"), !flags.contains(&"--no-send"), patience)
        }
        ["style"] => set_style(&home, &read_input()?),
        ["invoices", name] => invoices(&home, env(name)?),
        ["show", name, number] => show(&home, env(name)?, number),
        ["check-pdf", number, file] => check_pdf(&home, number, file, None),
        ["check-pdf", number, file, name] => check_pdf(&home, number, file, Some(env(name)?)),
        ["rehearse"] => rehearse(&home),
        ["seal", "--check"] => check_record(&home, read_input()?),
        ["seal"] => {
            let request: input::SealRequest = read_input()?;
            let (mut journal, config) = locked(&home, request.environment)?;
            let warnings = said_of(&journal, &request);
            let mut told = sealed(&seal::alta(&mut journal, &config, request, unix()?)?)?;
            if let Value::Object(told) = &mut told {
                told.insert("warnings".to_owned(), json!(warnings));
            }
            Ok(told)
        }
        ["cancel"] => {
            let request: input::CancelRequest = read_input()?;
            let (mut journal, config) = locked(&home, request.environment)?;
            uncorrected(&journal, &request)?;
            sealed(&seal::cancel(&mut journal, &config, request, unix()?)?)
        }
        ["state"] => {
            Config::load(&home)?;
            let said: input::StatedRecord = read_input()?;
            seal::state(&mut open(&home, said.environment)?, &said, unix()?).map(|e| json!({ "record": describe(&e) }))
        }
        ["flush", name] => flush(&home, env(name)?, Patience::NONE),
        ["flush", name, "--wait"] => flush(&home, env(name)?, Patience::LONG),
        ["status", name] => {
            let journal = open(&home, env(name)?)?;
            let records: Vec<_> = journal.entries.iter().map(describe).collect();
            let mut told = json!({ "records": records, "pending": pending(&journal), "problems": problems(&journal) });
            if let (Some(told), "production") = (told.as_object_mut(), *name) {
                told.insert("leave".to_owned(), leave::told(&journal, unix()?));
            }
            Ok(told)
        }
        ["verify", name] => {
            let journal = open(&home, env(name)?)?;
            let problems = seal::verify(&journal);
            Ok(json!({ "records": journal.entries.len(), "valid": problems.is_empty(), "problems": problems }))
        }
        ["go-live"] => open_real(&home, false, &rehearse, &consent::person, unix()?),
        ["go-live", "--accept"] => open_real(&home, true, &rehearse, &consent::person, unix()?),
        ["leave"] => leave_notice(&home, false, &consent::person, unix()?),
        ["leave", "--accept"] => leave_notice(&home, true, &consent::person, unix()?),
        ["declare"] => declare(&home, signer_of(read_input()?)?, false, &consent::person),
        ["declare", "--accept"] => declare(&home, signer_of(read_input()?)?, true, &consent::person),
        ["declaration"] => Ok(declaration_of(&home)),
        _ => Err(Fail::new(Class::InvalidInput, "command", HELP)),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if matches!(args.as_slice(), [] | ["help" | "--help" | "-h"]) {
        print!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if matches!(args.as_slice(), ["version" | "--version" | "-V"]) {
        println!("verifactu {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    // Its own messages, not one JSON object.
    if args == ["mcp"] {
        return mcp::serve();
    }
    let (value, code) = match run(&args) {
        Ok(value) => (json!({ "contract": 1, "ok": true, "result": value }), ExitCode::SUCCESS),
        Err(e) => (json!({ "contract": 1, "ok": false, "error": e }), ExitCode::FAILURE),
    };
    println!("{value}");
    code
}
