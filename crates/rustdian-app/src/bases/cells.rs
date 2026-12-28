//! The cells of a base: choosing them with the pointer and the keys, and writing in them (Fase 2 spec, «Bases»).

use rustdian_core::knowledge::{Property, PropertyValue};
use rustdian_theme::scroll_handle;

use super::super::knowledge_ui::properties::{Part, PropertyKind};
use super::super::*;
use super::table::{Line, OpenBase, note_property};
use crate::workspace_state::TabItem;

/// Far from the numbers of the tabs and of the previews: the note of the cell is in no tab.
const CELL_ID: usize = 1 << 29;

/// The cell that is chosen, with its note while it can be written.
pub struct Cell {
    pub file: PathBuf,
    pub column: String,
    pub note: Option<Box<TabItem>>,
}

/// The note with a place for a property that it does not have yet.
fn note_with(id: usize, path: PathBuf, text: &str, key: &str) -> TabItem {
    let mut note = TabItem::preview(id, path, text);
    keep_place(&mut note, key);
    note
}

fn keep_place(note: &mut TabItem, key: &str) {
    let empty = || Property { key: key.to_owned(), value: PropertyValue::Null };
    match &mut note.editor.frontmatter {
        Some(front) if front.properties.iter().any(|property| property.key == key) => {}
        Some(front) => front.properties.push(empty()),
        front => *front = Some(rustdian_core::knowledge::Frontmatter { properties: vec![empty()], span: 0..0 }),
    }
}

impl OpenBase {
    fn step(&self, across: isize, down: isize) -> Option<(PathBuf, String)> {
        let (cell, table) = (self.cell.as_ref()?, self.table.as_ref().ok()?);
        let files: Vec<&PathBuf> = table.files().collect();
        let row = files.iter().position(|file| **file == cell.file)?;
        let column = table.columns.iter().position(|column| column.id == cell.column)?;
        let row = row.saturating_add_signed(down).min(files.len() - 1);
        let column = column.saturating_add_signed(across).min(table.columns.len() - 1);
        Some((files[row].clone(), table.columns[column].id.clone()))
    }
}

impl AppShell {
    /// The note of a cell that is being written.
    pub(in crate::shell) fn cell_note(&self, id: usize) -> Option<&TabItem> {
        self.bases.get(&id.checked_sub(CELL_ID)?)?.cell.as_ref()?.note.as_deref()
    }

    /// Writes the header of the note of a cell. `None` when it is of no cell.
    pub(in crate::shell) fn write_cell_header(&mut self, id: usize, header: &str, old: usize, cx: &mut Context<Self>) -> Option<bool> {
        let cell = self.bases.get_mut(&id.checked_sub(CELL_ID)?)?.cell.as_mut()?;
        let note = cell.note.as_mut()?;
        let before = note.editor.doc.text();
        note.editor.doc.replace_bytes(0..old, header);
        note.editor.ensure_syntax_up_to_date();
        let (path, fresh) = (cell.file.clone(), note.editor.doc.text());
        if let Some(key) = note_property(&cell.column) {
            keep_place(note, key);
        }
        let done = self.write_note_header(&path, (&before, fresh), header, old, cx);
        if done {
            self.refresh_explorer_tree(cx);
        }
        Some(done)
    }

    pub(super) fn choose_cell(&mut self, tab: usize, file: PathBuf, column: String, write: bool, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.finish_property_edit(cx);
        self.close_all_popups();
        self.finish_name_edit(cx);
        self.knowledge.filter_focused = None;
        // From the file: the index comes later than what was just written.
        let text = self.layout.find_tab_by_path(&file).map(|tab| tab.editor.doc.text()).or_else(|| std::fs::read_to_string(&file).ok().filter(|_| rustdian_core::is_markdown_file(&file)));
        let text = text.unwrap_or_default().replace("\r\n", "\n");
        let Some(open) = self.bases.get_mut(&tab) else { return };
        let id = CELL_ID + tab;
        let key = note_property(&column).filter(|_| write && rustdian_core::is_markdown_file(&file)).map(|name| {
            // As the note writes it.
            let known = open.index.properties_of(&file).iter().find(|property| property.key.eq_ignore_ascii_case(name));
            known.map_or_else(|| name.to_owned(), |property| property.key.clone())
        });
        let note = key.as_ref().map(|key| Box::new(note_with(id, file.clone(), &text, key)));
        // A header that cannot be read is not written over.
        let note = note.filter(|_| rustdian_core::knowledge::parse_frontmatter(&text).is_ok());
        let writes = note.is_some();
        open.searching = false;
        open.cell = Some(Cell { file, column, note });
        self.show_cell(tab);
        if let Some(key) = key.filter(|_| writes) {
            let property = self.cell_property(id, &key);
            if property.is_some_and(|property| self.property_kind(&property) != PropertyKind::Check) {
                self.edit_property(id, Some(key), Part::Value, cx);
            }
        }
        cx.notify();
    }

    fn cell_property(&self, id: usize, key: &str) -> Option<Property> {
        self.cell_note(id)?.editor.frontmatter.as_ref()?.properties.iter().find(|property| property.key == key).cloned()
    }

    /// Turns the box of a cell.
    pub(super) fn turn_cell(&mut self, tab: usize, file: PathBuf, column: String, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_cell(tab, file, column, true, window, cx);
        self.change_cell(tab, cx, |value| (value.as_bool() != Some(true)).into());
    }

    fn change_cell(&mut self, tab: usize, cx: &mut Context<Self>, change: impl FnOnce(&PropertyValue) -> PropertyValue) {
        let id = CELL_ID + tab;
        let key = self.cell_note(id).and_then(|_| note_property(&self.bases[&tab].cell.as_ref()?.column).map(str::to_owned));
        let Some(property) = key.and_then(|key| self.cell_property(id, &key)) else { return };
        let value = change(&property.value);
        self.set_property_value(id, &property.key, value, cx);
    }

    /// Scrolls until the chosen cell is in sight.
    fn show_cell(&self, tab: usize) {
        let Some(open) = self.bases.get(&tab) else { return };
        let (Some(cell), Ok(table)) = (&open.cell, &open.table) else { return };
        let (area, mut offset) = (open.size.get(), open.scroll.offset());
        if let Some((y, _)) = table.lines.iter().find(|(_, line)| matches!(line, Line::File(file) if *file == cell.file)) {
            let (top, room) = (-f32::from(offset.y), f32::from(area.height) - super::table::ROW - 12.);
            offset.y = px(-(top.min(*y).max(y + table.row - room)).max(0.));
        }
        if let Some(at) = table.columns.iter().position(|column| column.id == cell.column) {
            let x: f32 = table.columns[..at].iter().map(|column| column.width).sum();
            let (left, room) = (-f32::from(offset.x), f32::from(area.width) - 12.);
            offset.x = px(-(left.min(x).max(x + table.columns[at].width - room)).max(0.));
        }
        open.scroll.set_offset(offset);
    }

    /// The keys of the table: those of the cell that is written go to it first.
    pub(super) fn handle_cell_key(&mut self, tab: usize, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(cell) = self.bases.get(&tab).and_then(|open| open.cell.as_ref()) else { return false };
        let (file, column) = (cell.file.clone(), cell.column.clone());
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if self.editing_property() {
            let busy = self.knowledge.calendar.is_some() || !self.property_choices().is_empty();
            let list = self.knowledge.property_editor.as_ref().is_some_and(|editor| !editor.field.text().is_empty()) && self.cell_is_list(tab);
            match key {
                "enter" if !mods.shift && !busy && !list => {
                    self.finish_property_edit(cx);
                    self.move_cell(tab, 0, 1, window, cx);
                }
                "escape" if !busy => {
                    // What was typed is left out.
                    self.knowledge.property_editor = None;
                }
                "tab" if !busy => {
                    self.finish_property_edit(cx);
                    self.move_cell(tab, if mods.shift { -1 } else { 1 }, 0, window, cx);
                }
                _ => return false,
            }
            cx.notify();
            return true;
        }
        match key {
            "left" => self.move_cell(tab, -1, 0, window, cx),
            "right" => self.move_cell(tab, 1, 0, window, cx),
            "up" => self.move_cell(tab, 0, -1, window, cx),
            "down" => self.move_cell(tab, 0, 1, window, cx),
            "tab" => self.move_cell(tab, if mods.shift { -1 } else { 1 }, 0, window, cx),
            "enter" if note_property(&column).is_none() => self.explorer_open_file(file, mods.secondary(), cx),
            "enter" => self.choose_cell(tab, file, column, true, window, cx),
            "escape" => self.bases.get_mut(&tab).expect("it has the cell").cell = None,
            "space" if self.cell_is_check(&column) => self.turn_cell(tab, file, column, window, cx),
            "delete" | "backspace" if note_property(&column).is_some() => {
                self.choose_cell(tab, file, column, true, window, cx);
                self.knowledge.property_editor = None;
                self.change_cell(tab, cx, |_| PropertyValue::Null);
            }
            "c" if mods.secondary() => {
                let text = self.base_cell_text(tab, &file, &column);
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn cell_is_check(&self, column: &str) -> bool {
        note_property(column).is_some_and(|name| self.property_kind(&Property { key: name.to_owned(), value: PropertyValue::Null }) == PropertyKind::Check)
    }

    fn cell_is_list(&self, tab: usize) -> bool {
        let column = self.bases.get(&tab).and_then(|open| open.cell.as_ref()).map(|cell| cell.column.as_str());
        let property = column.and_then(note_property).and_then(|name| self.cell_property(CELL_ID + tab, name));
        property.is_some_and(|property| matches!(self.property_kind(&property), PropertyKind::List | PropertyKind::Tags))
    }

    fn move_cell(&mut self, tab: usize, across: isize, down: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((file, column)) = self.bases.get(&tab).and_then(|open| open.step(across, down)) {
            self.choose_cell(tab, file, column, false, window, cx);
        }
    }

    /// The frame of the chosen cell, with its field while it is written.
    pub(super) fn render_cell(&self, open: &OpenBase, tab: usize, theme: &AppTheme, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let (cell, table) = (open.cell.as_ref()?, open.table.as_ref().ok()?);
        let (y, _) = table.lines.iter().find(|(_, line)| matches!(line, Line::File(file) if *file == cell.file))?;
        let at = table.columns.iter().position(|column| column.id == cell.column)?;
        let widths = open.widths();
        let x: f32 = widths[..at].iter().sum();
        let id = CELL_ID + tab;
        let writing = self.knowledge.property_editor.as_ref().filter(|editor| editor.tab == id);
        let field = writing.and_then(|editor| {
            let property = self.cell_property(id, editor.key.as_deref()?)?;
            Some(self.property_cell(self.cell_note(id)?, &property, theme, cx))
        });
        let colors = &theme.colors;
        let color = if field.is_some() { colors.interactive_accent } else { colors.background_modifier_border_focus };
        let frame = div()
            .absolute()
            .left(px(x - 1.))
            .top(px(super::table::ROW + y - 1.))
            .w(px(widths[at] + 1.))
            .min_h(px(table.row + 1.))
            .rounded(px(2.))
            .when(field.is_some(), |el| el.occlude().bg(colors.background_primary).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()));
        Some(frame.child(div().absolute().inset_0().rounded(px(2.)).border_2().border_color(color)).children(field))
    }

    // --- The search

    pub(super) fn search_base(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_base_panel(window, cx);
        self.finish_property_edit(cx);
        window.focus(&self.focus_handle);
        let Some(open) = self.bases.get_mut(&tab) else { return };
        open.cell = None;
        open.searching = open.search.is_none();
        open.search = open.searching.then(Default::default);
        self.reset_caret_blink(cx);
        self.refresh_base(tab, window, cx);
    }

    /// The keys of a base with no panel open.
    pub(in crate::shell) fn handle_table_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.editing_preview() || self.knowledge.filter_focused.is_some() || self.editing_search || self.explorer_has_keys() {
            return false;
        }
        let Some(tab) = self.base_with_keys() else { return false };
        let open = self.bases.get_mut(&tab).expect("it was just found");
        if let Some(field) = open.search.as_mut().filter(|_| open.searching) {
            match event.keystroke.key.as_str() {
                "escape" => (open.search, open.searching) = (None, false),
                "enter" | "tab" => open.searching = false,
                _ => match field.key(event, cx) {
                    crate::text_field::FieldKey::Ignored => return false,
                    crate::text_field::FieldKey::Changed => open.scroll.set_offset(Point::default()),
                    crate::text_field::FieldKey::Moved => {}
                },
            }
            self.reset_caret_blink(cx);
            self.refresh_base(tab, window, cx);
            return true;
        }
        if event.keystroke.modifiers.secondary() && event.keystroke.key == "f" {
            if open.search.is_none() {
                self.search_base(tab, window, cx);
            }
            return true;
        }
        self.handle_cell_key(tab, event, window, cx)
    }

    // --- A new note, and taking the table elsewhere

    /// Makes a note that the view would show, and opens it over the button.
    pub(super) fn new_in_base(&mut self, tab: usize, button: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_base_panel(window, cx);
        let (Some(root), Some(open)) = (self.explorer.vault_root.clone(), self.bases.get(&tab)) else { return };
        let word = |key: &str| open.base.raw.get(key).and_then(PropertyValue::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
        let filters = |value: Option<&PropertyValue>| super::edit::Node::root(value);
        let own = open.base.raw.get("views").and_then(|views| views.get(open.view)?.get("filters"));
        let (folder, properties) = super::edit::note_for([&filters(open.base.raw.get("filters")), &filters(own)]);
        let template = word("newItemTemplate").map(|path| root.join(path)).filter(|path| path.starts_with(&root)).and_then(|path| std::fs::read_to_string(path).ok());
        // Never out of the vault, whatever the base says.
        let inside = |folder: String| Path::new(&folder).components().all(|part| matches!(part, std::path::Component::Normal(_))).then(|| root.join(folder));
        let folder = word("newItemFolder").or(folder).and_then(inside).or_else(|| self.new_note_directory()).unwrap_or(root);
        let made = std::fs::create_dir_all(&folder).map_err(|error| error.to_string()).and_then(|()| rustdian_core::create_note(&folder, None).map_err(|error| error.to_string()));
        let path = match made {
            Ok(path) => path,
            Err(error) => return self.notice(format!("No se pudo crear la nota: {error}"), cx),
        };
        let text = match template {
            Some(text) => text,
            None => {
                let properties: Vec<Property> = properties.into_iter().map(|(key, value)| Property { key, value }).collect();
                rustdian_core::knowledge::format_frontmatter(&properties, false, false).unwrap_or_default()
            }
        };
        if let Err(error) = std::fs::write(&path, &text) {
            self.notice(format!("No se pudo escribir la nota: {error}"), cx);
        }
        self.refresh_explorer_tree(cx);
        self.preview_new_note(path, text, button, cx);
    }

    /// The table as text: the heads and a line for each file.
    pub(super) fn base_as_text(&self, tab: usize, separator: char) -> String {
        let Some((open, Ok(table))) = self.bases.get(&tab).map(|open| (open, &open.table)) else { return String::new() };
        let field = |text: String| {
            let text = if separator == ',' { text } else { text.replace(['\t', '\n'], " ") };
            // As CSV asks for.
            if separator == ',' && text.contains([',', '"', '\n']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
        };
        let line = |cells: Vec<String>| cells.into_iter().map(field).collect::<Vec<_>>().join(&separator.to_string());
        let heads = line(table.columns.iter().map(|column| column.name.clone()).collect());
        let rows = table.files().map(|file| line(table.columns.iter().map(|column| self.base_value_text(open, file, &column.id)).collect()));
        std::iter::once(heads).chain(rows).collect::<Vec<_>>().join("\n")
    }

    pub(super) fn base_value_text(&self, open: &OpenBase, file: &Path, column: &str) -> String {
        let scope = open.base.scope(&open.index, &open.path, file, open.now);
        open.base.cell(&scope, column).map(|value| if value.is_empty() { String::new() } else { value.text() }).unwrap_or_default()
    }

    fn base_cell_text(&self, tab: usize, file: &Path, column: &str) -> String {
        self.bases.get(&tab).map(|open| self.base_value_text(open, file, column)).unwrap_or_default()
    }

    pub(super) fn export_base(&mut self, tab: usize, cx: &mut Context<Self>) {
        let (Some(root), Some(open)) = (self.explorer.vault_root.clone(), self.bases.get(&tab)) else { return };
        let name = format!("{}.csv", open.base.views[open.view].name.replace('/', "-"));
        let text = self.base_as_text(tab, ',');
        let chosen = cx.prompt_for_new_path(&root, Some(&name));
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(path))) = chosen.await
                && let Err(error) = std::fs::write(&path, text)
            {
                let _ = shell.update(cx, |shell, cx| shell.notice(format!("No se pudo guardar {}: {error}", path.display()), cx));
            }
        })
        .detach();
    }

    pub(super) fn vault_folders(&self) -> Vec<String> {
        let Some(root) = &self.explorer.vault_root else { return Vec::new() };
        let mut folders = Vec::new();
        rustdian_core::FileTreeNode::collect_folder_paths(&self.explorer.tree, &mut folders);
        folders.iter().filter_map(|path| path.strip_prefix(root).ok()).map(|path| path.to_string_lossy().into_owned()).filter(|path| !path.is_empty()).collect()
    }

    /// Forgets where the lists of the panels were.
    pub(super) fn choose_view(&mut self, tab: usize, view: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(open) = self.bases.get_mut(&tab).filter(|open| view < open.base.views.len()) else { return };
        open.view = view;
        open.cell = None;
        open.scroll.set_offset(Point::default());
        scroll_handle("base-panel-page", cx).set_offset(Point::default());
        self.refresh_base(tab, window, cx);
    }

    pub(super) fn hide_column(&mut self, tab: usize, id: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(open) = self.bases.get(&tab) else { return };
        let order: Vec<String> = open.columns().into_iter().filter(|known| !super::edit::same_property(known, id)).collect();
        self.change_view(tab, window, cx, |view| super::edit::set_order(view, &order));
    }
}
