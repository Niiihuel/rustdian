//! Whole cells of a table: picking them, and moving rows and columns by their handles (Fase 3 spec, §5.5).

use super::*;
use crate::lines::TableBox;

type Place = (usize, usize);

#[derive(Clone, Copy)]
pub(super) struct CellPick {
    anchor: Place,
    head: Place,
    /// The text and the caret it was made with: any change of them ends it.
    revision: u64,
    caret: usize,
}

/// The rows and columns that are picked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Picked {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
}

/// The dots at the side of a row or above a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableHandle {
    /// First line of the table.
    pub line: usize,
    pub column: bool,
    pub at: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct HandleDrag {
    pub handle: TableHandle,
    /// Where it was pressed and where the pointer is.
    pub from: Point<Pixels>,
    pub to: Point<Pixels>,
}

impl HandleDrag {
    pub fn moved(&self) -> bool {
        self.from != self.to
    }

    /// The row or column that takes its place.
    pub fn target(&self, table: &TableBox) -> usize {
        let (row, column) = table.place(self.to);
        match (self.moved(), self.handle.column) {
            (false, _) => self.handle.at,
            (_, true) => column,
            (_, false) => row,
        }
    }
}

/// What a right click on a table is about, instead of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableSpot {
    Row,
    Column,
    Cells,
}

fn span(a: usize, b: usize) -> Range<usize> {
    a.min(b)..a.max(b) + 1
}

impl MarkdownEditorState {
    fn table_box(&self, line: usize) -> Option<TableBox> {
        self.shared.tables.borrow().iter().find(|table| table.line == line).cloned()
    }

    fn cell_under(&self, position: Point<Pixels>) -> Option<(usize, Place)> {
        let tables = self.shared.tables.borrow();
        tables.iter().find(|table| table.contains(position)).map(|table| (table.line, table.place(position)))
    }

    fn cell_pick(&self) -> Option<CellPick> {
        let now = (self.doc.revision(), self.doc.head());
        self.cells.filter(|pick| (pick.revision, pick.caret) == now && !self.doc.has_selection() && !self.doc.has_several())
    }

    /// The first line of the table and what is picked of it.
    pub(crate) fn picked_cells(&self) -> Option<(usize, Picked)> {
        let CellPick { anchor, head, .. } = self.cell_pick()?;
        let picked = Picked { rows: span(anchor.0, head.0), columns: span(anchor.1, head.1) };
        Some((self.table_caret()?.0.start, picked))
    }

    pub(crate) fn handle_drag(&self) -> Option<HandleDrag> {
        self.handle
    }

    fn pick_cells(&mut self, lines: &Range<usize>, anchor: Place, head: Place) {
        self.doc.single();
        self.enter_cell(lines, anchor.0, anchor.1, false);
        let pick = CellPick { anchor, head, revision: self.doc.revision(), caret: self.doc.head() };
        self.cells = Some(pick).filter(|_| anchor != head);
    }

    /// Picks the whole row or column of a handle.
    fn pick_line(&mut self, column: bool, at: usize) {
        let Some(((_, _), (rows, columns))) = self.table_place() else { return };
        let Some((lines, ..)) = self.table_caret() else { return };
        match column {
            true => self.pick_cells(&lines, (0, at), (rows - 1, at)),
            false => self.pick_cells(&lines, (at, 0), (at, columns - 1)),
        }
    }

    fn enter_table(&mut self, line: usize) {
        self.doc.single();
        self.doc.goto_line(line);
        self.ensure_syntax_up_to_date();
    }

    /// Writing the table aligned keeps what is picked.
    pub(super) fn keep_picked(&mut self, change: impl FnOnce(&mut Self)) {
        let pick = self.cell_pick();
        change(self);
        if let (Some(pick), Some((lines, ..))) = (pick, self.table_caret()) {
            self.pick_cells(&lines, pick.anchor, pick.head);
        }
    }

    pub(super) fn grab(&mut self, handle: TableHandle, position: Point<Pixels>) {
        self.enter_table(handle.line);
        self.pick_line(handle.column, handle.at);
        self.handle = Some(HandleDrag { handle, from: position, to: position });
    }

    /// Remembers the cell where a press may start picking others.
    pub(super) fn press_cell(&mut self, position: Point<Pixels>) {
        self.pressed_cell = self.cell_under(position);
    }

    /// Whether the pointer is moving a handle or picking cells.
    pub(super) fn drag_cells(&mut self, position: Point<Pixels>) -> bool {
        if let Some(drag) = &mut self.handle {
            drag.to = position;
            return true;
        }
        let Some((line, from)) = self.pressed_cell.filter(|_| self.is_dragging) else { return false };
        let to = self.cell_under(position).filter(|(other, _)| *other == line).map(|(_, to)| to);
        match (to, self.table_caret()) {
            (Some(to), Some((lines, ..))) if to != from && lines.start == line => {
                self.pick_cells(&lines, from, to);
                true
            }
            _ => false,
        }
    }

    /// Leaves the row or column that was being moved. Returns whether the note changed.
    pub(super) fn drop_handle(&mut self) -> bool {
        self.pressed_cell = None;
        let Some(drag) = self.handle.take() else { return false };
        let TableHandle { line, column, at } = drag.handle;
        let to = self.table_box(line).map_or(at, |table| drag.target(&table));
        if to == at {
            return false;
        }
        self.doc.push_undo_snapshot();
        self.edit_table(|table, _| table.shift(column, at, to));
        self.pick_line(column, to);
        true
    }

    /// A right click on a handle picks its row or column first.
    pub fn table_spot(&mut self, position: Point<Pixels>) -> Option<TableSpot> {
        let handle = self.shared.buttons.borrow().iter().find_map(|(bounds, click)| match click {
            EditorClick::Handle(handle) if bounds.contains(&position) => Some(*handle),
            _ => None,
        });
        if let Some(handle) = handle {
            self.enter_table(handle.line);
            self.pick_line(handle.column, handle.at);
            return Some(if handle.column { TableSpot::Column } else { TableSpot::Row });
        }
        let (line, picked) = self.picked_cells()?;
        let (row, column) = self.cell_under(position).filter(|(other, _)| *other == line)?.1;
        (picked.rows.contains(&row) && picked.columns.contains(&column)).then_some(TableSpot::Cells)
    }

    fn picked_source(&self) -> Option<TableSource> {
        let (line, picked) = self.picked_cells()?;
        let lines = self.table_caret()?.0;
        debug_assert_eq!(line, lines.start);
        let text: Vec<String> = lines.map(|line| self.doc.line_text(line)).collect();
        Some(TableSource::read(&text, None)?.part(&picked.rows, &picked.columns))
    }

    /// Empties the cells that are picked.
    pub fn clear_cells(&mut self) -> bool {
        let (Some((_, picked)), Some(pick)) = (self.picked_cells(), self.cell_pick()) else { return false };
        self.doc.push_undo_snapshot();
        self.edit_table(|table, place| {
            for cell in table.rows[picked.rows].iter_mut().flat_map(|row| &mut row[picked.columns.clone()]) {
                cell.clear();
            }
            *place = pick.head;
        });
        self.cells = None;
        true
    }

    /// Whole rows and columns go away; other cells are emptied. `back` leaves the caret before them.
    pub fn delete_cells(&mut self, back: bool) -> bool {
        let (Some((_, picked)), Some(pick), Some((lines, ..))) = (self.picked_cells(), self.cell_pick(), self.table_caret()) else { return false };
        let Some((_, (rows, columns))) = self.table_place() else { return false };
        let whole = (picked.rows == (0..rows), picked.columns == (0..columns));
        let after = |gone: &Range<usize>, left: usize| if back { gone.start.saturating_sub(1) } else { gone.start.min(left - 1) };
        match whole {
            (true, true) => {
                self.doc.push_undo_snapshot();
                let to = self.doc.line_start_char(lines.end - 1) + self.doc.line_len_chars(lines.end - 1);
                self.doc.amend(self.doc.line_start_char(lines.start)..to, "");
                self.ensure_syntax_up_to_date();
            }
            (_, true) => {
                self.doc.push_undo_snapshot();
                self.edit_table(|table, place| {
                    table.rows.drain(picked.rows.clone());
                    *place = (after(&picked.rows, table.rows.len()), pick.head.1);
                });
            }
            (true, _) => {
                self.doc.push_undo_snapshot();
                self.edit_table(|table, place| {
                    table.drop_columns(&picked.columns);
                    *place = (pick.head.0, after(&picked.columns, table.columns()));
                });
            }
            _ => return self.clear_cells(),
        }
        self.cells = None;
        true
    }

    /// Runs something once in each column that is picked, or with the text of each cell selected.
    pub(super) fn in_picked(&mut self, columns: bool, mut run: impl FnMut(&mut Self)) -> bool {
        let (Some((_, picked)), Some(pick), Some((lines, ..))) = (self.picked_cells(), self.cell_pick(), self.table_caret()) else { return false };
        if columns {
            for column in picked.columns {
                self.enter_cell(&lines, pick.anchor.0, column, false);
                run(self);
            }
        } else {
            let mut texts = Vec::new();
            for place in picked.rows.flat_map(|row| picked.columns.clone().map(move |column| (row, column))) {
                if let Some((line, cell)) = self.cell(&lines, place.0, place.1).filter(|(_, cell)| !cell.is_empty()) {
                    let start = self.doc.line_start_byte(line);
                    texts.push([start + cell.start, start + cell.end].map(|at| self.doc.byte_to_char(at)));
                }
            }
            let Some(&[anchor, head]) = texts.first() else { return true };
            self.doc.set_cursor_char(anchor, false);
            self.doc.set_cursor_char(head, true);
            texts[1..].iter().for_each(|[anchor, head]| self.doc.add_selection(*anchor, *head));
            run(self);
            self.doc.single();
        }
        self.ensure_syntax_up_to_date();
        if let Some((lines, ..)) = self.table_caret() {
            self.pick_cells(&lines, pick.anchor, pick.head);
        }
        true
    }

    /// Puts a copied table over the cells, from the first one that is picked; other text goes there alone.
    fn paste_cells(&mut self, text: &str) {
        let Some((_, picked)) = self.picked_cells() else { return };
        let copied: Vec<String> = text.trim().lines().map(str::to_owned).collect();
        let is_table = copied.len() > 1 && copied[1].contains('-') && copied[1].chars().all(|c| "|:- \t".contains(c));
        let rows = match is_table.then(|| TableSource::read(&copied, None)).flatten() {
            Some(table) => table.rows,
            None => vec![vec![escaped(text)]],
        };
        let from = (picked.rows.start, picked.columns.start);
        let mut to = from;
        self.doc.push_undo_snapshot();
        self.edit_table(|table, _| {
            for (row, cells) in table.rows[from.0..].iter_mut().zip(rows) {
                for (cell, text) in row[from.1..].iter_mut().zip(cells) {
                    *cell = text;
                }
            }
        });
        if is_table {
            to = (picked.rows.end - 1, picked.columns.end - 1);
        }
        if let Some((lines, ..)) = self.table_caret() {
            self.pick_cells(&lines, from, to);
        }
    }
}

/// Text as it has to be inside a cell.
pub(super) fn escaped(text: &str) -> String {
    text.trim_end().replace('|', "\\|").replace("\r\n", "<br>").replace('\n', "<br>")
}

/// Keys while cells are picked; `None` leaves them to the table and the editor.
pub(super) fn picked_key(state: &mut MarkdownEditorState, event: &KeyDownEvent, cx: &mut App) -> Option<EditorKeyAction> {
    let CellPick { anchor, head, .. } = state.cell_pick()?;
    let (_, picked) = state.picked_cells()?;
    let (_, (rows, columns)) = state.table_place()?;
    let lines = state.table_caret()?.0;
    let key = event.keystroke.key.as_str();
    let mods = &event.keystroke.modifiers;
    let (moved, changed) = (Some(EditorKeyAction::CursorMoved), Some(EditorKeyAction::TextChanged));
    if mods.control || mods.platform {
        return match key {
            "c" | "x" => {
                state.copy(state.picked_source()?.write().join("\n"), true, cx);
                if key == "x" && state.delete_cells(false) { changed } else { moved }
            }
            "v" => {
                state.paste_cells(&cx.read_from_clipboard().and_then(|item| item.text())?);
                changed
            }
            "a" => moved,
            _ => None,
        };
    }
    let step = match key {
        "up" => (-1, 0),
        "down" => (1, 0),
        "left" => (0, -1),
        "right" => (0, 1),
        "backspace" | "delete" => return state.delete_cells(key == "backspace").then_some(EditorKeyAction::TextChanged),
        "escape" => {
            (state.handle, state.pressed_cell) = (None, None);
            return moved;
        }
        // Nothing can be written while they are picked.
        _ if !mods.alt && !matches!(key, "enter" | "tab") && event.keystroke.key_char.is_some() => return moved,
        _ => return None,
    };
    if mods.shift {
        let to = |at: usize, step: isize, count: usize| at.saturating_add_signed(step).min(count - 1);
        state.pick_cells(&lines, anchor, (to(head.0, step.0, rows), to(head.1, step.1, columns)));
        return moved;
    }
    state.cells = None;
    if step.0 + step.1 < 0 {
        state.enter_cell(&lines, picked.rows.start, picked.columns.start, false);
    } else if let Some((line, cell)) = state.cell(&lines, picked.rows.end - 1, picked.columns.end - 1) {
        state.doc.set_cursor_line_byte(line, cell.end, false);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "|  a  | b   | c   |\n| :-: | --- | --- |\n|  1  | dos | 3   |\n|  4  | 5   | 6   |\n|  7  | 8   | 9   |\n\nfin";

    fn picked(anchor: Place, head: Place) -> MarkdownEditorState {
        let mut state = MarkdownEditorState::new(NOTE);
        state.enter_table(0);
        let lines = state.table_caret().unwrap().0;
        state.pick_cells(&lines, anchor, head);
        state
    }

    fn rows(state: &MarkdownEditorState) -> Vec<String> {
        state.doc.text().lines().take_while(|line| !line.is_empty()).map(|line| line.replace(' ', "")).collect()
    }

    #[test]
    fn deleting_cells_does_what_was_measured_in_the_original() {
        let mut state = picked((1, 0), (1, 2));
        assert_eq!(state.picked_source().unwrap().write(), ["|  1  | dos | 3   |", "| :-: | --- | --- |"]);
        assert!(state.delete_cells(false));
        assert_eq!(rows(&state), ["|a|b|c|", "|:-:|---|---|", "|4|5|6|", "|7|8|9|"]);
        assert_eq!((state.table_place().unwrap().0, state.picked_cells()), ((1, 2), None));
        let mut state = picked((0, 0), (3, 0));
        assert!(state.delete_cells(true));
        assert_eq!(rows(&state), ["|b|c|", "|---|---|", "|dos|3|", "|5|6|", "|8|9|"]);
        let mut state = picked((1, 0), (2, 1));
        assert!(state.delete_cells(false));
        assert_eq!((rows(&state)[2..].join(""), state.table_place().unwrap().0), ("|||3||||6||7|8|9|".into(), (2, 1)));
        let mut state = picked((0, 0), (3, 2));
        assert!(state.delete_cells(false));
        assert_eq!(state.doc.text(), "\n\nfin");
    }

    #[test]
    fn pasting_over_cells_and_formatting_them() {
        let mut state = picked((1, 1), (2, 2));
        state.paste_cells("| 1 | dos |\n| :-: | --- |\n| 4 | 5 |");
        assert_eq!(rows(&state)[2..], ["|1|1|dos|", "|4|4|5|", "|7|8|9|"]);
        assert_eq!(state.picked_cells().unwrap().1, Picked { rows: 1..3, columns: 1..3 });
        state.paste_cells("a|b\nc");
        assert_eq!(rows(&state)[2], "|1|a\\|b<br>c|dos|");
        let mut state = picked((1, 1), (2, 2));
        state.run(EditCommand::Toggle(crate::Inline::Bold), 0, true);
        assert_eq!(rows(&state)[2..], ["|1|**dos**|**3**|", "|4|**5**|**6**|", "|7|8|9|"]);
        assert!(state.picked_cells().is_some());
        state.run(EditCommand::Table(TableCommand::AlignRight), 0, true);
        assert_eq!(rows(&state)[1], "|:-:|------:|----:|");
    }

    #[test]
    fn moving_the_caret_ends_it() {
        let mut state = picked((1, 0), (2, 1));
        assert!(state.picked_cells().is_some());
        state.doc.goto_line(6);
        assert!(state.picked_cells().is_none());
    }

    #[test]
    fn a_dragged_column_takes_the_place_under_the_pointer() {
        let mut state = picked((0, 0), (3, 0));
        let table = TableBox { line: 0, xs: vec![px(0.), px(60.), px(120.), px(180.)], ys: vec![px(0.), px(30.), px(60.), px(90.), px(120.)] };
        assert_eq!([table.place(point(px(70.), px(95.))), table.place(point(px(-9.), px(500.)))], [(3, 1), (3, 0)]);
        state.shared.tables.borrow_mut().push(table);
        state.grab(TableHandle { line: 0, column: true, at: 0 }, point(px(30.), px(-7.)));
        assert!(!state.drop_handle());
        state.grab(TableHandle { line: 0, column: true, at: 0 }, point(px(30.), px(-7.)));
        assert!(state.drag_cells(point(px(150.), px(50.))) && state.drop_handle());
        assert_eq!(rows(&state)[..3], ["|b|c|a|", "|---|---|:-:|", "|dos|3|1|"]);
        assert_eq!(state.picked_cells().unwrap().1, Picked { rows: 0..4, columns: 2..3 });
    }
}
