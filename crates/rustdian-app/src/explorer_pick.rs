//! Several rows of the explorer at once, and its keyboard (Fase 2 spec, §8.6).

use std::collections::VecDeque;
use std::time::Duration;

use gpui::Modifiers;
use rustdian_core::{copy_into_folder, create_folder};

use super::popup_menu::MenuItem;
use super::*;

/// How long a row that was looked for stays marked.
pub const FLASH: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, Default)]
pub struct Picks {
    /// In the order they were picked.
    pub rows: Vec<PathBuf>,
    pub focus: Option<PathBuf>,
    /// The last row pressed: where a range starts.
    pub anchor: Option<PathBuf>,
    /// The explorer has the keyboard while this is what is open.
    pub keys: Option<Shown>,
    /// Faint until they are pasted.
    pub cut: Vec<PathBuf>,
    copied: Option<Copied>,
    /// The files that still have to be asked about before deleting them.
    doomed: VecDeque<PathBuf>,
    /// The row that takes the focus after that.
    after: Option<PathBuf>,
    pub flash: Option<PathBuf>,
}

/// The tab in use and its file.
pub type Shown = (usize, Option<PathBuf>);

#[derive(Debug, Clone)]
struct Copied {
    cut: bool,
    paths: Vec<PathBuf>,
}

impl Picks {
    fn all(&mut self) -> impl Iterator<Item = &mut PathBuf> {
        self.rows.iter_mut().chain(&mut self.focus).chain(&mut self.anchor).chain(&mut self.cut)
    }

    pub fn renamed(&mut self, from: &Path, to: &Path) {
        for path in self.all() {
            if let Ok(rest) = path.strip_prefix(from) {
                *path = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
            }
        }
    }

    pub fn forget(&mut self, gone: &Path) {
        for list in [&mut self.rows, &mut self.cut] {
            list.retain(|path| !path.starts_with(gone));
        }
        for place in [&mut self.focus, &mut self.anchor, &mut self.after] {
            place.take_if(|path| path.starts_with(gone));
        }
    }

    fn pick(&mut self, path: &Path) {
        if !self.rows.iter().any(|row| row == path) {
            self.rows.push(path.to_path_buf());
        }
    }

    /// What an action applies to.
    fn chosen(&self) -> Vec<PathBuf> {
        if self.rows.is_empty() { self.focus.iter().cloned().collect() } else { self.rows.clone() }
    }
}

/// Where an arrow goes from a row. Without one it starts at the end it comes from.
pub fn next_row(from: Option<usize>, rows: usize, down: bool) -> Option<usize> {
    match (from, down) {
        (None, true) => Some(0),
        (None, false) => rows.checked_sub(1),
        (Some(at), true) => Some(at + 1),
        (Some(at), false) => at.checked_sub(1),
    }
    .filter(|at| *at < rows)
}

/// Something else was copied after the rows.
pub fn clipboard_has_more(cx: &gpui::App) -> bool {
    cx.read_from_clipboard().is_some_and(|item| {
        item.entries().iter().any(|entry| match entry {
            gpui::ClipboardEntry::String(text) => !text.text().is_empty(),
            gpui::ClipboardEntry::Image(_) => true,
        })
    })
}

/// Without what is already inside of another one of them.
pub fn outermost(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().filter(|path| !paths.iter().any(|other| other != *path && path.starts_with(other))).cloned().collect()
}

/// Whether `path` can go to a folder: not to itself nor to one of its own.
pub fn fits(path: &Path, folder: &Path) -> bool {
    !folder.starts_with(path)
}

/// The row that takes the focus once some are gone: the one above them, or else the one below.
fn row_after(rows: &[PathBuf], focus: Option<&PathBuf>, gone: &[PathBuf]) -> Option<PathBuf> {
    let leaves = |path: &PathBuf| gone.iter().any(|gone| path.starts_with(gone));
    let at = |path: &PathBuf| rows.iter().position(|row| row == path);
    let above = focus.and_then(at).and_then(|at| rows[..=at].iter().rev().find(|row| !leaves(row)));
    above.or_else(|| rows[at(gone.first()?)?..].iter().find(|row| !leaves(row))).cloned()
}

impl AppShell {
    pub(super) fn shown(&self) -> Shown {
        self.layout.active_tab().map_or((0, None), |tab| (tab.id, tab.file_path.clone()))
    }

    pub(super) fn explorer_has_keys(&self) -> bool {
        self.explorer.picks.keys.as_ref().is_some_and(|shown| self.list_has_keys(Panel::Files, shown))
    }

    /// A list that took the keyboard has it while the same is open and nothing is being written.
    pub(super) fn list_has_keys(&self, panel: Panel, shown: &Shown) -> bool {
        *shown == self.shown()
            && self.layout.shows(panel)
            && self.explorer.renaming.is_none()
            && !self.editing_search
            && self.knowledge.filter_focused.is_none()
            && !self.editing_property()
            && !self.editing_footnote()
            && !self.editing_preview()
    }

    pub(super) fn explorer_takes_keys(&mut self, cx: &mut Context<Self>) {
        self.leave_other_fields(cx);
        self.explorer_keeps_keys();
        cx.notify();
    }

    /// What is open changed without leaving the explorer.
    pub(super) fn explorer_keeps_keys(&mut self) {
        self.knowledge.tree_keys = None;
        self.explorer.picks.keys = Some(self.shown());
    }

    /// A press in the list gives the keyboard to the explorer; one somewhere else, but not on a question, takes it away.
    pub(super) fn explorer_pressed_outside(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let inside = self.layout.shows(Panel::Files) && scroll_handle("files", cx).bounds().contains(&at);
        if self.dialog.is_none() && self.popup_menu.is_none() && self.prompt.is_none() {
            self.tree_pressed(at, cx);
            self.explorer.picks.keys = inside.then(|| self.shown());
        }
    }

    pub fn explorer_empty_pressed(&mut self, cx: &mut Context<Self>) {
        let picks = &mut self.explorer.picks;
        (picks.rows, picks.focus) = (Vec::new(), None);
        self.explorer_takes_keys(cx);
    }

    pub fn explorer_row_pressed(&mut self, path: PathBuf, folder: bool, mods: Modifiers, cx: &mut Context<Self>) {
        let ctrl = mods.secondary();
        if !ctrl && mods.alt && !mods.shift {
            let picks = &mut self.explorer.picks;
            if picks.rows.contains(&path) {
                picks.rows.retain(|row| *row != path);
            } else {
                picks.pick(&path);
                (picks.focus, picks.anchor) = (Some(path.clone()), Some(path));
            }
            return self.explorer_takes_keys(cx);
        }
        if !ctrl && mods.shift {
            let rows = self.explorer.rows();
            let at = |path: &PathBuf| rows.iter().position(|row| row == path);
            let from = self.explorer.picks.anchor.as_ref().and_then(at);
            let range = at(&path).map(|to| from.unwrap_or(to).min(to)..=from.unwrap_or(to).max(to));
            for row in range.map(|range| &rows[range]).unwrap_or_default() {
                self.explorer.picks.pick(row);
            }
            return self.explorer_takes_keys(cx);
        }
        if ctrl || folder || self.layout.active_file_path() != Some(path.as_path()) {
            let picks = &mut self.explorer.picks;
            (picks.rows, picks.focus) = (Vec::new(), None);
        }
        self.explorer_open_row(path, folder, mods, cx);
    }

    /// What a press does, or Enter on the row with the focus.
    fn explorer_open_row(&mut self, path: PathBuf, folder: bool, mods: Modifiers, cx: &mut Context<Self>) {
        let ctrl = mods.secondary();
        if !folder && !ctrl && self.layout.active_file_path() == Some(path.as_path()) {
            self.explorer.picks.focus = Some(path);
            return self.explorer_takes_keys(cx);
        }
        self.explorer.picks.anchor = Some(path.clone());
        if folder {
            self.explorer_toggle_folder(path, cx);
            self.explorer_takes_keys(cx);
        } else {
            self.explorer.picks.keys = None;
            match ctrl && mods.alt {
                true => self.explorer_open_file_to_right(path, cx),
                false => self.explorer_open_file(path, ctrl, cx),
            }
        }
    }

    fn explorer_focus(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.explorer.scroll_to(&path, 0., cx);
        self.explorer.picks.focus = Some(path);
        cx.notify();
    }

    /// Opens the folders over a row, marks it for a moment and gives it the keyboard.
    pub(super) fn explorer_point_at(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.explorer.show(path.clone(), cx);
        self.explorer.picks.focus = Some(path.clone());
        self.explorer.picks.flash = Some(path.clone());
        self.explorer_takes_keys(cx);
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = shell.update(cx, |shell, cx| {
                shell.explorer.picks.flash.take_if(|row| *row == path);
                cx.notify();
            });
        })
        .detach();
    }

    /// The keys of the explorer; it also keeps the letters from the note behind.
    pub(super) fn handle_explorer_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if !self.explorer_has_keys() {
            return false;
        }
        let mods = event.keystroke.modifiers;
        let (ctrl, shift) = (mods.secondary(), mods.shift);
        let focus = self.explorer.picks.focus.clone();
        let folder = focus.as_deref().is_some_and(Path::is_dir);
        let open = focus.as_ref().is_some_and(|path| self.explorer.expanded_folders.contains(path));
        match (event.keystroke.key.as_str(), focus) {
            _ if mods.alt => return false,
            (key @ ("up" | "down"), _) if !(ctrl && shift) => self.explorer_step(key == "down", ctrl, shift, cx),
            ("left", Some(path)) if !shift => self.explorer_close_at(path, folder, open, cx),
            ("right", Some(_)) if folder && open && !shift => {
                let filled = self.explorer.rows().iter().any(|row| row.parent() == self.explorer.picks.focus.as_deref());
                if filled {
                    self.explorer_step(true, false, false, cx);
                }
            }
            ("right", Some(path)) if folder && !shift => {
                self.explorer.expanded_folders.insert(path);
                cx.notify();
            }
            ("right" | "enter", Some(path)) if !shift => self.explorer_open_row(path, folder, mods, cx),
            ("space", Some(path)) if !shift && !ctrl => self.explorer_open_row(path, folder, mods, cx),
            ("escape", _) => {
                self.explorer.picks.rows.clear();
                cx.notify();
            }
            ("f2", Some(path)) if !shift && !ctrl => self.start_name_edit(NamePlace::Explorer, path, None, cx),
            ("delete", _) if !shift && !ctrl => self.explorer_delete_chosen(cx),
            ("c", _) if ctrl && !shift => self.explorer_copy(false, cx),
            ("x", _) if ctrl && !shift => self.explorer_copy(true, cx),
            ("v", _) if ctrl && !shift => self.explorer_paste(cx),
            _ => return self.list_swallows(&event.keystroke),
        }
        true
    }

    /// Whether a list with the keyboard keeps a key it does not use: all but those of the commands.
    pub(super) fn list_swallows(&self, key: &gpui::Keystroke) -> bool {
        let command = self.custom_command(key).or_else(|| self.editor_command(key));
        let tab = key.modifiers.secondary() && key.key.parse::<usize>().is_ok();
        !tab && command.is_none_or(|command| matches!(command, CommandId::Edit(_)))
    }

    fn explorer_step(&mut self, down: bool, opens: bool, picks: bool, cx: &mut Context<Self>) {
        let rows = self.explorer.rows();
        let state = &self.explorer.picks;
        let at = |path: &PathBuf| rows.iter().position(|row| row == path);
        let from = state.focus.as_ref().and_then(at).or_else(|| state.anchor.as_ref().and_then(at)).or_else(|| state.rows.last().and_then(at));
        let Some(next) = next_row(from, rows.len(), down).map(|at| rows[at].clone()) else { return };
        if picks {
            for row in from.map(|at| rows[at].clone()).iter().chain([&next]) {
                self.explorer.picks.pick(row);
            }
        }
        self.explorer_focus(next.clone(), cx);
        if opens && !next.is_dir() && self.layout.active_file_path() != Some(next.as_path()) {
            self.explorer.picks.anchor = Some(next.clone());
            self.explorer_open_file(next, false, cx);
            self.explorer_takes_keys(cx);
        }
    }

    fn explorer_close_at(&mut self, path: PathBuf, folder: bool, open: bool, cx: &mut Context<Self>) {
        let above = path.parent().filter(|above| Some(*above) != self.explorer.vault_root.as_deref()).map(Path::to_path_buf);
        match above {
            _ if folder && open => {
                self.explorer.expanded_folders.remove(&path);
            }
            Some(above) => {
                if !folder {
                    self.explorer.expanded_folders.remove(&above);
                }
                self.explorer_focus(above, cx);
            }
            None if !folder => self.explorer.expanded_folders.clear(),
            None => {}
        }
        cx.notify();
    }

    // --- What is done to several

    fn explorer_delete_chosen(&mut self, cx: &mut Context<Self>) {
        let gone = self.explorer.picks.chosen();
        self.explorer.picks.after = row_after(&self.explorer.rows(), self.explorer.picks.focus.as_ref(), &gone);
        self.delete_each(gone, cx);
    }

    /// Asks about one after the other.
    fn delete_each(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.explorer.picks.doomed = paths.into();
        self.delete_next(cx);
    }

    pub(super) fn delete_next(&mut self, cx: &mut Context<Self>) {
        while self.dialog.is_none()
            && let Some(path) = self.explorer.picks.doomed.pop_front()
        {
            if path.exists() {
                let folder = path.is_dir();
                self.request_delete(path, folder, cx);
            }
        }
        if self.dialog.is_none() {
            self.explorer.picks.after = None;
        }
    }

    /// Something was deleted while the explorer had the keyboard.
    pub(super) fn explorer_lost(&mut self, path: &Path, had_keys: bool, cx: &mut Context<Self>) {
        self.explorer.picks.forget(path);
        if let Some(next) = self.explorer.picks.after.clone() {
            self.explorer_focus(next, cx);
        }
        if had_keys {
            self.explorer_keeps_keys();
        }
    }

    fn explorer_copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let chosen = self.explorer.picks.chosen();
        if chosen.is_empty() {
            return;
        }
        self.explorer.picks.copied = Some(Copied { cut, paths: outermost(&chosen) });
        if cut {
            self.explorer.picks.cut = chosen;
        }
        // Text copied later takes the place of the files.
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
        cx.notify();
    }

    fn explorer_paste(&mut self, cx: &mut Context<Self>) {
        let other = clipboard_has_more(cx);
        let (Some(Copied { cut, paths }), Some(root), false) = (self.explorer.picks.copied.clone(), self.explorer.vault_root.clone(), other) else { return };
        let folder = match self.explorer.picks.focus.clone() {
            Some(path) if path.is_dir() => path,
            Some(path) => path.parent().map_or(root, Path::to_path_buf),
            None => root,
        };
        let paths = paths.into_iter().filter(|path| path.exists() && fits(path, &folder)).collect::<Vec<_>>();
        if paths.is_empty() {
            return;
        }
        let made = if cut {
            self.move_all(paths, &folder, cx)
        } else {
            if !self.save_open_notes(cx) {
                return;
            }
            let mut made = Vec::new();
            for path in paths {
                match copy_into_folder(&path, &folder) {
                    Ok(copy) => made.push(copy),
                    Err(error) => self.notice(format!("No se pudo copiar: {error}"), cx),
                }
            }
            self.refresh_explorer_tree(cx);
            made
        };
        self.explorer.picks.cut.clear();
        if let Some(first) = made.first().cloned() {
            self.explorer_point_at(first, cx);
        }
        self.explorer.picks.rows = made;
        cx.notify();
    }

    /// Moves them together, with a single question about their links. Answers where they are.
    pub(super) fn move_all(&mut self, paths: Vec<PathBuf>, folder: &Path, cx: &mut Context<Self>) -> Vec<PathBuf> {
        let paths = outermost(&paths).into_iter().filter(|path| path.parent() != Some(folder) && fits(path, folder)).collect::<Vec<_>>();
        if paths.is_empty() || !self.save_open_notes(cx) {
            return Vec::new();
        }
        let mut moved = Vec::new();
        for path in paths {
            match rustdian_core::move_entry(&path, folder) {
                Ok(target) => moved.push((path, target)),
                Err(error) => self.notice(format!("No se pudo mover: {error}"), cx),
            }
        }
        let targets = moved.iter().map(|(_, target)| target.clone()).collect();
        if !moved.is_empty() {
            self.entries_moved(moved, cx);
        }
        cx.notify();
        targets
    }

    /// The menu of a row; one of several picked has that of all of them.
    pub fn explorer_row_menu(&mut self, path: PathBuf, folder: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        let several = self.explorer.picks.rows.len() > 1 && self.explorer.picks.rows.contains(&path);
        if several {
            self.show_picked_menu(&path, folder, position, cx);
            self.explorer.context_menu = Some(path.clone());
        } else {
            self.explorer_open_context_menu(path.clone(), folder, position, cx);
        }
        self.explorer_keeps_keys();
        if Some(&path) != self.explorer.vault_root.as_ref() {
            self.explorer.picks.focus = Some(path);
        }
        cx.notify();
    }

    fn show_picked_menu(&mut self, path: &Path, folder: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        let picked = self.explorer.picks.rows.clone();
        let inside = if folder { Some(path) } else { path.parent() }.map(Path::to_path_buf);
        let count = outermost(&picked).len();
        let new = format!("Nueva carpeta con la selección de ({count} elemento{})", if count == 1 { "" } else { "s" });
        let (group, gone) = (picked.clone(), picked.clone());
        let mut items = vec![
            Some(MenuItem::new(new, Some(ObsidianIcon::FolderPlus), move |shell, _, cx| {
                if let Some(inside) = &inside {
                    shell.gather(group.clone(), inside, cx);
                }
            })),
        ];
        items.extend(Self::several_files_items(picked));
        items.extend([None, Some(MenuItem::new("Borrar", Some(ObsidianIcon::Trash2), move |shell, _, cx| shell.delete_each(gone.clone(), cx)).danger())]);
        self.show_menu(position, items, cx);
    }

    /// What any menu offers for several files.
    pub(super) fn several_files_items(files: Vec<PathBuf>) -> [Option<MenuItem>; 3] {
        let marked = files.clone();
        [
            None,
            Some(MenuItem::new(format!("Mover {} elementos a...", files.len()), Some(ObsidianIcon::FolderTree), move |shell, _, cx| shell.request_moves(files.clone(), cx))),
            Some(MenuItem::new("Marcar...", Some(ObsidianIcon::Bookmark), move |shell, _, cx| shell.bookmark_paths(&marked, cx))).map(|item| item.of("bookmarks")),
        ]
    }

    /// Puts them in a new folder and asks for its name.
    fn gather(&mut self, paths: Vec<PathBuf>, inside: &Path, cx: &mut Context<Self>) {
        match create_folder(inside, None) {
            Ok(made) => {
                self.move_all(paths, &made, cx);
                self.explorer.picks.rows.clear();
                self.refresh_explorer_tree(cx);
                self.explorer.show(made.clone(), cx);
                self.start_name_edit(NamePlace::Explorer, made, None, cx);
            }
            Err(error) => self.notice(format!("No se pudo crear la carpeta: {error}"), cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_several_rows_become() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        assert_eq!(outermost(&paths(&["a", "a/b.md", "a2.md", "c/d.md"])), paths(&["a", "a2.md", "c/d.md"]));
        assert!(!fits(Path::new("a"), Path::new("a/b")) && !fits(Path::new("a"), Path::new("a")) && fits(Path::new("a/b"), Path::new("a")));

        let rows = paths(&["a", "a/1.md", "a/2.md", "b.md", "c.md"]);
        let after = |focus: &str, gone: &[&str]| row_after(&rows, Some(&focus.into()), &paths(gone));
        assert_eq!(after("b.md", &["b.md"]), Some("a/2.md".into()));
        assert_eq!(after("a/2.md", &["a"]), Some("b.md".into()));
        assert_eq!(after("c.md", &["b.md", "c.md"]), Some("a/2.md".into()));

        let mut picks = Picks { rows: paths(&["a/1.md", "b.md"]), focus: Some("a".into()), ..Picks::default() };
        picks.renamed(Path::new("a"), Path::new("z/a"));
        assert_eq!((picks.rows.clone(), picks.focus.clone()), (paths(&["z/a/1.md", "b.md"]), Some("z/a".into())));
        picks.forget(Path::new("z/a"));
        assert_eq!((picks.rows, picks.focus), (paths(&["b.md"]), None));
    }
}
