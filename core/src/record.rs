use crate::vat;
use crate::xml::Xml;
use crate::{AltaFields, CancelFields, Cents, Country, Date, Hash, Invalid, Link, Nif, Rate, SeriesNumber, Stamp, Text};

/// What identifies an invoice for the AEAT.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvoiceId {
    /// Who issues it.
    pub issuer: Nif,
    /// Series and number.
    pub number: SeriesNumber,
    /// Date of issue.
    pub date: Date,
}

/// An identification other than a Spanish tax id in force in the census (list L7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdKind {
    /// 02: VAT number of another member state.
    Vat,
    /// 03: passport.
    Passport,
    /// 04: official identification of the country of residence.
    National,
    /// 05: certificate of residence.
    Residence,
    /// 06: another document.
    Other,
    /// 07: a Spanish tax id that is not in the census («no censado»).
    Unregistered,
}

/// How a customer is identified.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields are plain")]
pub enum PartyId {
    /// A Spanish tax id.
    Nif(Nif),
    /// Another identification.
    Foreign { country: Country, kind: IdKind, id: Text<20> },
}

/// A customer.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields are plain")]
pub struct Party {
    pub name: Text<120>,
    pub id: PartyId,
}

/// Special regime of a line (list L8A): the ones that this module supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regime {
    /// 01: general.
    General,
    /// 02: export.
    Export,
}

/// Why an operation is not subject to IVA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoSubject {
    /// N1: arts. 7, 14 and others.
    Law,
    /// N2: the place-of-supply rules put it outside Spain.
    Place,
}

/// Why an operation is exempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exemption {
    /// E1: art. 20.
    Art20,
    /// E2: art. 21, exports.
    Art21,
    /// E3: art. 22.
    Art22,
    /// E4: arts. 23 and 24.
    Art23And24,
    /// E5: art. 25, goods sent to another member state.
    Art25,
    /// E6: others.
    Other,
}

/// How IVA treats a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields are plain")]
pub enum Tax {
    /// S1.
    Charged { rate: Rate, tax: Cents },
    /// S2: the customer accounts for the tax.
    Reverse,
    /// N1 or N2.
    NotSubject(NoSubject),
    /// E1 to E6.
    Exempt(Exemption),
}

/// The lines of an invoice that share a treatment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields are plain")]
pub struct Line {
    pub regime: Regime,
    pub base: Cents,
    pub tax: Tax,
}

/// Reason for a corrective invoice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectifyCode {
    /// Art. 80, sections 1, 2 and 6, and errors founded in law.
    R1,
    /// Art. 80.3.
    R2,
    /// Art. 80.4.
    R3,
    /// Others.
    R4,
    /// Simplified invoices.
    R5,
}

/// How a corrective invoice corrects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields are plain")]
pub enum Rectified {
    /// I: its amounts are the differences.
    ByDifference,
    /// S: its amounts replace these.
    BySubstitution { base: Cents, tax: Cents },
}

/// Type of invoice (list L2).
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the fields are plain")]
pub enum Kind {
    /// F1: complete.
    Complete,
    /// F2: simplified, or without the customer's identification.
    Simplified,
    /// R1 to R5.
    Corrective { code: RectifyCode, how: Rectified, of: Vec<InvoiceId> },
}

/// Which earlier record of the same invoice this one corrects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Correction {
    /// The first record of the invoice.
    None,
    /// The AEAT holds the invoice, with or without errors.
    OfAccepted,
    /// The AEAT rejected the first record, so it does not hold the invoice.
    OfRejected,
    /// The AEAT holds the invoice and rejected a later correction.
    OfRejectedCorrection,
}

/// What the caller states about an invoice, before the checks between fields.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "the fields are plain")]
pub struct AltaParts {
    pub id: InvoiceId,
    pub issuer_name: Text<120>,
    pub kind: Kind,
    pub operation_date: Option<Date>,
    pub description: Text<500>,
    pub recipient: Option<Party>,
    pub lines: Vec<Line>,
}

/// An invoice that satisfies the rules of the AEAT that do not need its databases.
#[derive(Clone, Debug)]
pub struct Alta {
    parts: AltaParts,
    tax: Cents,
    total: Cents,
}

const FIRST_DATE: Date = Date::from_days(20_024); // 2024-10-28

/// The customer is identified as the AEAT takes it, and is not the issuer.
fn identifies(party: &Party, issuer: &Nif, on: Date) -> Result<(), Invalid> {
    let fail = |field, reason: &str| Err(Invalid::new(field, reason));
    if let PartyId::Foreign { country, kind, .. } = &party.id
        && country.as_str() == "ES"
        && !matches!(kind, IdKind::Passport | IdKind::Unregistered)
    {
        return fail("recipient", "con país ES solo se admite pasaporte, «no censado» o NIF (error 1126 de la AEAT)");
    }
    if let PartyId::Foreign { country, kind: IdKind::Unregistered, .. } = &party.id
        && country.as_str() != "ES"
    {
        return fail("recipient", "«no censado» solo con país ES (error 1126 de la AEAT)");
    }
    if let PartyId::Foreign { kind: IdKind::Unregistered, id, .. } = &party.id
        && !Nif::new(id.as_str()).is_ok_and(|nif| nif.is_person())
    {
        return fail("recipient", "«no censado» lleva el NIF de una persona física (errores 1131 y 1290 de la AEAT)");
    }
    if let PartyId::Foreign { country, kind: IdKind::Vat, id } = &party.id
        && !vat::fits(country.as_str(), id.as_str(), on)
    {
        let reason = "el NIF-IVA es el código de un Estado miembro (EL para Grecia; para el Reino Unido, GB si la \
                      operación es anterior a 2021 y XI, de Irlanda del Norte, desde febrero de 2021) y las cifras o letras \
                      mayúsculas que ese país usa, y va con su país (errores 1122, 1222, 1254 y 1255 de la AEAT). Otro \
                      identificador es «national» u «other»";
        return fail("recipient", reason);
    }
    if matches!(&party.id, PartyId::Nif(nif) if nif == issuer) {
        return fail("recipient", "el destinatario no puede ser el propio emisor (error 1193 de la AEAT)");
    }
    Ok(())
}

impl Alta {
    /// Checks the rules between fields (AEAT, «Validaciones y errores» v1.2.2, section 3.1.3) and adds up the totals.
    pub fn new(parts: AltaParts) -> Result<Self, Invalid> {
        let fail = |field, reason: &str| Err(Invalid::new(field, reason));
        let simplified = matches!(parts.kind, Kind::Simplified | Kind::Corrective { code: RectifyCode::R5, .. });
        if parts.id.date < FIRST_DATE {
            return fail("issueDate", "anterior al 28-10-2024");
        }
        if parts.operation_date.is_some_and(|d| d > parts.id.date) {
            return fail("operationDate", "posterior a la fecha de expedición");
        }
        match &parts.recipient {
            Some(_) if simplified => return fail("recipient", "una factura simplificada (F2, R5) no lleva destinatario"),
            None if !simplified => return fail("recipient", "la factura completa necesita destinatario"),
            _ => {}
        }
        if let Some(party) = &parts.recipient {
            identifies(party, &parts.id.issuer, parts.operation_date.unwrap_or(parts.id.date))?;
        }
        if let Kind::Corrective { code, of, .. } = &parts.kind {
            let foreign = match &parts.recipient {
                Some(Party { id: PartyId::Foreign { kind, .. }, .. }) => Some(*kind),
                _ => None,
            };
            let foreign = foreign.filter(|kind| *kind != IdKind::Unregistered);
            if *code == RectifyCode::R3 && foreign.is_some() {
                return fail(
                    "recipient",
                    "en una R3 el destinatario se identifica con NIF o «no censado» (error 1191 de la AEAT)",
                );
            }
            if *code == RectifyCode::R2 && foreign.is_some_and(|kind| kind != IdKind::Vat) {
                let reason = "en una R2 el destinatario se identifica con NIF, «no censado» o NIF-IVA (error 1192 de la AEAT)";
                return fail("recipient", reason);
            }
            // A corrective invoice is a new one that states which earlier one it corrects.
            if of.iter().any(|other| other.issuer == parts.id.issuer && other.number == parts.id.number) {
                return fail("rectifies", "una factura no se rectifica a sí misma (art. 15.4 RD 1619/2012)");
            }
            if of.iter().any(|other| other.date > parts.id.date) {
                return fail(
                    "rectifies",
                    "la factura rectificada no puede ser posterior a la rectificativa (art. 15.4 RD 1619/2012)",
                );
            }
        }
        if !(1..=12).contains(&parts.lines.len()) {
            return fail("lines", "entre 1 y 12 líneas de desglose");
        }
        let foreign = matches!(&parts.recipient, Some(Party { id: PartyId::Foreign { .. }, .. }));
        let by_difference = matches!(&parts.kind, Kind::Corrective { how: Rectified::ByDifference, .. });
        let bad_debt = matches!(&parts.kind, Kind::Corrective { code: RectifyCode::R2 | RectifyCode::R3, .. });
        for line in &parts.lines {
            match (line.regime, line.tax) {
                (Regime::Export, Tax::Exempt(_)) => {}
                (Regime::Export, _) => return fail("lines", "el régimen 02 solo admite operaciones exentas"),
                (Regime::General, Tax::Exempt(Exemption::Art21 | Exemption::Art22)) => {
                    return fail("lines", "E2 y E3 no van con el régimen 01");
                }
                (_, Tax::Reverse) if simplified => return fail("lines", "S2 no cabe en una factura simplificada"),
                (_, Tax::Exempt(Exemption::Art25)) if simplified => {
                    let reason = "una entrega intracomunitaria no admite factura simplificada (art. 4.4.a RD 1619/2012)";
                    return fail("lines", reason);
                }
                (_, Tax::Exempt(Exemption::Art25)) if !foreign => {
                    return fail("lines", "E5 necesita un destinatario con identificación extranjera");
                }
                (_, Tax::Charged { rate, tax }) if !by_difference && !bad_debt && !rate.matches(line.base, tax) => {
                    return fail("lines", "la cuota no corresponde a la base y el tipo");
                }
                _ => {}
            }
        }
        let tax = Cents::sum(parts.lines.iter().map(Line::quota))?;
        let total = Cents::sum(parts.lines.iter().map(|l| l.base).chain([tax]))?;
        if parts.kind == Kind::Simplified && total.get() > 301_000 {
            return fail("lines", "una factura simplificada no pasa de 3.000 euros");
        }
        if total.get().unsigned_abs() >= 10_000_000_000 {
            return fail("lines", "este programa no admite importes desde 100 millones de euros");
        }
        Ok(Self { parts, tax, total })
    }

    /// Sum of the tax of the lines.
    pub const fn tax(&self) -> Cents {
        self.tax
    }

    /// Bases plus tax.
    pub const fn total(&self) -> Cents {
        self.total
    }

    /// What identifies the invoice.
    pub const fn id(&self) -> &InvoiceId {
        &self.parts.id
    }
}

impl Line {
    fn quota(&self) -> Cents {
        match self.tax {
            Tax::Charged { tax, .. } => tax,
            _ => Cents::default(),
        }
    }

    fn write(&self, x: &mut Xml) {
        x.leaf("Impuesto", "01");
        x.leaf("ClaveRegimen", if self.regime == Regime::General { "01" } else { "02" });
        let (field, code) = match self.tax {
            Tax::Charged { .. } => ("CalificacionOperacion", "S1"),
            Tax::Reverse => ("CalificacionOperacion", "S2"),
            Tax::NotSubject(NoSubject::Law) => ("CalificacionOperacion", "N1"),
            Tax::NotSubject(NoSubject::Place) => ("CalificacionOperacion", "N2"),
            Tax::Exempt(e) => ("OperacionExenta", e.code()),
        };
        x.leaf(field, code);
        let charged = match self.tax {
            Tax::Charged { rate, tax } => Some((rate, tax)),
            Tax::Reverse => Some((Rate::Zero, Cents::default())),
            _ => None,
        };
        if let Some((rate, _)) = charged {
            x.leaf("TipoImpositivo", rate.as_str());
        }
        x.leaf("BaseImponibleOimporteNoSujeto", &self.base.to_string());
        if let Some((_, tax)) = charged {
            x.leaf("CuotaRepercutida", &tax.to_string());
        }
    }
}

impl Exemption {
    const fn code(self) -> &'static str {
        match self {
            Self::Art20 => "E1",
            Self::Art21 => "E2",
            Self::Art22 => "E3",
            Self::Art23And24 => "E4",
            Self::Art25 => "E5",
            Self::Other => "E6",
        }
    }
}

impl Kind {
    const fn code(&self) -> &'static str {
        match self {
            Self::Complete => "F1",
            Self::Simplified => "F2",
            Self::Corrective { code, .. } => match code {
                RectifyCode::R1 => "R1",
                RectifyCode::R2 => "R2",
                RectifyCode::R3 => "R3",
                RectifyCode::R4 => "R4",
                RectifyCode::R5 => "R5",
            },
        }
    }
}

/// The billing system that generates the record. It works only as VERI\*FACTU and for one taxpayer.
#[derive(Clone, Debug)]
#[allow(missing_docs, reason = "the fields are plain")]
pub struct Software {
    pub producer: Text<120>,
    pub producer_nif: Nif,
    pub name: Text<30>,
    pub id: Text<2>,
    pub version: Text<50>,
    pub installation: Text<100>,
}

/// State of the invoice at the AEAT when it is cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prior {
    /// The AEAT holds it.
    Held,
    /// The AEAT does not hold it: its record was rejected.
    NotHeld,
}

/// Whether an earlier cancellation of the same invoice was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs, reason = "the names say it")]
pub enum Rejected {
    No,
    Yes,
}

/// A finished record. Its XML and its digest never change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    /// What the next record states about this one.
    pub link: Link,
    /// `RegistroAlta` or `RegistroAnulacion`, with the prefix `sf` still to be declared by the message.
    pub xml: String,
}

/// Seals the record that registers an invoice.
pub fn seal(
    alta: &Alta,
    correction: Correction,
    software: &Software,
    previous: Option<&Link>,
    reference: &Text<60>,
    at: Stamp,
) -> Sealed {
    let (parts, date, at) = (&alta.parts, alta.parts.id.date.to_string(), at.to_string());
    let (tax, total) = (alta.tax.to_string(), alta.total.to_string());
    let hash = AltaFields {
        issuer: parts.id.issuer.as_str(),
        number: parts.id.number.as_str(),
        date: &date,
        kind: parts.kind.code(),
        tax: &tax,
        total: &total,
        previous: previous.map_or("", |l| l.hash.as_str()),
        at: &at,
    }
    .hash();
    let mut x = Xml::default();
    x.node("RegistroAlta", |x| {
        x.leaf("IDVersion", "1.0");
        x.node("IDFactura", |x| write_id(x, &parts.id, ""));
        x.leaf("RefExterna", reference.as_str());
        x.leaf("NombreRazonEmisor", parts.issuer_name.as_str());
        let flags = match correction {
            Correction::None => None,
            Correction::OfAccepted => Some("N"),
            Correction::OfRejected => Some("X"),
            Correction::OfRejectedCorrection => Some("S"),
        };
        if let Some(rejected) = flags {
            x.leaf("Subsanacion", "S");
            x.leaf("RechazoPrevio", rejected);
        }
        x.leaf("TipoFactura", parts.kind.code());
        if let Kind::Corrective { how, of, .. } = &parts.kind {
            write_rectified(x, *how, of);
        }
        if let Some(d) = parts.operation_date.filter(|d| *d != parts.id.date) {
            x.leaf("FechaOperacion", &d.to_string());
        }
        x.leaf("DescripcionOperacion", parts.description.as_str());
        if let Some(p) = &parts.recipient {
            x.node("Destinatarios", |x| x.node("IDDestinatario", |x| write_party(x, p)));
        }
        x.node("Desglose", |x| {
            for line in &parts.lines {
                x.node("DetalleDesglose", |x| line.write(x));
            }
        });
        x.leaf("CuotaTotal", &tax);
        x.leaf("ImporteTotal", &total);
        write_end(x, software, previous, &at, &hash);
    });
    Sealed { link: link(&parts.id, hash), xml: x.finish() }
}

/// Seals the record that cancels an invoice issued by mistake.
pub fn seal_cancellation(
    id: &InvoiceId,
    (prior, rejected): (Prior, Rejected),
    software: &Software,
    previous: Option<&Link>,
    reference: &Text<60>,
    at: Stamp,
) -> Sealed {
    let (date, at) = (id.date.to_string(), at.to_string());
    let hash = CancelFields {
        issuer: id.issuer.as_str(),
        number: id.number.as_str(),
        date: &date,
        previous: previous.map_or("", |l| l.hash.as_str()),
        at: &at,
    }
    .hash();
    let mut x = Xml::default();
    x.node("RegistroAnulacion", |x| {
        x.leaf("IDVersion", "1.0");
        x.node("IDFactura", |x| write_id(x, id, "Anulada"));
        x.leaf("RefExterna", reference.as_str());
        if prior == Prior::NotHeld {
            x.leaf("SinRegistroPrevio", "S");
        }
        if rejected == Rejected::Yes {
            x.leaf("RechazoPrevio", "S");
        }
        write_end(x, software, previous, &at, &hash);
    });
    Sealed { link: link(id, hash), xml: x.finish() }
}

fn link(id: &InvoiceId, hash: Hash) -> Link {
    Link { issuer: id.issuer.clone(), number: id.number.clone(), date: id.date, hash }
}

fn write_id(x: &mut Xml, id: &InvoiceId, suffix: &str) {
    x.leaf(&format!("IDEmisorFactura{suffix}"), id.issuer.as_str());
    x.leaf(&format!("NumSerieFactura{suffix}"), id.number.as_str());
    x.leaf(&format!("FechaExpedicionFactura{suffix}"), &id.date.to_string());
}

fn write_rectified(x: &mut Xml, how: Rectified, of: &[InvoiceId]) {
    x.leaf("TipoRectificativa", if how == Rectified::ByDifference { "I" } else { "S" });
    if !of.is_empty() {
        x.node("FacturasRectificadas", |x| {
            for id in of {
                x.node("IDFacturaRectificada", |x| write_id(x, id, ""));
            }
        });
    }
    if let Rectified::BySubstitution { base, tax } = how {
        x.node("ImporteRectificacion", |x| {
            x.leaf("BaseRectificada", &base.to_string());
            x.leaf("CuotaRectificada", &tax.to_string());
        });
    }
}

fn write_party(x: &mut Xml, party: &Party) {
    x.leaf("NombreRazon", party.name.as_str());
    match &party.id {
        PartyId::Nif(nif) => x.leaf("NIF", nif.as_str()),
        PartyId::Foreign { country, kind, id } => x.node("IDOtro", |x| {
            // A VAT number says its country itself, and the AEAT does not ask for it (error 1122 when the two differ, as
            // for Greece, which writes EL, and Northern Ireland, XI).
            if *kind != IdKind::Vat || id.as_str().starts_with(country.as_str()) {
                x.leaf("CodigoPais", country.as_str());
            }
            let code = match kind {
                IdKind::Vat => "02",
                IdKind::Passport => "03",
                IdKind::National => "04",
                IdKind::Residence => "05",
                IdKind::Other => "06",
                IdKind::Unregistered => "07",
            };
            x.leaf("IDType", code);
            x.leaf("ID", id.as_str());
        }),
    }
}

fn write_end(x: &mut Xml, software: &Software, previous: Option<&Link>, at: &str, hash: &Hash) {
    x.node("Encadenamiento", |x| match previous {
        None => x.leaf("PrimerRegistro", "S"),
        Some(link) => x.node("RegistroAnterior", |x| {
            let id = InvoiceId { issuer: link.issuer.clone(), number: link.number.clone(), date: link.date };
            write_id(x, &id, "");
            x.leaf("Huella", link.hash.as_str());
        }),
    });
    x.node("SistemaInformatico", |x| {
        x.leaf("NombreRazon", software.producer.as_str());
        x.leaf("NIF", software.producer_nif.as_str());
        x.leaf("NombreSistemaInformatico", software.name.as_str());
        x.leaf("IdSistemaInformatico", software.id.as_str());
        x.leaf("Version", software.version.as_str());
        x.leaf("NumeroInstalacion", software.installation.as_str());
        x.leaf("TipoUsoPosibleSoloVerifactu", "S");
        x.leaf("TipoUsoPosibleMultiOT", "N");
        x.leaf("IndicadorMultiplesOT", "N");
    });
    x.leaf("FechaHoraHusoGenRegistro", at);
    x.leaf("TipoHuella", "01");
    x.leaf("Huella", hash.as_str());
}
