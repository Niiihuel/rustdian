//! Lines of a note in Live Preview and in source mode: what each one shows, how it wraps and how it
//! is drawn (Fase 3 spec, §4). Reading mode and the cells of tables use the same lines (§5).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AvailableSpace, Bounds, CursorStyle, Element, ElementId, Font, FontStyle, FontWeight, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, LineLayout, MouseButton, MouseDownEvent, MouseUpEvent, MouseMoveEvent, Pixels, Point,
    ScrollHandle, SharedString, StrikethroughStyle, Style, TextRun, TransformationMatrix, Window, fill,
    font, point, relative, size,
};
use rustdian_theme::{AppTheme, NoteMetrics, ObsidianIcon};

use crate::zoom::{px, unzoomed};

use crate::images::{ImageId, ImagePart, InlineImage};
use crate::math::{Formula, typeset};
use crate::options::options;
use crate::reading::Spot;
use crate::syntax::{HighlightKind, Html, HighlightSpan, LineBlockKind, LineLink, LinkTarget, Mark};

// Sizes of lists for text of 16 px; they grow with it.
const LIST_PAD: f32 = 1.2;
const LIST_MARKER: f32 = 12.;
const LIST_INDENT: f32 = 36.;
const CHECK: f32 = 16.;
/// Thickness of the underline of Inter, which also leaves that much above it.
const UNDERLINE: f32 = 150. / 2048.;
/// What is around a checkbox, whatever its size.
const CHECK_ROOM: f32 = 10.7;
const CODE_PAD: f32 = 16.;
/// How far a selection that goes on in the next line reaches past the text.
const LINE_BREAK: f32 = 4.5;

/// Where a line sits inside its block of code.
#[derive(Clone, Hash)]
pub(crate) struct CodeLine {
    pub first: bool,
    pub last: bool,
    /// The caret is in the block, so the fences are readable.
    pub open: bool,
    pub language: Option<String>,
}

/// Color, weight and row height that a block gives to its text.
#[derive(Clone)]
pub(crate) struct Tint {
    pub color: Hsla,
    pub weight: FontWeight,
    pub height: Pixels,
}

#[derive(Clone, Default)]
pub(crate) struct Line {
    /// Its place in the cache: the row, or a number past `SLOTS` when it is part of a block.
    pub slot: usize,
    pub row: usize,
    pub text: String,
    pub start: usize,
    /// Where `text` starts in its row; only cells of tables are past zero.
    pub offset: usize,
    pub kind: LineBlockKind,
    pub level: usize,
    pub spans: Vec<HighlightSpan>,
    pub marks: Vec<Mark>,
    pub links: Vec<LineLink>,
    /// Links of `links` to notes that do not exist.
    pub missing: Vec<usize>,
    /// Selected bytes of the document; `None` without focus.
    pub selection: Option<Rc<[Range<usize>]>>,
    pub live: bool,
    /// Reading mode, where nothing shows its marks.
    pub reading: bool,
    /// The text of a finished task.
    pub done: bool,
    pub align: f32,
    /// Whether it is the first and the last of its paragraph, while reading.
    pub ends: [bool; 2],
    /// The text of an item without paragraphs, while reading.
    pub tight: bool,
    pub tint: Option<Tint>,
    pub code: Option<CodeLine>,
    pub foldable: bool,
    pub folded: bool,
    /// Images between its words.
    pub images: Vec<InlineImage>,
    /// The one whose source shows, which goes under it.
    pub below: Option<InlineImage>,
}

/// First slot of the lines that are not rows of the editor.
pub(crate) const SLOTS: usize = 1 << 32;
/// The same line laid out without a limit of width.
const NATURAL: usize = 1 << 48;

/// Whether a selection touches some bytes.
pub(crate) fn reached(selection: &Option<Rc<[Range<usize>]>>, bytes: &Range<usize>) -> bool {
    selection.iter().flat_map(|all| all.iter()).any(|part| part.start <= bytes.end && part.end >= bytes.start)
}

impl Line {
    fn touched(&self, owner: &Range<usize>) -> bool {
        !self.live || reached(&self.selection, owner)
    }

    pub fn touched_here(&self, range: Range<usize>) -> bool {
        self.touched(&(self.start + range.start..self.start + range.end))
    }

    /// Everything the layout depends on. The selection counts only for the marks it shows.
    fn key(&self, width: Pixels, theme: &AppTheme, natural: &dyn Fn(&InlineImage) -> Option<gpui::Size<f32>>) -> u64 {
        let mut hash = std::hash::DefaultHasher::new();
        self.text.hash(&mut hash);
        std::mem::discriminant(&self.kind).hash(&mut hash);
        if let LineBlockKind::Heading(level) = self.kind {
            level.hash(&mut hash);
        }
        for span in &self.spans {
            (span.range.start, span.range.end, span.kind).hash(&mut hash);
        }
        for mark in &self.marks {
            (mark.range.start, mark.range.end, self.touched(&mark.owner)).hash(&mut hash);
        }
        let list = list_item(&self.text).map(|item| (self.touched_here(item.marker), item.task.map(|(at, _)| self.touched_here(at))));
        (list, self.touched_here(0..self.text.len()), &self.links, &self.missing).hash(&mut hash);
        (self.level, self.live, &self.code, self.foldable, self.folded).hash(&mut hash);
        (self.reading, self.done, self.ends, self.align.to_bits()).hash(&mut hash);
        if let Some(Tint { color, weight, height }) = &self.tint {
            [color.h, color.s, color.l, color.a, weight.0, f32::from(*height)].map(f32::to_bits).hash(&mut hash);
        }
        (theme.mode as u8, f32::from(theme.typography.text_size).to_bits(), f32::from(width).to_bits()).hash(&mut hash);
        (&theme.typography.font_text, &theme.typography.font_monospace).hash(&mut hash);
        for image in self.images.iter().chain(&self.below) {
            let natural = natural(image).map(|size| [size.width, size.height].map(f32::to_bits));
            (&image.range, natural, image.sizes.0.map(f32::to_bits), image.sizes.1.map(f32::to_bits), image.share.map(f32::to_bits)).hash(&mut hash);
        }
        self.below.is_some().hash(&mut hash);
        for color in [theme.colors.text_accent, theme.colors.interactive_accent] {
            [color.h, color.s, color.l].map(f32::to_bits).hash(&mut hash);
        }
        hash.finish()
    }
}

/// The parts of `- [ ] text`, in bytes of the line.
pub(crate) struct ListItem {
    pub marker: Range<usize>,
    /// From the marker to `]`, and what is between the brackets.
    pub task: Option<(Range<usize>, char)>,
    pub ordered: bool,
}

/// Where the text of a line starts after its quote marks, space and marker, and whether it is an item.
pub(crate) fn text_start(line: &str) -> (usize, bool) {
    let prefix = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
    match list_item(&line[prefix..]) {
        Some(item) => {
            let end = prefix + item.task.map_or(item.marker.end, |(task, _)| task.end);
            (line.len() - line[end..].trim_start().len(), true)
        }
        None => (prefix, false),
    }
}

/// How far to the right the later rows of an item start, without its indentation guides.
/// shortcut: for the digits of Inter; `lay_out` measures it, this is for what goes under an item without being its text.
pub(crate) fn hang_of(line: &Line, size: Pixels) -> Pixels {
    let Some(item) = list_item(&line.text).filter(|_| line.kind == LineBlockKind::ListItem) else { return px(0.) };
    let marker = if item.ordered { 9. + 10.2 * (item.marker.len() - 1) as f32 } else { 14.67 };
    let levels = LIST_INDENT * line.level.saturating_sub(1) as f32;
    ((levels + LIST_MARKER + marker) * em(size)).floor().into()
}

pub(crate) fn list_item(line: &str) -> Option<ListItem> {
    let start = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[start..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let len = match rest.as_bytes().get(digits)? {
        b'-' | b'*' | b'+' if digits == 0 => 1,
        b'.' | b')' if digits > 0 => digits + 1,
        _ => return None,
    };
    let content = rest[len..].strip_prefix(' ')?;
    let mut inside = content.strip_prefix('[').unwrap_or_default().chars();
    let task = inside.next().filter(|_| inside.as_str().starts_with("] ") || inside.as_str() == "]");
    let end = start + len;
    Some(ListItem {
        marker: start..end,
        task: task.map(|state| (start..end + 3 + state.len_utf8(), state)),
        ordered: digits > 0,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Show {
    Text,
    /// Takes its place without being drawn.
    Blank(Pixels),
    Bullet,
    /// The quotation mark that stands for a tag.
    Quote(&'static str),
    /// The sign that `&amp;` and the like stand for.
    Entity(char),
    Check(bool),
    LinkIcon,
    /// A formula, and whether it takes a row for itself.
    Formula(bool),
    /// One of `Line::images`.
    Image(usize),
    /// `<br>`.
    Break,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Flat,
    Code,
    Key,
    Tag,
}

#[derive(Clone, PartialEq)]
struct Look {
    font: Font,
    size: Pixels,
    color: Hsla,
    background: Option<(Hsla, Shape)>,
    underline: Option<Hsla>,
    strike: bool,
    raise: Pixels,
    /// Its row grows to hold it.
    grows: bool,
    spacing: Pixels,
}

#[derive(Clone)]
struct Piece {
    source: Range<usize>,
    show: Show,
    look: Look,
    before: Pixels,
    after: Pixels,
}

/// Part of a piece that landed in one row.
struct Fragment {
    piece: usize,
    source: Range<usize>,
    /// Where its text starts, after the padding.
    x: Pixels,
    width: Pixels,
    text: String,
    shaped: Option<Arc<LineLayout>>,
    formula: Option<Rc<Drawn>>,
    /// Where an image starts, from the top of the line, and how tall it is.
    image: Option<(Pixels, Pixels)>,
}

/// A formula and its signs, ready to be painted.
struct Drawn {
    formula: Formula,
    signs: Vec<Arc<LineLayout>>,
}

struct Row {
    fragments: Range<usize>,
    source: Range<usize>,
    /// From the top of the line, and how tall it is.
    top: Pixels,
    height: Pixels,
    /// How much lower its text is than in other rows.
    drop: Pixels,
}

/// A line laid out for one width.
pub(crate) struct LaidLine {
    pieces: Vec<Piece>,
    fragments: Vec<Fragment>,
    rows: Vec<Row>,
    row_height: Pixels,
    pad_top: Pixels,
    ascent: Pixels,
    descent: Pixels,
    pub height: Pixels,
    len: usize,
    guides: usize,
    em: f32,
    /// Where the text of an empty line would be.
    inset: Pixels,
    /// Width of the widest row, and of the widest part that does not wrap.
    natural: Pixels,
    longest: Pixels,
}

impl LaidLine {
    fn row_of(&self, byte: usize) -> usize {
        self.rows.iter().rposition(|row| row.source.start <= byte).unwrap_or(0)
    }

    fn x_in(&self, fragment: &Fragment, byte: usize) -> Pixels {
        let at = byte.clamp(fragment.source.start, fragment.source.end) - fragment.source.start;
        match &fragment.shaped {
            Some(shaped) => shaped.x_for_index(at) + self.pieces[fragment.piece].look.spacing * fragment.text[..at].chars().count() as f32,
            None if at == 0 => px(0.),
            None => fragment.width,
        }
    }

    /// The row of `byte` and its distance from the left.
    fn place(&self, byte: usize) -> (usize, Pixels) {
        let row = self.row_of(byte);
        let fragments = &self.fragments[self.rows[row].fragments.clone()];
        let x = match fragments.iter().find(|fragment| byte <= fragment.source.end) {
            Some(fragment) => fragment.x + self.x_in(fragment, byte),
            None => fragments.last().map_or(self.inset, |last| last.x + last.width),
        };
        (row, x)
    }

    fn byte_at(&self, row: usize, x: Pixels) -> usize {
        let fragments = &self.fragments[self.rows[row].fragments.clone()];
        let Some(found) = fragments.iter().find(|fragment| x < fragment.x + fragment.width).or(fragments.last()) else {
            return self.rows[row].source.start;
        };
        if self.pieces[found.piece].show == Show::Break {
            return found.source.start;
        }
        let x = x - found.x;
        if x >= found.width && found.source.end == fragments.last().map_or(0, |last| last.source.end) {
            // The space where a row wraps belongs to it, but the caret after it is in the next one.
            let end = self.rows[row].source.end;
            return match row + 1 == self.rows.len() {
                true => self.len,
                false => found.source.start + found.text.char_indices().next_back().map_or(end - found.source.start, |(at, _)| at),
            };
        }
        let Some(shaped) = &found.shaped else {
            return if x * 2. < found.width { found.source.start } else { found.source.end };
        };
        let spacing = self.pieces[found.piece].look.spacing;
        let mut chars = found.text.char_indices().map(|(at, _)| at).chain([found.text.len()]);
        let x_of = |at: usize| shaped.x_for_index(at) + spacing * found.text[..at].chars().count() as f32;
        let mut last = chars.next().unwrap_or(0);
        for at in chars {
            if x < (x_of(last) + x_of(at)) / 2. {
                break;
            }
            last = at;
        }
        found.source.start + last
    }

    /// The images of the line, by their place in it, with where they start and their size.
    pub fn image_places(&self) -> impl Iterator<Item = (usize, Point<Pixels>, gpui::Size<Pixels>)> {
        self.fragments.iter().filter_map(|fragment| match (self.pieces[fragment.piece].show, fragment.image) {
            (Show::Image(at), Some((top, height))) => Some((at, point(fragment.x, top), size(fragment.width, height))),
            _ => None,
        })
    }

    /// The image next to a byte that has no text on its other side, where the caret is as tall as it.
    fn image_beside(&self, byte: usize) -> Option<&Fragment> {
        let row = &self.fragments[self.rows[self.row_of(byte)].fragments.clone()];
        let mut around = row.iter().filter(|fragment| fragment.source.start == byte || fragment.source.end == byte);
        let first = around.next().filter(|fragment| fragment.image.is_some())?;
        around.all(|fragment| fragment.image.is_some()).then_some(first)
    }

    fn row_top(&self, row: usize) -> Pixels {
        self.rows[row].top
    }
}

/// How much larger than 16 px a text is.
fn em(size: Pixels) -> f32 {
    unzoomed(size) / 16.
}

fn weight_of(level: u8) -> FontWeight {
    FontWeight([700., 680., 660., 640., 620., 600.][usize::from(level.clamp(1, 6)) - 1])
}

fn base_look(line: &Line, theme: &AppTheme) -> (Look, Pixels) {
    let metrics = match line.kind {
        LineBlockKind::Heading(level) => NoteMetrics::Heading(level),
        LineBlockKind::CodeFence | LineBlockKind::CodeBody | LineBlockKind::TableRow | LineBlockKind::Footnote => NoteMetrics::Code,
        LineBlockKind::Header(_) => NoteMetrics::Header,
        _ => NoteMetrics::Body,
    };
    let (size, height) = theme.note_metrics(metrics);
    let mono = matches!(
        line.kind,
        LineBlockKind::CodeFence | LineBlockKind::CodeBody | LineBlockKind::TableRow | LineBlockKind::ThematicBreak | LineBlockKind::Header(_)
    );
    let family = if mono { &theme.typography.font_monospace } else { &theme.typography.font_text };
    let mut face = font(family.clone());
    let mut spacing = 0.;
    if let LineBlockKind::Heading(level) = line.kind {
        face.weight = weight_of(level);
        spacing = [-0.015, -0.011, -0.008, -0.005, -0.002, 0.][usize::from(level.clamp(1, 6)) - 1];
    }
    let color = match line.kind {
        LineBlockKind::Underline => theme.colors.text_faint,
        LineBlockKind::Header(true) if line.live => theme.colors.background_modifier_error,
        LineBlockKind::ThematicBreak | LineBlockKind::Header(_) => theme.colors.text_muted,
        _ => theme.colors.text_normal,
    };
    let (color, height) = line.tint.as_ref().map_or((color, height), |tint| (tint.color, tint.height));
    if let Some(tint) = &line.tint {
        face.weight = tint.weight;
    }
    let look = Look { font: face, size, color, background: None, underline: None, strike: false, raise: px(0.), grows: false, spacing: size * spacing };
    (look, height)
}

/// The color that a circle gives to a highlight; the yellow one is the usual.
pub fn highlight_tint(circle: char, theme: &AppTheme) -> Option<Hsla> {
    let (dark, light) = match circle {
        '🔴' => (0xfb464c, 0xe93147),
        '🟠' => (0xe9973f, 0xec7500),
        '🟢' => (0x44cf6e, 0x08b94e),
        '🔵' => (0x027aff, 0x086ddd),
        '🟣' => (0xa882ff, 0x7852ee),
        _ => return None,
    };
    Some(gpui::rgb(if theme.mode == rustdian_theme::ThemeMode::Dark { dark } else { light }).into())
}

/// The browser draws these; the theme changes some of them only while reading.
fn html_look(look: &mut Look, kind: Html, base: &Look, reading: bool, theme: &AppTheme) {
    let colors = &theme.colors;
    let mono = theme.typography.font_monospace.clone();
    match kind {
        Html::Bold => look.font.weight = FontWeight((base.font.weight.0 + 200.).min(900.)),
        Html::Italic => look.font.style = FontStyle::Italic,
        Html::Underline => look.underline = Some(look.color),
        Html::Strike => look.strike = true,
        Html::Mark if reading => look.background = Some((colors.highlight_background, Shape::Flat)),
        Html::Mark => {
            look.background = Some((gpui::rgb(0xffff00).into(), Shape::Flat));
            look.color = gpui::black();
        }
        Html::Key => {
            look.font.family = mono;
            look.size = base.size * 0.875;
            look.background = Some((colors.code_background, Shape::Key));
        }
        Html::Code if reading => {
            look.font.family = mono;
            look.size = base.size * 0.875;
            look.background = Some((colors.code_background, Shape::Code));
        }
        Html::Code => look.font.family = mono,
        Html::Sub | Html::Sup => {
            look.size = base.size / 1.2;
            look.raise = if kind == Html::Sub { base.size * -0.2 - px(1.) } else { base.size / 3. + px(1.) };
            look.grows = true;
        }
        Html::Small => look.size = base.size / 1.2,
        Html::Big => {
            look.size = base.size * 1.2;
            look.grows = true;
        }
        Html::Link => {
            look.color = colors.text_accent;
            look.underline = Some(colors.text_accent);
        }
        Html::Color(color) => look.color = gpui::rgb(color).into(),
        Html::Plain | Html::Quote => {}
    }
}

fn styled(base: &Look, line: &Line, range: &Range<usize>, theme: &AppTheme) -> Look {
    let colors = &theme.colors;
    let mut look = base.clone();
    for span in line.spans.iter().filter(|span| span.range.start <= range.start && span.range.end >= range.end) {
        // Inside a comment these have the color of the text.
        if matches!(span.kind, HighlightKind::Bold | HighlightKind::Italic | HighlightKind::Highlight | HighlightKind::InlineCode) && look.color == colors.syntax_comment {
            look.color = base.color;
        }
        match span.kind {
            HighlightKind::Bold => look.font.weight = FontWeight((base.font.weight.0 + 200.).min(900.)),
            HighlightKind::Italic => look.font.style = FontStyle::Italic,
            HighlightKind::Strikethrough => look.strike = true,
            HighlightKind::InlineCode => {
                look.font.family = theme.typography.font_monospace.clone();
                look.size = base.size * 0.875;
                look.background = Some((colors.code_background, Shape::Code));
            }
            HighlightKind::Highlight => look.background = Some((colors.highlight_background, Shape::Flat)),
            HighlightKind::BadHeader if line.live => {
                look.color = gpui::white();
                look.background = Some((colors.background_modifier_error, Shape::Flat));
            }
            HighlightKind::BadHeader => {}
            HighlightKind::HighlightColor(circle) => {
                let Some(color) = highlight_tint(circle, theme) else { continue };
                look.background = Some((color.opacity(0.3), Shape::Flat));
            }
            HighlightKind::Link | HighlightKind::WikiLink => {
                look.color = colors.text_accent;
                look.underline = Some(colors.text_accent);
            }
            HighlightKind::LinkPipe => look.underline = None,
            HighlightKind::LinkEnd => look.underline = Some(colors.text_faint),
            HighlightKind::Tag => {
                look.size = base.size * 0.875;
                look.color = colors.text_accent;
                look.background = Some((colors.interactive_accent.opacity(0.1), Shape::Tag));
            }
            HighlightKind::BackLink => look.color = colors.text_faint,
            HighlightKind::Footnote if line.reading => {
                look.size = base.size * 0.8333;
                look.raise = base.size * 0.37;
                look.grows = true;
                look.color = colors.text_accent;
            }
            HighlightKind::BlockId if line.reading => {}
            HighlightKind::Footnote | HighlightKind::BlockId => {
                look.size = base.size * 0.8;
                look.raise = base.size * 0.28;
                look.color = colors.text_muted;
            }
            HighlightKind::HeadingMarker
            | HighlightKind::QuoteMarker
            | HighlightKind::CalloutType
            | HighlightKind::Punctuation => look.color = colors.text_faint,
            // The digits of the numbers of a list are all as wide.
            HighlightKind::ListMarker => {
                look.color = colors.text_faint;
                look.font.features = gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
            }
            HighlightKind::TaskMarker => {
                look.font.family = theme.typography.font_monospace.clone();
                look.color = colors.text_muted;
            }
            HighlightKind::BareLink => look.color = colors.text_accent,
            HighlightKind::Formula(_) | HighlightKind::OpenFormula => {
                look.font = Font { style: FontStyle::Italic, ..font(theme.typography.font_monospace.clone()) };
                look.font.weight = base.font.weight;
                look.size = base.size * 0.875;
                look.color = colors.text_normal;
            }
            HighlightKind::MathMark => look.color = colors.text_accent,
            // The source of an element looks like any other.
            HighlightKind::Html(_) if line.touched_here(span.range.clone()) => {}
            HighlightKind::Html(kind) => html_look(&mut look, kind, base, line.reading, theme),
            HighlightKind::HtmlTag => look.color = colors.text_muted,
            HighlightKind::HeadingText | HighlightKind::FenceMarker => {}
            HighlightKind::Keyword => look.color = colors.syntax_keyword,
            HighlightKind::String => look.color = colors.syntax_string,
            HighlightKind::Comment => look.color = colors.syntax_comment,
            HighlightKind::Function => look.color = colors.syntax_function,
            HighlightKind::Property => look.color = colors.syntax_property,
            HighlightKind::Value => look.color = colors.syntax_value,
            HighlightKind::Operator => look.color = colors.syntax_operator,
            HighlightKind::Regex => look.color = colors.syntax_important,
            HighlightKind::Important => {
                look.color = colors.syntax_important;
                look.font.weight = FontWeight::BOLD;
            }
        }
    }
    // What is lit in a link keeps the color of the text, and so does code while reading.
    let own = |span: &HighlightSpan| span.kind == HighlightKind::Highlight || line.reading && span.kind == HighlightKind::InlineCode;
    if look.underline.is_some() && line.spans.iter().any(|span| own(span) && span.range.start <= range.start && span.range.end >= range.end) {
        look.color = colors.text_normal;
    }
    // The source, also that of the link in use, underlines addresses and not the text of the links.
    let address = |span: &HighlightSpan| span.kind == HighlightKind::LinkEnd && span.range.start <= range.start && span.range.end >= range.end;
    let around = |link: &&LineLink| link.range.start <= range.start && link.range.end >= range.end;
    let source = !line.live || !line.reading && line.links.iter().find(around).is_some_and(|link| line.touched_here(link.range.clone()));
    if source && !line.text[range.clone()].starts_with("http") && !line.spans.iter().any(address) {
        look.underline = None;
    }
    // The name of an embed looks like a link that is always there.
    let embed = |link: &LineLink| line.text[..link.range.start].ends_with('!') || line.text[link.range.clone()].starts_with("![[");
    if !line.reading && line.links.iter().any(|link| embed(link) && link.range.start <= range.start && link.range.end >= range.end) {
        look.underline = None;
    }
    // While writing, only `[[ ]]` tell whether the note exists.
    let told = |link: &LineLink| line.reading || line.text[link.range.clone()].starts_with("[[");
    let missing = line.missing.iter().map(|at| &line.links[*at]).any(|link| told(link) && link.range.start <= range.start && link.range.end >= range.end);
    if missing && look.underline.is_some() {
        look.color = look.color.opacity(0.7);
        look.underline = Some(colors.interactive_accent.opacity(0.3 * 0.7));
    }
    look
}

/// The mark that a `<q>` or a `</q>` becomes: they alternate as they go in.
fn quotation(line: &Line, range: &Range<usize>) -> Option<&'static str> {
    let tag = &line.text[range.clone()];
    if !tag.starts_with('<') || !crate::syntax::tag_name(tag).eq_ignore_ascii_case("q") {
        return None;
    }
    let around = |span: &&HighlightSpan| span.kind == HighlightKind::Html(Html::Quote) && span.range.start <= range.start && span.range.end >= range.end;
    Some(match (line.spans.iter().filter(around).count() % 2 == 1, tag.starts_with("</")) {
        (true, false) => "“",
        (true, true) => "”",
        (false, false) => "‘",
        (false, true) => "’",
    })
}

/// What `line` shows, in order.
fn pieces(line: &Line, base: &Look, theme: &AppTheme) -> Vec<Piece> {
    let colors = &theme.colors;
    let mut out = Vec::new();
    let mut push = |source: Range<usize>, show: Show, look: Look, before: f32| {
        out.push(Piece { source, show, look, before: px(before), after: px(0.) });
    };
    let faint = Look { color: colors.text_faint, ..base.clone() };
    let text = line.text.as_str();
    let mut at = 0;
    let mut done = line.done;
    let digits = Font { features: gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)])), ..base.font.clone() };
    let marker = Look { font: digits, ..faint.clone() };
    let code = matches!(line.kind, LineBlockKind::CodeFence | LineBlockKind::CodeBody | LineBlockKind::Header(_));
    if !code {
        let item = list_item(text).filter(|_| line.kind == LineBlockKind::ListItem);
        // Leading space, a level at a time.
        let lead = item.as_ref().map_or(text.len() - text.trim_start_matches([' ', '\t']).len(), |item| item.marker.start);
        let levels = match &item {
            Some(_) => line.level.saturating_sub(1).min(lead),
            // What follows an embed is not at the start of its line, and paragraphs that are read have no indentation.
            None if line.offset > 0 || line.reading => 0,
            None => lead.div_ceil(if text.starts_with('\t') { 1 } else { 4 }).min(lead),
        };
        if line.kind != LineBlockKind::Blockquote {
            for level in 0..levels {
                let end = if level + 1 == levels { lead } else { at + lead / levels };
                push(at..end, Show::Blank(px(LIST_INDENT * em(base.size))), base.clone(), 0.);
                at = end;
            }
        }
        if let Some(item) = item {
            let before = if line.live { LIST_MARKER * em(base.size) } else { 0. };
            match &item.task {
                Some((range, state)) if !line.touched_here(range.clone()) => {
                    push(range.clone(), Show::Check(*state != ' '), base.clone(), 0.);
                    at = range.end;
                    done = matches!(state, 'x' | 'X');
                }
                _ => {
                    let plain = item.ordered || line.touched_here(item.marker.clone()) || item.task.is_some();
                    if plain {
                        push(item.marker.start..item.marker.end + 1, Show::Text, marker, before);
                    } else {
                        push(item.marker.start..item.marker.end + 1, Show::Bullet, marker, before);
                    }
                    at = item.marker.end + 1;
                }
            }
        } else if line.kind == LineBlockKind::Blockquote {
            let shown = line.touched_here(0..text.len());
            while let Some(len) = text[at..].starts_with('>').then(|| 1 + usize::from(text[at + 1..].starts_with(' '))) {
                let color = if shown { colors.text_faint } else { gpui::transparent_black() };
                push(at..at + len, Show::Text, Look { color, ..base.clone() }, 0.);
                at += len;
            }
        } else if matches!(line.kind, LineBlockKind::Heading(_)) && !line.touched_here(0..text.len()) {
            at = line.spans.iter().find(|span| span.kind == HighlightKind::HeadingText).map_or(at, |span| span.range.start);
        } else if line.kind == LineBlockKind::ThematicBreak && !line.touched_here(0..text.len()) {
            return Vec::new();
        }
    } else if line.kind == LineBlockKind::CodeFence && line.live && line.code.as_ref().is_some_and(|code| !code.open) {
        return Vec::new();
    }

    let mut cuts = vec![at, text.len()];
    let edges = line.spans.iter().map(|span| &span.range).chain(line.marks.iter().map(|mark| &mark.range)).chain(line.images.iter().map(|image| &image.range));
    cuts.extend(edges.flat_map(|range| [range.start, range.end]).filter(|cut| (at..=text.len()).contains(cut)));
    cuts.extend(text.char_indices().filter(|(byte, c)| *c == '\t' && *byte >= at).flat_map(|(byte, _)| [byte, byte + 1]));
    if line.live && !code {
        let breaks = text.match_indices("<br").filter_map(|(from, _)| Some([from, from + text[from..].find('>')? + 1]));
        cuts.extend(breaks.flatten().filter(|cut| *cut >= at));
    }
    if line.reading && !code {
        let signs = text.match_indices('&').filter_map(|(from, _)| Some([from, from + crate::reading::entity(&text[from..])?.1]));
        cuts.extend(signs.flatten().filter(|cut| *cut >= at));
    }
    cuts.sort_unstable();
    cuts.dedup();
    let (mut shown, mut spaced) = (false, false);
    let mut drawn = at;
    for cut in cuts.windows(2) {
        let range = cut[0]..cut[1];
        if range.start < drawn {
            continue;
        }
        if let Some(image) = line.images.iter().position(|image| image.range.start == range.start) {
            drawn = line.images[image].range.end;
            push(line.images[image].range.clone(), Show::Image(image), base.clone(), 0.);
            (shown, spaced) = (true, false);
            continue;
        }
        let formula = line.spans.iter().find_map(|span| match span.kind {
            HighlightKind::Formula(display) if span.range.start == range.start => Some((span.range.clone(), display)),
            _ => None,
        });
        if let Some((whole, display)) = formula.filter(|(whole, _)| line.live && !line.touched_here(whole.clone())) {
            drawn = whole.end;
            let look = styled(&Look { font: base.font.clone(), ..base.clone() }, line, &whole, theme);
            let background = look.background.filter(|_| line.reading);
            push(whole, Show::Formula(display), Look { background, ..base.clone() }, 0.);
            (shown, spaced) = (!display, false);
            continue;
        }
        let mark = line.marks.iter().find(|mark| mark.range.start <= range.start && mark.range.end >= range.end);
        let comment = |span: &HighlightSpan| span.kind == HighlightKind::Comment && span.range.start <= range.start && span.range.end >= range.end;
        let hidden = mark.is_some_and(|mark| !line.touched(&mark.owner)) || (line.reading && !code && line.spans.iter().any(comment));
        let is_break = line.live && !code && matches!(&text[range.clone()], "<br>" | "<br/>" | "<br />");
        let literal = line.spans.iter().any(|span| span.kind == HighlightKind::InlineCode && span.range.start <= range.start && span.range.end >= range.end);
        if is_break && !literal && !line.touched_here(range.clone()) {
            push(range, Show::Break, base.clone(), 0.);
            continue;
        }
        let mut look = styled(base, line, &range, theme);
        if line.reading
            && !(code || hidden || literal)
            && let Some((sign, _)) = crate::reading::entity(&text[range.clone()])
        {
            push(range, Show::Entity(sign), look, 0.);
            (shown, spaced) = (true, false);
            continue;
        }
        let mut range = range;
        if line.reading {
            let note = line.spans.iter().any(|span| span.kind == HighlightKind::Footnote && span.range.start <= range.start && span.range.end >= range.end);
            if note {
                // `[^1]` reads "[1]".
                look.color = colors.text_accent;
                range.end -= usize::from(&text[range.clone()] == "[^");
            } else if !code && !shown {
                // What a hidden comment leaves at the start of the line.
                range.start = range.end - text[range.clone()].trim_start().len();
            }
            shown |= !hidden && !range.is_empty();
            // A hidden comment between two spaces leaves one.
            if !code && !hidden && spaced {
                range.start = range.end - text[range.clone()].trim_start_matches(' ').len();
            }
            if !hidden && !range.is_empty() {
                spaced = text[range.clone()].ends_with(' ');
            }
        }
        if done {
            look.strike = true;
            look.color = if look.color == base.color { colors.text_muted } else { look.color };
        }
        if let Some((tag, mark)) = mark.filter(|_| hidden && !code).and_then(|mark| Some((&mark.range, quotation(line, &mark.range)?))) {
            drawn = tag.end;
            push(tag.clone(), Show::Quote(mark), Look { color: base.color, ..look }, 0.);
            shown = true;
            continue;
        }
        // `===` keeps the color of its line.
        if !hidden {
            let show = if &text[range.clone()] == "\t" { Show::Blank(if code { base.size * 0.6018 * crate::options().tab_size as f32 } else { px(LIST_INDENT * em(base.size)) }) } else { Show::Text };
            push(range.clone(), show, look.clone(), 0.);
        }
        let external = |link: &LineLink| link.range.end == range.end && matches!(link.target, LinkTarget::Url(_));
        let ends = |span: &HighlightSpan| span.kind == HighlightKind::LinkEnd && span.range.end == range.end;
        if line.live && (line.reading || line.spans.iter().any(ends)) && line.links.iter().any(external) && !text[..range.end].ends_with("</a>") {
            push(range.end..range.end, Show::LinkIcon, faint.clone(), 0.);
        }
    }
    drop(push);

    // Neighbours that look the same are shaped together; code and tags get their padding at the ends.
    let mut merged: Vec<Piece> = Vec::with_capacity(out.len());
    for piece in out {
        match merged.last_mut() {
            Some(last) if last.show == Show::Text && piece.show == Show::Text && last.look == piece.look && last.source.end == piece.source.start && piece.before == px(0.) && !text[piece.source.clone()].starts_with('\u{21a9}') => {
                last.source.end = piece.source.end;
            }
            _ => merged.push(piece),
        }
    }
    let marks_shown = |source: &Range<usize>| line.marks.iter().any(|mark| source.start <= mark.range.start && source.end >= mark.range.end);
    for at in 0..merged.len() {
        if text[merged[at].source.clone()].starts_with('\u{21a9}') && line.reading {
            merged[at].before = px(4.);
        }
        let pad = match merged[at].look.background {
            Some((_, Shape::Code)) if !marks_shown(&merged[at].source) => 0.3,
            Some((_, Shape::Tag)) => 0.65,
            Some((_, Shape::Key)) => 0.25,
            _ => continue,
        };
        let pad = merged[at].look.size * pad;
        merged[at].before = pad;
        merged[at].after = pad;
    }
    merged
}

/// Whether Chromium may wrap between `a` and `b`, as measured in the original.
fn can_break(a: char, b: char) -> bool {
    let wide = |c: char| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFF60 | 0x1F300..=0x1FAFF);
    let closes = |c: char| c.is_whitespace() || ".,;:!?/)]}\"'»”".contains(c);
    match (a, b) {
        (IMAGE, _) | (_, IMAGE) => true,
        (' ', _) => true,
        (_, b) if closes(b) => false,
        ('?' | '-' | '–' | '—' | '…', _) => true,
        (_, '—') => true,
        (a, '(' | '[' | '{') => !a.is_alphanumeric() && !"([{<'_@^`$/".contains(a),
        (a, b) => wide(a) || wide(b),
    }
}

/// Stands for an image between words.
const IMAGE: char = '\u{fffc}';
/// Stands for what takes a row for itself.
const ALONE: char = '\u{1}';

/// Splits `widths` in rows no wider than `limit`; every row but the first starts at `hang`.
fn wrap(widths: &[(char, Pixels)], hang: Pixels, limit: Pixels) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let (mut start, mut x, mut last_break) = (0, px(0.), None);
    let mut at = 0;
    while at < widths.len() {
        let width = widths[at].1;
        if widths[at].0 == ALONE {
            if at > start {
                rows.push(start..at);
            }
            rows.push(at..at + 1);
            (start, x, last_break, at) = (at + 1, hang, None, at + 1);
            continue;
        }
        if x + width > limit + px(0.05) && at > start {
            let end = last_break.unwrap_or(at);
            rows.push(start..end);
            (start, x, last_break, at) = (end, hang, None, end);
            continue;
        }
        x += width;
        if widths[at].0 == '\n' {
            rows.push(start..at + 1);
            (start, x, last_break, at) = (at + 1, hang, None, at + 1);
            continue;
        }
        if at + 1 < widths.len() && can_break(widths[at].0, widths[at + 1].0) {
            last_break = Some(at + 1);
        }
        at += 1;
    }
    if start < widths.len() || rows.is_empty() {
        rows.push(start..widths.len());
    }
    rows
}

pub(crate) fn lay_out(line: &Line, width: Pixels, theme: &AppTheme, natural_size: &dyn Fn(&InlineImage) -> Option<gpui::Size<f32>>, window: &Window) -> LaidLine {
    let (base, row_height) = base_look(line, theme);
    let pieces = pieces(line, &base, theme);
    let shape = |text: &str, look: &Look| shape(text, look, window);
    let probe = shape("x", &base);
    let (ascent, descent) = (probe.ascent.round(), probe.descent.abs().round());

    // One entry per character, or per widget.
    let mut clusters: Vec<(char, Pixels)> = Vec::new();
    let mut origins: Vec<(usize, usize)> = Vec::new();
    let mut shapes = Vec::with_capacity(pieces.len());
    let mut formulas: HashMap<usize, Rc<Drawn>> = HashMap::new();
    for (index, piece) in pieces.iter().enumerate() {
        let widget = match piece.show {
            Show::Text => None,
            Show::Blank(width) => Some(width),
            Show::Break | Show::Image(_) => Some(px(0.)),
            Show::Bullet => Some(shape("- ", &piece.look).width),
            Show::Quote(mark) => Some(shape(mark, &piece.look).width),
            Show::Entity(sign) => Some(shape(sign.encode_utf8(&mut [0; 4]), &piece.look).width),
            Show::Check(_) => Some(px(CHECK_ROOM + CHECK * em(base.size))),
            Show::LinkIcon => Some(base.size * 0.9),
            Show::Formula(display) => {
                let formula = typeset(line.text[piece.source.clone()].trim_matches('$'), display);
                let sign = |glyph: &crate::math::Glyph| {
                    let face = font(format!("mjx-tex-{}", glyph.face));
                    shape(glyph.ch.encode_utf8(&mut [0; 4]), &Look { font: face, size: base.size * glyph.size, ..base.clone() })
                };
                let width = base.size * formula.width;
                formulas.insert(index, Rc::new(Drawn { signs: formula.glyphs.iter().map(sign).collect(), formula }));
                Some(width)
            }
        };
        if let Some(width) = widget {
            let stands_for = match piece.show {
                Show::LinkIcon => ')',
                Show::Break => '\n',
                Show::Image(_) => IMAGE,
                Show::Formula(true) => ALONE,
                Show::Formula(false) | Show::Quote(_) => 'x',
                Show::Entity(sign) => sign,
                _ => '\u{a0}',
            };
            clusters.push((stands_for, piece.before + width));
            origins.push((index, piece.source.start));
            shapes.push(None);
            continue;
        }
        let text = &line.text[piece.source.clone()];
        let shaped = shape(text, &piece.look);
        let first = clusters.len();
        for (at, c) in text.char_indices() {
            let advance = shaped.x_for_index(at + c.len_utf8()) - shaped.x_for_index(at) + piece.look.spacing;
            // An address wraps anywhere in the source, like text without words.
            let address = !line.live && piece.look.underline.is_some();
            clusters.push((if address { '\u{4e00}' } else { c }, advance));
            origins.push((index, piece.source.start + at));
        }
        share_ligatures(&mut clusters[first..]);
        if let Some(cluster) = clusters.get_mut(first) {
            cluster.1 += piece.before;
        }
        if let Some(cluster) = clusters.last_mut() {
            cluster.1 += piece.after;
        }
        shapes.push(Some(shaped));
    }

    // Later rows start where the text of the first one does.
    let quote = line.kind == LineBlockKind::Blockquote;
    let hangs = quote || line.kind == LineBlockKind::ListItem;
    let lead_end = match list_item(&line.text).filter(|_| !quote) {
        Some(ListItem { task: Some((range, _)), .. }) => range.end + 1,
        Some(item) => item.marker.end + 1,
        None => line.text.len() - line.text.trim_start_matches(['>', ' ']).len(),
    };
    let hang = clusters.iter().zip(&origins).take_while(|(_, (_, at))| hangs && *at < lead_end).fold(px(0.), |x, (cluster, _)| x + cluster.1);
    let code = matches!(line.kind, LineBlockKind::CodeFence | LineBlockKind::CodeBody);
    let inset = px(if code { CODE_PAD } else { 0. });
    let hang = hang.floor() + inset;
    let image_size = |index: usize| match pieces[index].show {
        Show::Image(at) => Some(match &line.images[at].control {
            Some(control) => control.room(|text, size| shape(text, &control_look(&base, size, theme)).width),
            None => (line.images[at].size(natural_size(&line.images[at]), width - hang), px(0.)),
        }),
        _ => None,
    };
    for (cluster, (index, _)) in clusters.iter_mut().zip(&origins) {
        cluster.1 = image_size(*index).map_or(cluster.1, |(size, _)| size.width);
    }

    let (mut natural, mut longest, mut row, mut part) = (px(0.), px(0.), inset, inset);
    for (at, (c, width)) in clusters.iter().enumerate() {
        row += *width;
        // An image shrinks as much as needed.
        part += if *c == IMAGE { px(0.) } else { *width };
        natural = natural.max(row);
        longest = longest.max(part);
        if *c == '\n' {
            row = inset;
        }
        if *c == '\n' || clusters.get(at + 1).is_some_and(|(next, _)| can_break(*c, *next)) {
            part = inset;
        }
    }

    let mut fragments: Vec<Fragment> = Vec::new();
    let mut rows = Vec::new();
    let mut ranges = wrap(&clusters, hang, width.max(px(40.)) - inset * if hang > inset { 0. } else { 1. });
    if clusters.len() > 1 && clusters[0].0 == ALONE && !line.reading {
        // While editing, what is before the formula keeps its row.
        ranges.insert(0, 0..0);
    }
    let count = ranges.len();
    // Room for the text of a row over its baseline and under it.
    let over = (row_height - ascent - descent) / 2. + ascent;
    let under = row_height - over;
    let mut top = px(0.);
    for (row, range) in ranges.into_iter().enumerate() {
        let first = fragments.len();
        let mut x = if row == 0 { inset } else { hang };
        let mut at = range.start;
        while at < range.end {
            let index = origins[at].0;
            let piece = &pieces[index];
            let end = (at..range.end).find(|next| origins[*next].0 != index).unwrap_or(range.end);
            let starts = at == 0 || origins[at - 1].0 != index;
            let ends = end == clusters.len() || origins[end].0 != index;
            let source = match ends {
                true => origins[at].1..piece.source.end,
                false => origins[at].1..origins[end].1,
            };
            let before = if starts { piece.before } else { px(0.) };
            let after = if ends && piece.show == Show::Text { piece.after } else { px(0.) };
            let total = clusters[at..end].iter().fold(px(0.), |sum, cluster| sum + cluster.1);
            let text = if piece.show == Show::Text { line.text[source.clone()].to_owned() } else { String::new() };
            let shaped = match &shapes[index] {
                Some(whole) if starts && ends => Some(whole.clone()),
                Some(_) => Some(shape(&text, &piece.look)),
                None => None,
            };
            let formula = formulas.get(&index).cloned();
            fragments.push(Fragment { piece: index, source, x: x + before, width: total - before - after, text, shaped, formula, image: image_size(index).map(|(size, _)| (px(0.), size.height)) });
            x += total;
            at = end;
        }
        let alone = clusters.get(range.start).is_some_and(|(c, _)| *c == ALONE) && !range.is_empty();
        let shift = (width - x).max(px(0.)) * if alone { 0.5 } else { line.align };
        fragments[first..].iter_mut().for_each(|fragment| fragment.x += shift);
        let start = match fragments.get(first) {
            _ if row == 0 => 0,
            Some(fragment) => fragment.source.start,
            None => fragments.last().map_or(0, |last| last.source.end),
        };
        let end = fragments.last().map_or(line.text.len(), |fragment| fragment.source.end);
        // The space around a formula on its own is an em, less at the ends of what is read.
        let edge = |end: bool| base.size * if end { 0.3 } else { 1. };
        let (mut rise, mut fall) = (over, under);
        // One with a tag is only as tall as its signs.
        let tagged = |fragment: &Fragment| fragment.formula.as_ref().is_some_and(|drawn| drawn.formula.glyphs.iter().any(|glyph| glyph.tag));
        if alone && fragments[first..].iter().any(tagged) {
            (rise, fall) = (px(0.), px(0.));
        }
        // While editing an image reaches the bottom of its row, except in tables.
        let on_baseline = line.reading || line.tint.is_some();
        let is_html = |fragment: &Fragment| matches!(pieces[fragment.piece].show, Show::Image(at) if line.images[at].html);
        for fragment in &fragments[first..] {
            let look = &pieces[fragment.piece].look;
            if let Some((_, height)) = fragment.image {
                let drop = image_size(fragment.piece).map_or(px(0.), |(_, drop)| drop);
                fall = fall.max(drop);
                let height = height - drop;
                rise = rise.max(if on_baseline || is_html(fragment) { height } else { height - under });
            } else if let Some(drawn) = &fragment.formula {
                rise = rise.max(base.size * drawn.formula.above);
                fall = fall.max(base.size * drawn.formula.below);
            } else if let Some(shaped) = fragment.shaped.as_ref().filter(|_| look.grows) {
                let (ascent, descent) = (shaped.ascent, shaped.descent.abs());
                let gap = (look.size * 1.5 - ascent - descent) / 2.;
                rise = rise.max(look.raise + gap + ascent);
                fall = fall.max(gap + descent - look.raise);
            }
        }
        if alone {
            rise += edge(line.ends[0] && row == 0);
            fall += edge(line.ends[1] && row + 1 == count);
        }
        for fragment in &mut fragments[first..] {
            let below = if on_baseline || is_html(fragment) { image_size(fragment.piece).map_or(px(0.), |(_, drop)| drop) } else { fall };
            if let Some((top_of_image, height)) = &mut fragment.image {
                *top_of_image = top + rise - *height + below;
            }
        }
        rows.push(Row { fragments: first..fragments.len(), source: start..end, top, height: rise + fall, drop: rise - over });
        top += rise + fall;
    }
    if let Some(last) = rows.last_mut() {
        last.source.end = line.text.len();
    }

    let (pad_top, pad_bottom) = match line.kind {
        // Measured: the row of a second level title is 1 px taller here than in reading mode.
        LineBlockKind::Heading(2) if line.live && !line.reading => (theme.spacing.size_4_4, px(1.)),
        LineBlockKind::Heading(2) if !line.reading => (px(0.), px(1.)),
        LineBlockKind::Heading(_) if line.live && !line.reading => (theme.spacing.size_4_4, px(0.)),
        LineBlockKind::ListItem => (px(LIST_PAD * em(base.size)), px(LIST_PAD * em(base.size))),
        _ => (px(0.), px(0.)),
    };
    rows.iter_mut().for_each(|row| row.top += pad_top);
    fragments.iter_mut().filter_map(|fragment| fragment.image.as_mut()).for_each(|(top, _)| *top += pad_top);
    // An image alone in its line leaves its room when its source shows.
    let alone = line.below.as_ref().filter(|image| line.text[..image.range.start].trim().is_empty() && line.text[image.range.end..].trim().is_empty());
    let top = top.max(alone.map_or(px(0.), |image| image.size(natural_size(image), width).height));
    let guides = pieces.iter().take_while(|piece| matches!(piece.show, Show::Blank(_))).count();
    LaidLine {
        height: pad_top + top + pad_bottom,
        guides: if code || pieces.get(guides).is_some_and(|piece| matches!(piece.show, Show::Formula(true))) { 0 } else { guides },
        em: em(base.size),
        len: line.text.len(),
        pieces,
        fragments,
        rows,
        row_height,
        pad_top,
        ascent,
        descent,
        inset: inset + (width - inset).max(px(0.)) * line.align,
        natural,
        longest,
    }
}

/// A line where it was last drawn.
#[derive(Clone)]
pub(crate) struct PaintedLine {
    pub line: Rc<Line>,
    pub laid: Rc<LaidLine>,
    pub origin: Point<Pixels>,
    pub width: Pixels,
    /// What the pointer has to be over: the line, or its whole cell.
    pub area: Bounds<Pixels>,
}

/// What a press does besides moving the caret.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorClick {
    Handle(crate::TableHandle),
    Link(LinkTarget),
    /// The checkbox of this line.
    Task(usize),
    Fold(usize),
    Copy(usize),
    /// The strips next to the table that starts at this line.
    AddRow(usize),
    AddColumn(usize),
    /// The application only gets the ones that open the viewer.
    Image(ImagePart, ImageId),
    /// The editor changed the note by itself.
    Changed,
}

pub(crate) type ClickHandler = Rc<dyn Fn(EditorClick, &mut Window, &mut App)>;

impl PaintedLine {
    pub fn bounds(&self) -> Bounds<Pixels> {
        Bounds { origin: self.origin, size: size(self.width, self.laid.height) }
    }

    /// Whether `byte` of the document is in its text.
    pub fn holds(&self, byte: usize) -> bool {
        (self.line.start..=self.line.start + self.line.text.len()).contains(&byte)
    }

    pub fn byte_at(&self, position: Point<Pixels>) -> usize {
        let y = position.y - self.origin.y;
        let row = self.laid.rows.iter().rposition(|row| row.top <= y).unwrap_or(0);
        self.laid.byte_at(row, position.x - self.origin.x)
    }

    /// Top left corner of the caret at `byte`, and its height.
    pub fn caret(&self, byte: usize) -> (Point<Pixels>, Pixels) {
        let (row, x) = self.laid.place(byte);
        if let Some((top, height)) = self.laid.image_beside(byte).and_then(|fragment| fragment.image) {
            return (self.origin + point(x, top), height);
        }
        let baseline = self.baseline(row);
        (point(self.origin.x + x, baseline - self.laid.ascent), self.laid.ascent + self.laid.descent)
    }

    fn baseline(&self, row: usize) -> Pixels {
        let laid = &self.laid;
        let gap = (laid.row_height - laid.ascent - laid.descent) / 2.;
        (self.origin.y + laid.row_top(row) + laid.rows[row].drop + gap).round() + laid.ascent
    }

    /// Where a part of the line is, row by row. `goes_on` adds the line break at the end.
    pub fn stretches(&self, part: Range<usize>, goes_on: bool) -> Vec<Bounds<Pixels>> {
        let (laid, from, to) = (&self.laid, part.start, part.end);
        let mut out = Vec::new();
        for (index, row) in laid.rows.iter().enumerate() {
            if from > row.source.end || to < row.source.start || (from == row.source.end && index + 1 < laid.rows.len()) {
                continue;
            }
            let fragments = &laid.fragments[row.fragments.clone()];
            let right = fragments.last().map_or(laid.inset, |last| last.x + last.width);
            let start = if from <= row.source.start { fragments.first().map_or(laid.inset, |first| first.x) } else { laid.place(from).1 };
            let stop = if to >= row.source.end { right } else { laid.place(to).1 };
            let stop = if goes_on && index + 1 == laid.rows.len() { stop + px(LINE_BREAK) } else { stop };
            let origin = self.origin + point(start, laid.row_top(index));
            out.push(Bounds { origin, size: size(stop - start, row.height) });
        }
        out
    }

    /// The part of the line that is selected while reading, and whether the selection goes on.
    fn picked(&self, picked: Option<[(usize, usize); 2]>) -> Option<(Range<usize>, bool)> {
        let [from, to] = picked.map(|[a, b]| if a <= b { [a, b] } else { [b, a] })?;
        let slot = self.line.slot;
        (from != to && (from.0..=to.0).contains(&slot)).then(|| {
            let end = self.line.text.len();
            let start = if from.0 == slot { from.1.min(end) } else { 0 };
            (start..if to.0 == slot { to.1.min(end).max(start) } else { end }, to.0 > slot)
        })
    }

    /// What is seen of a part of the line, without its marks.
    fn shown(&self, part: Range<usize>) -> String {
        let mut out = String::new();
        for fragment in &self.laid.fragments {
            let (from, to) = (part.start.max(fragment.source.start), part.end.min(fragment.source.end));
            if from >= to {
                continue;
            }
            match self.laid.pieces[fragment.piece].show {
                Show::Text if fragment.text.len() == fragment.source.len() => {
                    out += fragment.text.get(from - fragment.source.start..to - fragment.source.start).unwrap_or_default();
                }
                Show::Text => out += &fragment.text,
                Show::Formula(_) => out += self.line.text.get(fragment.source.clone()).unwrap_or_default(),
                _ => {}
            }
        }
        out
    }

    pub fn row_bounds(&self, byte: usize) -> Bounds<Pixels> {
        let row = &self.laid.rows[self.laid.row_of(byte)];
        Bounds { origin: point(self.origin.x, self.origin.y + row.top), size: size(self.width, row.height) }
    }

    /// The byte `rows` rows away from `byte` at `x`, or how many are left past the edge of the line.
    pub fn step(&self, byte: usize, rows: isize, x: Pixels) -> Result<usize, isize> {
        let target = self.laid.row_of(byte) as isize + rows;
        if target < 0 {
            return Err(target + 1);
        }
        match target - self.laid.rows.len() as isize {
            past if past >= 0 => Err(past),
            _ => Ok(self.laid.byte_at(target as usize, x - self.origin.x)),
        }
    }

    /// Start and end of the row of `byte`.
    pub fn row_ends(&self, byte: usize) -> (usize, usize) {
        let row = self.laid.row_of(byte);
        (self.laid.rows[row].source.start, self.laid.byte_at(row, px(1e6)))
    }

    fn fold_arrow(&self) -> Option<Bounds<Pixels>> {
        let line = &self.line;
        (line.foldable || line.folded).then(|| {
            let item = line.kind == LineBlockKind::ListItem;
            let left = if item && line.live && !line.reading { LIST_INDENT * self.laid.em * self.laid.guides as f32 - 10. } else { -15. };
            let top = self.origin.y + self.laid.pad_top + (self.laid.row_height - px(10.)) / 2.;
            Bounds { origin: point(self.origin.x + px(left), top), size: size(px(10.), px(10.)) }
        })
    }

    /// The name of the language, on the first line of a block of code.
    fn flair(&self) -> Option<String> {
        let code = self.line.code.as_ref().filter(|code| code.first && !code.open && self.line.live)?;
        Some(language_name(code.language.as_deref()?))
    }

    /// The rows of a link, with the height of its letters.
    pub fn link_boxes(&self, part: Range<usize>) -> Vec<Bounds<Pixels>> {
        let raised = self.laid.fragments.iter().find(|fragment| fragment.source.contains(&part.start) && self.laid.pieces[fragment.piece].look.raise != px(0.));
        let mut rows = self.stretches(part, false);
        for row in &mut rows {
            (row.origin.y, row.size.height) = match raised {
                // It never goes on in another row.
                Some(fragment) => {
                    let letters = self.boxed(self.laid.place(fragment.source.start).0, fragment);
                    (letters.origin.y, letters.size.height)
                }
                None => (row.origin.y + px(2.), row.size.height - px(4.)),
            };
        }
        rows
    }

    /// The part of a link at a point, with its icon.
    pub fn link_part(&self, link: &LineLink, position: Point<Pixels>) -> Option<Bounds<Pixels>> {
        self.laid.rows.iter().enumerate().find_map(|(row, item)| {
            let fragments = self.laid.fragments[item.fragments.clone()].iter();
            let inside = fragments.filter(|at| link.range.start <= at.source.start && link.range.end >= at.source.end);
            let part = inside.map(|at| self.boxed(row, at)).reduce(|all, next| all.union(&next))?;
            let origin = point(part.origin.x, self.origin.y + self.laid.row_top(row) + px(2.));
            Some(Bounds { origin, size: size(part.size.width, item.height - px(4.)) }).filter(|part| part.contains(&position))
        })
    }

    /// Bounds of `fragment` as a box with its background.
    fn boxed(&self, row: usize, fragment: &Fragment) -> Bounds<Pixels> {
        let piece = &self.laid.pieces[fragment.piece];
        let baseline = self.baseline(row);
        let left = if fragment.source.start == piece.source.start { piece.before } else { px(0.) };
        let right = if fragment.source.end == piece.source.end { piece.after } else { px(0.) };
        let (ascent, descent) = fragment.shaped.as_ref().map_or((self.laid.ascent, self.laid.descent), |shaped| (shaped.ascent.round(), shaped.descent.abs().round()));
        let pad = match piece.look.background {
            Some((_, Shape::Code)) => piece.look.size * 0.15,
            Some((_, Shape::Tag)) => piece.look.size * 0.25,
            Some((_, Shape::Key)) => piece.look.size * 0.1,
            _ => px(0.),
        };
        let origin = point(self.origin.x + fragment.x - left, baseline - piece.look.raise.round() - ascent - pad);
        Bounds { origin, size: size(fragment.width + left + right, ascent + descent + pad * 2.) }
    }

    /// Around a whole link, whatever pieces it is drawn in.
    fn link_box(&self, link: &LineLink) -> Option<Bounds<Pixels>> {
        let rows = self.laid.rows.iter().enumerate().flat_map(|(row, item)| self.laid.fragments[item.fragments.clone()].iter().map(move |at| (row, at)));
        let inside = rows.filter(|(_, at)| link.range.start <= at.source.start && link.range.end >= at.source.end);
        inside.map(|(row, at)| self.boxed(row, at)).reduce(|all, next| all.union(&next))
    }

    /// The room at the sides of code and tags, which a selection does not cover while reading.
    fn paddings(&self) -> Vec<Bounds<Pixels>> {
        let mut out = Vec::new();
        for (row, item) in self.laid.rows.iter().enumerate() {
            for fragment in &self.laid.fragments[item.fragments.clone()] {
                let piece = &self.laid.pieces[fragment.piece];
                if piece.look.background.is_none_or(|(_, shape)| shape == Shape::Flat) {
                    continue;
                }
                let mut push = |x: Pixels, width: Pixels| {
                    let origin = self.origin + point(x, self.laid.row_top(row));
                    out.push(Bounds { origin, size: size(width, item.height) });
                };
                if fragment.source.start == piece.source.start {
                    push(fragment.x - piece.before, piece.before);
                }
                if fragment.source.end == piece.source.end {
                    push(fragment.x + fragment.width, piece.after);
                }
            }
        }
        out
    }

    fn check_box(&self, row: usize, fragment: &Fragment) -> Bounds<Pixels> {
        let side = CHECK * self.laid.em;
        let origin = point(self.origin.x + fragment.x + px(7.3 - (side - CHECK) / 4.), self.origin.y + self.laid.row_top(row) + self.laid.rows[row].drop + px(4.3 + (side - CHECK) * 0.3));
        Bounds { origin, size: size(px(side), px(side)) }
    }

    /// Links that are not showing their marks, and checkboxes.
    fn targets(&self) -> Vec<(Bounds<Pixels>, EditorClick)> {
        let mut out = self.image_targets();
        for (row, fragment) in self.laid.rows.iter().enumerate().flat_map(|(row, item)| item.fragments.clone().map(move |at| (row, at))) {
            let fragment = &self.laid.fragments[fragment];
            match self.laid.pieces[fragment.piece].show {
                Show::Check(_) => out.push((self.check_box(row, fragment), EditorClick::Task(self.line.row))),
                Show::Text | Show::LinkIcon if self.line.live => {
                    let inside = |link: &&LineLink| link.range.start <= fragment.source.start && link.range.end >= fragment.source.end;
                    if let Some(link) = self.line.links.iter().find(inside)
                        && (matches!(link.target, LinkTarget::Tag(_)) || !self.line.touched_here(link.range.clone()))
                    {
                        out.push((self.boxed(row, fragment), EditorClick::Link(link.target.clone())));
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// The bytes of the note that make the HTML drawn at a point.
    pub fn html_at(&self, position: Point<Pixels>) -> Option<Range<usize>> {
        let mut fragments = self.laid.rows.iter().enumerate().flat_map(|(row, item)| item.fragments.clone().map(move |at| (row, at)));
        let (_, at) = fragments.find(|(row, at)| self.boxed(*row, &self.laid.fragments[*at]).contains(&position))?;
        let source = &self.laid.fragments[at].source;
        let elements = self.line.spans.iter().filter(|span| matches!(span.kind, HighlightKind::Html(_))).map(|span| &span.range);
        let images = self.line.images.iter().filter(|image| image.html).map(|image| &image.range);
        let around = elements.chain(images).filter(|range| range.start <= source.start && source.end <= range.end);
        let range = around.max_by_key(|range| range.len()).filter(|range| self.line.live && !self.line.touched_here((*range).clone()))?;
        Some(self.line.start + range.start..self.line.start + range.end)
    }

    /// The bytes of the note inside the marks of the drawn formula at a point.
    pub fn formula_at(&self, position: Point<Pixels>) -> Option<Range<usize>> {
        let fragments = self.laid.rows.iter().enumerate().flat_map(|(row, item)| item.fragments.clone().map(move |at| (row, at)));
        let mut formulas = fragments.map(|(row, at)| (row, &self.laid.fragments[at])).filter(|(_, fragment)| fragment.formula.is_some());
        let (_, fragment) = formulas.find(|(row, fragment)| {
            let boxed = self.boxed(*row, fragment);
            // One on its own takes the whole row.
            let alone = matches!(self.laid.pieces[fragment.piece].show, Show::Formula(true));
            boxed.contains(&position) || alone && self.bounds().contains(&position) && (boxed.top()..boxed.bottom()).contains(&position.y)
        })?;
        let source = self.laid.pieces[fragment.piece].source.clone();
        let text = &self.line.text[source.clone()];
        let marks = (text.len() - text.trim_matches('$').len()) / 2;
        Some(self.line.start + source.start + marks..self.line.start + source.end - marks)
    }

    pub fn click(&self, position: Point<Pixels>) -> Option<EditorClick> {
        if let Some(arrow) = self.fold_arrow()
            && arrow.dilate(px(5.)).contains(&position)
        {
            return Some(EditorClick::Fold(self.line.row));
        }
        let flair = Bounds { origin: point(self.origin.x + self.width - px(60.), self.origin.y + px(6.)), size: size(px(54.), px(26.)) };
        if self.flair().is_some() && flair.contains(&position) {
            return Some(EditorClick::Copy(self.line.row));
        }
        self.targets().into_iter().find(|(bounds, _)| bounds.contains(&position)).map(|(_, click)| click)
    }
}

fn language_name(written: &str) -> String {
    const CAPITAL: &str = "rust python c java kotlin dart swift scala groovy go lua markdown ruby dockerfile haskell r perl nginx clojure erlang";
    let lower = written.split(',').next().unwrap_or_default().to_lowercase();
    let id = lower.as_str();
    let known = [
        ("js javascript", "JavaScript"), ("jsx", "JSX"), ("ts typescript", "TypeScript"), ("tsx", "TypeScript-JSX"), ("rs", "Rust"),
        ("py", "Python"), ("json json5", "JSON"), ("toml", "TOML"), ("css", "CSS"), ("scss", "SCSS"), ("less", "LESS"), ("html", "HTML"),
        ("xml", "XML"), ("sh bash shell zsh", "Shell"), ("yaml yml", "YAML"), ("h", "C"), ("cpp c++", "C++"), ("cs csharp", "C#"),
        ("kt", "Kotlin"), ("php", "PHP"), ("sql", "SQL"), ("mysql", "MySQL"), ("sqlite", "SQLite"), ("postgresql", "PostgreSQL"),
        ("diff patch", "diff"), ("ini properties", "Properties files"), ("txt text conf", "Plain Text"), ("md", "Markdown"), ("rb", "Ruby"),
        ("powershell", "PowerShell"), ("latex", "LaTeX"), ("vue", "Vue.js Component"), ("cmake", "CMake"), ("http", "HTTP"),
    ];
    if let Some((_, name)) = known.iter().find(|(known, _)| known.split(' ').any(|known| known == id)) {
        return (*name).to_owned();
    }
    if !CAPITAL.split(' ').any(|known| known == id) {
        return written.to_owned();
    }
    let mut chars = id.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// What the lines of one editor keep between frames.
/// What the search inside the note has found.
#[derive(Debug, Default)]
pub struct Find {
    /// Bytes of the note, while it is edited.
    pub ranges: Vec<Range<usize>>,
    /// Text to look for in what is drawn, while it is read. In lowercase.
    pub query: String,
    pub current: usize,
    /// Marks every match and not only the current one.
    pub all: bool,
    /// Takes the current one to the middle of the view the next time it is drawn.
    pub seek: bool,
    /// Matches drawn in the last frame of the reading mode, and what scrolls there.
    pub seen: usize,
    pub scroll: Option<ScrollHandle>,
}

/// Places of `query`, which has to be in lowercase, whatever the case of the text.
pub fn find_all(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let Some(first) = query.chars().next() else { return out };
    let mut from = 0;
    for (at, c) in text.char_indices() {
        if at < from || !c.to_lowercase().eq(first.to_lowercase()) {
            continue;
        }
        let mut rest = query.chars();
        let mut end = at;
        for c in text[at..].chars() {
            if rest.as_str().is_empty() || !c.to_lowercase().all(|c| rest.next() == Some(c)) {
                break;
            }
            end += c.len_utf8();
        }
        let same = text[at..end].chars().flat_map(char::to_lowercase).eq(query.chars());
        if same {
            out.push(at..end);
            from = end;
        }
    }
    out
}

/// Where a table was drawn: its first line and its borders.
#[derive(Clone, Debug)]
pub(crate) struct TableBox {
    pub line: usize,
    pub xs: Vec<Pixels>,
    pub ys: Vec<Pixels>,
}

impl TableBox {
    pub fn contains(&self, at: Point<Pixels>) -> bool {
        let within = |borders: &[Pixels], at: Pixels| borders.first().is_some_and(|first| at >= *first) && borders.last().is_some_and(|last| at < *last);
        within(&self.xs, at.x) && within(&self.ys, at.y)
    }

    /// Row and column of the cell at a point, or of the nearest one.
    pub fn place(&self, at: Point<Pixels>) -> (usize, usize) {
        let find = |borders: &[Pixels], at: Pixels| borders.partition_point(|border| *border <= at).clamp(1, borders.len() - 1) - 1;
        (find(&self.ys, at.y), find(&self.xs, at.x))
    }
}

#[derive(Clone, Default)]
pub(crate) struct Shared {
    pub find: Rc<RefCell<Find>>,
    pub cache: Rc<RefCell<HashMap<usize, (u64, Rc<LaidLine>)>>>,
    /// Lines drawn in the last frame, from top to bottom.
    pub painted: Rc<RefCell<Vec<PaintedLine>>>,
    /// The line under the pointer, which shows its fold arrow.
    pub hovered: Rc<Cell<Option<usize>>>,
    pub scroll: ScrollHandle,
    pub reveal: Rc<Cell<Option<usize>>>,
    /// The last row of what a jump leaves in the middle, and where its first one is once known.
    pub centre: Rc<Cell<Option<(usize, Option<(Pixels, Pixels)>)>>>,
    /// The link, checkbox or button under the pointer.
    pub(crate) hot: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The one pressed while reading: it acts when the button is released over it.
    pub(crate) pressed: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the next line starts, with the fraction of a pixel that the layout of GPUI rounds off.
    pub flow: Rc<Cell<Pixels>>,
    /// Buttons next to the tables.
    pub buttons: Rc<RefCell<Vec<(Bounds<Pixels>, EditorClick)>>>,
    pub tables: Rc<RefCell<Vec<TableBox>>>,
    /// Callouts, embeds and the like: where the caret goes when a selection is dragged over them, and the bytes that a press selects.
    pub blocks: Rc<RefCell<Vec<(Bounds<Pixels>, (usize, usize), Range<usize>)>>>,
    pub parsed: Rc<RefCell<HashMap<u64, Rc<crate::reading::Parsed>>>>,
    /// What is selected while reading: the slots and bytes where it starts and where the pointer is.
    pub picked: Rc<Cell<Option<[(usize, usize); 2]>>>,
    /// Where the blocks were drawn while reading.
    pub spots: Rc<RefCell<Vec<(Spot, Bounds<Pixels>)>>>,
    /// Where the next frame has to go.
    pub sought: Rc<Cell<Option<Spot>>>,
    /// Where what is being dragged would go, in bytes of the note.
    pub dropping: Rc<Cell<Option<usize>>>,
    /// The row that goes at the top once the note is drawn.
    pub first: Rc<Cell<Option<f32>>>,
    /// It goes in the middle of the view and not at the top.
    pub middle: Rc<Cell<bool>>,
    /// The place lit up after a jump, and since when.
    pub flash: Rc<Cell<Option<(Spot, std::time::Instant)>>>,
    /// Images that are already loaded.
    pub images: Rc<RefCell<HashMap<Arc<std::path::Path>, Arc<gpui::RenderImage>>>>,
    /// The images whose buttons show or are going away, and since when.
    pub fades: Rc<RefCell<HashMap<ImageId, (bool, std::time::Instant)>>>,
}

impl Shared {
    /// Forgets the places of the last frame.
    pub fn start_frame(&self, top: Pixels) {
        self.flow.set(top);
        self.painted.borrow_mut().clear();
        self.buttons.borrow_mut().clear();
        self.tables.borrow_mut().clear();
        self.blocks.borrow_mut().clear();
        self.spots.borrow_mut().clear();
    }

    /// The rows of the note that were drawn and where they start, from top to bottom.
    fn drawn_rows(&self) -> Vec<(f32, Pixels)> {
        let mut rows: Vec<_> = match self.find.borrow().scroll {
            Some(_) => {
                let spots = self.spots.borrow();
                spots.iter().filter_map(|(spot, bounds)| if let Spot::Row(row) = spot { Some((*row as f32, bounds.top())) } else { None }).collect()
            }
            None => self.painted.borrow().iter().map(|line| (line.line.row as f32, line.area.top())).collect(),
        };
        rows.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)));
        rows.dedup_by_key(|(row, _)| *row);
        rows
    }

    fn scrolled_by(&self) -> ScrollHandle {
        self.find.borrow().scroll.clone().unwrap_or_else(|| self.scroll.clone())
    }

    /// The row at the top of the view, with the part of it that is hidden; 0 without scrolling.
    pub fn top_row(&self) -> f32 {
        let scroll = self.scrolled_by();
        if scroll.offset().y >= px(0.) { 0. } else { row_at(&self.drawn_rows(), scroll.bounds().top()) }
    }

    /// Puts a row, or a part of it, at the top of the view.
    pub fn scroll_to_row(&self, row: f32) {
        let scroll = self.scrolled_by();
        let offset = match place_of(&self.drawn_rows(), row) {
            Some(top) if row > 0. => (scroll.offset().y + scroll.bounds().top() - top).min(px(0.)).max(-scroll.max_offset().height),
            _ => px(0.),
        };
        scroll.set_offset(point(scroll.offset().x, offset));
    }

    fn spot(&self, spot: Spot) -> Option<Bounds<Pixels>> {
        if let Spot::Reference(note, at) = spot {
            let wanted = LinkTarget::Footnote(note);
            let painted = self.painted.borrow();
            let mut uses = painted.iter().flat_map(|line| line.line.links.iter().filter(|link| link.target == wanted).map(move |link| (line, link)));
            return uses.nth(at).and_then(|(line, link)| line.link_box(link));
        }
        self.spots.borrow().iter().find(|(known, _)| *known == spot).map(|(_, bounds)| *bounds)
    }

    /// Scrolls to the place that was asked for, once it is known where it is.
    pub fn go_to_sought(&self, window: &mut Window) {
        let middle = self.middle.take();
        let first = self.first.take();
        let Some(sought) = self.sought.take() else {
            if let Some(row) = first {
                let shared = self.clone();
                window.on_next_frame(move |window, _| {
                    shared.scroll_to_row(row);
                    window.refresh();
                });
            }
            return;
        };
        let mut into = 0;
        let spot = match sought {
            // The deepest block that starts there or before.
            Spot::Row(row) => {
                let rows: Vec<_> = self.spots.borrow().iter().filter_map(|(spot, _)| if let Spot::Row(at) = spot { Some(*at) } else { None }).collect();
                let first = rows.into_iter().filter(|at| *at <= row).max().unwrap_or(row);
                into = row - first;
                Spot::Row(first)
            }
            spot => spot,
        };
        let (Some(bounds), Some(scroll)) = (self.spot(spot), self.find.borrow().scroll.clone()) else { return };
        self.flash.set(Some((spot, std::time::Instant::now())));
        let view = scroll.bounds();
        let by = if middle {
            let height = self.painted.borrow().first().map_or(px(24.), |line| line.laid.row_height);
            let line = bounds.top() + (height * into as f32).min((bounds.size.height - height).max(px(0.)));
            view.center().y - height / 2. - line
        } else if matches!(spot, Spot::Row(_)) { view.top() - bounds.top() } else { view.center().y - bounds.center().y };
        let target = scroll.offset().y + by;
        window.on_next_frame(move |window, _| {
            scroll.set_offset(point(scroll.offset().x, target.min(px(0.)).max(-scroll.max_offset().height)));
            window.refresh();
        });
    }

    /// The light of the last jump: it takes a quarter of a second to come and to go, and lasts three.
    pub fn paint_flash(&self, color: Hsla, window: &mut Window) {
        let Some((spot, since)) = self.flash.get() else { return };
        let since = since.elapsed().as_secs_f32();
        let part = (since / 0.25).min((3.25 - since) / 0.25).min(1.);
        if part < 0. {
            return self.flash.set(None);
        }
        if let Some(bounds) = self.spot(spot) {
            window.paint_quad(fill(bounds, color.opacity(gpui::ease_in_out(part))).corner_radii(px(4.)));
        }
        window.request_animation_frame();
    }

    /// The place of an element that starts where the last one ended, and that the layout put at `top`.
    pub fn exact_top(&self, top: Pixels, tracked: bool) -> Pixels {
        let flow = self.flow.get();
        if tracked && (flow - top).abs() <= px(1.) { flow } else { top }
    }

    /// The line at `position`, or the closest one.
    pub fn line_at(&self, position: Point<Pixels>) -> Option<PaintedLine> {
        let painted = self.painted.borrow();
        let first = painted.iter().position(|line| position.y < line.area.bottom()).or(painted.len().checked_sub(1))?;
        let top = painted[first].area.top();
        let same = painted[first..].iter().take_while(|line| line.area.top() == top);
        Some(same.clone().find(|line| position.x < line.area.right()).or(same.last())?.clone())
    }

    /// The text selected while reading.
    pub fn picked_text(&self) -> String {
        let mut out = String::new();
        let mut last: Option<&PaintedLine> = None;
        let painted = self.painted.borrow();
        for line in painted.iter() {
            let Some((part, _)) = line.picked(self.picked.get()) else { continue };
            out += match last {
                None => "",
                // Two cells of a row.
                Some(last) if last.area.top() == line.area.top() && last.area.left() != line.area.left() => "\t",
                Some(last) if matches!(last.line.kind, LineBlockKind::Normal | LineBlockKind::Footnote) && last.line.ends[1] && !last.line.tight => "\n\n",
                Some(_) => "\n",
            };
            out += &line.shown(part);
            last = Some(line);
        }
        out
    }

    /// The width `line` would like, and the least it can take without cutting words.
    pub fn widths(&self, line: &Line, theme: &AppTheme, window: &Window) -> (Pixels, Pixels) {
        let laid = self.laid(line.slot | NATURAL, &Line { align: 0., ..line.clone() }, px(1e5), theme, window);
        (laid.natural, laid.longest)
    }

    pub fn laid(&self, slot: usize, line: &Line, width: Pixels, theme: &AppTheme, window: &Window) -> Rc<LaidLine> {
        let natural = |image: &InlineImage| self.natural_size(image);
        let key = line.key(width, theme, &natural);
        if let Some((_, laid)) = self.cache.borrow().get(&slot).filter(|(known, _)| *known == key) {
            return laid.clone();
        }
        let fresh = Rc::new(lay_out(line, width, theme, &natural, window));
        self.cache.borrow_mut().insert(slot, (key, fresh.clone()));
        fresh
    }

    /// Drops the lines that are no longer in the note.
    pub fn keep(&self, rows: usize, slots: usize) {
        let kept = |slot: usize| slot < rows || (SLOTS..slots).contains(&slot);
        self.cache.borrow_mut().retain(|slot, _| kept(slot & !NATURAL));
    }
}

/// Consecutive lines without widgets between them.
#[derive(Clone)]
pub(crate) struct Lines {
    /// The caret can be in them.
    pub tracked: bool,
    /// Text of the note being read, which can be selected.
    pub read: bool,
    /// As wide as the text instead of its container.
    pub fit: bool,
    pub lines: Rc<Vec<Rc<Line>>>,
    pub shared: Shared,
    pub theme: Rc<AppTheme>,
    pub gutter: Option<Pixels>,
    /// Bytes of the document where the carets are.
    pub carets: Rc<[usize]>,
    /// The moment when they are not seen.
    pub blink: bool,
    pub head: usize,
    pub flash: Option<Range<usize>>,
    /// Handles the presses here instead of leaving them to the editor.
    pub on_click: Option<ClickHandler>,
}

type LaidLines = Rc<RefCell<(Pixels, Vec<Rc<LaidLine>>)>>;

fn lay_out_all(lines: &[Rc<Line>], width: Pixels, shared: &Shared, theme: &AppTheme, laid: &LaidLines, window: &Window) -> Pixels {
    let mut laid = laid.borrow_mut();
    if laid.0 != width || laid.1.len() != lines.len() {
        laid.0 = width;
        laid.1 = lines.iter().map(|line| shared.laid(line.slot, line, width, theme, window)).collect();
    }
    laid.1.iter().fold(px(0.), |height, line| height + line.height)
}

impl IntoElement for Lines {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

#[derive(Default)]
pub(crate) struct Prepared {
    pub painted: Vec<PaintedLine>,
    /// Links, checkboxes and buttons.
    pub targets: Vec<(Hitbox, EditorClick)>,
    /// Search matches, the current one and the others.
    found: Vec<(Bounds<Pixels>, bool)>,
}

impl Element for Lines {
    type RequestLayoutState = LaidLines;
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, LaidLines) {
        self.shared.load_images(self.lines.iter().map(|line| &**line), window, cx);
        let laid = LaidLines::default();
        let fit = self.fit;
        let width = if fit { gpui::Length::Auto } else { relative(1.).into() };
        let style = Style { size: size(width, gpui::Length::Auto), flex_shrink: if fit { 1. } else { 0. }, ..Style::default() };
        let (lines, shared, theme, gutter) = (self.lines.clone(), self.shared.clone(), self.theme.clone(), self.gutter);
        let id = window.request_measured_layout(style, {
            let laid = laid.clone();
            move |known, available, window, _| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    AvailableSpace::MaxContent if fit => Some(px(1e5)),
                    _ => None,
                });
                let mut width = width.unwrap_or(px(684.));
                let mut height = lay_out_all(&lines, width - gutter.unwrap_or_default(), &shared, &theme, &laid, window);
                if fit {
                    let widest = laid.borrow().1.iter().fold(px(0.), |widest, line| widest.max(line.natural));
                    width = width.min(widest.ceil());
                    height = lay_out_all(&lines, width, &shared, &theme, &laid, window);
                }
                size(width, height)
            }
        });
        (id, laid)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut LaidLines,
        window: &mut Window,
        _: &mut App,
    ) -> Prepared {
        let gutter = self.gutter.unwrap_or_default();
        let width = bounds.size.width - gutter;
        lay_out_all(&self.lines, width, &self.shared, &self.theme, laid, window);
        let mut top = self.shared.exact_top(bounds.top(), self.tracked);
        let mut prepared = Prepared::default();
        for (line, laid) in self.lines.iter().zip(&laid.borrow().1) {
            let origin = point(bounds.origin.x + gutter, top);
            let area = Bounds { origin, size: size(width, laid.height) };
            top += laid.height;
            self.place(PaintedLine { line: line.clone(), laid: laid.clone(), origin, width, area }, &mut prepared, window);
        }
        if self.tracked {
            self.shared.flow.set(top);
        }
        prepared
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut LaidLines,
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_all(prepared, window, cx);
    }
}

impl Lines {
    pub fn place(&self, painted: PaintedLine, prepared: &mut Prepared, window: &mut Window) {
        let line = &painted.line;
        let mask = window.content_mask().bounds;
        if self.tracked && self.shared.reveal.get() == Some(line.row) && (line.offset == 0 || self.head < line.start || painted.holds(self.head)) {
            self.shared.reveal.set(None);
            let end = line.start + line.text.len();
            let row = painted.row_bounds(self.head.clamp(line.start, end) - line.start);
            let scroll = self.shared.scroll.clone();
            let view = scroll.bounds();
            let delta = match self.shared.centre.get() {
                Some((last, _)) => {
                    self.shared.centre.set((last > line.row).then_some((last, Some((row.top(), row.bottom())))));
                    view.center().y - row.center().y
                }
                None => reveal_delta(row.top(), row.bottom(), view.top(), view.bottom()),
            };
            self.scroll_by(delta, window);
        } else if self.tracked
            && let Some((last, Some((top, _)))) = self.shared.centre.get()
            && line.row >= last
        {
            self.shared.centre.set(None);
            let (view, bottom) = (self.shared.scroll.bounds(), painted.area.bottom());
            if bottom - top <= view.size.height {
                self.scroll_by(view.center().y - (top + bottom) / 2., window);
            }
        }
        self.place_found(&painted, prepared, window);
        if painted.area.bottom() >= mask.top() && painted.area.top() <= mask.bottom() {
            for (bounds, click) in painted.targets() {
                // Pressing an image of a callout or an embed selects it all.
                if painted.line.reading && !self.read && matches!(click, EditorClick::Image(..)) {
                    continue;
                }
                prepared.targets.push((window.insert_hitbox(bounds, HitboxBehavior::Normal), click));
            }
            prepared.painted.push(painted.clone());
        }
        if self.tracked || self.read {
            self.shared.painted.borrow_mut().push(painted);
        }
    }

    fn scroll_by(&self, delta: Pixels, window: &mut Window) {
        if delta == px(0.) {
            return;
        }
        let scroll = self.shared.scroll.clone();
        let target = scroll.offset().y + delta;
        let reveal = self.shared.reveal.clone();
        window.on_next_frame(move |window, _| {
            if reveal.get().is_none() {
                scroll.set_offset(point(scroll.offset().x, target.min(px(0.)).max(-scroll.max_offset().height)));
                window.refresh();
            }
        });
    }

    /// Notes where the search matches of a line are.
    fn place_found(&self, painted: &PaintedLine, prepared: &mut Prepared, window: &mut Window) {
        let line = &painted.line;
        let mut find = self.shared.find.borrow_mut();
        let matches: Vec<(Range<usize>, bool)> = if self.tracked {
            let end = line.start + line.text.len();
            let here = |range: &Range<usize>| range.start >= line.start && range.end <= end;
            let ranges = find.ranges.iter().enumerate().filter(|(at, range)| (find.all || *at == find.current) && here(range));
            ranges.map(|(at, range)| (range.start - line.start..range.end - line.start, at == find.current || find.all)).collect()
        } else if line.reading && !find.query.is_empty() {
            let first = find.seen;
            let ranges = find_all(&line.text, &find.query);
            find.seen += ranges.len();
            ranges.into_iter().enumerate().map(|(at, range)| (range, first + at == find.current)).collect()
        } else {
            return;
        };
        for (range, current) in matches {
            let places = painted.stretches(range.clone(), false);
            if let Some(place) = places.first().filter(|_| current && std::mem::take(&mut find.seek)) {
                let scroll = find.scroll.clone().filter(|_| line.reading).unwrap_or_else(|| self.shared.scroll.clone());
                let view = scroll.bounds();
                let target = scroll.offset().y + view.center().y - place.center().y;
                window.on_next_frame(move |window, _| {
                    let target = target.min(px(0.)).max(-scroll.max_offset().height);
                    scroll.set_offset(point(scroll.offset().x, target));
                    window.refresh();
                });
            }
            prepared.found.extend(places.into_iter().map(|place| (place, current)));
        }
    }

    pub fn paint_all(&self, prepared: &Prepared, window: &mut Window, cx: &mut App) {
        for painted in &prepared.painted {
            self.paint_line(painted, window, cx);
        }
        for (place, current) in &prepared.found {
            let colors = &self.theme.colors;
            let (width, color) = if *current { (px(3.), colors.text_accent) } else { (px(2.), colors.text_normal.opacity(0.3)) };
            // The box of the text is 4 px lower than its row, and the ring goes around it.
            let around = Bounds {
                origin: place.origin + point(-width, px(2.) - width),
                size: place.size + size(width * 2., width * 2. - px(4.)),
            };
            window.paint_quad(gpui::outline(around, color, gpui::BorderStyle::Solid).corner_radii(width + px(2.)).border_widths(width));
        }
        // After the backgrounds, because it is taller than its line.
        for painted in &prepared.painted {
            for (at, bounds) in painted.image_boxes().into_iter().filter(|_| !painted.line.reading) {
                self.shared.paint_image_controls((painted.line.slot, at), &painted.line.images[at], bounds, &self.theme, window, cx);
            }
            if let Some(image) = &painted.line.below {
                let (origin, height) = painted.caret(image.range.start);
                let size = image.size(self.shared.natural_size(image), painted.width);
                self.shared.paint_image(image, Bounds { origin: origin + point(px(0.), height), size }, &self.theme, window);
            }
            if let Some(name) = painted.flair() {
                let name = small_text(&name, &self.theme, self.theme.colors.text_muted, window);
                let origin = point(painted.area.right() - px(14.) - name.width, painted.area.top() + px(10.));
                let _ = name.paint(origin, px(18.), window, cx);
            }
        }
        for (hitbox, click) in &prepared.targets {
            let style = match click {
                EditorClick::Link(_) => CursorStyle::PointingHand,
                EditorClick::Handle(_) => CursorStyle::OpenHand,
                EditorClick::Image(ImagePart::Corner, _) => CursorStyle::ResizeUpLeftDownRight,
                _ => CursorStyle::Arrow,
            };
            window.set_cursor_style(style, hitbox);
        }
        if let Some(on_click) = self.on_click.clone().filter(|_| !prepared.targets.is_empty()) {
            let targets = prepared.targets.clone();
            let (pressed, released) = (self.shared.pressed.clone(), self.shared.pressed.clone());
            let places: Vec<_> = targets.iter().map(|(hitbox, _)| hitbox.clone()).collect();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let under = places.iter().find(|hitbox| hitbox.is_hovered(window));
                pressed.set(under.map(|hitbox| hitbox.bounds));
                if under.is_some() {
                    cx.stop_propagation();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Bubble || event.button != MouseButton::Left {
                    return;
                }
                let Some(place) = released.get() else { return };
                if let Some((hitbox, click)) = targets.iter().find(|(hitbox, _)| hitbox.bounds == place) {
                    released.set(None);
                    if hitbox.is_hovered(window) {
                        on_click(click.clone(), window, cx);
                    }
                }
            });
        }
        let (hovered, hot) = (self.shared.hovered.clone(), self.shared.hot.clone());
        let rows: Vec<_> = prepared
            .painted
            .iter()
            .filter(|painted| painted.line.foldable)
            .map(|painted| {
                let origin = painted.area.origin - point(px(32.), px(0.));
                (painted.line.row, Bounds { origin, size: painted.area.size + size(px(32.), px(0.)) })
            })
            .collect();
        let targets: Vec<_> = prepared.targets.iter().map(|(hitbox, _)| hitbox.clone()).collect();
        let heat = move |window: &mut Window| {
            let over = targets.iter().find(|hitbox| hitbox.is_hovered(window)).map(|hitbox| hitbox.bounds);
            let mine = hot.get().is_some_and(|bounds| targets.iter().any(|hitbox| hitbox.bounds == bounds));
            if (over.is_some() || mine) && hot.get() != over {
                hot.set(over);
                window.refresh();
            }
        };
        // Something may have moved under a pointer that is still.
        let shared_heat = heat.clone();
        window.on_next_frame(move |window, _| shared_heat(window));
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, _| {
            if phase != gpui::DispatchPhase::Bubble {
                return;
            }
            let over = rows.iter().find(|(_, bounds)| bounds.contains(&event.position)).map(|(row, _)| *row);
            let mine = hovered.get().is_some_and(|row| rows.iter().any(|(known, _)| *known == row));
            if (over.is_some() || mine) && hovered.get() != over {
                hovered.set(over);
                window.refresh();
            }
            heat(window);
        });
    }

    fn paint_line(&self, painted: &PaintedLine, window: &mut Window, cx: &mut App) {
        let (theme, line, laid) = (&*self.theme, &*painted.line, &*painted.laid);
        let colors = &theme.colors;
        let bounds = painted.bounds();
        let quad = |window: &mut Window, x: f32, y: f32, width: f32, height: Pixels, color: Hsla| {
            let origin = point(bounds.origin.x + px(x), bounds.origin.y + px(y));
            window.paint_quad(fill(Bounds { origin, size: size(px(width), height) }, color));
        };

        if let Some(code) = &line.code {
            let radius = |yes: bool| if yes { theme.radius.s } else { px(0.) };
            let corners = gpui::Corners {
                top_left: radius(code.first),
                top_right: radius(code.first),
                bottom_left: radius(code.last),
                bottom_right: radius(code.last),
            };
            window.paint_quad(fill(bounds, colors.code_background).corner_radii(corners));
        }
        if line.kind == LineBlockKind::Blockquote && line.live {
            for level in 0..quote_level(&line.text) {
                quad(window, 15. * level as f32, 0., 2., bounds.size.height, colors.interactive_accent);
            }
        }
        if line.kind == LineBlockKind::ThematicBreak && laid.pieces.is_empty() {
            quad(window, 0., 11., unzoomed(bounds.size.width), px(2.), colors.background_modifier_border);
        }
        for level in 0..if options().indent_guides { laid.guides } else { 0 } {
            quad(window, if line.kind == LineBlockKind::Footnote && line.live { 12.8 } else if line.live { 14.6 * laid.em } else { 5. } + LIST_INDENT * laid.em * level as f32, 0., 1., bounds.size.height, colors.indentation_guide_color);
        }

        let rows = laid.rows.iter().enumerate().flat_map(|(row, item)| item.fragments.clone().map(move |at| (row, at)));
        let fragments: Vec<_> = rows.map(|(row, at)| (row, &laid.fragments[at])).collect();
        for (row, fragment) in &fragments {
            if let Some((color, shape)) = laid.pieces[fragment.piece].look.background {
                let bounds = painted.boxed(*row, fragment);
                let hot = line.reading && shape == Shape::Tag && self.shared.hot.get() == Some(bounds);
                let color = if hot { colors.interactive_accent.opacity(0.2) } else { color };
                let radius = match shape {
                    Shape::Flat => px(0.),
                    Shape::Code | Shape::Key => theme.radius.s,
                    Shape::Tag => bounds.size.height / 2.,
                };
                window.paint_quad(fill(bounds, color).corner_radii(radius));
            }
        }
        self.paint_ranges(painted, window);
        // The link under the pointer, whole even if it has several pieces.
        let hot = self.shared.hot.get().and_then(|hot| {
            let (_, fragment) = fragments.iter().find(|(row, fragment)| painted.boxed(*row, fragment) == hot)?;
            line.links.iter().find(|link| link.range.start <= fragment.source.start && link.range.end >= fragment.source.end)
        });
        for (row, fragment) in &fragments {
            let look = &laid.pieces[fragment.piece].look;
            let inside = |link: &&LineLink| link.range.start <= fragment.source.start && link.range.end >= fragment.source.end;
            let look = match hot.filter(inside).map(|link| &link.target) {
                Some(LinkTarget::Note(_) | LinkTarget::Url(_) | LinkTarget::Footnote(_)) => {
                    // While writing, one without a note only stops being faint.
                    let missing = !line.reading && look.color.a < 1.;
                    let color = if missing { colors.text_accent } else { colors.text_accent_hover };
                    &Look { color, underline: Some(color), ..look.clone() }
                }
                Some(LinkTarget::FootnoteUse(..)) => &Look { color: colors.text_accent, ..look.clone() },
                _ => look,
            };
            self.paint_fragment(painted, *row, fragment, look, window, cx);
        }

        let faint = colors.text_faint;
        if self.gutter.is_some() && line.offset == 0 {
            let active = self.carets.iter().any(|at| (line.start..=line.start + line.text.len()).contains(at));
            let color = if active { colors.text_muted } else { faint };
            let number = small_text(&(line.row + 1).to_string(), theme, color, window);
            let x = bounds.origin.x - theme.settings.gutter_padding - number.width;
            let _ = number.paint(point(x, bounds.origin.y + laid.pad_top), laid.row_height, window, cx);
        }
        if let Some(arrow) = painted.fold_arrow().filter(|_| line.folded || self.shared.hovered.get() == Some(line.row) && !cx.has_active_drag()) {
            let (icon, color) = match line.folded {
                true => (ObsidianIcon::RightTriangleCollapsed, colors.text_accent),
                false => (ObsidianIcon::RightTriangle, faint),
            };
            let _ = window.paint_svg(arrow, icon.path().into(), TransformationMatrix::unit(), color, cx);
        }
        if line.folded {
            let (mut look, _) = base_look(line, theme);
            look.color = faint;
            let last = laid.rows.len() - 1;
            let x = laid.rows[last].fragments.clone().last().map_or(px(0.), |at| laid.fragments[at].x + laid.fragments[at].width);
            paint_text("…", &look, point(bounds.origin.x + x + px(8.), painted.baseline(last)), window);
        }

        let end = line.start + line.text.len();
        let dropping = self.shared.dropping.get().filter(|_| self.tracked && cx.has_active_drag());
        for caret in self.carets.iter().filter(|_| !self.blink).chain(&dropping).filter(|at| (line.start..=end).contains(*at)) {
            let (origin, height) = painted.caret(caret - line.start);
            window.paint_quad(fill(Bounds { origin, size: size(px(1.), height) }, colors.caret_color));
        }
    }

    /// The selection, and the lines a search has just opened.
    fn paint_ranges(&self, painted: &PaintedLine, window: &mut Window) {
        let (line, colors) = (&painted.line, &self.theme.colors);
        if let Some((part, goes_on)) = painted.picked(self.shared.picked.get()).filter(|(part, _)| self.read && !part.is_empty()) {
            let paddings = painted.paddings();
            for mut bounds in painted.stretches(part, goes_on && line.ends[1]) {
                // A tall row is that of a formula, in its middle.
                let spare = (bounds.size.height - painted.laid.row_height).max(px(0.));
                bounds.origin.y += spare / 2.;
                bounds.size.height -= spare;
                let whole = bounds;
                for gap in paddings.iter().filter(|gap| gap.intersects(&whole)) {
                    let before = Bounds { size: size((gap.left() - bounds.left()).max(px(0.)), bounds.size.height), ..bounds };
                    window.paint_quad(fill(before, colors.selection_background));
                    bounds = Bounds::from_corners(point(gap.right().min(bounds.right()), bounds.top()), bounds.bottom_right());
                }
                window.paint_quad(fill(bounds, colors.selection_background));
            }
        }
        let selected = line.selection.iter().flat_map(|all| all.iter()).map(|range| (range, false));
        for (range, lit) in selected.chain(self.flash.iter().map(|range| (range, true))) {
            let end = line.start + line.text.len();
            if range.is_empty() || range.start > end || range.end <= line.start {
                continue;
            }
            let part = range.start.max(line.start) - line.start..range.end.min(end) - line.start;
            let rows = painted.stretches(part, range.end > end && !lit);
            for (row, bounds) in rows.iter().enumerate() {
                if !lit {
                    window.paint_quad(fill(*bounds, colors.selection_background));
                    continue;
                }
                // Only the height of the letters, with the corners of the whole stretch.
                let height = painted.laid.ascent + painted.laid.descent;
                let mut bounds = *bounds;
                bounds.origin.y += ((bounds.size.height - height) / 2.).round();
                bounds.size.height = height;
                let (first, last) = (px(if row == 0 { 4. } else { 0. }), px(if row + 1 == rows.len() { 4. } else { 0. }));
                let corners = gpui::Corners { top_left: first, bottom_left: first, top_right: last, bottom_right: last };
                window.paint_quad(fill(bounds, colors.highlight_background).corner_radii(corners));
            }
        }
    }

    fn paint_fragment(&self, painted: &PaintedLine, row: usize, fragment: &Fragment, look: &Look, window: &mut Window, cx: &mut App) {
        let (theme, colors) = (&*self.theme, &self.theme.colors);
        let baseline = painted.baseline(row);
        let left = painted.origin.x + fragment.x;
        match painted.laid.pieces[fragment.piece].show {
            Show::Blank(_) | Show::Break => {}
            Show::Image(at) => {
                let places = painted.image_boxes();
                if let Some((_, bounds)) = places.iter().find(|(known, _)| *known == at) {
                    let image = &painted.line.images[at];
                    let Some(control) = &image.control else { return self.shared.paint_image(image, *bounds, theme, window) };
                    let own = |size: f32| control_look(look, size, theme);
                    let widths = window.text_system().clone();
                    let measure = |text: &str, size: f32| {
                        let look = own(size);
                        let run = TextRun { len: text.len(), font: look.font, color: look.color, background_color: None, underline: None, strikethrough: None };
                        widths.layout_line(text, look.size, &[run], None).width
                    };
                    let labels = control.paint(*bounds, theme, measure, window);
                    for label in labels {
                        paint_text(&label.text, &Look { color: label.color, ..own(label.size) }, label.at, window);
                    }
                    if let Some((icon, place)) = control.icon() {
                        let color = if control.is_check() { colors.background_primary } else { colors.text_muted };
                        let place = Bounds { origin: bounds.origin + point(px(place.origin.x), px(place.origin.y)), size: place.size.map(px) };
                        let _ = window.paint_svg(place, icon.path().into(), TransformationMatrix::unit(), color, cx);
                    }
                }
            }
            Show::Quote(mark) => paint_text(mark, look, point(left, baseline), window),
            Show::Entity(sign) => paint_text(sign.encode_utf8(&mut [0; 4]), look, point(left, baseline), window),
            Show::Bullet => {
                let top = painted.origin.y + painted.laid.row_top(row) + painted.laid.rows[row].drop;
                let em = painted.laid.em;
                let bounds = Bounds { origin: point(left + px(2.8 * em), top + px(9.6 * em)), size: size(px(4.8 * em), px(4.8 * em)) };
                window.paint_quad(fill(bounds, look.color).corner_radii(px(2.4 * em)));
            }
            Show::Check(checked) => {
                let bounds = painted.check_box(row, fragment);
                let color = if checked { colors.interactive_accent } else { gpui::transparent_black() };
                let border = match checked {
                    true => color,
                    false if self.shared.hot.get() == Some(bounds) => colors.text_muted,
                    false => colors.text_faint,
                };
                window.paint_quad(fill(bounds, color).corner_radii(theme.radius.s).border_widths(px(1.)).border_color(border));
                if checked {
                    let path = ObsidianIcon::CheckboxMark.path().into();
                    let bounds = bounds.dilate(px(-2.8 * painted.laid.em));
                    let _ = window.paint_svg(bounds, path, TransformationMatrix::unit(), colors.background_primary, cx);
                }
            }
            Show::LinkIcon => {
                let side = look.size * 0.825;
                let origin = point(left + fragment.width - side, baseline - painted.laid.ascent + look.size * 0.25);
                let path = ObsidianIcon::ExternalLinkNote.path().into();
                let color = gpui::rgb(0x888888).into();
                let _ = window.paint_svg(Bounds { origin, size: size(side, side) }, path, TransformationMatrix::unit(), color, cx);
            }
            Show::Formula(_) => {
                let Some(drawn) = &fragment.formula else { return };
                let em = look.size;
                let baseline = painted.origin.y + painted.laid.row_top(row) + painted.laid.rows[row].drop + (painted.laid.row_height - painted.laid.ascent - painted.laid.descent) / 2. + painted.laid.ascent;
                if drawn.formula.bad {
                    let origin = point(left, baseline - em * 0.9);
                    window.paint_quad(fill(Bounds { origin, size: size(fragment.width, em * 1.15) }, gpui::rgb(0xffff00)));
                }
                let tint = |color: Option<u32>| color.map_or(look.color, |color| gpui::rgb(color).into());
                for (glyph, shaped) in drawn.formula.glyphs.iter().zip(&drawn.signs) {
                    let look = Look { color: tint(glyph.color), spacing: px(0.), ..look.clone() };
                    // The room of a formula is 2 px narrower on each side.
                    let from = if glyph.tag { painted.origin.x + painted.width - px(2.) } else { left };
                    paint_glyphs(shaped, " ", &look, point(from + em * glyph.x, baseline - em * glyph.y), window);
                }
                for ([x, y, width, height], color) in &drawn.formula.rules {
                    // At least a pixel, or thin lines fade out.
                    let height = (em * *height).round().max(px(1.));
                    let origin = point(left + em * *x, (baseline - em * *y).round() - height);
                    window.paint_quad(fill(Bounds { origin, size: size((em * *width).max(px(1.)), height) }, tint(*color)));
                }
            }
            Show::Text => {
                let baseline = baseline - look.raise.round();
                if let Some(color) = look.underline {
                    // GPUI's own underline applies the opacity twice.
                    let thick = (look.size * UNDERLINE).round().max(px(1.));
                    window.paint_quad(fill(Bounds { origin: point(left, (baseline + thick).round()), size: size(fragment.width, thick) }, color));
                }
                if let Some(shaped) = &fragment.shaped {
                    paint_glyphs(shaped, &fragment.text, look, point(left, baseline), window);
                }
                if look.strike {
                    let style = StrikethroughStyle { thickness: px(1.), color: Some(look.color) };
                    window.paint_strikethrough(point(left, baseline - (look.size * 0.36).round()), fragment.width, &style);
                }
            }
        }
    }
}

fn small_text(text: &str, theme: &AppTheme, color: Hsla, window: &Window) -> gpui::ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font(theme.typography.font_interface.clone()),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(SharedString::from(text.to_owned()), theme.typography.ui_smaller, &[run], None)
}

/// The arrows of Inter that start with a dash, where GPUI breaks the text before the font can join it.
const ARROWS: [(&str, &str); 4] = [("<-->", "⟷"), ("<->", "↔"), ("-->", "⟶"), ("->", "→")];

/// The text with its arrows, and for each one where it starts there and how many bytes it lost or won so far.
fn arrows(text: &str) -> Option<(String, Vec<(usize, isize)>)> {
    let (mut out, mut moved) = (String::new(), Vec::new());
    let mut at = 0;
    while let Some(ch) = text[at..].chars().next() {
        // shortcut: longer arrows stay as written.
        let dashes = text[at..].len() - text[at..].trim_start_matches('-').len();
        let arrow = ARROWS.iter().find(|(written, _)| dashes < 3 && text[at..].starts_with(written));
        let len = arrow.map_or(ch.len_utf8().max(dashes), |(written, _)| written.len());
        out.push_str(arrow.map_or(&text[at..at + len], |(_, arrow)| arrow));
        at += len;
        if arrow.is_some() {
            moved.push((out.len(), at as isize - out.len() as isize));
        }
    }
    (!moved.is_empty()).then_some((out, moved))
}

/// The letters of a control of HTML: those of the application.
fn control_look(base: &Look, size: f32, theme: &AppTheme) -> Look {
    Look { font: font(theme.typography.font_interface.clone()), size: px(size), background: None, underline: None, strike: false, raise: px(0.), spacing: px(0.), ..base.clone() }
}

fn shape(text: &str, look: &Look, window: &Window) -> Arc<LineLayout> {
    let layout = |text: &str, font: Font| {
        let run = TextRun { len: text.len(), font, color: look.color, background_color: None, underline: None, strikethrough: None };
        window.text_system().layout_line(text, look.size, &[run], None)
    };
    if look.spacing != px(0.) {
        // Text with spaced letters has no ligatures.
        let features = gpui::FontFeatures(Arc::new(vec![("calt".into(), 0), ("liga".into(), 0)]));
        return layout(text, Font { features, ..look.font.clone() });
    }
    let Some((arrowed, moved)) = arrows(text).filter(|_| look.font.family.starts_with("Inter")) else {
        return layout(text, look.font.clone());
    };
    let line = layout(&arrowed, look.font.clone());
    let mut runs = line.runs.clone();
    for glyph in runs.iter_mut().flat_map(|run| &mut run.glyphs) {
        let past = moved.partition_point(|(end, _)| *end <= glyph.index);
        let shift = past.checked_sub(1).map_or(0, |at| moved[at].1);
        glyph.index = glyph.index.saturating_add_signed(shift);
    }
    Arc::new(LineLayout { runs, len: text.len(), ..*line })
}

/// The signs that one glyph draws take the same width each.
fn share_ligatures(clusters: &mut [(char, Pixels)]) {
    let mut from = 0;
    while from < clusters.len() {
        let joined = clusters[from + 1..].iter().take_while(|(c, width)| *width == px(0.) && c.is_ascii_punctuation()).count();
        let each = clusters[from].1 / (joined + 1) as f32;
        clusters[from..=from + joined].iter_mut().for_each(|cluster| cluster.1 = each);
        from += joined + 1;
    }
}

fn paint_text(text: &str, look: &Look, origin: Point<Pixels>, window: &mut Window) {
    let shaped = shape(text, look, window);
    paint_glyphs(&shaped, text, look, origin, window);
}

/// GPUI has no letter spacing, so the glyphs are placed one by one.
fn paint_glyphs(shaped: &LineLayout, text: &str, look: &Look, origin: Point<Pixels>, window: &mut Window) {
    if look.color.a == 0. {
        return;
    }
    for run in &shaped.runs {
        for glyph in &run.glyphs {
            let shift = look.spacing * text[..glyph.index].chars().count() as f32;
            let at = origin + glyph.position + point(shift, px(0.));
            let _ = match glyph.is_emoji {
                true => window.paint_emoji(at, run.font_id, glyph.id, shaped.font_size),
                false => window.paint_glyph(at, run.font_id, glyph.id, shaped.font_size, look.color),
            };
        }
    }
}

pub(crate) fn quote_level(line: &str) -> usize {
    line.chars().take_while(|c| matches!(c, '>' | ' ')).filter(|c| *c == '>').count()
}

/// The row at a height, among rows and where they start.
fn row_at(rows: &[(f32, Pixels)], y: Pixels) -> f32 {
    let next = rows.partition_point(|(_, top)| *top <= y);
    let Some(&(row, top)) = next.checked_sub(1).and_then(|at| rows.get(at)) else { return 0. };
    match rows.get(next) {
        Some(&(below, bottom)) => row + (below - row) * ((y - top) / (bottom - top)),
        None => row,
    }
}

/// The opposite of `row_at`.
fn place_of(rows: &[(f32, Pixels)], row: f32) -> Option<Pixels> {
    let next = rows.partition_point(|(start, _)| *start <= row);
    let &(start, top) = rows.get(next.checked_sub(1)?)?;
    Some(match rows.get(next) {
        Some(&(below, bottom)) => top + (bottom - top) * ((row - start) / (below - start)),
        None => top,
    })
}

fn reveal_delta(top: Pixels, bottom: Pixels, view_top: Pixels, view_bottom: Pixels) -> Pixels {
    if top < view_top || bottom - top > view_bottom - view_top {
        view_top - top
    } else {
        (view_bottom - bottom).min(px(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str, limit: f32) -> Vec<String> {
        let widths: Vec<_> = text.chars().map(|c| (c, px(1.))).collect();
        let chars: Vec<char> = text.chars().collect();
        wrap(&widths, px(2.), px(limit)).into_iter().map(|row| chars[row].iter().collect()).collect()
    }

    #[test]
    fn rows_break_at_spaces_and_inside_words_only_when_needed() {
        assert_eq!(rows("uno dos tres", 8.), ["uno dos ", "tres"]);
        assert_eq!(rows("abcdefghij", 4.), ["abcd", "ef", "gh", "ij"]);
        assert_eq!(rows("bien-dicho", 6.), ["bien-", "dich", "o"]);
        assert_eq!(rows("", 6.), [""]);
    }

    #[test]
    fn quotation_marks_alternate_as_they_go_in() {
        let text = "<q>a <q>b</q></q> <b>c</b>".to_owned();
        let span = |range| HighlightSpan { range, kind: HighlightKind::Html(Html::Quote) };
        let line = Line { spans: vec![span(0..17), span(5..13)], text, ..Line::default() };
        assert_eq!([0..3, 5..8, 9..13, 13..17, 18..21].map(|tag| quotation(&line, &tag)), [Some("“"), Some("‘"), Some("’"), Some("”"), None]);
    }

    #[test]
    fn arrows_keep_the_places_of_the_text() {
        assert_eq!(arrows("a -> b <-- c"), Some(("a → b <-- c".to_owned(), vec![(5, -1)])));
        assert_eq!(arrows("<-->-->"), Some(("⟷⟶".to_owned(), vec![(3, 1), (6, 1)])));
        assert_eq!(arrows("a ---> b - c"), None);
        let mut clusters = [('a', px(4.)), ('-', px(6.)), ('>', px(0.)), ('b', px(5.))];
        share_ligatures(&mut clusters);
        assert_eq!(clusters.map(|cluster| cluster.1), [px(4.), px(3.), px(3.), px(5.)]);
    }

    #[test]
    fn list_items() {
        let parts = |line: &str| list_item(line).map(|item| (item.marker, item.task.map(|(range, state)| (range.end, state))));
        assert_eq!(parts("\t- [x] a"), Some((1..2, Some((6, 'x')))));
        assert_eq!(parts("12. a"), Some((0..3, None)));
        assert_eq!(parts("- [link](x)"), Some((0..1, None)));
        assert_eq!(parts("-a"), None);
        assert_eq!(["\t- [x] a", "> - b", "  c", "> d"].map(text_start), [(7, true), (4, true), (2, false), (2, false)]);
    }

    #[test]
    fn searches_ignore_the_case_and_do_not_overlap() {
        assert_eq!(find_all("Uno dos UNO ñÑ", "uno"), [0..3, 8..11]);
        assert_eq!(find_all("aaa", "aa"), [0..2]);
        assert_eq!(find_all("ñÑ İ", "ñ"), [0..2, 2..4]);
        assert!(find_all("abc", "").is_empty() && find_all("ab", "abc").is_empty());
    }

    #[test]
    fn a_place_of_the_note_is_the_same_in_two_views() {
        let edited = [(0., px(-100.)), (1., px(-60.)), (4., px(20.))];
        assert_eq!([row_at(&edited, px(-60.)), row_at(&edited, px(-20.)), row_at(&edited, px(90.)), row_at(&edited, px(-200.))], [1., 2.5, 4., 0.]);
        let read = [(0., px(0.)), (1., px(30.)), (4., px(90.))];
        assert_eq!([place_of(&read, 2.5), place_of(&read, 7.), place_of(&[], 1.)], [Some(px(60.)), Some(px(90.)), None]);
    }

    #[test]
    fn reveal_scrolls_only_when_the_row_is_outside_the_viewport() {
        let delta = |top, bottom| reveal_delta(px(top), px(bottom), px(10.0), px(100.0));
        assert_eq!(delta(200.0, 230.0), px(-130.0));
        assert_eq!(delta(-10.0, 20.0), px(20.0));
        assert_eq!(delta(10.0, 100.0), px(0.0));
    }
}
