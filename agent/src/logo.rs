//! The seller's mark: a PNG image, or an SVG file of filled paths. It is read when it is chosen, so that a file that cannot
//! be drawn is refused then and not after an invoice exists.
#![allow(clippy::float_arithmetic, reason = "the coordinates of a drawing are fractions")]

use roxmltree::{Document as Xml, Node};

use crate::fail::{Class, Fail};

const MOST_BYTES: usize = 512 * 1024;
const MOST_PIXELS: u32 = 2000;

/// What the painter draws. The sizes are those of the file, to keep its proportion.
pub(crate) enum Drawing {
    /// Eight bits of red, green and blue for each pixel, and how opaque it is where the image says.
    Image {
        width: u16,
        height: u16,
        colours: Vec<u8>,
        alpha: Option<Vec<u8>>,
    },
    Paths {
        view: [f32; 4],
        paths: Vec<Path>,
    },
}

pub(crate) struct Path {
    pub(crate) colour: [f32; 3],
    /// «evenodd» rather than «nonzero».
    pub(crate) even_odd: bool,
    pub(crate) steps: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Step {
    Move([f32; 2]),
    Line([f32; 2]),
    Curve([f32; 2], [f32; 2], [f32; 2]),
    Close,
}

fn refused(reason: impl std::fmt::Display) -> Fail {
    Fail::new(Class::InvalidInput, "logo", format!("el logotipo {reason}"))
}

/// The drawing in these bytes, and the end of the name of its file.
pub(crate) fn read(bytes: &[u8]) -> Result<(Drawing, &'static str), Fail> {
    if bytes.len() > MOST_BYTES {
        return Err(refused("pasa de 512 KiB"));
    }
    if bytes.starts_with(b"\x89PNG") {
        return image(bytes).map(|drawing| (drawing, "png"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| refused("no es un PNG ni un SVG"))?;
    drawing(text).map(|drawing| (drawing, "svg"))
}

fn image(bytes: &[u8]) -> Result<Drawing, Fail> {
    let bad = |e: png::DecodingError| refused(format!("no se puede leer: {e}"));
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(bad)?;
    let (width, height) = reader.info().size();
    let size = |side: u32| u16::try_from(side).ok().filter(|_| side <= MOST_PIXELS);
    let (Some(width), Some(height)) = (size(width), size(height)) else {
        return Err(refused("pasa de 2000 × 2000 píxeles"));
    };
    let mut pixels = vec![0; reader.output_buffer_size().ok_or_else(|| refused("es demasiado grande"))?];
    let info = reader.next_frame(&mut pixels).map_err(bad)?;
    pixels.truncate(info.buffer_size());
    let (samples, grey, opacity) = match info.color_type {
        png::ColorType::Grayscale => (1, true, false),
        png::ColorType::GrayscaleAlpha => (2, true, true),
        png::ColorType::Rgb => (3, false, false),
        png::ColorType::Rgba => (4, false, true),
        png::ColorType::Indexed => return Err(refused("tiene una paleta que no se puede leer")),
    };
    let (mut colours, mut alpha) = (Vec::new(), Vec::new());
    for pixel in pixels.chunks_exact(samples) {
        match (grey, pixel) {
            (true, [g, ..]) => colours.extend([*g; 3]),
            (false, [r, g, b, ..]) => colours.extend([*r, *g, *b]),
            _ => return Err(refused("no se puede leer")),
        }
        alpha.extend(pixel.last().filter(|_| opacity));
    }
    Ok(Drawing::Image { width, height, colours, alpha: opacity.then_some(alpha) })
}

/// `#rgb` or `#rrggbb` as parts of one.
pub(crate) fn colour(text: &str) -> Option<[f32; 3]> {
    let hex = text.strip_prefix('#').filter(|h| h.chars().all(|c| c.is_ascii_hexdigit()))?;
    let parts: Vec<u8> = match hex.len() {
        3 => hex.chars().filter_map(|c| u8::from_str_radix(&format!("{c}{c}"), 16).ok()).collect(),
        6 => hex.as_bytes().chunks(2).filter_map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok()).collect(),
        _ => return None,
    };
    match parts[..] {
        [r, g, b] => Some([r, g, b].map(|part| f32::from(part) / 255.0)),
        _ => None,
    }
}

/// The ground of the total: a tenth of the accent over the white page.
pub(crate) fn tint(accent: [f32; 3]) -> [f32; 3] {
    accent.map(|part| (1.0 - part).mul_add(-0.1, 1.0))
}

/// A property of an element or of what holds it, as an attribute or inside «style».
fn property<'a>(node: Node<'a, '_>, wanted: &str) -> Option<&'a str> {
    node.ancestors().find_map(|n| {
        let styled = n.attribute("style").and_then(|style| {
            style.split(';').filter_map(|one| one.split_once(':')).find(|(name, _)| name.trim() == wanted).map(|(_, v)| v.trim())
        });
        styled.or_else(|| n.attribute(wanted))
    })
}

fn drawing(text: &str) -> Result<Drawing, Fail> {
    const SIMPLE: &str = "solo admite trazados rellenos: «path», «g», «title» y «desc», sin «transform»";
    let xml = Xml::parse(text).map_err(|_| refused("no es un PNG ni un SVG"))?;
    let root = xml.root_element();
    if root.tag_name().name() != "svg" {
        return Err(refused("no es un PNG ni un SVG"));
    }
    let numbers: Vec<f32> = root
        .attribute("viewBox")
        .unwrap_or_default()
        .split([' ', ','])
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect();
    let view: [f32; 4] = numbers.try_into().map_err(|_| refused("necesita «viewBox» con cuatro números"))?;
    if !view.iter().all(|n| n.is_finite()) || view[2] <= 0.0 || view[3] <= 0.0 {
        return Err(refused("tiene un «viewBox» sin tamaño"));
    }
    let mut paths = Vec::new();
    for node in root.descendants().filter(Node::is_element).skip(1) {
        let name = node.tag_name().name();
        if !matches!(name, "path" | "g" | "title" | "desc") || node.attribute("transform").is_some() {
            return Err(refused(SIMPLE));
        }
        let fill = property(node, "fill").unwrap_or("#000");
        if name != "path" || fill == "none" {
            continue;
        }
        let colour = colour(fill).ok_or_else(|| refused("usa un color que no es «#rgb» ni «#rrggbb»"))?;
        let even_odd = property(node, "fill-rule") == Some("evenodd");
        let steps = steps(node.attribute("d").unwrap_or_default()).ok_or_else(|| {
            refused("tiene un trazado que no se puede leer (los arcos «A» no se admiten: conviértalos en curvas)")
        })?;
        paths.push(Path { colour, even_odd, steps });
    }
    if paths.is_empty() {
        return Err(refused("no tiene ningún trazado relleno"));
    }
    Ok(Drawing::Paths { view, paths })
}

/// The commands and numbers of a path, as SVG writes them: «1.5.5» is two numbers, and so is «1-2».
struct Data<'a> {
    rest: &'a str,
}

impl Data<'_> {
    fn skip(&mut self) {
        self.rest = self.rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
    }

    fn command(&mut self) -> Option<char> {
        self.skip();
        let first = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = self.rest.get(1..)?;
        Some(first)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let (mut end, mut dot, mut power, mut before) = (0_usize, false, false, ' ');
        for c in self.rest.chars() {
            let goes = match c {
                '0'..='9' => true,
                '+' | '-' => end == 0 || matches!(before, 'e' | 'E'),
                '.' => !std::mem::replace(&mut dot, true) && !power,
                'e' | 'E' => before.is_ascii_digit() && !std::mem::replace(&mut power, true),
                _ => false,
            };
            if !goes {
                break;
            }
            (end, before) = (end.saturating_add(1), c);
        }
        let number = self.rest.get(..end)?.parse::<f32>().ok().filter(|n| n.is_finite())?;
        self.rest = self.rest.get(end..)?;
        Some(number)
    }

    fn point(&mut self, from: [f32; 2]) -> Option<[f32; 2]> {
        Some([from[0] + self.number()?, from[1] + self.number()?])
    }
}

/// The path as moves, lines and cubic curves in absolute places.
fn steps(data: &str) -> Option<Vec<Step>> {
    let mut data = Data { rest: data };
    let mut steps = Vec::new();
    let (mut now, mut start) = ([0.0_f32; 2], [0.0_f32; 2]);
    // The second control point of the last cubic curve and the one of the last quadratic, for «S» and «T».
    let (mut cubic, mut quadratic) = (None::<[f32; 2]>, None::<[f32; 2]>);
    let mut command = data.command().filter(|c| matches!(c, 'M' | 'm'))?;
    loop {
        let origin = if command.is_ascii_lowercase() { now } else { [0.0, 0.0] };
        let mirrored = |last: Option<[f32; 2]>| last.map_or(now, |p| [2.0 * now[0] - p[0], 2.0 * now[1] - p[1]]);
        let (mut next_cubic, mut next_quadratic) = (None, None);
        // A quadratic curve is the cubic one with its controls two thirds of the way to the single one.
        let raised = |from: [f32; 2], via: [f32; 2], to: [f32; 2]| {
            let third = |a: f32, b: f32| a + (b - a) * 2.0 / 3.0;
            Step::Curve([third(from[0], via[0]), third(from[1], via[1])], [third(to[0], via[0]), third(to[1], via[1])], to)
        };
        let step = match command.to_ascii_uppercase() {
            'M' => {
                start = data.point(origin)?;
                Step::Move(start)
            }
            'L' => Step::Line(data.point(origin)?),
            'H' => Step::Line([origin[0] + data.number()?, now[1]]),
            'V' => Step::Line([now[0], origin[1] + data.number()?]),
            'C' => {
                let (first, second, to) = (data.point(origin)?, data.point(origin)?, data.point(origin)?);
                next_cubic = Some(second);
                Step::Curve(first, second, to)
            }
            'S' => {
                let (first, second, to) = (mirrored(cubic), data.point(origin)?, data.point(origin)?);
                next_cubic = Some(second);
                Step::Curve(first, second, to)
            }
            'Q' => {
                let (via, to) = (data.point(origin)?, data.point(origin)?);
                next_quadratic = Some(via);
                raised(now, via, to)
            }
            'T' => {
                let (via, to) = (mirrored(quadratic), data.point(origin)?);
                next_quadratic = Some(via);
                raised(now, via, to)
            }
            'Z' => Step::Close,
            _ => return None,
        };
        (cubic, quadratic) = (next_cubic, next_quadratic);
        now = match step {
            Step::Move(to) | Step::Line(to) | Step::Curve(_, _, to) => to,
            Step::Close => start,
        };
        steps.push(step);
        data.skip();
        if data.rest.is_empty() {
            return Some(steps);
        }
        command = match data.command() {
            Some(next) => next,
            // Numbers with no letter repeat the command; after a move they are lines.
            None => match command {
                'M' => 'L',
                'm' => 'l',
                'Z' | 'z' => return None,
                same => same,
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_read_as_svg_writes_it() {
        let read = steps("m1 1 2,0v3-.5.5h-1Z M0 0Q3 0 3 3T6 6s1 1 2 2").unwrap();
        assert_eq!(read[..3], [Step::Move([1.0, 1.0]), Step::Line([3.0, 1.0]), Step::Line([3.0, 4.0])]);
        // «v3-.5.5» is three vertical lines.
        assert_eq!(read[3..5], [Step::Line([3.0, 3.5]), Step::Line([3.0, 4.0])]);
        assert_eq!(read[5..7], [Step::Line([2.0, 4.0]), Step::Close]);
        assert_eq!(read[8], Step::Curve([2.0, 0.0], [3.0, 1.0], [3.0, 3.0]));
        assert!(matches!(read[10], Step::Curve([x, y], _, [8.0, 8.0]) if (x, y) == (6.0, 6.0)));
        for bad in ["", "L1 1", "M1", "M0 0 A1 1 0 0 0 2 2", "M0 0Z1", "M0 0 L1e999 0", "M0 0 X"] {
            assert!(steps(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_logo_that_cannot_be_drawn_is_refused() {
        let svg = |inside: &str| {
            read(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\">{inside}</svg>").as_bytes())
        };
        assert!(svg("<title>x</title><g fill=\"#f00\"><path d=\"M0 0h1v1z\"/></g>").is_ok());
        for inside in [
            "<rect width=\"1\" height=\"1\"/>",
            "<path d=\"M0 0h1\" transform=\"scale(2)\"/>",
            "<path fill=\"none\" d=\"M0 0h1\"/>",
            "<path fill=\"red\" d=\"M0 0h1\"/>",
            "<image href=\"x.png\"/>",
        ] {
            assert!(svg(inside).is_err(), "{inside}");
        }
        for file in [&b"GIF89a"[..], b"\x89PNG rubbish", &vec![b' '; MOST_BYTES + 1]] {
            assert!(read(file).is_err());
        }
    }
}
