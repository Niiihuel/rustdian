//! Editing the name of a note or folder in place. Rules in `docs/specs/fase-2-file-explorer.md` §7.

use crate::workspace_state::{TabItem, TabKind};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, Bounds, Context, IntoElement, KeyDownEvent, MouseDownEvent, ParentElement, Pixels, Styled, canvas, div, px,
};
use rustdian_core::{rename_entry, renamed_path};
use rustdian_theme::AppTheme;

use super::AppShell;
use crate::text_field::{FieldKey, TextField};
use crate::tooltip::render_error_tooltip;

#[cfg(windows)]
pub(super) const FORBIDDEN: (&[char], &str) = (
    &['*', '"', '\\', '/', '<', '>', ':', '|', '?'],
    "El nombre de archivo no puede contener ninguno de los siguientes caracteres: * \" \\ / < > : | ?",
);
#[cfg(not(windows))]
pub(super) const FORBIDDEN: (&[char], &str) = (
    &['\\', '/', ':'],
    "El nombre de archivo no puede contener ninguno de los siguientes caracteres: \\ / :",
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamePlace {
    Explorer,
    /// The title over the text of a tab.
    Title(usize),
    /// The one in the header of its pane.
    Header(usize),
}

#[derive(Debug, Clone)]
pub struct NameEdit {
    pub place: NamePlace,
    pub path: PathBuf,
    field: TextField,
    problem: Option<Problem>,
    /// Where the field was last painted.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Problem {
    pub text: &'static str,
    /// The others are only a warning.
    pub blocks: bool,
}

pub(super) fn entry_name(path: &Path) -> String {
    let name = if path.is_dir() { path.file_name() } else { path.file_stem() };
    name.unwrap_or_default().to_string_lossy().into_owned()
}

pub(super) fn name_problem(path: &Path, name: &str) -> Option<Problem> {
    let name = name.trim();
    let taken = !name.is_empty() && renamed_path(path, name).is_ok_and(|target| target != path && target.exists());
    let taken = taken.then_some(Problem { text: "Ya hay un archivo con ese nombre", blocks: true });
    letters_problem(name).filter(|problem| problem.blocks).or(taken).or_else(|| letters_problem(name))
}

/// What is wrong with a name, wherever its file goes.
pub(super) fn letters_problem(name: &str) -> Option<Problem> {
    let blocks = |text| Some(Problem { text, blocks: true });
    if name.contains(FORBIDDEN.0) {
        blocks(FORBIDDEN.1)
    } else if name.starts_with('.') {
        blocks("El nombre de archivo no debe empezar con un punto.")
    } else if name.contains(['#', '^', '[', ']', '|']) {
        let text = "Los enlaces no funcionarán con nombres de archivos que contengan estos caracteres: # ^ [ ] |";
        Some(Problem { text, blocks: false })
    } else {
        None
    }
}

impl NameEdit {
    pub fn field(&self) -> &TextField {
        &self.field
    }

    pub fn error(&self, theme: &AppTheme) -> Option<impl IntoElement + use<>> {
        let width = if self.place == NamePlace::Explorer { px(200.) } else { px(400.) };
        self.problem.map(|problem| render_error_tooltip(problem.text, width, theme))
    }
}

impl AppShell {
    /// Edits the name of `path`, with the caret at byte `at` or everything selected.
    pub(crate) fn start_name_edit(&mut self, place: NamePlace, path: PathBuf, at: Option<usize>, cx: &mut Context<Self>) {
        self.finish_name_edit(cx);
        self.finish_property_edit(cx);
        self.close_all_popups();
        self.editing_search = false;
        self.knowledge.filter_focused = None;
        // Only notes have a title over their text, and it can be hidden.
        let titled = |id| self.config.settings.inline_title && self.layout.find_tab_by_id(id).is_none_or(|tab| tab.kind == TabKind::MarkdownFile);
        let place = match place {
            NamePlace::Title(id) if !titled(id) => NamePlace::Header(id),
            place => place,
        };
        let mut field = TextField::new(entry_name(&path));
        match at {
            Some(at) => field.press(at, false, 1),
            None => field.select_all(),
        }
        if place == NamePlace::Explorer {
            self.explorer.selected_path = Some(path.clone());
            self.explorer.picks.focus = Some(path.clone());
            self.explorer_keeps_keys();
        }
        self.explorer.renaming = Some(NameEdit { place, path, field, problem: None, bounds: Rc::default() });
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Edits the title of `path` if it is the note in view.
    pub(crate) fn edit_active_title(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(tab) = self.layout.active_tab().filter(|tab| tab.file_path.as_deref() == Some(path)) {
            self.start_name_edit(NamePlace::Title(tab.id), path.to_owned(), None, cx);
        }
    }

    pub(crate) fn cancel_name_edit(&mut self, cx: &mut Context<Self>) {
        self.explorer.renaming = None;
        cx.notify();
    }

    /// Leaves the field: keeps the new name if it can be used and the old one if not.
    pub(crate) fn finish_name_edit(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.explorer.renaming.take() else { return };
        cx.notify();
        // Checked again: another program may have taken the name meanwhile.
        let name = edit.field.text().trim();
        if name_problem(&edit.path, name).is_none_or(|problem| !problem.blocks) {
            self.rename_file(edit.path, name, cx);
        }
    }

    /// Says whether the file has another name now.
    pub(super) fn rename_file(&mut self, path: PathBuf, name: &str, cx: &mut Context<Self>) -> bool {
        if name.is_empty() || name == entry_name(&path) {
            return false;
        }
        if let Some(problem) = name_problem(&path, name).filter(|problem| problem.blocks) {
            self.notice(problem.text, cx);
            return false;
        }
        if !self.save_open_notes(cx) {
            return false;
        }
        match rename_entry(&path, name) {
            Ok(new_path) => {
                self.entry_moved(path, new_path, cx);
                return true;
            }
            Err(error) => self.explorer.status_notice = Some(format!("Error al renombrar: {error}")),
        }
        false
    }

    /// A press anywhere else takes the focus from the field.
    pub(super) fn name_pressed_outside(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if self.explorer.renaming.as_ref().is_some_and(|edit| !edit.bounds.get().contains(&event.position)) {
            self.finish_name_edit(cx);
        }
        self.explorer_pressed_outside(event.position, cx);
    }

    pub(super) fn name_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(edit) = self.explorer.renaming.as_mut() else { return };
        let title = edit.place != NamePlace::Explorer;
        match event.keystroke.key.as_str() {
            "escape" => self.cancel_name_edit(cx),
            key if key == "enter" || title && matches!(key, "tab" | "down") => {
                edit.problem = name_problem(&edit.path, edit.field.text());
                let blocked = edit.problem.is_some_and(|problem| problem.blocks);
                let below = matches!(edit.place, NamePlace::Title(_)) && key == "down";
                if !blocked && !edit.field.text().trim().is_empty() {
                    self.finish_name_edit(cx);
                    if below {
                        self.enter_properties(false, cx);
                    }
                }
            }
            _ => match edit.field.key(event, cx) {
                FieldKey::Changed => edit.problem = name_problem(&edit.path, edit.field.text()),
                FieldKey::Moved => {}
                FieldKey::Ignored => return,
            },
        }
        self.reset_caret_blink(cx);
        cx.notify();
        cx.stop_propagation();
    }

    /// The name of a note over its text: `.inline-title` (`--inline-title-size: 1.618em`, `weight: 700`, `mb: 0.5em`).
    pub(super) fn note_title(&self, tab: &TabItem, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (size, height) = theme.note_metrics(rustdian_theme::NoteMetrics::InlineTitle);
        let (id, path, place) = (tab.id, tab.file_path.clone(), NamePlace::Title(tab.id));
        let field = self.name_field(place, theme, cx);
        let editing = field.is_some();
        let text = gpui::StyledText::new(tab.title.clone());
        let layout = text.layout().clone();
        div()
            .id(("inline-note-title", id))
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .w_full()
            .mb(size * 0.5 - px(0.4))
            .when(path.is_some(), |el| el.cursor_text())
            .text_size(size)
            // GPUI rounds the baseline down; the extra comes off the margin.
            .line_height(height + px(0.4))
            .font_weight(gpui::FontWeight::BOLD)
            // shortcut: without the letter spacing if the text has another font.
            .when(theme.typography.font_text == "Inter Variable", |el| el.font_family("Rustdian Title"))
            .text_color(theme.colors.text_normal)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    let Some(path) = &path else { return };
                    cx.stop_propagation();
                    if !editing {
                        let at = crate::text_field::text_index(&layout, event.position, false);
                        if let Some(group) = shell.layout.group_of_tab(id) {
                            shell.layout.focus_group(group);
                        }
                        shell.start_name_edit(place, path.clone(), Some(at), cx);
                    }
                }),
            )
            .child(field.unwrap_or_else(|| div().w_full().min_w_0().child(text).into_any_element()))
            .when(editing, |el| el.children(self.name_error(theme)))
            .into_any_element()
    }

    // shortcut: one line that scrolls, a title long enough to wrap needs a field with several.
    pub(super) fn name_field(&self, place: NamePlace, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.explorer.renaming.as_ref().filter(|edit| edit.place == place)?;
        let text = self.field_text("name-field", &edit.field, "", true, theme, cx, |shell| {
            shell.explorer.renaming.as_mut().map(|edit| &mut edit.field)
        });
        let bounds = edit.bounds.clone();
        // A field rounds the height of its line, which would lift the title when the caret enters.
        let drop = if matches!(place, NamePlace::Title(_)) { px(0.6) } else { px(0.) };
        let field = div().relative().top(drop).flex_1().min_w_0().text_color(theme.colors.text_normal).cursor_text().child(text);
        Some(field.child(canvas(move |painted, _, _| bounds.set(painted), |_, _, _, _| {}).absolute().size_full()).into_any_element())
    }
}

impl AppShell {
    pub(super) fn name_error(&self, theme: &AppTheme) -> Option<AnyElement> {
        Some(self.explorer.renaming.as_ref()?.error(theme)?.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_cannot_be_used_are_told_apart_from_the_unwise() {
        let dir = std::env::temp_dir().join(format!("rustdian-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("Nota.md");
        std::fs::write(&note, "").unwrap();
        std::fs::write(dir.join("Otra.md"), "").unwrap();
        let blocks = |name| name_problem(&note, name).map(|problem| problem.blocks);
        for (name, expected) in [
            ("Nota", None),
            ("", None),
            ("Nueva", None),
            ("Otra", Some(true)),
            ("a:b", Some(true)),
            ("a/b", Some(true)),
            (".oculta", Some(true)),
            ("a#b", Some(false)),
        ] {
            assert_eq!(blocks(name), expected, "{name}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
