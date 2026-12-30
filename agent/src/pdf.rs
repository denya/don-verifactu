//! The invoice on paper: A4, one embedded family in two weights, the QR code at the top left of the first page. The layout
//! is that of `docs/design/invoice`, and the words are those of `content.rs`.
//!
//! All places and sizes are whole tenths of a point, `x` from the left and `y` from the top. The page is scaled by 0.1 once,
//! so nothing here needs fractions. The same content always gives the same bytes.
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::Path;

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content as Canvas, Filter, Finish as _, Name, Pdf, Rect, Ref, Str, TextStr};
use qrcodegen::{QrCode, QrCodeEcc};
use read_fonts::{FontRef, TableProvider as _};
use subsetter::GlyphRemapper;

use crate::config::own_name;
use crate::content::{Content, Party, Row, Sum, of};
use crate::fail::{Class, Fail};
use crate::fonts::{self, Fonts};
use crate::input::Env;
use crate::issue::Document;
use crate::journal::sha256;
use crate::logo::{self, Drawing, Step};

/// Noto Sans, cut down to Latin, Greek and Cyrillic (`assets/OFL.txt`).
const REGULAR: &[u8] = include_bytes!("../assets/NotoSans-subset.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../assets/NotoSans-SemiBold-subset.ttf");

const HEIGHT: i32 = 8419;
const LEFT: i32 = 460;
const RIGHT: i32 = 5490;
const WIDE: i32 = RIGHT - LEFT;
/// Where the page ends for the text; the foot of the page goes below.
const BOTTOM: i32 = 7720;
/// The QR code: 99 points, 34.9 mm (art. 21 of Orden HAC/1177/2024 asks for 30 to 40), and more than 6 mm of white around.
const CODE_X: i32 = 460;
const CODE_Y: i32 = 570;
const CODE_SIDE: i32 = 990;
/// Nothing of the invoice is set larger than the two texts by the code (AEAT, specification of the QR, section 3).
const LARGEST: i32 = 140;

type Colour = [f32; 3];
const BLACK: Colour = [0.0, 0.0, 0.0];
const WHITE: Colour = [1.0, 1.0, 1.0];
const INK: Colour = [0.0863, 0.1608, 0.1412];
const SECOND: Colour = [0.2824, 0.3686, 0.3490];
const RULE: Colour = [0.7882, 0.8471, 0.8314];
const RED: Colour = [0.7098, 0.0784, 0.1412];
const PINK: Colour = [0.9882, 0.9020, 0.9059];

fn broken(detail: impl Into<String>) -> Fail {
    Fail::new(Class::Store, "pdf_failed", detail)
}

fn face(data: &'static [u8]) -> Result<FontRef<'static>, Fail> {
    FontRef::new(data).map_err(|e| broken(e.to_string()))
}

/// The number of the glyph that draws a character. The embedded fonts have far fewer than 65 536.
pub(crate) fn glyph_of(font: &FontRef<'_>, c: char) -> Option<u16> {
    font.cmap().ok()?.map_codepoint(c).and_then(|g| u16::try_from(g.to_u32()).ok())
}

/// Whether both weights can draw it.
pub(crate) fn printable(c: char) -> bool {
    !c.is_control() && [REGULAR, SEMIBOLD].into_iter().all(|data| face(data).is_ok_and(|f| glyph_of(&f, c).is_some()))
}

/// A mark that sits on the letter before it: a line is never broken between the two.
fn mark(c: char) -> bool {
    matches!(u32::from(c), 0x300..=0x36F | 0x483..=0x489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// A coordinate as the PDF library takes it. Everything on the page fits in 16 bits.
fn at(value: i32) -> f32 {
    f32::from(i16::try_from(value).unwrap_or(0))
}

fn add(a: i32, b: i32) -> i32 {
    a.saturating_add(b)
}

fn less(a: i32, b: i32) -> i32 {
    a.saturating_sub(b)
}

fn times(a: i32, count: usize) -> i32 {
    a.saturating_mul(i32::try_from(count).unwrap_or(i32::MAX))
}

#[derive(Clone, Copy)]
enum Weight {
    Regular,
    Bold,
}

/// How a piece of text is set.
#[derive(Clone, Copy)]
struct Type {
    weight: Weight,
    size: i32,
    colour: Colour,
}

const fn regular(size: i32, colour: Colour) -> Type {
    Type { weight: Weight::Regular, size, colour }
}

const fn bold(size: i32, colour: Colour) -> Type {
    Type { weight: Weight::Bold, size, colour }
}

struct Font<'a> {
    data: &'a [u8],
    face: FontRef<'a>,
    /// Font units in one em, for widths in thousandths.
    units: u32,
    /// The glyphs drawn, by their code in the pages: the character of each, for copying the text out, and its width.
    used: BTreeMap<u16, (char, u16)>,
    /// A font of the person goes into the PDF cut down to what is drawn, its glyphs numbered anew.
    cut: Option<GlyphRemapper>,
}

impl<'a> Font<'a> {
    fn new(data: &'a [u8], cut: Option<GlyphRemapper>) -> Result<Self, Fail> {
        let face = FontRef::from_index(data, 0).map_err(|e| broken(e.to_string()))?;
        let units = u32::from(face.head().map_err(|e| broken(e.to_string()))?.units_per_em()).max(1);
        Ok(Self { data, face, units, used: BTreeMap::new(), cut })
    }

    fn glyph(&self, c: char) -> u16 {
        glyph_of(&self.face, c).unwrap_or_default()
    }

    fn encode(&mut self, text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for c in text.chars() {
            let (glyph, width) = (self.glyph(c), self.advance(c));
            let code = self.cut.as_mut().map_or(glyph, |cut| cut.remap(glyph));
            self.used.entry(code).or_insert((c, width));
            bytes.extend_from_slice(&code.to_be_bytes());
        }
        bytes
    }

    /// Width of a character in thousandths of the size.
    fn advance(&self, c: char) -> u16 {
        let glyph = u32::from(self.glyph(c));
        let advance = self.face.hmtx().ok().and_then(|t| t.advance(glyph.into())).unwrap_or(0);
        u16::try_from(u32::from(advance).saturating_mul(1000).checked_div(self.units).unwrap_or(0)).unwrap_or(0)
    }
}

/// The names of the fonts in the resources of a page: the two weights, then those of the person.
const NAMES: [&[u8]; 2 + fonts::MOST] = [b"F", b"B", b"X0", b"X1", b"X2"];

struct Sheet<'a> {
    content: &'a Content,
    /// Regular, semibold and then the fonts of the person for what those two do not have.
    fonts: Vec<Font<'a>>,
    pages: Vec<Canvas>,
    /// Where the page ends for the text: higher when the foot takes more than a line.
    bottom: i32,
    /// The colour of the headings, the rule over the table and the total.
    accent: Colour,
    logo: Option<&'a Drawing>,
}

impl<'a> Sheet<'a> {
    fn new(content: &'a Content, logo: Option<&'a Drawing>, extra: &'a Fonts) -> Result<Self, Fail> {
        let mut fonts = vec![Font::new(REGULAR, None)?, Font::new(SEMIBOLD, None)?];
        for data in extra.0.iter().take(fonts::MOST) {
            fonts.push(Font::new(data, Some(GlyphRemapper::new()))?);
        }
        let pages = Vec::new();
        let accent = logo::colour(&content.accent).ok_or_else(|| broken("color desconocido"))?;
        let mut sheet = Self { content, fonts, pages, bottom: BOTTOM, accent, logo };
        let foot = sheet.wrap(regular_foot(), &content.footer, FOOT_WIDTH).len();
        sheet.bottom = less(BOTTOM, times(120, foot.saturating_sub(1)));
        sheet.page();
        Ok(sheet)
    }

    /// A new sheet of paper, with the watermark of a test invoice under all else.
    fn page(&mut self) {
        let mut canvas = Canvas::new();
        canvas.transform([0.1, 0.0, 0.0, 0.1, 0.0, 0.0]);
        if let Some(marks) = &self.content.test_marks {
            // The empty «ActualText» keeps its letters out of the text that a program copies from the page.
            let glyphs = self.fonts.get_mut(1).map(|bold| bold.encode(marks.watermark)).unwrap_or_default();
            canvas.begin_marked_content_with_properties(Name(b"Span")).properties().actual_text(TextStr(""));
            canvas.set_fill_rgb(PINK[0], PINK[1], PINK[2]).begin_text().set_font(Name(b"B"), 440.0);
            // It rises at 60 degrees.
            canvas.set_text_matrix([0.5, 0.866_025_4, -0.866_025_4, 0.5, 820.0, at(less(HEIGHT, 7460))]);
            canvas.show(Str(&glyphs)).end_text();
            canvas.end_marked_content();
        }
        self.pages.push(canvas);
    }

    /// Which font draws a character in this weight: that of the weight if it has it, else one of the person.
    fn pick(&self, weight: Weight, c: char) -> usize {
        let own = match weight {
            Weight::Regular => 0,
            Weight::Bold => 1,
        };
        let has = |font: &Font<'_>| glyph_of(&font.face, c).is_some();
        if self.fonts.get(own).is_some_and(has) {
            return own;
        }
        self.fonts.iter().skip(2).position(has).map_or(own, |i| i.saturating_add(2))
    }

    /// The text in pieces that one font draws each.
    fn runs<'t>(&self, weight: Weight, text: &'t str) -> Vec<(usize, &'t str)> {
        let mut runs = Vec::new();
        let (mut start, mut font) = (0, None);
        for (at, c) in text.char_indices() {
            let next = self.pick(weight, c);
            if let Some(font) = font.filter(|f| *f != next) {
                runs.push((font, text.get(start..at).unwrap_or_default()));
                start = at;
            }
            font = Some(next);
        }
        runs.extend(font.map(|font| (font, text.get(start..).unwrap_or_default())));
        runs
    }

    fn width(&self, set: Type, text: &str) -> i32 {
        let width = |c: char| self.fonts.get(self.pick(set.weight, c)).map_or(0, |font| font.advance(c));
        let thousandths = text.chars().fold(0_i32, |sum, c| add(sum, i32::from(width(c))));
        thousandths.saturating_mul(set.size) / 1000
    }

    /// Text that starts at `x` with its baseline at `y`.
    fn text(&mut self, set: Type, x: i32, y: i32, text: &str) {
        let glyphs: Vec<(usize, Vec<u8>)> = self
            .runs(set.weight, text)
            .into_iter()
            .filter_map(|(font, run)| Some((font, self.fonts.get_mut(font)?.encode(run))))
            .collect();
        if let Some(c) = self.pages.last_mut() {
            c.set_fill_rgb(set.colour[0], set.colour[1], set.colour[2]).begin_text();
            c.next_line(at(x), at(less(HEIGHT, y)));
            for (font, run) in glyphs {
                let name = NAMES.get(font).copied().unwrap_or(b"F");
                c.set_font(Name(name), at(set.size)).show(Str(&run));
            }
            c.end_text();
        }
    }

    /// Text that ends at `x`.
    fn right(&mut self, set: Type, x: i32, y: i32, text: &str) {
        let width = self.width(set, text);
        self.text(set, less(x, width), y, text);
    }

    fn centre(&mut self, set: Type, x: i32, y: i32, text: &str) {
        let width = self.width(set, text);
        self.text(set, less(x, width / 2), y, text);
    }

    /// A filled box whose upper left corner is at `x`, `y`.
    fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, colour: Colour) {
        if let Some(c) = self.pages.last_mut() {
            let low = less(HEIGHT, add(y, height));
            c.set_fill_rgb(colour[0], colour[1], colour[2]).rect(at(x), at(low), at(width), at(height)).fill_nonzero();
        }
    }

    /// Lines of at most `max`; a word longer than that is cut.
    fn wrap(&self, set: Type, text: &str, max: i32) -> Vec<String> {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let last = lines.last().cloned().unwrap_or_default();
            let joined = if last.is_empty() { word.to_owned() } else { format!("{last} {word}") };
            if self.width(set, &joined) <= max {
                if let Some(line) = lines.last_mut() {
                    *line = joined;
                }
                continue;
            }
            let mut line = String::new();
            for c in word.chars() {
                line.push(c);
                if self.width(set, &line) > max && line.chars().count() > 1 && !mark(c) {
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

    /// Wrapped text whose first baseline is at `y` and the next ones `leading` below. It gives back the last baseline.
    fn block(&mut self, set: Type, x: i32, y: i32, max: i32, leading: i32, text: &str) -> i32 {
        let lines = self.wrap(set, text, max);
        let mut baseline = y;
        for (i, line) in lines.iter().enumerate() {
            baseline = add(y, times(leading, i));
            self.text(set, x, baseline, line);
        }
        baseline
    }

    /// The top of a page after the first: what invoice it is, and the test band. It gives back where the text may begin.
    fn again(&mut self) -> i32 {
        self.page();
        let content = self.content;
        let date = content.issue_date.date.split('-').rev().collect::<Vec<_>>().join("/");
        self.right(regular(100, SECOND), RIGHT, 450, &date);
        let set = bold(130, self.accent);
        let head = format!("{}   /   {}", content.title, content.number_text);
        // As it is when it fits, with its spaces; in lines when the number is long.
        let room = less(WIDE, 800);
        let last = if self.width(set, &head) <= room {
            self.text(set, LEFT, 450, &head);
            450
        } else {
            self.block(set, LEFT, 450, room, 180, &head)
        };
        let top = add(last, 160);
        add(self.band(top), 210)
    }

    /// The red band of a test invoice, with its upper edge at `y`. It gives back its lower edge.
    fn band(&mut self, y: i32) -> i32 {
        let Some(marks) = &self.content.test_marks else {
            return y;
        };
        self.rect(LEFT, y, WIDE, 240, RED);
        self.centre(bold(100, WHITE), add(LEFT, WIDE / 2), add(y, 160), marks.banner);
        add(y, 240)
    }

    /// The QR code with its two texts. They are as large as anything on the invoice.
    fn code(&mut self) -> Result<(), Fail> {
        let code = QrCode::encode_text(&self.content.qr.url, QrCodeEcc::Medium).map_err(|e| broken(e.to_string()))?;
        let middle = add(CODE_X, CODE_SIDE / 2);
        self.centre(regular(LARGEST, BLACK), middle, 370, self.content.qr.text_above);
        // Both edges of a module come from the same division, so that neighbours share them.
        let edge = |i: i32| CODE_SIDE.saturating_mul(i).checked_div(code.size()).unwrap_or(0);
        for y in 0..code.size() {
            for x in 0..code.size() {
                if code.get_module(x, y) {
                    let (left, top) = (edge(x), edge(y));
                    let (width, height) = (less(edge(add(x, 1)), left), less(edge(add(y, 1)), top));
                    self.rect(add(CODE_X, left), add(CODE_Y, top), width, height, BLACK);
                }
            }
        }
        self.centre(regular(LARGEST, BLACK), middle, 1830, self.content.qr.text_below);
        Ok(())
    }

    /// What the invoice is, its number and its dates, to the right of the code. It gives back the last baseline.
    fn heading(&mut self) -> i32 {
        const FROM: i32 = 1820;
        let content = self.content;
        self.right(bold(120, self.accent), RIGHT, 920, content.title);
        let number = bold(LARGEST, INK);
        let mut y = 940;
        for line in self.wrap(number, &content.number_text, RIGHT - FROM) {
            y = add(y, 210);
            self.right(number, RIGHT, y, &line);
        }
        let dates = [Some(&content.issue_date), content.operation_date.as_ref()];
        for (i, date) in dates.into_iter().flatten().enumerate() {
            y = add(y, if i == 0 { 270 } else { 160 });
            self.right(regular(100, SECOND), RIGHT, y, &date.text);
        }
        y
    }

    /// Seller and customer side by side from the baseline `y` of their headings. It gives back the lowest baseline.
    fn parties(&mut self, y: i32) -> i32 {
        const COLUMN: i32 = 2420;
        let content = self.content;
        let column = |sheet: &mut Self, x: i32, party: &Party| {
            sheet.text(bold(90, sheet.accent), x, y, party.heading);
            let mut last = sheet.block(bold(120, INK), x, add(y, 200), COLUMN, 170, &party.name);
            for (i, line) in party.lines.iter().enumerate() {
                last = sheet.block(regular(95, INK), x, add(last, if i == 0 { 160 } else { 140 }), COLUMN, 140, line);
            }
            if let Some(contact) = &party.contact {
                last = sheet.block(regular(90, SECOND), x, add(last, 140), COLUMN, 130, contact);
            }
            last
        };
        let left = column(self, LEFT, &content.seller);
        content.customer.as_ref().map_or(left, |customer| column(self, 3070, customer).max(left))
    }

    fn finish(mut self) -> Result<Vec<u8>, Fail> {
        self.feet();
        let content = self.content;
        let count = self.pages.len();
        let mut pdf = Pdf::new();
        let (catalog, tree, info) = (Ref::new(1), Ref::new(2), Ref::new(3));
        let (regular, bold) = (Ref::new(4), Ref::new(9));
        let refs = |i: usize| {
            let first = add(times(2, i), 14);
            (Ref::new(first), Ref::new(add(first, 1)))
        };
        pdf.catalog(catalog).pages(tree).lang(TextStr("es"));
        pdf.document_info(info).title(TextStr(&content.footer)).producer(TextStr("verifactu"));
        let kids = i32::try_from(count).unwrap_or(0);
        pdf.pages(tree).kids((0..count).map(|i| refs(i).0)).count(kids);
        // After the fonts and the pages, so that an invoice without a picture is the same file as before.
        let picture = Ref::new(add(times(2, count), 14));
        let pictured = matches!(self.logo, Some(Drawing::Image { .. }));
        // Five numbers for each font of the person that drew something, after the picture and its mask.
        let extra: Vec<(usize, Ref)> = (2..self.fonts.len())
            .filter(|i| self.fonts.get(*i).is_some_and(|f| !f.used.is_empty()))
            .map(|i| (i, Ref::new(add(picture.get(), add(2, times(5, i.saturating_sub(2)))))))
            .collect();
        for (i, canvas) in std::mem::take(&mut self.pages).into_iter().enumerate() {
            let (page_ref, content_ref) = refs(i);
            let mut page = pdf.page(page_ref);
            page.media_box(Rect::new(0.0, 0.0, 595.3, 841.9)).parent(tree).contents(content_ref);
            let mut resources = page.resources();
            let mut named = resources.fonts();
            named.pair(Name(b"F"), regular).pair(Name(b"B"), bold);
            for (i, font) in &extra {
                named.pair(Name(NAMES.get(*i).copied().unwrap_or(b"F")), *font);
            }
            named.finish();
            // The logo is on the first page alone.
            if pictured && i == 0 {
                resources.x_objects().pair(Name(b"L"), picture);
            }
            resources.finish();
            page.finish();
            pdf.stream(content_ref, &canvas.finish());
        }
        let own = [(0, regular, "NotoSans".to_owned()), (1, bold, "NotoSans-SemiBold".to_owned())];
        // Six capitals and «+» are how a PDF says that a font is a part of one.
        let theirs =
            extra.iter().zip(["DVAAAA", "DVAAAB", "DVAAAC"]).map(|((i, font), tag)| (*i, *font, format!("{tag}+Fuente")));
        for (i, font, name) in own.into_iter().chain(theirs) {
            let embedded = self.fonts.get(i).ok_or_else(|| broken("sin fuente"))?;
            embed(&mut pdf, font, Name(name.as_bytes()), embedded)?;
        }
        if let Some(Drawing::Image { width, height, colours, alpha }) = self.logo {
            let mask = Ref::new(picture.get().saturating_add(1));
            let (width, height) = (i32::from(*width), i32::from(*height));
            let packed = miniz_oxide::deflate::compress_to_vec_zlib(colours, 6);
            let mut image = pdf.image_xobject(picture, &packed);
            image.filter(Filter::FlateDecode);
            image.width(width).height(height).bits_per_component(8);
            image.color_space().device_rgb();
            if alpha.is_some() {
                image.s_mask(mask);
            }
            image.finish();
            if let Some(alpha) = alpha {
                let packed = miniz_oxide::deflate::compress_to_vec_zlib(alpha, 6);
                let mut image = pdf.image_xobject(mask, &packed);
                image.filter(Filter::FlateDecode);
                image.width(width).height(height).bits_per_component(8);
                image.color_space().device_gray();
            }
        }
        Ok(pdf.finish())
    }

    /// The foot of every page: whose it is, and which page of how many.
    fn feet(&mut self) {
        let content = self.content;
        let count = self.pages.len();
        let mut pages = std::mem::take(&mut self.pages);
        for (i, page) in pages.iter_mut().enumerate() {
            self.pages.push(std::mem::replace(page, Canvas::new()));
            let top = add(self.bottom, 180);
            self.rect(LEFT, top, WIDE, 6, RULE);
            self.block(regular_foot(), LEFT, add(top, 200), FOOT_WIDTH, 120, &content.footer);
            let number = i.saturating_add(1).to_string();
            let label = content.page_label.replace("{page}", &number).replace("{pages}", &count.to_string());
            self.right(regular_foot(), RIGHT, add(top, 200), &label);
            if let Some(done) = self.pages.pop() {
                *page = done;
            }
        }
        self.pages = pages;
    }
}

const FOOT_WIDTH: i32 = WIDE - 900;

const fn regular_foot() -> Type {
    regular(90, SECOND)
}

/// The five columns of figures, from the left.
const NUMERIC: usize = 5;
/// Where they end when there is room, and the white between two of them.
const EDGES: [i32; NUMERIC] = [2920, 3610, 4140, 4620, RIGHT];
const GAP: i32 = 60;

/// Where the figures of a row go.
#[derive(Clone, Copy)]
enum Layout {
    /// Beside the description, which has this width; the columns end at these places.
    Beside(i32, [i32; NUMERIC]),
    /// Under it, in columns that end at these places.
    Under([i32; NUMERIC]),
    /// Each on a line of its own, with its name.
    Named,
}

fn cells(row: &Row) -> [&str; NUMERIC] {
    let discount = row.discount.as_ref().map_or("", |d| d.text.as_str());
    [&row.quantity, &row.unit_price.text, discount, &row.tax, &row.amount.text]
}

/// How one of the five columns is set.
const fn figure(column: usize) -> Type {
    if column == NUMERIC - 1 { bold(95, INK) } else { regular(95, INK) }
}

impl Sheet<'_> {
    /// Columns wide enough for what is in them: the room is taken from the description, down to 130 points.
    fn layout(&self) -> Layout {
        let content = self.content;
        let mut widths = [0_i32; NUMERIC];
        for (i, (width, head)) in widths.iter_mut().zip(content.columns.iter().skip(1)).enumerate() {
            let cell = content.lines.iter().map(|row| cells(row).get(i).map_or(0, |c| self.width(figure(i), c))).max();
            *width = self.width(bold(85, SECOND), head).max(cell.unwrap_or(0));
        }
        let mut edges = EDGES;
        let mut next = RIGHT;
        for (edge, width) in edges.iter_mut().zip(widths).rev() {
            *edge = (*edge).min(next);
            next = less(less(*edge, width), GAP);
        }
        let description = less(next, LEFT);
        if description >= 1300 {
            return Layout::Beside(description, edges);
        }
        let mut next = RIGHT;
        for (edge, width) in edges.iter_mut().zip(widths).rev() {
            *edge = next;
            next = less(less(next, width), GAP);
        }
        if add(next, GAP) >= LEFT { Layout::Under(edges) } else { Layout::Named }
    }

    /// The rule and the headings of the table, with the rule at `y`. It gives back where the rows begin.
    fn head(&mut self, layout: Layout, y: i32) -> i32 {
        let content = self.content;
        let set = bold(85, SECOND);
        self.rect(LEFT, y, WIDE, 10, self.accent);
        let mut baseline = add(y, 170);
        let [description, figures @ ..] = content.columns;
        self.text(set, LEFT, baseline, description);
        if let Layout::Under(edges) | Layout::Beside(_, edges) = layout {
            if matches!(layout, Layout::Under(_)) {
                baseline = add(baseline, 140);
            }
            for (edge, head) in edges.into_iter().zip(figures) {
                self.right(set, edge, baseline, head);
            }
        }
        let end = add(baseline, 80);
        self.rect(LEFT, end, WIDE, 6, RULE);
        end
    }

    /// The lines of text of a row: those of its description and, when the figures do not fit beside it, those under it.
    fn row_lines(&self, layout: Layout, row: &Row) -> (Vec<String>, usize) {
        let width = match layout {
            Layout::Beside(width, _) => width,
            Layout::Under(_) | Layout::Named => WIDE,
        };
        let lines = self.wrap(regular(95, INK), &row.description, width);
        let more = match layout {
            Layout::Beside(..) => 0,
            Layout::Under(_) => 1,
            Layout::Named => cells(row).iter().filter(|c| !c.is_empty()).count(),
        };
        (lines, more)
    }

    fn row_height(&self, layout: Layout, row: &Row) -> i32 {
        let (lines, more) = self.row_lines(layout, row);
        add(250, times(140, lines.len().saturating_add(more).saturating_sub(1)))
    }

    /// The figures of a row whose first baseline is `first`; `below` is the baseline after the description.
    fn figures(&mut self, layout: Layout, row: &Row, first: i32, below: i32) {
        let content = self.content;
        match layout {
            Layout::Beside(_, edges) | Layout::Under(edges) => {
                let y = if matches!(layout, Layout::Under(_)) { below } else { first };
                for (i, (edge, cell)) in edges.into_iter().zip(cells(row)).enumerate() {
                    self.right(figure(i), edge, y, cell);
                }
            }
            Layout::Named => {
                let named = content.columns.iter().skip(1).zip(cells(row)).enumerate().filter(|(_, (_, c))| !c.is_empty());
                for (line, (i, (head, cell))) in named.enumerate() {
                    let y = add(below, times(140, line));
                    self.text(bold(85, SECOND), LEFT, y, head);
                    self.right(figure(i), RIGHT, y, cell);
                }
            }
        }
    }

    /// The table from the rule at `y`; `after` is the room that the totals need below the last row. It gives back where
    /// the last row ends.
    fn table(&mut self, y: i32, after: i32) -> i32 {
        let content = self.content;
        let layout = self.layout();
        let mut y = self.head(layout, y);
        for (i, row) in content.lines.iter().enumerate() {
            let height = self.row_height(layout, row);
            // The last row goes with the totals.
            let with = if i.saturating_add(1) == content.lines.len() { add(height, after) } else { height };
            if add(y, with) > self.bottom {
                let top = self.again();
                y = self.head(layout, top);
            }
            let (lines, _) = self.row_lines(layout, row);
            let first = add(y, 160);
            let mut baseline = first;
            for line in &lines {
                if baseline > self.bottom {
                    let top = self.again();
                    baseline = add(self.head(layout, top), 160);
                }
                self.text(regular(95, INK), LEFT, baseline, line);
                baseline = add(baseline, 140);
            }
            self.figures(layout, row, first, baseline);
            let more = self.row_lines(layout, row).1;
            y = add(less(add(baseline, times(140, more)), 140), 90);
            self.rect(LEFT, y, WIDE, 5, RULE);
        }
        y
    }

    /// The height of one line of the summary, and whether its amount goes under its words.
    fn summary_line(&self, label: Type, value: Type, sum: &Sum, room: i32) -> bool {
        add(add(self.width(label, &sum.label), GAP), self.width(value, &sum.text)) > room
    }

    /// Bases, tax and what stands out, on the right, from the first baseline `y`. It gives back the lower edge.
    fn totals(&mut self, y: i32, draw: bool) -> i32 {
        const FROM: i32 = 2940;
        let content = self.content;
        let (label, value) = (regular(95, INK), regular(100, INK));
        let mut baseline = y;
        for sum in &content.summary {
            let under = self.summary_line(label, value, sum, RIGHT - FROM);
            if draw {
                self.text(label, FROM, baseline, &sum.label);
                self.right(value, RIGHT, if under { add(baseline, 150) } else { baseline }, &sum.text);
            }
            baseline = add(baseline, if under { 320 } else { 170 });
        }
        let (label, value) = (bold(110, self.accent), bold(LARGEST, self.accent));
        // The box starts 14 points under the last baseline.
        let top = less(baseline, 30);
        let under = self.summary_line(label, value, &content.total, RIGHT - FROM - 100);
        let height = if under { 590 } else { 390 };
        if draw {
            self.rect(2850, top, RIGHT - 2850, height, logo::tint(self.accent));
            self.text(label, FROM, add(top, 250), &content.total.label);
            self.right(value, RIGHT - 100, add(top, if under { 460 } else { 250 }), &content.total.text);
        }
        add(top, height)
    }

    /// How to pay, to the left of the totals, from the first baseline `y`. It gives back the last baseline, or `y`.
    fn payment(&mut self, y: i32, draw: bool) -> i32 {
        const WIDTH: i32 = 2270;
        let content = self.content;
        let Some(payment) = &content.payment else {
            return y;
        };
        let set = regular(95, INK);
        if draw {
            self.text(bold(90, self.accent), LEFT, y, payment.heading);
        }
        let mut baseline = add(y, 190);
        let mut last = y;
        let lines: Vec<String> = payment.lines.iter().flat_map(|line| self.wrap(set, line, WIDTH)).collect();
        for line in lines {
            if draw {
                self.text(set, LEFT, baseline, &line);
            }
            last = baseline;
            baseline = add(baseline, 160);
        }
        last
    }

    /// The seller's logo, as large as fits the box at the top right.
    fn mark(&mut self) {
        let Some(drawing) = self.logo else {
            return;
        };
        let Some(canvas) = self.pages.last_mut() else {
            return;
        };
        match drawing {
            Drawing::Image { width, height, .. } => {
                let [left, low, wide, high] = fitted(f32::from(*width), f32::from(*height));
                canvas.save_state().transform([wide, 0.0, 0.0, high, left, low]).x_object(Name(b"L")).restore_state();
            }
            Drawing::Paths { view, paths } => place(canvas, *view, paths),
        }
    }

    /// What explains the invoice, word for word, and then the notes; `y` is the lower edge of what is above.
    fn prose(&mut self, y: i32) {
        let content = self.content;
        let mut baseline = add(y, 320);
        let mut first = true;
        for paragraph in &content.paragraphs {
            let set = if first && paragraph.kind == crate::content::Kind::Rectifies { bold(100, INK) } else { regular(100, INK) };
            first = false;
            baseline = self.flow(set, &paragraph.text, baseline);
        }
        if content.notes.is_empty() {
            return;
        }
        if !content.paragraphs.is_empty() {
            baseline = add(baseline, 170);
        }
        // The heading stays with the first line.
        if add(baseline, 180) > self.bottom {
            baseline = add(self.again(), 160);
        }
        self.text(bold(90, self.accent), LEFT, baseline, content.notes_heading);
        baseline = add(baseline, 180);
        for note in &content.notes {
            baseline = self.flow(regular(100, INK), note, baseline);
        }
    }

    /// A paragraph from the baseline `y`, over as many pages as it takes. It gives back the next baseline.
    fn flow(&mut self, set: Type, text: &str, y: i32) -> i32 {
        let mut baseline = y;
        for line in self.wrap(set, text, WIDE) {
            if baseline > self.bottom {
                baseline = add(self.again(), 160);
            }
            self.text(set, LEFT, baseline, &line);
            baseline = add(baseline, 150);
        }
        baseline
    }
}

/// One font of the file. It takes the object `font` and the four after it.
fn embed(pdf: &mut Pdf, font: Ref, base: Name<'_>, embedded: &Font<'_>) -> Result<(), Fail> {
    let data = match &embedded.cut {
        Some(cut) => Cow::Owned(subsetter::subset(embedded.data, 0, cut).map_err(|e| broken(e.to_string()))?),
        None => Cow::Borrowed(embedded.data),
    };
    // Outlines of the PostScript kind go into a PDF in another way than those of TrueType.
    let postscript = data.starts_with(b"OTTO");
    let after = |n: i32| Ref::new(font.get().saturating_add(n));
    let (descendant, descriptor, file, cmap) = (after(1), after(2), after(3), after(4));
    let system = SystemInfo { registry: Str(b"Adobe"), ordering: Str(b"Identity"), supplement: 0 };
    pdf.type0_font(font).base_font(base).encoding_predefined(Name(b"Identity-H")).descendant_font(descendant).to_unicode(cmap);
    let mut cid = pdf.cid_font(descendant);
    let kind = if postscript { CidFontType::Type0 } else { CidFontType::Type2 };
    cid.subtype(kind).base_font(base).system_info(system).font_descriptor(descriptor);
    if !postscript {
        cid.cid_to_gid_map_predefined(Name(b"Identity"));
    }
    let mut widths = cid.widths();
    for (code, (_, width)) in &embedded.used {
        widths.consecutive(*code, [f32::from(*width)]);
    }
    widths.finish();
    cid.finish();

    let head = embedded.face.head().map_err(|e| broken(e.to_string()))?;
    let hhea = embedded.face.hhea().map_err(|e| broken(e.to_string()))?;
    let cap_height = embedded.face.os2().ok().and_then(|t| t.s_cap_height()).unwrap_or(714);
    let corners = Rect::new(f32::from(head.x_min()), f32::from(head.y_min()), f32::from(head.x_max()), f32::from(head.y_max()));
    let mut described = pdf.font_descriptor(descriptor);
    described
        .name(base)
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(corners)
        .italic_angle(0.0)
        .ascent(f32::from(hhea.ascender().to_i16()))
        .descent(f32::from(hhea.descender().to_i16()))
        .cap_height(f32::from(cap_height))
        .stem_v(80.0);
    if postscript {
        described.font_file3(file);
        described.finish();
        pdf.stream(file, &data).pair(Name(b"Subtype"), Name(b"OpenType"));
    } else {
        described.font_file2(file);
        described.finish();
        let length = i32::try_from(data.len()).map_err(|e| broken(e.to_string()))?;
        pdf.stream(file, &data).pair(Name(b"Length1"), length);
    }
    let mut map = UnicodeCmap::new(Name(b"Custom"), system);
    for (code, (c, _)) in &embedded.used {
        map.pair(*code, *c);
    }
    pdf.cmap(cmap, &map.finish());
    Ok(())
}

/// The box of the logo: 96 by 39 points, its right edge on that of the text.
const LOGO_WIDE: f32 = 960.0;
const LOGO_HIGH: f32 = 390.0;
const LOGO_TOP: i32 = 280;

/// Where a drawing of this size goes in the box, right aligned: left, low, width and height on the page.
#[allow(clippy::float_arithmetic, reason = "a proportion is a fraction")]
fn fitted(width: f32, height: f32) -> [f32; 4] {
    let scale = (LOGO_WIDE / width).min(LOGO_HIGH / height);
    let (wide, high) = (width * scale, height * scale);
    [at(RIGHT) - wide, at(less(HEIGHT, LOGO_TOP)) - high, wide, high]
}

/// The filled paths of a logo, moved from their own box to the one on the page.
#[allow(clippy::float_arithmetic, reason = "the coordinates of a drawing are fractions")]
fn place(canvas: &mut Canvas, view: [f32; 4], paths: &[logo::Path]) {
    let [from_x, from_y, width, height] = view;
    let [left, low, wide, high] = fitted(width, height);
    let scale = wide / width;
    // The page counts from below and the drawing from above.
    let to = |point: [f32; 2]| (left + (point[0] - from_x) * scale, low + high - (point[1] - from_y) * scale);
    canvas.save_state();
    for path in paths {
        let [red, green, blue] = path.colour;
        canvas.set_fill_rgb(red, green, blue);
        for step in &path.steps {
            match *step {
                Step::Move(p) => {
                    let (x, y) = to(p);
                    canvas.move_to(x, y);
                }
                Step::Line(p) => {
                    let (x, y) = to(p);
                    canvas.line_to(x, y);
                }
                Step::Curve(first, second, last) => {
                    let ((x1, y1), (x2, y2), (x3, y3)) = (to(first), to(second), to(last));
                    canvas.cubic_to(x1, y1, x2, y2, x3, y3);
                }
                Step::Close => {
                    canvas.close_path();
                }
            }
        }
        if path.even_odd {
            canvas.fill_even_odd();
        } else {
            canvas.fill_nonzero();
        }
    }
    canvas.restore_state();
}

/// The pages of this content.
fn paint(content: &Content, logo: Option<&Drawing>, extra: &Fonts) -> Result<Vec<u8>, Fail> {
    let mut sheet = Sheet::new(content, logo, extra)?;
    sheet.mark();
    sheet.code()?;
    let dated = sheet.heading();
    // A test invoice takes 24 points more for its band.
    let top = add(dated, 200).max(1990);
    let parties = add(sheet.band(top), 270);
    let low = sheet.parties(parties);
    let rule = add(low, 150).max(add(parties, 790));
    // What the totals take below the last row, from their first baseline on.
    let after = sheet.totals(240, false).max(add(sheet.payment(240, false), 40));
    let end = sheet.table(rule, after);
    let paid = sheet.payment(add(end, 240), true);
    let totals = sheet.totals(add(end, 240), true);
    sheet.prose(totals.max(add(paid, 40)));
    sheet.finish()
}

/// The PDF of an invoice. `qr_url` is that of its record, `logo` and `extra` the ones that its document names.
pub(crate) fn render(
    document: &Document,
    qr_url: &str,
    env: Env,
    logo: Option<&Drawing>,
    extra: &Fonts,
) -> Result<Vec<u8>, Fail> {
    let content = of(document, qr_url, env);
    // Nothing comes out as empty boxes or backwards: an invoice made with «pdf»: false may hold what cannot be drawn here.
    // As JSON the words stand as they are, among ASCII.
    extra.require("pdf", &serde_json::to_string(&content)?)?;
    paint(&content, logo, extra)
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
            match fs::rename(path, aside.join(format!("{name}~{digest}.pdf"))) {
                // The same request at the same moment has just put it aside.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                moved => moved?,
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let next = path.with_extension(own_name("pdf"));
    let mut file = File::create(&next)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(next, path)?;
    crate::system::sync_dir(dir)?;
    Ok(())
}
