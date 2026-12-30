//! Settings of this installation.
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};
use verifactu_core::{Nif, Software, Text};

use crate::declaration::{self, Declaration, Release};
use crate::fail::{Class, Fail};
use crate::input::Env;
use crate::journal::{Journal, Status};
use crate::system;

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

/// A name that no other write uses, of this process or of another one that writes the same file at the same time.
pub(crate) fn own_name(name: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!("{name}.{}-{}.new", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Replaces a file of the installation: it is there whole or as it was.
pub(crate) fn write(home: &Path, name: &str, bytes: &[u8]) -> Result<(), Fail> {
    let next = home.join(own_name(name));
    let mut file = File::create(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(next, home.join(name))?;
    system::sync_dir(home)?;
    Ok(())
}

/// Forgets the person's yes to the real service unless it was given to this version and to the declaration of this digest.
/// Once either has changed, putting the old one back does not bring the yes back.
pub(crate) fn keep_yes_only_for(home: &Path, digest: Option<&str>) -> Result<(), Fail> {
    let file = home.join("go-live.json");
    let kept = match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice::<GoLive>(&bytes).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if kept.is_some_and(|k| k.version == env!("CARGO_PKG_VERSION") && digest == Some(k.declaration.as_str())) {
        return Ok(());
    }
    fs::remove_file(file)?;
    system::sync_dir(home)?;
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
    /// The folder that this was read from.
    #[serde(skip)]
    pub(crate) home: PathBuf,
}

/// What the person accepted when going live, apart from `config.json`, which an older version must still read.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GoLive {
    version: String,
    /// Digest of the declaration under which the person said yes.
    declaration: String,
}

impl Config {
    pub(crate) fn load(home: &Path) -> Result<Self, Fail> {
        match fs::read(home.join("config.json")) {
            Ok(bytes) => {
                let declared = declaration::current(home)?;
                Ok(Self { declared, home: home.to_owned(), ..serde_json::from_slice(&bytes)? })
            }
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

    /// Keeps the person's yes to the real service: to this version, under this declaration.
    pub(crate) fn accept_real_service(&mut self) -> Result<(), Fail> {
        let declared = self.declared.as_ref().ok_or_else(|| Fail::new(Class::Setup, "not_ready", "falta la declaración"))?;
        let accepted = GoLive { version: env!("CARGO_PKG_VERSION").to_owned(), declaration: declared.digest.clone() };
        write(&self.home, "go-live.json", &serde_json::to_vec_pretty(&accepted)?)?;
        self.live = Some(accepted.version);
        self.save(&self.home)
    }

    /// Ends for good a yes that was given to another version or another declaration than the ones seen now. Only under the
    /// lock of the real journal.
    pub(crate) fn forget_stale_yes(&self) -> Result<(), Fail> {
        keep_yes_only_for(&self.home, self.declared.as_ref().map(|d| d.digest.as_str()))
    }

    /// Whether the yes that is kept was given to this version and to the declaration that counts now.
    fn accepted(&self) -> bool {
        let kept = fs::read(self.home.join("go-live.json")).ok();
        let kept: Option<GoLive> = kept.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let declared = self.declared.as_ref().map(|d| d.digest.as_str());
        let version = env!("CARGO_PKG_VERSION");
        self.live.as_deref() == Some(version)
            && kept.is_some_and(|k| k.version == version && declared == Some(k.declaration.as_str()))
    }

    /// Whether the test service has itself accepted a record of this version. The word of a person is not a test.
    pub(crate) fn tested(&self) -> bool {
        let dir = self.home.join("test");
        let version = format!("<sf:Version>{}</sf:Version>", env!("CARGO_PKG_VERSION"));
        // Looking does not make the journal.
        dir.join("journal.jsonl").is_file()
            && Journal::open(&dir).is_ok_and(|journal| {
                journal.entries.iter().any(|e| e.status == Status::Accepted && !e.stated && e.record.xml.contains(&version))
            })
    }

    /// What stands between this installation and the real service, read anew from the disk.
    pub(crate) fn blockers(&self) -> Vec<String> {
        let mut missing = Vec::new();
        if self.declared.is_none() {
            missing.push("declaration: no hay una declaración responsable de esta versión firmada y sin cambios".to_owned());
        }
        if !self.tested() {
            missing.push("test: ningún registro de esta versión aceptado por el entorno de pruebas de la AEAT".to_owned());
        }
        if !self.accepted() {
            missing.push("go-live: la persona aún no ha aceptado con esta versión y esta declaración".to_owned());
        }
        missing
    }

    /// Whether the real service is open: nothing is missing, whatever was so before.
    pub(crate) fn is_live(&self) -> bool {
        self.blockers().is_empty()
    }

    /// Lets a new record through to the real service, or not. Tests are always open.
    pub(crate) fn admits(&self, env: Env) -> Result<(), Fail> {
        if env == Env::Test || self.is_live() {
            Ok(())
        } else {
            let message = if self.declared.is_none() && self.live.is_some() {
                "el programa se ha actualizado: «verifactu go-live --accept» pregunta una vez a la persona y se sigue facturando"
            } else {
                "el entorno real está cerrado: vea «verifactu doctor»"
            };
            Err(Fail::new(Class::Setup, "not_live", message))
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
