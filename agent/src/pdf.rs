//! The invoice on paper: A4, one embedded family in two weights, the QR code at the top left of the first page.
//!
//! All places and sizes are whole tenths of a point, measured from the lower left corner. The page is scaled by 0.1 once, so
//! nothing here needs fractions. The same journal line always gives the same bytes.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Finish as _, Name, Pdf, Rect, Ref, Str, TextStr};
use qrcodegen::{QrCode, QrCodeEcc};
use read_fonts::{FontRef, TableProvider as _};

use crate::fail::{Class, Fail};
use crate::input::{Env, InvoiceType, Treatment};
use crate::issue::{Document, PrintItem, id_name};
use crate::journal::sha256;

/// Noto Sans, cut down to Latin, Greek and Cyrillic (`assets/OFL.txt`).
const REGULAR: &[u8] = include_bytes!("../assets/NotoSans-subset.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../assets/NotoSans-SemiBold-subset.ttf");

const WIDTH: i32 = 5953;
const HEIGHT: i32 = 8419;
const MARGIN: i32 = 500;
const RIGHT: i32 = WIDTH - MARGIN;
/// The watermark of a test invoice rises at 45 degrees.
const SLANT: f32 = std::f32::consts::FRAC_1_SQRT_2;
const BACK: f32 = -std::f32::consts::FRAC_1_SQRT_2;
/// Where the page ends for the text; the page number goes below.
const FOOT: i32 = 600;
/// Side of the QR code: about 36 mm. Art. 21 of Orden HAC/1177/2024 asks for 30 to 40.
const QR_SIDE: i32 = 1020;

const BLACK: [f32; 3] = [0.0, 0.0, 0.0];
const GREY: [f32; 3] = [0.4, 0.4, 0.4];
const LINE: [f32; 3] = [0.75, 0.75, 0.75];
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const RED: [f32; 3] = [0.75, 0.0, 0.0];
const PINK: [f32; 3] = [1.0, 0.91, 0.91];

fn broken(detail: impl Into<String>) -> Fail {
    Fail::new(Class::Store, "pdf_failed", detail)
}

fn face(data: &'static [u8]) -> Result<FontRef<'static>, Fail> {
    FontRef::new(data).map_err(|e| broken(e.to_string()))
}

/// The number of the glyph that draws a character. The embedded fonts have far fewer than 65 536.
fn glyph_of(font: &FontRef<'_>, c: char) -> Option<u16> {
    font.cmap().ok()?.map_codepoint(c).and_then(|g| u16::try_from(g.to_u32()).ok())
}

/// Whether both weights can draw it.
pub(crate) fn printable(c: char) -> bool {
    !c.is_control() && [REGULAR, SEMIBOLD].into_iter().all(|data| face(data).is_ok_and(|f| glyph_of(&f, c).is_some()))
}

/// A coordinate as the PDF library takes it. Everything on the page fits in 16 bits.
fn at(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(0))
}

/// `1.234,56 €`.
pub(crate) fn euros(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let whole = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len().saturating_sub(i)) % 3 == 0 {
            grouped.push('.');
        }
        grouped.push(c);
    }
    format!("{sign}{grouped},{:02} €", abs % 100)
}

/// `29/12/2026` from `2026-12-29`.
fn day(iso: &str) -> String {
    iso.split('-').rev().collect::<Vec<_>>().join("/")
}

/// `21 %` or `7,5 %` from basis points.
fn percent(bps: u32) -> String {
    let (whole, rest) = (bps / 100, bps % 100);
    if rest == 0 { format!("{whole} %") } else { format!("{whole},{} %", format!("{rest:02}").trim_end_matches('0')) }
}

#[derive(Clone, Copy)]
enum Weight {
    Regular,
    Bold,
}

struct Font {
    data: &'static [u8],
    face: FontRef<'static>,
    /// Font units in one em, for widths in thousandths.
    units: u32,
    /// The glyphs drawn, with the character of each, for the widths and for copying the text out.
    used: BTreeMap<u16, char>,
}

impl Font {
    fn new(data: &'static [u8]) -> Result<Self, Fail> {
        let face = face(data)?;
        let units = u32::from(face.head().map_err(|e| broken(e.to_string()))?.units_per_em()).max(1);
        Ok(Self { data, face, units, used: BTreeMap::new() })
    }

    fn glyph(&self, c: char) -> u16 {
        glyph_of(&self.face, c).unwrap_or_default()
    }

    fn encode(&mut self, text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for c in text.chars() {
            let glyph = self.glyph(c);
            self.used.entry(glyph).or_insert(c);
            bytes.extend_from_slice(&glyph.to_be_bytes());
        }
        bytes
    }

    /// Width of a glyph in thousandths of the size.
    fn advance(&self, glyph: u16) -> u16 {
        let advance = self.face.hmtx().ok().and_then(|t| t.advance(u32::from(glyph).into())).unwrap_or(0);
        u16::try_from(u32::from(advance).saturating_mul(1000).checked_div(self.units).unwrap_or(0)).unwrap_or(0)
    }
}

struct Sheet {
    regular: Font,
    bold: Font,
    pages: Vec<Content>,
    /// Where the next line goes.
    y: i32,
    test: bool,
}

impl Sheet {
    fn new(test: bool) -> Result<Self, Fail> {
        let mut sheet = Self { regular: Font::new(REGULAR)?, bold: Font::new(SEMIBOLD)?, pages: Vec::new(), y: 0, test };
        sheet.page();
        Ok(sheet)
    }

    fn page(&mut self) {
        let mut content = Content::new();
        content.transform([0.1, 0.0, 0.0, 0.1, 0.0, 0.0]);
        // The watermark is drawn first, so that all else lies over it. The empty «ActualText» keeps its letters out of
        // the text that a program copies from the page.
        if self.test {
            let glyphs = self.regular.encode("PRUEBA · SIN VALIDEZ");
            content.begin_marked_content_with_properties(Name(b"Span")).properties().actual_text(TextStr(""));
            content.set_fill_rgb(PINK[0], PINK[1], PINK[2]).begin_text().set_font(Name(b"F"), 500.0);
            content.set_text_matrix([SLANT, SLANT, BACK, SLANT, 1200.0, 1300.0]).show(Str(&glyphs)).end_text();
            content.end_marked_content();
        }
        self.pages.push(content);
        self.y = HEIGHT - MARGIN;
    }

    /// Moves down the page.
    fn down(&mut self, by: i32) {
        self.y = self.y.saturating_sub(by);
    }

    /// Starts a page when what comes next does not fit.
    fn need(&mut self, height: i32) {
        if self.y.saturating_sub(height) < FOOT {
            self.page();
        }
    }

    fn font(&self, weight: Weight) -> &Font {
        match weight {
            Weight::Regular => &self.regular,
            Weight::Bold => &self.bold,
        }
    }

    fn width(&self, weight: Weight, text: &str, size: i32) -> i32 {
        let font = self.font(weight);
        let thousandths = text.chars().fold(0_i32, |w, c| w.saturating_add(i32::from(font.advance(font.glyph(c)))));
        thousandths.saturating_mul(size) / 1000
    }

    fn draw(&mut self, weight: Weight, x: i32, y: i32, size: i32, color: [f32; 3], text: &str) {
        let (font, name) = match weight {
            Weight::Regular => (&mut self.regular, Name(b"F")),
            Weight::Bold => (&mut self.bold, Name(b"B")),
        };
        let glyphs = font.encode(text);
        if let Some(c) = self.pages.last_mut() {
            c.set_fill_rgb(color[0], color[1], color[2]).begin_text().set_font(name, at(size));
            c.next_line(at(x), at(y)).show(Str(&glyphs)).end_text();
        }
    }

    fn text(&mut self, x: i32, y: i32, size: i32, color: [f32; 3], text: &str) {
        self.draw(Weight::Regular, x, y, size, color, text);
    }

    fn right(&mut self, weight: Weight, x: i32, y: i32, size: i32, text: &str) {
        let width = self.width(weight, text, size);
        self.draw(weight, x.saturating_sub(width), y, size, BLACK, text);
    }

    /// Ends at `x` and starts no further left than `left`: what is too long for that is made smaller.
    fn fit(&mut self, weight: Weight, left: i32, x: i32, y: i32, size: i32, text: &str) {
        let (room, width) = (x.saturating_sub(left), self.width(weight, text, size));
        let size = if width > room { size.saturating_mul(room).checked_div(width).unwrap_or(size).max(1) } else { size };
        self.right(weight, x, y, size, text);
    }

    fn centre(&mut self, x: i32, y: i32, size: i32, color: [f32; 3], text: &str) {
        let width = self.width(Weight::Regular, text, size);
        self.text(x.saturating_sub(width / 2), y, size, color, text);
    }

    fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: [f32; 3]) {
        if let Some(c) = self.pages.last_mut() {
            c.set_fill_rgb(color[0], color[1], color[2]).rect(at(x), at(y), at(width), at(height)).fill_nonzero();
        }
    }

    /// Lines of at most `max`; a word longer than that is cut.
    fn wrap(&self, weight: Weight, text: &str, size: i32, max: i32) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let last = lines.last().cloned().unwrap_or_default();
            let joined = if last.is_empty() { word.to_owned() } else { format!("{last} {word}") };
            if self.width(weight, &joined, size) <= max {
                if let Some(line) = lines.last_mut() {
                    *line = joined;
                }
                continue;
            }
            let mut line = String::new();
            for c in word.chars() {
                line.push(c);
                if self.width(weight, &line, size) > max && line.chars().count() > 1 {
                    line.pop();
                    lines.push(line);
                    line = c.to_string();
                }
            }
            lines.push(line);
        }
        lines.retain(|l| !l.is_empty());
        lines
    }

    /// A paragraph under the last one.
    fn paragraph(&mut self, weight: Weight, x: i32, size: i32, color: [f32; 3], max: i32, text: &str) {
        for line in self.wrap(weight, text, size, max) {
            let leading = size.saturating_mul(14) / 10;
            self.need(leading);
            self.y = self.y.saturating_sub(leading);
            self.draw(weight, x, self.y, size, color, &line);
        }
    }

    /// The QR code with its two texts at the top left, where the AEAT's specification (v0.5.0, section 3) puts it when it
    /// is not in the middle. It gives back the lowest point taken.
    fn qr(&mut self, url: &str) -> Result<i32, Fail> {
        let code = QrCode::encode_text(url, QrCodeEcc::Medium).map_err(|e| broken(e.to_string()))?;
        let module = QR_SIDE.checked_div(code.size()).unwrap_or(1).max(1);
        let side = module.saturating_mul(code.size());
        let middle = MARGIN.saturating_add(side / 2);
        let label = HEIGHT - 400;
        self.centre(middle, label, 120, BLACK, "QR tributario:");
        // Six millimetres of white on every side.
        let top = label.saturating_sub(210);
        for y in 0..code.size() {
            for x in 0..code.size() {
                if code.get_module(x, y) {
                    let row = top.saturating_sub(y.saturating_add(1).saturating_mul(module));
                    self.rect(MARGIN.saturating_add(x.saturating_mul(module)), row, module, module, BLACK);
                }
            }
        }
        let below = top.saturating_sub(side).saturating_sub(260);
        self.centre(middle, below, 120, BLACK, "VERI*FACTU");
        Ok(below)
    }

    /// What the invoice is, its number and its dates, to the right of the code. It gives back the lowest point taken.
    fn heading(&mut self, document: &Document) -> i32 {
        const LEFT: i32 = MARGIN + QR_SIDE + 300;
        let invoice = &document.invoice;
        let number = format!("N.º {}", invoice.number);
        let mut y = HEIGHT - 400;
        self.right(Weight::Bold, RIGHT, y, 120, title(invoice.kind));
        for line in self.wrap(Weight::Bold, &number, 120, RIGHT - LEFT) {
            y = y.saturating_sub(170);
            self.right(Weight::Bold, RIGHT, y, 120, &line);
        }
        y = y.saturating_sub(200);
        self.right(Weight::Regular, RIGHT, y, 100, &format!("Fecha de expedición: {}", day(&invoice.issue_date)));
        if let Some(date) = invoice.operation_date.as_deref().filter(|d| *d != invoice.issue_date) {
            y = y.saturating_sub(140);
            self.right(Weight::Regular, RIGHT, y, 100, &format!("Fecha de la operación: {}", day(date)));
        }
        y
    }

    /// The file: every page with its number, and the font that they share.
    fn finish(mut self, title: &str) -> Result<Vec<u8>, Fail> {
        let count = self.pages.len();
        if count > 1 {
            let mut pages = std::mem::take(&mut self.pages);
            for (i, page) in pages.iter_mut().enumerate() {
                let footer = format!("{title} · página {} de {count}", i.saturating_add(1));
                self.pages.push(std::mem::replace(page, Content::new()));
                // The number in it may be long.
                self.fit(Weight::Regular, MARGIN, RIGHT, 300, 80, &footer);
                if let Some(done) = self.pages.pop() {
                    *page = done;
                }
            }
            self.pages = pages;
        }

        let mut pdf = Pdf::new();
        let (catalog, tree, info) = (Ref::new(1), Ref::new(2), Ref::new(3));
        let (regular, bold) = (Ref::new(4), Ref::new(9));
        let refs = |i: usize| {
            let first = i32::try_from(i.saturating_mul(2)).unwrap_or(0).saturating_add(14);
            (Ref::new(first), Ref::new(first.saturating_add(1)))
        };
        pdf.catalog(catalog).pages(tree).lang(TextStr("es"));
        pdf.document_info(info).title(TextStr(title)).producer(TextStr("verifactu"));
        let kids = i32::try_from(count).unwrap_or(0);
        pdf.pages(tree).kids((0..count).map(|i| refs(i).0)).count(kids);
        for (i, content) in std::mem::take(&mut self.pages).into_iter().enumerate() {
            let (page_ref, content_ref) = refs(i);
            let mut page = pdf.page(page_ref);
            page.media_box(Rect::new(0.0, 0.0, 595.3, 841.9)).parent(tree).contents(content_ref);
            page.resources().fonts().pair(Name(b"F"), regular).pair(Name(b"B"), bold);
            page.finish();
            pdf.stream(content_ref, &content.finish());
        }
        embed(&mut pdf, regular, Name(b"NotoSans"), &self.regular)?;
        embed(&mut pdf, bold, Name(b"NotoSans-SemiBold"), &self.bold)?;
        Ok(pdf.finish())
    }
}

/// One font of the file. It takes the object `font` and the four after it.
fn embed(pdf: &mut Pdf, font: Ref, base: Name<'_>, embedded: &Font) -> Result<(), Fail> {
    let after = |n: i32| Ref::new(font.get().saturating_add(n));
    let (descendant, descriptor, file, cmap) = (after(1), after(2), after(3), after(4));
    let system = SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"Identity"), supplement: 0 };
    pdf.type0_font(font).base_font(base).encoding_predefined(Name(b"Identity-H")).descendant_font(descendant).to_unicode(cmap);
    let mut cid = pdf.cid_font(descendant);
    cid.subtype(CidFontType::Type2).base_font(base).system_info(system).font_descriptor(descriptor);
    cid.cid_to_gid_map_predefined(Name(b"Identity"));
    let mut widths = cid.widths();
    for glyph in embedded.used.keys() {
        widths.consecutive(*glyph, [f32::from(embedded.advance(*glyph))]);
    }
    widths.finish();
    cid.finish();

    let head = embedded.face.head().map_err(|e| broken(e.to_string()))?;
    let hhea = embedded.face.hhea().map_err(|e| broken(e.to_string()))?;
    let cap_height = embedded.face.os2().ok().and_then(|t| t.s_cap_height()).unwrap_or(714);
    let corners = Rect::new(f32::from(head.x_min()), f32::from(head.y_min()), f32::from(head.x_max()), f32::from(head.y_max()));
    pdf.font_descriptor(descriptor)
        .name(base)
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(corners)
        .italic_angle(0.0)
        .ascent(f32::from(hhea.ascender().to_i16()))
        .descent(f32::from(hhea.descender().to_i16()))
        .cap_height(f32::from(cap_height))
        .stem_v(80.0)
        .font_file2(file);
    let length = i32::try_from(embedded.data.len()).map_err(|e| broken(e.to_string()))?;
    pdf.stream(file, embedded.data).pair(Name(b"Length1"), length);
    let mut map = UnicodeCmap::new(Name(b"Custom"), system);
    for (glyph, c) in &embedded.used {
        map.pair(*glyph, *c);
    }
    pdf.cmap(cmap, &map.finish());
    Ok(())
}

/// The mentions that art. 6.1.j and 6.1.m of RD 1619/2012 ask for.
fn mentions(document: &Document) -> Vec<&'static str> {
    const EU: &str = "AT BE BG CY CZ DE DK EE FI FR GR HR HU IE IT LT LU LV MT NL PL PT RO SE SI SK";
    let european_business =
        document.invoice.recipient.as_ref().and_then(|r| r.foreign.as_ref()).is_some_and(|f| {
            matches!(f.kind, crate::input::ForeignKind::Vat) && EU.split(' ').any(|country| country == f.country)
        });
    let mut said = Vec::new();
    for line in &document.invoice.lines {
        let mention = match line.treatment {
            Treatment::S1 => continue,
            Treatment::S2 => "Inversión del sujeto pasivo.",
            Treatment::N1 => "Operación no sujeta a IVA.",
            // The customer of another member state accounts for the tax there.
            Treatment::N2 if european_business => "Operación no sujeta a IVA en España. Inversión del sujeto pasivo.",
            Treatment::N2 => "Operación no sujeta a IVA en España por las reglas de localización.",
            Treatment::E1 => "Operación exenta de IVA (art. 20 de la Ley 37/1992).",
            Treatment::E2 => "Operación exenta de IVA (art. 21 de la Ley 37/1992).",
            Treatment::E3 => "Operación exenta de IVA (art. 22 de la Ley 37/1992).",
            Treatment::E4 => "Operación exenta de IVA (arts. 23 y 24 de la Ley 37/1992).",
            Treatment::E5 => "Operación exenta de IVA (art. 25 de la Ley 37/1992).",
            Treatment::E6 => "Operación exenta de IVA.",
        };
        if !said.contains(&mention) {
            said.push(mention);
        }
    }
    said
}

fn title(kind: InvoiceType) -> &'static str {
    match kind {
        InvoiceType::F1 => "FACTURA",
        InvoiceType::F2 => "FACTURA SIMPLIFICADA",
        InvoiceType::R5 => "FACTURA RECTIFICATIVA SIMPLIFICADA",
        InvoiceType::R1 | InvoiceType::R2 | InvoiceType::R3 | InvoiceType::R4 => "FACTURA RECTIFICATIVA",
    }
}

fn reason(kind: InvoiceType) -> &'static str {
    match kind {
        InvoiceType::R1 => "art. 80.Uno, Dos y Seis de la Ley 37/1992 o error fundado en derecho",
        InvoiceType::R2 => "art. 80.Tres de la Ley 37/1992",
        InvoiceType::R3 => "art. 80.Cuatro de la Ley 37/1992",
        InvoiceType::R4 => "otras causas",
        InvoiceType::R5 => "factura simplificada",
        InvoiceType::F1 | InvoiceType::F2 => "",
    }
}

/// Who issues and who receives, side by side. The first line of each is the name.
fn parties(sheet: &mut Sheet, document: &Document) {
    let invoice = &document.invoice;
    let top = sheet.y;
    let column = |sheet: &mut Sheet, x: i32, head: &str, name: &str, lines: &[Option<String>]| {
        sheet.y = top.saturating_sub(160);
        sheet.text(x, sheet.y, 80, GREY, head);
        sheet.paragraph(Weight::Bold, x, 100, BLACK, 2300, name);
        for line in lines.iter().flatten() {
            sheet.paragraph(Weight::Regular, x, 100, BLACK, 2300, line);
        }
        sheet.y
    };
    let seller = [Some(format!("NIF {}", document.seller_nif)), document.seller_address.clone()];
    let left = column(sheet, MARGIN, "EMISOR", &document.seller_name, &seller);
    let mut low = left;
    if let Some(r) = &invoice.recipient {
        let id = match (&r.nif, &r.foreign) {
            (Some(nif), _) => Some(format!("NIF {nif}")),
            // A Spanish tax id stays one, though the record identifies it apart.
            (None, Some(f)) if matches!(f.kind, crate::input::ForeignKind::Unregistered) => Some(format!("NIF {}", f.id)),
            (None, Some(f)) => Some(format!("{} {} ({})", id_name(f.kind), f.id, f.country)),
            (None, None) => None,
        };
        low = column(sheet, 3100, "CLIENTE", &r.name, &[id, document.customer_address.clone()]).min(left);
    }
    sheet.y = low.saturating_sub(300);
}

/// Where the columns of the table end. The amount has the widest one, about 70 points.
const QUANTITY: i32 = 3000;
const PRICE: i32 = 3720;
const DISCOUNT: i32 = 4200;
const TAX: i32 = 4690;
/// White between two columns.
const GAP: i32 = 60;
/// Where the quantity column may begin, and how wide that leaves the description.
const DESCRIBED: i32 = QUANTITY - 500;
const DESCRIPTION: i32 = DESCRIBED - MARGIN - GAP;

fn table_head(sheet: &mut Sheet) {
    let y = sheet.y;
    sheet.text(MARGIN, y, 80, GREY, "DESCRIPCIÓN");
    for (x, head) in [(QUANTITY, "CANT."), (PRICE, "PRECIO"), (DISCOUNT, "DTO."), (TAX, "IVA"), (RIGHT, "IMPORTE")] {
        let width = sheet.width(Weight::Regular, head, 80);
        sheet.text(x.saturating_sub(width), y, 80, GREY, head);
    }
    sheet.rect(MARGIN, y.saturating_sub(60), RIGHT - MARGIN, 5, LINE);
    sheet.y = y.saturating_sub(60);
}

fn row(sheet: &mut Sheet, item: &PrintItem) {
    let tax = match (item.treatment, item.rate_bps) {
        (_, Some(rate)) => percent(rate),
        (Treatment::S2, None) => "ISP".to_owned(),
        (Treatment::N1 | Treatment::N2, None) => "No suj.".to_owned(),
        _ => "Exento".to_owned(),
    };
    let lines = sheet.wrap(Weight::Regular, &item.description, 90, DESCRIPTION);
    let height = i32::try_from(lines.len()).unwrap_or(1).saturating_mul(130).saturating_add(60);
    if sheet.y.saturating_sub(height) < FOOT {
        sheet.page();
        sheet.down(100);
        table_head(sheet);
    }
    let first = sheet.y.saturating_sub(160);
    let cell = |sheet: &mut Sheet, after: i32, x: i32, text: &str| {
        sheet.fit(Weight::Regular, after.saturating_add(GAP), x, first, 90, text);
    };
    cell(sheet, DESCRIBED, QUANTITY, &item.quantity.replace('.', ","));
    cell(sheet, QUANTITY, PRICE, &euros(item.unit_price_cents));
    if item.discount_cents != 0 {
        cell(sheet, PRICE, DISCOUNT, &euros(item.discount_cents));
    }
    cell(sheet, DISCOUNT, TAX, &tax);
    cell(sheet, TAX, RIGHT, &euros(item.base_cents));
    sheet.down(30);
    for line in lines {
        sheet.down(130);
        sheet.text(MARGIN, sheet.y, 90, BLACK, &line);
    }
    sheet.down(30);
}

/// Bases and tax apart by treatment and rate (art. 6.2), the total, and what the customer withholds.
fn totals(sheet: &mut Sheet, document: &Document) {
    let sums = document.totals();
    let mut rows: Vec<(String, i64)> = Vec::new();
    for line in &document.invoice.lines {
        match (line.rate_bps, line.tax_cents) {
            (Some(rate), Some(tax)) => {
                rows.push((format!("Base imponible al {}", percent(rate)), line.base_cents));
                rows.push((format!("IVA {}", percent(rate)), tax));
            }
            _ => rows.push((
                match line.treatment {
                    Treatment::S2 => "Base con inversión del sujeto pasivo",
                    Treatment::N1 | Treatment::N2 => "Importe no sujeto",
                    _ => "Base exenta",
                }
                .to_owned(),
                line.base_cents,
            )),
        }
    }
    let count = i32::try_from(rows.len()).unwrap_or(0).saturating_add(4);
    sheet.need(count.saturating_mul(160));
    sheet.rect(MARGIN, sheet.y.saturating_sub(40), RIGHT - MARGIN, 5, LINE);
    sheet.down(100);
    let line = |sheet: &mut Sheet, weight: Weight, label: &str, cents: i64, size: i32| {
        // The labels end here; the amounts take the rest, enough for the largest one.
        const LABEL: i32 = 3800;
        sheet.down(size.saturating_mul(16) / 10);
        sheet.right(weight, LABEL, sheet.y, size, label);
        sheet.fit(weight, LABEL + GAP, RIGHT, sheet.y, size, &euros(cents));
    };
    // What is to be paid stands out: under a rule, in bold, and larger than the rest.
    let last = |sheet: &mut Sheet, label: &str, cents: i64| {
        sheet.down(80);
        sheet.rect(2400, sheet.y, RIGHT - 2400, 10, BLACK);
        sheet.down(20);
        line(sheet, Weight::Bold, label, cents, 120);
    };
    for (label, cents) in rows {
        line(sheet, Weight::Regular, &label, cents, 90);
    }
    if let Some(rate) = document.irpf_rate_bps {
        line(sheet, Weight::Regular, "Total factura", sums.total_cents, 100);
        let withheld = format!("Retención IRPF {}", percent(rate));
        line(sheet, Weight::Regular, &withheld, sums.irpf_cents.saturating_neg(), 90);
        last(sheet, "Total a pagar", sums.payable_cents);
    } else {
        last(sheet, "Total factura", sums.total_cents);
    }
    sheet.down(250);
}

/// The PDF of an invoice. `qr_url` is that of its record.
pub(crate) fn render(document: &Document, qr_url: &str, env: Env) -> Result<Vec<u8>, Fail> {
    let invoice = &document.invoice;
    let test = env == Env::Test;
    let mut sheet = Sheet::new(test)?;
    let code = sheet.qr(qr_url)?;
    sheet.y = sheet.heading(document).min(code).saturating_sub(150);
    if test {
        sheet.down(260);
        sheet.rect(MARGIN, sheet.y, RIGHT - MARGIN, 260, RED);
        sheet.centre(WIDTH / 2, sheet.y.saturating_add(85), 110, WHITE, "FACTURA DE PRUEBA — NO ES REAL — SIN VALIDEZ FISCAL");
    }
    sheet.down(150);
    parties(&mut sheet, document);
    table_head(&mut sheet);
    for item in &document.items {
        row(&mut sheet, item);
    }
    totals(&mut sheet, document);

    if let Some(rectifies) = &invoice.rectifies {
        for of in &rectifies.invoices {
            let said = format!("Rectifica la factura {}, de fecha {}.", of.number, day(&of.issue_date));
            sheet.paragraph(Weight::Regular, MARGIN, 100, BLACK, RIGHT - MARGIN, &said);
        }
        let cause = format!(
            "Rectificación por diferencias ({}). Los importes de esta factura se suman a los de la factura rectificada.",
            reason(invoice.kind)
        );
        sheet.paragraph(Weight::Regular, MARGIN, 100, BLACK, RIGHT - MARGIN, &cause);
    }
    if let Some(explanation) = &document.explanation {
        sheet.paragraph(Weight::Regular, MARGIN, 100, BLACK, RIGHT - MARGIN, explanation);
    }
    for mention in mentions(document) {
        sheet.paragraph(Weight::Regular, MARGIN, 100, BLACK, RIGHT - MARGIN, mention);
    }
    if !document.notes.is_empty() {
        sheet.down(100);
    }
    for note in &document.notes {
        sheet.paragraph(Weight::Regular, MARGIN, 90, BLACK, RIGHT - MARGIN, note);
    }
    sheet.finish(&format!("Factura {}", invoice.number))
}

/// Makes the file hold these bytes: it appears whole or not at all. What it held before, if anything else, is kept in
/// `replaced` under the digest of its content.
pub(crate) fn put(path: &Path, bytes: &[u8]) -> Result<(), Fail> {
    let dir = path.parent().ok_or_else(|| broken("sin carpeta"))?;
    fs::create_dir_all(dir)?;
    match fs::read(path) {
        Ok(old) if old == bytes => return Ok(()),
        Ok(old) => {
            let aside = dir.join("replaced");
            fs::create_dir_all(&aside)?;
            let name = path.file_stem().and_then(|n| n.to_str()).ok_or_else(|| broken("sin nombre"))?;
            let digest: String = sha256(&old).chars().take(12).collect();
            fs::rename(path, aside.join(format!("{name}~{digest}.pdf")))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let next = path.with_extension(format!("pdf.{}.tmp", std::process::id()));
    let mut file = File::create(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(next, path)?;
    crate::system::sync_dir(dir)?;
    Ok(())
}
