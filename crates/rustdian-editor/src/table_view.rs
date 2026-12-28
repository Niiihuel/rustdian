//! A table drawn cell by cell (Fase 3 spec, §5.3).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, HitboxBehavior, InspectorElementId, IntoElement, LayoutId,
    Pixels, Style, TransformationMatrix, Window, fill, point, relative, size,
};
use rustdian_theme::ObsidianIcon;

use crate::zoom::{px, unzoomed};

use crate::TableHandle;
use crate::editor_view::cell_pick::{HandleDrag, Picked};
use crate::lines::{EditorClick, LaidLine, Line, Lines, PaintedLine, Prepared, TableBox};

/// Space around the text of a cell, with the borders it shares.
const PAD_X: f32 = 17.;
const PAD_Y: f32 = 9.;
const MIN_COLUMN: f32 = 63.33;
const STRIP: f32 = 16.;
/// Room for the handles, next to the border.
const HANDLE: f32 = 14.;

/// Rows and columns of the cells, by place, that take more than their own; `[0, 0]` for those they cover.
pub(crate) type Spans = HashMap<(usize, usize), [usize; 2]>;

/// What goes next to a row of a cell, or in its place.
#[derive(Clone)]
pub(crate) enum Beside {
    Bullet,
    Number(Rc<Line>),
    Rule,
}

/// A row of a cell that holds blocks.
#[derive(Clone)]
pub(crate) struct CellRow {
    pub above: f32,
    pub left: f32,
    pub line: Option<Rc<Line>>,
    pub beside: Option<Beside>,
}

/// By place in the table; the line of the cell stays under them, to put the caret.
pub(crate) type Blocks = HashMap<(usize, usize), Vec<CellRow>>;

#[derive(Clone)]
pub(crate) struct Table {
    pub rows: Rc<Vec<Vec<Rc<Line>>>>,
    pub blocks: Rc<Blocks>,
    pub spans: Rc<Spans>,
    /// The first row is its title, without borders.
    pub caption: bool,
    /// What the cells share with the lines around the table.
    pub lines: Lines,
    /// Its first line in the note, when it can be edited.
    pub editable: Option<usize>,
    pub picked: Option<Picked>,
    pub drag: Option<HandleDrag>,
}

#[derive(Default)]
pub(crate) struct LaidTable {
    width: Pixels,
    columns: Vec<Pixels>,
    heights: Vec<Pixels>,
    cells: Vec<Vec<Rc<LaidLine>>>,
    /// Bullets and lines of the cells with blocks, once placed.
    marks: Vec<(Bounds<Pixels>, Pixels)>,
}

/// Widths for columns that would like `natural` and can go down to `least`.
fn share(natural: &[f32], least: &[f32], available: f32) -> Vec<f32> {
    let (wanted, needed): (f32, f32) = (natural.iter().sum(), least.iter().sum());
    if wanted <= available {
        return natural.to_vec();
    }
    let part = ((available - needed) / (wanted - needed).max(0.01)).clamp(0., 1.);
    natural.iter().zip(least).map(|(natural, least)| least + (natural - least) * part).collect()
}

/// Makes room for what takes several of `sizes`, by how much each had.
fn stretch(sizes: &mut [f32], wanted: f32) {
    let had: f32 = sizes.iter().sum();
    if had > 0. && wanted > had {
        sizes.iter_mut().for_each(|size| *size *= wanted / had);
    }
}

/// The middle of each border.
fn borders(from: Pixels, sizes: &[Pixels]) -> Vec<Pixels> {
    let mut at = from + px(0.5);
    std::iter::once(at).chain(sizes.iter().map(|size| { at += *size; at })).collect()
}

impl Table {
    /// What is picked, with the border around it: the ones of the cells are inside.
    fn paint_picked(&self, table: &TableBox, window: &mut Window) {
        let Some(picked) = &self.picked else { return };
        let theme = &self.lines.theme;
        let accent = theme.colors.interactive_accent;
        // The accent itself, which buttons only use in the dark theme.
        let tint = if theme.mode == rustdian_theme::ThemeMode::Dark { accent } else { theme.colors.text_accent }.opacity(0.1);
        let ends = |borders: &[Pixels], part: &std::ops::Range<usize>| {
            let last = borders.len() - 1;
            [part.start, part.end].map(|at| borders[at.min(last)].floor())
        };
        let ([left, right], [top, bottom]) = (ends(&table.xs, &picked.columns), ends(&table.ys, &picked.rows));
        let around = Bounds::from_corners(point(left - px(1.), top - px(1.)), point(right + px(2.), bottom + px(2.)));
        window.paint_quad(fill(around, tint).corner_radii(px(4.)));
        // The cells overlap by their border.
        for x in table.xs[picked.columns.clone()].iter().skip(1) {
            window.paint_quad(fill(Bounds::from_corners(point(x.floor(), top), point(x.floor() + px(1.), bottom)), tint));
        }
        for y in table.ys[picked.rows.clone()].iter().skip(1) {
            window.paint_quad(fill(Bounds::from_corners(point(left, y.floor()), point(right, y.floor() + px(1.))), tint));
        }
        window.paint_quad(gpui::outline(around, accent, gpui::BorderStyle::Solid).corner_radii(px(4.)).border_widths(px(2.)));
    }

    /// The handle being moved, and the bar where its row or column would go.
    fn paint_drag(&self, table: &TableBox, window: &mut Window, cx: &mut App) {
        let Some(drag) = self.drag else { return };
        let colors = &self.lines.theme.colors;
        let TableHandle { column, at, .. } = drag.handle;
        let (along, across, pointer) = if column { (&table.xs, &table.ys, drag.to.x) } else { (&table.ys, &table.xs, drag.to.y) };
        let (Some(&start), Some(&end), Some(&edge), Some(&far)) = (along.first(), along.last(), across.first(), across.last()) else { return };
        // Everything is told along the axis of the movement and across it, and turned around at the end.
        let turn = |from: Pixels, to: Pixels, near: Pixels, away: Pixels| match column {
            true => Bounds::from_corners(point(from, near), point(to, away)),
            false => Bounds::from_corners(point(near, from), point(away, to)),
        };
        let target = drag.target(table);
        if target != at {
            let border = along[target + usize::from(target > at)].floor();
            window.paint_quad(fill(turn(border - px(2.), border + px(2.), edge.floor(), far.floor() + px(1.)), colors.interactive_accent).corner_radii(px(2.)));
        }
        let long = (along[at + 1].floor() - along[at].floor()) + px(3.);
        let from = if drag.moved() { pointer - long / 2. } else { along[at].floor() - px(1.) };
        let last = if column { end.floor() + px(2.) } else { end.floor() + px(1.) } - long;
        let from = from.round().min(last).max(start.floor() - px(1.));
        let handle = turn(from, from + long, edge.floor() - px(HANDLE + 1.), edge.floor() + px(3.));
        let round = px(4.);
        let corners = match column {
            true => gpui::Corners { top_left: round, top_right: round, ..Default::default() },
            false => gpui::Corners { top_left: round, bottom_left: round, ..Default::default() },
        };
        window.paint_quad(fill(handle, colors.interactive_accent).corner_radii(corners));
        self.paint_grip(column, handle.center(), colors.text_on_accent, window, cx);
    }

    fn paint_grip(&self, column: bool, center: gpui::Point<Pixels>, color: gpui::Hsla, window: &mut Window, cx: &mut App) {
        let icon = if column { ObsidianIcon::GripHorizontal } else { ObsidianIcon::GripVertical };
        let place = Bounds { origin: point((center.x - px(7.5)).round(), (center.y - px(7.5)).round()), size: size(px(15.), px(15.)) };
        let _ = window.paint_svg(place, icon.path().into(), TransformationMatrix::unit(), color, cx);
    }

    fn span(&self, row: usize, column: usize) -> [usize; 2] {
        self.spans.get(&(row, column)).copied().unwrap_or([1, 1])
    }

    fn row_height(&self, row: &CellRow, width: Pixels, window: &Window) -> Pixels {
        let Lines { shared, theme, .. } = &self.lines;
        match &row.line {
            Some(line) => shared.laid(line.slot, line, width - px(row.left), theme, window).height,
            None if row.beside.is_some() => px(2.),
            None => px(0.),
        }
    }

    /// Places the rows of a cell with blocks, which starts at `origin`.
    fn place_blocks(&self, rows: &[CellRow], origin: gpui::Point<Pixels>, width: Pixels, prepared: &mut Prepared, window: &mut Window) -> Vec<(Bounds<Pixels>, Pixels)> {
        // Their bytes are not those of the note.
        let lines = Lines { tracked: false, ..self.lines.clone() };
        let em = unzoomed(lines.theme.typography.text_size) / 16.;
        let mut marks = Vec::new();
        let mut top = origin.y;
        for row in rows {
            top += px(row.above);
            let left = origin.x + px(row.left);
            let mut place = |line: &Rc<Line>, left: Pixels, width: Pixels, window: &mut Window| {
                let laid = lines.shared.laid(line.slot, line, width, &lines.theme, window);
                let origin = point(left, top);
                let area = Bounds { origin, size: size(width, laid.height) };
                lines.place(PaintedLine { line: line.clone(), laid, origin, width, area }, prepared, window);
            };
            match &row.beside {
                Some(Beside::Bullet) => {
                    let size = size(px(4.8 * em), px(4.8 * em));
                    marks.push((Bounds { origin: point(left - px(15.2 * em), top + px(8. * em)), size }, px(2.4 * em)));
                }
                Some(Beside::Number(line)) => place(line, left - px(60. + 4.48 * em), px(60.), window),
                Some(Beside::Rule) => marks.push((Bounds { origin: point(left, top.round()), size: size(width - px(row.left), px(2.)) }, px(0.))),
                None => {}
            }
            if let Some(line) = &row.line {
                place(line, left, width - px(row.left), window);
            }
            top += self.row_height(row, width, window);
        }
        marks
    }

    fn lay_out(&self, width: Pixels, laid: &RefCell<LaidTable>, window: &Window) {
        if laid.borrow().width == width && !laid.borrow().cells.is_empty() {
            return;
        }
        let count = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let (mut natural, mut least) = (vec![MIN_COLUMN; count], vec![MIN_COLUMN; count]);
        let Lines { shared, theme, .. } = &self.lines;
        let mut wide = Vec::new();
        for (row, column, cell) in self.rows.iter().enumerate().flat_map(|(row, cells)| cells.iter().enumerate().map(move |(column, cell)| (row, column, cell))) {
            let span = self.span(row, column);
            if span[1] == 0 {
                continue;
            }
            let (wanted, needed) = match self.blocks.get(&(row, column)) {
                Some(rows) => rows.iter().filter_map(|row| Some((row.left, row.line.as_ref()?))).fold((px(0.), px(0.)), |(wanted, needed), (left, line)| {
                    let widths = shared.widths(line, theme, window);
                    (wanted.max(widths.0 + px(left)), needed.max(widths.1 + px(left)))
                }),
                None => shared.widths(cell, theme, window),
            };
            if span[1] > 1 {
                let title = self.caption && row == 0;
                wide.push((column..column + span[1], unzoomed(if title { needed } else { wanted }) + PAD_X, unzoomed(needed) + PAD_X));
                continue;
            }
            natural[column] = natural[column].max(unzoomed(wanted) + PAD_X);
            least[column] = least[column].max(unzoomed(needed) + PAD_X);
        }
        for (columns, wanted, needed) in wide {
            stretch(&mut natural[columns.clone()], wanted);
            stretch(&mut least[columns], needed);
        }
        let columns: Vec<Pixels> = share(&natural, &least, unzoomed(width) - 1.).into_iter().map(px).collect();
        let cells: Vec<Vec<_>> = self
            .rows
            .iter()
            .enumerate()
            .map(|(row, cells)| {
                let width = |column: usize| columns[column..column + self.span(row, column)[1].max(1)].iter().fold(px(0.), |sum, width| sum + *width);
                // A hair more than the text, which has to fit where it was measured.
                cells.iter().enumerate().map(|(column, cell)| shared.laid(cell.slot, cell, width(column) - px(PAD_X - 0.1), theme, window)).collect()
            })
            .collect();
        let mut heights: Vec<Pixels> = Vec::with_capacity(cells.len());
        let mut tall = Vec::new();
        for (row, cells) in cells.iter().enumerate() {
            let pad = if self.caption && row == 0 { px(0.) } else { px(PAD_Y) };
            let mut height = px(0.);
            for (column, cell) in cells.iter().enumerate() {
                let [rows, wide] = self.span(row, column);
                let tall_as = match self.blocks.get(&(row, column)) {
                    Some(stack) => {
                        let width = columns[column..column + wide].iter().fold(px(0.), |sum, width| sum + *width) - px(PAD_X - 0.1);
                        stack.iter().fold(px(0.), |sum, row| sum + px(row.above) + self.row_height(row, width, window))
                    }
                    None => cell.height,
                };
                match rows {
                    0 => {}
                    1 => height = height.max(tall_as + pad),
                    rows => tall.push((row..row + rows, tall_as + pad)),
                }
            }
            heights.push(height);
        }
        for (rows, wanted) in tall {
            let had = heights[rows.clone()].iter().fold(px(0.), |sum, height| sum + *height);
            heights[rows.end - 1] += (wanted - had).max(px(0.));
        }
        *laid.borrow_mut() = LaidTable { width, heights, columns, cells, marks: Vec::new() };
    }
}

impl IntoElement for Table {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Table {
    type RequestLayoutState = Rc<RefCell<LaidTable>>;
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.lines.shared.load_images(self.rows.iter().flatten().chain(self.blocks.values().flatten().filter_map(|row| row.line.as_ref())).map(|line| &**line), window, cx);
        let laid = Self::RequestLayoutState::default();
        let style = Style { size: size(relative(1.).into(), gpui::Length::Auto), flex_shrink: 0., ..Style::default() };
        let (table, state) = (self.clone(), laid.clone());
        let id = window.request_measured_layout(style, move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let width = width.unwrap_or(px(684.));
            table.lay_out(width, &state, window);
            let height = state.borrow().heights.iter().fold(px(1.), |sum, height| sum + *height);
            size(width, height)
        });
        (id, laid)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Prepared {
        self.lay_out(bounds.size.width, laid, window);
        let mut marks = Vec::new();
        let shared_laid = laid.clone();
        let laid = laid.borrow();
        let mut prepared = Prepared::default();
        let mut top = bounds.top();
        for (at, ((row, cells), height)) in self.rows.iter().zip(&laid.cells).zip(&laid.heights).enumerate() {
            let mut left = bounds.left();
            for (column, ((line, cell), width)) in row.iter().zip(cells).zip(&laid.columns).enumerate() {
                let [rows, columns] = self.span(at, column);
                if rows == 0 {
                    left += *width;
                    continue;
                }
                let sum = |sizes: &[Pixels]| sizes.iter().fold(px(0.), |sum, size| sum + *size);
                let area = size(sum(&laid.columns[column..column + columns]), sum(&laid.heights[at..at + rows]));
                let pad = if self.caption && at == 0 { px(0.) } else { px(5.) };
                let painted = PaintedLine {
                    line: line.clone(),
                    laid: cell.clone(),
                    origin: point(left + px(9.), top + pad),
                    width: area.width - px(PAD_X - 0.1),
                    area: Bounds { origin: point(left, top), size: area },
                };
                match self.blocks.get(&(at, column)) {
                    Some(rows) => {
                        marks.extend(self.place_blocks(rows, painted.origin, painted.width, &mut prepared, window));
                        if self.editable.is_some() {
                            self.lines.shared.painted.borrow_mut().push(painted);
                        }
                    }
                    None => self.lines.place(painted, &mut prepared, window),
                }
                left += *width;
            }
            top += *height;
        }
        if let Some(row) = self.editable {
            let right = laid.columns.iter().fold(bounds.left(), |x, width| x + *width);
            let side = Bounds { origin: point(right, bounds.top()), size: size(px(STRIP), top - bounds.top()) };
            let below = Bounds { origin: point(bounds.left(), top), size: size(right - bounds.left(), px(STRIP)) };
            let table = TableBox { line: row, xs: borders(bounds.left(), &laid.columns), ys: borders(bounds.top(), &laid.heights) };
            let mut buttons = vec![(side, EditorClick::AddColumn(row)), (below, EditorClick::AddRow(row))];
            for (column, along) in [(true, &table.xs), (false, &table.ys)] {
                buttons.extend(along.windows(2).enumerate().map(|(at, ends)| {
                    let bounds = match column {
                        true => Bounds::from_corners(point(ends[0], bounds.top() - px(HANDLE)), point(ends[1], bounds.top())),
                        false => Bounds::from_corners(point(bounds.left() - px(HANDLE), ends[0]), point(bounds.left(), ends[1])),
                    };
                    (bounds, EditorClick::Handle(TableHandle { line: row, column, at }))
                }));
            }
            self.lines.shared.tables.borrow_mut().push(table);
            for (bounds, click) in buttons {
                self.lines.shared.buttons.borrow_mut().push((bounds, click.clone()));
                prepared.targets.push((window.insert_hitbox(bounds, HitboxBehavior::Normal), click));
            }
        }
        drop(laid);
        shared_laid.borrow_mut().marks = marks;
        prepared
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let colors = &self.lines.theme.colors;
        let laid = laid.borrow();
        let table = TableBox { line: 0, xs: borders(bounds.left(), &laid.columns), ys: borders(bounds.top(), &laid.heights) };
        let (Some(&right), Some(&bottom)) = (table.xs.last(), table.ys.last()) else { return };
        let border = |window: &mut Window, from: gpui::Point<Pixels>, to: gpui::Point<Pixels>| {
            let origin = point(from.x.floor(), from.y.floor());
            let size = size((to.x.floor() - origin.x).max(px(1.)), (to.y.floor() - origin.y).max(px(1.)));
            window.paint_quad(fill(Bounds { origin, size }, colors.background_modifier_border));
        };
        if self.spans.is_empty() {
            for y in &table.ys {
                border(window, point(table.xs[0], *y), point(right + px(1.), *y));
            }
            for x in &table.xs {
                border(window, point(*x, table.ys[0]), point(*x, bottom + px(1.)));
            }
        }
        // Around each cell: those that take the place of others have none inside.
        for (row, column) in (0..if self.spans.is_empty() { 0 } else { laid.heights.len() }).flat_map(|row| (0..laid.columns.len()).map(move |column| (row, column))) {
            let [rows, columns] = self.span(row, column);
            if rows == 0 || (self.caption && row == 0) {
                continue;
            }
            let ([left, right], [top, bottom]) = ([table.xs[column], table.xs[column + columns]], [table.ys[row], table.ys[row + rows]]);
            border(window, point(left, top), point(right + px(1.), top));
            border(window, point(left, bottom), point(right + px(1.), bottom));
            border(window, point(left, top), point(left, bottom + px(1.)));
            border(window, point(right, top), point(right, bottom + px(1.)));
        }
        self.paint_picked(&table, window);
        for (hitbox, click) in &prepared.targets {
            if self.drag.is_some() || !hitbox.is_hovered(window) {
                continue;
            }
            if let EditorClick::Handle(handle) = click {
                self.paint_grip(handle.column, hitbox.bounds.center(), colors.text_faint, window, cx);
            }
            if !matches!(click, EditorClick::AddRow(_) | EditorClick::AddColumn(_)) {
                continue;
            }
            let strip = hitbox.bounds;
            border(window, strip.origin, point(strip.right() + px(1.), strip.top()));
            border(window, strip.origin, point(strip.left(), strip.bottom() + px(1.)));
            border(window, strip.bottom_left(), point(strip.right() + px(1.), strip.bottom()));
            border(window, strip.top_right(), point(strip.right(), strip.bottom() + px(1.)));
            let icon = Bounds { origin: strip.center() - point(px(7.), px(7.)), size: size(px(15.), px(15.)) };
            let _ = window.paint_svg(icon, ObsidianIcon::Plus.path().into(), TransformationMatrix::unit(), colors.text_faint, cx);
        }
        for (bounds, radius) in &laid.marks {
            let color = if *radius == px(0.) { colors.background_modifier_border } else { colors.text_faint };
            window.paint_quad(fill(*bounds, color).corner_radii(*radius));
        }
        self.lines.paint_all(prepared, window, cx);
        self.paint_drag(&table, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{share, stretch};

    #[test]
    fn columns_shrink_down_to_their_longest_word() {
        assert_eq!(share(&[100., 50.], &[40., 40.], 200.), [100., 50.]);
        assert_eq!(share(&[100., 50.], &[40., 40.], 115.), [70., 45.]);
        assert_eq!(share(&[100., 50.], &[40., 40.], 10.), [40., 40.]);
        let mut sizes = [100., 50.];
        stretch(&mut sizes, 300.);
        stretch(&mut sizes, 10.);
        assert_eq!(sizes, [200., 100.]);
    }
}
