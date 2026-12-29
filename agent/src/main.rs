//! `verifactu`: chains VERI\*FACTU records on the taxpayer's own computer and sends them to the AEAT with their certificate.
//!
//! Each command reads at most one JSON object from standard input and writes one to standard output.
mod answer;
mod cert;
mod config;
mod fail;
mod input;
mod journal;
mod seal;
mod send;
#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use qrcodegen::{QrCode, QrCodeEcc};
use serde::Deserialize;
use serde_json::{Value, json};

use config::{Config, Issuer, Producer, ZoneName};
use fail::{Class, Fail};
use input::Env;
use journal::{Entry, Journal, Status};
use send::{Aeat, Turn};

const HELP: &str = "\
verifactu <mandato>

  setup            lee {\"nif\",\"name\",\"zone\":\"peninsula\"|\"canarias\"}; una vez por instalación
  cert <fichero>   elige el certificado .p12/.pfx; la contraseña la escribe la persona, no el asistente
  doctor           qué falta para el entorno de pruebas y para el real
  info             versión, emisor y si el entorno real está abierto; no usa la red ni el certificado
  rehearse         registra una factura ficticia de 1,21 euros en el entorno de pruebas y la remite
  seal [--check]   registra una factura (contracts/seal.example.json); con --check solo la comprueba; no usa la red
  cancel           registra la anulación de una factura expedida por error
  flush [test|production] [--wait]   remite lo pendiente a la AEAT
  status [test|production]           estado de los registros
  verify [test|production]           recalcula la cadena completa
  go-live --accept                   abre el entorno real; compromete hasta el 31 de diciembre
  declaration      declaración responsable de esta versión
";

/// Where this installation keeps its settings and its journals: never inside the books.
fn home() -> Result<PathBuf, Fail> {
    if let Some(dir) = std::env::var_os("VERIFACTU_HOME") {
        return Ok(dir.into());
    }
    let user = std::env::var_os("HOME").ok_or_else(|| Fail::new(Class::Setup, "no_home", "defina VERIFACTU_HOME"))?;
    let place = if cfg!(target_os = "macos") { "Library/Application Support/verifactu" } else { ".local/share/verifactu" };
    Ok(Path::new(&user).join(place))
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
    Ok(serde_json::from_str(&text)?)
}

fn dir(home: &Path, env: Env) -> PathBuf {
    home.join(if env == Env::Test { "test" } else { "production" })
}

fn open(home: &Path, env: Env) -> Result<Journal, Fail> {
    Journal::open(&dir(home, env))
}

/// Opens the journal to add a record. Reading and sending what is already sealed is always possible.
fn open_to_seal(home: &Path, env: Env, config: &Config) -> Result<Journal, Fail> {
    // Each version needs its own declaration, also when the installation was already live.
    if env == Env::Production && (config.live.is_none() || !Producer::load()?.missing().is_empty()) {
        return Err(Fail::new(Class::Setup, "not_live", "el entorno real está cerrado: vea «verifactu doctor»"));
    }
    open(home, env)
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

fn describe(e: &Entry) -> Value {
    let r = &e.record;
    json!({
        "seq": r.seq, "requestId": r.request_id, "operation": r.operation, "number": r.number, "issueDate": r.issue_date,
        "sealedAt": r.sealed_at, "hash": r.hash, "qrUrl": r.qr_url,
        "status": e.status, "csv": e.csv, "errorCode": e.code, "errorMessage": e.message,
    })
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
    zone: ZoneName,
}

fn setup(home: &Path) -> Result<Value, Fail> {
    let Setup { nif, name, zone } = read_input()?;
    verifactu_core::Nif::new(&nif)?;
    verifactu_core::Text::<120>::new("name", &name)?;
    match Config::load(home) {
        Ok(old) => return Err(Fail::new(Class::Conflict, "already_set_up", format!("ya configurado para {}", old.issuer.nif))),
        Err(e) if e.code == "not_set_up" => {}
        Err(e) => return Err(e),
    }
    let now = now()?;
    let installation = format!("{}-{:09}", now.as_secs(), now.subsec_nanos());
    let config = Config { issuer: Issuer { nif, name }, zone, installation, certificate: None, live: None };
    config.save(home)?;
    Ok(json!({ "issuer": config.issuer, "installation": config.installation, "home": home }))
}

fn choose_certificate(home: &Path, path: &str) -> Result<Value, Fail> {
    let mut config = Config::load(home)?;
    let path = cert::check_place(Path::new(path))?;
    let password = cert::ask_password()?;
    let (_, summary) = cert::open(&path, &password)?;
    cert::remember(&config.installation, &password)?;
    config.certificate = Some(path);
    config.save(home)?;
    Ok(json!({ "certificate": summary, "ownCertificate": summary.tax_ids.contains(&config.issuer.nif) }))
}

fn client(config: &Config, env: Env) -> Result<(Aeat, cert::Summary), Fail> {
    let missing = || Fail::new(Class::Certificate, "no_certificate", "elija el certificado con «verifactu cert»");
    let path = config.certificate.as_deref().ok_or_else(missing)?;
    let (identity, summary) = cert::open(path, &cert::recall(&config.installation)?)?;
    if summary.expires < unix()? {
        return Err(Fail::new(Class::Certificate, "expired", "el certificado ha caducado"));
    }
    Ok((Aeat::new(env, Some(identity)), summary))
}

fn flush(home: &Path, env: Env, wait: bool) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let dir = dir(home, env);
    let summary = || -> Result<(usize, Vec<Value>), Fail> {
        let journal = open(home, env)?;
        Ok((journal.entries.iter().filter(|e| e.pending()).count(), problems(&journal)))
    };
    let (pending, found) = summary()?;
    if pending == 0 {
        return Ok(json!({ "pending": 0, "problems": found }));
    }
    let sender = File::create(dir.join("sender.lock"))?;
    if sender.try_lock().is_err() {
        return Ok(json!({ "pending": pending, "problems": found, "alreadySending": true }));
    }
    let (transport, _) = client(&config, env)?;
    let retry_after = loop {
        match send::turn(&dir, &config.issuer, &transport, unix()?)? {
            Turn::Answered => {}
            Turn::Idle => break None,
            Turn::Wait(seconds) if wait => std::thread::sleep(Duration::from_secs(seconds.unsigned_abs())),
            Turn::Wait(seconds) => break Some(seconds),
        }
    };
    let (pending, found) = summary()?;
    Ok(json!({ "pending": pending, "problems": found, "retryAfterSeconds": retry_after }))
}

/// Records on which a person has to act, latest word per invoice.
fn problems(journal: &Journal) -> Vec<Value> {
    let superseded =
        |e: &Entry| journal.entries.iter().any(|o| o.record.number == e.record.number && o.record.seq > e.record.seq);
    let bad = |e: &&Entry| matches!(e.status, Status::Rejected | Status::AcceptedWithErrors | Status::NeedsReview);
    journal.entries.iter().filter(bad).filter(|e| !superseded(e)).map(describe).collect()
}

/// A made-up invoice without a customer, all the way to the AEAT's test service.
fn rehearse(home: &Path) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let now = unix()?;
    let today = verifactu_core::Stamp::new(now, config.zone.into()).date().iso();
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
    let seq = seal::alta(&mut open(home, Env::Test)?, &config, request, now)?.record.seq;
    let sent = flush(home, Env::Test, true)?;
    let journal = open(home, Env::Test)?;
    Ok(json!({ "record": journal.entries.get(seq).map(describe), "flush": sent }))
}

fn info(home: &Path) -> Result<Value, Fail> {
    let config = Config::load(home)?;
    let declared = Producer::load()?.missing().is_empty();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"), "issuer": config.issuer,
        "live": config.live.is_some() && declared, "wentLive": config.live, "certificateChosen": config.certificate.is_some(),
    }))
}

fn doctor(home: &Path) -> Result<Value, Fail> {
    let config = match Config::load(home) {
        Ok(config) => config,
        Err(e) if e.code == "not_set_up" => {
            return Ok(json!({ "ready": { "test": false, "production": false }, "missing": ["setup"] }));
        }
        Err(e) => return Err(e),
    };
    let mut missing: Vec<String> = Vec::new();
    let certificate = match client(&config, Env::Test) {
        Ok((_, summary)) => Some(summary),
        Err(e) => {
            missing.push(format!("certificate: {}", e.message));
            None
        }
    };
    let test = certificate.is_some();
    let clock = Aeat::new(Env::Test, None).clock_ahead(unix()?);
    // One minute is the margin of art. 7.f of Orden HAC/1177/2024.
    if let Ok(Some(ahead)) = clock
        && ahead.unsigned_abs() > 60
    {
        missing.push(format!("clock: el reloj de este equipo difiere {ahead} s del de la AEAT"));
    }
    missing.extend(go_live_blockers(home, &config)?);
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"), "issuer": config.issuer, "certificate": certificate,
        "aeatReachable": clock.is_ok(), "clockAheadSeconds": clock.ok().flatten(), "live": config.live,
        "ready": { "test": test, "production": test && missing.is_empty() }, "missing": missing,
    }))
}

/// What stands between this installation and the real service.
fn go_live_blockers(home: &Path, config: &Config) -> Result<Vec<String>, Fail> {
    let mut missing: Vec<String> = Producer::load()?.missing().into_iter().map(|f| format!("declaration.{f}")).collect();
    let tests = open(home, Env::Test)?;
    let version = format!("<sf:Version>{}</sf:Version>", env!("CARGO_PKG_VERSION"));
    if !tests.entries.iter().any(|e| e.status == Status::Accepted && e.record.xml.contains(&version)) {
        missing.push("test: ningún registro de esta versión aceptado por el entorno de pruebas de la AEAT".to_owned());
    }
    if config.live.is_none() {
        missing.push("go-live: la persona aún no ha aceptado".to_owned());
    }
    Ok(missing)
}

fn go_live(home: &Path, accepted: bool) -> Result<Value, Fail> {
    let mut config = Config::load(home)?;
    let blockers: Vec<_> = go_live_blockers(home, &config)?.into_iter().filter(|b| !b.starts_with("go-live")).collect();
    if !blockers.is_empty() {
        return Err(Fail::new(Class::Setup, "not_ready", blockers.join("; ")));
    }
    if !accepted {
        let text = "desde la primera factura real, el sistema se usa al menos hasta el 31 de diciembre (art. 16.5 RD 1007/2023 y art. 17.2 Orden HAC/1177/2024): repita con --accept";
        return Err(Fail::new(Class::Setup, "not_accepted", text));
    }
    config.live = Some(env!("CARGO_PKG_VERSION").to_owned());
    config.save(home)?;
    Ok(json!({ "live": config.live }))
}

fn run(args: &[&str]) -> Result<Value, Fail> {
    let env = |name: &str| match name {
        "test" => Ok(Env::Test),
        "production" => Ok(Env::Production),
        _ => Err(Fail::new(Class::InvalidInput, "environment", "«test» o «production»")),
    };
    let home = home()?;
    match args {
        ["setup"] => setup(&home),
        ["cert", path] => choose_certificate(&home, path),
        ["doctor"] => doctor(&home),
        ["info"] => info(&home),
        ["rehearse"] => rehearse(&home),
        ["seal", "--check"] => {
            let (request, config): (input::SealRequest, _) = (read_input()?, Config::load(&home)?);
            let journal = open_to_seal(&home, request.environment, &config)?;
            seal::check(&journal, &config, request, unix()?).map(|()| json!({ "valid": true }))
        }
        ["seal"] => {
            let (request, config): (input::SealRequest, _) = (read_input()?, Config::load(&home)?);
            sealed(&seal::alta(&mut open_to_seal(&home, request.environment, &config)?, &config, request, unix()?)?)
        }
        ["cancel"] => {
            let (request, config): (input::CancelRequest, _) = (read_input()?, Config::load(&home)?);
            sealed(&seal::cancel(&mut open_to_seal(&home, request.environment, &config)?, &config, request, unix()?)?)
        }
        ["flush", name] => flush(&home, env(name)?, false),
        ["flush", name, "--wait"] => flush(&home, env(name)?, true),
        ["status", name] => {
            let journal = open(&home, env(name)?)?;
            Ok(json!({ "records": journal.entries.iter().map(describe).collect::<Vec<_>>(), "problems": problems(&journal) }))
        }
        ["verify", name] => {
            let journal = open(&home, env(name)?)?;
            let problems = seal::verify(&journal);
            Ok(json!({ "records": journal.entries.len(), "valid": problems.is_empty(), "problems": problems }))
        }
        ["go-live"] => go_live(&home, false),
        ["go-live", "--accept"] => go_live(&home, true),
        ["declaration"] => {
            let producer = Producer::load()?;
            Ok(json!({ "valid": producer.missing().is_empty(), "missing": producer.missing(), "text": producer.text() }))
        }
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
    let (value, code) = match run(&args) {
        Ok(value) => (json!({ "contract": 1, "ok": true, "result": value }), ExitCode::SUCCESS),
        Err(e) => (json!({ "contract": 1, "ok": false, "error": e }), ExitCode::FAILURE),
    };
    println!("{value}");
    code
}
