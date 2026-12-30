//! What an invoice leaves next to its journal (the PDF and the image of its code) and the «document» that `issue` and `show`
//! hand to a program that draws the invoice itself.
use std::fs;
use std::path::{Path, PathBuf};

use qrcodegen::{QrCode, QrCodeEcc};
use serde_json::{Value, json};

use crate::config::write;
use crate::fail::{Class, Fail};
use crate::input::Env;
use crate::issue::Document;
use crate::journal::{Entry, sha256};
use crate::logo::Drawing;
use crate::system;
use crate::{content, logo, pdf, style};

/// Where the PDF of an invoice is.
pub(crate) fn file_of(home: &Path, env: Env, number: &str) -> PathBuf {
    crate::dir(home, env).join("invoices").join(format!("{}.pdf", system::file_name(number)))
}

fn failed(entry: &Entry, message: &str) -> Fail {
    let message = format!(
        "la factura {} está registrada; repita la misma petición para escribir sus ficheros: {message}",
        entry.record.number
    );
    Fail::new(Class::Store, "pdf_failed", message)
}

/// The note next to a PDF: the record that it prints and the digest of the file.
fn mark_of(entry: &Entry, pdf: &[u8]) -> String {
    format!("{} {}\n", entry.record.hash, sha256(pdf))
}

/// The PDF of an invoice, as the journal says it is. A file that this program wrote for this record stays as it was written,
/// whatever a later version would draw; a file of that name that says anything else is put aside.
pub(crate) fn pdf_file(home: &Path, env: Env, entry: &Entry, document: &Document) -> Result<PathBuf, Fail> {
    let path = file_of(home, env, &entry.record.number);
    let mark = path.with_extension("pdf.made");
    let as_made = fs::read(&path).is_ok_and(|held| fs::read_to_string(&mark).is_ok_and(|m| m == mark_of(entry, &held)));
    if as_made {
        return Ok(path);
    }
    let url = entry.record.qr_url.as_deref().unwrap_or_default();
    let looks = drawing(home, document).and_then(|logo| {
        let extra = document.style.as_ref().map(|s| style::loaded(home, s, &[])).transpose()?.unwrap_or_default();
        Ok((logo, extra))
    });
    let written = looks.and_then(|(logo, extra)| pdf::render(document, url, env, logo.as_ref(), &extra)).and_then(|bytes| {
        pdf::put(&path, &bytes)?;
        replace(&mark, mark_of(entry, &bytes).as_bytes())
    });
    written.map_err(|e| failed(entry, &e.message))?;
    Ok(path)
}

/// The logo that an invoice was printed with, from the copy that was kept of it.
fn drawing(home: &Path, document: &Document) -> Result<Option<Drawing>, Fail> {
    let Some(name) = document.style.as_ref().and_then(|s| s.logo.as_deref()) else {
        return Ok(None);
    };
    let file = style::logo_file(home, name);
    let bytes = fs::read(&file).map_err(|e| Fail::new(Class::Store, "logo", format!("falta «{}»: {e}", file.display())))?;
    Ok(Some(logo::read(&bytes)?.0))
}

/// Makes a file hold these bytes: it appears whole or not at all.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), Fail> {
    let lost = || Fail::new(Class::Store, "no_folder", "sin carpeta");
    let (dir, name) = (path.parent().ok_or_else(lost)?, path.file_name().and_then(|n| n.to_str()).ok_or_else(lost)?);
    if fs::read(path).is_ok_and(|held| held == bytes) {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    write(dir, name, bytes)
}

fn code_of(url: &str) -> Result<QrCode, Fail> {
    QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|e| Fail::new(Class::InvalidInput, "qr", e.to_string()))
}

/// The symbol alone, black on white, eight pixels to a module: the margin around it is left to whoever places it.
fn image(url: &str) -> Result<Vec<u8>, Fail> {
    const SCALE: i32 = 8;
    let code = code_of(url)?;
    let side = code.size().saturating_mul(SCALE);
    let pixels: Vec<u8> = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .map(|(x, y)| if code.get_module(x / SCALE, y / SCALE) { 0 } else { u8::MAX })
        .collect();
    let broken = |e: png::EncodingError| Fail::new(Class::Store, "qr_image", e.to_string());
    let side = u32::try_from(side).unwrap_or_default();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, side, side);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(broken)?;
    writer.write_image_data(&pixels).map_err(broken)?;
    writer.finish().map_err(broken)?;
    Ok(bytes)
}

/// Everything that the invoice says, as data: what the journal keeps of it, every string of the paper in the order of
/// reading, and the code as text and as an image file.
pub(crate) fn handed(home: &Path, env: Env, entry: &Entry, document: &Document) -> Result<Value, Fail> {
    let url = entry.record.qr_url.as_deref().unwrap_or_default();
    let image_file = file_of(home, env, &entry.record.number).with_extension("qr.png");
    image(url).and_then(|bytes| replace(&image_file, &bytes)).map_err(|e| failed(entry, &e.message))?;
    let mut told = serde_json::to_value(document)?;
    let mut printed = serde_json::to_value(content::of(document, url, env))?;
    let code = crate::qr(url)?;
    if let Some(logo) = printed.get_mut("logo").filter(|logo| !logo.is_null()) {
        *logo = json!(style::logo_file(home, logo.as_str().unwrap_or_default()));
    }
    if let (Some(into), Some(code)) = (printed.get_mut("qr").and_then(Value::as_object_mut), code.as_object()) {
        into.extend(code.clone());
        into.insert("png".to_owned(), json!(image_file));
    }
    if let (Some(told), Value::Object(printed)) = (told.as_object_mut(), printed) {
        // What was chosen of its look is there as it is printed: «logo», «accent», «payment» and the seller's «contact».
        told.remove("style");
        told.extend(printed);
    }
    Ok(told)
}
