//! Settings of this installation.
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use verifactu_core::{Nif, Software, Text};

use crate::declaration::{self, Declaration, Release};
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
pub(crate) fn write(home: &Path, name: &str, bytes: &[u8]) -> Result<(), Fail> {
    let next = home.join(format!("{name}.new"));
    let mut file = File::create(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(next, home.join(name))?;
    File::open(home)?.sync_all()?;
    Ok(())
}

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
    /// The producer's declaration for this version, if somebody has signed one. It is not part of `config.json`.
    #[serde(skip)]
    pub(crate) declared: Option<Declaration>,
}

impl Config {
    pub(crate) fn load(home: &Path) -> Result<Self, Fail> {
        match fs::read(home.join("config.json")) {
            Ok(bytes) => Ok(Self { declared: declaration::current(home)?, ..serde_json::from_slice(&bytes)? }),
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

    /// Whether the person accepted to go live with this very version, and its producer's declaration is signed.
    pub(crate) fn is_live(&self) -> bool {
        self.live.as_deref() == Some(env!("CARGO_PKG_VERSION")) && self.declared.is_some()
    }

    /// Lets a new record through to the real service, or not. Tests are always open.
    pub(crate) fn admits(&self, env: Env) -> Result<(), Fail> {
        if env == Env::Test || self.is_live() {
            Ok(())
        } else {
            Err(Fail::new(Class::Setup, "not_live", "el entorno real está cerrado: vea «verifactu doctor»"))
        }
    }

    /// The block that identifies this system in every record.
    pub(crate) fn software(&self, env: Env) -> Result<Software, Fail> {
        let release = Release::load()?;
        let (system, id) = release.system();
        // The AEAT's test service needs some existing tax id. Until somebody has signed, its tests use the taxpayer's.
        let (name, nif) = match (&self.declared, env) {
            (Some(declared), _) => (declared.name.as_str(), declared.nif.as_str()),
            (None, Env::Test) => (self.issuer.name.as_str(), self.issuer.nif.as_str()),
            (None, Env::Production) => {
                return Err(Fail::new(Class::Setup, "producer_incomplete", "nadie ha firmado la declaración responsable"));
            }
        };
        let suffix = match env {
            Env::Test => "T",
            Env::Production => "P",
        };
        Ok(Software {
            producer: Text::new("producer", name)?,
            producer_nif: Nif::new(nif)?,
            name: Text::new("system", system)?,
            id: Text::new("systemId", id)?,
            version: Text::new("version", env!("CARGO_PKG_VERSION"))?,
            installation: Text::new("installation", &format!("{}-{suffix}", self.installation))?,
        })
    }
}
