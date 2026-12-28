//! Suggestions while typing `[[links]]` and `#tags` (spec §12).

use rustdian_core::fuzzy_match;
use rustdian_core::knowledge::{NoteBlock, insert_block_id, note_blocks};
use std::hash::{BuildHasher, Hasher};

use super::*;

/// The original shows at most this many rows.
const MAX_ROWS: usize = 100;

/// What is being typed: a link from its `[[`, a tag from its `#` or a command from its `/`.
struct Typing {
    /// Characters replaced when a suggestion is accepted.
    chars: Range<usize>,
    /// Where the list hangs from.
    anchor: rustdian_editor::LineCol,
    id: (usize, usize),
    query: String,
    kind: Kind,
    alias_follows: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Link,
    Tag,
    Command,
}

#[derive(Clone)]
enum Accept {
    Link { target: String, alias: Option<String> },
    /// A block of the note at `path` that may still need an id.
    Block { target: String, path: Option<PathBuf>, block: NoteBlock },
    Tag(String),
    Command(CommandId),
}

#[derive(Clone)]
struct Suggestion {
    title: String,
    /// Characters of the title that match what was typed.
    marks: Vec<usize>,
    note: String,
    heading: Option<u8>,
    display: bool,
    faint: bool,
    /// Of an excluded file, which goes last.
    excluded: bool,
    keys: Vec<String>,
    accept: Accept,
}

impl Suggestion {
    fn new(title: String, note: String, accept: Accept) -> Self {
        Self { title, marks: Vec::new(), note, heading: None, display: false, faint: false, excluded: false, keys: Vec::new(), accept }
    }
}

pub(super) struct Suggestions {
    id: (usize, usize),
    rows: Vec<Suggestion>,
    selected: Option<usize>,
    /// The key hints, only shown while choosing a note.
    hints: bool,
    empty: &'static str,
    scroll: gpui::ScrollHandle,
}

fn typing(tab: &TabItem) -> Option<Typing> {
    let doc = &tab.editor.doc;
    let caret = doc.cursor_line_col();
    let line_start = doc.line_start_byte(caret.line);
    let code = matches!(
        tab.editor.syntax.line_kinds.get(caret.line),
        Some(LineBlockKind::CodeFence | LineBlockKind::CodeBody)
    );
    let header = tab.editor.frontmatter.as_ref().is_some_and(|fm| line_start < fm.span.end);
    if doc.has_selection() || code || header {
        return None;
    }
    let line = doc.line_text(caret.line);
    let before = line.get(..caret.col_byte)?;
    let chars = |range: Range<usize>| {
        let start = doc.line_start_char(caret.line);
        start + line[..range.start].chars().count()..start + line[..range.end].chars().count()
    };
    let anchor = |col_byte| rustdian_editor::LineCol { col_byte, ..caret };
    if let Some(open) = before.rfind("[[") {
        let query = &before[open + 2..];
        if !query.contains(['[', ']', '`']) && !before[..open].ends_with('\\') {
            let after = &line[caret.col_byte..];
            let mut end = caret.col_byte;
            let mut alias_follows = false;
            if let Some(close) = after.find("]]").filter(|close| !after[..*close].contains(['[', ']'])) {
                match after[..close].find('|') {
                    Some(alias) => {
                        end += alias;
                        alias_follows = true;
                    }
                    None => end += close + 2,
                }
            }
            return Some(Typing {
                chars: chars(open..end),
                anchor: anchor(open + 2),
                id: (tab.id, line_start + open),
                query: query.to_owned(),
                kind: Kind::Link,
                alias_follows,
            });
        }
    }
    let open = before.rfind(char::is_whitespace).map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
    if let Some(query) = before[open..].strip_prefix('/').filter(|query| !query.contains('/')) {
        return Some(Typing {
            chars: chars(open..caret.col_byte),
            anchor: anchor(open),
            id: (tab.id, line_start + open),
            query: query.to_owned(),
            kind: Kind::Command,
            alias_follows: false,
        });
    }
    let query = before[open..].strip_prefix('#')?;
    query.chars().all(|c| c.is_alphanumeric() || "_-/".contains(c)).then(|| Typing {
        chars: chars(open..caret.col_byte),
        anchor: anchor(open + 1),
        id: (tab.id, line_start + open),
        query: query.to_owned(),
        kind: Kind::Tag,
        alias_follows: false,
    })
}

/// Keeps the rows that match, best first, with what matched marked.
fn ranked(rows: impl Iterator<Item = Suggestion>, query: &str) -> Vec<Suggestion> {
    let mut found: Vec<(u32, Suggestion)> = rows
        .filter_map(|mut row| {
            if let Some(hit) = fuzzy_match(&row.title, query) {
                row.marks = hit.matched_char_indices;
                // Names go before folders and aliases with the same letters.
                return Some((hit.score + 1000, row));
            }
            Some((fuzzy_match(&row.note, query)?.score, row))
        })
        .collect();
    if !query.is_empty() {
        found.sort_by_key(|(score, row)| (row.excluded, std::cmp::Reverse(*score), row.marks.first().copied()));
    }
    found.truncate(MAX_ROWS);
    found.into_iter().map(|(_, row)| row).collect()
}

/// A heading as it can be written inside a link.
pub(super) use rustdian_core::knowledge::heading_target;

fn without_extension(note: &rustdian_core::knowledge::NoteNode) -> String {
    note.relative_path.with_extension("").display().to_string()
}

pub(in crate::shell) fn bold_matches(text: &str, matched: &[usize]) -> gpui::StyledText {
    let bold = gpui::HighlightStyle { font_weight: Some(FontWeight::BOLD), ..Default::default() };
    let marks = text
        .char_indices()
        .enumerate()
        .filter(|(index, _)| matched.binary_search(index).is_ok())
        .map(|(_, (at, ch))| (at..at + ch.len_utf8(), bold))
        .collect::<Vec<_>>();
    gpui::StyledText::new(text.to_owned()).with_highlights(marks)
}

pub(in crate::shell) fn new_block_id() -> String {
    let random = std::hash::RandomState::new().build_hasher().finish();
    format!("{:06x}", random & 0xff_ffff)
}

impl AppShell {
    /// Text was typed or deleted: opens, updates or closes the list.
    pub fn link_text_changed(&mut self) {
        let now = self.layout.active_tab().map_or((0, 0), |tab| (tab.id, tab.editor.doc.len_chars()));
        let before = std::mem::replace(&mut self.knowledge.typed, now);
        let deleted = now.0 == before.0 && now.1 < before.1;
        if deleted && self.knowledge.suggestions.is_none() {
            return;
        }
        self.knowledge.suggestions = self.layout.active_tab().and_then(|tab| {
            let typing = typing(tab)?;
            let rows = match typing.kind {
                Kind::Link => self.link_rows(&typing.query, tab),
                Kind::Tag => self.tag_rows(&typing.query),
                Kind::Command if self.plugin_on("slash-command") => {
                    let row = |(title, marks, keys, command)| Suggestion { marks, keys, ..Suggestion::new(title, String::new(), Accept::Command(command)) };
                    self.command_rows(&typing.query).into_iter().map(row).collect()
                }
                Kind::Command => return None,
            };
            let choosing_note = typing.kind == Kind::Link && !typing.query.contains(['#', '^', '|']);
            if rows.is_empty() && typing.kind != Kind::Link {
                return None;
            }
            Some(Suggestions {
                id: typing.id,
                selected: (!rows.is_empty() && !(choosing_note && typing.query.is_empty())).then_some(0),
                rows,
                hints: choosing_note,
                empty: if typing.query.ends_with('#') { "Encabezado" } else { "No se encontraron resultados" },
                scroll: gpui::ScrollHandle::new(),
            })
        });
    }

    /// The caret moved without typing: the list stays only inside the same link.
    pub fn reset_link_suggestion(&mut self) {
        let id = self.layout.active_tab().and_then(typing).map(|typing| typing.id);
        self.knowledge.suggestions.take_if(|open| Some(open.id) != id);
    }

    fn tag_rows(&self, query: &str) -> Vec<Suggestion> {
        let mut tags: Vec<_> = self.knowledge.index.tag_counts().into_iter().collect();
        tags.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let rows = tags.into_iter().map(|(tag, _)| {
            Suggestion::new(tag.to_owned(), String::new(), Accept::Tag(tag.to_owned()))
        });
        ranked(rows, query)
    }

    /// shortcut: reads every note on each key for `##` and `^^`; index the blocks if that gets slow.
    fn link_rows(&self, query: &str, tab: &TabItem) -> Vec<Suggestion> {
        let index = &self.knowledge.index;
        let source = tab.file_path.as_deref();
        let target = |note| index.format_link_target(note, source, self.config.settings.link_path_format);
        let recent = || {
            let mut notes: Vec<_> = index.notes().collect();
            notes.sort_by_key(|note| std::cmp::Reverse((index.modified(&note.path), &note.label)));
            notes
        };
        if let Some(query) = query.strip_prefix("##") {
            let rows = index.shown_notes().flat_map(|note| {
                let place = without_extension(note);
                self.block_rows(target(note), Some(&note.path), &place, true, true)
            });
            return ranked(rows, query);
        }
        if let Some(query) = query.strip_prefix("^^") {
            let rows = recent().into_iter().filter(|note| !index.hides(note)).flat_map(|note| {
                let place = without_extension(note);
                self.block_rows(target(note), Some(&note.path), &place, false, true)
            });
            return ranked(rows, query);
        }
        if let Some((link, shown)) = query.split_once('|') {
            let accept = Accept::Link { target: link.into(), alias: (!shown.is_empty()).then(|| shown.into()) };
            let title = if shown.is_empty() { "Texto mostrado" } else { shown };
            let row = Suggestion::new(title.into(), link.into(), accept);
            return vec![Suggestion { display: true, faint: shown.is_empty(), ..row }];
        }
        if let Some(at) = query.find(['#', '^']) {
            let (file, part) = query.split_at(at);
            let part = part.trim_start_matches('#');
            let note = source.and_then(|source| index.resolve_from(source, file)).or_else(|| index.resolve(file));
            let path = match (file.is_empty(), note) {
                (true, _) => None,
                (_, Some(note)) => Some(note.path.as_path()),
                _ => return Vec::new(),
            };
            let headings = !part.starts_with('^');
            let part = part.trim_start_matches('^').rsplit('#').next().unwrap_or_default();
            return ranked(self.block_rows(Some(file.into()), path, "", headings, false).into_iter(), part);
        }
        let mut rows = Vec::new();
        for note in recent().into_iter().chain(index.attachments()) {
            let Some(target) = target(note) else { continue };
            let excluded = index.hides(note);
            if excluded && query.is_empty() {
                continue;
            }
            let folder = note.relative_path.parent().filter(|folder| !folder.as_os_str().is_empty());
            let folder = folder.map_or(String::new(), |folder| format!("{}/", folder.display()));
            let accept = Accept::Link { target: target.clone(), alias: None };
            rows.push(Suggestion { excluded, ..Suggestion::new(note.label.clone(), folder, accept) });
            if query.is_empty() {
                continue;
            }
            for alias in index.aliases(&note.path).iter().filter(|alias| !alias.contains(['[', ']', '|', '\r', '\n'])) {
                let accept = Accept::Link { target: target.clone(), alias: Some(alias.clone()) };
                rows.push(Suggestion { display: true, excluded, ..Suggestion::new(alias.clone(), without_extension(note), accept) });
            }
        }
        let mut missing = HashSet::new();
        for link in index.notes().flat_map(|note| index.outgoing(&note.path)).filter(|link| link.resolved_path.is_none()) {
            let name = link.link.target.split(['#', '^']).next().unwrap_or_default();
            if !name.is_empty() && missing.insert(name) {
                let accept = Accept::Link { target: name.into(), alias: None };
                rows.push(Suggestion::new(name.into(), String::new(), accept));
            }
        }
        ranked(rows.into_iter(), query)
    }

    /// Headings or blocks of a note; `path` is `None` for the one being written.
    fn block_rows(&self, target: Option<String>, path: Option<&Path>, place: &str, headings: bool, global: bool) -> Vec<Suggestion> {
        let (Some(target), Some(text)) = (target, self.note_source(path)) else {
            return Vec::new();
        };
        let rows = note_blocks(&text).into_iter().filter(|block| !headings || block.heading.is_some()).map(|block| {
            let note = match &block.id {
                Some(id) if global && !headings => format!("{place} > {id}"),
                Some(id) if !headings => id.clone(),
                _ => place.to_owned(),
            };
            if !headings {
                let accept = Accept::Block { target: target.clone(), path: path.map(Path::to_owned), block: block.clone() };
                return Suggestion::new(block.text, note, accept);
            }
            let title = block.text.trim_start_matches('#').trim().to_owned();
            let accept = Accept::Link { target: format!("{target}#{}", heading_target(&title)), alias: None };
            Suggestion { heading: block.heading, ..Suggestion::new(title, note, accept) }
        });
        rows.collect()
    }

    /// Text of a note, as open in the editor or as last read from disk.
    pub(in crate::shell) fn note_source(&self, path: Option<&Path>) -> Option<String> {
        let active = self.layout.active_tab()?;
        match path {
            Some(path) if active.file_path.as_deref() != Some(path) => Some(self.knowledge.index.note_text(path)?.to_owned()),
            _ => Some(active.editor.doc.text()),
        }
    }

    pub fn handle_completion_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let mods = event.keystroke.modifiers;
        if mods.control || mods.platform || mods.alt || mods.shift {
            return false;
        }
        let Some(open) = self.knowledge.suggestions.as_mut() else {
            return false;
        };
        let count = open.rows.len();
        match event.keystroke.key.as_str() {
            "escape" => self.knowledge.suggestions = None,
            "down" | "up" if count > 0 => {
                let next = match (event.keystroke.key.as_str(), open.selected) {
                    ("down", None) => 0,
                    ("down", Some(at)) => (at + 1) % count,
                    (_, None) => count - 1,
                    (_, Some(at)) => (at + count - 1) % count,
                };
                open.selected = Some(next);
                open.scroll.scroll_to_item(next);
            }
            "down" | "up" => {}
            "enter" | "tab" => {
                if let Some(at) = open.selected {
                    self.accept_suggestion(at, cx);
                } else if count == 0 {
                    self.accept_typed_link(cx);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn accept_typed_link(&mut self, cx: &mut Context<Self>) {
        if let Some(typing) = self.layout.active_tab().and_then(typing) {
            self.write_link(&typing.query, None, cx);
        }
    }

    fn accept_suggestion(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(row) = self.knowledge.suggestions.as_ref().and_then(|open| open.rows.get(at)) else {
            return;
        };
        match row.accept.clone() {
            Accept::Link { target, alias } => self.write_link(&target, alias.as_deref(), cx),
            Accept::Tag(tag) => self.replace_typed(&format!("#{tag} "), cx),
            Accept::Command(command) => {
                self.replace_typed("", cx);
                self.execute_command(command, cx);
            }
            Accept::Block { target, path, block } => {
                let id = match &block.id {
                    Some(id) => id.clone(),
                    None => {
                        let id = new_block_id();
                        if !self.name_block(path.as_deref(), &block, &id, cx) {
                            self.knowledge.suggestions = None;
                            return;
                        }
                        id
                    }
                };
                self.write_link(&format!("{target}#^{id}"), None, cx);
            }
        }
    }

    /// Writes the id of a block in its note. The block must still read as it was listed.
    pub(in crate::shell) fn name_block(&mut self, path: Option<&Path>, block: &NoteBlock, id: &str, cx: &mut Context<Self>) -> bool {
        let active = self.layout.active_tab().and_then(|tab| tab.file_path.clone());
        let same = |text: &str| note_blocks(text).contains(block);
        let path = match path.or(active.as_deref()) {
            Some(path) => path.to_owned(),
            None => return false,
        };
        if let Some(tab) = self.layout.find_tab_by_path_mut(&path) {
            let text = tab.editor.doc.text();
            if !same(&text) {
                return false;
            }
            let named = insert_block_id(&text, block, id);
            let mark = &named[block.range.end..block.range.end + named.len() - text.len()];
            let caret = tab.editor.doc.head();
            let at = text[..block.range.end].chars().count();
            tab.editor.doc.set_cursor_char(at, false);
            tab.editor.doc.insert_text(mark);
            let moved = if at < caret { mark.chars().count() } else { 0 };
            tab.editor.doc.set_cursor_char(caret + moved, false);
            tab.editor.ensure_syntax_up_to_date();
            let id = tab.id;
            let text = tab.editor.doc.text();
            self.layout.sync_same_file_tabs(id, &path, &text);
            self.schedule_autosave(id, path, cx);
            return true;
        }
        let root = self.explorer.vault_root.as_deref();
        let Some(text) = root.and_then(|root| load_search_hit(root, &path)).filter(|text| same(text)) else {
            return false;
        };
        if let Err(error) = std::fs::write(&path, insert_block_id(&text, block, id)) {
            self.explorer.status_notice = Some(format!("No se pudo crear el enlace al bloque: {error}"));
            return false;
        }
        self.refresh_explorer_tree(cx);
        true
    }

    fn write_link(&mut self, target: &str, alias: Option<&str>, cx: &mut Context<Self>) {
        let keep_alias = self.layout.active_tab().and_then(typing).is_some_and(|typing| typing.alias_follows);
        let link = if keep_alias {
            format!("[[{target}")
        } else {
            let source = self.layout.active_tab().and_then(|tab| tab.file_path.as_deref());
            let found = source.map_or_else(|| self.knowledge.index.resolve(target), |source| self.knowledge.index.resolve_from(source, target));
            let note = found.is_some_and(|file| is_markdown_file(&file.path));
            format_generated_link(target, alias, note, self.config.settings.use_wikilinks)
        };
        self.replace_typed(&link, cx);
    }

    fn replace_typed(&mut self, text: &str, cx: &mut Context<Self>) {
        self.knowledge.suggestions = None;
        let Some(tab) = self.layout.active_tab_mut() else {
            return;
        };
        let Some(typing) = typing(tab) else {
            return;
        };
        tab.editor.doc.set_cursor_char(typing.chars.start, false);
        tab.editor.doc.set_cursor_char(typing.chars.end, true);
        tab.editor.doc.insert_text(text);
        tab.editor.ensure_syntax_up_to_date();
        let id = tab.id;
        if let Some(path) = tab.file_path.clone() {
            let text = tab.editor.doc.text();
            self.layout.sync_same_file_tabs(id, &path, &text);
            self.schedule_autosave(id, path, cx);
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub fn render_link_suggestions(&self, theme: &AppTheme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.knowledge.suggestions.as_ref()?;
        if !self.active_tab_is_editable()
            || self.editing_search
            || self.explorer.renaming.is_some()
            || self.knowledge.filter_focused.is_some()
            || self.knowledge.property_editor.is_some()
            || self.prompt.is_some()
            || self.active_modal.is_some()
            || self.explorer.renaming.is_some()
            || self.dialog.is_some()
        {
            return None;
        }
        let tab = self.layout.active_tab()?;
        let typing = typing(tab).filter(|typing| typing.id == open.id)?;
        let position = tab.editor.position_of(typing.anchor, theme, window)?.bottom_left();
        if !tab.editor.scroll.bounds().contains(&position) {
            return None;
        }
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let rows = open.rows.iter().enumerate().map(|(index, row)| {
            div()
                .id(("suggestion", index))
                .flex()
                .items_center()
                .justify_between()
                .mb(px(1.))
                .py(px(6.))
                .px(px(12.))
                .rounded(theme.radius.s)
                .when(open.selected == Some(index), |el| el.bg(hover))
                .child(
                    div()
                        .min_w(px(0.))
                        .child(
                            div()
                                .when(row.faint, |el| el.text_color(colors.text_faint))
                                .child(bold_matches(&row.title, &row.marks)),
                        )
                        .when(!row.note.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_color(colors.text_muted)
                                    .text_size(theme.typography.ui_smaller)
                                    .line_height(px(15.6))
                                    .child(row.note.clone()),
                            )
                        }),
                )
                .when(!row.keys.is_empty(), |el| {
                    let pills = row.keys.iter().cloned().map(|keys| crate::shell::prompt::pill(keys, theme));
                    el.child(div().flex().flex_none().gap(px(4.)).children(pills))
                })
                .children(row.heading.map(|level| {
                    div().flex_none().ml(px(12.)).mr(px(4.)).text_color(colors.text_muted).child(format!("H{level}"))
                }))
                .when(row.display, |el| {
                    let icon = obsidian_icon(ObsidianIcon::Forward, px(16.), colors.text_muted);
                    el.child(div().flex_none().ml(px(12.)).mr(px(4.)).child(icon))
                })
                .on_mouse_move(cx.listener(move |shell, _, _, cx| {
                    if let Some(open) = shell.knowledge.suggestions.as_mut()
                        && open.selected != Some(index)
                    {
                        open.selected = Some(index);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |shell, _, _, cx| shell.accept_suggestion(index, cx)))
        });
        let panel = div()
            .occlude()
            .flex()
            .flex_col()
            .max_w(px(500.))
            .when(open.hints, |el| el.w(px(500.)))
            .max_h(px(300.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .shadow(theme.shadow_s())
            .text_color(colors.text_normal)
            .text_size(theme.typography.ui_medium)
            .line_height(px(19.5))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id("suggestions")
                    .flex_shrink()
                    .min_h(px(0.))
                    .p(px(6.))
                    .children(rows)
                    .when(open.rows.is_empty(), |el| {
                        el.child(div().py(px(6.)).px(px(12.)).mb(px(1.)).text_color(colors.text_muted).child(open.empty))
                    })
                    .scrollable(&open.scroll, theme),
            )
            .when(open.hints, |el| el.child(key_hints(&LINK_HINTS, theme)));
        let position = position + point(px(0.), px(3.));
        Some(
            deferred(anchored().position(position).snap_to_window().child(panel))
                .with_priority(2)
                .into_any_element(),
        )
    }
}

pub(super) const LINK_HINTS: [(&str, &str); 3] = [
    ("#", "para enlazar el encabezado"),
    ("^", "para enlazar bloques"),
    ("|", "para cambiar el texto mostrado"),
];

pub(in crate::shell) fn key_hints(hints: &[(&'static str, &'static str)], theme: &AppTheme) -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .justify_center()
        .gap(px(12.))
        .p(px(8.))
        .text_color(theme.colors.text_muted)
        .text_size(px(12.))
        .line_height(px(15.6))
        .whitespace_nowrap()
        .children(hints.iter().map(|(keys, action)| {
            div()
                .flex()
                .gap(px(4.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(*keys))
                .child(*action)
        }))
}
