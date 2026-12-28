//! Motor de buffer de texto basado en Rope (`ropey::Rope`), inspirado en el núcleo
//! de texto de Zed (`crates/rope` + `crates/text`).
//!
//! Maneja cursor, selección, navegación por palabras/líneas, Undo/Redo, continuación
//! de listas Markdown y estadísticas en tiempo real sin depender de la capa de UI.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use ropey::Rope;

use crate::commands::{self, EditCommand};
use crate::options::options;

const MAX_UNDO_HISTORY: usize = 200;

#[derive(Debug, Clone)]
struct EditSnapshot {
    text: String,
    anchor: usize,
    head: usize,
    others: Vec<(usize, usize)>,
}

/// Edits of one letter go together when they are this close, as long as the caret stays.
const TYPING: Duration = Duration::from_millis(500);

/// Posición línea/columna (ambas basadas en 0; `col_byte` en bytes UTF-8 dentro de la línea).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineCol {
    pub line: usize,
    pub col_byte: usize,
    pub col_char: usize,
}

/// Documento editable respaldado por un B-tree Rope.
#[derive(Debug, Clone)]
pub struct EditorDocument {
    rope: Rope,
    /// Extremo fijo de la selección (índice de carácter Unicode en el rope).
    anchor: usize,
    /// Extremo activo / cursor de la selección (índice de carácter Unicode en el rope).
    head: usize,
    /// The selections besides that one, as (anchor, head).
    others: Vec<(usize, usize)>,
    /// All of them are being edited, as one edit; the state before it until something changes.
    several: bool,
    held: Option<EditSnapshot>,
    /// What a jump left lit up, in characters.
    pub(crate) lit: Option<std::ops::Range<usize>>,
    /// What is typed now is undone with what was typed before it.
    joins: bool,
    /// When the last key edited, and the revision and selections it left.
    typed: Option<(Instant, u64, Vec<(usize, usize)>)>,
    /// Columna visual preferida al mover el cursor arriba/abajo.
    preferred_col: Option<usize>,
    undo_stack: Vec<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
    /// Never the same in two documents, so one that takes the place of another is told apart.
    revision: u64,
    saved_revision: u64,
}

/// Where the revisions of the next document start.
static NEXT_DOCUMENT: AtomicU64 = AtomicU64::new(0);

impl Default for EditorDocument {
    fn default() -> Self {
        Self::from_str("")
    }
}

impl EditorDocument {
    pub fn from_str(content: &str) -> Self {
        let normalized = normalize_line_endings(content);
        let revision = NEXT_DOCUMENT.fetch_add(1 << 32, Ordering::Relaxed);
        Self {
            rope: Rope::from_str(&normalized),
            anchor: 0,
            head: 0,
            others: Vec::new(),
            several: false,
            held: None,
            lit: None,
            joins: false,
            typed: None,
            preferred_col: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            revision,
            saved_revision: revision,
        }
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines().max(1)
    }

    pub fn first_char_after_lines(&self, lines: usize) -> usize {
        self.rope.line_to_char(lines.min(self.rope.len_lines()))
    }

    pub fn clamp_to_body(&mut self, start: usize) {
        if self.anchor < start || self.head < start {
            self.anchor = self.anchor.max(start);
            self.head = self.head.max(start);
            self.preferred_col = None;
        }
        if self.others.iter().any(|(anchor, head)| *anchor.min(head) < start) {
            self.others.iter_mut().for_each(|(anchor, head)| (*anchor, *head) = ((*anchor).max(start), (*head).max(start)));
            self.merge();
        }
    }

    /// Every selection as (anchor, head), in order.
    pub fn selections(&self) -> Vec<(usize, usize)> {
        let mut all = self.others.clone();
        all.push((self.anchor, self.head));
        all.sort_by_key(|(anchor, head)| (*anchor.min(head), *anchor.max(head)));
        all
    }

    pub fn has_several(&self) -> bool {
        !self.others.is_empty()
    }

    /// Leaves only the last selection made.
    pub fn single(&mut self) {
        if !self.several {
            self.others.clear();
        }
    }

    /// A new main selection; the ones there were stay.
    pub fn add_selection(&mut self, anchor: usize, head: usize) {
        self.others.push((self.anchor, self.head));
        (self.anchor, self.head) = (anchor, head);
        self.preferred_col = None;
        self.merge();
    }

    /// Takes away the selection around a character, if there are more.
    pub(crate) fn drop_selection(&mut self, at: usize) -> bool {
        let around = |(anchor, head): &(usize, usize)| (*anchor.min(head)..=*anchor.max(head)).contains(&at);
        if self.others.is_empty() {
            return false;
        }
        if around(&(self.anchor, self.head)) {
            self.others = self.selections().into_iter().filter(|part| *part != (self.anchor, self.head)).collect();
            (self.anchor, self.head) = self.others.remove(0);
            return true;
        }
        let before = self.others.len();
        self.others.retain(|part| !around(part));
        self.others.len() < before
    }

    /// Joins the selections that touch.
    fn merge(&mut self) {
        let main = (self.anchor, self.head);
        let mut out: Vec<((usize, usize), bool)> = Vec::new();
        for part in self.selections() {
            let (from, to) = (part.0.min(part.1), part.0.max(part.1));
            let is_main = part == main;
            if let Some((last, last_main)) = out.last_mut() {
                let (start, end) = (last.0.min(last.1), last.0.max(last.1));
                if from < end || (from == end && (from == to || start == end)) {
                    let back = if is_main && from < to || start == end { part.0 > part.1 } else { last.0 > last.1 };
                    let end = end.max(to);
                    *last = if back { (end, start) } else { (start, end) };
                    *last_main |= is_main;
                    continue;
                }
            }
            out.push((part, is_main));
        }
        if let Some(at) = out.iter().position(|(_, main)| *main) {
            (self.anchor, self.head) = out.remove(at).0;
        }
        self.others = out.into_iter().map(|(part, _)| part).collect();
    }

    /// Starts an edit of every selection and says how many there are; `take` makes each one the main one in turn.
    pub(crate) fn hold(&mut self) -> usize {
        self.held = Some(self.snapshot());
        let all = self.selections();
        let main = all.iter().position(|part| *part == (self.anchor, self.head)).unwrap_or(0);
        self.others = all;
        self.others.push((main, 0));
        self.several = true;
        self.others.len() - 1
    }

    pub(crate) fn take(&mut self, at: usize) {
        (self.anchor, self.head) = self.others[at];
        self.preferred_col = None;
    }

    pub(crate) fn put(&mut self, at: usize) {
        self.others[at] = (self.anchor, self.head);
    }

    pub(crate) fn release(&mut self) {
        self.several = false;
        self.held = None;
        let main = self.others.pop().map_or(0, |(main, _)| main);
        (self.anchor, self.head) = self.others.remove(main);
        self.merge();
    }

    /// Before and after a key: whether it goes with the last one when undone.
    pub(crate) fn start_typing(&mut self, joinable: bool) {
        let same = |(when, revision, selections): &(Instant, u64, Vec<_>)| when.elapsed() < TYPING && *revision == self.revision && *selections == self.selections();
        self.joins = joinable && self.typed.as_ref().is_some_and(same);
    }

    pub(crate) fn end_typing(&mut self, edited: bool) {
        self.joins = false;
        if edited {
            self.typed = Some((Instant::now(), self.revision, self.selections()));
        }
    }

    pub fn char_to_byte(&self, at: usize) -> usize {
        self.rope.char_to_byte(at.min(self.rope.len_chars()))
    }

    pub fn line_of_byte(&self, byte: usize) -> usize {
        self.rope.byte_to_line(byte.min(self.rope.len_bytes()))
    }

    pub fn byte_to_char(&self, byte: usize) -> usize {
        self.rope.byte_to_char(byte.min(self.rope.len_bytes()))
    }

    pub fn line_start_byte(&self, line: usize) -> usize {
        self.rope.line_to_byte(line.min(self.rope.len_lines()))
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn head(&self) -> usize {
        self.head
    }

    pub fn selection_range(&self) -> (usize, usize) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.head
    }

    pub fn selected_text(&self) -> String {
        let (start, end) = self.selection_range();
        if start == end {
            return String::new();
        }
        self.rope.slice(start..end).to_string()
    }

    pub(crate) fn slice(&self, range: std::ops::Range<usize>) -> String {
        self.rope.slice(range).to_string()
    }

    /// Words and UTF-16 length from `start` (a byte offset), as counted by the original.
    /// Hyphens and apostrophes belong to words; `.` and `,` only between digits.
    pub fn text_stats(&self, start: usize) -> (usize, usize) {
        let (mut words, mut units) = (0, 0);
        let (mut in_word, mut digit) = (false, false);
        let text = self.rope.slice(self.rope.byte_to_char(start)..);
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            units += ch.len_utf16();
            let joins = matches!(ch, '.' | ',')
                && digit
                && chars.peek().is_some_and(char::is_ascii_digit);
            let word = ch.is_alphanumeric() || matches!(ch, '-' | '\'' | '’') || joins;
            words += usize::from(word && !in_word);
            in_word = word;
            digit = ch.is_ascii_digit();
        }
        (words, units)
    }

    /// Devuelve el texto de una línea sin el `\n` final.
    pub fn line_text(&self, line_idx: usize) -> String {
        if line_idx >= self.rope.len_lines() {
            return String::new();
        }
        let mut s = self.rope.line(line_idx).to_string();
        if s.ends_with('\n') {
            s.pop();
        }
        if s.ends_with('\r') {
            s.pop();
        }
        s
    }

    pub fn line_start_char(&self, line_idx: usize) -> usize {
        let clamped = line_idx.min(self.rope.len_lines().saturating_sub(1));
        self.rope.line_to_char(clamped)
    }

    /// Longitud en caracteres de la línea sin incluir `\n`.
    pub fn line_len_chars(&self, line_idx: usize) -> usize {
        if line_idx >= self.rope.len_lines() {
            return 0;
        }
        let line = self.rope.line(line_idx);
        let mut len = line.len_chars();
        if len > 0 && line.char(len - 1) == '\n' {
            len -= 1;
        }
        if len > 0 && line.char(len - 1) == '\r' {
            len -= 1;
        }
        len
    }

    pub fn char_to_line_col(&self, char_idx: usize) -> LineCol {
        let clamped = char_idx.min(self.rope.len_chars());
        let line = self.rope.char_to_line(clamped);
        let line_start = self.rope.line_to_char(line);
        let col_char = clamped.saturating_sub(line_start).min(self.line_len_chars(line));
        let line_str = self.line_text(line);
        let col_byte = line_str
            .char_indices()
            .nth(col_char)
            .map(|(b, _)| b)
            .unwrap_or(line_str.len());
        LineCol {
            line,
            col_byte,
            col_char,
        }
    }

    pub fn cursor_line_col(&self) -> LineCol {
        self.char_to_line_col(self.head)
    }

    /// Devuelve el rango de selección en bytes UTF-8 dentro de `line_idx`, si intersecta.
    pub fn line_selection_bytes(&self, line_idx: usize) -> Option<(usize, usize)> {
        let (sel_start, sel_end) = self.selection_range();
        if sel_start == sel_end || line_idx >= self.rope.len_lines() {
            return None;
        }
        let line_start = self.rope.line_to_char(line_idx);
        let line_chars = self.line_len_chars(line_idx);
        let line_end = line_start + line_chars;
        // Incluye si la selección cruza el salto de línea al final de esta línea
        let line_full_end = line_start + self.rope.line(line_idx).len_chars();

        if sel_end <= line_start || sel_start >= line_full_end {
            return None;
        }

        let start_c = sel_start.saturating_sub(line_start).min(line_chars);
        let end_c = sel_end.saturating_sub(line_start).min(line_chars);
        let text = self.line_text(line_idx);
        let start_b = char_col_to_byte(&text, start_c);
        let end_b = if sel_end > line_end {
            text.len()
        } else {
            char_col_to_byte(&text, end_c)
        };
        Some((start_b, end_b))
    }

    /// Posiciona el cursor en una línea y desplazamiento en bytes UTF-8 dentro de esa línea.
    pub fn set_cursor_line_byte(
        &mut self,
        line_idx: usize,
        col_byte: usize,
        extend_selection: bool,
    ) {
        let line = line_idx.min(self.rope.len_lines().saturating_sub(1));
        let line_str = self.line_text(line);
        let clamped_byte = clamp_to_char_boundary(&line_str, col_byte);
        let col_char = line_str[..clamped_byte].chars().count();
        let target = self.rope.line_to_char(line) + col_char;
        self.set_cursor_char(target, extend_selection);
    }

    pub fn set_cursor_char(&mut self, target: usize, extend_selection: bool) {
        let clamped = target.min(self.rope.len_chars());
        self.head = clamped;
        if !extend_selection {
            self.anchor = clamped;
            self.single();
        }
        self.preferred_col = None;
    }

    /// Salta al inicio de una línea específica (ej. al hacer clic en el panel Esquema).
    pub fn goto_line(&mut self, line_idx: usize) {
        let line = line_idx.min(self.rope.len_lines().saturating_sub(1));
        let target = self.rope.line_to_char(line);
        self.set_cursor_char(target, false);
    }

    pub fn select_all(&mut self) {
        self.single();
        self.anchor = 0;
        self.head = self.rope.len_chars();
        self.preferred_col = None;
    }

    pub fn select_word_at_line_byte(&mut self, line_idx: usize, col_byte: usize) {
        let line = line_idx.min(self.rope.len_lines().saturating_sub(1));
        let line_str = self.line_text(line);
        let clamped_byte = clamp_to_char_boundary(&line_str, col_byte);
        let col_char = line_str[..clamped_byte].chars().count();
        let chars: Vec<char> = line_str.chars().collect();
        if chars.is_empty() {
            self.set_cursor_line_byte(line, 0, false);
            return;
        }
        let idx = col_char.min(chars.len().saturating_sub(1));
        let is_word = is_word_char(chars[idx]);
        let mut start = idx;
        while start > 0 && is_word_char(chars[start - 1]) == is_word {
            start -= 1;
        }
        let mut end = idx + 1;
        while end < chars.len() && is_word_char(chars[end]) == is_word {
            end += 1;
        }
        let line_start = self.rope.line_to_char(line);
        self.anchor = line_start + start;
        self.head = line_start + end;
        self.preferred_col = None;
    }

    /// Puts `text` in a line of its own over that of the caret, which stays where it was.
    pub fn insert_line_above(&mut self, text: &str) {
        let head = self.head;
        let start = self.line_start_char(self.cursor_line_col().line);
        self.push_undo_snapshot();
        self.amend(start..start, &format!("{text}\n"));
        self.set_cursor_char(head + text.chars().count() + 1, false);
    }

    pub fn select_line(&mut self, line_idx: usize) {
        let line = line_idx.min(self.rope.len_lines().saturating_sub(1));
        let start = self.rope.line_to_char(line);
        let end = start + self.line_len_chars(line);
        self.anchor = start;
        self.head = end;
        self.preferred_col = None;
    }

    /// Puts `text` in place of some bytes, without moving the caret from its words.
    pub fn replace_bytes(&mut self, bytes: std::ops::Range<usize>, text: &str) {
        let range = self.byte_to_char(bytes.start)..self.byte_to_char(bytes.end);
        self.single();
        let caret = self.head();
        self.set_cursor_char(range.start, false);
        self.set_cursor_char(range.end, true);
        self.insert_text(text);
        let len = text.chars().count();
        self.set_cursor_char(if caret >= range.end { caret - range.len() + len } else { caret.min(range.start + len) }, false);
    }

    pub fn insert_text(&mut self, text: &str) {
        let normalized = normalize_line_endings(text);
        if normalized.is_empty() && !self.has_selection() {
            return;
        }
        self.push_undo_snapshot();
        let (start, end) = self.selection_range();
        self.splice(start..end, &normalized);
        let new_pos = start + normalized.chars().count();
        self.anchor = new_pos;
        self.head = new_pos;
        self.preferred_col = None;
    }

    /// Inserts typed text, closing brackets and quotes and wrapping the selection in them.
    pub fn insert_typed(&mut self, text: &str) {
        let mut typed = text.chars();
        let (Some(open), None) = (typed.next(), typed.next()) else {
            return self.insert_text(text);
        };
        let (start, end) = self.selection_range();
        let (brackets, marks) = (options().pair_brackets, options().pair_markdown);
        let close = match open {
            '[' if brackets => ']',
            '(' if brackets => ')',
            '{' if brackets => '}',
            '"' | '\'' if brackets => open,
            '`' if marks => open,
            '*' | '_' | '~' | '=' if marks && start < end => open,
            ']' | ')' | '}' if brackets && start == end && self.rope.get_char(end) == Some(open) => {
                return self.set_cursor_char(end + 1, false);
            }
            _ => return self.insert_text(text),
        };
        if start < end {
            let inner = self.selected_text();
            self.insert_text(&format!("{open}{inner}{close}"));
            self.anchor = start + 1;
            self.head = start + 1 + inner.chars().count();
            return;
        }
        let next = self.rope.get_char(end);
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        if open == close {
            if next == Some(close) {
                return self.set_cursor_char(end + 1, false);
            }
            let before = start.checked_sub(1).and_then(|before| self.rope.get_char(before));
            if word(before) || before == Some(open) {
                return self.insert_text(text);
            }
        }
        if next.is_some_and(|c| !c.is_whitespace() && !")]}:;>".contains(c)) {
            return self.insert_text(text);
        }
        self.insert_text(&format!("{open}{close}"));
        self.set_cursor_char(start + 1, false);
    }

    /// Deletes both halves of an empty pair around the caret.
    pub fn delete_empty_pair(&mut self, start: usize) -> bool {
        let at = self.head;
        if self.has_selection() || at <= start {
            return false;
        }
        let around = (self.rope.get_char(at - 1), self.rope.get_char(at));
        let paired = [('[', ']'), ('(', ')'), ('{', '}'), ('"', '"'), ('\'', '\''), ('`', '`')]
            .iter()
            .filter(|(open, _)| if *open == '`' { options().pair_markdown } else { options().pair_brackets })
            .any(|(open, close)| around == (Some(*open), Some(*close)));
        if paired {
            self.set_cursor_char(at - 1, false);
            self.set_cursor_char(at + 1, true);
            self.delete_selection();
        }
        paired
    }

    /// Takes the space after the caret into the selection, for a line break to replace it.
    fn take_space(&mut self) {
        let (start, end) = self.selection_range();
        let space = self.rope.chars_at(end).take_while(|c| matches!(c, ' ' | '\t')).count();
        (self.anchor, self.head) = (start, end + space);
    }

    /// A line break that keeps the space at the start of the line. Without any, that after the caret goes, but not in `code`.
    pub(crate) fn insert_plain_newline(&mut self, code: bool) {
        let (start, _) = self.selection_range();
        let at = self.char_to_line_col(start);
        let line = self.line_text(at.line);
        let before = &line[..at.col_byte];
        let lead = before.len() - before.trim_start_matches(['\t', ' ']).len();
        if lead == 0 && !code && !before.starts_with('>') {
            self.take_space();
        }
        self.insert_text(&format!("\n{}", &before[..lead]));
    }

    /// What another item starts with, for a line that goes on with the text of one.
    fn item_of_text(&self, row: usize) -> Option<String> {
        let own = self.line_text(row);
        let lead = &own[..own.len() - own.trim_start_matches(['\t', ' ']).len()];
        let above = (0..row).rev().map(|row| self.line_text(row)).take_while(|line| !line.trim().is_empty());
        let item = above.filter(|line| !lead.is_empty() && commands::text_column(line) == lead).find_map(|line| Some((crate::lines::list_item(&line)?, line)));
        let (_, line) = item.filter(|(item, _)| item.task.is_none())?;
        match compute_list_continuation(&line)? {
            ListContinuation::InsertPrefix(prefix) => Some(prefix),
            _ => None,
        }
    }

    /// Inserta salto de línea con continuación inteligente de listas Markdown (`- `, `* `, `- [ ] `, `1. `).
    pub fn insert_newline(&mut self, code: bool) {
        if self.has_selection() {
            self.insert_text("\n");
            return;
        }
        let lc = self.cursor_line_col();
        let line_str = self.line_text(lc.line);
        let before_cursor = &line_str[..lc.col_byte];

        let text = Some(before_cursor).filter(|before| !code && before.starts_with(['\t', ' ']));
        let continuation = compute_list_continuation(before_cursor).or_else(|| {
            text?;
            let prefix = self.item_of_text(lc.line)?;
            Some(if line_str.trim().is_empty() { ListContinuation::ClearText } else { ListContinuation::InsertPrefix(prefix) })
        });
        if let Some(continuation) = continuation.filter(|_| options().smart_lists) {
            match continuation {
                // An empty item goes up a level before it ends its list.
                ListContinuation::ClearMarker if before_cursor.starts_with(['\t', ' ']) => {
                    self.run(EditCommand::Unindent, 0);
                }
                ListContinuation::ClearMarker => {
                    self.push_undo_snapshot();
                    let line_start = self.rope.line_to_char(lc.line);
                    let line_end = line_start + self.line_len_chars(lc.line);
                    let quote = usize::from(before_cursor.starts_with('>'));
                    self.splice(line_start..line_end, if quote > 0 { "\n" } else { "" });
                    self.anchor = line_start + quote;
                    self.head = line_start + quote;
                    self.preferred_col = None;
                }
                ListContinuation::ClearText => {
                    self.select_line(lc.line);
                    self.delete_selection();
                }
                ListContinuation::InsertPrefix(prefix) => {
                    if !before_cursor.starts_with('>') {
                        self.take_space();
                    }
                    self.insert_text(&format!("\n{prefix}"));
                    let text = self.text();
                    if let Some((text, caret)) = commands::renumber_after(&text, self.rope.char_to_byte(self.head)) {
                        self.become_text(&text, caret);
                    }
                }
            }
        } else {
            self.insert_plain_newline(code);
        }
    }

    /// A new line of the same item: no marker, only space up to where its text starts.
    pub fn insert_soft_newline(&mut self) {
        let lc = self.cursor_line_col();
        let line = self.line_text(lc.line);
        let space = commands::text_column(&line[..lc.col_byte]);
        self.insert_text(&format!("\n{space}"));
    }

    /// Runs a command on the text from the character `body_start` on.
    pub fn run(&mut self, command: EditCommand, body_start: usize) -> bool {
        let start = self.rope.char_to_byte(body_start.min(self.rope.len_chars()));
        let text = self.text();
        let (from, to) = self.selection_range();
        let selection = self.rope.char_to_byte(from).max(start) - start..self.rope.char_to_byte(to).max(start) - start;
        let Some((body, selection)) = commands::run(command, &text[start..], selection) else { return false };
        self.push_undo_snapshot();
        self.become_text(&format!("{}{body}", &text[..start]), selection.start + start..selection.end + start);
        true
    }

    /// Whether the text at the caret, or the selection, has this format: toggling would take its marks away.
    pub fn has_format(&self, inline: commands::Inline) -> bool {
        let text = self.text();
        let (from, to) = self.selection_range();
        let selection = self.rope.char_to_byte(from)..self.rope.char_to_byte(to);
        commands::run(EditCommand::Toggle(inline), &text, selection).is_some_and(|(new, _)| new.len() < text.len())
    }

    /// Writes the whole text again as one edit, with the caret where it was.
    pub fn replace_text(&mut self, text: &str) {
        self.push_undo_snapshot();
        let mut caret = self.rope.char_to_byte(self.head).min(text.len());
        while !text.is_char_boundary(caret) {
            caret -= 1;
        }
        self.become_text(text, caret..caret);
    }

    /// Takes the text that something else wrote. Only the lines that differ change, as one edit; what was selected
    /// in them goes to their start.
    pub fn adopt_text(&mut self, text: &str) {
        let old = self.text();
        let Some((range, new)) = changed_lines(&old, text) else { return };
        self.push_undo_snapshot();
        let grown = new.chars().count();
        let moved = |at: usize| match at {
            at if at <= range.start => at,
            at if at < range.end => range.start,
            at => at - range.len() + grown,
        };
        let (anchor, head) = (moved(self.anchor), moved(self.head));
        let others: Vec<_> = self.others.iter().map(|(anchor, head)| (moved(*anchor), moved(*head))).collect();
        self.amend(range.clone(), &new);
        (self.anchor, self.head, self.others) = (anchor, head, others);
        self.merge();
    }

    /// Replaces ranges of bytes, in order, as one edit.
    pub fn replace_all(&mut self, ranges: &[std::ops::Range<usize>], with: &str) {
        self.push_undo_snapshot();
        let caret = self.head;
        for range in ranges.iter().rev() {
            self.amend(self.rope.byte_to_char(range.start)..self.rope.byte_to_char(range.end), with);
        }
        self.set_cursor_char(caret, false);
    }

    /// Changes only what is different, as part of the last edit. `selection` is in bytes.
    fn become_text(&mut self, text: &str, selection: std::ops::Range<usize>) {
        let old = self.text();
        let same = |(a, b): &(char, char)| a == b;
        let head = old.chars().zip(text.chars()).take_while(same).count();
        let most = old.chars().count().min(text.chars().count()) - head;
        let tail = old.chars().rev().zip(text.chars().rev()).take(most).take_while(same).count();
        let len = text.chars().count();
        let new: String = text.chars().skip(head).take(len - tail - head).collect();
        self.amend(head..old.chars().count() - tail, &new);
        self.set_cursor_char(self.rope.byte_to_char(selection.start), false);
        self.set_cursor_char(self.rope.byte_to_char(selection.end), true);
    }

    pub fn backspace(&mut self, by_word: bool) {
        self.backspace_to(by_word, 0);
    }

    pub fn backspace_to(&mut self, by_word: bool, start: usize) {
        self.clamp_to_body(start);
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        if self.head <= start {
            return;
        }
        self.push_undo_snapshot();
        let target = if by_word {
            self.prev_word_boundary(self.head).max(start)
        } else {
            self.head - 1
        };
        self.splice(target..self.head, "");
        self.anchor = target;
        self.head = target;
        self.preferred_col = None;
    }

    pub fn delete_forward(&mut self, by_word: bool) {
        if self.has_selection() {
            self.delete_selection();
            return;
        }
        if self.head >= self.rope.len_chars() {
            return;
        }
        self.push_undo_snapshot();
        let target = if by_word {
            self.next_word_boundary(self.head)
        } else {
            self.head + 1
        };
        self.splice(self.head..target, "");
        self.anchor = self.head;
        self.preferred_col = None;
    }

    pub fn delete_selection(&mut self) -> String {
        let (start, end) = self.selection_range();
        if start == end {
            return String::new();
        }
        let removed = self.rope.slice(start..end).to_string();
        self.push_undo_snapshot();
        self.splice(start..end, "");
        self.anchor = start;
        self.head = start;
        self.preferred_col = None;
        removed
    }

    pub fn move_left(&mut self, extend: bool, by_word: bool) {
        if !extend && self.has_selection() {
            let (start, _) = self.selection_range();
            self.set_cursor_char(start, false);
            return;
        }
        let next = if by_word {
            self.prev_word_boundary(self.head)
        } else {
            self.head.saturating_sub(1)
        };
        self.set_cursor_char(next, extend);
    }

    pub fn move_right(&mut self, extend: bool, by_word: bool) {
        if !extend && self.has_selection() {
            let (_, end) = self.selection_range();
            self.set_cursor_char(end, false);
            return;
        }
        let next = if by_word {
            self.next_word_boundary(self.head)
        } else {
            (self.head + 1).min(self.rope.len_chars())
        };
        self.set_cursor_char(next, extend);
    }

    pub fn move_vertical(&mut self, delta_lines: isize, extend: bool) {
        let lc = self.cursor_line_col();
        let desired_col = self.preferred_col.unwrap_or(lc.col_char);
        let max_line = self.rope.len_lines().saturating_sub(1);
        let target_line = if delta_lines < 0 {
            lc.line.saturating_sub(delta_lines.unsigned_abs())
        } else {
            (lc.line + delta_lines as usize).min(max_line)
        };
        let target_col = desired_col.min(self.line_len_chars(target_line));
        let target_char = self.rope.line_to_char(target_line) + target_col;
        self.head = target_char;
        if !extend {
            self.anchor = target_char;
            self.single();
        }
        self.preferred_col = Some(desired_col);
    }

    pub fn move_line_start(&mut self, extend: bool) {
        let lc = self.cursor_line_col();
        let target = self.rope.line_to_char(lc.line);
        self.set_cursor_char(target, extend);
    }

    pub fn move_line_end(&mut self, extend: bool) {
        let lc = self.cursor_line_col();
        let target = self.rope.line_to_char(lc.line) + self.line_len_chars(lc.line);
        self.set_cursor_char(target, extend);
    }

    pub fn move_doc_start(&mut self, extend: bool) {
        self.set_cursor_char(0, extend);
    }

    pub fn move_doc_end(&mut self, extend: bool) {
        let end = self.rope.len_chars();
        self.set_cursor_char(end, extend);
    }

    /// Alterna un checkbox Markdown (`- [ ]` ↔ `- [x]`) en `line_idx` (usado desde Modo Lectura).
    pub fn toggle_task_checkbox_on_line(&mut self, line_idx: usize) -> bool {
        if line_idx >= self.rope.len_lines() {
            return false;
        }
        let line_str = self.line_text(line_idx);
        let replacement = if let Some(pos) = line_str.find("[ ]") {
            Some((pos, "[x]"))
        } else if let Some(pos) = line_str.find("[x]") {
            Some((pos, "[ ]"))
        } else if let Some(pos) = line_str.find("[X]") {
            Some((pos, "[ ]"))
        } else {
            None
        };

        let Some((byte_pos, new_marker)) = replacement else {
            return false;
        };

        let char_offset = line_str[..byte_pos].chars().count();
        let abs_start = self.rope.line_to_char(line_idx) + char_offset;
        self.push_undo_snapshot();
        self.splice(abs_start..abs_start + 3, new_marker);
        true
    }

    /// Takes what another program wrote on the disk. It can be undone.
    pub fn reload_external(&mut self, new_content: &str) {
        let normalized = normalize_line_endings(new_content);
        if self.rope.to_string() == normalized {
            return;
        }
        self.adopt_text(&normalized);
        self.lit = None;
        self.preferred_col = None;
        self.mark_saved();
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.go_back_to(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.go_back_to(next);
        true
    }

    fn snapshot(&self) -> EditSnapshot {
        EditSnapshot { text: self.rope.to_string(), anchor: self.anchor, head: self.head, others: self.others.clone() }
    }

    fn go_back_to(&mut self, was: EditSnapshot) {
        let now = Rope::from_str(&was.text);
        if self.lit.is_some() {
            // Only what changed moves it.
            let same = self.rope.chars().zip(now.chars()).take_while(|(a, b)| a == b).count();
            let most = self.rope.len_chars().min(now.len_chars()) - same;
            let after = self.rope.chars_at(self.rope.len_chars()).reversed().zip(now.chars_at(now.len_chars()).reversed()).take(most).take_while(|(a, b)| a == b).count();
            self.move_lit(same..self.rope.len_chars() - after, now.len_chars() - after - same);
        }
        self.rope = now;
        (self.anchor, self.head, self.others) = (was.anchor, was.head, was.others);
        self.preferred_col = None;
        self.bump_revision();
    }

    /// Takes ranges away, in order and apart, as part of the last edit. Every selection stays where it was.
    pub(crate) fn cut(&mut self, ranges: &[std::ops::Range<usize>]) {
        self.others.push((self.anchor, self.head));
        ranges.iter().rev().for_each(|range| self.splice(range.clone(), ""));
        (self.anchor, self.head) = self.others.pop().unwrap_or_default();
        self.merge();
    }

    /// What is written at either end stays out of what is lit up.
    fn move_lit(&mut self, range: std::ops::Range<usize>, len: usize) {
        let moved = |at: usize, end: bool| match at {
            _ if at < range.start || (end && at == range.start) => at,
            _ if at >= range.end => at - range.len() + len,
            _ => range.start + len.min(at - range.start),
        };
        self.lit = self.lit.take().map(|lit| moved(lit.start, false)..moved(lit.end, true)).filter(|lit| lit.start < lit.end);
    }

    /// Every change of the text goes through here, so the other selections stay where they were.
    fn splice(&mut self, range: std::ops::Range<usize>, text: &str) {
        self.rope.remove(range.clone());
        self.rope.insert(range.start, text);
        let len = text.chars().count();
        self.move_lit(range.clone(), len);
        let moved = |at: usize| match at {
            _ if at <= range.start => at,
            _ if at >= range.end => at - range.len() + len,
            _ => range.start + len.min(at - range.start),
        };
        let selections = self.others.len() - usize::from(self.several);
        for (anchor, head) in &mut self.others[..selections] {
            (*anchor, *head) = (moved(*anchor), moved(*head));
        }
        self.bump_revision();
    }

    /// Replaces a range as an edit of its own and leaves the caret on the text it was on.
    pub fn replace_range(&mut self, range: std::ops::Range<usize>, text: &str) {
        self.push_undo_snapshot();
        let len = text.chars().count();
        let moved = |at: usize| if at >= range.end { at - range.len() + len } else { at.min(range.start + len) };
        (self.anchor, self.head) = (moved(self.anchor), moved(self.head));
        self.splice(range, text);
    }

    /// Replaces a range as part of the last edit, so both are undone together.
    pub fn amend(&mut self, range: std::ops::Range<usize>, text: &str) {
        self.splice(range.clone(), text);
        self.set_cursor_char(range.start, false);
    }

    pub(crate) fn push_undo_snapshot(&mut self) {
        self.redo_stack.clear();
        if self.joins {
            return;
        }
        let before = if self.several { self.held.take() } else { Some(self.snapshot()) };
        self.undo_stack.extend(before);
        if self.undo_stack.len() > MAX_UNDO_HISTORY {
            self.undo_stack.remove(0);
        }
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn prev_word_boundary(&self, from: usize) -> usize {
        if from == 0 {
            return 0;
        }
        let mut idx = from;
        while idx > 0 && self.rope.char(idx - 1).is_whitespace() {
            idx -= 1;
        }
        if idx == 0 {
            return 0;
        }
        let word = is_word_char(self.rope.char(idx - 1));
        while idx > 0 {
            let ch = self.rope.char(idx - 1);
            if ch.is_whitespace() || is_word_char(ch) != word {
                break;
            }
            idx -= 1;
        }
        idx
    }

    fn next_word_boundary(&self, from: usize) -> usize {
        let len = self.rope.len_chars();
        if from >= len {
            return len;
        }
        let mut idx = from;
        let word = is_word_char(self.rope.char(idx));
        while idx < len {
            let ch = self.rope.char(idx);
            if ch.is_whitespace() || is_word_char(ch) != word {
                break;
            }
            idx += 1;
        }
        while idx < len && self.rope.char(idx).is_whitespace() {
            idx += 1;
        }
        idx
    }
}

enum ListContinuation {
    ClearMarker,
    /// Only the space where the text of an item would go on.
    ClearText,
    InsertPrefix(String),
}

fn compute_list_continuation(before_cursor: &str) -> Option<ListContinuation> {
    let indent_len = before_cursor.len() - before_cursor.trim_start_matches([' ', '\t']).len();
    let indent = &before_cursor[..indent_len];
    let rest = &before_cursor[indent_len..];

    // Checkbox: `- [ ] `, `- [x] `, `* [ ] `
    for marker in ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "* [X] "] {
        if let Some(after) = rest.strip_prefix(marker) {
            return if after.trim().is_empty() {
                Some(ListContinuation::ClearMarker)
            } else {
                let bullet = &marker[..1];
                Some(ListContinuation::InsertPrefix(format!("{indent}{bullet} [ ] ")))
            };
        }
    }

    // Bullet: `- `, `* `, `+ `
    for marker in ["- ", "* ", "+ "] {
        if let Some(after) = rest.strip_prefix(marker) {
            return if after.trim().is_empty() {
                Some(ListContinuation::ClearMarker)
            } else {
                Some(ListContinuation::InsertPrefix(format!("{indent}{marker}")))
            };
        }
    }

    // Ordered list: `1. `, `2. `
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len > 0 && rest[digits_len..].starts_with(". ") {
        let num: usize = rest[..digits_len].parse().ok()?;
        let after = &rest[digits_len + 2..];
        return if after.trim().is_empty() {
            Some(ListContinuation::ClearMarker)
        } else {
            Some(ListContinuation::InsertPrefix(format!(
                "{indent}{}. ",
                num + 1
            )))
        };
    }

    // Quote: `> `
    if let Some(after) = rest.strip_prefix("> ") {
        return if after.trim().is_empty() {
            Some(ListContinuation::ClearMarker)
        } else {
            Some(ListContinuation::InsertPrefix(format!("{indent}> ")))
        };
    }

    None
}

fn normalize_line_endings(input: &str) -> String {
    if input.contains('\r') {
        input.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        input.to_string()
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn char_col_to_byte(line: &str, col_char: usize) -> usize {
    line.char_indices()
        .nth(col_char)
        .map(|(b, _)| b)
        .unwrap_or(line.len())
}

fn clamp_to_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut b = byte_idx.min(s.len());
    while b > 0 && !s.is_char_boundary(b) {
        b -= 1;
    }
    b
}

/// The lines that differ between two texts, as a range of characters of the old one and what goes there. When it is
/// only one line, just the part of it that differs.
fn changed_lines(old: &str, new: &str) -> Option<(std::ops::Range<usize>, String)> {
    if old == new {
        return None;
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let chars = |text: &str| text.chars().count();
    let start = |line: usize| a[..line].iter().map(|text| chars(text) + 1).sum::<usize>();
    let first = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    if first == a.len().min(b.len()) {
        // Lines were added or taken away at the end.
        let from = start(first) - 1;
        let added: String = b[first..].iter().flat_map(|line| ["\n", line]).collect();
        return Some((from..from.max(chars(old)), added));
    }
    let most = a.len().min(b.len()) - first - 1;
    let same = a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(a, b)| a == b).count();
    let (was, is) = (&a[first..a.len() - same], &b[first..b.len() - same]);
    let (mut from, mut to) = (start(first), start(first + was.len()) - 1);
    let mut part = is.join("\n");
    if let ([was], [is]) = (was, is) {
        let equal = |(a, b): &(char, char)| a == b;
        let head = was.chars().zip(is.chars()).take_while(equal).count();
        let rest = chars(was).min(chars(is)) - head;
        let tail = was.chars().rev().zip(is.chars().rev()).take(rest).take_while(equal).count();
        (from, to) = (from + head, to - tail);
        part = is.chars().skip(head).take(chars(is) - head - tail).collect();
    }
    Some((from..to, part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_unicode_selection_and_undo_redo() {
        let mut doc = EditorDocument::from_str("Hola bóveda");
        assert_eq!(doc.text_stats(0), (2, 11));
        assert!(!doc.is_dirty());

        doc.move_doc_end(false);
        doc.insert_text(" 🚀\nSegunda línea");
        assert!(doc.is_dirty());
        assert_eq!(doc.len_lines(), 2);
        assert_eq!(doc.line_text(0), "Hola bóveda 🚀");
        assert_eq!(doc.line_text(1), "Segunda línea");

        assert!(doc.undo());
        assert_eq!(doc.text(), "Hola bóveda");
        assert!(doc.redo());
        assert_eq!(doc.line_text(1), "Segunda línea");
    }

    #[test]
    fn markdown_list_continuation_and_task_toggle() {
        let mut doc = EditorDocument::from_str("- [ ] Primera tarea");
        doc.move_doc_end(false);
        doc.insert_newline(false);
        doc.insert_text("Segunda tarea");
        assert_eq!(doc.line_text(1), "- [ ] Segunda tarea");

        assert!(doc.toggle_task_checkbox_on_line(0));
        assert_eq!(doc.line_text(0), "- [x] Primera tarea");
    }

    #[test]
    fn a_text_from_outside_changes_only_the_lines_that_differ() {
        let mut doc = EditorDocument::from_str("Línea uno\nLínea dos muy larga");
        doc.set_cursor_line_byte(1, 12, false);
        doc.mark_saved();
        doc.reload_external("Antes\nLínea uno\nLínea dos larga");
        // Measured in the original: inside of what changed, the caret goes to its start.
        assert_eq!(doc.head(), 0);
        assert!(!doc.is_dirty());
        doc.set_cursor_line_byte(2, 3, false);
        doc.reload_external("Línea uno\nLínea dos larga");
        assert_eq!(doc.cursor_line_col().line, 1);
        doc.reload_external("Línea uno\nLínea dos larga\nfin");
        assert_eq!((doc.cursor_line_col().line, doc.text().lines().count()), (1, 3));
        doc.reload_external("Línea uno");
        assert_eq!((doc.head(), doc.text().as_str()), (9, "Línea uno"));
        assert!(doc.undo());
        assert_eq!(doc.text().lines().count(), 3);
    }

    #[test]
    fn text_stats_match_the_measured_counts() {
        for (text, words, chars) in [
            ("", 0, 0),
            ("a-b c_d e.f g,h", 7, 15),
            ("it's l'eau", 2, 10),
            ("1.5 2,3 10%", 3, 11),
            ("中文字 日本語 한국어", 3, 11),
            ("é ñandú 🦀 x", 3, 12),
            ("[[Nota larga|alias]] **n** `co de`", 6, 34),
            ("https://a.b/c?d=e", 6, 17),
            ("%% com %% z", 2, 11),
            ("<b>h</b>", 3, 8),
            ("- [ ] t", 2, 7),
        ] {
            assert_eq!(EditorDocument::from_str(text).text_stats(0), (words, chars), "{text}");
        }
        assert_eq!(EditorDocument::from_str("---\na: 1\n---\n\nuno\n").text_stats(13), (1, 5));
    }
}

#[cfg(test)]
mod pair_tests {
    use super::EditorDocument;

    fn typed(start: &str, keys: &str) -> (String, usize) {
        let mut doc = EditorDocument::from_str(start);
        doc.set_cursor_char(0, false);
        keys.chars().for_each(|key| doc.insert_typed(&key.to_string()));
        (doc.text(), doc.head())
    }

    #[test]
    fn brackets_and_quotes_close_themselves() {
        assert_eq!(typed("", "[["), ("[[]]".into(), 2));
        assert_eq!(typed("", "(a)"), ("(a)".into(), 3));
        assert_eq!(typed("", "- [ ] x"), ("- [ ] x".into(), 7));
        assert_eq!(typed("", "don't"), ("don't".into(), 5));
        assert_eq!(typed("", "a\"b"), ("a\"b".into(), 3));
        assert_eq!(typed("", "**n"), ("**n".into(), 3));
        assert_eq!(typed("uno", "["), ("[uno".into(), 1));
        assert_eq!(typed("", "```"), ("```".into(), 3));
    }

    #[test]
    fn a_selection_is_wrapped_and_empty_pairs_vanish() {
        let mut doc = EditorDocument::from_str("uno");
        doc.select_all();
        doc.insert_typed("*");
        doc.insert_typed("*");
        assert_eq!((doc.text(), doc.selected_text()), ("**uno**".into(), "uno".into()));
        let mut doc = EditorDocument::from_str("");
        doc.insert_typed("[");
        assert!(doc.delete_empty_pair(0));
        assert_eq!(doc.text(), "");
        assert!(!doc.delete_empty_pair(0));
    }
}
