//! The questions asked before deleting, merging and correcting links (Fase 5 spec, §13).

use gpui::{FontWeight, deferred};
use rustdian_core::{ExtractLeaves, OrphanAttachments, TrashKind};
use rustdian_core::knowledge::{Moved, MovedHeadings, RelinkedNote, heading_target, merge_notes, relink};

use super::knowledge_ui::{copy_results::CopyStyle, ring};
use super::orphans::Orphans;
use super::prompt::PromptKind;
use super::*;
use crate::text_field::{FieldText, TextField};

pub(super) enum Question {
    /// `links` is how many lead to it.
    Delete { path: PathBuf, folder: bool, full: bool, kind: TrashKind, links: usize },
    /// Attachments that only the deleted note used.
    Orphans(Orphans),
    Merge { from: PathBuf, into: PathBuf, above: bool },
    /// Notes with their links corrected, not written yet.
    Relink(Vec<RelinkedNote>),
    Rename { what: Renamed, field: TextField, problem: Option<&'static str> },
    ClearSnapshots,
    /// The layouts saved by name, with the cross that has the pointer over it.
    Layouts { field: TextField, over: Option<usize> },
    CopyResults(CopyStyle),
    /// Whether to show the value of a property as the type chosen for it.
    Adapt { tab: usize, key: String, from: &'static str, to: &'static str },
}

pub(super) enum Renamed {
    /// The address of a page: of a new card in this place, or of a card.
    NewPage(usize, crate::canvas_board::Rect),
    Page(usize, String),
    /// The file for the text of a card.
    CardFile(usize, String),
    /// The one in this line of the open note.
    Heading(usize),
    File(PathBuf),
}

impl Renamed {
    /// What is wrong with a name, to show it while writing or, when saving, to stay in the window.
    fn problem(&self, name: &str, saving: bool) -> Option<&'static str> {
        let problem = match self {
            Self::NewPage(..) | Self::Page(..) => return (!super::canvas_ui::is_address(name)).then_some("Invalid URL"),
            Self::Heading(_) => None,
            Self::CardFile(..) if name.is_empty() && !saving => None,
            Self::CardFile(..) | Self::File(_) if name.is_empty() => return Some("El nombre de archivo no puede estar vacío."),
            Self::CardFile(..) => name_edit::letters_problem(name),
            Self::File(path) => name_edit::name_problem(path, name),
        };
        problem.filter(|problem| problem.blocks || !saving).map(|problem| problem.text)
    }
}

pub(super) struct Dialog {
    pub(super) question: Question,
    dont_ask: bool,
    /// The button that Enter presses.
    focused: usize,
    /// Opened by pressing a button, so no ring until the keyboard is used.
    pub(super) pressed: bool,
    /// Over the settings, wherever they are.
    pub(super) in_settings: bool,
}

/// The cross in the corner of a window.
pub(super) fn close_button(id: &'static str, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    let hover = theme.colors.background_modifier_hover;
    div()
        .id(id)
        .group(ICON_GROUP)
        .absolute()
        .top(px(6.))
        .right(px(12.))
        .flex()
        .items_center()
        .justify_center()
        .size(px(24.))
        .rounded(px(4.))
        .cursor_pointer()
        .hover(move |el| el.bg(hover))
        .child(obsidian_icon(ObsidianIcon::X, px(16.), theme.colors.icon_color))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ButtonKind {
    Normal,
    Accent,
    Danger,
    /// Red text, for an action beside the ones of the window.
    SoftDanger,
}

pub(super) fn dialog_button(
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    kind: ButtonKind,
    focused: bool,
    theme: &AppTheme,
) -> gpui::Stateful<gpui::Div> {
    let colors = &theme.colors;
    let red = colors.background_modifier_error;
    let (background, hover, text) = match kind {
        ButtonKind::Normal => (colors.interactive_normal, colors.interactive_hover, colors.text_normal),
        ButtonKind::Accent => (colors.interactive_accent, colors.interactive_accent_hover, colors.text_on_accent),
        ButtonKind::Danger => (red, red, gpui::white()),
        ButtonKind::SoftDanger => (colors.background_primary.blend(red.opacity(0.1)), colors.background_primary.blend(red.opacity(0.2)), red),
    };
    div()
        .id(id)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .h(px(30.))
        .px(px(12.))
        // Chromium puts the letters this much lower.
        .pt(px(0.54))
        .rounded(px(5.))
        .text_size(px(13.))
        .cursor_pointer()
        .text_color(text)
        .child(button_face(background, hover, !focused, theme))
        .when(focused, |el| el.child(ring(px(3.), px(5.), colors.background_modifier_border_focus)))
        .child(label)
}

pub(super) fn check_box(checked: bool, size: Pixels, theme: &AppTheme) -> gpui::Div {
    let colors = &theme.colors;
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(px(4.))
        .border_1()
        .border_color(if checked { colors.interactive_accent } else { colors.text_faint })
        .when(checked, |el| el.bg(colors.interactive_accent).child(obsidian_icon(ObsidianIcon::CheckboxMark, size * 0.65, colors.background_primary)))
}

/// The box of a small window.
pub(super) fn dialog_card(id: &'static str, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    let colors = &theme.colors;
    div()
        .id(id)
        .relative()
        .flex()
        .flex_col()
        .w(px(560.))
        .p(px(16.))
        .rounded(theme.radius.l)
        .border_1()
        .border_color(gpui::transparent_black())
        .bg(colors.background_primary)
        .shadow(theme.modal_shadow())
        // GPUI paints a border over the contents, and a list may stick out of the window.
        .child(ring(px(1.), theme.radius.l - px(1.), colors.background_modifier_border_hover))
        .text_size(px(15.))
        .line_height(px(19.5))
        .text_color(colors.text_normal)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub(super) fn dialog_backdrop(id: &'static str, card: impl IntoElement, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .occlude()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.modal_backdrop_color)
        .child(card)
}

/// The label and whether it is the dangerous one.
type Choices = &'static [(&'static str, bool)];

impl Question {
    pub(super) fn field_mut(&mut self) -> Option<&mut TextField> {
        match self {
            Self::Rename { field, .. } | Self::Layouts { field, .. } => Some(field),
            _ => None,
        }
    }

    fn choices(&self) -> Choices {
        match self {
            Self::Delete { .. } | Self::Orphans(_) => &[("Cancelar", false), ("Eliminar", true)],
            Self::Merge { .. } => &[("Combinar", true), ("Cancelar", false)],
            Self::Rename { .. } => &[("Guardar", false), ("Cancelar", false)],
            Self::Layouts { .. } | Self::CopyResults(_) => &[("Guardar", false)],
            Self::Adapt { .. } => &[("Actualizar", false), ("Cancelar", false)],
            Self::ClearSnapshots => &[("Limpiar", true), ("Cancelar", false)],
            Self::Relink(_) => &[("Siempre actualizar", false), ("Solo una vez", false), ("No actualizar", false)],
        }
    }

    fn text(&self) -> (SharedString, Vec<String>) {
        let stem = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let (title, text) = match self {
            Self::Adapt { from, to, .. } => {
                let text = format!("Tus datos de {from} no son compatibles. Se adaptarán para ajustarse al nuevo formato.");
                return (format!("¿Mostrar como {to}?").into(), vec![text]);
            }
            Self::Orphans(orphans) => {
                let text = match orphans.files.len() {
                    1 => "Este adjunto ya no se usa en ninguna nota. ¿Quieres eliminarlo?".into(),
                    count => format!("Estos {count} adjuntos ya no se usan en ninguna nota. ¿Quieres eliminarlos?"),
                };
                ("¿Eliminar adjuntos del archivo?", vec![text])
            }
            Self::Delete { path, folder, kind, .. } => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let mut text = vec![format!("¿Está seguro de que quiere eliminar \"{name}\"?")];
                match kind {
                    TrashKind::System => text.push("Será movido a la papelera de su sistema.".into()),
                    TrashKind::Vault => text.push("Será movido a la papelera de rustdian, la cual se encuentra en la carpeta \".trash\" que está oculta dentro de su bóveda.".into()),
                    TrashKind::Permanent => {}
                }
                (if *folder { "Eliminar carpeta" } else { "Eliminar archivo" }, text)
            }
            Self::Merge { from, into, .. } => {
                let (from, into) = (stem(from), stem(into));
                let text = format!(
                    "¿Está seguro de que deseas combinar \"{from}\" en \"{into}\"? \"{from}\" será eliminado."
                );
                ("Combinar archivo", vec![text])
            }
            Self::ClearSnapshots => ("Limpiar historial", Vec::new()),
            Self::Rename { what: Renamed::Heading(_), .. } => ("Renombrar el encabezado", Vec::new()),
            // They draw their own window.
            Self::Layouts { .. } | Self::CopyResults(_) => ("", Vec::new()),
            Self::Rename { what: Renamed::NewPage(..) | Renamed::Page(..), .. } => ("Ingrese la URL", Vec::new()),
            Self::Rename { what: Renamed::File(path), .. } if is_markdown_file(path) => ("Renombrar archivo", Vec::new()),
            Self::Rename { what: Renamed::File(_) | Renamed::CardFile(..), .. } => ("Nombre de archivo", Vec::new()),
            Self::Relink(notes) => {
                let links: usize = notes.iter().map(|note| note.links).sum();
                let count = |number: usize, one: &str, many: &str| format!("{number} {}", if number == 1 { one } else { many });
                let (links, files) = (count(links, "enlace", "enlaces"), count(notes.len(), "archivo", "archivos"));
                let text = vec![
                    "¿Quiere actualizar los enlaces internos que enlazan a este archivo?".into(),
                    format!("Esto afectará {links} en {files}."),
                ];
                ("Actualizar enlaces", text)
            }
        };
        (title.into(), text)
    }

    /// What goes after the text, in the color of warnings.
    fn warnings(&self) -> Vec<String> {
        match self {
            Self::Delete { full, kind, links, .. } => {
                let mut text: Vec<String> = Vec::new();
                if *kind == TrashKind::Permanent {
                    text.push("Este archivo será eliminado permanentemente.".into());
                }
                if *full {
                    text.push("Esta carpeta no está vacía.".into());
                    text.push("Si continúa, todos los archivos en esta carpeta serán eliminados.".into());
                }
                match links {
                    0 => {}
                    1 => text.push("Actualmente hay 1 enlace que apunta a este archivo.".into()),
                    links => text.push(format!("Actualmente hay {links} enlaces que apuntan a este archivo.")),
                }
                text
            }
            Self::ClearSnapshots => vec![
                "¿Está seguro de que quiere borrar todas las capturas? Tenga en cuenta que solo se eliminarán las capturas. Los archivos en su bóveda no serán afectados.".into(),
            ],
            _ => Vec::new(),
        }
    }
}

impl AppShell {
    pub(super) fn ask(&mut self, question: Question, cx: &mut Context<Self>) {
        let in_settings = matches!(question, Question::ClearSnapshots);
        self.close_all_popups();
        let focused = question.choices().iter().position(|(_, danger)| *danger).unwrap_or(0);
        self.dialog = Some(Dialog { question, dont_ask: false, focused, pressed: false, in_settings });
        self.take_focus = !in_settings;
        cx.notify();
    }

    pub(super) fn request_delete(&mut self, path: PathBuf, folder: bool, cx: &mut Context<Self>) {
        self.doomed_image = None;
        self.ask_delete(path, folder, cx);
    }

    /// Deletes the file of an image, and then the image from the note where it was pressed.
    pub(super) fn request_image_delete(&mut self, path: PathBuf, tab: usize, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.doomed_image = Some((path.clone(), tab, range));
        self.ask_delete(path, false, cx);
    }

    fn ask_delete(&mut self, path: PathBuf, folder: bool, cx: &mut Context<Self>) {
        if !self.config.settings.confirm_delete {
            self.close_all_popups();
            self.delete_with_attachments(&path, cx);
            return;
        }
        let full = folder && std::fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_some());
        let links = self.knowledge.index.incoming(&path).iter().map(|note| note.mentions.len()).sum();
        self.ask(Question::Delete { path, folder, full, kind: self.config.settings.trash, links }, cx);
    }

    /// The attachments linked from a note, or the notes of a folder, and from nowhere else.
    fn only_attachments_of(&self, path: &Path) -> Vec<PathBuf> {
        let index = &self.knowledge.index;
        let shown = |note: &Path, at: usize| index.note_text(note).is_some_and(|text| text[at..].starts_with('!') || text[..at].ends_with('!'));
        let notes = || index.notes().filter(|note| note.path.starts_with(path));
        // Links go before what is embedded.
        let links = [false, true].into_iter().flat_map(|embed| {
            notes().flat_map(move |note| index.outgoing(&note.path).iter().filter(move |link| shown(&note.path, link.link.range.start) == embed))
        });
        let mut files = Vec::new();
        for file in links.filter_map(|link| link.resolved_path.as_ref()).filter(|file| !is_markdown_file(file) && !file.starts_with(path)) {
            if !files.contains(file) {
                files.push(file.clone());
            }
        }
        files.retain(|file| index.incoming(file).iter().all(|links| links.source.path.starts_with(path)));
        files
    }

    fn delete_with_attachments(&mut self, path: &Path, cx: &mut Context<Self>) {
        let orphans = self.only_attachments_of(path);
        if !self.delete_now(path, cx) || orphans.is_empty() {
            return;
        }
        match self.config.settings.orphan_attachments {
            OrphanAttachments::Ask => self.ask(Question::Orphans(Orphans::new(orphans)), cx),
            OrphanAttachments::Delete => self.delete_orphans(orphans, cx),
            OrphanAttachments::Keep => {}
        }
    }

    fn delete_orphans(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        for file in files {
            self.delete_now(&file, cx);
        }
    }

    fn delete_now(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let had_keys = self.explorer_has_keys();
        let deleted = delete_entry(path, self.explorer.vault_root.as_deref().unwrap_or(path), self.config.settings.trash);
        match &deleted {
            Ok(()) => {
                self.explorer.status_notice = None;
                self.explorer.expanded_folders.remove(path);
                self.explorer.selected_path.take_if(|selected| selected == path);
                self.forget_file(path);
                self.refresh_explorer_tree(cx);
                self.explorer_lost(path, had_keys, cx);
                if let Some((_, tab, range)) = self.doomed_image.take_if(|(doomed, ..)| doomed == path) {
                    self.change_image(tab, |editor| editor.remove_image(&range), cx);
                }
            }
            Err(rustdian_core::CoreError::Trash(name)) => self.notice_with_settings(
                format!("No se pudo mover «{name}» a la papelera del sistema. Para eliminarlo de todos modos, cambia el ajuste «Archivos eliminados»."),
                settings_ui::Page::Files,
                cx,
            ),
            Err(error) => self.explorer.status_notice = Some(format!("No se pudo eliminar: {error}")),
        }
        cx.notify();
        deleted.is_ok()
    }

    /// The tabs with something that was deleted go back to what they had before.
    pub(super) fn forget_file(&mut self, path: &Path) {
        let root = self.explorer.vault_root.clone().unwrap_or_default();
        self.layout.handle_deleted_path(path, &root);
        if self.config.settings.auto_reveal {
            self.explorer.selected_path = self.layout.active_file_path().map(Path::to_path_buf);
        }
    }

    // --- Moving

    pub(super) fn request_move(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.request_moves(vec![path], cx);
    }

    pub(super) fn request_moves(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.open_prompt(PromptKind::Move(paths), cx);
    }

    pub(super) fn choose_merge(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.open_prompt(PromptKind::Merge(path), cx);
    }

    /// Links are read from disk, so what is being written has to be there first.
    pub(super) fn save_open_notes(&mut self, cx: &mut Context<Self>) -> bool {
        for id in self.layout.unsaved_tabs() {
            self.save_tab_immediately(id, cx);
        }
        self.save_boards(cx) && self.layout.unsaved_tabs().is_empty()
    }

    /// Everything that named the old path follows the file, and its links are reviewed once indexed.
    pub(super) fn entry_moved(&mut self, from: PathBuf, to: PathBuf, cx: &mut Context<Self>) {
        self.entries_moved(vec![(from, to)], cx);
    }

    pub(super) fn entries_moved(&mut self, mut paths: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        let had_keys = self.explorer_has_keys();
        self.explorer.status_notice = None;
        for (from, to) in &paths {
            self.explorer.remap_paths_after_rename(from, to);
            self.recent_moved(from, to);
            self.bookmarked_entry_moved(from, to, cx);
            if let Some(root) = self.explorer.vault_root.as_deref() {
                self.layout.update_paths_after_rename(from, to, root);
            }
            self.boards_follow(from, to, cx);
            self.previews_follow(from, to);
        }
        if had_keys {
            self.explorer_keeps_keys();
        }
        paths.retain(|(from, to)| from != to);
        if !paths.is_empty() {
            self.knowledge.moves.push((self.knowledge.index.clone(), Moved { paths, merged: false }));
        }
        self.refresh_explorer_tree(cx);
    }

    /// The vault was indexed again after files moved.
    pub(super) fn review_moved_links(&mut self, cx: &mut Context<Self>) {
        let after = self.knowledge.index.clone();
        // One question at a time; the rest wait for the next index.
        match self.knowledge.moves.first() {
            _ if self.dialog.is_some() => return,
            None if std::mem::take(&mut self.knowledge.renamed) => return self.notice("Archivo renombrado satisfactoriamente.", cx),
            Some((before, _)) if !std::sync::Arc::ptr_eq(before, &after) => {}
            _ => return,
        }
        let (before, moved) = self.knowledge.moves.remove(0);
        let notes = relink(&before, &after, &moved, self.config.settings.link_path_format);
        if notes.is_empty() {
            self.review_moved_links(cx);
        } else if self.config.settings.always_update_links {
            self.follow_moved(notes, cx);
            self.review_moved_links(cx);
        } else {
            self.ask(Question::Relink(notes), cx);
        }
    }

    /// The line and the text of the heading under the caret.
    pub(super) fn heading_at_caret(&self) -> Option<(usize, String)> {
        let tab = self.layout.active_tab().filter(|_| self.active_tab_is_editable())?;
        let line = tab.editor.doc.cursor_line_col().line;
        let heading = tab.editor.syntax.headings.iter().find(|heading| heading.line == line)?;
        Some((line, heading.text.clone()))
    }

    pub(super) fn ask_heading_name(&mut self, cx: &mut Context<Self>) {
        let Some((line, _)) = self.heading_at_caret() else { return };
        self.ask_name(Renamed::Heading(line), cx);
    }

    pub(super) fn ask_name(&mut self, what: Renamed, cx: &mut Context<Self>) {
        let name = match &what {
            Renamed::Heading(_) => self.heading_at_caret().map(|(_, name)| name).unwrap_or_default(),
            Renamed::File(path) => name_edit::entry_name(path),
            Renamed::NewPage(..) => String::new(),
            Renamed::Page(tab, card) => self.card_url(*tab, card),
            Renamed::CardFile(..) => "Untitled".into(),
        };
        let mut field = TextField::new(name);
        field.select_all();
        self.ask(Question::Rename { what, field, problem: None }, cx);
    }

    fn rename_heading(&mut self, line: usize, name: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab() else { return };
        let (id, Some(note)) = (tab.id, tab.file_path.clone()) else { return };
        let Some(old) = tab.editor.syntax.headings.iter().find(|heading| heading.line == line).map(|heading| heading.text.clone()) else { return };
        if name.is_empty() || name == old || !self.save_open_notes(cx) {
            return;
        }
        let names = [(heading_target(&old), heading_target(name))];
        let moved = MovedHeadings { note: &note, names: &names, into: None };
        let index = self.knowledge.index.clone();
        let Some(tab) = self.layout.find_tab_by_id_mut(id) else { return };
        let doc = &mut tab.editor.doc;
        let written = doc.line_text(line);
        let Some(at) = written.find(old.as_str()) else { return };
        let start = doc.line_start_byte(line) + at;
        let mut text = doc.text();
        text.replace_range(start..start + old.len(), name);
        let own = moved.relink(&index, &note, &text);
        let own_links = own.as_ref().map_or(0, |(_, links)| *links);
        doc.replace_text(&own.map_or(text, |(text, _)| text));
        self.note_edited(id, cx);
        let others = moved.relink_others(&index);
        let (links, files) = (own_links + others.iter().map(|note| note.links).sum::<usize>(), others.len() + usize::from(own_links > 0));
        self.write_relinked(others, cx);
        self.boards_follow_heading(&note, &names[0].0, &names[0].1, cx);
        if links > 0 {
            self.relinked_notice(links, files, cx);
        }
    }

    fn relinked_notice(&mut self, links: usize, files: usize, cx: &mut Context<Self>) {
        let count = |number: usize, one: &str| format!("{number} {one}{}", if number == 1 { "" } else { "s" });
        self.notice(format!("Actualizado {} en {}.", count(links, "enlace"), count(files, "archivo")), cx);
    }

    /// Corrects the links to a file that moved.
    fn follow_moved(&mut self, notes: Vec<RelinkedNote>, cx: &mut Context<Self>) {
        let (links, files) = (notes.iter().map(|note| note.links).sum(), notes.len());
        self.write_relinked(notes, cx);
        self.relinked_notice(links, files, cx);
    }

    /// What a command that extracts would take: the section of the heading under the caret or the selection.
    pub(super) fn extractable(&self, section: bool) -> Option<std::ops::Range<usize>> {
        let tab = self.layout.active_tab().filter(|_| self.active_tab_is_editable())?;
        let doc = &tab.editor.doc;
        if !section {
            let (start, end) = doc.selection_range();
            return (start < end).then(|| doc.char_to_byte(start)..doc.char_to_byte(end));
        }
        let (line, _) = self.heading_at_caret()?;
        let headings = &tab.editor.syntax.headings;
        let level = headings.iter().find(|heading| heading.line == line)?.level;
        let next = headings.iter().find(|heading| heading.line > line && heading.level <= level);
        Some(doc.line_start_byte(line)..next.map_or(doc.text().len(), |heading| doc.line_start_byte(heading.line)))
    }

    /// Takes a part of the open note to another one and leaves a link.
    pub(super) fn extract_into(&mut self, range: std::ops::Range<usize>, into: PathBuf, above: bool, cx: &mut Context<Self>) {
        if !self.save_open_notes(cx) {
            return;
        }
        let Some(tab) = self.layout.active_tab() else { return };
        let (id, Some(note)) = (tab.id, tab.file_path.clone()) else { return };
        let whole = tab.editor.doc.text();
        let Some(part) = whole.get(range.clone()).filter(|_| into != note) else { return };
        let written = || -> Result<String, String> {
            let target = match std::fs::read_to_string(&into) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
                target => target.map_err(|error| error.to_string())?,
            };
            let part = self.composed(part.trim_end_matches('\n'), &note, &into)?;
            let text = merge_notes(&target, &part, above).map_err(|error| error.to_string())?;
            if let Some(folder) = into.parent() {
                std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
            }
            std::fs::write(&into, &text).map_err(|error| error.to_string())?;
            Ok(text)
        };
        match written() {
            Err(error) => self.notice(format!("No se pudo extraer: {error}"), cx),
            Ok(text) => {
                self.layout.reload_file(&into, &text);
                let link = self.link_to(&into, Some(&note)).unwrap_or_default();
                let name = self.target_of(&into, Some(&note)).unwrap_or_default();
                let names: Vec<_> = rustdian_editor::analyze_markdown(part).headings.iter().map(|heading| heading_target(&heading.text)).map(|name| (name.clone(), name)).collect();
                let mut left = whole.clone();
                let leaves = match self.config.settings.extract_leaves {
                    ExtractLeaves::Link => link,
                    ExtractLeaves::Embed => format!("!{link}"),
                    ExtractLeaves::Nothing => String::new(),
                };
                let after = range.start + leaves.len();
                left.replace_range(range, &(leaves + if part.ends_with('\n') { "\n" } else { "" }));
                if let Some(tab) = self.layout.find_tab_by_id_mut(id) {
                    tab.editor.doc.replace_text(&left);
                    let after = tab.editor.doc.byte_to_char(after);
                    tab.editor.doc.set_cursor_char(after, false);
                }
                self.note_edited(id, cx);
                self.save_open_notes(cx);
                let index = self.knowledge.index.clone();
                let moved = MovedHeadings { note: &note, names: &names, into: Some(&name) };
                let mut notes = moved.relink_others(&index);
                if let Some((text, links)) = moved.relink(&index, &note, &left) {
                    notes.push(RelinkedNote { path: note.clone(), was: left, text, links });
                }
                self.refresh_explorer_tree(cx);
                if notes.is_empty() {
                } else if self.config.settings.always_update_links {
                    self.follow_moved(notes, cx);
                } else {
                    self.ask(Question::Relink(notes), cx);
                }
            }
        }
        cx.notify();
    }

    fn write_relinked(&mut self, notes: Vec<RelinkedNote>, cx: &mut Context<Self>) {
        let mut failed = 0;
        for note in notes {
            // A note that changed meanwhile keeps its new text.
            let same = std::fs::read_to_string(&note.path).is_ok_and(|text| text == note.was);
            if same && std::fs::write(&note.path, &note.text).is_ok() {
                self.layout.reload_file(&note.path, &note.text);
            } else {
                failed += 1;
            }
        }
        if failed > 0 {
            self.explorer.status_notice = Some(format!("No se pudieron actualizar los enlaces de {failed} notas."));
        }
        self.refresh_explorer_tree(cx);
    }

    // --- Merging

    pub(super) fn request_merge(&mut self, from: PathBuf, into: PathBuf, above: bool, cx: &mut Context<Self>) {
        if self.config.settings.confirm_merge {
            self.ask(Question::Merge { from, into, above }, cx);
        } else {
            self.merge_now(from, into, above, cx);
        }
    }

    fn merge_now(&mut self, from: PathBuf, into: PathBuf, above: bool, cx: &mut Context<Self>) {
        if from == into || !self.save_open_notes(cx) {
            return;
        }
        let merged = || -> Result<String, String> {
            let source = std::fs::read_to_string(&from).map_err(|error| error.to_string())?;
            let target = match std::fs::read_to_string(&into) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
                target => target.map_err(|error| error.to_string())?,
            };
            let source = self.composed(&source, &from, &into)?;
            let text = merge_notes(&target, &source, above).map_err(|error| error.to_string())?;
            if let Some(folder) = into.parent() {
                std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
            }
            std::fs::write(&into, &text).map_err(|error| error.to_string())?;
            Ok(text)
        };
        match merged() {
            Ok(text) => {
                self.layout.reload_file(&into, &text);
                self.explorer_open_file(into.clone(), false, cx);
                let before = self.knowledge.index.clone();
                // The note is still there if the trash did not take it, so its links stay.
                if self.delete_now(&from, cx) {
                    self.knowledge.moves.push((before, Moved { paths: vec![(from, into)], merged: true }));
                }
                self.refresh_explorer_tree(cx);
            }
            Err(error) => self.explorer.status_notice = Some(format!("No se pudo combinar: {error}")),
        }
        cx.notify();
    }

    // --- The window

    pub(super) fn answer(&mut self, choice: usize, cx: &mut Context<Self>) {
        if let Some(Question::Rename { what, field, problem }) = self.dialog.as_mut().map(|dialog| &mut dialog.question)
            && choice == 0
            && let Some(wrong) = what.problem(field.text().trim(), true)
        {
            *problem = Some(wrong);
            return cx.notify();
        }
        let Some(Dialog { question, dont_ask, .. }) = self.dialog.take() else { return };
        self.settings_ui.menu = None;
        cx.notify();
        match (question, choice) {
            (Question::Delete { path, .. }, 1) => {
                if dont_ask {
                    self.change_settings(cx, |settings| settings.confirm_delete = false);
                }
                self.delete_with_attachments(&path, cx);
            }
            (Question::Adapt { tab, key, .. }, 0) => self.adapt_property(tab, key, cx),
            (Question::ClearSnapshots, 0) => self.clear_snapshots(cx),
            (Question::Orphans(orphans), 1) => self.delete_orphans(orphans.chosen(), cx),
            (Question::Merge { from, into, above }, 0) => {
                if dont_ask {
                    self.change_settings(cx, |settings| settings.confirm_merge = false);
                }
                self.merge_now(from, into, above, cx);
            }
            (Question::Rename { what: Renamed::Heading(line), field, .. }, 0) => self.rename_heading(line, field.text().trim(), cx),
            (Question::Rename { what: Renamed::File(path), field, .. }, 0) => {
                self.knowledge.renamed = self.rename_file(path, field.text().trim(), cx);
            }
            (Question::Rename { what: what @ (Renamed::NewPage(..) | Renamed::Page(..) | Renamed::CardFile(..)), field, .. }, 0) => self.name_card(what, field.text().trim(), cx),
            (Question::Relink(notes), 0 | 1) => {
                if choice == 0 {
                    self.change_settings(cx, |settings| settings.always_update_links = true);
                }
                self.follow_moved(notes, cx);
            }
            _ => {}
        }
        self.delete_next(cx);
        self.review_moved_links(cx);
    }

    pub(super) fn handle_dialog_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(dialog) = &mut self.dialog else { return };
        if let Question::CopyResults(style) = dialog.question {
            return self.copy_results_key(style, event, cx);
        }
        let choices = dialog.question.choices().len();
        let key = event.keystroke.key.as_str();
        if let Some(field) = dialog.question.field_mut()
            && !matches!(key, "escape" | "enter" | "tab")
        {
            let changed = field.key(event, cx) == crate::text_field::FieldKey::Changed;
            if let Question::Rename { what, field, problem } = &mut dialog.question && changed {
                *problem = what.problem(field.text().trim(), false);
            }
            self.reset_caret_blink(cx);
            cx.notify();
            return;
        }
        match key {
            "escape" => self.answer(usize::MAX, cx),
            "enter" if matches!(dialog.question, Question::Layouts { .. }) => self.save_layout_as(cx),
            "enter" | "space" => {
                let focused = dialog.focused;
                self.answer(focused, cx);
            }
            "tab" => {
                let step = if event.keystroke.modifiers.shift { choices - 1 } else { 1 };
                dialog.focused = (dialog.focused + step) % choices;
                dialog.pressed = false;
                cx.notify();
            }
            _ => {}
        }
    }

    pub(super) fn render_dialog(&self, in_settings: bool, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.dialog.as_ref().filter(|dialog| dialog.in_settings == in_settings)?;
        let own_window = match &dialog.question {
            Question::Layouts { field, over } => Some(self.render_layouts(field, *over, theme, cx)),
            Question::CopyResults(style) => Some(self.render_copy_results(*style, theme, cx)),
            Question::Orphans(orphans) => {
                let (title, text) = dialog.question.text();
                Some(self.render_orphans(orphans, title, text.concat(), dialog.focused, theme, cx))
            }
            _ => None,
        };
        if let Some(window) = own_window {
            // Without `deferred`, so the tooltips and the lists inside can use it.
            return Some(self.dialog_backdrop(window, theme, cx).into_any_element());
        }
        let colors = &theme.colors;
        let (title, text) = dialog.question.text();
        let field = match &dialog.question {
            Question::Rename { field, problem, .. } => Some((field, *problem)),
            _ => None,
        };
        let buttons = dialog.question.choices().iter().enumerate().map(|(at, &(label, danger))| {
            let kind = match &dialog.question {
                Question::Rename { .. } | Question::Adapt { .. } if at == 0 => ButtonKind::Accent,
                _ if danger => ButtonKind::Danger,
                _ => ButtonKind::Normal,
            };
            dialog_button(("dialog-button", at), label, kind, field.is_none() && dialog.focused == at && !dialog.pressed, theme)
                .on_click(cx.listener(move |shell, _, _, cx| shell.answer(at, cx)))
        });
        let asks_again = !matches!(dialog.question, Question::Relink(_) | Question::Rename { .. } | Question::ClearSnapshots | Question::Adapt { .. });
        let name_box = field.map(|(field, problem)| {
            let wrong = problem.map(|text| crate::tooltip::render_error_tooltip(text, px(400.), theme));
            self.dialog_field(field, "", theme, cx).mb(px(4.5)).children(wrong)
        });
        let named = name_box.is_some();
        let checkbox = div()
            .id("dialog-dont-ask")
            .flex()
            .flex_1()
            .items_center()
            .gap(px(10.))
            .child(check_box(dialog.dont_ask, px(15.), theme))
            .child("No preguntar de nuevo")
            .on_click(cx.listener(|shell, _, _, cx| {
                if let Some(dialog) = &mut shell.dialog {
                    dialog.dont_ask = !dialog.dont_ask;
                }
                cx.notify();
            }));
        let card = dialog_card("dialog", theme)
            .font_family(theme.typography.font_interface.clone())
            .child(close_button("dialog-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.answer(usize::MAX, cx))))
            .child(div().mb(px(if name_box.is_some() { 11.25 } else { 26.75 })).font_weight(FontWeight::SEMIBOLD).child(title))
            .children(name_box)
            .children(text.into_iter().map(|text| div().mb(px(15.)).child(text)))
            .children(dialog.question.warnings().into_iter().map(|text| div().mb(px(15.)).text_color(colors.text_warning).child(text)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .mt(px(22.5))
                    .when(asks_again, |el| el.child(checkbox))
                    .children(buttons),
            );
        let window = self.dialog_backdrop(card, theme, cx);
        Some(if named { window.into_any_element() } else { deferred(window).with_priority(4).into_any_element() })
    }

    fn dialog_backdrop(&self, card: impl IntoElement, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        dialog_backdrop("dialog-backdrop", card, theme)
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.answer(usize::MAX, cx)))
    }

    /// The box to write a name in.
    pub(super) fn dialog_field(&self, field: &TextField, placeholder: &'static str, theme: &AppTheme, cx: &Context<Self>) -> gpui::Div {
        let colors = &theme.colors;
        let view = cx.entity();
        let text = FieldText {
            id: "dialog-text".into(),
            field: field.clone(),
            placeholder: placeholder.into(),
            focused: true,
            caret_visible: self.caret_visible,
            placeholder_color: colors.text_faint,
            caret_color: colors.caret_color,
            selection_color: colors.selection_background,
            on_press: Rc::new(move |at, extend, clicks, _, cx| {
                view.update(cx, |shell, cx| {
                    if let Some(field) = shell.dialog.as_mut().and_then(|dialog| dialog.question.field_mut()) {
                        field.press(at, extend, clicks);
                    }
                    shell.reset_caret_blink(cx);
                    cx.notify();
                })
            }),
        };
        div()
            .relative()
            .h(px(29.))
            .border_1()
            .border_color(gpui::transparent_black())
            .px(px(8.))
            .py(px(5.))
            .rounded(px(5.))
            .bg(colors.background_modifier_form_field)
            .text_size(px(13.))
            .line_height(px(16.9))
            // Over its border.
            .child(ring(px(3.), px(4.), colors.background_modifier_border_focus))
            .child(text)
    }
}
