//! The views of a base that are not a table: cards and lists (Fase 2 spec, «Bases»).

use gpui::{FontWeight, ObjectFit, StyledImage, img};
use rustdian_core::is_image_file;
use rustdian_core::knowledge::PropertyValue;
use rustdian_theme::Scrollable;

use super::super::*;
use super::table::{Line, OpenBase, Piece, Table, shown};
use super::Value;

const GAP: f32 = 12.;
/// Of a property of a card, and of its title.
const PROPERTY: f32 = 48.;
const TITLE: f32 = 34.;
const HEAD: f32 = 42.;
/// Of an item of a list, of a property under it and of the name of a group.
const ITEM: f32 = 21.75;
const INNER: f32 = 19.5;
const LIST_HEAD: f32 = 31.;
/// Drawn outside the view, for a fast wheel.
const SPARE: f32 = 300.;

/// The options of a view that only its layout knows.
fn option<'a>(open: &'a OpenBase, key: &str) -> Option<&'a PropertyValue> {
    open.base.raw.get("views")?.get(open.view)?.get(key)
}

fn number(open: &OpenBase, key: &str, own: f32, (min, max): (f32, f32)) -> f32 {
    option(open, key).and_then(PropertyValue::as_f64).map_or(own, |value| value as f32).clamp(min, max)
}

/// Groups with their files, from the lines of the table.
fn groups(table: &Table) -> Vec<(Option<(&str, &str)>, Vec<&PathBuf>)> {
    let mut groups: Vec<(Option<(&str, &str)>, Vec<&PathBuf>)> = Vec::new();
    for (_, line) in &table.lines {
        match line {
            Line::Sums(_) => {}
            Line::Head(property, key) => groups.push((Some((property, key)), Vec::new())),
            Line::File(file) => {
                if groups.is_empty() {
                    groups.push((None, Vec::new()));
                }
                groups.last_mut().expect("there is one").1.push(file);
            }
        }
    }
    groups
}

fn group_name(property: &str, key: &str, letter: f32, theme: &AppTheme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .whitespace_nowrap()
        .child(div().text_size(px(12.)).text_color(theme.colors.text_muted).child(property.to_owned()))
        .child(div().text_size(px(letter)).font_weight(FontWeight::SEMIBOLD).child(key.to_owned()))
}

impl AppShell {
    fn base_value(&self, open: &OpenBase, file: &Path, column: &str) -> Result<Value, String> {
        let scope = open.base.scope(&open.index, &open.path, file, open.now);
        if column == "file.name" {
            return scope.field(scope.file_value(file), "name");
        }
        open.base.cell(&scope, column)
    }

    fn value_pieces(&self, open: &OpenBase, file: &Path, column: &str) -> Vec<Piece> {
        match self.base_value(open, file, column) {
            Ok(value) if value.is_empty() => Vec::new(),
            Ok(value) if column == "file.name" => vec![Piece::Open(value.text())],
            Ok(value) => shown(&value),
            Err(error) => vec![Piece::Failure(error)],
        }
    }

    /// The picture of a card: a file of the vault or a color.
    fn card_cover(&self, open: &OpenBase, file: &Path, column: &str) -> Option<Result<PathBuf, Hsla>> {
        let target = match self.base_value(open, file, column).ok()? {
            Value::List(values) => values.into_iter().next()?,
            value => value,
        };
        let target = match target {
            Value::File(path, _) => return is_image_file(&path).then_some(Ok(path)),
            Value::Link(target, _) | Value::Image(target) => target,
            value => value.text(),
        };
        let hex = target.strip_prefix('#').filter(|hex| hex.len() == 6).and_then(|hex| u32::from_str_radix(hex, 16).ok());
        if let Some(hex) = hex {
            return Some(Err(gpui::rgb(hex).into()));
        }
        let found = open.index.resolve_from(file, &target).map(|node| node.path.clone());
        found.filter(|path| is_image_file(path)).map(Ok)
    }

    pub(super) fn render_base_cards(&self, id: usize, open: &OpenBase, table: &Table, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let room = (f32::from(open.size.get().width) - 2. * GAP - 12.).max(50.);
        let wanted = number(open, "cardSize", 200., (50., 800.)).min(room);
        let across = ((room + GAP) / (wanted + GAP)).floor().max(1.);
        let width = (room - GAP * (across - 1.)) / across;
        let image = option(open, "image").and_then(PropertyValue::as_str).filter(|image| !image.is_empty());
        let cover = image.map_or(0., |_| (width * number(open, "imageAspectRatio", 1., (0.25, 2.5))).round());
        let contain = option(open, "imageFit").and_then(PropertyValue::as_str) == Some("contain");
        // The last property has nothing under it.
        let height = cover + TITLE + PROPERTY * (table.columns.len() as f32 - 1.);
        let (top, bottom) = open.sight();
        let seen = |y: f32, height: f32| y + height > top - SPARE && y < bottom + SPARE;
        let (mut y, mut drawn, mut number) = (GAP, Vec::new(), 0usize);
        let groups = groups(table);
        let last = groups.len();
        for (at, (head, files)) in groups.into_iter().enumerate() {
            if let Some((property, key)) = head {
                if seen(y, HEAD) {
                    drawn.push(group_name(property, key, open.letter(), theme).absolute().left(px(GAP)).top(px(y + 5.)).h(px(30.)).into_any_element());
                }
                y += HEAD;
            }
            for row in files.chunks(across as usize) {
                for (column, file) in row.iter().enumerate() {
                    number += 1;
                    if seen(y, height) {
                        let card = self.render_base_card(number, open, table, file, (cover, image, contain), theme, cx);
                        drawn.push(div().absolute().left(px(GAP - 1. + column as f32 * (width + GAP))).top(px(y - 1.)).w(px(width + 2.)).h(px(height + 2.)).child(card).into_any_element());
                    }
                }
                y += height + GAP;
            }
            if head.is_some() && at + 1 < last {
                y += 3.;
                drawn.push(div().absolute().left(px(GAP)).top(px(y)).w(px(room)).h(px(1.)).bg(colors.background_modifier_border).into_any_element());
                y += 9.;
            }
        }
        self.base_area(id, open, y, drawn, theme)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_base_card(&self, number: usize, open: &OpenBase, table: &Table, file: &Path, (cover, image, contain): (f32, Option<&str>, bool), theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let picture = image.map(|column| {
            let area = div().h(px(cover)).w_full().overflow_hidden().rounded_t(px(8.)).bg(colors.background_primary_alt);
            match self.card_cover(open, file, column) {
                Some(Ok(path)) => area.child(img(path).size_full().object_fit(if contain { ObjectFit::Contain } else { ObjectFit::Cover })),
                Some(Err(color)) => area.bg(color),
                None => area,
            }
        });
        let mut columns = table.columns.iter().enumerate();
        let title = columns.next().map(|(_, column)| {
            let text = self.base_value(open, file, &column.id).map(|value| value.text()).unwrap_or_default();
            div().h(px(24.)).mb(px(8.)).px(px(8.)).line_height(px(24.)).text_size(px(open.letter() / 0.875)).font_weight(FontWeight::SEMIBOLD).child(fitted(text))
        });
        let properties = columns.map(|(at, column)| {
            let pieces = self.value_pieces(open, file, &column.id);
            let empty = pieces.is_empty();
            let pieces = pieces.iter().enumerate().map(|(piece, look)| self.render_base_piece(number * 10_000 + at * 100 + piece, look, open.letter(), file, theme, cx)).collect::<Vec<_>>();
            div()
                .h(px(40.))
                .mb(px(8.))
                .child(div().h(px(15.6)).px(px(8.)).text_size(px(12.)).line_height(px(15.6)).text_color(colors.text_muted).child(fitted(column.name.clone())))
                .child(
                    div().flex().items_center().gap(px(4.)).h(px(20.8)).px(px(8.)).overflow_hidden().whitespace_nowrap().text_size(px(open.letter())).children(pieces).when(empty, |el| el.text_color(colors.text_faint).child("—")),
                )
        });
        let path = file.to_path_buf();
        let line = colors.background_modifier_border;
        let hover = colors.background_modifier_border_hover;
        div()
            .id(("base-card", number))
            .size_full()
            .overflow_hidden()
            .rounded(px(8.))
            .border_1()
            .border_color(line)
            .hover(move |el| el.border_color(hover))
            .bg(colors.background_primary)
            .cursor_pointer()
            .children(picture)
            .child(div().pt(px(8.)).children(title).children(properties))
            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| shell.explorer_open_file(path.clone(), event.modifiers().secondary(), cx)))
            .into_any_element()
    }

    pub(super) fn render_base_list(&self, id: usize, open: &OpenBase, table: &Table, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let markers = option(open, "markers").and_then(PropertyValue::as_str).unwrap_or("bullet").to_owned();
        let nested = option(open, "indentProperties").and_then(PropertyValue::as_bool).unwrap_or(false);
        let separator = option(open, "separator").and_then(PropertyValue::as_str).unwrap_or(", ").to_owned();
        let (top, bottom) = open.sight();
        // In a note the rows are taller, without room around them.
        let (row, left, room) = if open.inside.is_some() { (26.4, 5.8, 0.) } else { (ITEM, 0., 8.) };
        let bullet = |x: f32| div().absolute().left(px(x)).top(px(8.5 + (row - ITEM) / 2.)).size(px(4.)).rounded_full().bg(colors.text_faint);
        let (mut y, mut drawn, mut number) = (room, Vec::new(), 0usize);
        let mut has_head = false;
        for (head, files) in groups(table) {
            if let Some((property, key)) = head {
                has_head = true;
                drawn.push(group_name(property, key, open.letter(), theme).absolute().left(px(16.)).top(px(y - room)).h(px(LIST_HEAD)).into_any_element());
                y += LIST_HEAD - room;
            }
            let y_start = if has_head { 8. } else { 0. };
            y += y_start;
            for (place, file) in files.into_iter().enumerate() {
                number += 1;
                // Off the view its height is only known when nothing hangs from it.
                if !nested && (y + row < top - SPARE || y > bottom + SPARE) {
                    y += row;
                    continue;
                }
                let columns = table.columns.iter().enumerate();
                let mut values: Vec<_> = columns.map(|(at, column)| (at, self.value_pieces(open, file, &column.id))).filter(|(_, pieces)| !pieces.is_empty()).collect();
                let inner = if nested && values.len() > 1 { values.split_off(1) } else { Vec::new() };
                let count = values.len();
                let mut draw = |at: usize, look_of: &[Piece]| {
                    let pieces = look_of.iter().enumerate().map(|(piece, look)| self.render_base_piece(number * 10_000 + at * 100 + piece, look, open.letter(), file, theme, cx)).collect::<Vec<_>>();
                    // A box stands a little higher than the text.
                    let check = matches!(look_of, [Piece::Check(_)]);
                    div().relative().flex().flex_none().items_center().gap(px(4.)).when(check, |el| el.top(px(-3.)).mr(px(5.))).children(pieces)
                };
                let mut line = div().absolute().left(px(38. - left)).top(px(y + 1.)).h(px(row)).flex().items_center().whitespace_nowrap();
                for (order, (at, pieces)) in values.iter().enumerate() {
                    line = line.child(draw(*at, pieces)).when(order + 1 < count, |el| el.child(div().flex_none().text_color(colors.text_muted).child(separator.replace(' ', "\u{a0}"))));
                }
                let mark = match markers.as_str() {
                    "none" => div(),
                    "number" => div().absolute().left(px(10. - left)).top(px(0.)).w(px(24.)).h(px(row)).flex().items_center().justify_end().text_color(colors.text_faint).child(format!("{}.", place + 1)),
                    _ => bullet(29. - left),
                };
                drawn.push(div().absolute().left_0().top(px(y)).child(mark).into_any_element());
                drawn.push(line.into_any_element());
                y += row;
                if !inner.is_empty() {
                    let tall = INNER * inner.len() as f32;
                    drawn.push(div().absolute().left(px(31. - left)).top(px(y - 3.)).w(px(1.)).h(px(tall + 3.)).bg(colors.background_modifier_border).into_any_element());
                    for (at, pieces) in &inner {
                        drawn.push(div().absolute().left(px(63. - left)).top(px(y - 1.)).child(bullet(0.)).into_any_element());
                        drawn.push(draw(*at, pieces).absolute().left(px(72. - left)).top(px(y)).h(px(INNER)).whitespace_nowrap().into_any_element());
                        y += INNER;
                    }
                }
            }
            y += y_start;
        }
        self.base_area(id, open, y + if open.inside.is_some() { 0. } else { 60. }, drawn, theme)
    }

    /// Where the cards and the lists scroll.
    fn base_area(&self, id: usize, open: &OpenBase, height: f32, drawn: Vec<AnyElement>, theme: &AppTheme) -> AnyElement {
        let body = div().relative().w_full().h(px(height)).children(drawn);
        div()
            .relative()
            .map(|el| if open.inside.is_some() { el.flex_none().h(px(height)) } else { el.flex_1().min_h_0() })
            .w_full()
            .overflow_hidden()
            .text_size(px(open.letter()))
            .line_height(px(17.0625))
            .text_color(theme.colors.text_normal)
            .child(open.measured())
            .child(div().id(("base-cards", id)).size_full().child(body).scrollable_with_room(&open.scroll, theme))
            .into_any_element()
    }
}
