//! The commands that change the text of a note (Fase 3 spec, §6), as functions of the text and the selection.

use std::ops::Range;

use crate::options::options;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Inline {
    Bold,
    Italic,
    Strikethrough,
    Highlight,
    /// A highlight that starts with the circle of its color.
    HighlightColor(char),
    Code,
    Comment,
    Math,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditCommand {
    Toggle(Inline),
    ClearFormatting,
    BulletList,
    NumberedList,
    ChecklistStatus,
    CycleList,
    Blockquote,
    /// 0 takes the heading away.
    Heading(u8),
    Indent,
    Unindent,
    SwapLineUp,
    SwapLineDown,
    DeleteParagraph,
    InsertLink,
    InsertWikilink,
    InsertEmbed,
    InsertTag,
    InsertCallout,
    InsertCodeBlock,
    InsertMathBlock,
    InsertRule,
    InsertTable,
    InsertFootnote,
    Table(TableCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableCommand {
    ColumnBefore,
    ColumnAfter,
    ColumnLeft,
    ColumnRight,
    ColumnCopy,
    ColumnDelete,
    AlignLeft,
    AlignCenter,
    AlignRight,
    RowBefore,
    RowAfter,
    RowUp,
    RowDown,
    RowCopy,
    RowDelete,
    SortUp,
    SortDown,
}

const TAB: usize = 4;

/// The start of a line: quotes and space, then the marker of its list and its checkbox.
#[derive(Debug, Default)]
struct Head {
    lead: usize,
    /// Columns before the marker.
    indent: usize,
    marker: Range<usize>,
    number: Option<u64>,
    /// The checkbox with the space after it, and what it holds.
    task: Option<(Range<usize>, char)>,
}

impl Head {
    fn of(line: &str) -> Self {
        let lead = line.len() - line.trim_start_matches([' ', '\t', '>']).len();
        let indent = line[..lead].chars().map(|c| if c == '\t' { TAB } else { 1 }).sum();
        let rest = &line[lead..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let sign = &rest[digits..];
        let marked = if digits == 0 { sign.starts_with(['-', '*', '+']) } else { sign.starts_with(['.', ')']) };
        let marker = if marked && sign[1..].starts_with(' ') { lead..lead + digits + 2 } else { lead..lead };
        let number = (!marker.is_empty()).then(|| rest[..digits].parse().ok()).flatten();
        let task = (!marker.is_empty())
            .then(|| {
                let mut chars = line[marker.end..].strip_prefix('[')?.chars();
                let state = chars.next()?;
                let len = 3 + state.len_utf8();
                chars.as_str().starts_with("] ").then_some((marker.end..marker.end + len, state))
            })
            .flatten();
        Self { lead, indent, marker, number, task }
    }

    fn is_item(&self) -> bool {
        !self.marker.is_empty()
    }

    /// Where the text of the item starts.
    fn end(&self) -> usize {
        self.task.as_ref().map_or(self.marker.end, |(task, _)| task.end)
    }
}

/// Text with a selection, changed in place.
struct Edit {
    text: String,
    selection: Range<usize>,
}

impl Edit {
    /// Replaces a range and moves the selection: text put at its start goes before it, at its end after it.
    fn replace(&mut self, range: Range<usize>, with: &str) {
        if self.text[range.clone()] == *with {
            return;
        }
        let empty = self.selection.is_empty();
        let map = |at: usize, end: bool| {
            if at < range.start || (at == range.start && (end || !range.is_empty())) {
                at
            } else if at >= range.end {
                at - range.len() + with.len()
            } else {
                range.start + with.len()
            }
        };
        self.selection = map(self.selection.start, false)..map(self.selection.end, !empty);
        self.text.replace_range(range, with);
    }

    fn insert(&mut self, at: usize, text: &str) {
        self.replace(at..at, text);
    }

    fn caret(&mut self, at: usize) {
        self.selection = at..at;
    }

    /// Start and end of a line.
    fn line(&self, row: usize) -> Range<usize> {
        let start = self.text.split_inclusive('\n').take(row).map(str::len).sum();
        start..self.text[start..].find('\n').map_or(self.text.len(), |at| start + at)
    }

    fn row_of(&self, at: usize) -> usize {
        self.text[..at].matches('\n').count()
    }

    fn rows(&self) -> Range<usize> {
        self.row_of(self.selection.start)..self.row_of(self.selection.end) + 1
    }

    /// The selected rows without the empty ones, unless it is the only one.
    fn filled_rows(&self) -> Vec<usize> {
        let rows = self.rows();
        let one = rows.len() == 1;
        rows.filter(|row| one || !self.text[self.line(*row)].trim().is_empty()).collect()
    }

    fn head(&self, row: usize) -> Head {
        Head::of(&self.text[self.line(row)])
    }

    /// Replaces bytes of a row.
    fn replace_in(&mut self, row: usize, range: Range<usize>, with: &str) {
        let start = self.line(row).start;
        self.replace(start + range.start..start + range.end, with);
    }

    /// Selected whole lines, from the start of the first to the end of the last.
    fn block(&self) -> Range<usize> {
        let rows = self.rows();
        self.line(rows.start).start..self.line(rows.end - 1).end
    }
}

/// Numbers again the items from `first` on, up to the end of their list. `start` is for one that opens a list.
fn renumber(edit: &mut Edit, first: usize, last: usize, start: u64) {
    let count = edit.text.matches('\n').count() + 1;
    let inside = |edit: &Edit, row: usize| {
        let line = &edit.text[edit.line(row)];
        line.trim().is_empty() || line.starts_with([' ', '\t']) || Head::of(line).is_item()
    };
    let mut row = first;
    while row > 0 && inside(edit, row - 1) {
        row -= 1;
    }
    let mut levels: Vec<(usize, Option<u64>)> = Vec::new();
    while row < count && (row <= last || inside(edit, row)) {
        let head = edit.head(row);
        if head.is_item() {
            levels.retain(|(indent, _)| *indent <= head.indent);
            let before = levels.last().filter(|(indent, _)| *indent == head.indent).and_then(|(_, number)| *number);
            let number = head.number.map(|own| match before {
                _ if row < first => own,
                Some(before) => before + 1,
                None if row <= last => start,
                None => own,
            });
            if let (Some(new), Some(old)) = (number, head.number)
                && new != old
            {
                edit.replace_in(row, head.marker.start..head.marker.end - 2, &new.to_string());
            }
            levels.retain(|(indent, _)| *indent < head.indent);
            levels.push((head.indent, number));
        }
        row += 1;
    }
}

/// Pairs of a marker in `text`, each with the ranges to take away.
fn pairs(text: &str, sign: char, len: usize) -> Vec<(Range<usize>, Range<usize>)> {
    let fits = |run: usize| match (sign, len) {
        ('*' | '_', 1) => run == 1 || run == 3,
        ('*' | '_', _) => run == 2 || run == 3,
        _ => run == len,
    };
    let mut runs = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find(sign) {
        let start = at + found;
        at = start + text[start..].chars().take_while(|c| *c == sign).count() * sign.len_utf8();
        if fits((at - start) / sign.len_utf8()) {
            runs.push(start..at);
        }
    }
    // The signs next to the text are the ones that go.
    runs.chunks_exact(2).map(|pair| (pair[0].end - len..pair[0].end, pair[1].start..pair[1].start + len)).collect()
}

/// The circle that a highlight can start with.
pub(crate) fn circle(text: &str) -> Option<char> {
    text.chars().next().filter(|c| "🔴🟠🟡🟢🔵🟣".contains(*c))
}

fn toggle_inline(edit: &mut Edit, inline: Inline) {
    let (signs, color): (&[&str], _) = match inline {
        Inline::Bold => (&["**", "__"], None),
        Inline::Italic => (&["*", "_"], None),
        Inline::Strikethrough => (&["~~"], None),
        Inline::Highlight => (&["=="], None),
        Inline::HighlightColor(color) => (&["=="], Some(color)),
        Inline::Code => (&["`"], None),
        Inline::Comment => (&["%%"], None),
        Inline::Math => (&["$"], None),
    };
    let whole = inline == Inline::Comment;
    let found = |edit: &Edit, part: &Range<usize>| {
        let scope = if whole { 0..edit.text.len() } else { edit.line(edit.row_of(part.start)) };
        let shift = |range: Range<usize>| scope.start + range.start..scope.start + range.end;
        signs
            .iter()
            .flat_map(|sign| pairs(&edit.text[scope.clone()], sign.chars().next().unwrap(), sign.len()))
            .map(|(open, close)| (shift(open), shift(close)))
            .collect::<Vec<_>>()
    };
    // What to wrap: the word at the caret, or the text of each selected line.
    let caret = edit.selection.is_empty();
    let mut parts = Vec::new();
    if caret {
        let word = |c: &char| c.is_alphanumeric() || *c == '_';
        let at = edit.selection.start;
        let before: usize = edit.text[..at].chars().rev().take_while(word).map(char::len_utf8).sum();
        let after: usize = edit.text[at..].chars().take_while(word).map(char::len_utf8).sum();
        parts.push(at - before..at + after);
    } else {
        let selection = edit.selection.clone();
        for row in edit.rows() {
            let line = edit.line(row);
            let body = line.start + block_prefix(&edit.text[line.clone()]);
            let part = if whole { selection.clone() } else { selection.start.max(body)..selection.end.min(line.end) };
            if part.start < part.end {
                let text = &edit.text[part.clone()];
                let start = part.start + text.len() - text.trim_start().len();
                parts.push(start..start + text.trim().len());
            }
            if whole {
                break;
            }
        }
        parts.retain(|part| !part.is_empty());
    }
    let holding = |edit: &Edit, part: &Range<usize>| {
        found(edit, part).into_iter().find(|(open, close)| open.start <= part.start && part.end <= close.end)
    };
    if !parts.is_empty() && parts.iter().all(|part| holding(edit, part).is_some()) {
        for part in parts.iter().rev() {
            let Some((open, close)) = holding(edit, part) else { continue };
            let old = circle(&edit.text[open.end..]).filter(|_| signs == ["=="]);
            let circle = open.end..open.end + old.map_or(0, char::len_utf8);
            if let Some(color) = color.filter(|color| old != Some(*color)) {
                edit.replace(circle, &color.to_string());
                continue;
            }
            edit.replace(close, "");
            edit.replace(open.start..circle.end, "");
        }
        return;
    }
    let sign = signs[0];
    let open = format!("{sign}{}", color.map(String::from).unwrap_or_default());
    if let [part] = &parts[..] {
        if part.is_empty() {
            edit.insert(part.start, &format!("{open}{sign}"));
            return edit.caret(part.start + open.len());
        }
        // The space around the selection stays out of it. A comment selects what it hides.
        let trimmed = part.start > edit.selection.start || part.end < edit.selection.end;
        if whole || (!caret && trimmed && block_prefix(&edit.text[edit.line(edit.row_of(part.start))]) == 0) {
            edit.selection = part.clone();
        }
    }
    for part in parts.iter().rev() {
        let inner = found(edit, part);
        edit.insert(part.end, sign);
        for (from, to) in inner.into_iter().rev().filter(|(from, to)| from.start >= part.start && to.end <= part.end) {
            edit.replace(to, "");
            edit.replace(from, "");
        }
        edit.insert(part.start, &open);
    }
}

/// Bytes of the quotes, the list marker and the heading marks of a line.
fn block_prefix(line: &str) -> usize {
    let start = Head::of(line).end();
    start + heading_len(&line[start..])
}

fn heading_len(text: &str) -> usize {
    let marks = text.bytes().take_while(|byte| *byte == b'#').count();
    let rest = &text[marks..];
    let space = rest.len() - rest.trim_start_matches(' ').len();
    if (1..=6).contains(&marks) && (space > 0 || rest.is_empty()) { marks + space } else { 0 }
}

fn clear_formatting(edit: &mut Edit) {
    if edit.selection.is_empty() {
        return;
    }
    for row in edit.rows().rev() {
        let line = edit.line(row);
        let prefix = line.start..line.start + block_prefix(&edit.text[line.clone()]);
        let part = edit.selection.start.max(prefix.end)..edit.selection.end.min(line.end);
        if part.start < part.end {
            let mut text = edit.text[part.clone()].to_owned();
            for (sign, len) in [('*', 2), ('*', 1), ('_', 2), ('_', 1), ('~', 2), ('=', 2), ('%', 2), ('`', 1), ('$', 1)] {
                for (open, close) in pairs(&text, sign, len).into_iter().rev() {
                    text.replace_range(close, "");
                    text.replace_range(open, "");
                }
            }
            // As in the original, the address of a link stays next to its text.
            let mut from = 0;
            while let Some(middle) = text[from..].find("](").map(|at| from + at) {
                from = middle + 2;
                if let (Some(open), Some(close)) = (text[..middle].rfind('['), text[middle..].find(')')) {
                    text.replace_range(middle + close..middle + close + 1, "");
                    text.replace_range(middle..middle + 2, "");
                    text.replace_range(open..open + 1, "");
                    from = middle;
                }
            }
            edit.replace(part, &text);
        }
        if edit.selection.start <= prefix.start && !prefix.is_empty() {
            edit.replace(prefix, "");
        }
    }
}

fn toggle_list(edit: &mut Edit, numbered: bool) {
    let rows = edit.filled_rows();
    let same = |head: &Head| head.is_item() && head.number.is_some() == numbered && head.task.is_none();
    let remove = rows.iter().all(|row| same(&edit.head(*row)));
    for row in &rows {
        let head = edit.head(*row);
        let marker = head.marker.start..head.end();
        match (remove, same(&head)) {
            (true, _) => edit.replace_in(*row, marker, ""),
            (false, true) => {}
            _ => edit.replace_in(*row, marker, if numbered { "1. " } else { "- " }),
        }
    }
    if let (true, false, [first, .., last] | [first @ last]) = (numbered, remove, &rows[..]) {
        renumber(edit, *first, *last, 1);
    }
}

fn toggle_tasks(edit: &mut Edit, cycle: bool) {
    let rows = edit.filled_rows();
    let heads: Vec<Head> = rows.iter().map(|row| edit.head(*row)).collect();
    if cycle && heads.iter().all(|head| !head.is_item()) {
        return toggle_list(edit, false);
    }
    let tasks = heads.iter().all(|head| head.task.is_some());
    let done = heads.iter().all(|head| head.task.as_ref().is_some_and(|(_, state)| *state != ' '));
    for (row, head) in rows.iter().zip(heads) {
        match head.task {
            Some((task, _)) if tasks && !(cycle && done) => edit.replace_in(*row, task, if done { "[ ] " } else { "[x] " }),
            Some((task, _)) => edit.replace_in(*row, task, ""),
            None if head.is_item() => edit.replace_in(*row, head.marker.end..head.marker.end, "[ ] "),
            None => edit.replace_in(*row, head.lead..head.lead, "- [ ] "),
        }
    }
}

fn toggle_quote(edit: &mut Edit) {
    let quoted = |edit: &Edit, row| edit.text[edit.line(row)].starts_with('>');
    let remove = edit.rows().all(|row| quoted(edit, row));
    for row in edit.rows() {
        if remove {
            let space = edit.text[edit.line(row)][1..].starts_with(' ');
            edit.replace_in(row, 0..1 + usize::from(space), "");
        } else if !quoted(edit, row) {
            edit.replace_in(row, 0..0, "> ");
        }
    }
}

fn set_heading(edit: &mut Edit, level: u8) {
    let marks = if level == 0 { String::new() } else { format!("{} ", "#".repeat(usize::from(level))) };
    for row in edit.filled_rows() {
        let line = &edit.text[edit.line(row)];
        let lead = line.len() - line.trim_start().len();
        let old = lead..lead + heading_len(&line[lead..]);
        edit.replace_in(row, old, &marks);
    }
}

fn shift(edit: &mut Edit, deeper: bool) {
    let mut rows = edit.filled_rows();
    let (Some(first), Some(last)) = (rows.first().copied(), rows.last().copied()) else { return };
    let head = edit.head(first);
    if deeper && head.is_item() {
        // An item can only go under one of its own level.
        let above = (0..first).rev().map(|row| (edit.text[edit.line(row)].trim().is_empty(), edit.head(row)));
        let above = above.take_while(|(empty, head)| *empty || head.is_item() || head.indent > 0).find(|(_, head)| head.is_item());
        if above.is_none_or(|(_, above)| above.indent < head.indent) {
            return;
        }
    }
    let own = edit.head(last);
    if own.is_item() {
        // What hangs from the last item goes with it.
        let count = edit.text.matches('\n').count() + 1;
        rows.extend((last + 1..count).take_while(|row| !edit.text[edit.line(*row)].trim().is_empty() && edit.head(*row).indent > own.indent));
    }
    for row in rows {
        let line = &edit.text[edit.line(row)];
        let quote = line.rfind("> ").filter(|at| *at < Head::of(line).lead).map_or(0, |at| at + 2);
        if deeper {
            let step = if options().use_tabs { "\t".to_owned() } else { " ".repeat(options().tab_size) };
            edit.replace_in(row, quote..quote, &step);
        } else {
            let rest = &line[quote..];
            let spaces = rest.bytes().take_while(|byte| *byte == b' ').count().min(options().tab_size);
            let len = if rest.starts_with('\t') { 1 } else { spaces };
            edit.replace_in(row, quote..quote + len, "");
        }
    }
    renumber(edit, first, last, 1);
}

fn swap_lines(edit: &mut Edit, down: bool) {
    let rows = edit.rows();
    let count = edit.text.matches('\n').count() + 1;
    if if down { rows.end == count } else { rows.start == 0 } {
        return;
    }
    let block = edit.block();
    let other = edit.line(if down { rows.end } else { rows.start - 1 });
    let (moved, line) = (edit.text[block.clone()].to_owned(), edit.text[other.clone()].to_owned());
    let inside = edit.selection.start - block.start..edit.selection.end - block.start;
    let start = if down { block.start + line.len() + 1 } else { other.start };
    let whole = block.start.min(other.start)..block.end.max(other.end);
    edit.text.replace_range(whole, &if down { format!("{line}\n{moved}") } else { format!("{moved}\n{line}") });
    edit.selection = start + inside.start..start + inside.end;
    let first = if down { rows.start } else { rows.start - 1 };
    let last = first + rows.len();
    let start = (first..=last).filter_map(|row| edit.head(row).number).min().unwrap_or(1);
    renumber(edit, first, last, start);
}

fn delete_paragraph(edit: &mut Edit) {
    let block = edit.block();
    let head = edit.selection.end;
    let column = edit.text[edit.line(edit.row_of(head)).start..head].chars().count();
    if block.end == edit.text.len() {
        let start = block.start.saturating_sub(1);
        edit.text.truncate(start);
        return edit.caret(start);
    }
    edit.text.replace_range(block.start..block.end + 1, "");
    let line = &edit.text[edit.line(edit.row_of(block.start))];
    let at = block.start + line.char_indices().nth(column).map_or(line.len(), |(at, _)| at);
    edit.caret(at);
}

/// Puts `before` and `after` around the selection; the caret goes between them, or after `middle` of `after`.
fn surround(edit: &mut Edit, before: &str, after: &str, middle: usize) {
    let selection = edit.selection.clone();
    edit.text.insert_str(selection.end, after);
    edit.text.insert_str(selection.start, before);
    edit.caret(selection.end + before.len() + if selection.is_empty() { 0 } else { middle });
}

fn fence(edit: &mut Edit, fence: &str) {
    let block = edit.block();
    edit.text.insert_str(block.end, &format!("\n{fence}"));
    edit.text.insert_str(block.start, &format!("{fence}\n"));
    let by = fence.len() + 1;
    edit.selection = edit.selection.start + by..edit.selection.end + by;
}

fn insert_callout(edit: &mut Edit) {
    let block = edit.block();
    let lines = edit.text[block.clone()].to_owned();
    let start = if lines.trim().is_empty() {
        edit.text.insert_str(block.start, "\n> [!NOTE] Title\n> Contents\n");
        block.start + 1
    } else {
        edit.text.replace_range(block.clone(), &format!("> [!NOTE]\n> {}", lines.replace('\n', "\n> ")));
        block.start
    };
    edit.selection = start + 4..start + 8;
}

fn insert_footnote(edit: &mut Edit) {
    let number = (1..).find(|number| !edit.text.contains(&format!("[^{number}]"))).unwrap_or(1);
    let at = edit.selection.start;
    let mark = format!("[^{number}]");
    let gap = if edit.text.ends_with('\n') { "\n" } else { "\n\n" };
    edit.text.push_str(&format!("{gap}{mark}: \n"));
    edit.text.insert_str(at, &mark);
    edit.caret(at + mark.len());
}

/// Runs a command; `None` when it does not change anything.
pub(crate) fn run(command: EditCommand, text: &str, selection: Range<usize>) -> Option<(String, Range<usize>)> {
    let mut edit = Edit { text: text.to_owned(), selection: selection.clone() };
    let at = selection.start;
    match command {
        EditCommand::Toggle(inline) => toggle_inline(&mut edit, inline),
        EditCommand::ClearFormatting => clear_formatting(&mut edit),
        EditCommand::BulletList => toggle_list(&mut edit, false),
        EditCommand::NumberedList => toggle_list(&mut edit, true),
        EditCommand::ChecklistStatus => toggle_tasks(&mut edit, false),
        EditCommand::CycleList => toggle_tasks(&mut edit, true),
        EditCommand::Blockquote => toggle_quote(&mut edit),
        EditCommand::Heading(level) => set_heading(&mut edit, level),
        EditCommand::Indent => shift(&mut edit, true),
        EditCommand::Unindent => shift(&mut edit, false),
        EditCommand::SwapLineUp => swap_lines(&mut edit, false),
        EditCommand::SwapLineDown => swap_lines(&mut edit, true),
        EditCommand::DeleteParagraph => delete_paragraph(&mut edit),
        EditCommand::InsertLink => surround(&mut edit, "[", "]()", 2),
        EditCommand::InsertWikilink => surround(&mut edit, "[[", "]]", 0),
        EditCommand::InsertEmbed => surround(&mut edit, "![[", "]]", 0),
        EditCommand::InsertTag => {
            edit.text.insert(at, '#');
            edit.caret(at + 1);
        }
        EditCommand::InsertCallout => insert_callout(&mut edit),
        EditCommand::InsertCodeBlock => fence(&mut edit, "```"),
        EditCommand::InsertMathBlock => fence(&mut edit, "$$"),
        EditCommand::InsertRule => {
            let rule = if at == edit.line(edit.row_of(at)).start { "\n---\n" } else { "\n\n---\n" };
            edit.text.replace_range(selection.clone(), rule);
            edit.caret(at + rule.len());
        }
        EditCommand::InsertTable => {
            let line = edit.line(edit.row_of(selection.end));
            let gap = if line.is_empty() { "\n" } else { "\n\n" };
            edit.text.insert_str(line.end, &format!("{gap}|     |     |\n| --- | --- |\n|     |     |\n"));
            edit.caret(line.end + gap.len() + 1);
        }
        EditCommand::InsertFootnote => insert_footnote(&mut edit),
        EditCommand::Table(_) => {}
    }
    (edit.text != text || edit.selection != selection).then_some((edit.text, edit.selection))
}

/// Space as wide as the quotes and markers of a line, keeping its tabs.
pub(crate) fn text_column(line: &str) -> String {
    line[..Head::of(line).marker.end].chars().map(|c| if c == '\t' { c } else { ' ' }).collect()
}

/// Numbers again the list of a row that was just added.
pub(crate) fn renumber_after(text: &str, caret: usize) -> Option<(String, Range<usize>)> {
    let mut edit = Edit { text: text.to_owned(), selection: caret..caret };
    let row = edit.row_of(caret);
    edit.head(row).number?;
    renumber(&mut edit, row, row, 1);
    (edit.text != text).then_some((edit.text, edit.selection))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(name: &str) -> Option<EditCommand> {
        use EditCommand::*;
        Some(match name {
            "toggle-bold" => Toggle(Inline::Bold),
            "toggle-italics" => Toggle(Inline::Italic),
            "toggle-strikethrough" => Toggle(Inline::Strikethrough),
            "toggle-highlight" => Toggle(Inline::Highlight),
            "toggle-highlight-blue" => Toggle(Inline::HighlightColor('🔵')),
            "toggle-code" => Toggle(Inline::Code),
            "toggle-comments" => Toggle(Inline::Comment),
            "toggle-inline-math" => Toggle(Inline::Math),
            "clear-formatting" => ClearFormatting,
            "toggle-bullet-list" => BulletList,
            "toggle-numbered-list" => NumberedList,
            "toggle-checklist-status" => ChecklistStatus,
            "cycle-list-checklist" => CycleList,
            "toggle-blockquote" => Blockquote,
            "indent-list" => Indent,
            "unindent-list" => Unindent,
            "swap-line-up" => SwapLineUp,
            "swap-line-down" => SwapLineDown,
            "delete-paragraph" => DeleteParagraph,
            "insert-link" => InsertLink,
            "insert-wikilink" => InsertWikilink,
            "insert-embed" => InsertEmbed,
            "insert-tag" => InsertTag,
            "insert-callout" => InsertCallout,
            "insert-codeblock" => InsertCodeBlock,
            "insert-mathblock" => InsertMathBlock,
            "insert-horizontal-rule" => InsertRule,
            "insert-table" => InsertTable,
            "insert-footnote" => InsertFootnote,
            _ => Heading(name.strip_prefix("set-heading-")?.parse().ok()?),
        })
    }

    /// `‹›` hold the selection, `¦` is the caret.
    fn read(marked: &str) -> (String, Range<usize>) {
        let start = marked.find(['‹', '¦']).unwrap();
        let text = marked.replace(['‹', '¦'], "");
        let end = text.find('›').unwrap_or(start);
        (text.replace('›', ""), start..end)
    }

    fn mark((text, selection): (String, Range<usize>)) -> String {
        if selection.is_empty() {
            return format!("{}¦{}", &text[..selection.start], &text[selection.start..]);
        }
        format!("{}‹{}›{}", &text[..selection.start], &text[selection.clone()], &text[selection.end..])
    }

    #[test]
    fn commands_do_what_was_measured_in_the_original() {
        let mut wrong = Vec::new();
        for case in include_str!("commands.tsv").lines() {
            let case = case.replace("\\n", "\n").replace("\\t", "\u{1}");
            let [name, before, after] = case.split('\t').collect::<Vec<_>>()[..] else { panic!("{case:?}") };
            let (before, after) = (before.replace('\u{1}', "\t"), after.replace('\u{1}', "\t"));
            let (text, selection) = read(&before);
            let got = mark(run(command(name).expect(name), &text, selection.clone()).unwrap_or((text, selection)));
            if got != after {
                wrong.push(format!("{name}: {before:?}\n  want {after:?}\n  got  {got:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
