//! Colors for languages without a grammar here, read word by word (Fase 3 spec, §6.10).
//!
//! shortcut: it knows words and not structure, so names that depend on it can differ; add a grammar when one matters.

use std::ops::Range;

use crate::syntax::HighlightKind as Kind;

const MUTED: Kind = Kind::HtmlTag;

#[derive(Clone, Copy, PartialEq)]
enum Family {
    C,
    Java,
    Go,
    Php,
    Lua,
    Shell,
    Sql,
}

struct Lang {
    family: Family,
    comment: &'static [&'static str],
    keywords: &'static str,
    /// Colored as built-in names.
    types: &'static str,
}

const C_LIKE: &str = "break case continue default do else for goto if return switch while";
const JAVA_LIKE: &str = "abstract as assert async await catch class const enum extends extension final finally fun func get implements import in init \
    inner instanceof interface internal is let library mixin namespace native new object open override package private protected public readonly \
    record ref required sealed set static struct super suspend synchronized this throw throws transient try typealias using val var virtual void volatile when where with yield";
const TYPES: &str = "bool boolean byte char double float int long short string";
const COMMANDS: &str = "apt awk bash cat cc cd chmod chown clear cp curl cut diff docker echo find gcc git grep kill killall ln ls make mkdir mv nc nl node npm \
    ping ps restart rm rmdir sed service sh sleep sort source ssh start stop su sudo tee test touch vi vim wc wget who yes zsh";

fn lang(name: &str) -> Option<Lang> {
    let slashes: &[&str] = &["//"];
    let lang = |family, comment, keywords, types| Some(Lang { family, comment, keywords, types });
    match name {
        "c" | "h" | "cpp" | "c++" | "hpp" | "arduino" => lang(
            Family::C,
            slashes,
            "auto class const constexpr delete enum extern inline namespace new nullptr override private protected public register restrict sizeof static struct \
             template this throw try catch typedef typename union using virtual volatile",
            "bool char double float int long short signed size_t unsigned void wchar_t",
        ),
        "java" | "kotlin" | "kt" | "cs" | "csharp" | "dart" | "swift" | "scala" | "groovy" => lang(Family::Java, slashes, JAVA_LIKE, TYPES),
        "go" | "golang" => lang(
            Family::Go,
            slashes,
            "chan const defer fallthrough func go import interface map package range select struct type var",
            "bool byte complex64 complex128 error float32 float64 int int8 int16 int32 int64 rune string uint uint8 uint16 uint32 uint64 uintptr",
        ),
        "php" => lang(
            Family::Php,
            &["//", "#"],
            "abstract array as class const echo extends final fn foreach function global implements include instanceof interface isset namespace new private \
             protected public require static throw trait try catch finally unset use var",
            "",
        ),
        "lua" => lang(Family::Lua, &["--"], "and break do else elseif end for function goto if in local not or repeat return then until while", ""),
        "bash" | "sh" | "shell" | "zsh" => lang(Family::Shell, &["#"], "if then do else elif while until for in esac fi done case select function", COMMANDS),
        "sql" | "mysql" | "sqlite" | "postgresql" => lang(
            Family::Sql,
            &["--"],
            "add all alter and any as asc auto_increment begin between by cascade case check column commit constraint create cross database default delete desc \
             distinct drop else end exists foreign from full group having if in index inner insert into is join key left like limit not null offset on or order outer primary \
             references replace right rollback select set table then transaction trigger union unique update values view when where with",
            "bigint blob boolean char date datetime decimal double float int integer numeric real smallint text time timestamp tinyint varchar",
        ),
        _ => None,
    }
}

fn has(words: &str, word: &str) -> bool {
    words.split_ascii_whitespace().any(|other| other == word)
}

pub(crate) fn highlight(name: &str, code: &str, base: usize, reading: bool) -> Vec<(Range<usize>, Kind)> {
    let name = name.to_lowercase();
    let mut out = Vec::new();
    let mut paint = |range: Range<usize>, kind: Option<Kind>| {
        if let Some(kind) = kind {
            out.push((base + range.start..base + range.end, kind));
        }
    };
    if matches!(name.as_str(), "yaml" | "yml" | "diff" | "patch" | "ini" | "properties" | "conf") {
        let mut at = 0;
        for line in code.split_inclusive('\n') {
            by_line(&name, line.trim_end(), reading, &mut |range, kind| paint(at + range.start..at + range.end, kind));
            at += line.len();
        }
    } else if let Some(lang) = lang(&name) {
        by_word(&lang, code, reading, &mut paint);
    }
    out
}

/// Languages where each line stands on its own.
fn by_line(name: &str, line: &str, reading: bool, paint: &mut dyn FnMut(Range<usize>, Option<Kind>)) {
    let pick = |live, read| if reading { read } else { live };
    let body = line.trim_start();
    let start = line.len() - body.len();
    match name {
        "diff" | "patch" => {
            let live = match line.as_bytes().first() {
                Some(b'+') => Some(Kind::String),
                Some(b'-') => Some(Kind::Operator),
                Some(b'@') => pick(Some(Kind::Comment), None),
                _ => None,
            };
            return paint(0..line.len(), live);
        }
        _ if body.starts_with('#') || body.starts_with(';') => return paint(start..line.len(), Some(Kind::Comment)),
        "ini" | "properties" | "conf" => {
            if body.starts_with('[') {
                let end = start + body.find(']').unwrap_or(body.len());
                let marks = pick(None, Some(MUTED));
                paint(start..start + 1, marks);
                paint(end..line.len(), marks);
                return paint(start + 1..end, pick(None, Some(Kind::String)));
            }
            let Some(sign) = line.find('=') else { return };
            paint(start..start + line[start..sign].trim_end().len(), pick(None, Some(Kind::String)));
            paint(sign..sign + 1, pick(None, Some(MUTED)));
            return paint(sign + 1..line.len(), pick(None, Some(Kind::Function)));
        }
        _ => {}
    }
    // YAML
    let mut at = start;
    while line[at..].starts_with("- ") || &line[at..] == "-" {
        paint(at..at + 1, pick(Some(Kind::Comment), Some(MUTED)));
        at += line[at + 1..].len() - line[at + 1..].trim_start().len() + 1;
    }
    let key = line[at..].find(':').filter(|colon| matches!(line.as_bytes().get(at + colon + 1), None | Some(b' '))).filter(|_| !line[at..].starts_with(['"', '\'', '[', '{']));
    if let Some(colon) = key {
        paint(at..at + colon, pick(None, Some(Kind::Function)));
        paint(at + colon..at + colon + 1, pick(Some(Kind::Comment), Some(MUTED)));
        at += colon + 1;
    }
    while at < line.len() {
        let rest = &line[at..];
        let first = rest.chars().next().unwrap_or(' ');
        let len = match first {
            '"' | '\'' => rest[1..].find(first).map_or(rest.len(), |end| end + 2),
            '#' => rest.len(),
            '&' | '*' | '!' => rest.find(' ').unwrap_or(rest.len()),
            _ if "[]{}, ".contains(first) => 1,
            _ => rest.find([',', ']', '}']).unwrap_or(rest.len()),
        };
        let word = rest[..len].trim_end();
        let kind = match first {
            '"' | '\'' => Some(Kind::String),
            '#' => Some(Kind::Comment),
            '&' | '*' | '!' => pick(Some(Kind::Property), Some(Kind::Important)),
            _ if "[]{}".contains(first) => pick(Some(Kind::Comment), Some(MUTED)),
            ',' => pick(None, Some(MUTED)),
            _ if word.parse::<f64>().is_ok() => Some(Kind::Value),
            _ if matches!(word, "true" | "false") => pick(Some(Kind::Keyword), Some(Kind::Important)),
            _ if matches!(word, "null" | "~") => pick(None, Some(Kind::Important)),
            _ => None,
        };
        paint(at..at + len, kind);
        at += len;
    }
}

fn by_word(lang: &Lang, code: &str, reading: bool, paint: &mut dyn FnMut(Range<usize>, Option<Kind>)) {
    use Family::*;
    let pick = |live, read| if reading { read } else { live };
    let family = lang.family;
    let mut at = 0;
    // The word before, whatever signs are in between, and whether it was a type.
    let (mut before, mut after_type) = ("", false);
    while at < code.len() {
        let rest = &code[at..];
        let first = rest.chars().next().unwrap_or(' ');
        let line = rest.find('\n').unwrap_or(rest.len());
        let line_start = code[..at].rfind('\n').map_or(0, |end| end + 1);
        let opens_line = code[line_start..at].trim().is_empty();
        let previous = code[..at].chars().next_back().unwrap_or(' ');
        let mut len = first.len_utf8();
        if first.is_whitespace() {
            at += len;
            continue;
        }
        if lang.comment.iter().any(|sign| rest.starts_with(sign)) && (family != Shell || previous.is_whitespace()) {
            let shebang = family == Shell && at == 0 && rest.starts_with("#!");
            paint(at..at + line, pick(Some(Kind::Comment), Some(if shebang { Kind::Important } else { Kind::Comment })));
            at += line;
            continue;
        }
        if !matches!(family, Shell | Lua) && rest.starts_with("/*") {
            len = rest.find("*/").map_or(rest.len(), |end| end + 2);
            paint(at..at + len, Some(Kind::Comment));
        } else if family == C && first == '#' && opens_line {
            if reading {
                let word = 1 + rest[1..].find(|sign: char| !sign.is_alphanumeric()).unwrap_or(rest.len() - 1);
                paint(at..at + 1, Some(Kind::Property));
                paint(at + 1..at + word, Some(Kind::Keyword));
                paint(at + word..at + line, rest.starts_with("#include").then_some(Kind::String));
            } else {
                paint(at..at + line, Some(Kind::Comment));
            }
            len = line;
        } else if family == Php && (rest.starts_with("<?php") || rest.starts_with("?>")) {
            len = if first == '<' { 5 } else { 2 };
            paint(at..at + 2, pick(Some(Kind::Operator), Some(Kind::Important)));
            paint(at + 2..at + len, pick(Some(Kind::Property), Some(Kind::Important)));
        } else if matches!(first, '"' | '\'' | '`') {
            len = quoted(rest, first);
            let (text, mut from) = (&rest[..len], 0);
            if family == Shell && first == '"' {
                for (dollar, _) in text.match_indices('$').filter(|(dollar, _)| dollar + 2 < len) {
                    let end = dollar + variable(&text[dollar..]);
                    paint(at + from..at + dollar, Some(Kind::String));
                    paint(at + dollar..at + end, pick(None, Some(Kind::Property)));
                    from = end;
                }
            }
            paint(at + from..at + len, Some(Kind::String));
        } else if first == '$' && matches!(family, Shell | Php) {
            len = variable(rest);
            let command = family == Shell && rest.starts_with("$(");
            if command {
                len = 2;
            }
            paint(at..at + len, pick((family == Php).then_some(Kind::Property), Some(Kind::Property)));
        } else if first.is_ascii_digit() {
            len = rest.find(|sign: char| !(sign.is_alphanumeric() || sign == '.')).unwrap_or(rest.len());
            paint(at..at + len, Some(Kind::Value));
        } else if first == '@' && family == Java {
            len = 1 + rest[1..].find(|sign: char| !sign.is_alphanumeric()).unwrap_or(rest.len() - 1);
            paint(at..at + len, pick(Some(Kind::Comment), Some(MUTED)));
        } else if first == '-' && family == Shell && previous.is_whitespace() {
            len = rest.find(|sign: char| sign.is_whitespace() || ")];".contains(sign)).unwrap_or(rest.len());
            paint(at..at + len, pick(Some(Kind::Function), Some(Kind::Property)));
        } else if first.is_alphabetic() || first == '_' {
            let part = |sign: char| sign.is_alphanumeric() || sign == '_' || family == Shell && "-./".contains(sign);
            len = rest.find(|sign: char| !part(sign)).unwrap_or(rest.len());
            let word = &rest[..len];
            let lower = word.to_lowercase();
            let next = rest[len..].trim_start().chars().next();
            let called = next == Some('(');
            let same = if family == Sql { lower.as_str() } else { word };
            let keyword = has(lang.keywords, same) || !matches!(family, Shell | Sql | Lua) && has(C_LIKE, word);
            let is_type = has(lang.types, same);
            let names_type = matches!(before, "class" | "struct" | "enum" | "interface" | "extends" | "implements" | "new" | "type" | "trait");
            let capital = first.is_uppercase();
            let constant = word.len() > 1 && !word.contains(|sign: char| !(sign.is_uppercase() || sign == '_' || sign.is_ascii_digit()));
            let empty = matches!(word, "null" | "nil" | "NULL" | "nullptr" | "true" | "false");
            let live = match family {
                Shell if matches!(word, "export" | "exit" | "set" | "unset") || keyword => Some(Kind::Keyword),
                Shell => is_type.then_some(Kind::Function),
                Sql if is_type => Some(Kind::Function),
                Sql => (keyword && !matches!(same, "primary" | "key") || called && !before.eq_ignore_ascii_case("table")).then_some(Kind::Keyword),
                _ if empty => None,
                Go if is_type => Some(Kind::Keyword),
                _ if family == Java && (word == "void" || word == "String" || capital && before != "class" && word == "Integer") => Some(Kind::Function),
                _ if is_type => Some(Kind::Function),
                _ if keyword => Some(Kind::Keyword),
                C if called && after_type || before == "struct" => None,
                Java if before == "class" => None,
                Php if before == "function" => None,
                _ => Some(Kind::Property),
            };
            let read = match family {
                Shell if keyword => Some(Kind::Keyword),
                Shell if is_type || called || matches!(word, "export" | "exit" | "set" | "unset" | "return") => Some(Kind::Function),
                Shell => (next == Some('=') || before == "for").then_some(Kind::Property),
                Sql if matches!(same, "and" | "or" | "not" | "in" | "is" | "like" | "between") => Some(Kind::Operator),
                Sql if called && !is_type && !keyword && !before.eq_ignore_ascii_case("table") => Some(Kind::Function),
                Sql => (is_type || keyword).then_some(Kind::Keyword),
                _ if word == "NULL" => Some(Kind::Operator),
                _ if empty => Some(if matches!(word, "true" | "false") || family == Go { Kind::Value } else { Kind::Keyword }),
                Go if is_type => Some(Kind::Function),
                _ if keyword || is_type && word != "size_t" => Some(Kind::Keyword),
                C => (names_type || called || word.ends_with("_t")).then_some(Kind::Function),
                Java if capital || called => Some(Kind::Function),
                Php if capital || called => Some(Kind::Function),
                Php if previous == '>' => Some(Kind::Property),
                _ if constant && family == Php => Some(Kind::Operator),
                _ => called.then_some(Kind::Function),
            };
            paint(at..at + len, pick(live, read));
            (before, after_type) = (word, is_type);
        } else {
            let punctuation = "()[]{};,.:".contains(first) && !(family == Go && rest.starts_with(":=") || family == Lua && rest.starts_with(".."));
            len = match () {
                _ if punctuation || family == Shell && first == '=' => first.len_utf8(),
                _ => rest.find(|sign: char| !"+-*/%=<>!&|^~?:@.$".contains(sign)).unwrap_or(rest.len()).max(first.len_utf8()),
            };
            let live = match family {
                _ if punctuation => (family == Sql).then_some(MUTED),
                Shell => (first == '=').then_some(Kind::Operator),
                Lua => None,
                Go if rest.starts_with(":=") => Some(Kind::Operator),
                C if first == '*' && after_type => Some(Kind::Function),
                _ => Some(Kind::Operator),
            };
            paint(at..at + len, pick(live, Some(if punctuation { MUTED } else { Kind::Operator })));
            after_type &= first == '*';
        }
        at += len;
    }
}

/// Length of the string that `text` starts with.
fn quoted(text: &str, quote: char) -> usize {
    let mut escaped = false;
    for (at, sign) in text.char_indices().skip(1) {
        match sign {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            _ if sign == quote => return at + 1,
            _ => {}
        }
    }
    text.len()
}

/// Length of the variable that `text` starts with.
fn variable(text: &str) -> usize {
    if text.starts_with("${") {
        return text.find('}').map_or(text.len(), |end| end + 1);
    }
    let name = text[1..].find(|sign: char| !(sign.is_alphanumeric() || sign == '_')).unwrap_or(text.len() - 1);
    let special = text[1..].chars().next().filter(|sign| "?#@*!$-".contains(*sign)).map_or(0, char::len_utf8);
    1 + name.max(special)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_have_the_colors_measured_in_the_original() {
        let color = |lang: &str, code: &str, word: &str| {
            let find = |reading| highlight(lang, code, 0, reading).into_iter().find(|(range, _)| &code[range.clone()] == word).map(|(_, kind)| kind);
            (find(false), find(true))
        };
        let both = |kind| (Some(kind), Some(kind));
        assert_eq!(color("bash", "x=$(ls -la) # y", "ls"), both(Kind::Function));
        assert_eq!(color("bash", "x=$(ls -la) # y", "# y"), both(Kind::Comment));
        assert_eq!(color("bash", "echo \"a $b\"", "$b"), (None, Some(Kind::Property)));
        assert_eq!(color("c", "int f(char *s) { return 1; }", "f"), (None, Some(Kind::Function)));
        assert_eq!(color("sql", "select a from t where b = 'ñ'", "'ñ'"), both(Kind::String));
        assert_eq!(color("yaml", "a: true", "true"), (Some(Kind::Keyword), Some(Kind::Important)));
        assert_eq!(color("diff", "- ñ\n+ b", "+ b"), both(Kind::String));
        // Nothing breaks when the text ends in the middle of something.
        for text in ["\"ñ", "/* ñ", "$", "${ñ", "#", "- ", "'\\", "a: '", "@", "[ñ"] {
            for lang in ["bash", "c", "java", "go", "php", "lua", "sql", "yaml", "ini", "diff"] {
                for reading in [false, true] {
                    highlight(lang, text, 0, reading);
                }
            }
        }
    }
}
