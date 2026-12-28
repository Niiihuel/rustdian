//! Reading mode, and the blocks that Live Preview shows already drawn: callouts, tables and embeds
//! (Fase 3 spec, §5). The text is drawn by `lines.rs`, like in the editor.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::iter::Peekable;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Styled,
    Window, canvas, div, img, prelude::FluentBuilder, rgb,
};
use pulldown_cmark::{CodeBlockKind, Event, OffsetIter, Options, Parser, Tag, TagEnd};
use rustdian_theme::{AppTheme, ObsidianIcon, ThemeMode, obsidian_icon};

use crate::zoom::{px, unzoomed};

use crate::editor_view::MarkdownEditorState;
use crate::controls::control_at;
use crate::images::{InlineImage, sizes_of};
use crate::lines::{ClickHandler, EditorClick, Line, Lines, SLOTS, Shared, Tint};
use crate::options::options;
use crate::table_view::{Beside, Blocks, CellRow, Spans, Table};
use crate::syntax::{HighlightKind, HighlightSpan, LineBlockKind, LineLink, LinkTarget, Mark, SyntaxAnalysis, analyze_html, analyze_inline, attribute, callout_head, highlight_code_block, style_of, tag_name, tags_in};

#[path = "html.rs"]
mod html;
pub(crate) use html::{closing, entity, is_block_tag, left_open};
use html::{HtmlTable, read_html};

/// What `![[target]]` shows.
pub enum Embed {
    Missing,
    /// One that is not shown inside notes, by its name.
    File(String),
    Image(PathBuf),
    Note { title: String, text: String },
    /// A canvas, by its name, and what draws it in the room it gets.
    Board { title: String, draw: Box<dyn Fn(&AppTheme) -> AnyElement> },
    /// Something that is used where it is, and what draws it with room for a button or without it.
    Live(Box<dyn Fn(bool) -> AnyElement>),
}

/// What a note needs from the application to be drawn.
/// The block of code of a base, as a target of `embed`.
pub(crate) fn base_block(code: &str) -> String {
    format!("```base\n{}", code.trim_end())
}

pub struct NoteContext<'a> {
    pub theme: &'a AppTheme,
    pub is_known: &'a dyn Fn(&str) -> bool,
    pub embed: &'a dyn Fn(&str) -> Embed,
    pub on_click: ClickHandler,
}

/// Lines of text that go together, already analyzed.
struct Leaf {
    lines: Vec<String>,
    syntax: SyntaxAnalysis,
}

enum Part {
    Text(Leaf),
    /// A note, or an image that is not there; the others are part of the text.
    Embed(String),
}

struct Item {
    task: Option<char>,
    row: usize,
    nodes: Vec<Node>,
}

enum Node {
    Heading(u8, Leaf),
    /// `true` when it has the space of a paragraph around it; in tight lists it does not.
    Paragraph(Vec<Part>, bool),
    Code(String, String),
    Quote(Vec<Node>),
    Callout { kind: String, title: Option<Leaf>, fold: Option<bool>, row: usize, nodes: Vec<Node> },
    List(Option<u64>, Vec<Item>),
    Rule,
    Table(Vec<f32>, Vec<Vec<Leaf>>),
    Footnotes(Vec<Vec<Node>>),
    Html(Html),
    /// A part that folds; `row` tells it apart.
    Details { summary: Leaf, open: bool, row: usize, nodes: Vec<Node> },
    HtmlTable(HtmlTable),
    /// `<dd>` and the like, with the space to its left and around it.
    Indented([f32; 2], Vec<Node>),
    /// A page inside the note.
    Frame { address: String, size: [f32; 2] },
    /// Lines with only a formula.
    Formula(Leaf),
    /// Where something is defined that shows elsewhere.
    Gone,
}

/// Text of an element of HTML.
struct Html {
    align: f32,
    /// Level of a title, or `None` for text.
    level: Option<u8>,
    /// Space of a paragraph around it.
    spaced: bool,
    text: Leaf,
}

pub(crate) fn draws_html(source: &str) -> bool {
    !read_html(source, 0).is_empty()
}

/// A note, or a part of one, read once.
pub(crate) struct Parsed {
    nodes: Vec<Node>,
    /// Row of the note where each of them starts.
    rows: Vec<usize>,
}

/// A place of the note that can be jumped to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Spot {
    Row(usize),
    Footnote(usize),
    /// The use `.1` of the footnote `.0`.
    Reference(usize, usize),
}

struct Reader<'a> {
    text: &'a str,
    events: Peekable<OffsetIter<'a>>,
    /// Row of the note where `text` starts.
    row: usize,
    footnotes: Vec<(String, Vec<Node>)>,
    /// Names of the footnotes, in the order they are used, and how many times.
    used: Vec<(String, usize)>,
    rows: Vec<usize>,
    depth: usize,
    /// The last place whose row was asked for, so as not to count again from the start.
    known: Cell<(usize, usize)>,
}

fn parse(text: &str, row: usize) -> Parsed {
    let text = &crate::comments::without_comments(text);
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_FOOTNOTES | Options::ENABLE_MATH;
    let mut reader =
        Reader { text, events: Parser::new_ext(text, options).into_offset_iter().peekable(), row, footnotes: Vec::new(), used: Vec::new(), rows: Vec::new(), depth: 0, known: Cell::default() };
    let mut nodes = reader.nodes();
    let mut notes = Vec::new();
    for (at, (name, uses)) in reader.used.iter().enumerate() {
        let written = reader.footnotes.iter().position(|(known, _)| known == name);
        let mut inside = written.map_or_else(Vec::new, |found| reader.footnotes.swap_remove(found).1);
        let last = match inside.last_mut() {
            Some(Node::Paragraph(parts, _)) => parts.last_mut(),
            _ => None,
        };
        match last {
            Some(Part::Text(text)) => add_back_links(text, at + 1, *uses),
            _ => {
                let mut text = leaf(vec![String::new()]);
                add_back_links(&mut text, at + 1, *uses);
                inside.push(Node::Paragraph(vec![Part::Text(text)], false));
            }
        }
        notes.push(inside);
    }
    if !notes.is_empty() {
        nodes.push(Node::Footnotes(notes));
        reader.rows.push(usize::MAX);
    }
    Parsed { nodes, rows: reader.rows }
}

/// Arrows from a footnote to where it is used.
fn add_back_links(text: &mut Leaf, note: usize, uses: usize) {
    let last = text.lines.len() - 1;
    for at in 0..uses {
        let line = &mut text.lines[last];
        let start = line.len();
        line.push_str("\u{21a9}\u{fe0e}");
        let range = start..line.len();
        text.syntax.line_spans[last].push(HighlightSpan { range: range.clone(), kind: HighlightKind::BackLink });
        text.syntax.line_links[last].push(LineLink { range, target: LinkTarget::FootnoteUse(note, at) });
    }
}

/// Whether an embed goes between the words, if its file is there.
fn names_image(target: &str) -> bool {
    rustdian_core::vault::is_image_file(std::path::Path::new(target.split('#').next().unwrap_or(target)))
}

fn leaf(lines: Vec<String>) -> Leaf {
    // `[[a#b]]` reads "a > b".
    let lines: Vec<String> = lines
        .into_iter()
        .map(|line| {
            let mut out = String::new();
            let mut rest = line.as_str();
            while let Some((before, after)) = rest.split_once("[[") {
                let Some((inner, tail)) = after.split_once("]]") else { break };
                // The nearest `[[` is the one that opens.
                if inner.contains("[[") {
                    out.push_str(before);
                    out.push_str("[[");
                    rest = after;
                    continue;
                }
                out.push_str(before);
                let shown = inner.trim_start_matches('#').replace('#', " > ");
                match inner.contains('#') && !inner.contains('|') && !before.ends_with('`') {
                    true => out.push_str(&format!("[[{inner}|{shown}]]")),
                    false => out.push_str(&format!("[[{inner}]]")),
                }
                rest = tail;
            }
            out + rest
        })
        .collect();
    let mut syntax = analyze_inline(&lines.join("\n"));
    for ((line, spans), links) in lines.iter().zip(&syntax.line_spans).zip(&mut syntax.line_links) {
        links.extend(spans.iter().filter(|span| span.kind == HighlightKind::Footnote).filter_map(|span| {
            let number = line[span.range.clone()].strip_prefix("[^")?.split([']', '-']).next()?.parse().ok()?;
            Some(LineLink { range: span.range.clone(), target: LinkTarget::Footnote(number) })
        }));
    }
    Leaf { lines, syntax }
}

/// Width and height, when they are written.
type Sizes = (Option<f32>, Option<f32>);

/// The target and size of `![[a|100]]` or `![100](a)` at the start of `text`, and how long it is.
pub(crate) fn embed_at(text: &str) -> Option<(String, Sizes, usize)> {
    let sizes = |alias: &str| alias.rsplit('|').next().and_then(sizes_of).map_or((None, None), |(width, height)| (Some(width).filter(|width| *width > 0.), height));
    if let Some(rest) = text.strip_prefix("![[") {
        let inner = &rest[..rest.find("]]")?];
        let (target, size) = inner.split_once('|').unwrap_or((inner, ""));
        // Inside a table `|` is written `\|`.
        return Some((target.trim_end_matches('\\').trim().to_owned(), sizes(size), inner.len() + 5));
    }
    let rest = text.strip_prefix("![")?;
    let (alt, after) = rest.split_once("](")?;
    let target = &after[..after.find(')')?];
    Some((target.replace("%20", " "), sizes(alt), alt.len() + target.len() + 5))
}

/// Cuts a text at its embeds, except those that `stays` leaves between the words.
fn parts(lines: Vec<String>, stays: &dyn Fn(&str) -> bool) -> Vec<Part> {
    let mut out = Vec::new();
    let mut text: Vec<String> = Vec::new();
    for line in lines {
        let mut rest = line.as_str();
        let mut from = 0;
        while let Some(found) = rest[from..].find("![").map(|at| at + from) {
            let Some((target, _, len)) = embed_at(&rest[found..]) else {
                from = found + 2;
                continue;
            };
            if stays(&target) {
                from = found + len;
                continue;
            }
            let before = &rest[..found];
            if !before.trim().is_empty() {
                text.push(before.to_owned());
            }
            if !text.is_empty() {
                out.push(Part::Text(leaf(std::mem::take(&mut text))));
            }
            out.push(Part::Embed(target));
            rest = &rest[found + len..];
            from = 0;
        }
        if !rest.trim().is_empty() {
            text.push(rest.to_owned());
        }
    }
    if !text.is_empty() {
        out.push(Part::Text(leaf(text)));
    }
    out
}

impl Reader<'_> {
    fn row_at(&self, byte: usize) -> usize {
        let (from, row) = self.known.get();
        let (from, row) = if from <= byte { (from, row) } else { (0, 0) };
        let row = row + self.text.as_bytes()[from..byte].iter().filter(|byte| **byte == b'\n').count();
        self.known.set((byte, row));
        self.row + row
    }

    /// Puts the numbers of the footnotes, and takes away those written in the text: `^[so]`.
    fn number_notes(&mut self, line: &str, names: &[String]) -> String {
        let mut out = String::new();
        let mut rest = line;
        while let Some(at) = rest.find(['`', '^', '[']) {
            out.push_str(&rest[..at]);
            rest = &rest[at..];
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            if ticks > 0 {
                let end = rest[ticks..].find(&rest[..ticks]).map_or(ticks, |end| end + ticks * 2);
                out.push_str(&rest[..end]);
                rest = &rest[end..];
                continue;
            }
            let closes = |from: usize| {
                let mut depth = 0;
                rest[from..].char_indices().find_map(|(at, c)| {
                    depth += i32::from(c == '[') - i32::from(c == ']');
                    (depth == 0).then_some(from + at)
                })
            };
            let name = if rest.starts_with("^[") {
                closes(1).filter(|end| *end > 2).map(|end| {
                    let name = format!("^{}", self.used.len());
                    self.footnotes.push((name.clone(), vec![Node::Paragraph(parts(vec![rest[2..end].to_owned()], &names_image), false)]));
                    (name, end + 1)
                })
            } else {
                let known = names.iter().find(|name| rest.starts_with(&format!("[^{name}]"))).cloned();
                // The parser does not tell about those without a definition.
                let missing = || {
                    let name = rest.strip_prefix("[^")?.split_once(']')?.0;
                    (!name.is_empty() && !name.contains(|c: char| c.is_whitespace() || c == '[')).then(|| name.to_owned())
                };
                known.or_else(missing).map(|name| (name.clone(), name.len() + 3))
            };
            let Some((name, len)) = name else {
                out.push_str(&rest[..1]);
                rest = &rest[1..];
                continue;
            };
            // One that is not defined shows its name.
            if !name.starts_with('^') && !self.text.contains(&format!("[^{name}]:")) {
                out.push_str(&name);
                rest = &rest[len..];
                continue;
            }
            let known = self.used.iter().position(|(known, _)| *known == name);
            let at = known.unwrap_or_else(|| {
                self.used.push((name, 0));
                self.used.len() - 1
            });
            let uses = &mut self.used[at].1;
            out.push_str(&if *uses == 0 { format!("[^{}]", at + 1) } else { format!("[^{}-{uses}]", at + 1) });
            *uses += 1;
            rest = &rest[len..];
        }
        out + rest
    }

    /// The source of the inline content up to the next block, a line at a time.
    fn inline(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut names = Vec::new();
        let mut line: Option<Range<usize>> = None;
        // The lines before this one, when they are read as one.
        let mut joined = String::new();
        while let Some((event, range)) = self.events.peek() {
            let range = range.clone();
            let mut grow = |from: usize, to: usize| match &mut line {
                Some(line) => line.end = line.end.max(to),
                None => line = Some(from..to),
            };
            if let Event::FootnoteReference(name) = event {
                names.push(name.to_string());
            }
            match event {
                Event::Start(Tag::Emphasis | Tag::Strong | Tag::Strikethrough | Tag::Link { .. } | Tag::Image { .. }) => {
                    grow(range.start, range.start);
                }
                Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link | TagEnd::Image) => {
                    grow(range.end, range.end);
                }
                Event::InlineHtml(html) if html.starts_with("<br") => {
                    lines.push(std::mem::take(&mut joined) + line.take().map_or("", |line| &self.text[line]));
                }
                Event::Text(_) | Event::Code(_) | Event::InlineHtml(_) | Event::FootnoteReference(_) | Event::InlineMath(_) | Event::DisplayMath(_) => grow(range.start, range.end),
                Event::SoftBreak if options().strict_line_breaks => {
                    joined.push_str(line.take().map_or("", |line| &self.text[line]));
                    joined.push(' ');
                }
                Event::SoftBreak | Event::HardBreak => {
                    lines.push(std::mem::take(&mut joined) + line.take().map_or("", |line| &self.text[line]));
                }
                _ => break,
            }
            self.events.next();
        }
        if let Some(line) = line {
            lines.push(joined + &self.text[line]);
        }
        for line in lines.iter_mut().filter(|line| line.contains('\n')) {
            *line = crate::math::one_line(line);
        }
        for line in lines.iter_mut().filter(|line| line.contains("[^") || line.contains("^[")) {
            *line = self.number_notes(line, &names);
        }
        // The name of the block, to link to it.
        if let Some(last) = lines.last_mut() {
            let word = last.trim_end().rfind([' ', '\t']).map_or(0, |space| space + 1);
            let name = last[word..].trim_end().strip_prefix('^');
            if name.is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) {
                last.truncate(last[..word].trim_end().len());
                if last.is_empty() {
                    lines.pop();
                }
            }
        }
        lines
    }

    /// Blocks up to the end of the one that contains them.
    fn nodes(&mut self) -> Vec<Node> {
        let mut out = Vec::new();
        self.depth += 1;
        while let Some((event, range)) = self.events.peek().cloned() {
            let row = if self.depth == 1 { self.row_at(range.start) } else { 0 };
            match event {
                Event::End(_) => {
                    self.events.next();
                    break;
                }
                Event::Start(Tag::Heading { level, .. }) => {
                    self.events.next();
                    let text = self.inline();
                    self.events.next();
                    out.push(Node::Heading(level as u8, leaf(text)));
                }
                Event::Start(Tag::Paragraph) => {
                    self.events.next();
                    let text = self.inline();
                    self.events.next();
                    let source = self.text[range].trim();
                    let alone = source.contains('\n') && source.strip_prefix("$$").and_then(|rest| rest.find("$$")).is_some_and(|end| end + 4 == source.len());
                    out.push(match text.as_slice() {
                        [] => Node::Gone,
                        [formula] if alone => Node::Formula(leaf(vec![formula.clone()])),
                        _ => Node::Paragraph(parts(text, &names_image), true),
                    });
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    self.events.next();
                    let mut code = String::new();
                    while let Some((Event::Text(text), _)) = self.events.peek() {
                        code.push_str(text);
                        self.events.next();
                    }
                    self.events.next();
                    let language = match kind {
                        CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").to_owned(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    out.push(Node::Code(language, code));
                }
                Event::Start(Tag::BlockQuote(_)) => {
                    self.events.next();
                    out.push(match self.callout(range) {
                        Some(callout) => {
                            self.skip_block();
                            callout
                        }
                        None => Node::Quote(self.nodes()),
                    });
                }
                Event::Start(Tag::List(first)) => {
                    self.events.next();
                    let mut items = Vec::new();
                    while let Some((Event::Start(Tag::Item), range)) = self.events.peek().cloned() {
                        self.events.next();
                        // Nested items can start at the end of the line above.
                        let source = self.text[range.clone()].trim_start();
                        let start = range.end - source.len();
                        // Obsidian has tasks with any sign in the brackets; the parser knows two.
                        let task = crate::lines::list_item(source.lines().next().unwrap_or("")).and_then(|item| item.task);
                        items.push(Item { task: task.map(|(_, state)| state), row: self.row_at(start), nodes: self.item() });
                    }
                    self.events.next();
                    out.push(Node::List(first, items));
                }
                Event::Start(Tag::Table(aligns)) => {
                    self.events.next();
                    let mut rows = Vec::new();
                    while matches!(self.events.peek(), Some((Event::Start(Tag::TableHead | Tag::TableRow), _))) {
                        self.events.next();
                        let mut cells = Vec::new();
                        while matches!(self.events.peek(), Some((Event::Start(Tag::TableCell), _))) {
                            self.events.next();
                            cells.push(leaf(vec![self.inline().join("<br>").replace("\\|", "|")]));
                            self.events.next();
                        }
                        self.events.next();
                        rows.push(cells);
                    }
                    self.events.next();
                    let aligns = aligns.iter().map(|align| match align {
                        pulldown_cmark::Alignment::Center => 0.5,
                        pulldown_cmark::Alignment::Right => 1.,
                        _ => 0.,
                    });
                    out.push(Node::Table(aligns.collect(), rows));
                }
                Event::Start(Tag::FootnoteDefinition(name)) => {
                    self.events.next();
                    let nodes = self.nodes();
                    self.footnotes.push((name.to_string(), nodes));
                    out.push(Node::Gone);
                }
                Event::Rule => {
                    self.events.next();
                    out.push(Node::Rule);
                }
                Event::Start(Tag::HtmlBlock) => {
                    self.events.next();
                    self.skip_block();
                    out.extend(read_html(&self.text[range.clone()], self.row_at(range.start)));
                }
                Event::Start(_) => {
                    self.events.next();
                    self.skip_block();
                }
                Event::Html(_) | Event::TaskListMarker(_) => {
                    self.events.next();
                }
                _ => {
                    let text = self.inline();
                    if text.is_empty() {
                        self.events.next();
                        continue;
                    }
                    out.push(Node::Paragraph(parts(text, &names_image), false));
                }
            }
            if self.depth == 1 {
                self.rows.resize(out.len(), row);
            }
        }
        self.depth -= 1;
        out
    }

    fn item(&mut self) -> Vec<Node> {
        let mut nodes = self.nodes();
        // The parser leaves signs it does not know, `[-]`, in the text.
        if let Some(Node::Paragraph(parts, _)) = nodes.first_mut()
            && let Some(Part::Text(text)) = parts.first_mut()
            && let Some(rest) = text.lines.first().and_then(|line| line.strip_prefix('['))
            && let Some(end) = rest.char_indices().nth(1).filter(|(at, c)| *c == ']' && rest[at + 1..].starts_with(' '))
        {
            let mut lines = text.lines.clone();
            lines[0] = rest[end.0 + 2..].to_owned();
            *text = leaf(lines);
        }
        nodes
    }

    /// Leaves behind the rest of the block that has just started.
    fn skip_block(&mut self) {
        let mut depth = 1;
        while depth > 0 {
            match self.events.next() {
                Some((Event::Start(_), _)) => depth += 1,
                Some((Event::End(_), _)) => depth -= 1,
                Some(_) => {}
                None => return,
            }
        }
    }

    fn callout(&self, range: Range<usize>) -> Option<Node> {
        let mut lines = self.text[range.clone()].lines().map(|line| {
            let line = line.trim_start();
            line.strip_prefix('>').map_or(line, |line| line.strip_prefix(' ').unwrap_or(line))
        });
        let (kind, rest) = callout_head(lines.next()?.trim_start())?;
        let (fold, title) = match rest.as_bytes().first() {
            Some(b'-') => (Some(true), &rest[1..]),
            Some(b'+') => (Some(false), &rest[1..]),
            _ => (None, rest),
        };
        let row = self.row_at(range.start);
        let body = lines.collect::<Vec<_>>().join("\n");
        let title = title.trim();
        Some(Node::Callout {
            kind: kind.to_lowercase(),
            title: (!title.is_empty()).then(|| leaf(vec![title.to_owned()])),
            fold,
            row,
            nodes: parse(&body, row + 1).nodes,
        })
    }
}

/// Icon and color of a type of callout.
fn callout_look(kind: &str, theme: &AppTheme) -> (ObsidianIcon, Hsla) {
    let dark = theme.mode == ThemeMode::Dark;
    let pick = |on_dark: u32, on_light: u32| rgb(if dark { on_dark } else { on_light }).into();
    let blue = pick(0x027aff, 0x086ddd);
    let cyan = pick(0x53dfdd, 0x00bfbc);
    let red = pick(0xfb464c, 0xe93147);
    let orange = pick(0xe9973f, 0xec7500);
    match kind {
        "abstract" | "summary" | "tldr" => (ObsidianIcon::ClipboardList, cyan),
        "info" => (ObsidianIcon::Info, blue),
        "todo" => (ObsidianIcon::CheckCircle, blue),
        "tip" | "hint" | "important" => (ObsidianIcon::Flame, cyan),
        "success" | "check" | "done" => (ObsidianIcon::Check, pick(0x44cf6e, 0x08b94e)),
        "question" | "help" | "faq" => (ObsidianIcon::HelpCircle, orange),
        "warning" | "caution" | "attention" => (ObsidianIcon::AlertTriangle, orange),
        "failure" | "fail" | "missing" => (ObsidianIcon::X, red),
        "danger" | "error" => (ObsidianIcon::Zap, red),
        "bug" => (ObsidianIcon::Bug, red),
        "example" => (ObsidianIcon::List, pick(0xa882ff, 0x7852ee)),
        "quote" | "cite" => (ObsidianIcon::Quote, rgb(0x9e9e9e).into()),
        _ => (ObsidianIcon::Pencil, blue),
    }
}

/// The note from `first_line` on, as it reads.
pub fn render_reading_content(state: &MarkdownEditorState, first_line: usize, ctx: &NoteContext) -> Vec<AnyElement> {
    let text = state.doc.text();
    let start = if first_line < state.doc.len_lines() { state.doc.line_start_byte(first_line) } else { text.len() };
    let renderer = Renderer { reading: true, ..Renderer::new(ctx, state) };
    let (shared, painted) = (renderer.shared.clone(), renderer.shared.clone());
    let color = ctx.theme.colors.highlight_background;
    let clear = canvas(
        move |bounds, _, _| {
            shared.start_frame(bounds.top());
            shared.find.borrow_mut().seen = 0;
        },
        move |_, _, window, _| painted.paint_flash(color, window),
    )
    .absolute()
    .size_0();
    let mut out = vec![clear.into_any_element()];
    out.extend(renderer.note(&text[start..], first_line));
    // The space under the last block.
    let end = renderer.spot(Spot::Row(text.trim_end().lines().count()));
    out.push(div().relative().h(px(GAP)).flex_shrink_0().children(end).into_any_element());
    let shared = renderer.shared.clone();
    out.push(canvas(move |_, window, _| shared.go_to_sought(window), |_, _, _, _| {}).absolute().size_0().into_any_element());
    renderer.shared.keep(0, renderer.slot.get());
    out
}

pub(crate) struct Renderer<'a> {
    pub ctx: &'a NoteContext<'a>,
    pub theme: Rc<AppTheme>,
    pub shared: Shared,
    /// Rows of the callouts that are not as their note says.
    pub toggled: &'a BTreeSet<usize>,
    /// Tells apart the lines of a frame.
    pub slot: Cell<usize>,
    pub depth: usize,
    /// The whole note is being read, not a block of the editor.
    pub reading: bool,
    pub menu: bool,
    /// HTML between the lines of the editor, which keeps the look of a browser.
    pub raw: Cell<bool>,
    /// What a press on the text does, while it is edited.
    pub press: Option<Press>,
}

pub(crate) type Press = Rc<dyn Fn(&gpui::MouseDownEvent, &mut Window, &mut App)>;

const GAP: f32 = 16.;

impl<'a> Renderer<'a> {
    pub fn new(ctx: &'a NoteContext<'a>, state: &'a MarkdownEditorState) -> Self {
        let (shared, toggled) = state.blocks();
        Self { ctx, theme: Rc::new(ctx.theme.clone()), shared, toggled, slot: Cell::new(SLOTS), depth: 0, reading: false, menu: false, raw: Cell::default(), press: None }
    }

    pub fn next_slot(&self) -> usize {
        self.slot.replace(self.slot.get() + 1)
    }

    pub fn note(&self, text: &str, row: usize) -> Vec<AnyElement> {
        let mut hash = std::hash::DefaultHasher::new();
        (text, row).hash(&mut hash);
        let key = hash.finish();
        let known = self.shared.parsed.borrow().get(&key).cloned();
        let parsed = known.unwrap_or_else(|| {
            let fresh = Rc::new(parse(text, row));
            let mut parsed = self.shared.parsed.borrow_mut();
            if parsed.len() > 64 {
                parsed.clear();
            }
            parsed.insert(key, fresh.clone());
            fresh
        });
        let rows = (self.reading && self.depth == 0).then_some(parsed.rows.as_slice());
        self.nodes_at(&parsed.nodes, false, rows)
    }

    /// Notes where its container is, to jump there.
    fn spot(&self, spot: Spot) -> Option<AnyElement> {
        let shared = self.shared.clone();
        (self.reading && self.depth == 0)
            .then(|| canvas(move |bounds, _, _| shared.spots.borrow_mut().push((spot, bounds)), |_, _, _, _| {}).absolute().inset_0().size_full().into_any_element())
    }

    fn scale(&self, value: f32) -> Pixels {
        self.theme.typography.text_size * (value / self.theme.settings.base_note_font_size)
    }

    fn line(&self, leaf: &Leaf, at: usize) -> Line {
        let slot = self.next_slot();
        let links = leaf.syntax.line_links.get(at).cloned().unwrap_or_default();
        let missing = |target: &LinkTarget| matches!(target, LinkTarget::Note(note) if !(self.ctx.is_known)(note));
        let line = Line {
            slot,
            text: leaf.lines[at].clone(),
            spans: leaf.syntax.line_spans.get(at).cloned().unwrap_or_default(),
            marks: leaf.syntax.line_marks.get(at).cloned().unwrap_or_default(),
            missing: links.iter().enumerate().filter(|(_, link)| missing(&link.target)).map(|(index, _)| index).collect(),
            links,
            live: true,
            reading: true,
            ..Line::default()
        };
        self.with_images(line, None)
    }

    /// The file of an image of the note.
    pub fn image(&self, target: &str) -> Option<PathBuf> {
        match (self.ctx.embed)(Some(target).filter(|target| names_image(target))?) {
            Embed::Image(path) => Some(path),
            _ => None,
        }
    }

    /// Finds the images of a line. `state`: that of the note, while it is edited.
    pub fn with_images(&self, mut line: Line, state: Option<&MarkdownEditorState>) -> Line {
        if !line.live || matches!(line.kind, LineBlockKind::CodeFence | LineBlockKind::CodeBody) {
            return line;
        }
        let (selected, open) = state.map_or((None, None), |state| (state.ringed_image(self.menu), state.open_image()));
        let (mut at, mut tags) = (0, Vec::new());
        let next = |text: &str, at: usize| ["![", "<img ", "<button", "<input", "<select", "<textarea", "<progress", "<meter"].iter().filter_map(|mark| text[at..].find(mark)).min().map(|found| found + at);
        while let Some(found) = next(&line.text, at) {
            at = found + 2;
            let literal = |span: &HighlightSpan| matches!(span.kind, HighlightKind::InlineCode | HighlightKind::Comment | HighlightKind::Formula(_)) && span.range.contains(&found);
            if line.spans.iter().any(literal) {
                continue;
            }
            if line.text[found..].starts_with('<') {
                at = self.html_image(&mut line, found);
                tags.push(found..at);
                continue;
            }
            let Some((target, mut sizes, len)) = embed_at(&line.text[found..]) else { continue };
            let Some(path) = self.image(&target) else { continue };
            at = found + len;
            let bytes = line.start + found..line.start + at;
            let dragged = state.and_then(|state| state.dragged_width(bytes.start));
            if dragged.is_some() {
                sizes = (dragged, None);
            }
            let image = InlineImage { range: found..at, path: path.into(), sizes, selected: selected.as_ref() == Some(&bytes), resizing: dragged.is_some(), html: false, share: None, control: None };
            // While its source is edited its end moves.
            if open.as_ref().is_some_and(|open| open.start == bytes.start) {
                line.below = Some(image);
            } else {
                line.images.push(image);
            }
        }
        let whole = line.images.iter().map(|image| &image.range).chain(&tags);
        let within = |link: &LineLink| whole.clone().any(|range| range.start <= link.range.start && link.range.end <= range.end);
        let kept: Vec<usize> = (0..line.links.len()).filter(|at| !within(&line.links[*at])).collect();
        if kept.len() < line.links.len() {
            line.missing = (0..kept.len()).filter(|at| line.missing.contains(&kept[*at])).collect();
            line.links = kept.into_iter().map(|at| line.links[at].clone()).collect();
        }
        line
    }

    /// The `<img>`, or the control, that starts at a byte of a line; returns where to go on from.
    /// shortcut: one from the web or that is not in the vault shows its `alt` text, without the broken picture of the original.
    fn html_image(&self, line: &mut Line, start: usize) -> usize {
        let control = control_at(&line.text[start..]);
        let written = control.as_ref().map(|(_, len)| *len).or_else(|| line.text[start..].starts_with("<img ").then(|| line.text[start..].find('>').map(|end| end + 1))?);
        let Some(end) = written.map(|len| start + len) else { return start + 1 };
        let range = start..end;
        if crate::lines::reached(&line.selection, &(line.start + start..line.start + end)) {
            return end;
        }
        if let Some((control, _)) = control {
            line.images.push(InlineImage { range, path: std::path::Path::new("").into(), sizes: (None, None), selected: false, resizing: false, html: true, share: None, control: Some(Rc::new(control)) });
            return end;
        }
        let tag = line.text[range.clone()].to_owned();
        if let Some(path) = attribute(&tag, "src").and_then(|source| self.image(source)) {
            let size = |name: &str| style_of(&tag, name).or(attribute(&tag, name)).map(str::trim);
            let number = |text: &str| text.trim_end_matches("px").parse::<f32>().ok().filter(|size| *size > 0.);
            let share = size("width").and_then(|width| width.strip_suffix('%')?.parse::<f32>().ok()).map(|share| share / 100.);
            let sizes = (size("width").and_then(number), size("height").and_then(number));
            line.images.push(InlineImage { range, path: path.into(), sizes, selected: false, resizing: false, html: true, share, control: None });
            return end;
        }
        let alt = attribute(&tag, "alt").map_or(end..end, |alt| {
            let at = start + (alt.as_ptr() as usize - tag.as_ptr() as usize);
            at..at + alt.len()
        });
        let owner = line.start + start..line.start + end;
        line.marks.extend([start..alt.start, alt.end..end].into_iter().filter(|part| !part.is_empty()).map(|range| Mark { range, owner: owner.clone() }));
        line.spans.retain(|span| span.range.start < start || span.range.end > end);
        end
    }

    fn lines(&self, lines: Vec<Line>) -> Lines {
        Lines {
            tracked: false,
            read: self.reading,
            fit: false,
            lines: Rc::new(lines.into_iter().map(Rc::new).collect()),
            shared: self.shared.clone(),
            theme: self.theme.clone(),
            gutter: None,
            carets: Rc::default(),
            blink: false,
            head: 0,
            flash: None,
            on_click: Some(self.ctx.on_click.clone()),
        }
    }

    fn text_of(&self, leaf: &Leaf, kind: LineBlockKind, done: bool, tight: bool) -> AnyElement {
        let last = leaf.lines.len() - 1;
        let lines = (0..=last).map(|at| Line { kind, done, tight, ends: [at == 0 && !tight, at == last && !tight], ..self.line(leaf, at) });
        self.lines(lines.collect()).into_any_element()
    }

    /// The space around a node that is not a title.
    fn gap(&self, node: &Node) -> f32 {
        match node {
            Node::Gone | Node::Paragraph(_, false) | Node::Table(..) | Node::HtmlTable(_) | Node::Details { .. } | Node::Frame { .. } => 0.,
            Node::Html(Html { level: None, spaced: false, .. }) => 0.,
            Node::Indented([_, around], _) => *around,
            Node::Rule if self.raw.get() => 0.,
            Node::Rule | Node::Footnotes(_) => GAP * 2.,
            Node::Formula(_) => GAP * 0.7,
            _ => GAP,
        }
    }

    /// Nodes that keep the space around the first and the last.
    fn spaced_nodes(&self, nodes: &[Node]) -> AnyElement {
        let gap = |node: Option<&Node>| px(node.map_or(0., |node| self.gap(node)));
        div().w_full().pt(gap(nodes.first())).pb(gap(nodes.last())).children(self.nodes(nodes, false)).into_any_element()
    }

    /// `nested` drops the space around lists.
    fn nodes(&self, nodes: &[Node], nested: bool) -> Vec<AnyElement> {
        self.nodes_at(nodes, nested, None)
    }

    fn nodes_at(&self, nodes: &[Node], nested: bool, rows: Option<&[usize]>) -> Vec<AnyElement> {
        let mut out = Vec::with_capacity(nodes.len());
        let mut below = 0.;
        for (at, node) in nodes.iter().enumerate() {
            let heading = |node: Option<&Node>| matches!(node, Some(Node::Heading(..)));
            let previous = at.checked_sub(1).and_then(|at| nodes.get(at));
            let (above, after) = match node {
                Node::Gone => continue,
                Node::Heading(..) => (if heading(previous) || matches!(previous, Some(Node::Gone)) { GAP } else { GAP * 2.5 }, GAP),
                Node::List(..) if nested => (0., 0.),
                node => [self.gap(node); 2].into(),
            };
            let gap = match node {
                // A table has its space inside, and there is none at the start of a note.
                Node::Table(..) | Node::HtmlTable(_) if out.is_empty() && rows.is_some() => -GAP,
                _ if out.is_empty() => 0.,
                _ => f32::max(above, below),
            };
            below = after;
            let spot = rows.and_then(|rows| self.spot(Spot::Row(rows[at])));
            out.push(div().relative().w_full().flex_shrink_0().mt(px(gap)).children(spot).child(self.node(node, false)).into_any_element());
        }
        out
    }

    fn node(&self, node: &Node, done: bool) -> AnyElement {
        let colors = &self.theme.colors;
        match node {
            Node::Heading(level, text) => self.text_of(text, LineBlockKind::Heading(*level), false, false),
            Node::Paragraph(parts, spaced) => self.parts(parts, LineBlockKind::Normal, done, !spaced),
            // Without the room that the lines of code have at their sides.
            Node::Code(_, code) if self.raw.get() => div().mx(px(-16.)).child(self.code_lines("", code)).into_any_element(),
            Node::Code(language, code) if language == "base" => self.embed(&base_block(code)),
            Node::Code(language, code) => self.code(language, code),
            Node::Quote(nodes) if self.raw.get() => div().mx(px(40.)).children(self.nodes(nodes, false)).into_any_element(),
            Node::Quote(nodes) => div()
                .border_l_2()
                .border_color(colors.interactive_accent)
                .pl(px(24.))
                .children(self.nodes(nodes, false))
                .into_any_element(),
            Node::Callout { kind, title, fold, row, nodes } => self.callout(kind, title.as_ref(), *fold, *row, nodes),
            Node::List(first, items) => self.list(*first, items, [false; 2]),
            Node::Html(html) => {
                let kind = html.level.map_or(LineBlockKind::Normal, LineBlockKind::Heading);
                self.lines((0..html.text.lines.len()).map(|at| Line { kind, align: html.align, ..self.line(&html.text, at) }).collect()).into_any_element()
            }
            Node::Details { summary, open, row, nodes } => self.details(summary, *open, *row, nodes),
            Node::Indented([left, _], nodes) => div().ml(px(*left)).children(self.nodes(nodes, false)).into_any_element(),
            Node::Frame { address, size } => {
                let link = Some(address.clone()).filter(|address| address.starts_with("https://") || address.starts_with("http://"));
                let text = if address.is_empty() { "Página incrustada".to_owned() } else { address.clone() };
                let link = link.map(|address| EditorClick::Link(LinkTarget::Url(address)));
                div().w(px(size[0])).max_w_full().h(px(size[1])).child(self.box_with(text, link, false)).into_any_element()
            }
            Node::HtmlTable(table) => {
                let empty = leaf(vec![String::new()]);
                let mut blocks = Blocks::new();
                let rows = table.rows.iter().enumerate().map(|(row, cells)| {
                    let cells = cells.iter().enumerate().map(|(column, cell)| {
                        let line = |leaf: &Leaf| Line { align: cell.align, tint: Some(self.cell_tint(cell.header)), ..self.line(leaf, 0) };
                        match cell.nodes.as_slice() {
                            [] => Rc::new(line(&empty)),
                            [Node::Html(Html { level: None, spaced: false, text, .. })] if text.lines.len() == 1 => Rc::new(line(text)),
                            nodes => {
                                let line = line(&empty);
                                blocks.insert((row, column), self.stack(nodes, &line));
                                Rc::new(line)
                            }
                        }
                    });
                    cells.collect()
                });
                let rows = rows.collect();
                self.table(rows, blocks, table.spans.clone(), table.caption)
            }
            Node::Formula(text) => self.text_of(text, LineBlockKind::Normal, false, false),
            Node::Gone => div().into_any_element(),
            Node::Rule => div().h(px(2.)).w_full().bg(colors.background_modifier_border).into_any_element(),
            Node::Table(aligns, rows) => {
                let cell = |row: usize, column: usize, leaf: &Leaf| {
                    Rc::new(Line {
                        align: aligns.get(column).copied().unwrap_or_default(),
                        tint: Some(self.cell_tint(row == 0)),
                        ..self.line(leaf, 0)
                    })
                };
                let rows = rows.iter().enumerate().map(|(row, cells)| cells.iter().enumerate().map(|(column, leaf)| cell(row, column, leaf)).collect());
                let rows: Vec<Vec<_>> = rows.collect();
                let blocks = self.cell_blocks(&rows);
                self.table(rows, blocks, Spans::new(), false)
            }
            Node::Footnotes(notes) => {
                let items = notes.iter().enumerate().map(|(at, nodes)| {
                    div()
                        .relative()
                        .ml(px(26.5))
                        .py(px(1.05))
                        .children(self.spot(Spot::Footnote(at + 1)))
                        .child(self.number(&format!("{}.", at + 1), LineBlockKind::Footnote))
                        .children(nodes.iter().map(|node| match node {
                            Node::Paragraph(parts, _) => self.parts(parts, LineBlockKind::Footnote, false, false),
                            node => self.node(node, false),
                        }))
                });
                div()
                    .child(div().h(px(2.)).w_full().mb(px(GAP * 2.)).bg(colors.background_modifier_border))
                    .children(items.collect::<Vec<_>>())
                    .into_any_element()
            }
        }
    }

    pub fn cell_tint(&self, header: bool) -> Tint {
        Tint {
            color: self.theme.colors.text_normal,
            weight: if header { FontWeight::SEMIBOLD } else { FontWeight::NORMAL },
            height: self.scale(20.8),
        }
    }

    /// What the cells with blocks of HTML show, unless their source is being edited.
    pub fn cell_blocks(&self, rows: &[Vec<Rc<Line>>]) -> Blocks {
        let cells = rows.iter().enumerate().flat_map(|(row, cells)| cells.iter().enumerate().map(move |(column, cell)| ((row, column), cell)));
        cells.filter(|(_, cell)| !cell.touched_here(0..cell.text.len())).filter_map(|(at, cell)| Some((at, self.stack(&html::cell_blocks(&cell.text)?, cell)))).collect()
    }

    /// Blocks inside a cell, as rows with the space over each; the last one can be only space.
    fn stack(&self, nodes: &[Node], cell: &Line) -> Vec<CellRow> {
        let mut out = Vec::new();
        let mut gap = 0.;
        self.stack_nodes(nodes, cell, 0., &mut gap, false, &mut out);
        out.push(CellRow { above: gap, left: 0., line: None, beside: None });
        out
    }

    fn stack_nodes(&self, nodes: &[Node], cell: &Line, left: f32, gap: &mut f32, nested: bool, out: &mut Vec<CellRow>) {
        let line = |leaf: &Leaf, at: usize| Line { align: cell.align, tint: cell.tint.clone(), ..self.line(leaf, at) };
        for node in nodes {
            let around = match node {
                Node::List(..) if nested => 0.,
                Node::Rule if !self.reading => 0.,
                _ => self.gap(node),
            };
            *gap = gap.max(around);
            let mut push = |gap: &mut f32, left: f32, line: Option<Line>, beside: Option<Beside>| {
                out.push(CellRow { above: std::mem::take(gap), left, line: line.map(Rc::new), beside });
            };
            match node {
                Node::Html(Html { level, text, .. }) => {
                    let kind = level.map_or(LineBlockKind::Normal, LineBlockKind::Heading);
                    let tint = cell.tint.clone().filter(|_| level.is_none());
                    (0..text.lines.len()).for_each(|at| push(gap, left, Some(Line { kind, tint: tint.clone(), ..line(text, at) }), None));
                }
                Node::List(first, items) => {
                    let left = left + if self.raw.get() { 40. } else { 30.28 };
                    for (at, item) in items.iter().enumerate() {
                        *gap += 1.2;
                        let start = out.len();
                        self.stack_nodes(&item.nodes, cell, left, gap, true, out);
                        if out.len() == start {
                            out.push(CellRow { above: std::mem::take(gap), left, line: Some(Rc::new(line(&leaf(vec![String::new()]), 0))), beside: None });
                        }
                        out[start].beside = Some(match first {
                            Some(first) => Beside::Number(Rc::new(Line { tint: cell.tint.clone(), ..self.number_line(&format!("{}.", first + at as u64), LineBlockKind::Normal) })),
                            None => Beside::Bullet,
                        });
                        *gap += 1.2;
                    }
                    *gap += around;
                    continue;
                }
                Node::Rule => push(gap, left, None, Some(Beside::Rule)),
                Node::Quote(nodes) => self.stack_nodes(nodes, cell, left + if self.raw.get() { 40. } else { 24. }, gap, false, out),
                Node::Indented([indent, _], nodes) => self.stack_nodes(nodes, cell, left + indent, gap, false, out),
                Node::Details { summary, nodes, .. } => {
                    // shortcut: it does not fold inside a cell.
                    push(gap, left, Some(line(summary, 0)), None);
                    self.stack_nodes(nodes, cell, left, gap, false, out);
                }
                Node::Code(_, code) => {
                    let text = Leaf { syntax: SyntaxAnalysis::default(), lines: code.trim_end_matches('\n').split('\n').map(str::to_owned).collect() };
                    (0..text.lines.len()).for_each(|at| push(gap, left, Some(line(&text, at)), None));
                }
                Node::HtmlTable(table) => table.rows.iter().flatten().for_each(|inner| self.stack_nodes(&inner.nodes, cell, left, gap, false, out)),
                Node::Frame { address, .. } => push(gap, left, Some(line(&leaf(vec![address.clone()]), 0)), None),
                _ => {}
            }
            *gap = gap.max(around);
        }
    }

    /// The outside space is part of it, so it does not merge with that of its neighbours.
    fn table(&self, rows: Vec<Vec<Rc<Line>>>, blocks: Blocks, spans: Spans, caption: bool) -> AnyElement {
        let table = Table { rows: Rc::new(rows), blocks: Rc::new(blocks), spans: Rc::new(spans), caption, lines: self.lines(Vec::new()), editable: None, picked: None, drag: None };
        div().w_full().py(px(if self.raw.get() { 0. } else { GAP })).child(table).into_any_element()
    }

    fn parts(&self, parts: &[Part], kind: LineBlockKind, done: bool, tight: bool) -> AnyElement {
        // An image that is not there gets a box of its own.
        let split = |text: &Leaf| {
            let lost = text.lines.iter().any(|line| line.contains("![")) .then(|| self::parts(text.lines.clone(), &|target| self.image(target).is_some()));
            lost.filter(|parts| parts.iter().any(|part| matches!(part, Part::Embed(_))))
        };
        let parts = parts.iter().flat_map(|part| match part {
            Part::Text(text) => match split(text) {
                None => vec![self.text_of(text, kind, done, tight)],
                Some(parts) => parts.iter().map(|part| match part {
                    Part::Text(text) => self.text_of(text, kind, done, tight),
                    Part::Embed(target) => self.embed(target),
                }).collect(),
            },
            Part::Embed(target) => vec![self.embed(target)],
        });
        div().w_full().flex().flex_col().children(parts.collect::<Vec<_>>()).into_any_element()
    }

    /// Shown over a callout while the pointer is on it.
    pub fn edit_button(&self) -> Option<AnyElement> {
        let hover = self.theme.colors.background_modifier_hover;
        let button = div()
            .absolute()
            .top(px(4.))
            .right(px(4.))
            .w(px(28.))
            .h(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(self.theme.radius.s)
            .invisible()
            .group_hover("block", |el| el.visible())
            .hover(move |el| el.bg(hover))
            .child(obsidian_icon(ObsidianIcon::CodeTwo, px(16.), self.theme.colors.text_muted));
        Some(button.into_any_element())
    }

    /// HTML between the lines of the editor.
    pub fn html_block(&self, source: &str, row: usize) -> AnyElement {
        self.raw.set(true);
        let block = self.spaced_nodes(&read_html(source, row));
        self.raw.set(false);
        block
    }

    fn details(&self, summary: &Leaf, open: bool, row: usize, nodes: &[Node]) -> AnyElement {
        let open = open != self.toggled.contains(&row);
        let on_click = self.ctx.on_click.clone();
        let color = self.theme.colors.text_normal;
        let arrow = canvas(|_, _, _| {}, move |bounds, _, window, _| {
            let corners: [(f32, f32); 3] = if open { [(0., 1.), (10., 1.), (5., 9.)] } else { [(0., 0.), (9., 5.), (0., 10.)] };
            let [first, second, third] = corners.map(|(x, y)| bounds.origin + gpui::point(px(x), px(y)));
            let mut path = gpui::PathBuilder::fill();
            path.move_to(first);
            path.line_to(second);
            path.line_to(third);
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        })
        .size(px(10.));
        let head = div().w_full().flex().items_start().child(div().flex_shrink_0().w(px(17.)).pt(px(7.)).child(arrow)).child(div().flex_1().min_w_0().child(self.text_of(summary, LineBlockKind::Normal, false, false)));
        let head = head.on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            on_click(EditorClick::Fold(row), window, cx);
        });
        div().w_full().child(head).when(open, |el| el.child(self.spaced_nodes(nodes))).into_any_element()
    }

    /// A formula between the lines of the editor.
    pub fn formula(&self, source: &str) -> AnyElement {
        let leaf = leaf(vec![format!("$${source}$$")]);
        self.lines(vec![Line { reading: false, ..self.line(&leaf, 0) }]).into_any_element()
    }

    /// A box that says something about a file; pressing it follows the link to it.
    fn file_box(&self, text: String, link: Option<&str>, icon: bool) -> AnyElement {
        self.box_with(text, link.map(|target| EditorClick::Link(LinkTarget::Note(target.to_owned()))), icon)
    }

    fn box_with(&self, text: String, link: Option<EditorClick>, icon: bool) -> AnyElement {
        let colors = &self.theme.colors;
        let (muted, hover) = (colors.text_muted, (colors.text_normal, colors.background_secondary));
        let on_click = self.ctx.on_click.clone();
        let content = div()
            .flex_1()
            .p(px(8.))
            .rounded(self.theme.radius.m)
            .bg(colors.code_background)
            .text_size(self.scale(14.))
            .line_height(self.scale(21.))
            .text_color(muted)
            .flex()
            .justify_center()
            .items_center()
            .gap(px(8.))
            .children(icon.then(|| obsidian_icon(ObsidianIcon::File, px(18.), muted)))
            .child(text)
            .when_some(link, |el, link| {
                el.cursor_pointer().hover(move |el| el.text_color(hover.0).bg(hover.1)).on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    on_click(link.clone(), window, cx);
                })
            });
        div().size_full().flex().child(content).into_any_element()
    }

    pub fn embed(&self, target: &str) -> AnyElement {
        let colors = &self.theme.colors;
        // shortcut: a note inside itself stops at the third level; a real limit would follow the names.
        let found = if self.depth < 3 { (self.ctx.embed)(target) } else { Embed::Missing };
        match found {
            Embed::Missing => {
                let extension = target.split('#').next().and_then(|path| path.rsplit('/').next()?.rsplit_once('.')).map_or("", |(_, extension)| extension);
                match self.depth < 3 && matches!(extension, "" | "md" | "canvas" | "base") {
                    true => self.file_box(format!("\"{target}\" no se ha creado todavía. Haga clic para crearla."), Some(target), false),
                    false => self.file_box(format!("No se encontró “{target}”."), None, false),
                }
            }
            Embed::File(name) => self.file_box(name, Some(target), true),
            Embed::Board { title, draw } => {
                let on_click = self.ctx.on_click.clone();
                let link = EditorClick::Link(LinkTarget::Note(target.to_owned()));
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        on_click(link.clone(), window, cx);
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .pb(px(8.))
                            .text_size(self.theme.typography.text_size)
                            .line_height(self.scale(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_normal)
                            .child(obsidian_icon(ObsidianIcon::LayoutDashboard, px(16.), colors.text_muted))
                            .child(title),
                    )
                    // The original leaves under it what the line of a picture has.
                    .child(div().w_full().h(px(400.)).mb(px(6.)).child(draw(&self.theme)))
                    .into_any_element()
            }
            Embed::Live(draw) => {
                let colors = (colors.background_primary, colors.background_modifier_hover, colors.text_normal);
                let button = (!self.reading).then(|| {
                    // It is over the block, so it gives its press to the editor, which selects the source.
                    let press = self.press.clone();
                    let button = div().absolute().top(px(7.)).right(px(5.)).w(px(28.)).h(px(24.)).flex().items_center().justify_center().rounded(self.theme.radius.s);
                    button.occlude().on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| if let Some(press) = &press { press(event, window, cx) }).cursor_pointer().bg(colors.0).hover(move |el| el.bg(colors.1)).child(obsidian_icon(ObsidianIcon::CodeTwo, px(16.), colors.2))
                });
                div().relative().w_full().child(draw(button.is_some())).children(button).into_any_element()
            }
            // Only one without a known extension gets here.
            Embed::Image(path) => div().flex().w_full().child(img(path).max_w_full()).into_any_element(),
            Embed::Note { title, text } => {
                let inner = Renderer {
                    ctx: self.ctx,
                    theme: self.theme.clone(),
                    shared: self.shared.clone(),
                    toggled: self.toggled,
                    slot: self.slot.clone(),
                    depth: self.depth + 1,
                    reading: true,
                    menu: false,
                    raw: Cell::default(),
                    press: None,
                };
                let body = inner.note(&text, usize::MAX / 4);
                self.slot.set(inner.slot.get());
                let on_click = self.ctx.on_click.clone();
                let link = EditorClick::Link(LinkTarget::Note(target.to_owned()));
                let hover = colors.background_modifier_hover;
                div()
                    .relative()
                    .w_full()
                    .pl(px(24.))
                    .pr(px(10.))
                    .border_l_2()
                    .border_color(colors.interactive_accent)
                    .child(
                        div()
                            .text_size(self.theme.typography.text_size)
                            .line_height(self.scale(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.text_normal)
                            .child(title),
                    )
                    .children(body)
                    .child(
                        div()
                            .absolute()
                            .top(px(4.))
                            .right(px(4.))
                            .p(px(4.))
                            .rounded(self.theme.radius.s)
                            .cursor_pointer()
                            .hover(move |el| el.bg(hover))
                            .child(obsidian_icon(ObsidianIcon::MaximizeTwo, px(16.), colors.text_muted))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                cx.stop_propagation();
                                on_click(link.clone(), window, cx);
                            }),
                    )
                    .into_any_element()
            }
        }
    }

    fn code_lines(&self, language: &str, code: &str) -> Lines {
        let colors = &self.theme.colors;
        let code = code.strip_suffix('\n').unwrap_or(code);
        let spans = highlight_code_block(language, code);
        let tint = Tint { color: colors.text_normal, weight: FontWeight::NORMAL, height: self.scale(24.) };
        let lines = code.split('\n').enumerate().map(|(at, text)| {
            Line {
                slot: self.next_slot(),
                text: text.to_owned(),
                kind: LineBlockKind::CodeBody,
                spans: spans.get(at).cloned().unwrap_or_default(),
                live: true,
                reading: true,
                tint: Some(tint.clone()),
                ..Line::default()
            }
        });
        self.lines(lines.collect())
    }

    fn code(&self, language: &str, code: &str) -> AnyElement {
        let colors = &self.theme.colors;
        let code = code.strip_suffix('\n').unwrap_or(code);
        let group = gpui::SharedString::from(format!("code-{}", self.slot.get()));
        let copied = code.to_owned();
        let hover = colors.background_modifier_hover;
        div()
            .group(group.clone())
            .relative()
            .w_full()
            .py(px(12.))
            .rounded(self.theme.radius.s)
            .bg(colors.code_background)
            .child(self.code_lines(language, code))
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .right(px(6.))
                    .py(px(6.))
                    .px(px(8.))
                    .rounded(self.theme.radius.s)
                    .cursor_default()
                    .invisible()
                    .group_hover(group, |el| el.visible())
                    .hover(move |el| el.bg(hover))
                    .child(obsidian_icon(ObsidianIcon::Copy, px(16.), colors.text_muted))
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()));
                    }),
            )
            .into_any_element()
    }

    fn number_line(&self, text: &str, kind: LineBlockKind) -> Line {
        Line {
            slot: self.next_slot(),
            kind,
            text: text.to_owned(),
            spans: vec![HighlightSpan { range: 0..text.len(), kind: HighlightKind::ListMarker }],
            live: true,
            reading: true,
            align: 1.,
            ..Line::default()
        }
    }

    /// The number of an item, which ends where its text starts.
    fn number(&self, text: &str, kind: LineBlockKind) -> AnyElement {
        let line = self.number_line(text, kind);
        div().absolute().left(px(-60.) - self.theme.typography.text_size * 0.28).w(px(60.)).child(Lines { read: false, ..self.lines(vec![line]) }).into_any_element()
    }

    /// `around` says whether it is inside a list of bullets, and inside one of numbers.
    fn list(&self, first: Option<u64>, items: &[Item], around: [bool; 2]) -> AnyElement {
        let numbered = first.is_some() as usize;
        let indent = if self.raw.get() { 40. } else if around[numbered] { 36. } else { 30.28 };
        let mut within = around;
        within[numbered] = true;
        let colors = &self.theme.colors;
        // The sizes are for text of 16 px.
        let em = unzoomed(self.theme.typography.text_size) / 16.;
        let whole = px;
        let px = |size: f32| whole(size * em);
        let items = items.iter().enumerate().map(|(at, item)| {
            let marker = match (item.task, first) {
                (Some(state), _) => {
                    let checked = state != ' ';
                    let on_click = self.ctx.on_click.clone();
                    let row = item.row;
                    div()
                        .absolute()
                        .left(px(-24.))
                        .top(whole(5.8 + (em - 1.) * 2.4))
                        .size(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(self.theme.radius.s)
                        .border_1()
                        .border_color(if checked { colors.interactive_accent } else { colors.text_faint })
                        .when(checked, |el| {
                            el.bg(colors.interactive_accent)
                                .child(obsidian_icon(ObsidianIcon::CheckboxMark, px(10.4), colors.background_primary))
                        })
                        .on_mouse_down(MouseButton::Left, move |_, window: &mut Window, cx: &mut App| {
                            cx.stop_propagation();
                            on_click(EditorClick::Task(row), window, cx);
                        })
                        .into_any_element()
                }
                (None, Some(first)) => {
                    self.number(&format!("{}.", first + at as u64), LineBlockKind::Normal)
                }
                (None, None) => div()
                    .absolute()
                    .left(px(-15.2))
                    .top(px(10.8))
                    .size(px(4.8))
                    .rounded_full()
                    .bg(colors.text_faint)
                    .into_any_element(),
            };
            let done = matches!(item.task, Some('x' | 'X'));
            let mut body = Vec::with_capacity(item.nodes.len());
            for (at, node) in item.nodes.iter().enumerate() {
                let nested = match node {
                    Node::List(first, items) => {
                        let guide = div().absolute().left(px(-12.8)).top_0().bottom_0().w(whole(1.)).bg(colors.indentation_guide_color);
                        div().relative().children((options().indent_guides && !self.raw.get()).then_some(guide)).child(self.list(*first, items, within)).into_any_element()
                    }
                    Node::Paragraph(_, spaced) => {
                        let gap = if *spaced && at > 0 { GAP } else { 0. };
                        // The space after a checkbox does not grow with the text.
                        // shortcut: it also moves the next rows, which only shows in long tasks with another text size.
                        let after = if item.task.is_some() && at == 0 { whole(8.) - px(8.) } else { whole(0.) };
                        div().mt(whole(gap)).ml(after).child(self.node(node, done)).into_any_element()
                    }
                    node => div().mt(whole(if at > 0 { self.gap(node).min(GAP) } else { 0. })).child(self.node(node, done)).into_any_element(),
                };
                body.push(nested);
            }
            div().relative().ml(px(indent)).py(px(1.2)).children(self.spot(Spot::Row(item.row))).child(marker).children(body)
        });
        div().w_full().children(items.collect::<Vec<_>>()).into_any_element()
    }

    /// In reading mode the color can only lighten the background, or darken it in the light theme.
    fn callout_background(&self, color: Hsla) -> Hsla {
        if !self.reading {
            return color.opacity(0.1);
        }
        let (over, under) = (color.to_rgb(), self.theme.colors.background_primary.to_rgb());
        let dark = self.theme.mode == ThemeMode::Dark;
        let mix = |over: f32, under: f32| {
            let mixed = under * 0.9 + over * 0.1;
            if dark { mixed.max(under) } else { mixed.min(under) }
        };
        gpui::Rgba { r: mix(over.r, under.r), g: mix(over.g, under.g), b: mix(over.b, under.b), a: 1. }.into()
    }

    fn callout(&self, kind: &str, title: Option<&Leaf>, fold: Option<bool>, row: usize, nodes: &[Node]) -> AnyElement {
        let (icon, color) = callout_look(kind, &self.theme);
        let collapsed = fold.is_some_and(|folded| folded != self.toggled.contains(&row));
        let mut chars = kind.chars();
        let name = chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect());
        let own = leaf(vec![name]);
        let tint = Tint { color, weight: FontWeight::SEMIBOLD, height: self.scale(20.8) };
        let on_click = self.ctx.on_click.clone();
        let arrow = if collapsed { ObsidianIcon::ChevronRight } else { ObsidianIcon::ChevronDown };
        let title = div()
            .flex()
            .items_start()
            .gap(px(4.))
            .min_h(self.scale(20.8))
            .child(div().flex_shrink_0().pt(px(2.4)).child(obsidian_icon(icon, px(16.), color)))
            // As wide as its text, so that the arrow follows it.
            .child(div().min_w_0().child(Lines { fit: true, ..self.lines(vec![Line { tint: Some(tint), ..self.line(title.unwrap_or(&own), 0) }]) }))
            .when(fold.is_some(), |el| {
                el.child(div().flex_shrink_0().pt(px(2.4)).pr(px(8.)).child(obsidian_icon(arrow, px(16.), color)))
                    .cursor_default()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        on_click(EditorClick::Fold(row), window, cx);
                    })
            });
        div()
            .w_full()
            .rounded(self.theme.radius.s)
            .bg(self.callout_background(color))
            .pt(px(12.))
            .pr(px(12.))
            .pb(px(12.))
            .pl(px(24.))
            .child(title)
            .when(!collapsed && !nodes.is_empty(), |el| el.child(div().py(px(GAP)).children(self.nodes(nodes, false))))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape of what was read, short enough to compare.
    fn shape(nodes: &[Node]) -> String {
        let text = |leaf: &Leaf| leaf.lines.join("/");
        let parts = |parts: &[Part]| {
            let parts = parts.iter().map(|part| match part {
                Part::Text(leaf) => text(leaf),
                Part::Embed(target) => format!("<{target}>"),
            });
            parts.collect::<Vec<_>>().join("+")
        };
        let nodes = nodes.iter().map(|node| match node {
            Node::Heading(level, leaf) => format!("h{level} {}", text(leaf)),
            Node::Paragraph(content, _) => format!("p {}", parts(content)),
            Node::Code(language, code) => format!("code {language} {}", code.trim_end()),
            Node::Quote(nodes) => format!("quote({})", shape(nodes)),
            Node::Callout { kind, title, fold, row, nodes } => {
                format!("{kind}@{row}[{}]{fold:?}({})", title.as_ref().map_or(String::new(), text), shape(nodes))
            }
            Node::List(first, items) => {
                let items = items.iter().map(|item| format!("{:?}@{}({})", item.task, item.row, shape(&item.nodes)));
                format!("list {first:?} {}", items.collect::<Vec<_>>().join(" "))
            }
            Node::Html(html) => format!("html {} {}", html.align, text(&html.text)),
            Node::Details { summary, open, nodes, .. } => format!("details {} {open} ({})", text(summary), shape(nodes)),
            Node::Indented([left, _], nodes) => format!("in {left}({})", shape(nodes)),
            Node::Frame { address, size } => format!("frame {address} {size:?}"),
            Node::HtmlTable(table) => {
                let mut spans: Vec<_> = table.spans.iter().filter(|(_, size)| **size != [0, 0]).collect();
                spans.sort();
                let rows = table.rows.iter().map(|row| row.iter().map(|cell| shape(&cell.nodes)).collect::<Vec<_>>().join("|"));
                format!("table {spans:?} {}", rows.collect::<Vec<_>>().join(" "))
            }
            Node::Formula(leaf) => format!("math {}", text(leaf)),
            Node::Gone => "gone".into(),
            Node::Rule => "hr".into(),
            Node::Table(aligns, rows) => {
                let rows = rows.iter().map(|row| row.iter().map(text).collect::<Vec<_>>().join("|"));
                format!("table {aligns:?} {}", rows.collect::<Vec<_>>().join(" "))
            }
            Node::Footnotes(notes) => format!("notes {}", notes.iter().map(|note| shape(note)).collect::<Vec<_>>().join(" ")),
        });
        nodes.collect::<Vec<_>>().join("; ")
    }

    #[test]
    fn entities_are_signs() {
        let known = [("&amp;b", Some(('&', 5))), ("&copy;", Some(('©', 6))), ("&#241; x", Some(('ñ', 6))), ("&nada;", None), ("& b;", None), ("&ñ;", None), ("&;", None)];
        for (source, expected) in known {
            assert_eq!(entity(source), expected, "{source}");
        }
    }

    #[test]
    fn blocks_keep_their_source() {
        for (source, expected) in [
            ("# A **b**\ntexto *c*\n  dos `d`", "h1 A **b**; p texto *c*/dos `d`"),
            ("**a\nb** c", "p **a/b** c"),
            ("> uno **x**\n> dos\n> > tres", "quote(p uno **x**/dos; quote(p tres))"),
            ("x\n\n> [!Tip]- T\n> - [x] a\n\n---", "p x; tip@2[T]Some(true)(list None Some('x')@3(p a)); hr"),
            ("- [-] a\n- b\n\t1. c\n\t2. [ ] d", "list None Some('-')@0(p a) None@1(p b; list Some(1) None@2(p c) Some(' ')@3(p d))"),
            ("| a | b |\n| :-: | --: |\n| [[n\\|m]] | |", "table [0.5, 1.0] a|b [[n|m]]|"),
            ("a ![[f.png|50]] b\n![[n]] c", "p a ![[f.png|50]] b+<n>+ c"),
            ("<center>a <b>b</b></center>", "html 0.5 a <b>b</b>"),
            ("<p align=\"right\">a<br>b</p>\n\n<table></table>", "html 1 a/b"),
            ("<img src=\"a.png\">\n\n<p>x <img src=\"b.png\"></p>", "html 0 <img src=\"a.png\">; html 0 x <img src=\"b.png\">"),
            ("<details>\n<summary>a</summary>\nñ\n</details>", "details a false (html 0 ñ)"),
            ("<div>a <b>b</b><p align=right>c</div>", "html 0 a <b>b</b>; html 1 c"),
            ("<div>\n<ol start=3><li>a<ul><li>b</li></ul><li>c</ol><!-- x --><dl><dt>t<dd>d</dl></div>", "list Some(3) None@1(html 0 a; list None None@1(html 0 b)) None@1(html 0 c); in 0(html 0 t; in 40(html 0 d))"),
            (
                "<table><caption>t</caption><tr><th>a<th>b<tr><td rowspan=9>c<ul><li>x</ul></td><td>d</td></tr><tr><td>e</td></tr></table>",
                "table [((0, 0), [1, 2]), ((2, 0), [2, 1])] html 0.5 t| html 0 a|html 0 b html 0 c; list None None@0(html 0 x)|html 0 d |html 0 e",
            ),
            ("<table><td colspan=999 rowspan=999>a</table>", ""),
            ("$$\na % b\n$$\n\nx $y$", "math $$ a $$; p x $y$"),
            ("x[^1]\n\n[^1]: pie", "p x[^1]; gone; notes p pie\u{21a9}\u{fe0e}"),
            ("a[^z] ^[uno [b]] c[^z] `^[x]`\n\n[^z]: pie", "p a[^1] [^2] c[^1-1] `^[x]`; gone; notes p pie\u{21a9}\u{fe0e}\u{21a9}\u{fe0e} p uno [b]\u{21a9}\u{fe0e}"),
            ("a ^b-1\n\n> c\n\n^d\n\n- e ^f\n\ng^h\n\ni ^j_k", "p a; quote(p c); gone; list None None@6(p e); p g^h; p i ^j_k"),
            ("[[#A]] [[b#c]]", "p [[#A|A]] [[b#c|b > c]]"),
        ] {
            assert_eq!(shape(&parse(source, 0).nodes), expected, "{source}");
        }
    }
}
