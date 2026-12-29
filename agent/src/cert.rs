//! The taxpayer's certificate. It is read where it lies, for the length of one connection, and never copied.
use std::fs;
use std::io::{IsTerminal as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use pem_rfc7468::LineEnding;
use serde::Serialize;
use ureq::tls::{Certificate, ClientCert, PrivateKey};
use x509_parser::prelude::{FromDer as _, X509Certificate};

use crate::fail::{Class, Fail};

const SERVICE: &str = "verifactu";
/// Subject attributes that carry a tax id: serialNumber and organizationIdentifier.
const TAX_ID_OIDS: [&str; 2] = ["2.5.4.5", "2.5.4.97"];

/// What can be told about a certificate without its key.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    /// Tax ids of the holder and of the entity that it represents.
    pub(crate) tax_ids: Vec<String>,
    pub(crate) expires: i64,
}

fn fail(code: &'static str, message: impl Into<String>) -> Fail {
    Fail::new(Class::Certificate, code, message)
}

/// Where the certificate may lie: outside any vault of the books and outside any repository.
pub(crate) fn check_place(path: &Path) -> Result<PathBuf, Fail> {
    let real = path.canonicalize().map_err(|e| fail("not_found", format!("{}: {e}", path.display())))?;
    for dir in real.ancestors().skip(1) {
        let vault = dir.join("profile.json").exists() && dir.join("settings.json").exists();
        if vault || dir.join(".git").exists() {
            return Err(fail("inside_vault", format!("el certificado no puede estar dentro de {}", dir.display())));
        }
    }
    Ok(real)
}

/// Opens the file and checks that it holds a key with its certificate.
pub(crate) fn open(path: &Path, password: &str) -> Result<(ClientCert, Summary), Fail> {
    let real = check_place(path)?;
    let store = KeyStore::from_pkcs12(&fs::read(real)?, password, Pkcs12ImportPolicy::Strict)
        .map_err(|e| fail("cannot_open", format!("contraseña incorrecta o fichero dañado ({e})")))?;
    let (_, chain) = store.private_key_chain().ok_or_else(|| fail("no_key", "el fichero no contiene la clave privada"))?;
    let leaf = chain.certs().first().ok_or_else(|| fail("no_key", "el fichero no contiene el certificado"))?;
    let (_, parsed) = X509Certificate::from_der(leaf.as_der()).map_err(|e| fail("cannot_open", e.to_string()))?;
    let tax_ids = parsed
        .subject()
        .iter_attributes()
        .filter(|a| TAX_ID_OIDS.contains(&a.attr_type().to_id_string().as_str()))
        .filter_map(|a| a.as_str().ok())
        .map(|v| v.rsplit('-').next().unwrap_or(v).to_owned())
        .collect();
    let summary = Summary { tax_ids, expires: parsed.validity().not_after.timestamp() };
    let certs: Vec<_> = chain.certs().iter().map(|c| Certificate::from_der(c.as_der()).to_owned()).collect();
    // `ureq` names the kind of a DER key only through PEM.
    let pem = pem_rfc7468::encode_string("PRIVATE KEY", LineEnding::LF, chain.key().as_der())
        .map_err(|e| fail("cannot_open", e.to_string()))?;
    let key = PrivateKey::from_pem(pem.as_bytes()).map_err(|e| fail("cannot_open", e.to_string()))?;
    Ok((ClientCert::new_with_certs(&certs, key), summary))
}

/// The person's own way to give the password on a system without a keychain.
const COMMAND: &str = "VERIFACTU_PASSWORD_COMMAND";

/// Gets the password from the person, checks it against the file and keeps it.
pub(crate) fn choose(path: &Path, account: &str) -> Result<Summary, Fail> {
    if std::env::var_os(COMMAND).is_some() {
        return open(path, &recall(account)?).map(|(_, summary)| summary);
    }
    let password = ask_password()?;
    let (_, summary) = open(path, &password)?;
    remember(account, &password)?;
    Ok(summary)
}

/// Asks the person for the password. Whoever runs this program, an assistant included, never sees it.
fn ask_password() -> Result<String, Fail> {
    if std::io::stdin().is_terminal() {
        return Ok(rpassword::prompt_password("Contraseña del certificado: ")?);
    }
    if !cfg!(target_os = "macos") {
        return Err(fail("no_terminal", "ejecute este comando en un terminal para escribir la contraseña"));
    }
    let script = "text returned of (display dialog \"Contraseña del certificado para VERI*FACTU. \
                  Se guarda en el Llavero de este Mac; el asistente no la ve.\" default answer \"\" \
                  with hidden answer with title \"VERI*FACTU\")";
    let out = Command::new("/usr/bin/osascript").args(["-e", script]).stderr(Stdio::null()).output()?;
    if !out.status.success() {
        return Err(fail("cancelled", "no se ha escrito la contraseña"));
    }
    let answer = String::from_utf8(out.stdout).map_err(|e| fail("cannot_open", e.to_string()))?;
    Ok(answer.strip_suffix('\n').unwrap_or(&answer).to_owned())
}

/// Keeps the password in the keychain, as hexadecimal digits. It travels by standard input, never as an argument.
fn remember(account: &str, password: &str) -> Result<(), Fail> {
    if !cfg!(target_os = "macos") {
        return Err(fail("no_keychain", "este sistema no tiene un llavero compatible: exporte VERIFACTU_PASSWORD_COMMAND"));
    }
    let hex: String = password.bytes().flat_map(|b| [b >> 4, b & 15]).filter_map(|n| char::from_digit(n.into(), 16)).collect();
    let mut child =
        Command::new("/usr/bin/security").arg("-i").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        writeln!(stdin, "add-generic-password -U -s {SERVICE} -a {account} -w {hex}")?;
    }
    child.wait()?;
    if recall(account)? == password { Ok(()) } else { Err(fail("keychain", "el Llavero no ha guardado la contraseña")) }
}

/// Reads the password back: from the keychain, or from the command that the person configured on other systems.
pub(crate) fn recall(account: &str) -> Result<String, Fail> {
    if let Ok(command) = std::env::var(COMMAND) {
        let out = Command::new("/bin/sh").args(["-c", &command]).stderr(Stdio::null()).output()?;
        let text = String::from_utf8(out.stdout).map_err(|e| fail("keychain", e.to_string()))?;
        return Ok(text.strip_suffix('\n').unwrap_or(&text).to_owned());
    }
    let args = ["find-generic-password", "-s", SERVICE, "-a", account, "-w"];
    let out = Command::new("/usr/bin/security").args(args).stderr(Stdio::null()).output()?;
    let missing = || fail("no_password", "la contraseña del certificado no está en el Llavero: repita «verifactu cert»");
    let hex = String::from_utf8(out.stdout).ok().filter(|_| out.status.success()).ok_or_else(missing)?;
    let bytes: Option<Vec<u8>> = hex
        .trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| std::str::from_utf8(pair).ok().and_then(|p| u8::from_str_radix(p, 16).ok()))
        .collect();
    bytes.and_then(|b| String::from_utf8(b).ok()).ok_or_else(missing)
}
