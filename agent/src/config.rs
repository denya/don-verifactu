//! Settings of this installation and the producer's declaration.
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use verifactu_core::{Nif, Software, Text};

use crate::fail::{Class, Fail};
use crate::input::Env;

/// What only the printed invoice needs. Apart from `config.json`, which an older version of the program must still read.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Printed {
    address: String,
}

/// The issuer's address, when the person has given it.
pub(crate) fn address(home: &Path) -> Result<Option<String>, Fail> {
    match fs::read(home.join("issuer.json")) {
        Ok(bytes) => Ok(Some(serde_json::from_slice::<Printed>(&bytes)?.address)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub(crate) fn save_address(home: &Path, address: &str) -> Result<(), Fail> {
    write(home, "issuer.json", &serde_json::to_vec_pretty(&Printed { address: address.to_owned() })?)
}

/// Replaces a file of the installation: it is there whole or as it was.
fn write(home: &Path, name: &str, bytes: &[u8]) -> Result<(), Fail> {
    let next = home.join(format!("{name}.new"));
    let mut file = File::create(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(next, home.join(name))?;
    File::open(home)?.sync_all()?;
    Ok(())
}

const PRODUCER: &str = include_str!("../../declarations/producer.json");
const TEMPLATE: &str = include_str!("../../declarations/template.txt");

/// The taxpayer whose invoices this installation records.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Issuer {
    pub(crate) nif: String,
    pub(crate) name: String,
}

/// `config.json`. It holds no secret: the certificate is a path, its password lives in the keychain of the system.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Config {
    pub(crate) issuer: Issuer,
    /// Never reused: a new set-up takes a new one.
    pub(crate) installation: String,
    pub(crate) certificate: Option<PathBuf>,
    /// Version of this program with which the person accepted to go live.
    pub(crate) live: Option<String>,
}

impl Config {
    pub(crate) fn load(home: &Path) -> Result<Self, Fail> {
        match fs::read(home.join("config.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(Fail::new(Class::Setup, "not_set_up", "ejecute primero «verifactu setup»"))
            }
            Err(e) => Err(e.into()),
        }
    }

    pub(crate) fn save(&self, home: &Path) -> Result<(), Fail> {
        fs::create_dir_all(home)?;
        // The journals name the taxpayer's customers: nobody else on this computer reads them.
        #[cfg(unix)]
        fs::set_permissions(home, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        write(home, "config.json", &serde_json::to_vec_pretty(self)?)
    }

    /// Whether the person accepted to go live with this very version, and the producer signed for it.
    pub(crate) fn is_live(&self) -> Result<bool, Fail> {
        Ok(self.live.as_deref() == Some(env!("CARGO_PKG_VERSION")) && Producer::load()?.missing().is_empty())
    }

    /// Lets a new record through to the real service, or not. Tests are always open.
    pub(crate) fn admits(&self, env: Env) -> Result<(), Fail> {
        if env == Env::Test || self.is_live()? {
            Ok(())
        } else {
            Err(Fail::new(Class::Setup, "not_live", "el entorno real está cerrado: vea «verifactu doctor»"))
        }
    }

    /// The block that identifies this system in every record.
    pub(crate) fn software(&self, env: Env) -> Result<Software, Fail> {
        let p = Producer::load()?;
        // The AEAT's test service needs some existing tax id. Until the producer has one, its tests use the taxpayer's.
        let (name, nif) = match (&p.nif, env) {
            (Some(nif), _) => (p.name.as_str(), nif.as_str()),
            (None, Env::Test) => (self.issuer.name.as_str(), self.issuer.nif.as_str()),
            (None, Env::Production) => {
                return Err(Fail::new(
                    Class::Setup,
                    "producer_incomplete",
                    "la declaración responsable no tiene el NIF del productor",
                ));
            }
        };
        let suffix = match env {
            Env::Test => "T",
            Env::Production => "P",
        };
        Ok(Software {
            producer: Text::new("producer", name)?,
            producer_nif: Nif::new(nif)?,
            name: Text::new("system", &p.system)?,
            id: Text::new("systemId", &p.id)?,
            version: Text::new("version", env!("CARGO_PKG_VERSION"))?,
            installation: Text::new("installation", &format!("{}-{suffix}", self.installation))?,
        })
    }
}

/// `declarations/producer.json`, compiled into the program: each release carries its own declaration.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Producer {
    #[serde(rename = "producer")]
    name: String,
    nif: Option<String>,
    address: Option<String>,
    contact: Option<String>,
    system: String,
    id: String,
    signed_on: Option<String>,
    signed_version: Option<String>,
    place: Option<String>,
}

impl Producer {
    pub(crate) fn load() -> Result<Self, Fail> {
        Ok(serde_json::from_str(PRODUCER)?)
    }

    /// What art. 15.1 of Orden HAC/1177/2024 asks for and is not there yet.
    pub(crate) fn missing(&self) -> Vec<&'static str> {
        [("nif", &self.nif), ("address", &self.address), ("signedOn", &self.signed_on), ("place", &self.place)]
            .into_iter()
            .filter_map(|(name, value)| value.as_deref().is_none_or(|v| v.trim().is_empty()).then_some(name))
            .chain((self.signed_version.as_deref() != Some(env!("CARGO_PKG_VERSION"))).then_some("signedVersion"))
            .collect()
    }

    /// The declaration, or a draft that says that it is one.
    pub(crate) fn text(&self) -> String {
        let or = |v: &Option<String>| v.clone().unwrap_or_else(|| "[PENDIENTE]".to_owned());
        let body = [
            ("{system}", self.system.clone()),
            ("{id}", self.id.clone()),
            ("{version}", env!("CARGO_PKG_VERSION").to_owned()),
            ("{producer}", self.name.clone()),
            ("{nif}", or(&self.nif)),
            ("{address}", or(&self.address)),
            ("{contact}", self.contact.clone().unwrap_or_else(|| "Ninguna".to_owned())),
            ("{signedOn}", or(&self.signed_on)),
            ("{place}", or(&self.place)),
            ("{repository}", env!("CARGO_PKG_REPOSITORY").to_owned()),
        ]
        .into_iter()
        .fold(TEMPLATE.to_owned(), |text, (key, value)| text.replace(key, &value));
        if self.missing().is_empty() { body } else { format!("BORRADOR SIN VALIDEZ: faltan datos del productor\n\n{body}") }
    }
}
