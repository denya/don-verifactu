//! The producer's declaración responsable (art. 13 RD 1007/2023, art. 15 Orden HAC/1177/2024).
//!
//! It comes from one of two places, in this order: the release, when `declarations/producer.json` is complete for this version,
//! or else what a person signed on this computer with `verifactu declare`. The latter stays in the home folder, outside any
//! repository, one file per version (art. 13.3 asks to keep them all).
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use verifactu_core::{Nif, Stamp, Text};

use crate::config::{keep_yes_only_for, write};
use crate::fail::{Class, Fail};
use crate::journal::sha256;
use crate::system;

const RELEASE: &str = include_str!("../../declarations/producer.json");
const TEMPLATE: &str = include_str!("../../declarations/template.txt");
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What a person has to know before signing.
const ANSWERS: &str = "Firmar esta declaración le hace productor de este sistema informático: responde de que cumple la ley (art. 201 bis de la Ley General Tributaria).";
const FAQ: &str = "La AEAT dice que la declara quien programa el código o integra partes de otro software, sea o no de código abierto, y que un desarrollo propio para uso propio lo certifica quien lo desarrolla: https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu/preguntas-frecuentes/certificacion-sistemas-informaticos-declaracion-responsable.html";
const KEPT: &str = "No hay firma electrónica, registro ni envío: la declaración se guarda en este equipo, se muestra con «verifactu declaration» y se entrega a la AEAT o al cliente cuando la pidan (art. 13 RD 1007/2023).";
/// For a person who only installs a release, whom the AEAT's answers do not reach. It says what the text says and no more,
/// warns, and does not forbid.
const UNSETTLED: &str = "Usted dice que instala la versión publicada sin modificarla ni integrarla en un sistema propio. La declaración que firmaría le nombra como persona productora del sistema (1.h) y en ella hace constar que el sistema cumple la ley (1.k). Las preguntas frecuentes de la AEAT no resuelven si en ese caso le corresponde firmarla ni qué efectos tiene que la firme. La decisión es suya.";

/// How the signer stands to the software. The declaration states it, so it is theirs to say and is never guessed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Role {
    /// Wrote or modified it.
    Author,
    /// Builds it into a system of their own.
    Integrator,
    /// Installs the release unchanged.
    Installer,
}

impl Role {
    /// What the declaration says of them (1.d).
    fn sentence(self) -> &'static str {
        match self {
            Self::Author => {
                "Quien suscribe esta declaración ha programado o modificado este software y responde de su funcionamiento."
            }
            Self::Integrator => {
                "Quien suscribe esta declaración integra estos componentes en un sistema informático propio y responde del funcionamiento del conjunto."
            }
            Self::Installer => {
                "Quien suscribe esta declaración instala y usa la versión publicada de este software, sin haberlo programado, modificado ni integrado en un sistema propio."
            }
        }
    }
}

/// `declarations/producer.json`, compiled into the program.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Release {
    producer: Option<String>,
    nif: Option<String>,
    address: Option<String>,
    contact: Option<String>,
    system: String,
    id: String,
    signed_on: Option<String>,
    signed_version: Option<String>,
    place: Option<String>,
}

/// What the person says of themselves, as `verifactu declare` reads it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signer {
    /// Name and surnames, or the name of the company.
    pub(crate) name: String,
    pub(crate) nif: String,
    /// Full postal address.
    pub(crate) address: String,
    /// Town and country of signature: «Barcelona, España».
    pub(crate) place: String,
    /// `author`, `integrator` or `installer`.
    pub(crate) role: Role,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) contact: Option<String>,
}

/// A declaration signed here, as it is kept: with the very text that was accepted.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Stored {
    signer: Signer,
    signed_on: String,
    signed_version: String,
    text: String,
    /// SHA-256 of `text`.
    digest: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Source {
    Release,
    Local,
}

/// A declaration complete for this version: what the records name and what the program shows.
#[derive(Clone, Debug)]
pub(crate) struct Declaration {
    pub(crate) name: String,
    pub(crate) nif: String,
    pub(crate) text: String,
    /// SHA-256 of the text: going live is tied to it.
    pub(crate) digest: String,
    pub(crate) source: Source,
}

impl Release {
    pub(crate) fn load() -> Result<Self, Fail> {
        Ok(serde_json::from_str(RELEASE)?)
    }

    /// The name and the code of the system, which every record states.
    pub(crate) fn system(&self) -> (&str, &str) {
        (&self.system, &self.id)
    }

    /// What art. 15.1 of Orden HAC/1177/2024 asks for and the release does not have for this version.
    pub(crate) fn missing(&self) -> Vec<&'static str> {
        let fields = [
            ("producer", &self.producer),
            ("nif", &self.nif),
            ("address", &self.address),
            ("signedOn", &self.signed_on),
            ("place", &self.place),
        ];
        fields
            .into_iter()
            .filter_map(|(name, value)| value.as_deref().is_none_or(|v| v.trim().is_empty()).then_some(name))
            .chain((self.signed_version.as_deref() != Some(VERSION)).then_some("signedVersion"))
            .collect()
    }

    fn declaration(&self) -> Option<Declaration> {
        if !self.missing().is_empty() {
            return None;
        }
        let (name, nif) = (self.producer.clone()?, self.nif.clone()?);
        let signer = Signer {
            name: name.clone(),
            nif: nif.clone(),
            address: self.address.clone()?,
            place: self.place.clone()?,
            role: Role::Author,
            contact: self.contact.clone(),
        };
        let text = self.fill(VERSION, Some(&signer), self.signed_on.as_deref());
        Some(Declaration { name, nif, digest: sha256(text.as_bytes()), text, source: Source::Release })
    }

    /// The text with these data, or with the blanks of a draft. One pass over the template: what the signer wrote is never
    /// read again, so a name with braces stays a name.
    fn fill(&self, version: &str, signer: Option<&Signer>, signed_on: Option<&str>) -> String {
        let or = |value: Option<&str>| value.unwrap_or("[PENDIENTE]").to_owned();
        let values = [
            ("system", self.system.clone()),
            ("id", self.id.clone()),
            ("version", version.to_owned()),
            ("producer", or(signer.map(|s| s.name.as_str()))),
            ("nif", or(signer.map(|s| s.nif.as_str()))),
            ("address", or(signer.map(|s| s.address.as_str()))),
            ("contact", signer.and_then(|s| s.contact.clone()).unwrap_or_else(|| "Ninguna".to_owned())),
            ("signedOn", or(signed_on)),
            ("place", or(signer.map(|s| s.place.as_str()))),
            ("repository", env!("CARGO_PKG_REPOSITORY").to_owned()),
            ("role", or(signer.map(|s| s.role.sentence()))),
        ];
        let mut pieces = TEMPLATE.split('{');
        let mut text = pieces.next().unwrap_or_default().to_owned();
        for piece in pieces {
            let field = piece
                .split_once('}')
                .and_then(|(key, after)| values.iter().find(|(name, _)| *name == key).map(|(_, value)| (value, after)));
            match field {
                Some((value, after)) => text.extend([value.as_str(), after]),
                None => text.extend(["{", piece]),
            }
        }
        text
    }

    /// The release's own, or else the one signed here.
    pub(crate) fn or_local(&self, home: &Path) -> Option<Declaration> {
        self.declaration().or_else(|| local(self, home))
    }
}

/// The declaration that counts on this computer for this version.
pub(crate) fn current(home: &Path) -> Result<Option<Declaration>, Fail> {
    Ok(Release::load()?.or_local(home))
}

/// A text that says that it is not signed.
pub(crate) fn draft() -> Result<String, Fail> {
    let text = Release::load()?.fill(VERSION, None, None);
    Ok(format!("BORRADOR SIN VALIDEZ: nadie ha firmado esta versión\n\n{text}"))
}

fn file_of(home: &Path) -> PathBuf {
    home.join("declarations").join(format!("{VERSION}.json"))
}

/// The one signed here, if it is whole and says today what this version would print from the same data. A file that was
/// emptied, edited or cut counts as none.
fn local(release: &Release, home: &Path) -> Option<Declaration> {
    let stored: Stored = serde_json::from_slice(&fs::read(file_of(home)).ok()?).ok()?;
    let Stored { signer, signed_on, signed_version, text, digest } = stored;
    let whole = signed_version == VERSION && signer.check().is_ok() && !signed_on.is_empty();
    let unchanged = text == release.fill(VERSION, Some(&signer), Some(&signed_on)) && digest == sha256(text.as_bytes());
    (whole && unchanged).then_some(Declaration { name: signer.name, nif: signer.nif, text, digest, source: Source::Local })
}

/// What somebody signed here for another version: with the same data they sign this one.
#[derive(Debug)]
pub(crate) struct Earlier {
    pub(crate) signer: Signer,
    pub(crate) version: String,
    signed_on: String,
    /// Whether this version declares the same, but for its number and the day.
    same: bool,
}

/// `0.10.2` comes after `0.9.0`.
fn order(version: &str) -> Vec<u32> {
    version.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// The whole and unchanged declaration of the latest other version, if there is one.
pub(crate) fn earlier(home: &Path) -> Result<Option<Earlier>, Fail> {
    let release = Release::load()?;
    let files = match fs::read_dir(home.join("declarations")) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let read = |path: PathBuf| -> Option<Earlier> {
        let Stored { signer, signed_on, signed_version: version, text, digest } =
            serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        let whole = version != VERSION && signer.check().is_ok() && digest == sha256(text.as_bytes());
        let same = text == release.fill(&version, Some(&signer), Some(&signed_on));
        whole.then_some(Earlier { signer, version, signed_on, same })
    };
    Ok(files.filter_map(|file| read(file.ok()?.path())).max_by_key(|e| order(&e.version)))
}

impl Earlier {
    /// What signing again means, for the one question after an update.
    pub(crate) fn question(&self) -> String {
        let signer = &self.signer;
        let text = if self.same {
            format!(
                "El texto es el que firmó el {} para la versión {}: cambian la versión y la fecha.",
                self.signed_on, self.version
            )
        } else {
            format!("El texto ha cambiado desde el de la versión {}: lo muestra «verifactu go-live».", self.version)
        };
        format!(
            "Firma de nuevo la declaración responsable: la ley pide una por versión (art. 13.2 RD 1007/2023).\n{} (NIF {})\n{}\n{}\n\n{}\n\n{text}",
            signer.name,
            signer.nif,
            signer.address,
            signer.place,
            signer.role.sentence()
        )
    }

    /// The text to be signed, when the person has not seen it yet.
    pub(crate) fn news(&self, now: i64) -> Result<Option<String>, Fail> {
        if self.same { Ok(None) } else { self.signer.text(now).map(Some) }
    }
}

impl Signer {
    fn check(&self) -> Result<(), Fail> {
        Text::<120>::new("name", &self.name)?;
        // Art. 15.1.i also admits another identification; this program does not.
        Nif::new(&self.nif)?;
        Text::<250>::new("address", &self.address)?;
        Text::<120>::new("place", &self.place)?;
        if let Some(contact) = &self.contact {
            Text::<250>::new("contact", contact)?;
        }
        // Art. 15.1.l: the town and the country, in this order.
        let parts: Vec<&str> = self.place.split(',').map(str::trim).collect();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
            let message = "localidad y país, en ese orden: «Barcelona, España» (art. 15.1.l Orden HAC/1177/2024)";
            return Err(Fail::new(Class::InvalidInput, "place", message));
        }
        Ok(())
    }

    /// What the person is asked before the program keeps their signature.
    pub(crate) fn question(&self) -> String {
        // What signing means is said only where the AEAT has said who signs.
        let meaning = if self.role == Role::Installer {
            UNSETTLED
        } else {
            "Quien firma es productor de este sistema informático y responde de que cumple la ley (art. 201 bis LGT)."
        };
        format!(
            "Firmar la declaración responsable\n\nFirma: {} (NIF {})\n{}\n{}\nVersión: {VERSION}\n\n{}\n\n{meaning} El texto \
             completo es el que muestra «verifactu declare».",
            self.name,
            self.nif,
            self.address,
            self.place,
            self.role.sentence()
        )
    }

    /// What they are told with the text, before any yes.
    pub(crate) fn warnings(&self) -> Vec<&'static str> {
        let meaning = if self.role == Role::Installer { UNSETTLED } else { ANSWERS };
        vec![meaning, FAQ, KEPT]
    }

    /// The declaration that this person would sign today.
    pub(crate) fn text(&self, now: i64) -> Result<String, Fail> {
        self.check()?;
        let release = Release::load()?;
        if release.declaration().is_some() {
            let message = "esta versión ya trae la declaración de su productor, que es la que vale";
            return Err(Fail::new(Class::Conflict, "release_declared", message));
        }
        Ok(release.fill(VERSION, Some(self), Some(&signing_day(now))))
    }
}

/// `DD-MM-AAAA`, in the official time of Spain.
fn signing_day(now: i64) -> String {
    Stamp::new(now).date().to_string()
}

/// Keeps what the person has accepted. Only their own yes calls this.
pub(crate) fn sign(home: &Path, signer: Signer, now: i64) -> Result<PathBuf, Fail> {
    let text = signer.text(now)?;
    let digest = sha256(text.as_bytes());
    let stored = Stored { signer, signed_on: signing_day(now), signed_version: VERSION.to_owned(), text, digest };
    let bytes = serde_json::to_vec_pretty(&stored)?;
    let dir = home.join("declarations");
    fs::create_dir_all(dir.join("kept"))?;
    system::sync_dir(home)?;
    system::sync_dir(&dir)?;
    keep(&dir.join("kept"), &bytes)?;
    // Before the new one counts: the yes to the real service was given under the old one.
    keep_yes_only_for(home, Some(&stored.digest))?;
    write(&dir, &format!("{VERSION}.json"), &bytes)?;
    Ok(file_of(home))
}

/// A declaration once accepted may be asked for (art. 13.3 RD 1007/2023): each one gets a file of its own, never written over.
fn keep(dir: &Path, bytes: &[u8]) -> Result<(), Fail> {
    let mut n = 0_u32;
    loop {
        n = n.saturating_add(1);
        match File::options().write(true).create_new(true).open(dir.join(format!("{VERSION}-{n:03}.json"))) {
            Ok(mut file) => {
                file.write_all(bytes)?;
                file.sync_all()?;
                return Ok(system::sync_dir(dir)?);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < u32::MAX => {}
            Err(e) => return Err(e.into()),
        }
    }
}

/// A release that its producer has signed for this version, made up for tests.
#[cfg(test)]
pub(crate) fn signed_release() -> Release {
    Release {
        producer: Some("PRODUCTORA DE PRUEBA".to_owned()),
        nif: Some("89890002E".to_owned()),
        address: Some("Calle Inventada 3, 28013 Madrid".to_owned()),
        contact: None,
        signed_on: Some("29-12-2026".to_owned()),
        signed_version: Some(VERSION.to_owned()),
        place: Some("Madrid, España".to_owned()),
        ..Release::load().unwrap_or_else(|_| unreachable!("the release file is read by the other tests"))
    }
}
