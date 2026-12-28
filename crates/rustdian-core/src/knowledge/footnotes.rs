//! The footnotes of a note, wherever they are written (Fase 5 spec, §15).

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Footnote {
    /// In lower case, or `[inline0` for one written in the text.
    pub id: String,
    /// Bytes of the note with its contents.
    pub body: Range<usize>,
    /// Its contents without the indentation.
    pub text: String,
    pub used: bool,
}

impl Footnote {
    /// Contents to put at `body`, with `indent` before every line but the first.
    pub fn written(&self, text: &str, indent: &str) -> String {
        if self.id.starts_with('[') { text.to_owned() } else { text.replace('\n', &format!("\n{indent}")) }
    }
}

/// Drops a tab or up to four spaces.
fn unindented(line: &str) -> &str {
    line.strip_prefix('\t').unwrap_or_else(|| {
        let spaces = line.bytes().take(4).take_while(|byte| *byte == b' ').count();
        &line[spaces..]
    })
}

/// Those in use go first, as they appear in the text, and the rest as they are defined.
pub fn footnotes(markdown: &str) -> Vec<Footnote> {
    let mut found: Vec<Footnote> = Vec::new();
    let mut uses: Vec<(String, usize)> = Vec::new();
    let mut code: Vec<Range<usize>> = Vec::new();
    let mut texts: Vec<Range<usize>> = Vec::new();
    for (event, range) in Parser::new_ext(markdown, Options::ENABLE_FOOTNOTES | Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::FootnoteDefinition(name)) => {
                let id = name.to_lowercase();
                let source = &markdown[range.clone()];
                let Some(mark) = source.find("]:").filter(|_| !found.iter().any(|known| known.id == id)) else { continue };
                let source = source.trim_end();
                let start = mark + 2;
                let start = start + source.get(start..).unwrap_or_default().bytes().take_while(|byte| matches!(byte, b' ' | b'\t')).count();
                let body = range.start + start..range.start + start.max(source.len());
                let text = markdown[body.clone()].split('\n').enumerate();
                let text: Vec<_> = text.map(|(at, line)| if at == 0 { line } else { unindented(line) }).collect();
                found.push(Footnote { id, text: text.join("\n"), body, used: false });
            }
            Event::FootnoteReference(name) => uses.push((name.to_lowercase(), range.start)),
            Event::Code(_) => code.push(range),
            Event::Start(Tag::Paragraph | Tag::Heading { .. } | Tag::Item | Tag::TableCell) => texts.push(range),
            _ => {}
        }
    }
    // The parser does not know the ones written in the text: `^[so]`.
    let mut inline = 0;
    let mut from = 0;
    while let Some(at) = markdown[from..].find("^[").map(|at| at + from) {
        from = at + 2;
        let Some(text) = texts.iter().filter(|text| text.contains(&at)).min_by_key(|text| text.len()) else { continue };
        if markdown[..at].ends_with('\\') || code.iter().any(|code| code.contains(&at)) {
            continue;
        }
        let mut depth = 1;
        let end = markdown[from..text.end].char_indices().find(|(_, letter)| {
            depth += match letter { '[' => 1, ']' => -1, _ => 0 };
            depth == 0
        });
        let Some((len, _)) = end else { continue };
        let id = format!("[inline{inline}");
        inline += 1;
        uses.push((id.clone(), at));
        found.push(Footnote { id, body: from..from + len, text: markdown[from..from + len].to_owned(), used: true });
        from += len;
    }
    let first_use = |note: &Footnote| uses.iter().filter(|(id, _)| *id == note.id).map(|(_, at)| *at).min();
    found.sort_by_key(|note| (first_use(note).unwrap_or(usize::MAX), note.body.start));
    for note in &mut found {
        note.used = first_use(note).is_some();
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read from the panel of the original.
    #[test]
    fn footnotes_go_in_the_order_they_are_used() {
        let shown = |text: &str| footnotes(text).into_iter().map(|note| (note.id, note.text, note.used)).collect::<Vec<_>>();
        let row = |id: &str, text: &str, used| (id.to_owned(), text.to_owned(), used);
        assert_eq!(
            shown("a^[en **línea** x] b[^2] c[^1]\n\n[^1]: uno\n[^2]: dos\n"),
            [row("[inline0", "en **línea** x", true), row("2", "dos", true), row("1", "uno", true)]
        );
        assert_eq!(shown("a[^m]\n\n[^m]: p1\n\n    p2\n\n    - x\n    - y\n\nfuera\n"), [row("m", "p1\n\np2\n\n- x\n- y", true)]);
        assert_eq!(shown("`[^c]` [^c]\n\n> [^c]: en cita\n\n- [^d]: en lista\n"), [row("c", "en cita", true), row("d", "en lista", false)]);
        assert_eq!(shown("x[^v]\n\n[^v]:\n"), [row("v", "", true)]);
        assert_eq!(shown("x[^C] [^c]\n\n[^c]: baja\n"), [row("c", "baja", true)]);
        assert_eq!(shown("`^[no]` \\^[no] ^[sin cerrar"), []);
    }

    #[test]
    fn an_edited_footnote_keeps_its_indentation() {
        let note = "a[^m]\n\n[^m]: p1\n\n    p2\nfin\n";
        let found = &footnotes(note)[0];
        assert_eq!(found.text, "p1\n\np2\nfin");
        let mut edited = note.to_owned();
        edited.replace_range(found.body.clone(), &found.written("p1\n\np2\nfin\n\nnuevo", "\t"));
        assert_eq!(edited, "a[^m]\n\n[^m]: p1\n\t\n\tp2\n\tfin\n\t\n\tnuevo\n");
    }
}
