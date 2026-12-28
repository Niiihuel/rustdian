//! The menu of the text of a note (Fase 3 spec, §6.7).

use rustdian_editor::{Inline, LinkTarget, MarkdownEditorState, TableCommand, TableSpot};

use super::popup_menu::MenuItem;
use super::*;

type Items = Vec<Option<MenuItem>>;

fn edit(label: impl Into<SharedString>, icon: ObsidianIcon, command: EditCommand) -> MenuItem {
    MenuItem::new(label, Some(icon), move |shell, _, cx| shell.run_edit(command, cx))
}

fn run(label: impl Into<SharedString>, icon: ObsidianIcon, command: CommandId) -> MenuItem {
    MenuItem::new(label, Some(icon), move |shell, _, cx| shell.execute_command(command, cx))
}

/// The same as pressing the key.
fn key(label: &'static str, icon: ObsidianIcon, keys: &'static str) -> MenuItem {
    MenuItem::new(label, Some(icon), move |shell, window, cx| {
        if let Ok(keystroke) = gpui::Keystroke::parse(keys) {
            shell.handle_key_down(&KeyDownEvent { keystroke, is_held: false }, window, cx);
        }
    })
}

fn group(label: &'static str, icon: ObsidianIcon, items: Items) -> MenuItem {
    MenuItem::new(label, Some(icon), |_, _, _| {}).submenu(items)
}

impl AppShell {
    /// A right click on the text: outside the selection it moves the caret first.
    pub(super) fn text_right_clicked(&mut self, tab_id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) else { return };
        if tab.view_mode == ViewMode::Reading {
            let source = tab.file_path.clone();
            // Measured: while reading, the right button shows the image too.
            if let Some(image) = tab.editor.image_view_at(position) {
                return self.open_viewer(tab_id, image.id, cx);
            }
            if let Some(link) = tab.editor.link_at(position) {
                let items = self.link_items(source.as_deref(), &link, true);
                if !items.is_empty() {
                    self.show_menu(position, items, cx);
                }
            }
            return;
        }
        if let Some(spot) = tab.editor.table_spot(position).filter(|_| !tab.source) {
            let items = self.table_spot_items(spot);
            return self.show_menu(position, items, cx);
        }
        if let Some((range, path, sized)) = tab.editor.image_at(position).filter(|_| !tab.source) {
            tab.editor.mark_image(&range);
            let source = tab.file_path.clone();
            let items = self.image_items(tab_id, source.as_deref(), range, path, sized);
            return self.show_menu(position, items, cx);
        }
        let Some((line, byte)) = tab.editor.hit_test(position) else { return };
        // A drawn link has its own menu, and the caret stays where it was.
        let in_table = tab.editor.syntax.blocks.iter().any(|block| block.kind == rustdian_editor::BlockKind::Table && block.lines.contains(&line));
        let link = tab.editor.link_at(position).filter(|_| !in_table).map(|_| (line, byte));
        if link.is_some() {
            return self.show_text_menu(position, link, cx);
        }
        let doc = &mut tab.editor.doc;
        let at = doc.byte_to_char(doc.line_start_byte(line) + byte);
        let (from, to) = doc.selection_range();
        if !doc.has_selection() || !(from..=to).contains(&at) {
            doc.set_cursor_line_byte(line, byte, false);
        }
        self.show_text_menu(position, None, cx);
    }

    fn image_items(&self, tab: usize, source: Option<&Path>, range: std::ops::Range<usize>, path: PathBuf, sized: bool) -> Items {
        let change = |label: &'static str, icon, change: fn(&mut MarkdownEditorState, &std::ops::Range<usize>)| {
            let range = range.clone();
            MenuItem::new(label, Some(icon), move |shell, _, cx| shell.change_image(tab, |editor| change(editor, &range), cx))
        };
        let (copied, swapped, doomed) = (path.clone(), range.clone(), (path.clone(), tab, range.clone()));
        let mut items: Items = vec![
            Some(MenuItem::new("Copiar imagen", Some(ObsidianIcon::Copy), move |shell, _, cx| shell.copy_image(&copied, cx))),
            Some(MenuItem::new("Intercambiar archivo...", Some(ObsidianIcon::ArrowLeftRight), move |shell, _, cx| {
                shell.open_prompt(PromptKind::Swap(tab, swapped.clone()), cx);
            })),
            Some(change("Eliminar imagen", ObsidianIcon::ImageMinus, |editor, range| editor.remove_image(range))),
            Some(change("Restablecer tamaño", ObsidianIcon::RotateCcw, |editor, range| {
                editor.reset_image(range);
            }).disabled(!sized)),
            None,
        ];
        let link = LinkTarget::Note(self.vault_path(&path).unwrap_or_default());
        let mut groups: Vec<Items> = self.link_items(source, &link, false).split(Option::is_none).map(<[_]>::to_vec).collect();
        // Here the path goes after what is done to the file.
        if groups.len() > 2 {
            groups.swap(1, 2);
        }
        for group in groups {
            items.extend(group);
            items.push(None);
        }
        items.push(Some(MenuItem::new("Eliminar imagen", Some(ObsidianIcon::Trash2), move |shell, _, cx| {
            let (path, tab, range) = doomed.clone();
            shell.request_image_delete(path, tab, range, cx);
        }).danger()));
        items
    }

    /// `at` is the place of a link that was clicked; otherwise it is about the caret.
    pub(super) fn show_text_menu(&mut self, position: Point<Pixels>, at: Option<(usize, usize)>, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab() else { return };
        let (doc, source) = (&tab.editor.doc, tab.file_path.clone());
        let selected = doc.selected_text();
        let caret = (doc.cursor_line_col().line, doc.cursor_line_col().col_byte);
        let link = tab.editor.link_in(at.unwrap_or(caret)).filter(|_| at.is_some() || selected.is_empty());
        let place = (!tab.source && at.is_none()).then(|| tab.editor.table_place()).flatten();
        let at = at.unwrap_or(caret);
        let mut items: Items = Vec::new();
        if let Some(link) = &link {
            items.extend(self.link_items(source.as_deref(), link, false));
        }
        // What belongs to the file of a link goes after the clipboard.
        let after = items.iter().position(Option::is_none).map(|at| items.split_off(at)).unwrap_or_default();
        if !items.is_empty() {
            items.push(None);
        }
        let several = selected.contains('\n');
        items.extend([
            Some(edit("Añadir enlace", ObsidianIcon::Link, EditCommand::InsertWikilink).disabled(several)),
            Some(edit("Añadir enlace existente", ObsidianIcon::ExternalLink, EditCommand::InsertLink).disabled(several)),
            None,
        ]);
        if !selected.trim().is_empty() {
            let query = selected.replace('\n', "");
            let mut shown: String = query.chars().take(24).collect();
            if query.chars().count() > 24 {
                shown.push('…');
            }
            items.push(Some(MenuItem::new(format!("Buscar por \"{shown}\""), Some(ObsidianIcon::Search), move |shell, _, cx| {
                shell.open_global_search(cx);
                shell.set_global_search_query(format!("\"{query}\""), cx);
            })));
            items.push(Some(run("Extraer la selección actual...", ObsidianIcon::GitBranchPlus, CommandId::ExtractSelection).of("note-composer")));
        }
        items.push(Some(match &link {
            Some(link) => {
                let label = if matches!(link, LinkTarget::Tag(_)) { "Editar etiqueta" } else { "Editar enlace" };
                MenuItem::new(label, Some(ObsidianIcon::TextCursorInput), move |shell, _, cx| {
                    if let Some(tab) = shell.layout.active_tab_mut() {
                        tab.editor.select_link_target(at);
                        cx.notify();
                    }
                })
            }
            None => group("Formato", ObsidianIcon::Paintbrush, self.format_items()),
        }));
        let nothing = selected.is_empty();
        items.extend([
            Some(group("Párrafo", ObsidianIcon::Pilcrow, self.paragraph_items()).disabled(place.is_some())),
            Some(group("Insertar", ObsidianIcon::ListPlus, insert_items()).disabled(place.is_some())),
            None,
            Some(key("Cortar", ObsidianIcon::Scissors, "secondary-x").disabled(nothing)),
            Some(key("Copiar", ObsidianIcon::Copy, "secondary-c").disabled(nothing)),
            Some(key("Pegar", ObsidianIcon::ClipboardCheck, "secondary-v")),
            Some(key("Pegar como texto sin formato", ObsidianIcon::ClipboardType, "secondary-v")),
            Some(key("Seleccionar todo", ObsidianIcon::BoxSelect, "secondary-a")),
        ]);
        items.extend(after);
        if let Some((at, size)) = place {
            items.extend(table_items(at, size));
        } else if self.offers(CommandId::RenameHeading) {
            items.extend([
                None,
                Some(run("Renombrar este encabezado...", ObsidianIcon::EditThree, CommandId::RenameHeading)),
                Some(run("Marcar este encabezado...", ObsidianIcon::Bookmark, CommandId::BookmarkHeading).of("bookmarks")),
                Some(run("Extraer este encabezado...", ObsidianIcon::GitBranchPlus, CommandId::ExtractHeading).of("note-composer")),
            ]);
        }
        self.show_menu(position, items, cx);
    }

    fn table_spot_items(&self, spot: TableSpot) -> Items {
        let Some((at, size)) = self.layout.active_tab().and_then(|tab| tab.editor.table_place()) else { return Vec::new() };
        let cells = |label, icon, empty: bool| {
            Some(MenuItem::new(label, Some(icon), move |shell, _, cx| {
                let Some(tab) = shell.layout.active_tab_mut() else { return };
                let (id, changed) = (tab.id, if empty { tab.editor.clear_cells() } else { tab.editor.delete_cells(false) });
                if changed {
                    shell.note_edited(id, cx);
                }
            }))
        };
        match spot {
            TableSpot::Row => row_items(at, size),
            TableSpot::Column => sort_items().into_iter().chain([None]).chain(column_items(at, size)).collect(),
            TableSpot::Cells => [
                Some(key("Cortar", ObsidianIcon::Scissors, "secondary-x")),
                Some(key("Copiar", ObsidianIcon::Copy, "secondary-c")),
                Some(key("Pegar", ObsidianIcon::ClipboardCheck, "secondary-v")),
                None,
                Some(group("Formato", ObsidianIcon::Paintbrush, self.format_items())),
                None,
            ]
            .into_iter()
            .chain(align_items())
            .chain([None, cells("Vaciar las celdas", ObsidianIcon::Eraser, true), cells("Borrar las celdas", ObsidianIcon::Trash2, false)])
            .collect(),
        }
    }

    fn format_items(&self) -> Items {
        let active = |inline| self.layout.active_tab().is_some_and(|tab| tab.editor.doc.has_format(inline));
        let toggle = |label, icon, inline| Some(edit(label, icon, EditCommand::Toggle(inline)).checked(active(inline)));
        let color = |label: &'static str, circle| {
            let item = edit(label, ObsidianIcon::Highlighter, EditCommand::Toggle(Inline::HighlightColor(circle)));
            Some(item.swatch(circle))
        };
        let colors = vec![
            Some(edit("Predeterminado", ObsidianIcon::Highlighter, EditCommand::Toggle(Inline::Highlight))),
            color("Rojo", '🔴'),
            color("Naranja", '🟠'),
            color("Amarillo", '🟡'),
            color("Verde", '🟢'),
            color("Azul", '🔵'),
            color("Morado", '🟣'),
        ];
        vec![
            toggle("Negrita", ObsidianIcon::Bold, Inline::Bold),
            toggle("Cursiva", ObsidianIcon::Italic, Inline::Italic),
            toggle("Tachado", ObsidianIcon::Strikethrough, Inline::Strikethrough),
            Some(group("Resaltado", ObsidianIcon::Highlighter, colors)),
            None,
            toggle("Código", ObsidianIcon::CodeTwo, Inline::Code),
            toggle("Fórmula matemática", ObsidianIcon::Sigma, Inline::Math),
            toggle("Comentario", ObsidianIcon::Percent, Inline::Comment),
            None,
            Some(edit("Limpiar formato", ObsidianIcon::Eraser, EditCommand::ClearFormatting)),
        ]
    }

    fn paragraph_items(&self) -> Items {
        let current = self.layout.active_tab().map_or(0, |tab| {
            let line = tab.editor.doc.cursor_line_col().line;
            tab.editor.syntax.headings.iter().find(|heading| heading.line == line).map_or(0, |heading| heading.level)
        });
        let icons = [
            ObsidianIcon::Heading1,
            ObsidianIcon::Heading2,
            ObsidianIcon::Heading3,
            ObsidianIcon::Heading4,
            ObsidianIcon::Heading5,
            ObsidianIcon::Heading6,
        ];
        let mut items = vec![
            Some(edit("Lista con viñetas", ObsidianIcon::List, EditCommand::BulletList)),
            Some(edit("Lista numerada", ObsidianIcon::ListOrdered, EditCommand::NumberedList)),
            Some(edit("Lista de tareas", ObsidianIcon::SquareCheck, EditCommand::ChecklistStatus)),
            None,
        ];
        items.extend(icons.into_iter().zip(1u8..).map(|(icon, level)| {
            Some(edit(format!("Título {level}"), icon, EditCommand::Heading(level)).checked(current == level))
        }));
        items.extend([
            Some(edit("Cuerpo", ObsidianIcon::TextLines, EditCommand::Heading(0)).checked(current == 0)),
            None,
            Some(edit("Cita", ObsidianIcon::Quote, EditCommand::Blockquote)),
        ]);
        items
    }

    /// `name` of the file, from the window that asks for it.
    pub(super) fn ask_file_name(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.ask_name(dialogs::Renamed::File(path), cx);
    }
}

fn insert_items() -> Items {
    vec![
        Some(edit("Nota al pie", ObsidianIcon::FileSignature, EditCommand::InsertFootnote)),
        Some(edit("Tabla", ObsidianIcon::Table, EditCommand::InsertTable)),
        Some(edit("Destacado", ObsidianIcon::Quote, EditCommand::InsertCallout)),
        Some(edit("Regla horizontal", ObsidianIcon::Minus, EditCommand::InsertRule)),
        None,
        Some(edit("Bloque de código", ObsidianIcon::Code, EditCommand::InsertCodeBlock)),
        Some(edit("Bloque matemático", ObsidianIcon::SigmaSquare, EditCommand::InsertMathBlock)),
        Some(MenuItem::new("Nueva base", Some(ObsidianIcon::LayoutList), |_, _, _| {}).disabled(true)),
    ]
}

fn table_item(label: &'static str, icon: ObsidianIcon, command: TableCommand) -> Option<MenuItem> {
    Some(edit(label, icon, EditCommand::Table(command)))
}

fn sort_items() -> [Option<MenuItem>; 2] {
    [
        table_item("Ordenar por columna (A-Z)", ObsidianIcon::ArrowDownAz, TableCommand::SortUp),
        table_item("Ordenar por columna (Z-A)", ObsidianIcon::ArrowUpZa, TableCommand::SortDown),
    ]
}

fn align_items() -> [Option<MenuItem>; 3] {
    [
        table_item("Alinear a la izquierda", ObsidianIcon::AlignLeft, TableCommand::AlignLeft),
        table_item("Alinear al centro", ObsidianIcon::AlignCenter, TableCommand::AlignCenter),
        table_item("Alinear a la derecha", ObsidianIcon::AlignRight, TableCommand::AlignRight),
    ]
}

/// `at` and `size` are rows and columns, with the header as the first row.
fn row_items(at: (usize, usize), size: (usize, usize)) -> Items {
    let item = table_item;
    let mut rows = vec![
        item("Añadir una fila encima", ObsidianIcon::PanelTopClose, TableCommand::RowBefore),
        item("Añadir una fila debajo", ObsidianIcon::PanelBottomClose, TableCommand::RowAfter),
        None,
    ];
    if at.0 > 0 {
        rows.push(item("Mover la fila arriba", ObsidianIcon::ArrowUp, TableCommand::RowUp));
    }
    if at.0 + 1 < size.0 {
        rows.push(item("Mover la fila abajo", ObsidianIcon::ArrowDown, TableCommand::RowDown));
    }
    if size.0 > 1 {
        rows.push(None);
    }
    rows.push(item("Duplicar la fila", ObsidianIcon::Copy, TableCommand::RowCopy));
    rows.push(item("Borrar la fila", ObsidianIcon::Trash2, TableCommand::RowDelete));
    rows
}

fn column_items(at: (usize, usize), size: (usize, usize)) -> Items {
    let item = table_item;
    let mut columns = vec![
        item("Añadir una columna a la izquierda", ObsidianIcon::PanelLeftClose, TableCommand::ColumnBefore),
        item("Añadir una columna a la derecha", ObsidianIcon::PanelRightClose, TableCommand::ColumnAfter),
        None,
    ];
    if at.1 > 0 {
        columns.push(item("Mover la columna a la izquierda", ObsidianIcon::ArrowLeft, TableCommand::ColumnLeft));
    }
    if at.1 + 1 < size.1 {
        columns.push(item("Mover la columna a la derecha", ObsidianIcon::ArrowRight, TableCommand::ColumnRight));
    }
    if size.1 > 1 {
        columns.push(None);
    }
    columns.extend(align_items());
    columns.extend([
        None,
        item("Duplicar la columna", ObsidianIcon::Copy, TableCommand::ColumnCopy),
        item("Borrar la columna", ObsidianIcon::Trash2, TableCommand::ColumnDelete),
    ]);
    columns
}

fn table_items(at: (usize, usize), size: (usize, usize)) -> Items {
    let mut items = vec![
        None,
        Some(group("Fila", ObsidianIcon::Table, row_items(at, size))),
        Some(group("Columna", ObsidianIcon::Table, column_items(at, size))),
        None,
    ];
    items.extend(sort_items());
    items
}
