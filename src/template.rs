//! Finds placeholders in a text as Text Placeholder API does (`BaseFormat.findAt` for `%id argument%`).

/// The longest placeholder with its argument, in characters. The original has no limit.
const MAX_TAG: usize = 512;
/// The most `%` of one text that are looked at; what comes after them stays as it is.
const MAX_TAGS: usize = 256;

#[derive(Debug, PartialEq, Eq)]
pub enum Piece {
    Literal(String),
    /// `source` is the placeholder as it was written.
    Tag {
        id: String,
        argument: String,
        source: String,
    },
}

/// Cuts `text` into what stays and the placeholders that `is_known`.
pub fn parse(text: &str, is_known: impl Fn(&str) -> bool) -> Vec<Piece> {
    let text: Vec<char> = text.chars().collect();
    let mut pieces = Vec::new();
    let (mut from, mut at, mut tags) = (0, 0, 0);
    while at < text.len() && tags < MAX_TAGS {
        if let Some((end, id, argument)) = tag(&text, at, &is_known) {
            literal(&mut pieces, &text[from..at]);
            let source = text[at..end].iter().collect();
            pieces.push(Piece::Tag {
                id,
                argument,
                source,
            });
            (from, at, tags) = (end, end, tags + 1);
        } else {
            tags += usize::from(text[at] == '%');
            at += if text[at] == '\\' { 2 } else { 1 };
        }
    }
    literal(&mut pieces, &text[from..]);
    pieces
}

/// The placeholder that begins at `start`: where it ends, its id and its argument.
fn tag(
    text: &[char],
    start: usize,
    is_known: &impl Fn(&str) -> bool,
) -> Option<(usize, String, String)> {
    if text[start] != '%' {
        return None;
    }
    let mut id = None;
    let mut part = String::new();
    let mut quote = None;
    let mut rest = (start + 1..text.len()).take(MAX_TAG);
    while let Some(at) = rest.next() {
        let c = text[at];
        if quote.is_some() {
            if quote == Some(c) {
                quote = None;
            }
            part.push(c);
        } else if c == '\\' {
            part.extend(rest.next().map(|next| text[next]));
        } else if id.is_some() && matches!(c, '"' | '\'' | '`') {
            quote = Some(c);
            part.push(c);
        } else if id.is_none() && matches!(c, ' ' | '%') {
            if !is_known(&part) {
                return None;
            }
            if c == '%' {
                return Some((at + 1, part, String::new()));
            }
            id = Some(std::mem::take(&mut part));
        } else if c == '%' {
            return Some((at + 1, id?, part));
        } else {
            part.push(c);
        }
    }
    None
}

/// Chars where Rust's `is_alphanumeric` says yes but Java's
/// `Character.isLetterOrDigit` says no: the Other_Alphabetic marks, plus Nl
/// and No (Roman numerals, superscripts, subscripts, circled digits,
/// fractions). Java drops the backslash before them; Rust would keep it.
const NOT_JAVA_ALNUM: &[(u16, u16)] = &[
    (0x00B2, 0x00B3),
    (0x00B9, 0x00B9),
    (0x00BC, 0x00BE),
    (0x0345, 0x0345),
    (0x0363, 0x036F),
    (0x05B0, 0x05BD),
    (0x05BF, 0x05BF),
    (0x05C1, 0x05C2),
    (0x05C4, 0x05C5),
    (0x05C7, 0x05C7),
    (0x0610, 0x061A),
    (0x064B, 0x0657),
    (0x0659, 0x065F),
    (0x0670, 0x0670),
    (0x06D6, 0x06DC),
    (0x06E1, 0x06E4),
    (0x06E7, 0x06E8),
    (0x06ED, 0x06ED),
    (0x0711, 0x0711),
    (0x0730, 0x073F),
    (0x07A6, 0x07B0),
    (0x0816, 0x0817),
    (0x081B, 0x0823),
    (0x0825, 0x0827),
    (0x0829, 0x082C),
    (0x0870, 0x0887),
    (0x0889, 0x088F),
    (0x0897, 0x0897),
    (0x08B5, 0x08B5),
    (0x08C8, 0x08C9),
    (0x08D4, 0x08DF),
    (0x08E3, 0x08E9),
    (0x08F0, 0x0903),
    (0x093A, 0x093B),
    (0x093E, 0x094C),
    (0x094E, 0x094F),
    (0x0955, 0x0957),
    (0x0962, 0x0963),
    (0x0981, 0x0983),
    (0x09BE, 0x09C4),
    (0x09C7, 0x09C8),
    (0x09CB, 0x09CC),
    (0x09D7, 0x09D7),
    (0x09E2, 0x09E3),
    (0x09F4, 0x09F9),
    (0x0A01, 0x0A03),
    (0x0A3E, 0x0A42),
    (0x0A47, 0x0A48),
    (0x0A4B, 0x0A4C),
    (0x0A51, 0x0A51),
    (0x0A70, 0x0A71),
    (0x0A75, 0x0A75),
    (0x0A81, 0x0A83),
    (0x0ABE, 0x0AC5),
    (0x0AC7, 0x0AC9),
    (0x0ACB, 0x0ACC),
    (0x0AE2, 0x0AE3),
    (0x0AFA, 0x0AFC),
    (0x0B01, 0x0B03),
    (0x0B3E, 0x0B44),
    (0x0B47, 0x0B48),
    (0x0B4B, 0x0B4C),
    (0x0B56, 0x0B57),
    (0x0B62, 0x0B63),
    (0x0B72, 0x0B77),
    (0x0B82, 0x0B82),
    (0x0BBE, 0x0BC2),
    (0x0BC6, 0x0BC8),
    (0x0BCA, 0x0BCC),
    (0x0BD7, 0x0BD7),
    (0x0BF0, 0x0BF2),
    (0x0C00, 0x0C04),
    (0x0C3E, 0x0C44),
    (0x0C46, 0x0C48),
    (0x0C4A, 0x0C4C),
    (0x0C55, 0x0C56),
    (0x0C5C, 0x0C5D),
    (0x0C62, 0x0C63),
    (0x0C78, 0x0C7E),
    (0x0C81, 0x0C83),
    (0x0CBE, 0x0CC4),
    (0x0CC6, 0x0CC8),
    (0x0CCA, 0x0CCC),
    (0x0CD5, 0x0CD6),
    (0x0CDC, 0x0CDD),
    (0x0CE2, 0x0CE3),
    (0x0CF3, 0x0CF3),
    (0x0D00, 0x0D03),
    (0x0D3E, 0x0D44),
    (0x0D46, 0x0D48),
    (0x0D4A, 0x0D4C),
    (0x0D57, 0x0D5E),
    (0x0D62, 0x0D63),
    (0x0D70, 0x0D78),
    (0x0D81, 0x0D83),
    (0x0DCF, 0x0DD4),
    (0x0DD6, 0x0DD6),
    (0x0DD8, 0x0DDF),
    (0x0DF2, 0x0DF3),
    (0x0E31, 0x0E31),
    (0x0E34, 0x0E3A),
    (0x0E4D, 0x0E4D),
    (0x0EB1, 0x0EB1),
    (0x0EB4, 0x0EB9),
    (0x0EBB, 0x0EBC),
    (0x0ECD, 0x0ECD),
    (0x0F2A, 0x0F33),
    (0x0F71, 0x0F83),
    (0x0F8D, 0x0F97),
    (0x0F99, 0x0FBC),
    (0x102B, 0x1036),
    (0x1038, 0x1038),
    (0x103B, 0x103E),
    (0x1056, 0x1059),
    (0x105E, 0x1060),
    (0x1062, 0x1064),
    (0x1067, 0x106D),
    (0x1071, 0x1074),
    (0x1082, 0x108D),
    (0x108F, 0x108F),
    (0x109A, 0x109D),
    (0x1369, 0x137C),
    (0x16EE, 0x16F0),
    (0x170D, 0x170D),
    (0x1712, 0x1713),
    (0x171F, 0x171F),
    (0x1732, 0x1733),
    (0x1752, 0x1753),
    (0x1772, 0x1773),
    (0x17B6, 0x17C8),
    (0x17F0, 0x17F9),
    (0x1885, 0x1886),
    (0x18A9, 0x18A9),
    (0x1920, 0x192B),
    (0x1930, 0x1938),
    (0x19DA, 0x19DA),
    (0x1A17, 0x1A1B),
    (0x1A55, 0x1A5E),
    (0x1A61, 0x1A74),
    (0x1ABF, 0x1AC0),
    (0x1ACC, 0x1ACE),
    (0x1B00, 0x1B04),
    (0x1B35, 0x1B43),
    (0x1B4C, 0x1B4C),
    (0x1B80, 0x1B82),
    (0x1BA1, 0x1BA9),
    (0x1BAC, 0x1BAD),
    (0x1BE7, 0x1BF1),
    (0x1C24, 0x1C36),
    (0x1C89, 0x1C8A),
    (0x1DD3, 0x1DF4),
    (0x2070, 0x2070),
    (0x2074, 0x2079),
    (0x2080, 0x2089),
    (0x2150, 0x2182),
    (0x2185, 0x2189),
    (0x2460, 0x249B),
    (0x24B6, 0x24FF),
    (0x2776, 0x2793),
    (0x2C2F, 0x2C2F),
    (0x2C5F, 0x2C5F),
    (0x2CFD, 0x2CFD),
    (0x2DE0, 0x2DFF),
    (0x3007, 0x3007),
    (0x3021, 0x3029),
    (0x3038, 0x303A),
    (0x3192, 0x3195),
    (0x3220, 0x3229),
    (0x3248, 0x324F),
    (0x3251, 0x325F),
    (0x3280, 0x3289),
    (0x32B1, 0x32BF),
    (0x9FFD, 0x9FFF),
    (0xA674, 0xA67B),
    (0xA69E, 0xA69F),
    (0xA6E6, 0xA6EF),
    (0xA7C0, 0xA7C1),
    (0xA7CB, 0xA7DC),
    (0xA7F1, 0xA7F4),
    (0xA802, 0xA802),
    (0xA80B, 0xA80B),
    (0xA823, 0xA827),
    (0xA830, 0xA835),
    (0xA880, 0xA881),
    (0xA8B4, 0xA8C3),
    (0xA8C5, 0xA8C5),
    (0xA8FF, 0xA8FF),
    (0xA926, 0xA92A),
    (0xA947, 0xA952),
    (0xA980, 0xA983),
    (0xA9B4, 0xA9BF),
    (0xA9E5, 0xA9E5),
    (0xAA29, 0xAA36),
    (0xAA43, 0xAA43),
    (0xAA4C, 0xAA4D),
    (0xAA7B, 0xAA7D),
    (0xAAB0, 0xAAB0),
    (0xAAB2, 0xAAB4),
    (0xAAB7, 0xAAB8),
    (0xAABE, 0xAABE),
    (0xAAEB, 0xAAEF),
    (0xAAF5, 0xAAF5),
    (0xABE3, 0xABEA),
    (0xFB1E, 0xFB1E),
];

/// Java's `Character.isLetterOrDigit`: a letter (L*) or a decimal digit (Nd).
fn java_is_letter_or_digit(c: char) -> bool {
    if !c.is_alphanumeric() {
        return false;
    }
    let cp = c as u32;
    let at = NOT_JAVA_ALNUM.partition_point(|&(lo, _)| (lo as u32) <= cp);
    at == 0 || cp > NOT_JAVA_ALNUM[at - 1].1 as u32
}

/// Java's `Character.isWhitespace`: Rust also calls NBSP, figure space and
/// narrow NBSP whitespace, and Java also calls U+001C..U+001F whitespace.
fn java_is_whitespace(c: char) -> bool {
    (c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}'))
        || matches!(c, '\u{1c}'..='\u{1f}')
}

/// Adds a text without its escapes: a backslash goes when a sign follows it (`LiteralNode.toComponent`).
fn literal(pieces: &mut Vec<Piece>, text: &[char]) {
    if text.is_empty() {
        return;
    }
    let mut plain = String::new();
    let mut rest = text.iter().copied().peekable();
    while let Some(c) = rest.next() {
        let escaped =
            rest.next_if(|n| c == '\\' && !java_is_letter_or_digit(*n) && !java_is_whitespace(*n));
        plain.push(escaped.unwrap_or(c));
    }
    pieces.push(Piece::Literal(plain));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> String {
        let pieces = parse(text, |id| ["player:name", "server:tps"].contains(&id));
        let shown = pieces.into_iter().map(|piece| match piece {
            Piece::Literal(text) => text,
            Piece::Tag { id, argument, .. } => format!("<{id}|{argument}>"),
        });
        shown.collect()
    }

    #[test]
    fn placeholders_are_found() {
        assert_eq!(shown("&r%player:name%"), "&r<player:name|>");
        assert_eq!(shown("a %server:tps 2% b"), "a <server:tps|2> b");
        assert_eq!(
            shown("%server:tps%%player:name%"),
            "<server:tps|><player:name|>"
        );
        assert_eq!(shown("100%player:name%"), "100<player:name|>");
        assert_eq!(shown("%server:tps 'a % b'%"), "<server:tps|'a % b'>");
        assert_eq!(shown(r"%server:tps a\%b%"), "<server:tps|a%b>");
    }

    #[test]
    fn what_is_unknown_stays() {
        for text in [
            "",
            "%",
            "%%",
            "100% sure",
            "%luckperms_prefix%",
            "%player:nothing%",
            "%player:nothing with argument%",
            "%player:name",
            "%player:name argument",
            "%server:tps 'a%",
            "§a%x% ผู้เล่น 😀",
        ] {
            assert_eq!(shown(text), text);
        }
        assert_eq!(shown("%x%player:name%"), "%x<player:name|>");
    }

    #[test]
    fn escapes_are_taken_away() {
        assert_eq!(shown(r"\%player:name%"), "%player:name%");
        assert_eq!(shown(r"a\b \\ \"), r"a\b \ \");
    }

    #[test]
    fn java_char_classes_are_used() {
        // Java drops the backslash before a sign. Rust's is_alphanumeric would
        // keep it before superscripts (No), Roman numerals (Nl) and marks.
        assert_eq!(shown("\\²"), "²");
        assert_eq!(shown("\\Ⅰ"), "Ⅰ");
        assert_eq!(shown("\\\u{e31}"), "\u{e31}");
        // Java keeps the backslash before a letter or digit.
        assert_eq!(shown("\\a"), "\\a");
        assert_eq!(shown("\\7"), "\\7");
        // NBSP is a sign in Java (backslash goes) but whitespace in Rust.
        assert_eq!(shown("\\\u{a0}"), "\u{a0}");
        // U+001C is whitespace in Java (backslash stays) but not in Rust.
        assert_eq!(shown("\\\u{1c}"), "\\\u{1c}");
    }

    #[test]
    fn a_text_is_only_looked_at_so_far() {
        let many = "%server:tps%".repeat(MAX_TAGS + 1);
        assert_eq!(
            shown(&many),
            format!("{}%server:tps%", "<server:tps|>".repeat(MAX_TAGS))
        );
        let long = format!("%server:tps {}%", "a".repeat(MAX_TAG));
        assert_eq!(shown(&long), long);
        // Each of these begins a placeholder that never ends.
        shown(&"%server:tps '".repeat(2500));
    }
}
