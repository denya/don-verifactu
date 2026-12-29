//! The taxpayer's certificate. It is read where it lies, for the length of one connection, and never copied.
use std::fs;
use std::io::IsTerminal as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use base64ct::{Base64, Encoding as _};
use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use pem_rfc7468::LineEnding;
use serde::{Deserialize, Serialize};
use ureq::tls::{Certificate, ClientCert, PrivateKey};
use x509_parser::prelude::{FromDer as _, X509Certificate};

use crate::config::write;
use crate::fail::{Class, Fail};
use crate::{keystore, system, window};

/// Days before the end from which `doctor` and `cert` say that the certificate is about to expire. A choice of this program.
const SOON: i64 = 60;
/// Subject attributes that carry a tax id: serialNumber and organizationIdentifier.
const TAX_ID_OIDS: [&str; 2] = ["2.5.4.5", "2.5.4.97"];

/// What can be told about a certificate without its key.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    /// Tax ids of the holder and of the entity that it represents.
    pub(crate) tax_ids: Vec<String>,
    pub(crate) expires: i64,
}

impl Summary {
    /// Refuses a certificate whose last day has passed.
    pub(crate) fn in_date(&self, now: i64) -> Result<(), Fail> {
        if self.expires < now {
            let message = "el certificado ha caducado: la persona lo renueva (o pide otro) y lo elige con «verifactu cert»";
            return Err(fail("expired", message));
        }
        Ok(())
    }

    /// What to say while there is still time.
    pub(crate) fn warning(&self, now: i64) -> Option<String> {
        let days = self.expires.saturating_sub(now) / 86_400;
        (self.expires >= now && days < SOON).then(|| {
            format!("el certificado caduca en {days} días: la persona tiene que renovarlo y elegir el nuevo con «verifactu cert»")
        })
    }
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
    present(path)?;
    unpack(&fs::read(check_place(path)?)?, password)
}

/// The chosen file is still where it was.
pub(crate) fn present(path: &Path) -> Result<(), Fail> {
    if path.is_file() {
        return Ok(());
    }
    let message = format!(
        "{}: el fichero ya no está (se ha movido o borrado). La persona lo vuelve a elegir con «verifactu cert»",
        path.display()
    );
    Err(fail("not_found", message))
}

fn unpack(bytes: &[u8], password: &str) -> Result<(ClientCert, Summary), Fail> {
    let store = KeyStore::from_pkcs12(bytes, password, Pkcs12ImportPolicy::Strict)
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

/// Typed by the person during this run, on a system that keeps nothing.
static TYPED: OnceLock<String> = OnceLock::new();

/// Where the password is found the next time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kept {
    /// The person's own command gives it.
    Command,
    /// The keychain of this system.
    Keychain,
    /// Nowhere: the person types it each time that it is needed.
    AskedEachTime,
}

/// Asks for the file in the system's own window.
pub(crate) fn pick() -> Result<PathBuf, Fail> {
    window::pick_file("Certificado para VERI*FACTU (.p12 o .pfx)")?
        .ok_or_else(|| window::no_window("pase la ruta del fichero: «verifactu cert <fichero>»"))
}

/// Gets the password from the person, checks it against the file and keeps it.
pub(crate) fn choose(path: &Path, account: &str) -> Result<(Summary, Kept), Fail> {
    if std::env::var_os(COMMAND).is_some() {
        return open(path, &recall(path, account)?).map(|(_, summary)| (summary, Kept::Command));
    }
    let password = ask_password(path)?;
    let (_, summary) = open(path, &password)?;
    if keystore::store(account, &password) {
        return Ok((summary, Kept::Keychain));
    }
    if cfg!(any(target_os = "macos", windows)) {
        return Err(fail("keychain", "el llavero del sistema no ha guardado la contraseña"));
    }
    Ok((summary, Kept::AskedEachTime))
}

/// Asks the person for the password. Whoever runs this program, an assistant included, never sees it.
fn ask_password(path: &Path) -> Result<String, Fail> {
    if std::io::stdin().is_terminal() && window::may_use_terminal() {
        return Ok(rpassword::prompt_password("Contraseña del certificado: ")?);
    }
    let prompt = format!(
        "Contraseña del certificado para VERI*FACTU:\n{}\n\nLa escribe usted aquí; el asistente no la ve.",
        path.display()
    );
    window::password(&prompt)?.ok_or_else(|| {
        fail("no_terminal", "ejecute este comando en un terminal para escribir la contraseña (o instale zenity o kdialog)")
    })
}

/// The password, when it can be had without asking anybody.
pub(crate) fn known(account: &str) -> Result<Option<String>, Fail> {
    if let Ok(command) = std::env::var(COMMAND) {
        let out = system::shell(&command)?;
        let text = String::from_utf8(out.stdout).map_err(|e| fail("keychain", e.to_string()))?;
        return Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()));
    }
    Ok(TYPED.get().cloned().or_else(|| keystore::load(account)))
}

/// The password: from the person's command or the keychain; on a system that keeps nothing, from the person.
pub(crate) fn recall(path: &Path, account: &str) -> Result<String, Fail> {
    if let Some(password) = known(account)? {
        return Ok(password);
    }
    if cfg!(any(target_os = "macos", windows)) {
        let message = "la contraseña del certificado no está en el llavero del sistema: repita «verifactu cert»";
        return Err(fail("no_password", message));
    }
    let password = ask_password(path)?;
    Ok(TYPED.get_or_init(|| password).clone())
}

/// What can be said of the chosen file without asking anybody: from the file when the password can be had, and otherwise, on
/// a system that keeps none, from what `cert` saw.
pub(crate) fn look(home: &Path, path: &Path, account: &str) -> Result<Summary, Fail> {
    present(path)?;
    if let Some(password) = known(account)? {
        return open(path, &password).map(|(_, summary)| summary);
    }
    let seen = if cfg!(any(target_os = "macos", windows)) { None } else { noted(home, path) };
    seen.ok_or_else(|| fail("no_password", "falta la contraseña del certificado: repita «verifactu cert»"))
}

/// What `cert` last saw of the chosen file, so that `doctor` can speak of it without the password.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Noted {
    path: PathBuf,
    summary: Summary,
}

pub(crate) fn note(home: &Path, path: &Path, summary: &Summary) -> Result<(), Fail> {
    let summary = Summary { tax_ids: summary.tax_ids.clone(), expires: summary.expires };
    write(home, "certificate.json", &serde_json::to_vec_pretty(&Noted { path: path.to_owned(), summary })?)
}

fn noted(home: &Path, path: &Path) -> Option<Summary> {
    let noted: Noted = serde_json::from_slice(&fs::read(home.join("certificate.json")).ok()?).ok()?;
    (noted.path == path).then_some(noted.summary)
}

/// A certificate that the platform hands over as a secret, on a machine without the person's keychain: a cloud machine. It
/// is off unless `VERIFACTU_CERTIFICATE_FROM_ENV` says `test`, serves the test service only, and is never written anywhere.
const FROM_ENV: &str = "VERIFACTU_CERTIFICATE_FROM_ENV";
const ENV_BASE64: &str = "VERIFACTU_CERTIFICATE_P12_BASE64";
const ENV_FILE: &str = "VERIFACTU_CERTIFICATE_FILE";
const ENV_PASSWORD: &str = "VERIFACTU_CERTIFICATE_PASSWORD";

/// What goes with every answer that used such a certificate, or could.
pub(crate) const ENV_WARNING: &str = "El certificado se toma de una variable de entorno de esta máquina. Quien tenga ese \
    fichero y su contraseña puede actuar en nombre de la persona ante la AEAT y otras administraciones, no solo enviar \
    facturas, y cualquier programa de esta máquina, el asistente incluido, puede leerlos. Solo sirve para el entorno de \
    pruebas. Retire el secreto al terminar.";

pub(crate) fn from_env_asked() -> Result<bool, Fail> {
    match std::env::var(FROM_ENV) {
        Ok(said) if said == "test" => Ok(true),
        Ok(said) if !said.is_empty() => {
            Err(fail("env_certificate", format!("«{FROM_ENV}» solo admite «test»: el certificado de una variable no abre otro")))
        }
        _ => Ok(false),
    }
}

/// The certificate from the environment, when it was asked for.
pub(crate) fn from_env() -> Result<Option<(ClientCert, Summary)>, Fail> {
    if !from_env_asked()? {
        return Ok(None);
    }
    let password = std::env::var(ENV_PASSWORD).map_err(|_| fail("env_certificate", format!("falta «{ENV_PASSWORD}»")))?;
    let bytes = match (std::env::var(ENV_BASE64), std::env::var_os(ENV_FILE)) {
        (Ok(text), None) => {
            let text: String = text.split_ascii_whitespace().collect();
            Base64::decode_vec(&text).map_err(|_| fail("env_certificate", format!("«{ENV_BASE64}» no es base64")))?
        }
        (Err(_), Some(path)) => fs::read(check_place(Path::new(&path))?)?,
        _ => return Err(fail("env_certificate", format!("defina una de «{ENV_BASE64}» o «{ENV_FILE}»"))),
    };
    unpack(&bytes, &password).map(Some)
}
