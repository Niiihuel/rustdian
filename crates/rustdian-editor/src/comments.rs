//! Comments that take whole lines: from a `%%` that starts a line to the next one.

use std::ops::Range;

struct Comment {
    range: Range<usize>,
    /// How far in the text of its list item is.
    indent: usize,
}

/// How long the `> ` signs at the start of a line are, and how many.
fn quotes(line: &str) -> (usize, usize) {
    let (mut len, mut level) = (0, 0);
    while let Some(rest) = line[len..].trim_start_matches(' ').strip_prefix('>') {
        len = line.len() - rest.strip_prefix(' ').unwrap_or(rest).len();
        level += 1;
    }
    (len, level)
}

/// How long `- ` or `1. ` is, with its spaces.
fn marker(text: &str) -> Option<usize> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let signs: &[char] = if digits > 0 { &['.', ')'] } else { &['-', '*', '+'] };
    let rest = text[digits..].strip_prefix(signs)?;
    let spaces = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    (spaces > 0).then_some(digits + 1 + spaces)
}

fn comments(text: &str) -> Vec<Comment> {
    let mut found = Vec::new();
    let mut fence: Option<&str> = None;
    let mut items: Vec<usize> = Vec::new();
    let mut lines = text.split_inclusive('\n').scan(0, |start, line| {
        *start += line.len();
        Some((*start - line.len(), line.trim_end_matches(['\n', '\r'])))
    }).peekable();
    while let Some((start, line)) = lines.next() {
        let (quote, level) = quotes(line);
        let mut content = line[quote..].trim_start();
        if let Some(open) = fence {
            fence = Some(open).filter(|open| !content.starts_with(open));
            continue;
        }
        fence = ["```", "~~~"].into_iter().find(|open| content.starts_with(open));
        if fence.is_some() || content.is_empty() {
            continue;
        }
        let mut indent = line.len() - quote - content.len();
        items.retain(|item| *item <= indent);
        while let Some(len) = marker(content) {
            indent += len;
            items.push(indent);
            content = &content[len..];
        }
        if !content.starts_with("%%") || content[2..].starts_with('%') || content[2..].contains("%%") {
            continue;
        }
        let from = start + line.len() - content.len();
        let indent = items.last().copied().unwrap_or(0);
        let mut to = start + line.len();
        while let Some((start, line)) = lines.peek().copied() {
            let (quote, inside) = quotes(line);
            let text = line[quote..].trim_start();
            if inside < level || (!text.is_empty() && line.len() - quote - text.len() < indent) {
                break;
            }
            lines.next();
            to = start + line.len();
            if let Some(close) = line.find("%%") {
                to = start + close + 2;
                break;
            }
        }
        found.push(Comment { range: from..to, indent });
    }
    found
}

pub(crate) fn comment_ranges(text: &str) -> Vec<Range<usize>> {
    comments(text).into_iter().map(|comment| comment.range).collect()
}

/// The text without its comments, whose lines stay empty so the others keep their number.
pub(crate) fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for Comment { range, indent } in comments(text) {
        out.push_str(&text[at..range.start]);
        for line in text[range.clone()].split('\n').skip(1) {
            out.push('\n');
            out.push_str(&line[..quotes(line).0]);
            out.push_str(&" ".repeat(indent));
        }
        at = range.end;
    }
    out + &text[at..]
}

#[cfg(test)]
mod tests {
    use super::without_comments;

    #[test]
    fn comments_leave_their_lines_empty() {
        let cases = [
            ("%%c\n\nd\n\n%%\n\ne", "\n\n\n\n\n\ne"),
            ("%%c%% d", "%%c%% d"),
            ("x %%\ny\n%%", "x %%\ny\n"),
            ("%% a\nb %% c", "\n c"),
            ("- a\n  %%\n  b\n  %%\n- c", "- a\n  \n  \n  \n- c"),
            ("- %%\n- a", "- \n- a"),
            ("> %%\n> a\n> %%\n> b", "> \n> \n> \n> b"),
            ("> %%\nb", "> \nb"),
            ("```\n%%\n```\n%%\na", "```\n%%\n```\n\n"),
            ("%%%\na\n%%%", "%%%\na\n%%%"),
        ];
        for (text, shown) in cases {
            assert_eq!(without_comments(text), shown, "{text:?}");
        }
    }
}
