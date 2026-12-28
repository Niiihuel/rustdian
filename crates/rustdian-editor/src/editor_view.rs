//! Vista GPUI del Editor de código/Markdown de `rustdian`.
//!
//! Estado, teclado, ratón y pliegues; el dibujo de los renglones está en `lines.rs`.

use std::collections::BTreeSet;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, CursorStyle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Point, ScrollHandle, Styled, Window, canvas, div, point,
};
use rustdian_core::knowledge::{Frontmatter, Wikilink, bad_frontmatter, parse_frontmatter, parse_internal_links};
use rustdian_theme::AppTheme;

use crate::zoom::px;

use crate::options::options;
use crate::images::InlineImage;
use crate::{
    commands::{EditCommand, TableCommand},
    document::EditorDocument,
    lines::{CodeLine, EditorClick, Line, Lines, Shared, hang_of, lay_out},
    reading::{NoteContext, Renderer, Spot, embed_at},
    table_view::Table,
    tables::{TableSource, aligns, cell_at, cells_with, split_row},
    syntax::{Block, BlockKind, HighlightKind, HighlightSpan, LineBlockKind, LineLink, LinkTarget, Mark, SyntaxAnalysis, analyze_markdown},
};

/// Estado completo de una instancia de editor abierta en una pestaña.
#[path = "cell_pick.rs"]
pub(crate) mod cell_pick;

#[derive(Clone)]
pub struct MarkdownEditorState {
    pub doc: EditorDocument,
    pub syntax: Rc<SyntaxAnalysis>,
    pub frontmatter: Option<Frontmatter>,
    /// Where the header ends if it cannot be read.
    pub bad_header: Option<usize>,
    pub wikilinks: Vec<Wikilink>,
    syntax_revision: u64,
    pub is_dragging: bool,
    /// Text is being selected while reading.
    picking: bool,
    pub(crate) shared: Shared,
    pub scroll: ScrollHandle,
    /// Lines whose section or children are hidden.
    folds: BTreeSet<usize>,
    /// First lines of the callouts that are not as their `-` or `+` says.
    toggled: BTreeSet<usize>,
    /// Where the caret was heading when it last moved up or down, and the position that move left it at.
    goal: Vec<(usize, Pixels)>,
    cells: Option<cell_pick::CellPick>,
    /// The table and the cell where the button went down.
    pressed_cell: Option<(usize, (usize, usize))>,
    handle: Option<cell_pick::HandleDrag>,
    pub(crate) image: Option<crate::images::ImageFocus>,
    pub(crate) resizing: Option<crate::images::ImageResize>,
    /// What was under the pointer when the button went down.
    pressed: Option<Pressed>,
    /// The image of the open menu, in this revision of the note.
    pub(crate) marked: Option<(Range<usize>, u64)>,
}

impl Default for MarkdownEditorState {
    fn default() -> Self {
        Self::new("")
    }
}

fn read(text: &str) -> (Rc<SyntaxAnalysis>, Option<Frontmatter>, Option<usize>) {
    let mut syntax = analyze_markdown(text);
    let frontmatter = parse_frontmatter(text).ok().flatten();
    let bad = bad_frontmatter(text);
    let end = bad.map(|(end, _)| end).or(frontmatter.as_ref().map(|frontmatter| frontmatter.span.end));
    if let Some(end) = end {
        crate::syntax::mark_header(text, end, bad.map(|(_, at)| at), &mut syntax);
    }
    (Rc::new(syntax), frontmatter, bad.map(|(end, _)| end))
}

impl MarkdownEditorState {
    pub fn new(content: &str) -> Self {
        let doc = EditorDocument::from_str(content);
        let content = doc.text();
        let rev = doc.revision();
        let shared = Shared::default();
        let (syntax, frontmatter, bad_header) = read(&content);
        Self {
            doc,
            syntax,
            frontmatter,
            bad_header,
            wikilinks: parse_internal_links(&content),
            syntax_revision: rev,
            is_dragging: false,
            picking: false,
            scroll: shared.scroll.clone(),
            shared,
            folds: BTreeSet::new(),
            toggled: BTreeSet::new(),
            goal: Vec::new(),
            cells: None,
            pressed_cell: None,
            handle: None,
            image: None,
            resizing: None,
            marked: None,
            pressed: None,
        }
    }

    /// Move to an exact zero-based line and leave its laid-out row in the middle on the next paint.
    pub fn reveal_line(&mut self, line: usize) -> bool {
        self.reveal_lines(line..line + 1)
    }

    /// The same with several lines, or the first one if they do not fit.
    pub fn reveal_lines(&mut self, lines: Range<usize>) -> bool {
        if lines.start >= self.doc.len_lines() {
            return false;
        }
        self.doc.goto_line(lines.start);
        self.reveal_caret();
        self.shared.centre.set(Some((lines.end.saturating_sub(1).max(lines.start), None)));
        true
    }

    /// Lights up some bytes until the next click or Escape.
    pub fn light(&mut self, bytes: Range<usize>) {
        self.doc.lit = Some(self.doc.byte_to_char(bytes.start)..self.doc.byte_to_char(bytes.end));
    }

    pub fn put_out(&mut self) {
        self.doc.lit = None;
    }

    /// Goes to a part of the note and lights it up.
    pub fn light_lines(&mut self, lines: Range<usize>) {
        let start = self.doc.line_start_byte(lines.start);
        if self.reveal_lines(lines.clone()) {
            let last = lines.end.clamp(lines.start + 1, self.doc.len_lines()) - 1;
            self.light(start..self.doc.line_start_byte(last) + self.doc.line_text(last).len());
        }
    }

    /// Scrolls to the caret on the next paint, unfolding what hides it.
    fn reveal_caret(&mut self) {
        let line = self.doc.cursor_line_col().line;
        self.unfold_at(self.doc.line_start_byte(line));
        self.shared.reveal.set(Some(line));
        self.shared.centre.set(None);
    }

    /// Re-ejecuta Tree-sitter únicamente si la revisión del `EditorDocument` cambió.
    pub fn ensure_syntax_up_to_date(&mut self) {
        if self.syntax_revision != self.doc.revision() {
            let text = self.doc.text();
            let before = self.syntax.line_kinds.len();
            (self.syntax, self.frontmatter, self.bad_header) = read(&text);
            self.wikilinks = parse_internal_links(&text);
            self.syntax_revision = self.doc.revision();
            // Folds stay with their lines when others are added or removed above them.
            let added = self.syntax.line_kinds.len() as isize - before as isize;
            if added != 0 {
                let edited = self.doc.cursor_line_col().line as isize - added.max(0);
                self.folds = self
                    .folds
                    .iter()
                    .map(|row| if *row as isize > edited { row.saturating_add_signed(added) } else { *row })
                    .collect();
            }
            self.folds.retain(|row| *row < self.syntax.line_kinds.len());
        }
    }

    pub fn reload_external(&mut self, content: &str) {
        self.doc.reload_external(content);
        self.ensure_syntax_up_to_date();
    }

    pub(crate) fn blocks(&self) -> (Shared, &BTreeSet<usize>) {
        (self.shared.clone(), &self.toggled)
    }

    pub fn toggle_fold(&mut self, line: usize) {
        // Lines past the end are those of embedded notes.
        let callout = |block: &Block| block.lines.start == line && matches!(block.kind, BlockKind::Callout | BlockKind::Html(_));
        if line >= self.doc.len_lines() || self.syntax.blocks.iter().any(callout) {
            if !self.toggled.remove(&line) {
                self.toggled.insert(line);
            }
            return;
        }
        if !self.folds.remove(&line) && self.is_foldable(line) {
            self.folds.insert(line);
            let caret = self.doc.cursor_line_col().line;
            if (line + 1..self.fold_end(line)).contains(&caret) {
                self.doc.goto_line(line);
                self.doc.move_line_end(false);
            }
        }
    }

    /// The code of the block that starts at `line`, without its fences.
    pub fn code_at(&self, line: usize) -> Option<String> {
        let block = self.syntax.blocks.iter().find(|block| block.lines.start == line)?;
        let lines = block.lines.start + 1..block.lines.end;
        let body = lines.filter(|row| self.syntax.line_kinds[*row] != LineBlockKind::CodeFence);
        Some(body.map(|row| self.doc.line_text(row)).collect::<Vec<_>>().join("\n"))
    }

    pub fn fold_all(&mut self) {
        self.folds = (0..self.doc.len_lines()).filter(|line| self.is_foldable(*line)).collect();
    }

    pub fn unfold_all(&mut self) {
        self.folds.clear();
    }

    /// Leading space of a line, a tab counting as four; `None` when it is empty.
    fn indent(&self, line: usize) -> Option<usize> {
        let text = self.doc.line_text(line);
        let text = text.trim_end();
        let lead = text.len() - text.trim_start().len();
        (!text.is_empty()).then(|| text[..lead].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum())
    }

    fn is_foldable(&self, line: usize) -> bool {
        use LineBlockKind::{Blockquote, CodeBody, CodeFence, Heading, TableRow};
        let kinds = &self.syntax.line_kinds;
        match kinds.get(line) {
            Some(Heading(_)) if !options().fold_headings => false,
            Some(Heading(level)) => match kinds.get(line + 1) {
                None => false,
                Some(Heading(next)) => next > level,
                Some(_) => true,
            },
            Some(CodeBody | CodeFence | TableRow | Blockquote) | None => false,
            Some(_) if !options().fold_lists => false,
            Some(_) => {
                let next = (line + 1..kinds.len()).find_map(|row| self.indent(row));
                self.indent(line).zip(next).is_some_and(|(own, next)| next > own)
            }
        }
    }

    /// The first line after what `line` folds.
    fn fold_end(&self, line: usize) -> usize {
        let kinds = &self.syntax.line_kinds;
        if let Some(LineBlockKind::Heading(level)) = kinds.get(line) {
            let closes = |kind: &LineBlockKind| matches!(kind, LineBlockKind::Heading(next) if next <= level);
            return (line + 1..kinds.len()).find(|row| closes(&kinds[*row])).unwrap_or(kinds.len());
        }
        let own = self.indent(line).unwrap_or(0);
        let mut end = line + 1;
        for row in line + 1..kinds.len() {
            match self.indent(row) {
                Some(indent) if indent <= own => break,
                Some(_) => end = row + 1,
                None => {}
            }
        }
        end
    }

    fn line(&self, row: usize, selection: Option<Rc<[Range<usize>]>>, live: bool, is_known: &dyn Fn(&str) -> bool) -> Line {
        let syntax = &self.syntax;
        let text = self.doc.line_text(row);
        let start = self.doc.line_start_byte(row);
        let links = syntax.line_links.get(row).cloned().unwrap_or_default();
        let code = syntax.blocks.iter().find(|block| block.lines.contains(&row)).and_then(|block| match &block.kind {
            BlockKind::Code(language) => {
                let last = block.lines.end - 1;
                let range = self.doc.line_start_byte(block.lines.start)..self.doc.line_start_byte(last) + self.doc.line_text(last).len();
                Some(CodeLine {
                    first: row == block.lines.start,
                    last: row == last,
                    open: crate::lines::reached(&selection, &range),
                    language: language.clone(),
                })
            }
            _ => None,
        });
        Line {
            slot: row,
            row,
            start,
            kind: syntax.line_kinds.get(row).copied().unwrap_or_default(),
            level: syntax.line_levels.get(row).copied().unwrap_or_default(),
            spans: syntax.line_spans.get(row).cloned().unwrap_or_default(),
            marks: syntax.line_marks.get(row).cloned().unwrap_or_default(),
            missing: links
                .iter()
                .enumerate()
                .filter(|(_, link)| matches!(&link.target, LinkTarget::Note(note) if !is_known(note)))
                .map(|(index, _)| index)
                .collect(),
            links,
            selection,
            live,
            code,
            foldable: self.is_foldable(row),
            folded: self.folds.contains(&row),
            text,
            ..Line::default()
        }
    }

    /// The cells of a table as lines of their own, if it is one that can be edited in place.
    fn table_cells(&self, block: &Block, selection: &Option<Rc<[Range<usize>]>>, renderer: &Renderer) -> Option<Vec<Vec<Rc<Line>>>> {
        let header = self.doc.line_text(block.lines.start);
        let columns = split_row(&header).len();
        // Tables inside quotes keep their text.
        if header.trim_start().starts_with('>') || columns == 0 || block.lines.len() < 2 {
            return None;
        }
        let aligns = aligns(&self.doc.line_text(block.lines.start + 1));
        let caret = self.doc.cursor_line_col();
        let rows = block.lines.clone().filter(|row| *row != block.lines.start + 1).map(|row| {
            let line = renderer.with_images(self.line(row, selection.clone(), true, renderer.ctx.is_known), Some(self));
            let mut cells = cells_with(&line.text, (caret.line == row).then_some(caret.col_byte));
            cells.resize(columns, line.text.len()..line.text.len());
            let cells = cells.into_iter().enumerate().map(|(column, cell)| {
                let mut part = part_of(&line, cell);
                // The tags of what is drawn as blocks show all together.
                if part.touched_here(0..part.text.len()) {
                    part.marks.retain(|mark| !crate::reading::is_block_tag(&part.text[mark.range.clone()]));
                }
                Rc::new(Line {
                    slot: renderer.next_slot(),
                    kind: LineBlockKind::Normal,
                    align: aligns.get(column).copied().unwrap_or_default(),
                    tint: Some(renderer.cell_tint(row == block.lines.start)),
                    ..part
                })
            });
            cells.collect()
        });
        Some(rows.collect())
    }

    /// A line cut at its line breaks and at the embeds in the middle of its text, with their targets, unless the caret is on them.
    fn pieces_of(&self, row: usize, line: &Line, renderer: &Renderer) -> Option<Vec<(Line, Option<String>)>> {
        if !line.live || !matches!(line.kind, LineBlockKind::Normal | LineBlockKind::ListItem) || !(line.text.contains("![") || line.text.contains("<br")) {
            return None;
        }
        let (mut out, mut from, mut at) = (Vec::new(), 0, 0);
        let next = |at: usize| ["![", "<br"].iter().filter_map(|mark| line.text[at..].find(mark)).min().map(|found| found + at);
        while let Some(found) = next(at) {
            // Images stay between the words.
            if let Some(image) = line.images.iter().chain(&line.below).find(|image| image.range.contains(&found)) {
                at = image.range.end;
                continue;
            }
            let literal = line.spans.iter().any(|span| span.kind == HighlightKind::InlineCode && span.range.contains(&found));
            let rest = &line.text[found..];
            let break_len = ["<br>", "<br/>", "<br />"].iter().find(|tag| rest.starts_with(**tag)).map(|tag| tag.len());
            let cut = match break_len {
                Some(len) => Some((None, len)),
                None => embed_at(rest).map(|(target, _, len)| (Some(target), len)),
            };
            let Some((embed, len)) = cut.filter(|_| !literal) else {
                at = found + 2;
                continue;
            };
            at = found + len;
            let bytes = line.start + found..line.start + at;
            if crate::lines::reached(&line.selection, &bytes) {
                continue;
            }
            out.push((part_of(line, from..found), embed));
            from = at;
        }
        if out.is_empty() {
            return None;
        }
        out.push((part_of(line, from..line.text.len()), None));
        for (at, (part, _)) in out.iter_mut().enumerate() {
            part.slot = if at == 0 { row } else { renderer.next_slot() };
        }
        Some(out)
    }

    /// A drawn block; pressing it takes the caret to the start of its text.
    /// `source`: the bytes that a press selects.
    fn pressable(&self, block: &Block, source: Range<usize>, gutter: Option<Pixels>, body: Vec<AnyElement>, button: Option<AnyElement>) -> AnyElement {
        let row = if block.lines.len() > 1 { block.lines.start + 1 } else { block.lines.start };
        let text = self.doc.line_text(row);
        let place = (row, if block.kind == BlockKind::Callout { text.len() - text.trim_start_matches(['>', ' ']).len() } else { 0 });
        let shared = self.shared.clone();
        let mark = move |bounds: Bounds<Pixels>, _: &mut Window, _: &mut App| {
            let top = shared.exact_top(bounds.top(), true);
            shared.flow.set(top + bounds.size.height);
            shared.blocks.borrow_mut().push((bounds, place, source.clone()));
        };
        let area = canvas(mark, |_, _, _, _| {});
        div()
            .group("block")
            .relative()
            .w_full()
            .flex_shrink_0()
            .pl(gutter.unwrap_or_default())
            .cursor_default()
            .child(area.absolute().size_full())
            .children(body)
            .children(button)
            .into_any_element()
    }

    /// The table with the caret, and its row and column.
    fn table_caret(&self) -> Option<(Range<usize>, usize, usize)> {
        let caret = self.doc.cursor_line_col();
        let in_table = |block: &&Block| block.kind == BlockKind::Table && block.lines.contains(&caret.line);
        let lines = self.syntax.blocks.iter().find(in_table)?.lines.clone();
        if self.doc.line_text(lines.start).trim_start().starts_with('>') {
            return None;
        }
        let row = (caret.line - lines.start).saturating_sub(1);
        let text = self.doc.line_text(lines.start + row + usize::from(row > 0));
        Some((lines, row, cell_at(&split_row(&text), caret.col_byte)))
    }

    /// Bytes of a cell in its line.
    fn cell(&self, lines: &Range<usize>, row: usize, column: usize) -> Option<(usize, Range<usize>)> {
        let line = lines.start + row + usize::from(row > 0);
        let caret = self.doc.cursor_line_col();
        let cells = (line < lines.end).then(|| cells_with(&self.doc.line_text(line), (caret.line == line).then_some(caret.col_byte)))?;
        Some((line, cells.get(column)?.clone()))
    }

    fn enter_cell(&mut self, lines: &Range<usize>, row: usize, column: usize, select: bool) {
        if let Some((line, cell)) = self.cell(lines, row, column) {
            self.doc.set_cursor_line_byte(line, cell.start, false);
            if select {
                self.doc.set_cursor_line_byte(line, cell.end, true);
            }
        }
    }

    /// Going into a table writes it aligned. Returns whether that changed the note.
    pub fn align_entered_table(&mut self) -> bool {
        let before = self.doc.revision();
        if !self.doc.has_selection() {
            self.keep_picked(|state| state.edit_table(|_, _| {}));
        }
        self.doc.revision() != before
    }

    /// Changes the table with the caret and writes it aligned. `change` can also move the caret to another row and column.
    fn edit_table(&mut self, change: impl FnOnce(&mut TableSource, &mut (usize, usize))) {
        self.ensure_syntax_up_to_date();
        let Some((lines, row, column)) = self.table_caret() else { return };
        let old: Vec<String> = lines.clone().map(|line| self.doc.line_text(line)).collect();
        let caret = self.doc.cursor_line_col();
        let Some(mut table) = TableSource::read(&old, Some((caret.line - lines.start, caret.col_byte))) else { return };
        let inside = self.cell(&lines, row, column).map_or(0, |(_, cell)| caret.col_byte.saturating_sub(cell.start).min(cell.len()));
        let mut place = (row, column);
        change(&mut table, &mut place);
        let new = table.write();
        if new == old {
            return;
        }
        let from = self.doc.line_start_char(lines.start);
        let to = self.doc.line_start_char(lines.end - 1) + self.doc.line_len_chars(lines.end - 1);
        self.doc.amend(from..to, &new.join("\n"));
        let line = place.0 + usize::from(place.0 > 0);
        let start = split_row(&new[line]).get(place.1).map_or(0, |cell| cell.start);
        // The aligned cell can have its text further right; the caret goes with it.
        let start = if place == (row, column) { start + inside } else { start };
        self.doc.set_cursor_line_byte(lines.start + line, start, false);
        self.ensure_syntax_up_to_date();
    }

    pub fn top_row(&self) -> f32 {
        self.shared.top_row()
    }

    pub fn scroll_to_row(&self, row: f32) {
        self.shared.scroll_to_row(row);
    }

    /// Shows where something dragged over the note would go.
    pub fn drag_over(&self, at: Point<Pixels>) {
        self.shared.dropping.set(self.hit_test(at).map(|(line, byte)| self.doc.line_start_byte(line) + byte));
    }

    pub fn drag_leaves(&self) {
        self.shared.dropping.set(None);
    }

    /// Once it is drawn, puts a row at the top.
    pub fn open_at(&self, row: f32) {
        self.shared.first.set(Some(row));
    }

    pub fn find(&self) -> std::cell::RefMut<'_, crate::Find> {
        self.shared.find.borrow_mut()
    }

    /// Unfolds what hides a byte of the note.
    pub fn unfold_at(&mut self, byte: usize) {
        let line = self.doc.line_of_byte(byte);
        let hiding: Vec<usize> = self.folds.range(..line).copied().filter(|fold| self.fold_end(*fold) > line).collect();
        self.folds.retain(|fold| !hiding.contains(fold));
    }

    pub fn link_at_caret(&self) -> Option<LinkTarget> {
        let at = self.doc.cursor_line_col();
        self.link_in((at.line, at.col_byte))
    }

    /// The link in a line and byte.
    pub fn link_in(&self, at: (usize, usize)) -> Option<LinkTarget> {
        Some(self.line_link(at)?.target.clone())
    }

    fn line_link(&self, (line, byte): (usize, usize)) -> Option<&crate::syntax::LineLink> {
        self.syntax.line_links.get(line)?.iter().find(|link| link.range.start <= byte && byte <= link.range.end)
    }

    /// The caret is in a block of code.
    fn in_code(&self) -> bool {
        let row = self.doc.cursor_line_col().line;
        self.syntax.blocks.iter().any(|block| matches!(block.kind, BlockKind::Code(_)) && block.lines.contains(&row))
    }

    pub fn in_table(&self) -> bool {
        self.table_caret().is_some()
    }

    /// Row and column of the caret in its table, and how many there are. The header is the first row.
    pub fn table_place(&self) -> Option<((usize, usize), (usize, usize))> {
        let (lines, row, column) = self.table_caret()?;
        Some(((row, column), (lines.len() - 1, split_row(&self.doc.line_text(lines.start)).len())))
    }

    /// Selects where the link in this place goes, or the name of the tag.
    pub fn select_link_target(&mut self, at: (usize, usize)) {
        let Some(link) = self.line_link(at).map(|link| link.range.clone()) else { return };
        let line = at.0;
        let range = target_in(&self.doc.line_text(line), link);
        self.doc.set_cursor_line_byte(line, range.start, false);
        self.doc.set_cursor_line_byte(line, range.end, true);
    }

    /// Runs a command; `body_start` is the first character it can touch.
    pub fn run(&mut self, command: EditCommand, body_start: usize, live: bool) -> bool {
        self.ensure_syntax_up_to_date();
        let before = self.doc.revision();
        match command {
            EditCommand::Table(command @ (TableCommand::AlignLeft | TableCommand::AlignCenter | TableCommand::AlignRight)) if self.picked_cells().is_some() => {
                self.doc.push_undo_snapshot();
                self.in_picked(true, |state| state.edit_table(|table, place| table.run(command, place)));
            }
            EditCommand::Toggle(_) | EditCommand::ClearFormatting if self.picked_cells().is_some() => {
                self.in_picked(false, |state| state.each(false, |state| _ = state.doc.run(command, body_start)));
                self.keep_picked(|state| state.edit_table(|_, _| {}));
            }
            EditCommand::Table(command) => {
                let Some((lines, ..)) = self.table_caret() else { return false };
                self.doc.push_undo_snapshot();
                let last = match command {
                    TableCommand::ColumnDelete => split_row(&self.doc.line_text(lines.start)).len() == 1,
                    TableCommand::RowDelete => lines.len() <= 2,
                    _ => false,
                };
                if last {
                    let to = self.doc.line_start_char(lines.end - 1) + self.doc.line_len_chars(lines.end - 1);
                    self.doc.amend(self.doc.line_start_char(lines.start)..to, "");
                } else {
                    self.edit_table(|table, place| table.run(command, place));
                }
            }
            _ => {
                self.each(!matches!(command, EditCommand::Toggle(_)), |state| {
                    state.doc.run(command, body_start);
                });
                if live && matches!(command, EditCommand::Toggle(_)) {
                    self.ensure_syntax_up_to_date();
                    self.edit_table(|_, _| {});
                }
            }
        }
        self.ensure_syntax_up_to_date();
        self.reveal_caret();
        self.doc.revision() != before
    }

    /// Folds the innermost open section or item around the caret, or opens the outermost folded one.
    pub fn fold_around(&mut self, fold: bool) {
        let caret = self.doc.cursor_line_col().line;
        let mut around = (0..=caret).filter(|line| self.is_foldable(*line) && self.fold_end(*line) > caret);
        if fold {
            let line = around.rfind(|line| !self.folds.contains(line));
            self.folds.extend(line);
        } else if let Some(line) = around.find(|line| self.folds.contains(line)) {
            self.folds.remove(&line);
        }
    }

    /// Adds a row or a column to the table that starts at `line`, and takes the caret there.
    pub fn grow_table(&mut self, line: usize, column: bool) -> bool {
        let before = self.doc.revision();
        self.doc.goto_line(line);
        self.doc.push_undo_snapshot();
        self.edit_table(|table, place| {
            if column {
                table.add_column();
                *place = (0, table.columns() - 1);
            } else {
                table.add_row();
                *place = (table.rows.len() - 1, 0);
            }
        });
        self.doc.revision() != before
    }

    /// Every selection in bytes of the document.
    fn selections_bytes(&self) -> Rc<[Range<usize>]> {
        let byte = |at: usize| self.doc.char_to_byte(at);
        self.doc.selections().into_iter().map(|(anchor, head)| byte(anchor.min(head))..byte(anchor.max(head))).collect()
    }

    /// Does something with each selection, as one edit; `by_line` once for each line.
    fn each(&mut self, by_line: bool, mut run: impl FnMut(&mut Self)) {
        if !self.doc.has_several() {
            return run(self);
        }
        let mut last = None;
        let selections = self.doc.selections().into_iter().map(|(anchor, head)| {
            let lines = [anchor.min(head), anchor.max(head)].map(|at| self.doc.char_to_line_col(at).line);
            let again = by_line && last.is_some_and(|last| lines[0] <= last);
            last = Some(lines[1]);
            !again
        });
        let runs: Vec<bool> = selections.collect();
        for at in 0..self.doc.hold() {
            if runs[at] {
                self.doc.take(at);
                run(self);
                self.doc.put(at);
            }
        }
        self.doc.release();
    }

    /// A cursor in the next line, or the one before, for each there is.
    fn add_cursors(&mut self, down: bool) {
        let all = self.doc.selections();
        let mut heads: Vec<usize> = all.iter().map(|(_, head)| *head).collect();
        let main = (self.doc.anchor(), self.doc.head());
        let mut others: Vec<_> = all.iter().copied().filter(|part| *part != main).collect();
        others.push(main);
        let mut new = Vec::new();
        for (_, head) in &all {
            self.doc.set_cursor_char(*head, false);
            let line = self.doc.cursor_line_col().line;
            loop {
                let before = self.doc.head();
                self.move_rows(if down { 1 } else { -1 }, false, false);
                if self.doc.head() == before {
                    break;
                }
                if self.doc.cursor_line_col().line != line {
                    if !heads.contains(&self.doc.head()) {
                        heads.push(self.doc.head());
                        new.push((self.doc.head(), self.doc.head()));
                    }
                    break;
                }
            }
        }
        let mut parts = others.into_iter().chain(new);
        if let Some((anchor, head)) = parts.next() {
            self.doc.set_cursor_char(anchor, false);
            self.doc.set_cursor_char(head, true);
        }
        parts.for_each(|(anchor, head)| self.doc.add_selection(anchor, head));
    }

    /// The commands count letters instead: as many past the start of the next line, even if it is shorter.
    pub fn add_cursor(&mut self, down: bool) {
        let all = self.doc.selections();
        let Some((anchor, head)) = (if down { all.last() } else { all.first() }) else { return };
        let at = self.doc.char_to_line_col(*anchor.min(head));
        let line = if down { Some(at.line + 1) } else { at.line.checked_sub(1) };
        let place = line.map_or(0, |line| self.doc.first_char_after_lines(line) + at.col_char);
        if place <= self.doc.len_chars() {
            self.doc.add_selection(place, place);
            self.reveal_caret();
        }
    }

    /// The selection in bytes of the document.
    fn selection_bytes(&self) -> Range<usize> {
        let (start, end) = self.doc.selection_range();
        self.doc.char_to_byte(start)..self.doc.char_to_byte(end)
    }

    /// Resuelve coordenadas de ventana `(x, y)` al índice `(line, col_byte)` exacto.
    pub fn hit_test(&self, pos: Point<Pixels>) -> Option<(usize, usize)> {
        if let Some((_, place, _)) = self.shared.blocks.borrow().iter().find(|(bounds, ..)| bounds.contains(&pos)) {
            return Some(*place);
        }
        let line = self.shared.line_at(pos)?;
        let last = self.doc.len_lines() - 1;
        // Over the text is its start, and under it, its end.
        if line.line.row == 0 && pos.y < line.area.top() {
            return Some((0, 0));
        }
        if line.line.row == last && pos.y >= line.area.bottom() {
            return Some((last, self.doc.line_text(last).len()));
        }
        Some((line.line.row, line.line.offset + line.byte_at(pos)))
    }

    /// The row of `caret` from it to the right, if that line is painted.
    pub fn position_of(&self, caret: crate::LineCol, theme: &AppTheme, window: &mut Window) -> Option<Bounds<Pixels>> {
        let painted = self.shared.painted.borrow();
        let byte = self.doc.line_start_byte(caret.line) + caret.col_byte;
        let on_row = |line: &&crate::lines::PaintedLine| line.line.row == caret.line;
        let mut line = painted.iter().filter(on_row).find(|line| line.line.offset == 0 || line.holds(byte))?.clone();
        if line.line.tint.is_none() && line.line.text != self.doc.line_text(caret.line) {
            let fresh = self.line(caret.line, Some(self.selections_bytes()), line.line.live, &|_| true);
            line.laid = Rc::new(lay_out(&fresh, line.width, theme, &|image| self.shared.natural_size(image), window));
            line.line = Rc::new(fresh);
        }
        let col = caret.col_byte.saturating_sub(line.line.offset).min(line.line.text.len());
        let row = line.row_bounds(col);
        Some(Bounds::from_corners(point(line.caret(col).0.x, row.top()), row.bottom_right()))
    }

    /// The link at a point and where it is.
    pub fn link_under(&self, position: Point<Pixels>) -> Option<(Bounds<Pixels>, LinkTarget)> {
        let line = self.shared.line_at(position).filter(|line| line.area.contains(&position))?;
        let under = |part: Range<usize>| {
            let row = line.stretches(part.clone(), false).iter().position(|row| row.contains(&position))?;
            line.link_boxes(part).get(row).copied()
        };
        let link = line.line.links.iter().find_map(|link| Some((under(link.range.clone())?, link.target.clone())));
        link.or_else(|| {
            let text = &line.line.text;
            // A use of a footnote: `[^name]`, and not `[^name]:`.
            let uses = line.line.spans.iter().filter(|span| span.kind == HighlightKind::Footnote && !text[span.range.end..].starts_with(':'));
            uses.filter_map(|span| Some((span, text[span.range.clone()].strip_prefix("[^")?.strip_suffix(']')?))).find_map(|(span, name)| {
                Some((under(span.range.start + 2..span.range.end - 1)?, LinkTarget::Note(format!("#[^{name}]"))))
            })
        })
    }

    pub fn over_text(&self, position: Point<Pixels>) -> bool {
        let line = self.shared.line_at(position);
        line.is_some_and(|line| line.stretches(0..line.line.text.len(), false).iter().any(|row| row.contains(&position)))
    }

    /// Where the link at a point leads, when what is read is something else (Fase 3 spec, §4.2.5).
    pub fn link_tip(&self, position: Point<Pixels>) -> Option<(Bounds<Pixels>, String)> {
        let line = self.shared.line_at(position)?;
        let (link, part) = line.line.links.iter().find_map(|link| Some((link, line.link_part(link, position)?)))?;
        Some((part, link_tip(&line.line.text, &line.line.marks, link)?))
    }

    /// The link at `position`, whether or not its marks are showing.
    pub fn link_at(&self, position: Point<Pixels>) -> Option<LinkTarget> {
        let line = self.shared.line_at(position).filter(|line| line.area.contains(&position))?;
        let byte = line.byte_at(position);
        line.line.links.iter().find(|link| link.range.contains(&byte)).map(|link| link.target.clone())
    }

    /// Maneja clic izquierdo sobre el área de texto (cursor, Shift+clic, doble clic palabra, triple clic línea).
    /// Lo demás actúa al soltar el botón (`handle_mouse_up`).
    pub fn handle_mouse_down(&mut self, event: &MouseDownEvent) -> Option<EditorClick> {
        self.put_out();
        self.goal.clear();
        let secondary = event.modifiers.secondary();
        if !event.modifiers.shift || secondary {
            // With Alt a link takes another caret.
            let link = |under: &Pressed| matches!(under, Pressed::Click(EditorClick::Link(_)));
            self.pressed = self.under(event.position, secondary).filter(|under| secondary || !event.modifiers.alt || !link(under));
            match self.pressed {
                Some(Pressed::Click(EditorClick::Handle(handle))) => {
                    self.grab(handle, event.position);
                    return None;
                }
                Some(Pressed::Click(EditorClick::Image(crate::ImagePart::Corner, id))) => {
                    self.pressed = None;
                    return self.press_image(crate::ImagePart::Corner, id, event.click_count);
                }
                // The caret also goes to a tag.
                Some(Pressed::Click(EditorClick::Link(LinkTarget::Tag(_)))) | None => {}
                Some(_) => return None,
            }
        }
        let (line_idx, col_byte) = self.hit_test(event.position)?;
        let more = event.modifiers.alt && !event.modifiers.secondary();
        if more && event.click_count == 1 && !event.modifiers.shift {
            let at = self.doc.byte_to_char(self.doc.line_start_byte(line_idx) + col_byte);
            if !self.doc.drop_selection(at) {
                self.doc.add_selection(at, at);
                self.is_dragging = true;
            }
            return None;
        }
        if !more && !event.modifiers.shift {
            self.doc.single();
        }
        match event.click_count {
            2 => {
                self.doc.select_word_at_line_byte(line_idx, col_byte);
                self.is_dragging = false;
            }
            3 => {
                self.doc.select_line(line_idx);
                self.is_dragging = false;
            }
            _ => {
                self.doc
                    .set_cursor_line_byte(line_idx, col_byte, event.modifiers.shift);
                self.is_dragging = true;
                self.press_cell(event.position);
            }
        }
        None
    }

    /// What a press at a point does, unless it only places the caret.
    fn under(&self, position: Point<Pixels>, secondary: bool) -> Option<Pressed> {
        let link = || self.link_at(position).filter(|_| secondary).map(EditorClick::Link);
        let button = || self.shared.buttons.borrow().iter().find(|(bounds, _)| bounds.contains(&position)).map(|(_, click)| click.clone());
        let painted = || self.shared.painted.borrow().iter().filter(|line| !line.line.reading).find_map(|line| line.click(position));
        let click = link().or_else(button).or_else(painted);
        click.map(Pressed::Click).or_else(|| self.drawn_at(position).map(Pressed::Drawn))
    }

    /// The source of what is drawn as one piece at a point.
    fn drawn_at(&self, position: Point<Pixels>) -> Option<Range<usize>> {
        let blocks = self.shared.blocks.borrow();
        let block = blocks.iter().find(|(bounds, ..)| bounds.contains(&position)).map(|(.., source)| source.clone());
        block.or_else(|| self.shared.painted.borrow().iter().filter(|line| !line.line.reading).find_map(|line| line.formula_at(position).or_else(|| line.html_at(position))))
    }

    /// Up and down go by the rows on screen, keeping to the column where the movement started.
    /// `by_text`: between an item and another line the column counts from where their texts start.
    /// Whether there is nothing over the caret in a text that starts at a line.
    pub fn at_top(&self, first_line: usize) -> bool {
        let caret = self.doc.cursor_line_col();
        let painted = self.shared.painted.borrow();
        let byte = self.doc.line_start_byte(caret.line) + caret.col_byte;
        caret.line <= first_line
            && painted.iter().find(|line| line.line.row == caret.line && line.holds(byte)).is_none_or(|line| line.row_ends(caret.col_byte - line.line.offset).0 == 0)
    }

    fn move_rows(&mut self, rows: isize, extend: bool, by_text: bool) {
        let caret = self.doc.cursor_line_col();
        let painted = self.shared.painted.borrow().clone();
        let byte = self.doc.line_start_byte(caret.line) + caret.col_byte;
        let Some(mut at) = painted.iter().position(|line| line.line.row == caret.line && line.holds(byte)) else {
            self.doc.move_vertical(rows, extend);
            return;
        };
        let goal = self.goal.iter().find(|(head, _)| *head == self.doc.head());
        let mut x = match goal {
            Some((_, x)) => *x,
            None => painted[at].caret(caret.col_byte - painted[at].line.offset).0.x,
        };
        let down = rows > 0;
        let (mut byte, mut left) = (caret.col_byte - painted[at].line.offset, rows);
        loop {
            match painted[at].step(byte, left, x) {
                Ok(byte) => {
                    // At the very left it goes before the marks that are hidden there.
                    let heading = matches!(painted[at].line.kind, LineBlockKind::Heading(_));
                    let first = painted[at].line.live && x <= painted[at].origin.x && painted[at].row_ends(byte).0 == 0;
                    let byte = if first && !(heading && down) { 0 } else { byte };
                    self.doc.set_cursor_line_byte(painted[at].line.row, painted[at].line.offset + byte, extend);
                    break;
                }
                Err(rest) => left = rest,
            }
            let row = painted[at].line.row;
            // The cells of a row are side by side.
            let top = painted[at].area.top();
            let beyond = |line: &crate::lines::PaintedLine| line.area.top() != top;
            let next = match down {
                true => painted[at..].iter().position(beyond).map(|by| at + by),
                false => painted[..at].iter().rposition(beyond),
            };
            let next = next.map(|next| {
                let same = (0..painted.len()).filter(|at| painted[*at].area.top() == painted[next].area.top());
                same.clone().find(|at| x < painted[*at].area.right()).or(same.last()).unwrap_or(next)
            });
            let beside = if down { row + 1 } else { row.wrapping_sub(1) };
            match next {
                // Something drawn as one piece is in between; going in shows its text.
                Some(next) if painted[next].line.row != beside && painted[next].line.row != row
                    && !(painted[at].line.tint.is_some() && painted[next].line.tint.is_some())
                    && !painted[if down { at } else { next }].line.folded => {
                    self.doc.set_cursor_line_byte(beside, 0, extend);
                    break;
                }
                Some(next) => {
                    // Leaving a table goes to the start of the line.
                    if painted[at].line.tint.is_some() && painted[next].line.tint.is_none() {
                        x = painted[next].origin.x;
                    }
                    if by_text && painted[next].line.row != row && painted[at].line.tint.is_none() && painted[next].line.tint.is_none() {
                        let [from, to] = [at, next].map(|at| (&painted[at], crate::lines::text_start(&self.doc.line_text(painted[at].line.row))));
                        if from.1.1 || to.1.1 {
                            let left = |(line, (byte, _)): (&crate::lines::PaintedLine, (usize, bool))| line.caret(byte.min(line.line.text.len())).0.x;
                            x += left(to) - left(from);
                        }
                    }
                    at = next;
                    byte = if down { 0 } else { painted[next].line.text.len() };
                }
                None => {
                    let end = if down { painted[at].line.text.len() } else { 0 };
                    self.doc.set_cursor_line_byte(row, painted[at].line.offset + end, extend);
                    break;
                }
            }
        }
        let head = self.doc.head();
        self.goal.retain(|goal| goal.0 != head);
        self.goal.push((head, x));
    }

    /// Start or end of the row on screen, and then of the line.
    fn move_row_edge(&mut self, end: bool, extend: bool) {
        let caret = self.doc.cursor_line_col();
        let byte = self.doc.line_start_byte(caret.line) + caret.col_byte;
        let ends = self.shared.painted.borrow().iter().find(|line| line.line.row == caret.line && line.holds(byte)).map(|line| {
            let offset = line.line.offset;
            let (start, end) = line.row_ends(caret.col_byte - offset);
            (offset + start, offset + end)
        });
        let target = ends.map(|(start, stop)| if end { stop } else { start }).filter(|target| *target != caret.col_byte);
        match (target, end) {
            (None, _) if self.table_caret().is_some() => {}
            (Some(byte), _) => self.doc.set_cursor_line_byte(caret.line, byte, extend),
            (None, true) => self.doc.move_line_end(extend),
            (None, false) => self.doc.move_line_start(extend),
        }
    }

    /// Rows that fit on screen.
    fn page(&self) -> isize {
        ((self.scroll.bounds().size.height / px(24.)) as isize - 2).max(1)
    }

    /// The selected text, or the whole lines of the carets, and whether it was selected.
    fn copied(&self) -> (String, bool) {
        let all = self.doc.selections();
        let text = |(anchor, head): &(usize, usize)| self.doc.slice(*anchor.min(head)..*anchor.max(head));
        let parts: Vec<String> = all.iter().filter(|(anchor, head)| anchor != head).map(text).collect();
        if !parts.is_empty() {
            return (parts.join("\n"), true);
        }
        let mut lines: Vec<usize> = all.iter().map(|(_, head)| self.doc.char_to_line_col(*head).line).collect();
        lines.dedup();
        (lines.into_iter().map(|line| self.doc.line_text(line)).collect::<Vec<_>>().join("\n"), false)
    }

    /// Copies `text`; a whole line is remembered to paste it above another one.
    fn copy(&self, text: String, part: bool, cx: &mut App) {
        COPIED_LINE.set((!part).then(|| text.clone()));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    /// Deletes the lines of the selections; each caret goes to the place under them.
    fn delete_lines(&mut self, body_start: usize) {
        let (mut lines, mut carets): (Vec<Range<usize>>, Vec<usize>) = Default::default();
        let main = (self.doc.anchor(), self.doc.head());
        let mut parts = self.doc.selections();
        parts.sort_by_key(|part| *part == main);
        self.doc.push_undo_snapshot();
        for (anchor, head) in parts {
            let (from, to) = (anchor.min(head), anchor.max(head));
            let (first, mut last) = (self.doc.char_to_line_col(from).line, self.doc.char_to_line_col(to));
            if from < to && last.col_byte == 0 {
                last.line -= 1;
            }
            let last = last.line;
            self.doc.set_cursor_char(head, false);
            while self.doc.cursor_line_col().line <= last {
                let before = self.doc.head();
                self.move_rows(1, false, false);
                if self.doc.head() == before {
                    break;
                }
            }
            carets.push(self.doc.head());
            let start = self.doc.line_start_char(first).max(body_start);
            let end = self.doc.line_start_char(last) + self.doc.line_len_chars(last);
            lines.push(if last + 1 < self.doc.len_lines() { start..end + 1 } else { start.saturating_sub(1).max(body_start)..end });
        }
        lines.sort_by_key(|part| part.start);
        lines.dedup_by(|next, part| {
            let joined = next.start <= part.end;
            part.end = part.end.max(if joined { next.end } else { 0 });
            joined
        });
        self.doc.set_cursor_char(carets[0], false);
        carets[1..].iter().for_each(|at| self.doc.add_selection(*at, *at));
        self.doc.cut(&lines);
    }

    fn picked_at(&self, position: Point<Pixels>) -> Option<(usize, usize)> {
        let line = self.shared.line_at(position)?;
        Some((line.line.slot, line.byte_at(position)))
    }

    /// Starts to select text while reading: by letters, a word or a line.
    pub fn pick(&mut self, event: &MouseDownEvent) {
        let Some(line) = self.shared.line_at(event.position) else { return };
        let (slot, at, text) = (line.line.slot, line.byte_at(event.position), &line.line.text);
        let start = self.shared.picked.get().filter(|_| event.modifiers.shift).map_or((slot, at), |[start, _]| start);
        self.picking = event.click_count == 1;
        self.shared.picked.set(Some(match event.click_count {
            1 => [start, (slot, at)],
            2 => {
                let word = |c: char| c.is_alphanumeric() || c == '_';
                let from = text[..at].rfind(|c| !word(c)).map_or(0, |at| at + text[at..].chars().next().map_or(0, char::len_utf8));
                let to = text[at..].find(|c| !word(c)).map_or(text.len(), |len| at + len);
                [(slot, from), (slot, to)]
            }
            _ => [(slot, 0), (slot, text.len())],
        }));
    }

    pub fn pick_all(&mut self) {
        let painted = self.shared.painted.borrow();
        if let (Some(first), Some(last)) = (painted.first(), painted.last()) {
            self.shared.picked.set(Some([(first.line.slot, 0), (last.line.slot, last.line.text.len())]));
        }
    }

    /// Goes to a line while reading and lights up its block.
    pub fn seek_line(&self, line: usize) {
        self.shared.sought.set(Some(Spot::Row(line)));
    }

    /// The same, with the line in the middle of the view.
    pub fn seek_line_in_middle(&self, line: usize) {
        self.shared.middle.set(true);
        self.seek_line(line);
    }

    /// Goes to a footnote or to where it is used.
    pub fn seek_footnote(&self, target: &LinkTarget) {
        self.shared.sought.set(match target {
            LinkTarget::Footnote(note) => Some(Spot::Footnote(*note)),
            LinkTarget::FootnoteUse(note, at) => Some(Spot::Reference(*note, *at)),
            _ => None,
        });
    }

    pub fn unpick(&self) {
        self.shared.picked.set(None);
    }

    /// The text selected while reading.
    pub fn picked_text(&self) -> String {
        self.shared.picked_text()
    }

    /// Maneja arrastre de ratón para seleccionar texto en tiempo real.
    pub fn handle_mouse_move(&mut self, event: &MouseMoveEvent) -> bool {
        self.select_to(event.position)
    }

    /// How much a step of the scroll moves while text is being selected with the pointer here.
    pub fn drag_scroll(&self, position: Point<Pixels>) -> Pixels {
        if self.is_dragging || self.picking { edge_scroll(self.scroll.bounds(), position) } else { px(0.) }
    }

    /// Takes the selection that is being dragged to a point; `false` if there is none.
    pub fn select_to(&mut self, position: Point<Pixels>) -> bool {
        if self.picking {
            if let (Some([start, _]), Some(at)) = (self.shared.picked.get(), self.picked_at(position)) {
                self.shared.picked.set(Some([start, at]));
            }
            return true;
        }
        if self.drag_corner(position) || self.drag_cells(position) {
            return true;
        }
        if !self.is_dragging {
            return false;
        }
        if let Some((line_idx, col_byte)) = self.hit_test(position) {
            self.doc.set_cursor_line_byte(line_idx, col_byte, true);
            return true;
        }
        false
    }

    /// Returns what the application has to do. `secondary`: with Ctrl, or Cmd on macOS.
    pub fn handle_mouse_up(&mut self, position: Point<Pixels>, secondary: bool) -> Option<EditorClick> {
        self.is_dragging = false;
        self.picking = false;
        let pressed = self.pressed.take();
        if self.drop_corner() || self.drop_handle() {
            return Some(EditorClick::Changed);
        }
        match pressed.filter(|pressed| self.under(position, secondary).as_ref() == Some(pressed))? {
            Pressed::Click(EditorClick::Image(part, id)) => self.press_image(part, id, 1),
            Pressed::Click(click) => Some(click),
            Pressed::Drawn(source) => {
                let [start, end] = [source.start, source.end].map(|byte| self.doc.byte_to_char(byte));
                self.doc.set_cursor_char(end, false);
                self.doc.set_cursor_char(start, true);
                None
            }
        }
    }
}

/// It acts if the button is released over the same thing.
#[derive(Debug, Clone, PartialEq)]
enum Pressed {
    Click(EditorClick),
    /// Something drawn as one piece, and the bytes to select.
    Drawn(Range<usize>),
}

/// The bytes of a `$$` block without its marks, nor the line breaks next to them.
fn formula_inside(text: &str) -> Range<usize> {
    let from = text.find("$$").map_or(0, |at| at + 2);
    let from = from + usize::from(text[from..].starts_with('\n'));
    let to = text.rfind("$$").filter(|to| *to >= from).unwrap_or(from);
    from..to - usize::from(text[from..to].ends_with('\n'))
}

/// Faster the further the pointer is past the edges, or within 6 px of them.
fn edge_scroll(view: Bounds<Pixels>, position: Point<Pixels>) -> Pixels {
    let speed = |past: Pixels| past * 0.7 + px(8.);
    let margin = px(6.);
    if position.y <= view.top() + margin {
        speed((view.top() - position.y).max(px(0.)))
    } else if position.y >= view.bottom() - margin {
        -speed((position.y - view.bottom()).max(px(0.)))
    } else {
        px(0.)
    }
}

/// The part of a link in a line that says where it goes. `link` may leave its marks out.
fn target_in(line: &str, link: Range<usize>) -> Range<usize> {
    let text = &line[link.clone()];
    let wiki = text.starts_with("[[") || line[..link.start].ends_with("[[");
    if wiki {
        let start = link.start + if text.starts_with("[[") { 2 } else { 0 };
        return start..line[start..].find("]]").map_or(link.end, |end| start + end);
    }
    if let Some(url) = line[link.start..].find("](").filter(|_| text.starts_with('[')) {
        let start = link.start + url + 2;
        return start..line[start..].find(')').map_or(link.end, |end| start + end);
    }
    link.start + usize::from(text.starts_with('#'))..link.end
}

/// Resultado de procesar una tecla en el editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorKeyAction {
    /// El contenido del documento cambió (disparar debounce de auto-guardado).
    TextChanged,
    /// Sólo cambió el cursor o la selección.
    CursorMoved,
    /// El usuario pulsó `Ctrl+S` / `Cmd+S`.
    SaveRequested,
    /// La tecla no pertenece al editor.
    Ignored,
    /// Opens the viewer.
    ViewImage(crate::ImageId),
}

/// Procesa una tecla y lleva el cursor a la vista.
pub fn handle_editor_key_down(
    state: &mut MarkdownEditorState,
    event: &KeyDownEvent,
    cx: &mut App,
    body_start: usize,
    needs_separator: bool,
    live: bool,
) -> EditorKeyAction {
    let accel = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
    let key = event.keystroke.key.as_str();
    if !matches!(key, "up" | "down" | "pageup" | "pagedown") {
        state.goal.clear();
    }
    let letter = !accel && event.keystroke.key_char.is_some() && !matches!(key, "enter" | "tab");
    state.doc.start_typing(letter || matches!(key, "backspace" | "delete") || (accel && key == "x"));
    let revision = state.doc.revision();
    let before = state.doc.head();
    let in_table = live && state.table_caret().is_some();
    let on_image = if live { state.image_key(event, cx) } else { None };
    let action = on_image.or_else(|| in_table.then(|| cell_pick::picked_key(state, event, cx).or_else(|| table_key(state, event, cx))).flatten());
    let mut action = action.unwrap_or_else(|| editor_key(state, event, cx, body_start, needs_separator));
    if live && !in_table && action == EditorKeyAction::CursorMoved && state.align_entered_table() {
        action = EditorKeyAction::TextChanged;
    }
    // Undoing has to leave the text as it was.
    if in_table && action == EditorKeyAction::TextChanged && !(accel && matches!(event.keystroke.key.as_str(), "z" | "y")) {
        state.keep_picked(|state| state.edit_table(|_, _| {}));
    }
    state.doc.end_typing(state.doc.revision() != revision);
    if live && action == EditorKeyAction::CursorMoved {
        state.leave_images(before);
    }
    if matches!(action, EditorKeyAction::TextChanged | EditorKeyAction::CursorMoved) {
        state.reveal_caret();
    }
    action
}

thread_local! {
    /// The line copied without a selection, if that was the last copy.
    static COPIED_LINE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// One address with its scheme and nothing else.
fn is_address(text: &str) -> bool {
    let scheme = text.split_once(':').filter(|(scheme, rest)| scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && !rest.is_empty());
    scheme.is_some_and(|(scheme, _)| scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))) && !text.contains(char::is_whitespace)
}

/// Keys that mean something else inside a table; `None` leaves them to the editor.
fn table_key(state: &mut MarkdownEditorState, event: &KeyDownEvent, cx: &mut App) -> Option<EditorKeyAction> {
    let key = event.keystroke.key.as_str();
    let mods = &event.keystroke.modifiers;
    let accel = mods.control || mods.platform;
    let (lines, row, column) = state.table_caret()?;
    let (line, cell) = state.cell(&lines, row, column)?;
    let caret = state.doc.cursor_line_col();
    let start = state.doc.line_start_byte(line);
    let selection = state.selection_bytes();
    let one_cell = selection.start >= start + cell.start && selection.end <= start + cell.end;
    let count = lines.len() - 1;
    let columns = split_row(&state.doc.line_text(lines.start)).len();
    let moved = Some(EditorKeyAction::CursorMoved);
    if accel {
        return match key {
            "a" => {
                state.enter_cell(&lines, row, column, true);
                moved
            }
            "v" if one_cell => {
                let text = cx.read_from_clipboard().and_then(|item| item.text())?;
                state.doc.insert_text(&cell_pick::escaped(&text));
                Some(EditorKeyAction::TextChanged)
            }
            _ => None,
        };
    }
    match key {
        "tab" | "enter" if key == "tab" || !mods.shift => {
            let next = match (key, mods.shift) {
                ("enter", _) => (row + 1, column),
                (_, false) if column + 1 < columns => (row, column + 1),
                (_, false) => (row + 1, 0),
                _ if column > 0 => (row, column - 1),
                _ if row > 0 => (row - 1, columns - 1),
                _ => return moved,
            };
            if next.0 >= count {
                state.doc.push_undo_snapshot();
                state.edit_table(|table, place| {
                    table.add_row();
                    *place = next;
                });
                return Some(EditorKeyAction::TextChanged);
            }
            state.enter_cell(&lines, next.0, next.1, true);
            moved
        }
        "enter" => {
            state.doc.insert_text("<br>");
            Some(EditorKeyAction::TextChanged)
        }
        "left" if !mods.shift && selection.is_empty() && caret.col_byte <= cell.start => {
            if (row, column) == (0, 0) {
                if lines.start > 0 {
                    state.doc.goto_line(lines.start - 1);
                    state.doc.move_line_end(false);
                }
                return moved;
            }
            let (row, column) = if column > 0 { (row, column - 1) } else { (row - 1, columns - 1) };
            let (line, cell) = state.cell(&lines, row, column)?;
            state.doc.set_cursor_line_byte(line, cell.end, false);
            moved
        }
        "right" if !mods.shift && selection.is_empty() && caret.col_byte >= cell.end => {
            let next = if column + 1 < columns { (row, column + 1) } else { (row + 1, 0) };
            match next.0 < count {
                true => state.enter_cell(&lines, next.0, next.1, false),
                false => {
                    state.doc.goto_line(lines.end);
                }
            }
            moved
        }
        "backspace" if one_cell && selection.is_empty() => {
            let before = &state.doc.line_text(line)[cell.start..caret.col_byte.clamp(cell.start, cell.end)];
            if before.is_empty() {
                return moved;
            }
            if before.ends_with("\\|") {
                state.doc.set_cursor_line_byte(line, caret.col_byte - 2, true);
            }
            None
        }
        "delete" if one_cell && selection.is_empty() => {
            let after = &state.doc.line_text(line)[caret.col_byte.clamp(cell.start, cell.end)..cell.end];
            if after.is_empty() {
                return moved;
            }
            if after.starts_with("\\|") {
                state.doc.set_cursor_line_byte(line, caret.col_byte + 2, true);
            }
            None
        }
        _ if one_cell && !mods.alt && event.keystroke.key_char.as_deref() == Some("|") => {
            state.doc.insert_text("\\|");
            Some(EditorKeyAction::TextChanged)
        }
        _ => None,
    }
}

/// One key for every selection.
fn editor_key(state: &mut MarkdownEditorState, event: &KeyDownEvent, cx: &mut App, body_start: usize, needs_separator: bool) -> EditorKeyAction {
    let key = event.keystroke.key.as_str();
    let mods = &event.keystroke.modifiers;
    let accel = mods.control || mods.platform;
    if key == "escape" {
        state.put_out();
    }
    match key {
        "escape" if state.doc.has_several() => {
            state.doc.single();
            return EditorKeyAction::CursorMoved;
        }
        "escape" if state.doc.has_selection() => {
            state.doc.set_cursor_char(state.doc.head(), false);
            return EditorKeyAction::CursorMoved;
        }
        "up" | "down" if accel && mods.alt && !mods.shift => {
            state.add_cursors(key == "down");
            return EditorKeyAction::CursorMoved;
        }
        _ => {}
    }
    let once = accel && matches!(key, "k" | "s" | "a" | "c" | "x" | "v" | "z" | "y");
    if once || !state.doc.has_several() {
        return one_key(state, event, cx, body_start, needs_separator);
    }
    let by_line = if accel { matches!(key, "[" | "]") } else { key == "tab" };
    let mut action = EditorKeyAction::Ignored;
    state.each(by_line, |state| {
        let one = if key == "enter" && !accel && !mods.shift {
            state.doc.insert_plain_newline(state.in_code());
            EditorKeyAction::TextChanged
        } else {
            one_key(state, event, cx, body_start, needs_separator)
        };
        if action != EditorKeyAction::TextChanged {
            action = one;
        }
    });
    state.ensure_syntax_up_to_date();
    action
}

/// Procesa eventos de teclado completos sobre `MarkdownEditorState` (incluyendo portapapeles GPUI).
fn one_key(
    state: &mut MarkdownEditorState,
    event: &KeyDownEvent,
    cx: &mut App,
    body_start: usize,
    needs_separator: bool,
) -> EditorKeyAction {
    let key = event.keystroke.key.as_str();
    let mods = &event.keystroke.modifiers;
    let accel = mods.control || mods.platform;

    if accel {
        match key {
            "s" => return EditorKeyAction::SaveRequested,
            "a" => {
                state.doc.select_all();
                return EditorKeyAction::CursorMoved;
            }
            "c" => {
                let (text, part) = state.copied();
                state.copy(text, part, cx);
                return EditorKeyAction::CursorMoved;
            }
            "x" => {
                let (text, part) = state.copied();
                state.copy(text, part, cx);
                state.each(!part, |state| {
                    if !part {
                        state.doc.select_line(state.doc.cursor_line_col().line);
                        state.doc.set_cursor_char(state.doc.head() + 1, true);
                    }
                    state.doc.delete_selection();
                });
                state.ensure_syntax_up_to_date();
                return EditorKeyAction::TextChanged;
            }
            "v" => {
                if let Some(item) = cx.read_from_clipboard() {
                    if let Some(text) = item.text() {
                        let selections = state.doc.selections();
                        let whole = selections.iter().all(|(anchor, head)| anchor == head) && COPIED_LINE.with_borrow(|line| line.as_deref() == Some(text.as_str()));
                        // As many lines as cursors: one for each.
                        let clean = text.replace("\r\n", "\n");
                        let lines: Vec<&str> = clean.split('\n').collect();
                        let mut own = lines.iter().filter(|_| lines.len() == selections.len());
                        state.each(whole, |state| {
                            let text = own.next().copied().unwrap_or(&text);
                            if needs_separator {
                                state.doc.insert_text(&format!("\n{text}"));
                            } else if whole {
                                state.doc.insert_line_above(text);
                            } else if is_address(text) && state.doc.has_selection() && !state.doc.selected_text().contains('\n') {
                                state.doc.insert_text(&format!("[{}]({text})", state.doc.selected_text()));
                            } else {
                                state.doc.insert_text(text);
                            }
                        });
                        state.ensure_syntax_up_to_date();
                        return EditorKeyAction::TextChanged;
                    }
                }
                return EditorKeyAction::CursorMoved;
            }
            "z" => {
                let changed = if mods.shift {
                    state.doc.redo()
                } else {
                    state.doc.undo()
                };
                if changed {
                    state.ensure_syntax_up_to_date();
                    return EditorKeyAction::TextChanged;
                }
                return EditorKeyAction::CursorMoved;
            }
            "y" => {
                if state.doc.redo() {
                    state.ensure_syntax_up_to_date();
                    return EditorKeyAction::TextChanged;
                }
                return EditorKeyAction::CursorMoved;
            }
            "left" => {
                state.doc.move_left(mods.shift, true);
                return EditorKeyAction::CursorMoved;
            }
            "right" => {
                state.doc.move_right(mods.shift, true);
                return EditorKeyAction::CursorMoved;
            }
            "home" => {
                state.doc.move_doc_start(mods.shift);
                return EditorKeyAction::CursorMoved;
            }
            "end" => {
                state.doc.move_doc_end(mods.shift);
                return EditorKeyAction::CursorMoved;
            }
            "backspace" => {
                state.doc.backspace_to(true, body_start);
                state.ensure_syntax_up_to_date();
                return EditorKeyAction::TextChanged;
            }
            "delete" => {
                state.doc.delete_forward(true);
                state.ensure_syntax_up_to_date();
                return EditorKeyAction::TextChanged;
            }
            "[" | "]" if !mods.shift && !mods.alt => {
                state.doc.run(if key == "[" { EditCommand::Unindent } else { EditCommand::Indent }, body_start);
                state.ensure_syntax_up_to_date();
                return EditorKeyAction::TextChanged;
            }
            "k" if mods.shift && !mods.alt => {
                state.delete_lines(body_start);
                state.ensure_syntax_up_to_date();
                return EditorKeyAction::TextChanged;
            }
            _ => return EditorKeyAction::Ignored,
        }
    }

    match key {
        "enter" => {
            if needs_separator {
                state.doc.insert_text("\n");
            } else if mods.shift {
                state.doc.insert_soft_newline();
            } else {
                state.doc.insert_newline(state.in_code());
            }
            state.ensure_syntax_up_to_date();
            EditorKeyAction::TextChanged
        }
        "tab" => {
            if needs_separator {
                state.doc.insert_text("\n\t");
            } else {
                state.doc.run(if mods.shift { EditCommand::Unindent } else { EditCommand::Indent }, body_start);
            }
            state.ensure_syntax_up_to_date();
            EditorKeyAction::TextChanged
        }
        "backspace" => {
            if !state.doc.delete_empty_pair(body_start) {
                state.doc.backspace_to(false, body_start);
            }
            state.ensure_syntax_up_to_date();
            EditorKeyAction::TextChanged
        }
        "delete" => {
            state.doc.delete_forward(false);
            state.ensure_syntax_up_to_date();
            EditorKeyAction::TextChanged
        }
        "left" => {
            state.doc.move_left(mods.shift, false);
            EditorKeyAction::CursorMoved
        }
        "right" => {
            state.doc.move_right(mods.shift, false);
            EditorKeyAction::CursorMoved
        }
        "up" => {
            state.move_rows(-1, mods.shift, true);
            EditorKeyAction::CursorMoved
        }
        "down" => {
            state.move_rows(1, mods.shift, true);
            EditorKeyAction::CursorMoved
        }
        "pageup" => {
            state.move_rows(-state.page(), mods.shift, false);
            EditorKeyAction::CursorMoved
        }
        "pagedown" => {
            state.move_rows(state.page(), mods.shift, false);
            EditorKeyAction::CursorMoved
        }
        "home" => {
            state.move_row_edge(false, mods.shift);
            EditorKeyAction::CursorMoved
        }
        "end" => {
            state.move_row_edge(true, mods.shift);
            EditorKeyAction::CursorMoved
        }
        _ => {
            if !mods.alt {
                if let Some(ch) = event.keystroke.key_char.as_deref() {
                    if !ch.is_empty() && !ch.chars().all(char::is_control) {
                        if needs_separator {
                            state.doc.insert_text(&format!("\n{ch}"));
                        } else {
                            state.doc.insert_typed(ch);
                        }
                        state.ensure_syntax_up_to_date();
                        return EditorKeyAction::TextChanged;
                    }
                }
            }
            EditorKeyAction::Ignored
        }
    }
}

/// How the lines of an editor are shown.
pub struct EditorView<'a> {
    pub focused: bool,
    pub caret_visible: bool,
    /// Live Preview; otherwise the source with every mark.
    pub live: bool,
    pub first_line: usize,
    /// A menu is open, maybe that of an image.
    pub menu: bool,
    /// The fraction of a pixel that its top has in the original.
    pub top_fraction: Pixels,
    /// Under a short text there is room to click.
    pub line_numbers: bool,
    pub note: &'a NoteContext<'a>,
}

/// The bytes of `range` as a line of their own.
fn part_of(line: &Line, range: Range<usize>) -> Line {
    let inside = |other: &Range<usize>| other.start >= range.start && other.end <= range.end;
    let shift = |other: &Range<usize>| other.start - range.start..other.end - range.start;
    let links: Vec<_> = (0..line.links.len()).filter(|at| inside(&line.links[*at].range)).collect();
    Line {
        start: line.start + range.start,
        offset: range.start,
        spans: line.spans.iter().filter(|span| inside(&span.range)).map(|span| HighlightSpan { range: shift(&span.range), kind: span.kind }).collect(),
        marks: line.marks.iter().filter(|mark| inside(&mark.range)).map(|mark| Mark { range: shift(&mark.range), owner: mark.owner.clone() }).collect(),
        missing: (0..links.len()).filter(|at| line.missing.contains(&links[*at])).collect(),
        links: links.iter().map(|at| LineLink { range: shift(&line.links[*at].range), ..line.links[*at].clone() }).collect(),
        images: line.images.iter().filter(|image| inside(&image.range)).map(|image| InlineImage { range: shift(&image.range), ..image.clone() }).collect(),
        below: line.below.iter().find(|image| inside(&image.range)).map(|image| InlineImage { range: shift(&image.range), ..image.clone() }),
        text: line.text[range].to_owned(),
        ..line.clone()
    }
}

/// The text of a note. Live Preview draws callouts and embeds while the caret is outside, and tables always.
pub fn render_editor_lines(
    editor_id: usize,
    state: &MarkdownEditorState,
    view: &EditorView,
    on_mouse_down: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let line_count = state.doc.len_lines();
    let head = state.doc.char_to_byte(state.doc.head());
    let shown_selection = view.focused.then(|| state.selections_bytes());
    let theme = view.note.theme;
    let gutter = view.line_numbers.then(|| {
        theme.typography.ui_smaller * (line_count.to_string().len() as f32 * theme.settings.gutter_digit_width)
            + theme.settings.gutter_padding * 2.0
    });
    let pressed: crate::reading::Press = Rc::new(on_mouse_down);
    let renderer = Renderer { menu: view.menu, press: Some(pressed.clone()), ..Renderer::new(view.note, state) };
    let is_known = view.note.is_known;

    let shared = state.shared.clone();
    let fraction = view.top_fraction;
    let clear = canvas(move |bounds, _, _| shared.start_frame(bounds.top() + fraction), |_, _, _, _| {}).absolute().top_0().size_0();
    let shared = state.shared.clone();
    let placed = canvas(move |_, window, _| shared.go_to_sought(window), |_, _, _, _| {}).absolute().size_0();
    let mut children: Vec<AnyElement> = vec![clear.into_any_element()];
    let mut lines: Vec<Rc<Line>> = Vec::new();
    let template = Lines {
        tracked: true,
        read: false,
        fit: false,
        lines: Rc::default(),
        shared: state.shared.clone(),
        theme: renderer.theme.clone(),
        gutter,
        carets: if view.focused && state.selected_image().is_none() { state.doc.selections().iter().map(|(_, head)| state.doc.char_to_byte(*head)).collect() } else { Rc::default() },
        blink: !view.caret_visible,
        head,
        flash: state.doc.lit.as_ref().map(|lit| state.doc.char_to_byte(lit.start)..state.doc.char_to_byte(lit.end)),
        on_click: None,
    };
    let flush = |lines: &mut Vec<Rc<Line>>, children: &mut Vec<AnyElement>| {
        if !lines.is_empty() {
            children.push(Lines { lines: Rc::new(std::mem::take(lines)), ..template.clone() }.into_any_element());
        }
    };
    let mut row = view.first_line;
    if row >= line_count {
        // Only properties so far: an empty line where the text will go.
        let mut line = state.line(line_count - 1, shown_selection.clone(), view.live, is_known);
        line = Line { text: String::new(), start: head, spans: Vec::new(), marks: Vec::new(), links: Vec::new(), missing: Vec::new(), kind: LineBlockKind::Normal, ..line };
        lines.push(Rc::new(line));
    }
    while row < line_count {
        let drawn_apart = |kind: &BlockKind| match kind {
            BlockKind::Code(language) => language.as_deref() == Some("base"),
            BlockKind::Embed(target) => renderer.image(target).is_none(),
            _ => true,
        };
        let block = state.syntax.blocks.iter().find(|block| view.live && block.lines.start == row && drawn_apart(&block.kind));
        if let Some(block) = block {
            let start = state.doc.line_start_byte(row);
            let last = block.lines.end - 1;
            let end = state.doc.line_start_byte(last) + state.doc.line_text(last).len();
            let touched = crate::lines::reached(&shown_selection, &(start..end));
            let drawn = match &block.kind {
                BlockKind::Table => state.table_cells(block, &shown_selection, &renderer).map(|rows| {
                    let picked = state.picked_cells().filter(|(line, _)| *line == row).map(|(_, picked)| picked);
                    let blink = template.blink || picked.is_some();
                    let drag = state.handle_drag().filter(|drag| drag.handle.line == row);
                    let lines = Lines { gutter: None, blink, ..template.clone() };
                    let blocks = Rc::new(renderer.cell_blocks(&rows));
                    // Over a table that starts the note there is an empty line.
                    let above = if row == 0 { 20.8 } else { 0. };
                    let table = Table { rows: Rc::new(rows), blocks, spans: Rc::default(), caption: false, lines, editable: Some(row), picked, drag };
                    div().w_full().pl(gutter.unwrap_or_default()).pt(px(16. + above)).pb(px(16.)).cursor(CursorStyle::IBeam).child(table).into_any_element()
                }),
                BlockKind::Callout if !touched => {
                    let text = block.lines.clone().map(|row| state.doc.line_text(row)).collect::<Vec<_>>().join("\n");
                    Some(state.pressable(block, start..end, gutter, renderer.note(&text, row), renderer.edit_button()))
                }
                BlockKind::Html(source) if !touched => Some(state.pressable(block, start..end, gutter, vec![renderer.html_block(source, row)], renderer.edit_button())),
                BlockKind::Code(_) if !touched => {
                    let body = block.lines.clone().filter(|row| state.syntax.line_kinds[*row] != LineBlockKind::CodeFence);
                    let code = body.map(|row| state.doc.line_text(row)).collect::<Vec<_>>().join("\n");
                    let embed = renderer.embed(&crate::reading::base_block(&code));
                    Some(state.pressable(block, start..end, gutter, vec![embed], None))
                }
                BlockKind::Math(source) => {
                    if touched {
                        lines.extend(block.lines.clone().map(|row| {
                            let mut line = state.line(row, shown_selection.clone(), true, is_known);
                            // The rows without the cursor show their source too.
                            for span in line.spans.iter_mut().filter(|span| span.kind == HighlightKind::Formula(true)) {
                                span.kind = HighlightKind::OpenFormula;
                            }
                            Rc::new(line)
                        }));
                    }
                    let text = state.doc.slice(state.doc.byte_to_char(start)..state.doc.byte_to_char(end));
                    let inside = formula_inside(&text);
                    Some(state.pressable(block, start + inside.start..start + inside.end, gutter, vec![renderer.formula(source)], None))
                }
                BlockKind::Embed(target) => {
                    if touched {
                        lines.push(Rc::new(state.line(row, shown_selection.clone(), true, is_known)));
                    }
                    let embed = renderer.embed(target);
                    Some(state.pressable(block, start..end, gutter, vec![embed], None))
                }
                _ => None,
            };
            if let Some(element) = drawn {
                flush(&mut lines, &mut children);
                children.push(element);
                row = block.lines.end;
                continue;
            }
        }
        let line = renderer.with_images(state.line(row, shown_selection.clone(), view.live, is_known), Some(state));
        match state.pieces_of(row, &line, &renderer) {
            Some(parts) => {
                let hang = hang_of(&line, renderer.theme.typography.text_size);
                let under = |children: AnyElement| div().w_full().pl(hang).child(children).into_any_element();
                let mut after_embed = false;
                for (at, (part, embed)) in parts.into_iter().enumerate() {
                    let source = part.start + part.text.len();
                    // An embed has a row before it and another one after it, even without text.
                    if !part.text.trim().is_empty() || embed.is_some() || after_embed {
                        if at > 0 && hang > px(0.) {
                            flush(&mut lines, &mut children);
                            let part = Line { kind: LineBlockKind::Normal, foldable: false, ..part };
                            children.push(under(Lines { lines: Rc::new(vec![Rc::new(part)]), ..template.clone() }.into_any_element()));
                        } else {
                            lines.push(Rc::new(part));
                        }
                    }
                    after_embed = embed.is_some();
                    if let Some(target) = embed {
                        flush(&mut lines, &mut children);
                        let block = Block { lines: row..row + 1, kind: BlockKind::Embed(String::new()) };
                        let len = embed_at(&line.text[source - line.start..]).map_or(0, |(.., len)| len);
                        children.push(under(state.pressable(&block, source..source + len, gutter, vec![renderer.embed(&target)], None)));
                    }
                }
            }
            None => lines.push(Rc::new(line)),
        }
        row = if state.folds.contains(&row) { state.fold_end(row) } else { row + 1 };
    }
    flush(&mut lines, &mut children);
    state.shared.keep(line_count, renderer.slot.get());

    let buttons = state.shared.buttons.clone();
    let on_mouse_down = pressed.clone();
    // The handles of the rows of a table are outside the text.
    let margin = div().absolute().left(px(-24.)).w(px(24.)).top_0().bottom_0().on_mouse_down(MouseButton::Left, move |event, window, cx| {
        let on_button = buttons.borrow().iter().any(|(bounds, _)| bounds.contains(&event.position));
        if on_button {
            pressed(event, window, cx);
        }
    });
    div()
        .id(("markdown-editor-surface", editor_id))
        .flex()
        .flex_col()
        .flex_shrink_0()
        .cursor(CursorStyle::IBeam)
        .on_mouse_down(MouseButton::Left, move |event, window, cx| on_mouse_down(event, window, cx))
        .children(children)
        .child(placed)
        .child(margin)
        .into_any_element()
}

#[cfg(test)]
mod search_navigation_tests {
    use super::*;

    #[test]
    fn what_a_jump_lights_up_moves_with_the_text() {
        let mut editor = MarkdownEditorState::new("uno\ndos\ntres");
        editor.light_lines(1..2);
        let lit = |editor: &MarkdownEditorState| editor.doc.lit.clone().map(|lit| editor.doc.text()[lit].to_owned());
        editor.doc.insert_text("zz");
        assert_eq!(lit(&editor).as_deref(), Some("dos"));
        assert!(editor.doc.undo());
        assert_eq!((lit(&editor).as_deref(), editor.doc.lit.clone()), (Some("dos"), Some(4..7)));
        editor.doc.set_cursor_char(5, false);
        editor.doc.insert_text("-");
        assert_eq!(lit(&editor).as_deref(), Some("d-os"));
        editor.put_out();
        assert_eq!(lit(&editor), None);
    }

    #[test]
    fn reveal_indexed_line_moves_caret_and_queues_exact_row_once() {
        let mut editor = MarkdownEditorState::new("# Title\r\nsecond\rthird\u{2028}fourth");
        assert!(editor.reveal_line(3));
        assert_eq!(editor.doc.cursor_line_col().line, 3);
        assert_eq!(editor.doc.line_text(3), "fourth");
        assert_eq!(editor.shared.reveal.take(), Some(3));
        assert_eq!(editor.shared.reveal.take(), None);
        assert!(!editor.reveal_line(4));
        assert_eq!(editor.doc.cursor_line_col().line, 3);
        assert_eq!(editor.shared.reveal.take(), None);
    }

    #[test]
    fn tables_grow_and_stay_aligned() {
        let mut editor = MarkdownEditorState::new("x\n\n| a | b |\n|:-:|---|\n| 1 | dos |\n\nfin\n");
        let table = |editor: &MarkdownEditorState| editor.doc.text().lines().filter(|line| line.starts_with('|')).map(str::to_owned).collect::<Vec<_>>();
        editor.doc.set_cursor_line_byte(4, 9, false);
        editor.edit_table(|table, place| {
            table.add_row();
            *place = (2, 0);
        });
        let grown = ["|  a  | b   |", "| :-: | --- |", "|  1  | dos |", "|     |     |"];
        assert_eq!(table(&editor), grown);
        assert_eq!(editor.table_caret(), Some((2..6, 2, 0)));
        editor.edit_table(|_, _| {});
        assert_eq!(table(&editor), grown);
        editor.doc.insert_text("z");
        editor.edit_table(|_, _| {});
        assert_eq!(table(&editor)[3], "|  z  |     |");
        assert!(editor.grow_table(2, true));
        assert_eq!(table(&editor)[0], "|  a  | b   |     |");
        assert_eq!(editor.table_caret(), Some((2..6, 0, 2)));
        assert!(editor.doc.undo());
        assert_eq!(table(&editor)[0], "|  a  | b   |");
    }

    #[test]
    fn every_cursor_edits_as_one() {
        let with = |cursors: &[(usize, usize)]| {
            let mut state = MarkdownEditorState::new("uno dos\ntres cuatro\n- a\n- b");
            state.doc.set_cursor_char(cursors[0].0, false);
            state.doc.set_cursor_char(cursors[0].1, true);
            cursors[1..].iter().for_each(|(anchor, head)| state.doc.add_selection(*anchor, *head));
            state
        };
        let mut state = with(&[(3, 3), (12, 12)]);
        state.each(false, |state| state.doc.insert_typed("x"));
        assert_eq!((state.doc.text().as_str(), state.doc.selections()), ("unox dos\ntresx cuatro\n- a\n- b", vec![(4, 4), (14, 14)]));
        state.doc.undo();
        assert_eq!((state.doc.text().as_str(), state.doc.selections()), ("uno dos\ntres cuatro\n- a\n- b", vec![(3, 3), (12, 12)]));
        state.each(false, |state| state.doc.backspace(false));
        assert_eq!((state.doc.text().as_str(), state.doc.selections()), ("un dos\ntre cuatro\n- a\n- b", vec![(2, 2), (10, 10)]));

        // The formats of two words, and two carets that end in the same place.
        let mut state = with(&[(0, 3), (12, 8)]);
        state.run(EditCommand::Toggle(crate::Inline::Bold), 0, true);
        assert!(state.doc.text().starts_with("**uno** dos\n**tres** cuatro"), "{}", state.doc.text());
        let mut state = with(&[(1, 1), (3, 3)]);
        state.each(false, |state| state.doc.move_line_start(false));
        assert_eq!(state.doc.selections(), [(0, 0)]);

        // Lines are cut once, although two carets are in them.
        let mut state = with(&[(1, 1), (3, 3), (9, 9)]);
        assert_eq!(state.copied(), ("uno dos\ntres cuatro".into(), false));
        state.delete_lines(0);
        assert_eq!(state.doc.text(), "- a\n- b");

        // Past the end of a shorter line the command goes on counting.
        let mut state = MarkdownEditorState::new("uno dos\n\ntres");
        state.doc.set_cursor_char(4, false);
        state.add_cursor(true);
        assert_eq!(state.doc.selections(), [(4, 4), (12, 12)]);
        assert!(state.doc.drop_selection(4) && !state.doc.drop_selection(12));
    }

    #[test]
    fn typing_is_undone_together() {
        let mut state = MarkdownEditorState::new("");
        for (key, typed) in [("a", true), ("b", true), ("\n", false), ("c", true)] {
            state.doc.start_typing(typed);
            state.doc.insert_text(key);
            state.doc.end_typing(true);
        }
        state.doc.undo();
        assert_eq!(state.doc.text(), "ab");
        state.doc.undo();
        assert_eq!(state.doc.text(), "");
    }

    #[test]
    fn folds_hide_sections_and_children_and_follow_their_lines() {
        let mut editor = MarkdownEditorState::new("# A\nx\n## B\ny\n# C\n- a\n\t- b\n\n\t- c\n- d");
        let foldable: Vec<_> = (0..10).filter(|line| editor.is_foldable(*line)).collect();
        assert_eq!(foldable, [0, 2, 4, 5]);
        assert_eq!((editor.fold_end(0), editor.fold_end(2), editor.fold_end(5)), (4, 4, 9));
        editor.toggle_fold(5);
        editor.doc.goto_line(0);
        editor.doc.insert_text("z\n");
        editor.ensure_syntax_up_to_date();
        assert_eq!(editor.folds.iter().copied().collect::<Vec<_>>(), [6]);
        editor.reveal_line(8);
        assert!(editor.folds.is_empty());
    }

}

fn link_tip(text: &str, marks: &[Mark], link: &LineLink) -> Option<String> {
    let written = &text[link.range.clone()];
    match &link.target {
        LinkTarget::Url(url) => {
            let hidden = |at: usize| marks.iter().any(|mark| mark.range.contains(&at));
            let read: String = written.char_indices().filter(|(at, _)| !hidden(link.range.start + at)).map(|(_, char)| char).collect();
            (read != *url).then(|| url.clone())
        }
        LinkTarget::Note(target) if written.starts_with("[[") && written.contains('|') => {
            Some(target.strip_prefix('#').unwrap_or(target).replace('#', " > "))
        }
        _ => None,
    }
}

#[cfg(test)]
mod knowledge_tests {
    use super::*;

    #[test]
    fn links_that_read_as_something_else_tell_where_they_lead() {
        let text = "[a.com](https://a.com) [https://a.com](https://a.com) <https://b.com> [[Beta]] [[Beta#^b|z]] [[#Aqui|sec]] [x](Beta.md)";
        let syntax = super::analyze_markdown(text);
        let tips: Vec<_> = syntax.line_links[0].iter().map(|link| super::link_tip(text, &syntax.line_marks[0], link)).collect();
        let some = |text: &str| Some(text.to_owned());
        assert_eq!(tips, [some("https://a.com"), None, None, None, None, some("Beta > ^b"), some("Aqui")]);
    }

    #[test]
    fn properties_and_links_use_the_normalized_document_offsets() {
        let state = MarkdownEditorState::new("---\r\nñ: true\r\n---\r\n🦀 [[nota]]");
        let text = state.doc.text();
        let span = state.frontmatter.as_ref().unwrap().span.clone();
        assert_eq!(&text[span.end..], "🦀 [[nota]]");
        assert_eq!(&text[state.wikilinks[0].range.clone()], "[[nota]]");
    }

    #[test]
    fn body_selection_and_word_deletion_preserve_hidden_frontmatter() {
        let mut doc = EditorDocument::from_str("---\nkey: true\n---\n word");
        let body = doc.first_char_after_lines(3);
        doc.select_all();
        doc.clamp_to_body(body);
        assert_eq!(doc.selected_text(), " word");
        doc.set_cursor_char(body + 1, false);
        doc.backspace_to(true, body);
        assert_eq!(doc.text(), "---\nkey: true\n---\nword");
    }
}

#[cfg(test)]
mod target_tests {
    #[test]
    fn a_formula_is_selected_without_its_marks() {
        let inside = |text: &str| text[super::formula_inside(text)].to_owned();
        assert_eq!(["$$a+b$$", "$$\n\na\n+c\n\n$$", "$$\n$$", "$$\na"].map(inside), ["a+b", "\na\n+c\n", "", ""]);
    }

    #[test]
    fn whole_lines_are_deleted_and_the_caret_goes_under_them() {
        let after = |text: &str, from: usize, to: usize| {
            let mut state = super::MarkdownEditorState::new(text);
            state.doc.set_cursor_char(from, false);
            state.doc.set_cursor_char(to, true);
            state.delete_lines(0);
            (state.doc.text(), state.doc.head())
        };
        assert_eq!(after("uno\ndos\ntres", 5, 5), ("uno\ntres".to_owned(), 5));
        assert_eq!(after("uno\ndos\ntres", 9, 9), ("uno\ndos".to_owned(), 7));
        assert_eq!(after("uno\ndos\ntres", 1, 5), ("tres".to_owned(), 1));
        assert_eq!(after("uno", 1, 1), (String::new(), 0));
    }

    #[test]
    fn what_counts_as_an_address() {
        for (text, expected) in [("https://x.com", true), ("mailto:a@b.co", true), ("www.a.com", false), ("https://x.com y", false), (" https://x.com", false)] {
            assert_eq!(super::is_address(text), expected, "{text}");
        }
    }

    #[test]
    fn the_link_at_the_caret_is_found_in_any_line() {
        let mut state = super::MarkdownEditorState::new("uno\n\n[[Beta|hola]] y [web](https://a.b)\n");
        state.ensure_syntax_up_to_date();
        state.doc.set_cursor_line_byte(2, 9, false);
        assert_eq!(state.link_at_caret(), Some(super::LinkTarget::Note("Beta".into())));
        state.select_link_target((2, 9));
        assert_eq!(state.doc.selected_text(), "Beta|hola");
        state.doc.set_cursor_line_byte(2, 15, false);
        assert_eq!(state.link_at_caret(), None);
    }

    #[test]
    fn the_target_of_each_kind_of_link() {
        let target = |line: &str, link: std::ops::Range<usize>| line[super::target_in(line, link)].to_owned();
        assert_eq!(target("a [[Beta|hola]] b", 2..15), "Beta|hola");
        assert_eq!(target("[web](https://a.b) c", 0..18), "https://a.b");
        assert_eq!(target("x #etiq", 2..7), "etiq");
        assert_eq!(target("https://a.b", 0..11), "https://a.b");
    }
}
