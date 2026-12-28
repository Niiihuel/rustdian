//! The bookmarks panel and the window that adds and edits them (Fase 4 spec, §6).

use gpui::{FontWeight, Modifiers, deferred};
use rustdian_core::bookmarks::{Bookmark, Bookmarks};

use super::search_panel::SearchBox;
use super::side_panels::{Tinted, tree_label};
use super::side_tree::Spot;
use super::*;
use crate::file_drag::{FileDrag, lifts};
use crate::shell::explorer_pick::outermost;
use crate::shell::dialogs::{ButtonKind, close_button, dialog_backdrop, dialog_button, dialog_card};
use crate::text_field::{FieldKey, TextField};

type Place = Vec<usize>;

#[derive(Default)]
pub(in crate::shell) struct BookmarksUi {
    all: Bookmarks,
    rename: Option<(Place, TextField)>,
    editor: Option<Editor>,
    copied: Vec<Bookmark>,
    /// The row whose menu was opened.
    focus: Option<Place>,
}

impl BookmarksUi {
    pub(super) fn renaming(&self) -> bool {
        self.rename.is_some()
    }

    pub(in crate::shell) fn editing(&self) -> bool {
        self.editor.is_some() || self.rename.is_some()
    }

    fn place_of(&self, id: &str) -> Option<Place> {
        place_of(&self.all, id)
    }
}

/// Names a bookmark wherever it is moved to and however it is called.
fn row_id(item: &Bookmark) -> String {
    format!("{}:{}:{}", item.ctime, item.kind, item.place())
}

fn place_of(all: &Bookmarks, id: &str) -> Option<Place> {
    all.find(|item| row_id(item) == id)
}

struct Editor {
    /// The bookmark being edited; `None` adds a new one.
    place: Option<Place>,
    item: Bookmark,
    title: TextField,
    group: Place,
    /// A block that gets this id when the bookmark is saved.
    block: Option<(rustdian_core::knowledge::NoteBlock, String)>,
    /// The title, the group and then the buttons.
    focused: usize,
    /// The highlighted row of the open list of groups.
    choosing: Option<usize>,
}

const TITLE: usize = 0;
const GROUP: usize = 1;

fn icon(item: &Bookmark) -> ObsidianIcon {
    match item.kind.as_str() {
        "folder" => ObsidianIcon::Folder,
        "search" => ObsidianIcon::Search,
        "graph" => ObsidianIcon::GitFork,
        "url" => ObsidianIcon::GlobeTwo,
        "file" if item.path.as_ref().is_some_and(|path| path.ends_with(".canvas")) => ObsidianIcon::LayoutDashboard,
        "file" if item.subpath.as_ref().is_some_and(|part| part.starts_with("#^")) => ObsidianIcon::ToyBrick,
        "file" if item.subpath.is_some() => ObsidianIcon::Heading,
        _ => ObsidianIcon::File,
    }
}

fn fold_key(item: &Bookmark) -> String {
    format!("bookmark:{}", item.ctime)
}

/// Every group with how deep it is, except the one at `without` and what it holds.
fn groups(items: &[Bookmark], above: &[usize], without: Option<&[usize]>, out: &mut Vec<(Place, String)>) {
    for (at, item) in items.iter().enumerate().filter(|(_, item)| item.is_group()) {
        let place = [above, &[at]].concat();
        if without == Some(&place) {
            continue;
        }
        out.push((place.clone(), format!("{}{}", "    ".repeat(above.len()), item.label())));
        groups(item.items.as_deref().unwrap_or_default(), &place, without, out);
    }
}

/// Local date and time, as «23 de diciembre de 2026 8:07».
fn now() -> String {
    use chrono::{Datelike, Local, Timelike};
    let now = Local::now();
    let month = calendar::MONTHS[now.month0() as usize];
    format!("{} de {month} de {} {}:{:02}", now.day(), now.year(), now.hour(), now.minute())
}

impl AppShell {
    pub(in crate::shell) fn load_bookmarks(&mut self) {
        let Some(root) = self.explorer.vault_root.as_deref() else { return };
        match Bookmarks::load(root) {
            Ok(all) => self.bookmarks.all = all,
            Err(error) => {
                self.explorer.status_notice = Some(format!("No se pudieron leer los marcadores: {error}"));
            }
        }
    }

    /// Changes the bookmarks and saves them. A file changed or broken by another program is never overwritten.
    fn change_bookmarks(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Bookmarks)) {
        cx.notify();
        let Some(root) = self.explorer.vault_root.as_deref() else { return };
        let saved = Bookmarks::load(root).and_then(|saved| {
            if saved != self.bookmarks.all {
                self.bookmarks.all = saved;
                return Err(std::io::Error::other("cambiaron fuera de la aplicación, vuelva a intentarlo"));
            }
            let mut all = saved;
            change(&mut all);
            all.save(root)?;
            self.bookmarks.all = all;
            Ok(())
        });
        if let Err(error) = saved {
            self.explorer.status_notice = Some(format!("No se pudieron guardar los marcadores: {error}"));
        }
    }

    pub(in crate::shell) fn vault_path(&self, path: &Path) -> Option<String> {
        let relative = path.strip_prefix(self.explorer.vault_root.as_deref()?).ok()?;
        Some(relative.to_string_lossy().replace('\\', "/"))
    }

    pub(in crate::shell) fn bookmarked_entry_moved(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let (Some(from), Some(to)) = (self.vault_path(from), self.vault_path(to)) else { return };
        if self.bookmarks.all.clone().follow(&from, &to) {
            self.change_bookmarks(cx, |all| {
                all.follow(&from, &to);
            });
        }
    }

    // --- Adding

    /// Opens the window to add a bookmark, or to edit the one that already leads there.
    fn request_bookmark(&mut self, item: Bookmark, group: Place, cx: &mut Context<Self>) {
        match self.bookmarks.all.find(|other| other.same_target(&item)) {
            Some(place) => self.edit_bookmark(place, cx),
            None => self.open_bookmark_editor(None, item, group, cx),
        }
    }

    fn edit_bookmark(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(item) = self.bookmarks.all.get(&place).cloned() else { return };
        let group = place[..place.len() - 1].to_vec();
        self.open_bookmark_editor(Some(place), item, group, cx);
    }

    fn open_bookmark_editor(&mut self, place: Option<Place>, item: Bookmark, group: Place, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.finish_property_edit(cx);
        // The default name of a new group is only suggested.
        let title = item.title.clone().filter(|_| place.is_some() || item.kind == "graph");
        let mut title = TextField::new(title.unwrap_or_default());
        title.select_all();
        self.bookmarks.editor = Some(Editor { place, item, title, group, block: None, focused: TITLE, choosing: None });
        self.take_focus = true;
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub(in crate::shell) fn bookmark_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(relative) = self.vault_path(&path) else { return };
        let item = if path.is_dir() { Bookmark::folder(relative) } else { Bookmark::file(relative) };
        self.request_bookmark(item, Vec::new(), cx);
    }

    pub(super) fn file_bookmarks(&self, paths: &[PathBuf]) -> Vec<Bookmark> {
        let item = |path: PathBuf| {
            let relative = self.vault_path(&path)?;
            Some(if path.is_dir() { Bookmark::folder(relative) } else { Bookmark::file(relative) })
        };
        outermost(paths).into_iter().filter_map(item).collect()
    }

    pub(in crate::shell) fn bookmark_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        self.bookmark_items(self.file_bookmarks(paths), cx);
    }

    pub(in crate::shell) fn is_bookmarked(&self, path: &Path) -> bool {
        let path = self.vault_path(path);
        path.is_some() && self.bookmarks.all.find(|item| item.path == path && item.subpath.is_none()).is_some()
    }

    pub(in crate::shell) fn bookmark_search(&mut self, cx: &mut Context<Self>) {
        let query = self.global_search.field.text().trim().to_owned();
        if !query.is_empty() {
            self.request_bookmark(Bookmark::search(query), Vec::new(), cx);
        }
    }

    fn tab_bookmark(&self, tab: &TabItem, cx: &App) -> Option<Bookmark> {
        if tab.kind == TabKind::GraphView {
            return Some(Bookmark::graph(self.graph_view(tab.id)?.read(cx).settings()));
        }
        Some(Bookmark::file(self.vault_path(tab.file_path.as_deref()?)?))
    }

    pub(in crate::shell) fn bookmark_active_tab(&mut self, group: Place, cx: &mut Context<Self>) {
        let item = self.layout.active_tab().and_then(|tab| self.tab_bookmark(tab, cx));
        if let Some(item) = item {
            self.request_bookmark(item, group, cx);
        }
    }

    pub(in crate::shell) fn bookmarkable_tabs(&self, group: &PaneGroup, cx: &App) -> usize {
        group.tabs.iter().filter_map(|tab| self.tab_bookmark(tab, cx)).count()
    }

    pub(in crate::shell) fn bookmark_tabs(&mut self, group_id: Option<usize>, cx: &mut Context<Self>) {
        let mut items = Vec::new();
        let tabs = match group_id.and_then(|id| self.layout.find_group(id)) {
            Some(group) => group.tabs.iter().collect(),
            None => self.layout.center_tabs(),
        };
        items.extend(tabs.into_iter().filter_map(|tab| self.tab_bookmark(tab, cx)));
        self.bookmark_items(items, cx);
    }

    /// They go together in a new group, also when there is only one.
    fn bookmark_items(&mut self, items: Vec<Bookmark>, cx: &mut Context<Self>) {
        if !items.is_empty() {
            self.open_bookmark_editor(None, Bookmark::group(now(), items), Vec::new(), cx);
        }
    }

    pub(in crate::shell) fn bookmark_heading(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab() else { return };
        let line = tab.editor.doc.cursor_line_col().line;
        let heading = rustdian_editor::analyze_markdown(&tab.editor.doc.text())
            .headings
            .into_iter()
            .take_while(|heading| heading.line <= line)
            .last();
        let (Some(heading), Some(mut item)) = (heading, self.tab_bookmark(tab, cx)) else { return };
        item.subpath = Some(format!("#{}", suggest::heading_target(&heading.text)));
        self.request_bookmark(item, Vec::new(), cx);
    }

    pub(in crate::shell) fn bookmark_block(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab() else { return };
        let doc = &tab.editor.doc;
        let caret = doc.char_to_byte(doc.head());
        let found = rustdian_core::knowledge::note_blocks(&doc.text()).into_iter().rfind(|block| block.range.start <= caret && caret <= block.range.end);
        let (Some(block), Some(mut item)) = (found, self.tab_bookmark(tab, cx)) else { return };
        let selected = doc.selected_text().trim().to_owned();
        if block.heading.is_some() {
            self.bookmark_heading(cx);
            return self.suggest_bookmark_title(selected);
        }
        let named = block.id.is_some();
        let id = block.id.clone().unwrap_or_else(suggest::new_block_id);
        item.subpath = Some(format!("#^{id}"));
        self.request_bookmark(item, Vec::new(), cx);
        if let Some(editor) = self.bookmarks.editor.as_mut().filter(|_| !named) {
            editor.block = Some((block, id));
        }
        self.suggest_bookmark_title(selected);
    }

    fn suggest_bookmark_title(&mut self, title: String) {
        if let Some(editor) = self.bookmarks.editor.as_mut().filter(|editor| editor.place.is_none() && !title.is_empty()) {
            editor.title = TextField::new(title);
            editor.title.select_all();
        }
    }

    /// Where the bookmark of a note is.
    pub(in crate::shell) fn note_bookmark(&self, path: &Path) -> Option<Place> {
        let note = Bookmark::file(self.vault_path(path)?);
        self.bookmarks.all.find(|item| item.same_target(&note))
    }

    pub(in crate::shell) fn edit_note_bookmark(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(place) = self.note_bookmark(path) {
            self.edit_bookmark(place, cx);
        }
    }

    pub(in crate::shell) fn unbookmark(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(place) = self.note_bookmark(path) {
            self.change_bookmarks(cx, |all| {
                all.remove(&place);
            });
        }
    }

    /// The mark in the header of a note that has a bookmark.
    pub(in crate::shell) fn bookmark_mark(
        &self,
        group_id: usize,
        path: Option<&Path>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let path = path?.to_path_buf();
        self.note_bookmark(&path)?;
        let key = if group_id == 1 { "tip-bookmarked-1" } else { "tip-bookmarked-o" };
        let hover = theme.colors.background_modifier_hover;
        let button = div()
            .id(("view-header-bookmark", group_id))
            .group(ICON_GROUP)
            .flex()
            .items_center()
            .justify_center()
            .w(px(28.))
            .h(px(24.))
            .rounded(theme.shell.clickable_icon_radius)
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .on_hover(cx.listener(move |shell, hovered, _, cx| shell.set_hovered_tooltip(key, *hovered, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.hovered_tooltip = None;
                shell.edit_note_bookmark(&path, cx);
            }))
            .child(obsidian_icon(ObsidianIcon::BookmarkFilled, theme.shell.icon_s, theme.colors.text_accent.opacity(ICON_OPACITY)));
        Some(self.with_tooltip(key, "Marcador creado", TooltipPlacement::Bottom, theme, button).into_any_element())
    }

    fn new_bookmark_group(&mut self, group: Place, cx: &mut Context<Self>) {
        let title = "Grupo sin título";
        let mut place = None;
        self.change_bookmarks(cx, |all| place = all.push(&group, Bookmark::group(title.into(), Vec::new())));
        // The group has to be open to show the new one.
        if let Some(key) = self.bookmarks.all.get(&group).map(fold_key) {
            self.knowledge.toggled.remove(&key);
        }
        if let Some(place) = place {
            self.start_bookmark_rename(place, cx);
        }
    }

    // --- Renaming in the row

    fn start_bookmark_rename(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(item) = self.bookmarks.all.get(&place) else { return };
        let mut field = TextField::new(item.label());
        field.select_all();
        self.finish_property_edit(cx);
        self.knowledge.filter_focused = None;
        self.bookmarks.rename = Some((place, field));
        self.take_focus = true;
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn commit_bookmark_rename(&mut self, cx: &mut Context<Self>) {
        let Some((place, field)) = self.bookmarks.rename.take() else { return };
        cx.notify();
        let title = field.text().trim().to_owned();
        if !title.is_empty() && self.bookmarks.all.get(&place).is_some_and(|item| item.label() != title) {
            self.change_bookmarks(cx, |all| {
                if let Some(item) = all.get_mut(&place) {
                    item.title = Some(title);
                }
            });
        }
    }

    // --- Opening

    pub(in crate::shell) fn open_bookmark(&mut self, item: &Bookmark, new_tab: bool, cx: &mut Context<Self>) {
        self.note_takes_keys();
        let path = self.explorer.vault_root.as_deref().zip(item.path.as_deref()).map(|(root, path)| root.join(path));
        match (item.kind.as_str(), path) {
            ("file", Some(path)) if is_markdown_file(&path) => {
                let lines = item.subpath.as_deref().and_then(|part| self.fragment_lines(&path, part.trim_start_matches('#')));
                self.open_note_part(path, lines, new_tab, cx);
            }
            ("file", Some(path)) => self.explorer_open_file(path, new_tab, cx),
            ("folder", Some(path)) => self.reveal_in_explorer(path, cx),
            ("search", _) => {
                self.open_global_search(cx);
                self.set_global_search_query(item.query.clone().unwrap_or_default(), cx);
            }
            ("graph", _) => self.open_bookmarked_graph(item.options.clone().unwrap_or_default(), cx),
            ("url", _) => {
                // Only the web: the file may come from someone else's vault.
                if let Some(url) = item.url.as_deref().filter(|url| url.starts_with("https://") || url.starts_with("http://")) {
                    cx.open_url(url);
                }
            }
            _ => {}
        }
    }

    /// Those that a tab can show, each in its own, starting in a new one or at the right. The first one stays in front.
    fn open_bookmarks(&mut self, items: &[Bookmark], right: bool, cx: &mut Context<Self>) {
        let mut first = None;
        for item in items.iter().filter(|item| item.fits_a_tab()) {
            if right && first.is_none() {
                self.layout.split_group(self.layout.active_group_id, SplitAxis::Vertical);
            }
            self.open_bookmark(item, !right || first.is_some(), cx);
            first = first.or(self.layout.active_tab().map(|tab| tab.id));
        }
        if let Some(first) = first {
            self.layout.select_tab_by_id(first);
        }
    }

    /// A press on a row that did not just pick it, or Enter.
    pub(super) fn open_bookmark_row(&mut self, id: &str, mods: Modifiers, cx: &mut Context<Self>) {
        let Some(item) = self.bookmarks.place_of(id).and_then(|place| self.bookmarks.all.get(&place)).cloned() else { return };
        let ctrl = mods.secondary();
        if !ctrl && self.is_open_bookmark(&item) {
            return self.picks_mut(Panel::Bookmarks).focus = Some(id.to_owned());
        }
        self.picks_mut(Panel::Bookmarks).anchor = Some(id.to_owned());
        match item.query.as_ref().filter(|_| item.kind == "search") {
            _ if item.is_group() => self.toggle_fold(fold_key(&item), cx),
            Some(query) => self.search_term(query.clone(), ctrl, cx),
            None if ctrl && mods.alt && item.fits_a_tab() => self.open_bookmarks(&[item], true, cx),
            None => self.open_bookmark(&item, ctrl, cx),
        }
    }

    /// Whether it is the whole file in front.
    fn is_open_bookmark(&self, item: &Bookmark) -> bool {
        let open = self.layout.active_file_path().and_then(|path| self.vault_path(path));
        item.kind == "file" && item.subpath.is_none() && open.is_some() && item.path == open
    }

    // --- What the tree asks for

    pub(super) fn bookmark_tree_rows(&self) -> Vec<TreeRow> {
        let mut places = Vec::new();
        self.bookmark_places(&self.bookmarks.all.items, &[], &self.panel_filter(SearchBox::Bookmarks), &mut places);
        let row = |place: Place| {
            let item = self.bookmarks.all.get(&place)?;
            Some(TreeRow { id: row_id(item), depth: place.len() - 1, fold: item.is_group().then(|| fold_key(item)) })
        };
        places.into_iter().filter_map(row).collect()
    }

    pub(super) fn rename_bookmark_row(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(place) = self.bookmarks.place_of(id) {
            self.start_bookmark_rename(place, cx);
        }
    }

    pub(super) fn remove_bookmarks(&mut self, ids: &[String], cx: &mut Context<Self>) {
        self.change_bookmarks(cx, |all| {
            for id in ids {
                if let Some(place) = place_of(all, id) {
                    all.remove(&place);
                }
            }
        });
    }

    pub(super) fn copy_bookmarks(&mut self, cut: bool, cx: &mut Context<Self>) {
        let picks = self.picks(Panel::Bookmarks);
        let ids = if picks.rows.is_empty() { picks.focus.into_iter().collect() } else { picks.rows };
        let items: Vec<_> = ids.iter().filter_map(|id| self.bookmarks.all.get(&self.bookmarks.place_of(id)?).cloned()).collect();
        if items.is_empty() {
            return;
        }
        self.bookmarks.copied = items;
        // Text copied later takes the place of the bookmarks.
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
        if cut {
            self.remove_bookmarks(&ids, cx);
            *self.picks_mut(Panel::Bookmarks) = Default::default();
        }
    }

    pub(super) fn paste_bookmarks(&mut self, cx: &mut Context<Self>) {
        if explorer_pick::clipboard_has_more(cx) {
            return;
        }
        let focus = self.picks(Panel::Bookmarks).focus.and_then(|id| self.bookmarks.place_of(&id));
        let group = match focus {
            Some(place) if self.bookmarks.all.get(&place).is_some_and(Bookmark::is_group) => place,
            Some(place) => place[..place.len() - 1].to_vec(),
            None => Vec::new(),
        };
        let items = self.bookmarks.copied.clone();
        self.change_bookmarks(cx, |all| {
            for item in items {
                all.push(&group, item.made_now());
            }
        });
    }

    fn show_bookmark_menu(&mut self, place: Place, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(item) = self.bookmarks.all.get(&place).cloned() else { return };
        self.tree_keeps_keys(Panel::Bookmarks);
        let picked = self.picks(Panel::Bookmarks).rows;
        if picked.len() > 1 && picked.contains(&row_id(&item)) {
            self.show_picked_bookmarks_menu(picked, position, cx);
            self.bookmarks.focus = Some(place);
            return;
        }
        type Run = fn(&mut AppShell, Place, &Bookmark, &mut Context<AppShell>);
        let entry = |label: &'static str, icon, run: Run| {
            let (place, item) = (place.clone(), item.clone());
            Some(MenuItem::new(label, Some(icon), move |shell, _, cx| run(shell, place.clone(), &item, cx)))
        };
        let mut items = Vec::new();
        if matches!(item.kind.as_str(), "file" | "graph" | "group") {
            items.extend([
                entry("Abrir en pestaña nueva", ObsidianIcon::FilePlus, |shell, _, item, cx| shell.open_bookmarks(item.inside(), false, cx)),
                entry("Abrir a la derecha", ObsidianIcon::SeparatorVertical, |shell, _, item, cx| shell.open_bookmarks(item.inside(), true, cx)),
                file_menu::pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2),
                None,
            ]);
        }
        items.push(entry("Renombrar", ObsidianIcon::Pencil, |shell, place, _, cx| shell.start_bookmark_rename(place, cx)));
        if item.is_group() {
            items.extend([
                entry("Marcar la etiqueta activa...", ObsidianIcon::BookmarkPlus, |shell, place, _, cx| shell.bookmark_active_tab(place, cx)),
                entry("Nuevo grupo de marcadores", ObsidianIcon::FolderPlus, |shell, place, _, cx| shell.new_bookmark_group(place, cx)),
            ]);
        } else {
            items.push(entry("Editar...", ObsidianIcon::Wrench, |shell, place, _, cx| shell.edit_bookmark(place, cx)));
        }
        if item.path.is_some() {
            items.push(None);
            items.push(entry("Mostrar en el explorador de archivos", ObsidianIcon::FolderOpen, |shell, _, item, cx| {
                if let Some((root, path)) = shell.explorer.vault_root.clone().zip(item.path.as_deref()) {
                    shell.reveal_in_explorer(root.join(path), cx);
                }
            }));
        }
        items.push(None);
        items.push(entry("Eliminar", ObsidianIcon::Trash2, |shell, place, _, cx| {
            shell.change_bookmarks(cx, |all| {
                all.remove(&place);
            });
        }));
        self.show_menu(position, items, cx);
        self.bookmarks.focus = Some(place);
    }

    fn show_picked_bookmarks_menu(&mut self, picked: Vec<String>, position: Point<Pixels>, cx: &mut Context<Self>) {
        let items: Vec<_> = picked.iter().filter_map(|id| self.bookmarks.all.get(&self.bookmarks.place_of(id)?).cloned()).collect();
        let open = |label: &'static str, icon, right: bool| {
            let items = items.clone();
            Some(MenuItem::new(label, Some(icon), move |shell, _, cx| shell.open_bookmarks(&items, right, cx)))
        };
        let menu = vec![
            open("Abrir en pestaña nueva", ObsidianIcon::FilePlus, false),
            open("Abrir a la derecha", ObsidianIcon::SeparatorVertical, true),
            file_menu::pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2),
            None,
            Some(MenuItem::new("Eliminar", Some(ObsidianIcon::Trash2), move |shell, _, cx| shell.remove_bookmarks(&picked, cx))),
        ];
        self.show_menu(position, menu, cx);
    }

    // --- The panel

    /// A file that is gone keeps its bookmark, out of sight.
    fn bookmark_shown(&self, item: &Bookmark, filter: &str) -> bool {
        let there = |path: &str| self.explorer.vault_root.as_deref().is_some_and(|root| root.join(path).exists());
        item.path.as_deref().is_none_or(there)
            && (filter.is_empty()
                || item.label().to_lowercase().contains(filter)
                || item.items.iter().flatten().any(|item| self.bookmark_shown(item, filter)))
    }

    /// The filter for what a group holds: none if the group itself matches.
    fn filter_inside<'a>(&self, group: &Bookmark, filter: &'a str) -> &'a str {
        if group.label().to_lowercase().contains(filter) { "" } else { filter }
    }

    /// The rows on screen, from top to bottom.
    fn bookmark_places(&self, items: &[Bookmark], above: &[usize], filter: &str, out: &mut Vec<Place>) {
        for (at, item) in items.iter().enumerate().filter(|(_, item)| self.bookmark_shown(item, filter)) {
            let place = [above, &[at]].concat();
            out.push(place.clone());
            if item.is_group() && self.is_open(&fold_key(item), true) {
                let items = item.items.as_deref().unwrap_or_default();
                self.bookmark_places(items, &place, self.filter_inside(item, filter), out);
            }
        }
    }

    /// Moves rows, or adds what is new, all to the same place one after the other.
    pub(super) fn drop_on_bookmarks(&mut self, spot: Spot, items: Vec<Bookmark>, rows: Vec<String>, cx: &mut Context<Self>) {
        let mut places = Vec::new();
        self.bookmark_places(&self.bookmarks.all.items, &[], &self.panel_filter(SearchBox::Bookmarks), &mut places);
        let all = &self.bookmarks.all;
        let row = spot.row.and_then(|row| places.get(row)).and_then(|place| Some((place, all.get(place)?)));
        let (group, at) = match row {
            None => (None, if spot.after { all.items.len() } else { 0 }),
            Some((_, item)) if spot.after && item.is_group() && self.is_open(&fold_key(item), true) => (Some(row_id(item)), 0),
            Some((place, _)) => {
                let (last, above) = place.split_last().expect("every row has a place");
                (all.get(above).map(row_id), last + usize::from(spot.after))
            }
        };
        self.change_bookmarks(cx, |all| {
            let moved = rows.iter().map(|id| Err(id.as_str()));
            let new = items.into_iter().filter(|_| rows.is_empty()).map(Ok);
            for one in new.chain(moved) {
                let from = match one {
                    Ok(item) => all.push(&[], item),
                    Err(id) => place_of(all, id),
                };
                let to = group.as_ref().map_or(Some(Vec::new()), |id| place_of(all, id));
                if let (Some(from), Some(to)) = (from, to) {
                    all.move_to(&from, &to, at);
                }
            }
        });
    }

    /// The picked ones go together if the row is one of them.
    fn carry_bookmarks(&mut self, id: &str) -> SharedString {
        if !self.picks(Panel::Bookmarks).rows.iter().any(|row| row == id) {
            self.picks_mut(Panel::Bookmarks).rows = vec![id.to_owned()];
        }
        let picked = self.picks(Panel::Bookmarks).rows;
        let rows: Vec<_> = self.bookmark_tree_rows().into_iter().map(|row| row.id).filter(|id| picked.contains(id)).collect();
        let items: Vec<_> = rows.iter().filter_map(|id| self.bookmarks.all.get(&self.bookmarks.place_of(id)?).cloned()).collect();
        let label = match items.as_slice() {
            [one] => one.label(),
            many => format!("{} marcadores", many.len()),
        };
        let carried = Carried { items, rows, heading: None };
        self.explorer.dragged = carried.files(self.explorer.vault_root.as_deref()).map(|(path, _)| path).collect();
        self.knowledge.carried = Some(carried);
        label.into()
    }

    pub(in crate::shell) fn render_bookmarks(&self, above: Option<AnyElement>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let items = &self.bookmarks.all.items;
        let mut folders = Vec::new();
        groups(items, &[], None, &mut folders);
        let keys: Vec<_> = folders.iter().filter_map(|(place, _)| self.bookmarks.all.get(place)).map(fold_key).collect();
        let any_open = keys.is_empty() || keys.iter().any(|key| self.is_open(key, true));
        let (fold_label, fold_icon) = match any_open {
            true => ("Colapsar todo", ObsidianIcon::ChevronsDownUp),
            false => ("Expandir todo", ObsidianIcon::ChevronsUpDown),
        };
        let buttons = vec![
            self.nav_button("nav-bookmarks-add", "Marcar la etiqueta activa...", ObsidianIcon::BookmarkPlus, false, theme, cx, |shell, _, _, cx| {
                shell.bookmark_active_tab(Vec::new(), cx)
            }),
            self.nav_button("nav-bookmarks-group", "Nuevo grupo de marcadores", ObsidianIcon::FolderPlus, false, theme, cx, |shell, _, _, cx| {
                shell.new_bookmark_group(Vec::new(), cx)
            }),
            self.nav_button("nav-bookmarks-fold", fold_label, fold_icon, false, theme, cx, move |shell, _, _, cx| {
                for key in &keys {
                    match any_open {
                        true => shell.knowledge.toggled.insert(key.clone()),
                        false => shell.knowledge.toggled.remove(key),
                    };
                }
                cx.notify();
            }),
            self.filter_button("nav-bookmarks-filter", SearchBox::Bookmarks, theme, cx),
        ];
        let filter = self.panel_filter(SearchBox::Bookmarks);
        let scroll = scroll_handle("bookmarks", cx);
        let bar = if scroll.max_offset().height > px(0.) { 12. } else { 0. };
        let width = px(self.panel_width(Panel::Bookmarks) - 24. - bar);
        let rows = self.bookmark_rows(items, &[], &filter, width, theme, cx);
        let list = div()
            .relative()
            .flex()
            .flex_col()
            .children(rows)
            .children(self.tree_drop_line(Panel::Bookmarks, theme, cx));
        let empty = items.is_empty().then(|| {
            div()
                .p(px(12.))
                .text_center()
                .text_size(theme.typography.ui_small)
                .line_height(px(16.9))
                .text_color(theme.colors.text_faint)
                .child("No se encontraron marcadores")
        });
        div()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .on_drag_move(cx.listener(|shell, event, _, cx| shell.dragged_over_tree(Panel::Bookmarks, event, cx)))
            .on_drop(cx.listener(|shell, _: &FileDrag, _, cx| shell.drop_on_tree(Panel::Bookmarks, cx)))
            .child(self.nav_header(SearchBox::Bookmarks, buttons, theme, cx))
            .children(above)
            .child(
                div()
                    .id("vault-bookmarks")
                    .flex_1()
                    .min_h_0()
                    .px(px(12.))
                    .pt(px(4.))
                    .pb(px(32.))
                    .on_click(cx.listener(|shell, _, _, cx| shell.tree_empty_pressed(Panel::Bookmarks, cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(|shell, event: &MouseDownEvent, _, cx| {
                        let new = MenuItem::new("Nuevo grupo de marcadores", Some(ObsidianIcon::FolderPlus), |shell, _, cx| {
                            shell.new_bookmark_group(Vec::new(), cx)
                        });
                        shell.show_menu(event.position, vec![Some(new)], cx);
                    }))
                    .child(list)
                    .children(empty)
                    .scrollable(&scroll, theme),
            )
            .into_any_element()
    }

    fn bookmark_rows(
        &self,
        items: &[Bookmark],
        above: &[usize],
        filter: &str,
        width: Pixels,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let shown: Vec<_> = items.iter().enumerate().filter(|(_, item)| self.bookmark_shown(item, filter)).collect();
        shown.into_iter().map(|(at, item)| self.bookmark_row(item, [above, &[at]].concat(), filter, width, theme, cx)).collect()
    }

    fn bookmark_row(
        &self,
        item: &Bookmark,
        place: Place,
        filter: &str,
        width: Pixels,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = &theme.colors;
        let ui = &self.bookmarks;
        let deep = 17. * (place.len() - 1) as f32;
        let id = row_id(item);
        let key = fold_key(item);
        let label = SharedString::from(item.label());
        let (dragged, over) = self.tree_dragged(Panel::Bookmarks, &id, cx);
        let open_note = self.is_open_bookmark(item);
        let look = self.tree_look(Panel::Bookmarks, &id);
        let rename = ui.rename.as_ref().filter(|(renamed, _)| *renamed == place).map(|(_, field)| field);
        let focused = ui.focus.as_ref() == Some(&place) && self.popup_menu.is_some();
        let icon_color = if dragged { colors.text_on_accent } else { colors.text_muted };
        let mark = match item.is_group() {
            true => row_icon_box().child(self.chevron(&key, true, theme)),
            false => row_icon(icon(item), px(14.), icon_color),
        };
        let accent = colors.interactive_accent;
        let row = tree_row(id.clone(), px(24. + deep), look, theme)
            .children(self.explorer.vault_root.as_deref().zip(item.path.as_deref()).filter(|_| item.kind == "file").map(|(root, path)| {
                let path = root.join(path);
                let goal = match &item.subpath {
                    Some(part) => Goal::Link(Some(path), format!("#{}", part.trim_start_matches('#'))),
                    None => Goal::File(path, None),
                };
                preview_spot(LinkFrom::Bookmarks, goal, cx)
            }))
            .tinted(dragged, over, theme)
            .child(mark.left(px(4. + deep)))
            .map(|el| match rename {
                Some(field) => el
                    .child(ring(px(2.), theme.radius.m, accent))
                    .on_mouse_down_out(cx.listener(|shell, _, _, cx| shell.commit_bookmark_rename(cx)))
                    .child(div().flex_1().min_w_0().text_color(colors.text_normal).cursor_text().child(
                        self.field_text("bookmark-rename", field, "", true, theme, cx, |shell| {
                            shell.bookmarks.rename.as_mut().map(|(_, field)| field)
                        }),
                    )),
                None => el
                    .when(open_note && !look.0 && !dragged && !over, |el| el.bg(colors.background_modifier_hover).text_color(colors.text_normal))
                    .child(tree_label(label, dragged, over, theme)),
            })
            .when(focused, |el| el.child(ring(px(2.), theme.radius.m, colors.background_modifier_border_focus)))
            .on_mouse_down(MouseButton::Right, cx.listener({
                let place = place.clone();
                move |shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.show_bookmark_menu(place.clone(), event.position, cx);
                }
            }))
            .when(rename.is_none(), |el| {
                let (pressed, lifted) = (id.clone(), id.clone());
                let el = el.on_click(cx.listener(move |shell, event: &gpui::ClickEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&shell.focus_handle);
                    if !shell.tree_row_pressed(Panel::Bookmarks, &pressed, open_note, event.modifiers(), cx) {
                        shell.open_bookmark_row(&pressed, event.modifiers(), cx);
                    }
                }));
                lifts(el, ObsidianIcon::Bookmark, cx, move |shell| shell.carry_bookmarks(&lifted))
            });
        if !item.is_group() {
            return row.into_any_element();
        }
        let inside = item.items.as_deref().unwrap_or_default();
        let rows = self.bookmark_rows(inside, &place, self.filter_inside(item, filter), width, theme, cx);
        let body = self.fold(&key, true, Some(width), || {
            div()
                .relative()
                .flex()
                .flex_col()
                .when(!rows.is_empty(), |el| {
                    el.child(div().absolute().top_0().bottom(px(2.)).left(px(12. + deep)).w(px(1.)).bg(colors.background_modifier_border_hover))
                })
                .children(rows)
                .into_any_element()
        });
        div().flex().flex_col().child(row).children(body).into_any_element()
    }

    // --- The window

    /// The groups to choose from. A bookmark outside every group starts with none chosen.
    fn bookmark_group_choices(&self, editor: &Editor) -> Vec<(Place, String)> {
        let mut choices = Vec::new();
        groups(&self.bookmarks.all.items, &[], editor.place.as_deref(), &mut choices);
        choices
    }

    fn save_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.bookmarks.editor.take() else { return };
        if let Some((block, id)) = &editor.block
            && !self.name_block(None, block, id, cx)
        {
            return;
        }
        let mut item = editor.item;
        let title = editor.title.text().trim().to_owned();
        let named = matches!(item.kind.as_str(), "graph" | "group");
        item.title = match title.is_empty() {
            true if named => Some(item.label()),
            true => None,
            false => Some(title),
        };
        self.change_bookmarks(cx, |all| match editor.place {
            None => {
                all.push(&editor.group, item);
            }
            Some(place) => {
                if let Some(old) = all.get_mut(&place) {
                    *old = item;
                }
                if place[..place.len() - 1] != editor.group {
                    all.move_to(&place, &editor.group, usize::MAX);
                }
            }
        });
    }

    fn remove_edited_bookmark(&mut self, cx: &mut Context<Self>) {
        if let Some(place) = self.bookmarks.editor.take().and_then(|editor| editor.place) {
            self.change_bookmarks(cx, |all| {
                all.remove(&place);
            });
        }
    }

    fn close_bookmark_editor(&mut self, cx: &mut Context<Self>) {
        self.bookmarks.editor = None;
        cx.notify();
    }

    fn bookmark_buttons(editor: &Editor) -> Vec<(&'static str, ButtonKind, fn(&mut Self, &mut Context<Self>))> {
        let mut buttons: Vec<(_, _, fn(&mut Self, &mut Context<Self>))> = Vec::new();
        if editor.place.is_some() {
            buttons.push(("Eliminar", ButtonKind::SoftDanger, Self::remove_edited_bookmark));
        }
        buttons.push(("Cancelar", ButtonKind::Normal, Self::close_bookmark_editor));
        buttons.push(("Guardar", ButtonKind::Accent, Self::save_bookmark));
        buttons
    }

    pub(in crate::shell) fn handle_bookmark_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        if let Some((_, field)) = &mut self.bookmarks.rename {
            match key {
                "enter" => self.commit_bookmark_rename(cx),
                "escape" => self.bookmarks.rename = None,
                _ if field.key(event, cx) == FieldKey::Ignored => return false,
                _ => self.reset_caret_blink(cx),
            }
            cx.notify();
            return true;
        }
        let Some(editor) = &self.bookmarks.editor else { return false };
        let choices = self.bookmark_group_choices(editor);
        let buttons = Self::bookmark_buttons(editor);
        let Some(editor) = &mut self.bookmarks.editor else { return false };
        cx.notify();
        let stops = GROUP + 1 + buttons.len();
        let current = choices.iter().position(|(place, _)| *place == editor.group);
        match (key, editor.choosing) {
            ("escape", Some(_)) => editor.choosing = None,
            ("enter" | "space", Some(at)) => {
                editor.choosing = None;
                if let Some((place, _)) = choices.get(at) {
                    editor.group = place.clone();
                }
            }
            ("down", Some(at)) => editor.choosing = Some((at + 1).min(choices.len() - 1)),
            ("up", Some(at)) => editor.choosing = Some(at.saturating_sub(1)),
            (_, Some(_)) => {}
            ("escape", None) => self.close_bookmark_editor(cx),
            ("tab", None) => {
                let step = if event.keystroke.modifiers.shift { stops - 1 } else { 1 };
                editor.focused = (editor.focused + step) % stops;
            }
            ("space" | "down" | "up", None) if editor.focused == GROUP && !choices.is_empty() => {
                editor.choosing = Some(current.unwrap_or(0));
            }
            ("enter" | "space", None) if editor.focused > GROUP => buttons[editor.focused - GROUP - 1].2(self, cx),
            ("enter", None) => self.save_bookmark(cx),
            (_, None) if editor.focused == TITLE => {
                editor.title.key(event, cx);
                self.reset_caret_blink(cx);
            }
            _ => {}
        }
        true
    }

    pub(in crate::shell) fn render_bookmark_editor(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let editor = self.bookmarks.editor.as_ref()?;
        let colors = &theme.colors;
        let new = editor.place.is_none();
        let title = match editor.item.items.as_ref().filter(|_| new) {
            Some(items) => format!("Add {} bookmarks", items.len()),
            None if new => "Añadir marcador".into(),
            None => "Editar marcador".into(),
        };
        let place_label = match editor.item.kind.as_str() {
            "graph" | "group" => None,
            "search" => Some("Consulta"),
            "url" => Some("URL"),
            _ => Some("Ruta"),
        };
        let input = |focused: bool| {
            let border = if focused { colors.background_modifier_border_focus } else { colors.background_modifier_border };
            div()
                .relative()
                .flex()
                .items_center()
                .w_full()
                .h(px(30.))
                .px(px(9.))
                .pt(px(1.))
                .rounded(px(5.))
                .bg(colors.background_modifier_form_field)
                .when(focused, |el| el.child(ring(px(2.), px(5.), border)))
                .child(ring(px(0.), px(5.), border).border_1())
        };
        let row = |label: &'static str, first: bool, last: bool, control: gpui::Div| {
            div()
                .flex()
                .items_start()
                .when(!first, |el| el.border_t_1().border_color(colors.background_modifier_border).pt(px(16.)))
                .when(!last, |el| el.pb(px(16.)))
                .child(div().flex_grow().flex_shrink_0().mr(px(16.)).line_height(px(16.9)).child(label))
                // Chromium rounds the text of its controls down the page.
                .child(control.relative().top(px(0.3)))
        };
        // The control and its label share what is left of the row.
        let wide = |el: gpui::Div| div().flex_grow().min_w_0().flex_basis(px(220.)).child(el);
        let whole = editor.title.text().len();
        let default = SharedString::from(match (&editor.item.title, new) {
            (Some(title), _) if matches!(editor.item.kind.as_str(), "graph" | "group") => title.clone(),
            _ => editor.item.default_label(),
        });
        let title_field = input(editor.focused == TITLE)
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                if let Some(editor) = &mut shell.bookmarks.editor {
                    editor.focused = TITLE;
                    editor.title.press(whole, event.modifiers.shift, event.click_count);
                }
                cx.notify();
            }))
            .child(self.field_text("bookmark-title", &editor.title, default, editor.focused == TITLE, theme, cx, |shell| {
                let editor = shell.bookmarks.editor.as_mut()?;
                editor.focused = TITLE;
                Some(&mut editor.title)
            }));
        let choices = self.bookmark_group_choices(editor);
        // For several, the original shows the first group though they go outside of it until one is chosen.
        let several = new && editor.item.is_group();
        let chosen = choices.iter().find(|(place, _)| *place == editor.group).or(choices.first().filter(|_| several)).map(|(_, label)| label.trim_start().to_owned());
        let at = choices.iter().position(|(place, _)| *place == editor.group).unwrap_or(0);
        // The original leaves this list to Chromium, which has its own colors.
        let (chosen_color, chosen_text, edge, arrows) = match theme.mode {
            ThemeMode::Dark => (0x99C8FF, 0x3B3B3B, 0x858585, gpui::white().opacity(0.6)),
            ThemeMode::Light => (0x1967D2, 0xFFFFFF, 0x767676, gpui::black().opacity(0.9)),
        };
        let list = editor.choosing.map(|selected| {
            let rows = choices.iter().enumerate().map(|(at, (place, label))| {
                let place = place.clone();
                div()
                    .id(("bookmark-group-choice", at))
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .pt(px(1.))
                    .pl(px(10. + 3.65 * (label.len() - label.trim_start().len()) as f32))
                    .pr(px(2.))
                    .whitespace_nowrap()
                    .when(at == selected, |el| el.bg(gpui::rgb(chosen_color)).text_color(gpui::rgb(chosen_text)))
                    .child(label.trim_start().to_owned())
                    .on_hover(cx.listener(move |shell, hovered, _, cx| {
                        if let Some(editor) = shell.bookmarks.editor.as_mut().filter(|_| *hovered) {
                            editor.choosing = Some(at);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        if let Some(editor) = &mut shell.bookmarks.editor {
                            editor.group = place.clone();
                            editor.choosing = None;
                        }
                        cx.notify();
                    }))
            });
            let list = div()
                .id("bookmark-group-list")
                .occlude()
                .flex()
                .flex_col()
                .min_w(px(81.))
                .max_h(px(280.))
                .border_1()
                .border_color(gpui::rgb(edge))
                .bg(colors.background_primary)
                .children(rows)
                .scrollable_without_bar(&scroll_handle("bookmark-group-list", cx), false, theme)
                .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                    if let Some(editor) = &mut shell.bookmarks.editor {
                        editor.choosing = None;
                    }
                    cx.notify();
                }));
            div().absolute().left_0().top(px(30.)).child(anchored().snap_to_window().child(list))
        });
        let focused = editor.focused == GROUP && editor.choosing.is_none();
        let select = div()
            .id("bookmark-group")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(30.))
            .pl(px(10.4))
            .pt(px(1.))
            .pr(px(31.2))
            .rounded(px(5.))
            .child(button_face(colors.interactive_normal, colors.interactive_hover, !focused, theme))
            .when(focused, |el| el.child(ring(px(2.), px(5.), colors.background_modifier_border_focus)))
            .child(match chosen {
                Some(chosen) => div().child(chosen),
                // With nothing chosen it is as wide as its longest group.
                None => div().invisible().child(choices.iter().map(|(_, label)| label.trim_start()).max_by_key(|label| label.len()).unwrap_or_default().to_owned()),
            })
            .child(div().absolute().right(px(8.45)).child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(13.), arrows)))
            .when(!choices.is_empty() && editor.choosing.is_none(), |el| {
                el.on_click(cx.listener(move |shell, _, _, cx| {
                    if let Some(editor) = &mut shell.bookmarks.editor {
                        (editor.focused, editor.choosing) = (GROUP, Some(at));
                    }
                    cx.notify();
                }))
            })
            .children(list);
        let buttons = Self::bookmark_buttons(editor).into_iter().enumerate().map(|(at, (label, kind, run))| {
            dialog_button(("bookmark-button", at), label, kind, editor.focused == GROUP + 1 + at, theme)
                .pt(px(1.))
                .on_click(cx.listener(move |shell, _, _, cx| run(shell, cx)))
        });
        let mut buttons: Vec<_> = buttons.map(IntoElement::into_any_element).collect();
        if !new {
            buttons.insert(1, div().flex_1().into_any_element());
        }
        // The fields are painted last, so that the list of groups covers the buttons.
        let body = div().flex().flex_col_reverse().child(div().relative().top(px(0.3)).flex().gap(px(8.)).mt(px(22.5)).justify_end().children(buttons));
        let card = dialog_card("bookmark-editor", theme)
            .child(close_button("bookmark-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.close_bookmark_editor(cx))))
            .child(div().mb(px(11.25)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(body.child(
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .children(place_label.map(|label| {
                        let place = div().min_w_0().truncate().child(editor.item.place());
                        row(label, true, false, wide(input(false).opacity(0.5).child(place)))
                    }))
                    .child(row("Título", place_label.is_none(), false, wide(title_field)))
                    .child(row("Grupo de marcadores", false, true, div().child(select))),
            ));
        let backdrop = dialog_backdrop("bookmark-backdrop", card, theme)
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.close_bookmark_editor(cx)));
        Some(deferred(backdrop).with_priority(4).into_any_element())
    }
}
