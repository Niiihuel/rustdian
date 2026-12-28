//! The windows that choose from a list while typing: notes, commands and folders (Fase 4 spec, §5).

use std::cmp::Reverse;

use gpui::{Modifiers, ScrollHandle, Size, deferred};
use rustdian_core::knowledge::NoteBlock;
use rustdian_core::{name_key, Excluded, FileTreeNode, VaultFileEntry, fuzzy_match};

use super::explorer_pick::fits;
use super::knowledge_ui::{bold_matches, key_hints, round_clear_button};
use super::*;
use crate::command_modal::{ALL_COMMANDS, format_hotkey};
use crate::text_field::{FieldKey, FieldText, TextField};

/// The original shows at most this many rows.
const MAX_ROWS: usize = 100;
const MAX_RECENT: usize = 10;
const MAX_RECENT_NOTES: usize = 25;

/// What goes in a card of a board or behind a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardFiles {
    Notes,
    Media,
    Pictures,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PromptKind {
    Files,
    Commands,
    /// The command that goes first in the palette, asked from the settings.
    Pin,
    /// The folder for this file or folder.
    Move(Vec<PathBuf>),
    /// The note that takes this part of the open one.
    Extract(std::ops::Range<usize>),
    /// The note to insert in the open one.
    Template,
    /// The note that absorbs this one.
    Merge(PathBuf),
    /// The image that takes the place of another one: its tab and where it is in the note.
    Swap(usize, std::ops::Range<usize>),
    /// The file of a card in the board of this tab: a note, or anything else.
    Card { tab: usize, what: CardFiles },
    /// A heading or a block of the note of a card.
    Narrow { tab: usize, card: String, blocks: bool },
    /// A group of the board to look at.
    Group(usize),
    Vault,
    Theme,
    /// A layout saved by name, keeping the one in use before if asked.
    Layout { save_first: bool },
}

pub(super) struct Prompt {
    pub kind: PromptKind,
    field: TextField,
    selected: usize,
    notice: Option<String>,
    scroll: ScrollHandle,
}

#[derive(Debug, Clone)]
enum Accept {
    File(PathBuf),
    NewNote(String),
    Command(CommandDescriptor),
    Folder(PathBuf),
    Vault(PathBuf),
    Layout(String),
    /// A heading or a block of a note, or all of it.
    Part(Option<NoteBlock>),
    /// A group, by its name in the board.
    Group(String),
    Theme,
}

#[derive(Debug, Clone)]
struct Row {
    title: String,
    /// Characters of the title that match what was typed.
    marks: Vec<usize>,
    /// Where the name starts, after its folders, in characters.
    name_at: usize,
    keys: Vec<String>,
    /// A second line.
    note: String,
    /// The row is not in the vault yet.
    new: bool,
    /// The one in use.
    active: bool,
    /// An excluded file, which goes last.
    excluded: bool,
    accept: Accept,
}

impl Row {
    fn new(title: String, accept: Accept) -> Self {
        let name_at = match accept {
            Accept::Command(_) => 0,
            _ => title.char_indices().enumerate().filter(|(_, (_, ch))| *ch == '/').last().map_or(0, |(at, _)| at + 1),
        };
        Self { title, marks: Vec::new(), name_at, keys: Vec::new(), note: String::new(), new: false, active: false, excluded: false, accept }
    }
}

/// `.suggestion-hotkey`
pub(super) fn pill(text: String, theme: &AppTheme) -> gpui::Div {
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(24.))
        .bg(theme.colors.background_modifier_hover)
        .text_size(px(12.))
        .line_height(px(15.6))
        .child(text)
}

/// The label of the one in use.
pub(super) fn active_flair(theme: &AppTheme) -> gpui::Div {
    div()
        .flex_none()
        .ml(px(8.))
        .h(px(16.))
        // The original spreads its letters.
        .w(px(47.1))
        .text_center()
        .py(px(2.))
        .rounded(px(4.))
        .bg(theme.colors.interactive_accent)
        .text_color(gpui::white())
        .text_size(px(10.))
        .line_height(px(12.))
        .child("ACTIVA")
}

/// Puts a file first among the recent ones, which keep some of each kind.
fn remember_file(recent: &mut Vec<PathBuf>, path: PathBuf) {
    recent.retain(|other| *other != path);
    recent.insert(0, path);
    let mut left = [MAX_RECENT_NOTES, MAX_RECENT, MAX_RECENT, MAX_RECENT];
    recent.retain(|path| {
        let left = &mut left[match path {
            path if is_markdown_file(path) => 0,
            path if super::canvas_ui::is_board(path) => 1,
            path if rustdian_core::is_image_file(path) => 2,
            _ => 3,
        }];
        let fits = *left > 0;
        *left = left.saturating_sub(1);
        fits
    });
}

/// The rows that match: names go before folders, then the earliest and shortest ones.
fn ranked(rows: impl Iterator<Item = Row>, query: &str) -> Vec<Row> {
    let mut found: Vec<_> = rows
        .filter_map(|mut row| {
            let name: String = row.title.chars().skip(row.name_at).collect();
            let hit = fuzzy_match(&name, query);
            let (hit, bonus, offset) = match hit {
                Some(hit) => (hit, 1000, row.name_at),
                None => (fuzzy_match(&row.title, query)?, 0, 0),
            };
            let first = hit.matched_char_indices.first().copied();
            row.marks = hit.matched_char_indices.iter().map(|at| at + offset).collect();
            Some(((Reverse(hit.score + bonus), first, name.chars().count()), row))
        })
        .collect();
    if !query.is_empty() {
        found.sort_by_key(|(key, row)| (row.excluded, *key));
    }
    found.truncate(MAX_ROWS);
    found.into_iter().map(|(_, row)| row).collect()
}

/// The folder, inside the vault, and the name of a note written as a path.
fn note_place(query: &str) -> Option<(PathBuf, &str)> {
    let (folder, name) = query.trim().rsplit_once('/').unwrap_or(("", query));
    Some((folder_place(folder)?, switcher_note_stem(name)?))
}

/// A folder written by hand, unless it leaves the vault or is hidden.
fn folder_place(text: &str) -> Option<PathBuf> {
    let parts = text.split('/').map(str::trim).filter(|part| !part.is_empty());
    parts
        .map(|part| (!part.starts_with('.') && !part.contains(['\\', '\0', ':'])).then_some(part))
        .collect()
}

impl AppShell {
    pub(super) fn open_prompt(&mut self, kind: PromptKind, cx: &mut Context<Self>) {
        if self.screen != AppScreen::Workspace {
            return;
        }
        self.close_all_popups();
        self.active_modal = None;
        self.finish_name_edit(cx);
        self.editing_search = false;
        self.prompt = Some(Prompt {
            kind,
            field: TextField::default(),
            selected: 0,
            notice: None,
            scroll: ScrollHandle::new(),
        });
        self.take_focus = true;
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub(super) fn pick_command(&mut self, cx: &mut Context<Self>) {
        // Over the settings, which stay open.
        self.prompt = Some(Prompt { kind: PromptKind::Pin, field: TextField::default(), selected: 0, notice: None, scroll: ScrollHandle::new() });
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Asks for the note that takes a section, with its name written, or the selection.
    pub(super) fn choose_extract(&mut self, section: bool, cx: &mut Context<Self>) {
        let Some(range) = self.extractable(section) else { return };
        let name = self.heading_at_caret().filter(|_| section).map(|(_, name)| name.replace(['/', '\\', ':'], " "));
        self.open_prompt(PromptKind::Extract(range), cx);
        if let (Some(prompt), Some(name)) = (&mut self.prompt, name) {
            prompt.field = TextField::new(name);
        }
    }

    pub(super) fn close_prompt(&mut self, cx: &mut Context<Self>) {
        if self.prompt.take().is_some() {
            cx.notify();
        }
    }

    /// Remembers a note when another one takes its place.
    pub(super) fn track_recent_notes(&mut self, cx: &mut Context<Self>) {
        let current = self.layout.active_file_path().map(Path::to_path_buf);
        if current.is_none() || current == self.last_note {
            return;
        }
        if let Some(opened) = current.clone() {
            self.note_changed(opened, cx);
        }
        // Opening something else ends what was picked in the explorer.
        if current != self.explorer.picks.focus {
            self.explorer.picks.rows.clear();
        }
        if let Some(left) = std::mem::replace(&mut self.last_note, current) {
            remember_file(&mut self.recent_notes, left);
        }
    }

    /// The files of the vault were listed again. The new ones are also recent.
    pub(super) fn set_files(&mut self, files: Vec<VaultFileEntry>) {
        let before: HashSet<_> = self.switcher_files.iter().map(|file| file.path.as_path()).collect();
        for made in files.iter().filter(|file| !before.is_empty() && !before.contains(file.path.as_path())) {
            remember_file(&mut self.recent_notes, made.path.clone());
        }
        self.switcher_files = files;
    }

    /// A file or a folder goes on being recent with its new path.
    pub(super) fn recent_moved(&mut self, from: &Path, to: &Path) {
        let listed = self.switcher_files.iter_mut().map(|file| &mut file.path);
        for path in self.recent_notes.iter_mut().chain(&mut self.last_note).chain(&mut self.readonly_boards).chain(listed) {
            if let Ok(rest) = path.strip_prefix(from) {
                *path = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
            }
        }
    }

    /// The files of `kind`, or those that the settings of the switcher ask for.
    fn file_rows(&self, query: &str, kind: Option<fn(&Path) -> bool>) -> Vec<Row> {
        let settings = &self.config.settings;
        let excluded = Excluded::new(&settings.excluded);
        let wanted = |file: &VaultFileEntry| {
            rustdian_core::is_document_file(&file.path) || if rustdian_core::is_listed_file(&file.path) { settings.switcher_attachments } else { settings.switcher_all_types }
        };
        let files: Vec<_> = self.switcher_files.iter().filter(|file| kind.map_or_else(|| wanted(file), |kind| kind(&file.path))).collect();
        let row = |file: &VaultFileEntry| {
            let path = file.relative_path.replace('\\', "/");
            let title = if is_markdown_file(&file.path) { path[..path.len() - 3].to_owned() } else { path };
            let excluded = excluded.contains(&file.relative_path.replace('\\', "/"));
            Row { excluded, ..Row::new(title, Accept::File(file.path.clone())) }
        };
        let recent: Vec<&VaultFileEntry> =
            self.recent_notes.iter().filter_map(|path| files.iter().copied().find(|file| file.path == *path)).collect();
        if query.is_empty() {
            return recent.into_iter().take(MAX_RECENT).map(row).filter(|row| !row.excluded).collect();
        }
        let others = files.iter().copied().filter(|file| !self.recent_notes.contains(&file.path));
        let index = &self.knowledge.index;
        let mut missing = HashSet::new();
        let linked = index
            .notes()
            .flat_map(|note| index.outgoing(&note.path))
            .filter(|link| kind.is_none() && !settings.switcher_existing_only && link.resolved_path.is_none())
            .filter_map(|link| {
                let name = link.link.target.split('#').next().unwrap_or_default();
                (!name.is_empty() && missing.insert(name)).then(|| Row::new(name.into(), Accept::NewNote(name.into())))
            });
        let files = recent.iter().copied().chain(others);
        ranked(files.map(row).chain(linked), query)
    }

    fn palette_rows(&self, pinning: bool, query: &str) -> Vec<Row> {
        let pinned = &self.config.settings.pinned_commands;
        let place = |key: &String| pinned.iter().position(|pinned| pinned == key).unwrap_or(usize::MAX);
        let mut rows: Vec<_> = ALL_COMMANDS
            .iter()
            .filter(|command| if pinning { !pinned.contains(&command.config_key()) } else { self.offers(command.id) })
            .map(|command| Row {
                keys: command
                    .effective_hotkeys(&self.config.settings)
                    .iter()
                    .map(|keys| format_hotkey(keys).replace('+', " + "))
                    .collect(),
                ..Row::new(command.full_label(), Accept::Command(*command))
            })
            .collect();
        rows.sort_by_cached_key(|row| {
            let Accept::Command(command) = &row.accept else { unreachable!() };
            (place(&command.config_key()), name_key(&row.title))
        });
        ranked(rows.into_iter(), query)
    }

    /// The commands offered after a `/`: name, letters that match, keys and command.
    pub(super) fn command_rows(&self, query: &str) -> Vec<(String, Vec<usize>, Vec<String>, CommandId)> {
        let rows = self.palette_rows(false, query).into_iter();
        rows.filter_map(|row| match row.accept {
            Accept::Command(command) => Some((row.title, row.marks, row.keys, command.id)),
            _ => None,
        })
        .collect()
    }

    fn prompt_rows(&self, prompt: &Prompt) -> Vec<Row> {
        let query = prompt.field.text().trim();
        match &prompt.kind {
            PromptKind::Files => {
                let mut rows = self.file_rows(query, None);
                if rows.is_empty() && !query.is_empty() {
                    rows.push(Row { new: true, ..Row::new(query.into(), Accept::NewNote(query.into())) });
                }
                rows
            }
            PromptKind::Template => {
                let Some(folder) = self.template_folder() else { return Vec::new() };
                let inside = |file: &&VaultFileEntry| is_markdown_file(&file.path) && file.path.starts_with(&folder);
                let name = |path: &Path| path.strip_prefix(&folder).unwrap_or(path).with_extension("").display().to_string();
                let rows = self.switcher_files.iter().filter(inside);
                ranked(rows.map(|file| Row::new(name(&file.path), Accept::File(file.path.clone()))), query)
            }
            PromptKind::Swap(..) | PromptKind::Card { what: CardFiles::Pictures, .. } => {
                let images = self.switcher_files.iter().filter(|file| rustdian_core::is_image_file(&file.path));
                ranked(images.map(|file| Row::new(file.relative_path.replace('\\', "/"), Accept::File(file.path.clone()))), query)
            }
            PromptKind::Card { what, .. } => self.file_rows(query, Some(match what {
                CardFiles::Notes => rustdian_core::is_document_file,
                _ => |path| rustdian_core::is_listed_file(path) && !is_markdown_file(path),
            })),
            PromptKind::Narrow { tab, card, blocks } => {
                let (file, parts) = self.card_parts(*tab, card, *blocks);
                let whole = query.is_empty().then(|| Row { note: file, ..Row::new("Mostrar el archivo completo".into(), Accept::Part(None)) });
                let parts = parts.into_iter().map(|part| {
                    let title = if *blocks { part.text.clone() } else { part.text.trim_start_matches('#').trim().to_owned() };
                    let note = part.id.clone().filter(|_| *blocks).unwrap_or_default();
                    Row { name_at: 0, note, ..Row::new(title, Accept::Part(Some(part))) }
                });
                whole.into_iter().chain(ranked(parts, query)).collect()
            }
            PromptKind::Group(tab) => ranked(self.board_groups(*tab).into_iter().map(|(id, label)| Row { name_at: 0, ..Row::new(label, Accept::Group(id)) }), query),
            PromptKind::Vault => {
                let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let current = self.explorer.vault_root.as_deref();
                let rows = self.config.recent_vaults.iter().map(|path| Row {
                    active: Some(path.as_path()) == current,
                    ..Row::new(name(path), Accept::Vault(path.clone()))
                });
                ranked(rows, query)
            }
            PromptKind::Layout { .. } => {
                let layouts = self.layouts();
                let rows = layouts.saved.iter().map(|saved| Row {
                    active: saved.name == layouts.active,
                    name_at: 0,
                    ..Row::new(saved.name.clone(), Accept::Layout(saved.name.clone()))
                });
                ranked(rows, query)
            }
            PromptKind::Theme => ranked([Row { active: true, ..Row::new("Por defecto".into(), Accept::Theme) }].into_iter(), query),
            PromptKind::Merge(path) => {
                let mut rows = self.file_rows(query, Some(is_markdown_file));
                rows.retain(|row| !matches!(&row.accept, Accept::File(file) if file == path));
                rows
            }
            PromptKind::Extract(_) => {
                let mut rows = self.file_rows(query, Some(is_markdown_file));
                rows.retain(|row| !matches!(&row.accept, Accept::File(file) if Some(file.as_path()) == self.layout.active_file_path()));
                if rows.is_empty() && !query.is_empty() {
                    rows.push(Row { new: true, ..Row::new(query.into(), Accept::NewNote(query.into())) });
                }
                rows
            }
            PromptKind::Commands | PromptKind::Pin => self.palette_rows(prompt.kind == PromptKind::Pin, query),
            PromptKind::Move(paths) => {
                let Some(root) = self.explorer.vault_root.as_deref() else { return Vec::new() };
                let mut folders = vec![root.to_path_buf()];
                FileTreeNode::collect_folder_paths(&self.explorer.tree, &mut folders);
                folders.retain(|folder| paths.iter().all(|path| fits(path, folder)));
                let rows = folders.into_iter().map(|folder| {
                    let name = folder.strip_prefix(root).unwrap_or(&folder).display().to_string().replace('\\', "/");
                    Row::new(if name.is_empty() { "/".into() } else { name }, Accept::Folder(folder))
                });
                let mut rows = ranked(rows, query);
                if rows.is_empty()
                    && let Some(folder) = folder_place(query)
                {
                    rows.push(Row { new: true, ..Row::new(query.into(), Accept::Folder(root.join(folder))) });
                }
                rows
            }
        }
    }

    pub(super) fn handle_prompt_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = &self.prompt else { return };
        let rows = self.prompt_rows(prompt);
        let selected = prompt.selected.min(rows.len().saturating_sub(1));
        match event.keystroke.key.as_str() {
            "escape" => self.close_prompt(cx),
            "up" if !rows.is_empty() => self.select_prompt_row((selected + rows.len() - 1) % rows.len(), true, cx),
            "down" if !rows.is_empty() => self.select_prompt_row((selected + 1) % rows.len(), true, cx),
            "enter" => {
                let row = rows.into_iter().nth(selected);
                self.accept_prompt(row, event.keystroke.modifiers, window, cx);
            }
            _ => {
                let Some(prompt) = &mut self.prompt else { return };
                if let FieldKey::Changed = prompt.field.key(event, cx) {
                    prompt.selected = 0;
                    prompt.notice = None;
                    prompt.scroll.scroll_to_item(0);
                }
                self.reset_caret_blink(cx);
                cx.notify();
            }
        }
    }

    fn select_prompt_row(&mut self, at: usize, scroll: bool, cx: &mut Context<Self>) {
        if let Some(prompt) = &mut self.prompt {
            prompt.selected = at;
            prompt.notice = None;
            if scroll {
                prompt.scroll.scroll_to_item(at);
            }
            cx.notify();
        }
    }

    fn accept_prompt(&mut self, row: Option<Row>, mods: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = &self.prompt else { return };
        let query = prompt.field.text().trim().to_owned();
        let accept = row.map(|row| row.accept);
        match (prompt.kind.clone(), accept) {
            (PromptKind::Files, _) if mods.shift && !query.is_empty() => self.create_written_note(&query, mods, cx),
            (PromptKind::Files, Some(Accept::File(path))) => self.open_prompt_file(path, mods, cx),
            (PromptKind::Files, Some(Accept::NewNote(name))) => self.create_written_note(&name, mods, cx),
            (PromptKind::Template, Some(Accept::File(path))) => {
                self.close_prompt(cx);
                self.insert_template(&path, cx);
            }
            (PromptKind::Swap(tab, range), Some(Accept::File(path))) => {
                self.close_prompt(cx);
                let source = self.layout.find_tab_by_id(tab).and_then(|tab| tab.file_path.as_deref());
                let Some(link) = self.link_to(&path, source) else { return };
                self.change_image(tab, |editor| {
                    editor.replace_image(&range, &format!("!{link}"));
                }, cx);
            }
            (PromptKind::Card { tab, what: CardFiles::Notes }, _) if mods.shift && !query.is_empty() => {
                if let Some(path) = self.written_note_path(&query) {
                    let folder = path.parent().unwrap_or(&path);
                    let made = std::fs::create_dir_all(folder).map_err(rustdian_core::CoreError::from).and_then(|()| {
                        rustdian_core::create_note_if_missing(folder, &path.file_stem().unwrap_or_default().to_string_lossy())
                    });
                    match made {
                        Ok(path) => {
                            self.close_prompt(cx);
                            self.refresh_explorer_tree(cx);
                            self.place_card_file(tab, &path, cx);
                        }
                        Err(error) => self.prompt_notice(format!("No se pudo crear la nota: {error}"), cx),
                    }
                }
            }
            (PromptKind::Card { tab, .. }, Some(Accept::File(path))) => {
                self.close_prompt(cx);
                self.place_card_file(tab, &path, cx);
            }
            (PromptKind::Narrow { tab, card, blocks }, Some(Accept::Part(part))) => {
                self.close_prompt(cx);
                self.narrow_card(tab, &card, part, blocks, cx);
            }
            (PromptKind::Group(tab), Some(Accept::Group(group))) => {
                self.close_prompt(cx);
                self.show_group(tab, &group, cx);
            }
            (PromptKind::Vault, Some(Accept::Vault(path))) => {
                self.close_prompt(cx);
                if self.explorer.vault_root.as_ref() != Some(&path) && self.save_open_notes(cx) {
                    self.open_vault_path(path, false, cx);
                }
            }
            (PromptKind::Layout { save_first }, Some(Accept::Layout(name))) => {
                self.close_prompt(cx);
                self.load_layout(&name, save_first, cx);
            }
            (PromptKind::Theme, Some(_)) => self.close_prompt(cx),
            (PromptKind::Pin, Some(Accept::Command(command))) => {
                self.close_prompt(cx);
                self.change_settings(cx, |settings| settings.pinned_commands.push(command.config_key()));
            }
            (PromptKind::Commands, Some(Accept::Command(command))) => {
                self.close_prompt(cx);
                self.activate_palette_command(command, window, cx);
            }
            (PromptKind::Move(paths), accept) => {
                let written = self.explorer.vault_root.as_deref().zip(folder_place(&query));
                let written = written.map(|(root, folder)| root.join(folder));
                let folder = match accept {
                    Some(Accept::Folder(folder)) if !mods.shift => Some(folder),
                    _ => written.filter(|_| !query.is_empty()),
                };
                if let Some(folder) = folder {
                    self.close_prompt(cx);
                    self.move_all(paths, &folder, cx);
                }
            }
            (PromptKind::Extract(range), accept) => {
                let into = match accept {
                    Some(Accept::File(file)) if !mods.secondary() => Some(file),
                    _ => self.written_note_path(&query),
                };
                if let Some(into) = into {
                    self.close_prompt(cx);
                    self.extract_into(range, into, mods.shift, cx);
                }
            }
            (PromptKind::Merge(path), accept) => {
                let into = match accept {
                    _ if mods.secondary() => self.written_note_path(&query),
                    Some(Accept::File(file)) => Some(file),
                    _ => None,
                };
                if let Some(into) = into {
                    self.close_prompt(cx);
                    self.request_merge(path, into, mods.shift, cx);
                }
            }
            _ => {}
        }
    }

    fn open_prompt_file(&mut self, path: PathBuf, mods: Modifiers, cx: &mut Context<Self>) {
        // Recheck cached entries: a file or one of its parents may have been replaced.
        let visible = self.explorer.vault_root.as_ref().is_some_and(|root| {
            path.starts_with(root)
                && path.ancestors().take_while(|part| part != root).enumerate().all(|(depth, part)| {
                    std::fs::symlink_metadata(part)
                        .is_ok_and(|meta| if depth == 0 { meta.is_file() } else { meta.is_dir() })
                })
        });
        if !visible {
            self.prompt_notice("El archivo ya no está disponible.".into(), cx);
        } else {
            self.close_prompt(cx);
            if mods.secondary() && mods.alt {
                self.explorer_open_file_to_right(path, cx);
            } else {
                self.explorer_open_file(path, mods.secondary(), cx);
            }
        }
    }

    fn prompt_notice(&mut self, notice: String, cx: &mut Context<Self>) {
        if let Some(prompt) = &mut self.prompt {
            prompt.notice = Some(notice);
            cx.notify();
        }
    }

    /// Where a note written as a path goes: a name alone, to the folder for new notes.
    fn written_note_path(&self, query: &str) -> Option<PathBuf> {
        let (folder, name) = note_place(query)?;
        let folder = if folder.as_os_str().is_empty() {
            self.new_note_directory()?
        } else {
            self.explorer.vault_root.as_deref()?.join(folder)
        };
        Some(folder.join(format!("{name}.md")))
    }

    fn create_written_note(&mut self, query: &str, mods: Modifiers, cx: &mut Context<Self>) {
        let Some(path) = self.written_note_path(query) else {
            self.prompt_notice("El nombre de la nota no es válido.".into(), cx);
            return;
        };
        let (folder, name) = (path.parent().unwrap_or(&path), path.file_stem().unwrap_or_default().to_string_lossy());
        let created = std::fs::create_dir_all(folder)
            .map_err(rustdian_core::CoreError::from)
            .and_then(|()| rustdian_core::create_note_if_missing(folder, &name));
        match created {
            Ok(created) => {
                self.explorer.status_notice = None;
                self.refresh_explorer_tree(cx);
                self.open_prompt_file(created, Modifiers { shift: false, ..mods }, cx);
                if let Some(tab) = self.layout.active_tab_mut() {
                    tab.view_mode = ViewMode::LivePreview;
                }
            }
            Err(error) => {
                self.prompt_notice(format!("No se pudo crear la nota: {error}"), cx);
            }
        }
    }

    pub(super) fn render_prompt(&self, viewport: Size<Pixels>, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.prompt.as_ref()?;
        let colors = &theme.colors;
        let rows = self.prompt_rows(prompt);
        let selected = prompt.selected.min(rows.len().saturating_sub(1));
        const TO_NEW_TAB: (&str, &str) = ("ctrl ↵", "para abrir en una nueva pestaña");
        let (placeholder, empty, hints): (_, _, &[_]) = match prompt.kind {
            PromptKind::Files => (
                "Escriba el nombre del archivo para cambiar o crear...",
                "No se encontraron archivos.",
                &[TO_NEW_TAB, ("ctrl alt ↵", "para abrir a la derecha"), ("shift ↵", "para crear")],
            ),
            PromptKind::Commands | PromptKind::Pin => ("Selecciona un comando...", "No se encontraron comandos.", &[]),
            PromptKind::Move(_) => {
                ("Escriba el nombre de una carpeta", "No se encontraron carpetas.", &[("shift ↵", "para crear")])
            }
            PromptKind::Swap(..) => ("Seleccionar el archivo a insertar", "No se encontraron resultados.", &[]),
            PromptKind::Card { what: CardFiles::Notes, .. } => ("Tipea para buscar...", "No se encontraron notas. Presione Enter para crear una nueva.", &[("shift ↵", "para crear")]),
            PromptKind::Card { what: CardFiles::Media, .. } => ("Tipea para buscar...", "No se encontraron archivos multimedia.", &[]),
            PromptKind::Card { what: CardFiles::Pictures, .. } => ("Tipea para buscar...", "No se encontraron imágenes.", &[]),
            PromptKind::Narrow { .. } => ("Escriba el nombre del encabezado", "No se encontró la sección", &[]),
            PromptKind::Group(_) => ("Saltar a un grupo", "No se encontraron grupos", &[]),
            PromptKind::Vault => ("Cambiar bóveda...", "No se encontraron resultados.", &[]),
            PromptKind::Layout { .. } => ("Escriba el nombre de la disposición...", "No se han encontrado disposiciones guardadas.", &[]),
            PromptKind::Theme => ("", "No se encontraron resultados.", &[]),
            PromptKind::Template => ("Escriba el nombre de una plantilla...", "No se encontraron plantillas.", &[]),
            PromptKind::Extract(_) => (
                "Seleccione el archivo en el que combinar...",
                "No se encontraron archivos.",
                &[("ctrl ↵", "para crear nuevo"), ("shift ↵", "mover arriba")],
            ),
            PromptKind::Merge(_) => (
                "Seleccione el archivo en el que combinar...",
                "No se encontraron archivos.",
                &[("ctrl ↵", "para crear nuevo"), ("shift ↵", "para combinar arriba")],
            ),
        };
        let view = cx.entity();
        let field = FieldText {
            id: "prompt-text".into(),
            field: prompt.field.clone(),
            placeholder: placeholder.into(),
            focused: true,
            caret_visible: self.caret_visible,
            placeholder_color: colors.text_faint,
            caret_color: colors.caret_color,
            selection_color: colors.selection_background,
            on_press: std::rc::Rc::new(move |at, extend, clicks, _, cx| {
                view.update(cx, |shell, cx| {
                    if let Some(prompt) = &mut shell.prompt {
                        prompt.field.press(at, extend, clicks);
                    }
                    shell.reset_caret_blink(cx);
                    cx.notify();
                })
            }),
        };
        let nothing = rows.is_empty() || (matches!(prompt.kind, PromptKind::Move(_)) && rows[0].new);
        let hover = colors.background_modifier_hover;
        let accent_note = prompt.kind == PromptKind::Files;
        let rows = rows.into_iter().enumerate().map(|(at, row)| {
            const CREATE: &str = "Presione Enter para crear";
            let aux = match (row.new, accent_note) {
                (true, true) => {
                    vec![div().text_size(px(12.)).line_height(px(15.6)).text_color(colors.interactive_accent).child(CREATE)]
                }
                (true, false) => vec![pill(CREATE.into(), theme)],
                _ => match (&row.accept, &prompt.kind) {
                    (Accept::Part(None), _) => vec![div().mr(px(4.)).child(obsidian_icon(ObsidianIcon::Forward, px(16.), colors.text_muted))],
                    (Accept::Part(Some(NoteBlock { heading: Some(level), .. })), PromptKind::Narrow { blocks: false, .. }) => {
                        vec![div().mr(px(4.)).text_color(colors.text_muted).child(format!("H{level}"))]
                    }
                    _ => row.keys.iter().cloned().map(|keys| pill(keys, theme)).collect(),
                },
            };
            let note = (!row.note.is_empty()).then(|| {
                div().truncate().text_color(colors.text_muted).text_size(theme.typography.ui_smaller).line_height(px(15.6)).child(row.note.clone())
            });
            div()
                .id(("prompt-row", at))
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .h(px(if note.is_some() { 47.1 } else { 31.55 }))
                .mb(px(1.))
                .px(px(12.))
                .rounded(px(4.))
                .when(at == selected, |el| el.bg(hover))
                .when(row.excluded, |el| el.text_color(colors.text_muted))
                .child(
                    div().flex().min_w_0().child(div().min_w_0().child(div().truncate().child(bold_matches(&row.title, &row.marks))).children(note)).when(row.active, |el| {
                        el.child(active_flair(theme).mt(px(2.4)))
                    }),
                )
                .child(div().flex().flex_none().gap(px(4.)).children(aux))
                .on_mouse_move(cx.listener(move |shell, _, _, cx| {
                    if shell.prompt.as_ref().is_some_and(|prompt| prompt.selected != at) {
                        shell.select_prompt_row(at, false, cx);
                    }
                }))
                .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, window, cx| {
                    shell.accept_prompt(Some(row.clone()), event.modifiers(), window, cx);
                }))
        });
        let notice = prompt.notice.clone().map(|notice| div().px(px(24.)).pt(px(12.)).text_color(colors.text_muted).child(notice));
        let card = div()
            .id("prompt")
            .flex()
            .flex_col()
            .w(px(700.))
            .max_w(viewport.width * 0.8)
            .max_h(viewport.height * 0.7)
            .rounded(theme.radius.l)
            .border_1()
            .border_color(colors.background_modifier_border_hover)
            .bg(colors.background_primary)
            .shadow(theme.modal_shadow())
            .overflow_hidden()
            .text_size(px(15.))
            .line_height(px(19.5))
            .text_color(colors.text_normal)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(49.))
                    .pt(px(1.))
                    .pl(px(24.))
                    .pr(px(48.))
                    .border_b_1()
                    .border_color(colors.background_secondary)
                    .cursor_text()
                    .child(field)
                    .child(round_clear_button("prompt-clear", 17., 14., theme).right(px(21.5)).on_click(cx.listener(
                        |shell, _, _, cx| {
                            if let Some(prompt) = &mut shell.prompt {
                                prompt.field = TextField::default();
                            }
                            shell.select_prompt_row(0, true, cx);
                            shell.reset_caret_blink(cx);
                        },
                    ))),
            )
            .children(notice)
            .child(
                div()
                    .id("prompt-rows")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p(px(12.))
                    .children(rows)
                    .when(nothing, |el| {
                        let empty = div().flex_none().text_center().text_color(colors.text_muted).child(empty);
                        el.child(empty.pt(px(12.)).pb(px(8.)).mb(px(1.)))
                    })
                    .scrollable(&prompt.scroll, theme),
            )
            .when(!hints.is_empty(), |el| el.child(key_hints(hints, theme)));
        let backdrop = div()
            .id("prompt-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(viewport.height * 0.15)
            .bg(colors.modal_backdrop_color)
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.close_prompt(cx)))
            .child(card);
        Some(deferred(backdrop).with_priority(4).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(names: &[&str], query: &str) -> Vec<String> {
        let rows = names.iter().map(|name| Row::new((*name).into(), Accept::NewNote((*name).into())));
        ranked(rows, query)
            .into_iter()
            .map(|row| {
                let mark = |(at, ch): (usize, char)| if row.marks.contains(&at) { ch.to_ascii_uppercase() } else { ch };
                row.title.chars().enumerate().map(mark).collect()
            })
            .collect()
    }

    #[test]
    fn recent_files_keep_some_of_each_kind() {
        let mut recent = Vec::new();
        remember_file(&mut recent, "uno.canvas".into());
        (0..40).for_each(|n| remember_file(&mut recent, format!("{n}.md").into()));
        (0..12).for_each(|n| remember_file(&mut recent, format!("{n}.png").into()));
        assert_eq!(recent.len(), 25 + 10 + 1);
        assert_eq!((&recent[0], recent.last().unwrap()), (&"11.png".into(), &"uno.canvas".into()));
        remember_file(&mut recent, "39.md".into());
        assert_eq!((recent.len(), &recent[0]), (36, &"39.md".into()));
    }

    /// The expected orders are the ones the original showed for the same vault.
    #[test]
    fn names_go_before_folders_and_earlier_matches_first() {
        let vault = ["beta", "prop", "carpeta/delta", "gamma", "inicio", "borrador", "prop2", "prueba", "no existe"];
        assert_eq!(titles(&vault, "prop"), ["PROP", "PROP2"]);
        assert_eq!(titles(&vault, "ta"), ["beTA", "carpeta/delTA"]);
        assert_eq!(titles(&vault, "car"), ["CARpeta/delta"]);
        assert_eq!(titles(&vault, "car/de"), ["CARpeta/DElta"]);
        assert_eq!(titles(&vault, "a")[..3], ["gAmma", "betA", "carpeta/deltA"]);
        assert_eq!(titles(&vault, "e")[..3], ["no Existe", "bEta", "carpeta/dElta"]);
    }

    #[test]
    fn written_paths_stay_inside_the_vault() {
        assert_eq!(note_place(" zz/yy.md "), Some((PathBuf::from("zz"), "yy")));
        assert_eq!(note_place("Nueva.MD"), Some((PathBuf::new(), "Nueva")));
        for wrong in ["", "../otra", "a/../b", ".oculta", "c:/x", "carpeta/"] {
            assert_eq!(note_place(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn commands_follow_the_spanish_alphabet() {
        let mut names = ["Aumentar", "Añadir", "Anclar", "Alternar código", "Alternar cinta", "Abrir bóveda...", "Abrir bóveda de prueba"];
        names.sort_by_key(|name| name_key(name));
        assert_eq!(
            names,
            ["Abrir bóveda de prueba", "Abrir bóveda...", "Alternar cinta", "Alternar código", "Anclar", "Añadir", "Aumentar"]
        );
    }
}
