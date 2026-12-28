//! The order of names (Fase 2 spec, §8.1): signs, numbers by their value and letters without case or accents, with `ñ` after `n`.

use std::cmp::Ordering;

/// The order that the original gives to the signs that a name can have.
const SIGNS: &str = "_-–—,;:!¡?¿.…·'‘’‹›\"“”„«»()[]{}§¶@*/\\&#%‰†‡•`´^¯¨¸°©®←→↑↓∑+±÷×<=≠>¬|¦~√∞≤≥¤¢$£¥€";

const PLAIN: [(char, &str); 20] = [
    ('a', "ªàáâãäåāăą"),
    ('c', "çćĉċč"),
    ('d', "ðďđ"),
    ('e', "èéêëēĕėęě"),
    ('g', "ĝğġģ"),
    ('h', "ĥħ"),
    ('i', "ìíîïĩīĭį"),
    ('j', "ĵ"),
    ('k', "ķ"),
    ('l', "ĺļľŀł"),
    ('n', "ńņň"),
    ('o', "ºòóôõöøōŏő"),
    ('r', "ŕŗř"),
    ('s', "śŝşšſ"),
    ('t', "ţť"),
    ('u', "ùúûüũūŭůűų"),
    ('w', "ŵ"),
    ('y', "ýÿŷ"),
    ('z', "źżž"),
    (' ', "\t\u{a0}"),
];

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Sign(usize),
    /// How many digits, and which.
    Number(usize, String),
    /// The second part sets apart those that only look like others.
    Letter(char, u8),
}

/// Names compare like their keys.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NameKey(Vec<Piece>);

pub fn name_key(name: &str) -> NameKey {
    let mut pieces: Vec<Piece> = Vec::with_capacity(name.len());
    let mut in_number = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_ascii_digit() {
            match pieces.last_mut() {
                Some(Piece::Number(size, digits)) if in_number => {
                    // Zeros in front add nothing.
                    if digits == "0" {
                        digits.clear();
                    }
                    digits.push(ch);
                    *size = digits.len();
                }
                _ => pieces.push(Piece::Number(1, ch.into())),
            }
            in_number = true;
            continue;
        }
        in_number = false;
        match ch {
            'ñ' => pieces.push(Piece::Letter('n', 1)),
            'æ' => pieces.extend([Piece::Letter('a', 0), Piece::Letter('e', 0)]),
            'œ' => pieces.extend([Piece::Letter('o', 0), Piece::Letter('e', 0)]),
            'ß' => pieces.extend([Piece::Letter('s', 0), Piece::Letter('s', 0)]),
            // Accents written apart, as macOS does.
            '\u{303}' if pieces.last() == Some(&Piece::Letter('n', 0)) => *pieces.last_mut().expect("it was just there") = Piece::Letter('n', 1),
            '\u{300}'..='\u{36f}' => {}
            _ => {
                let ch = PLAIN.iter().find(|(_, marked)| marked.contains(ch)).map_or(ch, |(plain, _)| *plain);
                pieces.push(match SIGNS.chars().position(|sign| sign == ch) {
                    _ if ch == ' ' => Piece::Sign(0),
                    Some(at) => Piece::Sign(at + 1),
                    None if ch.is_alphabetic() => Piece::Letter(ch, 0),
                    None => Piece::Sign(1000 + ch as usize),
                });
            }
        }
    }
    NameKey(pieces)
}

pub fn compare_names(a: &str, b: &str) -> Ordering {
    name_key(a).cmp(&name_key(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_as_in_the_original() {
        // As its collator orders them.
        let order = [
            "_x", "-x", "¡a", "¿b", ".c", "(b)", "#a", "+", "~", "$", "🙂", "1", "2", "10", "a b", "a_b", "a,b", "a.b", "a'b", "A1", "a1b2", "a01b3", "a1b10", "a2", "a10",
            "ab", "é", "f", "nu", "nz", "ñu", "x y", "x-y", "xy", "Zeta", "я", "日本",
        ];
        let mut sorted = order;
        sorted.reverse();
        sorted.sort_by(|a, b| compare_names(a, b));
        assert_eq!(sorted, order);
        for (a, b) in [("1", "01"), ("Á1", "a1"), ("Ab", "aB"), ("ß", "ss"), ("n\u{303}u", "ñu"), ("0", "00")] {
            assert_eq!(compare_names(a, b), Ordering::Equal, "{a} {b}");
        }
    }
}
