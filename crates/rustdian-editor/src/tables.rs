//! Tables of the source: their cells, and writing them back with the columns aligned (Fase 3 spec, §5.3).

use std::ops::Range;

use crate::commands::TableCommand;

/// Cells of a row, without the space around them, in bytes of `line`.
pub(crate) fn split_row(line: &str) -> Vec<Range<usize>> {
    let end = line.trim_end().len();
    let mut start = (line.len() - line.trim_start().len()).min(end);
    start += usize::from(line[start..end].starts_with('|'));
    let mut cells = Vec::new();
    let mut escaped = false;
    for (at, c) in line[start..end].char_indices().map(|(at, c)| (at + start, c)).collect::<Vec<_>>() {
        if c == '|' && !escaped {
            cells.push(start..at);
            start = at + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    if start < end {
        cells.push(start..end);
    }
    let trim = |cell: Range<usize>| {
        let text = &line[cell.clone()];
        let from = cell.start + text.len() - text.trim_start().len();
        match text.trim().len() {
            0 => cell.start + usize::from(!text.is_empty())..cell.start + usize::from(!text.is_empty()),
            len => from..from + len,
        }
    };
    cells.into_iter().map(trim).collect()
}

/// Where the text of a column goes: 0 left, 0.5 center, 1 right.
pub(crate) fn aligns(delimiter: &str) -> Vec<f32> {
    let cells = split_row(delimiter).into_iter().map(|cell| &delimiter[cell]);
    cells
        .map(|cell| match (cell.starts_with(':'), cell.ends_with(':')) {
            (true, true) => 0.5,
            (false, true) => 1.,
            _ => 0.,
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableSource {
    /// Space before each row, for tables inside lists.
    indent: String,
    delimiter: Vec<(bool, bool)>,
    /// The header is the first one.
    pub rows: Vec<Vec<String>>,
}

impl TableSource {
    /// `None` when a row has more cells than the header: aligning it would show what was hidden.
    /// `caret` is a line and a byte of it: the space typed up to there is still part of its cell.
    pub fn read(lines: &[String], caret: Option<(usize, usize)>) -> Option<Self> {
        let header = lines.first()?;
        let delimiter = lines.get(1)?;
        let cells = split_row(delimiter).into_iter().map(|cell| &delimiter[cell]);
        let delimiter: Vec<_> = cells.map(|cell| (cell.starts_with(':'), cell.len() > 1 && cell.ends_with(':'))).collect();
        let columns = delimiter.len();
        let mut rows = Vec::with_capacity(lines.len() - 1);
        for (at, line) in lines.iter().enumerate().filter(|(at, _)| *at != 1) {
            let typed = caret.filter(|(row, _)| *row == at).map(|(_, byte)| byte);
            let mut row: Vec<String> = cells_with(line, typed).into_iter().map(|cell| line[cell].to_owned()).collect();
            if row.len() > columns {
                return None;
            }
            row.resize(columns, String::new());
            rows.push(row);
        }
        let indent = header[..header.len() - header.trim_start().len()].to_owned();
        Some(Self { indent, delimiter, rows })
    }

    pub fn columns(&self) -> usize {
        self.delimiter.len()
    }

    pub fn add_row(&mut self) {
        self.rows.push(vec![String::new(); self.columns()]);
    }

    pub fn add_column(&mut self) {
        self.delimiter.push((false, false));
        self.rows.iter_mut().for_each(|row| row.push(String::new()));
    }

    /// Takes a row or a column to the place of another.
    pub fn shift(&mut self, column: bool, from: usize, to: usize) {
        fn put<T>(list: &mut Vec<T>, from: usize, to: usize) {
            let item = list.remove(from);
            list.insert(to, item);
        }
        if !column {
            return put(&mut self.rows, from, to);
        }
        put(&mut self.delimiter, from, to);
        self.rows.iter_mut().for_each(|row| put(row, from, to));
    }

    pub fn drop_columns(&mut self, columns: &Range<usize>) {
        self.delimiter.drain(columns.clone());
        self.rows.iter_mut().for_each(|row| drop(row.drain(columns.clone())));
    }

    /// Some of its cells as a table of their own.
    pub fn part(&self, rows: &Range<usize>, columns: &Range<usize>) -> Self {
        let rows = self.rows[rows.clone()].iter().map(|row| row[columns.clone()].to_vec()).collect();
        Self { indent: String::new(), delimiter: self.delimiter[columns.clone()].to_vec(), rows }
    }

    /// `place` is the row and the column of the caret, and follows it.
    pub fn run(&mut self, command: TableCommand, place: &mut (usize, usize)) {
        let (row, column) = *place;
        let put = |table: &mut Self, at: usize, copy: Option<usize>| {
            let delimiter = copy.map_or((false, false), |from| table.delimiter[from]);
            table.delimiter.insert(at, delimiter);
            for row in &mut table.rows {
                let cell = copy.map(|from| row[from].clone()).unwrap_or_default();
                row.insert(at, cell);
            }
        };
        let empty = vec![String::new(); self.columns()];
        match command {
            TableCommand::ColumnBefore => put(self, column, None),
            TableCommand::ColumnAfter | TableCommand::ColumnCopy => {
                put(self, column + 1, (command == TableCommand::ColumnCopy).then_some(column));
                place.1 += 1;
            }
            TableCommand::ColumnLeft | TableCommand::ColumnRight => {
                let other = if command == TableCommand::ColumnLeft { column.wrapping_sub(1) } else { column + 1 };
                if other < self.columns() {
                    self.delimiter.swap(column, other);
                    self.rows.iter_mut().for_each(|row| row.swap(column, other));
                    place.1 = other;
                }
            }
            TableCommand::ColumnDelete if self.columns() > 1 => {
                self.delimiter.remove(column);
                self.rows.iter_mut().for_each(|row| drop(row.remove(column)));
                place.1 = column.min(self.columns() - 1);
            }
            TableCommand::AlignLeft => self.delimiter[column] = (true, false),
            TableCommand::AlignCenter => self.delimiter[column] = (true, true),
            TableCommand::AlignRight => self.delimiter[column] = (false, true),
            // Nothing goes above the header: a row put before it becomes the new one.
            TableCommand::RowBefore => self.rows.insert(row, empty),
            TableCommand::RowAfter => {
                self.rows.insert(row + 1, empty);
                place.0 += 1;
            }
            TableCommand::RowCopy => {
                self.rows.insert(row + 1, self.rows[row].clone());
                place.0 += 1;
            }
            TableCommand::RowUp | TableCommand::RowDown => {
                let other = if command == TableCommand::RowUp { row.wrapping_sub(1) } else { row + 1 };
                if other < self.rows.len() {
                    self.rows.swap(row, other);
                    place.0 = other;
                }
            }
            TableCommand::RowDelete if self.rows.len() > 1 => {
                self.rows.remove(row);
                place.0 = row.saturating_sub(1);
            }
            TableCommand::SortUp | TableCommand::SortDown => {
                let up = command == TableCommand::SortUp;
                self.rows[1..].sort_by(|a, b| {
                    let order = rustdian_core::compare_names(a[column].trim(), b[column].trim());
                    if up { order } else { order.reverse() }
                });
            }
            // The last row or column: the table goes with it, see `MarkdownEditorState::run`.
            TableCommand::ColumnDelete | TableCommand::RowDelete => {}
        }
    }

    pub fn write(&self) -> Vec<String> {
        let len = |text: &str| text.chars().count();
        let widths: Vec<usize> =
            (0..self.columns()).map(|column| self.rows.iter().map(|row| len(&row[column])).max().unwrap_or(0).max(3)).collect();
        let line = |cells: Vec<String>| format!("{}| {} |", self.indent, cells.join(" | "));
        let mut out: Vec<String> = self
            .rows
            .iter()
            .map(|row| {
                let cells = row.iter().zip(&widths).zip(&self.delimiter).map(|((text, width), (left, right))| {
                    let space = width - len(text);
                    let before = match (left, right) {
                        (true, true) => space / 2,
                        (false, true) => space,
                        _ => 0,
                    };
                    format!("{}{text}{}", " ".repeat(before), " ".repeat(space - before))
                });
                line(cells.collect())
            })
            .collect();
        let delimiter = widths.iter().zip(&self.delimiter).map(|(width, (left, right))| {
            let sign = |yes: &bool| if *yes { ":" } else { "-" };
            format!("{}{}{}", sign(left), "-".repeat(width - 2), sign(right))
        });
        out.insert(1, line(delimiter.collect()));
        out
    }
}

/// `split_row`, with the cell of `caret` reaching it over the space typed at its end.
pub(crate) fn cells_with(line: &str, caret: Option<usize>) -> Vec<Range<usize>> {
    let mut cells = split_row(line);
    if let Some(caret) = caret
        && let Some(cell) = cells.iter_mut().rfind(|cell| cell.end < caret)
        && line.get(cell.end..caret).is_some_and(|space| space.bytes().all(|byte| byte == b' '))
    {
        cell.end = caret;
    }
    cells
}

/// The cell that holds `caret`, or the nearest one before it.
pub(crate) fn cell_at(cells: &[Range<usize>], caret: usize) -> usize {
    cells.iter().rposition(|cell| cell.start <= caret).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn columns_sort_like_the_original() {
        let mut table = TableSource::read(&lines("| n | t |\n| - | - |\n| 10 | b |\n| 9 | A |\n|  | c |\n| 2 | á |"), None).unwrap();
        let column = |table: &TableSource, at: usize| table.rows[1..].iter().map(|row| row[at].clone()).collect::<Vec<_>>();
        table.run(TableCommand::SortUp, &mut (0, 0));
        assert_eq!(column(&table, 0), ["", "2", "9", "10"]);
        table.run(TableCommand::SortUp, &mut (0, 1));
        assert_eq!(column(&table, 1), ["á", "A", "b", "c"]);
        table.run(TableCommand::SortDown, &mut (0, 0));
        assert_eq!(column(&table, 0), ["10", "9", "2", ""]);
    }


    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_owned).collect()
    }

    #[test]
    fn cells_are_split_at_free_pipes() {
        let cells = |line: &str| split_row(line).into_iter().map(|cell| line[cell].to_owned()).collect::<Vec<_>>();
        assert_eq!(cells("| a | b\\|c |"), ["a", "b\\|c"]);
        assert_eq!(cells("a | ñ"), ["a", "ñ"]);
        assert_eq!(cells("|  | x |"), ["", "x"]);
        assert_eq!(cells("||"), [""]);
        assert_eq!(cells("|"), [""; 0]);
        assert_eq!(aligns("|:-:|--:|---|"), [0.5, 1., 0.]);
        assert_eq!(cells_with("| a   |", Some(4)), [2..4]);
        assert_eq!(cell_at(&split_row("| a | b |"), 5), 0);
    }

    #[test]
    fn table_commands_do_what_was_measured_in_the_original() {
        use TableCommand::*;
        let run = |command| {
            let mut table = TableSource::read(&lines("| a | b |\n| - | - |\n| 1 | 2 |\n| 3 | 4 |"), None).unwrap();
            let mut place = (1, 0);
            table.run(command, &mut place);
            let rows: Vec<_> = table.rows.iter().map(|row| row.join(",")).collect();
            (rows.join("|"), place, table.write()[1].clone())
        };
        let plain = "| --- | --- |";
        let wide = "| --- | --- | --- |";
        for (command, rows, place, delimiter) in [
            (ColumnAfter, "a,,b|1,,2|3,,4", (1, 1), wide),
            (ColumnBefore, ",a,b|,1,2|,3,4", (1, 0), wide),
            (ColumnCopy, "a,a,b|1,1,2|3,3,4", (1, 1), wide),
            (ColumnDelete, "b|2|4", (1, 0), "| --- |"),
            (ColumnRight, "b,a|2,1|4,3", (1, 1), plain),
            (ColumnLeft, "a,b|1,2|3,4", (1, 0), plain),
            (AlignCenter, "a,b|1,2|3,4", (1, 0), "| :-: | --- |"),
            (AlignLeft, "a,b|1,2|3,4", (1, 0), "| :-- | --- |"),
            (AlignRight, "a,b|1,2|3,4", (1, 0), "| --: | --- |"),
            (RowAfter, "a,b|1,2|,|3,4", (2, 0), plain),
            (RowBefore, "a,b|,|1,2|3,4", (1, 0), plain),
            (RowCopy, "a,b|1,2|1,2|3,4", (2, 0), plain),
            (RowDelete, "a,b|3,4", (0, 0), plain),
            (RowDown, "a,b|3,4|1,2", (2, 0), plain),
            (RowUp, "1,2|a,b|3,4", (0, 0), plain),
        ] {
            assert_eq!(run(command), (rows.to_owned(), place, delimiter.to_owned()), "{command:?}");
        }
    }

    #[test]
    fn writing_aligns_columns_and_loses_nothing() {
        let mut table = TableSource::read(&lines("| a | b |\n|:-:|---|\n| 1 | dosx\\|y |\n| 2 |"), None).unwrap();
        assert_eq!(table.write(), ["|  a  | b       |", "| :-: | ------- |", "|  1  | dosx\\|y |", "|  2  |         |"]);
        assert_eq!(TableSource::read(&table.write(), None).unwrap(), table);
        table.add_column();
        table.add_row();
        assert_eq!(table.write()[0], "|  a  | b       |     |");
        assert_eq!(table.write()[4], "|     |         |     |");
        assert!(TableSource::read(&lines("| a |\n| - |\n| 1 | 2 |"), None).is_none());
        let typed = TableSource::read(&lines("| a    |\n| --- |"), Some((0, 5))).unwrap();
        assert_eq!(typed.rows[0], ["a  "]);
    }
}
