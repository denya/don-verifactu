//! Text as people paste it, from a PDF, a web page or a chat. What it says stays; how it was encoded goes no further.

/// Letters, and the same letters under each mark, in the same order. A PDF or a Mac often gives them as two characters.
const MARKS: [(char, &str, &str); 14] = [
    ('\u{300}', "AEIOUaeiou", "ÀÈÌÒÙàèìòù"),
    ('\u{301}', "AEIOUYaeiouyCcLlNnRrSsZz", "ÁÉÍÓÚÝáéíóúýĆćĹĺŃńŔŕŚśŹź"),
    ('\u{302}', "AEIOUaeiouCcGgHhJjSsWwYy", "ÂÊÎÔÛâêîôûĈĉĜĝĤĥĴĵŜŝŴŵŶŷ"),
    ('\u{303}', "ANOanoIiUu", "ÃÑÕãñõĨĩŨũ"),
    ('\u{304}', "AEIOUaeiou", "ĀĒĪŌŪāēīōū"),
    ('\u{306}', "AaGgUuИиУу", "ĂăĞğŬŭЙйЎў"),
    ('\u{307}', "CcEeGgIZz", "ĊċĖėĠġİŻż"),
    ('\u{308}', "AEIOUYaeiouyЕеІі", "ÄËÏÖÜŸäëïöüÿЁёЇї"),
    ('\u{30A}', "AaUu", "ÅåŮů"),
    ('\u{30B}', "OoUu", "ŐőŰű"),
    ('\u{30C}', "CcDdEeLlNnRrSsTtZz", "ČčĎďĚěĽľŇňŘřŠšŤťŽž"),
    ('\u{326}', "SsTt", "ȘșȚț"),
    ('\u{327}', "CcGgKkLlNnRrSsTt", "ÇçĢģĶķĻļŅņŖŗŞşŢţ"),
    ('\u{328}', "AaEeIiUu", "ĄąĘęĮįŲų"),
];

fn composed(letter: char, mark: char) -> Option<char> {
    let (_, bare, marked) = MARKS.iter().find(|(own, ..)| *own == mark)?;
    marked.chars().nth(bare.chars().position(|c| c == letter)?)
}

/// The letters that a PDF often gives as one.
fn ligature(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        _ => return None,
    })
}

/// Soft hyphens, joiners, marks of direction: they show nothing.
fn invisible(c: char) -> bool {
    matches!(u32::from(c), 0xAD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0x2066..=0x2069 | 0xFEFF)
}

fn line(said: &str) -> String {
    let mut out = String::new();
    for c in said.chars().filter(|c| !invisible(*c)) {
        if let Some(whole) = out.chars().next_back().and_then(|last| composed(last, c)) {
            out.pop();
            out.push(whole);
        } else if let Some(letters) = ligature(c) {
            out.push_str(letters);
        } else if c.is_whitespace() && c != '\u{3000}' {
            // Tabs and the spaces of a width or a purpose of their own.
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// One line of text, with `between` where there were several.
pub(crate) fn text(said: &str, between: &str) -> String {
    let breaks = |c: char| matches!(c, '\n' | '\r' | '\u{B}' | '\u{C}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let lines = said.split(breaks).map(line).filter(|line| !line.is_empty());
    lines.fold(String::new(), |all, line| {
        if all.is_empty() {
            return line;
        }
        // An address often has the comma already.
        let all = if between.starts_with(',') { all.trim_end_matches([',', ' ']) } else { &all };
        [all, between, &line].concat()
    })
}

/// What a field of this name says, on one line.
pub(crate) fn field(name: &str, said: &str) -> String {
    text(said, if name.ends_with("address") { ", " } else { " " })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_text_reads_as_if_it_had_been_typed() {
        for (said, meant) in [
            ("Disen\u{303}o gra\u{301}fico", "Diseño gráfico"),
            ("Кофе\u{438}\u{306}ня", "Кофейня"),
            ("O\u{FB01}cina, o\u{FB03}ce", "Oficina, office"),
            ("\u{FEFF}Consul\u{AD}toría\u{200B}", "Consultoría"),
            ("Acme\u{A0}S.L.\t(Madrid)", "Acme S.L. (Madrid)"),
            ("Diseño web\r\ny tarjetas\n", "Diseño web y tarjetas"),
            ("上海\u{3000}公司", "上海\u{3000}公司"),
            // Nothing is guessed about a mark that belongs to no letter here.
            ("q\u{301}", "q\u{301}"),
        ] {
            assert_eq!(field("lines.description", said), meant);
        }
        assert_eq!(
            field("customer.address", "Calle Mayor 1,\n08001 Barcelona\n\nEspaña"),
            "Calle Mayor 1, 08001 Barcelona, España"
        );
        assert_eq!(field("address", "Calle Mayor 1"), "Calle Mayor 1");
    }

    #[test]
    fn each_letter_has_its_marked_one() {
        for (mark, bare, marked) in MARKS {
            assert_eq!(bare.chars().count(), marked.chars().count(), "{mark:?}");
        }
    }
}
