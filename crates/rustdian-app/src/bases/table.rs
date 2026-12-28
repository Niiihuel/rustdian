//! How a base is drawn: its bar and its table (Fase 2 spec, «Bases»).
//!
//! shortcut: maps and boards are shown as a table, until somebody uses one.

use std::cell::Cell;

use gpui::{CursorStyle, FontWeight, ScrollHandle, TextRun, font};
use rustdian_core::knowledge::{KnowledgeIndex, Property, PropertyValue};
use rustdian_editor::LinkTarget;
use rustdian_theme::bars_beside;

use super::super::dialogs::check_box;
use super::super::knowledge_ui::properties::PropertyKind;
use super::super::popup_menu::MenuItem;
use crate::text_field::{FieldText, TextField};
use super::super::*;
use super::edit::{self, same_property};
use super::panel::Page;
use super::inside::Inside;
use super::summary::summary;
use super::{Answer, Base, Value, View};

pub(super) const ROW: f32 = 30.;
/// Over each group but the first.
const GAP: f32 = 10.;
const BAR: f32 = 12.;
/// Of the cells and their heads, with an interface of 15 px.
const LABEL: f32 = 13.;
/// At each side of the signs of a date.
const SLASH: f32 = 1.25;
/// Rows drawn outside the view, for a fast wheel.
const SPARE: f32 = 240.;

pub fn is_base(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("base"))
}

/// Where a base is written.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum Home {
    File(PathBuf),
    /// In a note, with its text.
    Block(PathBuf, String),
}

impl Home {
    pub fn read(&self) -> Result<String, String> {
        match self {
            Self::File(path) => std::fs::read_to_string(path).map_err(|error| error.to_string()),
            Self::Block(_, code) => Ok(code.clone()),
        }
    }
}

pub(super) struct Column {
    pub id: String,
    pub name: String,
    icon: ObsidianIcon,
    pub width: f32,
}

pub(super) enum Line {
    /// The property that groups, and its value.
    Head(String, String),
    File(PathBuf),
    /// What the summaries say of the files of a group.
    Sums(Vec<Said>),
}

/// The name of a summary and what it says, of each column that has one.
type Said = Option<(String, Option<String>)>;

#[derive(Default)]
pub(super) struct Table {
    pub columns: Vec<Column>,
    /// With where each one starts.
    pub lines: Vec<(f32, Line)>,
    files: usize,
    /// Before the search.
    whole: usize,
    height: f32,
    /// How tall a row is.
    pub row: f32,
    /// Of the whole table; empty when no column has one.
    sums: Vec<Said>,
}

impl Table {
    pub fn files(&self) -> impl Iterator<Item = &PathBuf> {
        self.lines.iter().filter_map(|(_, line)| if let Line::File(file) = line { Some(file) } else { None })
    }
}

/// A head that is held: to change its width, or to take it elsewhere.
struct Held {
    column: usize,
    from: Pixels,
    width: f32,
    resizes: bool,
    /// How far it went; under some pixels it is a click.
    moved: Pixels,
}

/// A base that is open in a tab.
pub struct OpenBase {
    pub(super) home: Home,
    /// What `this` is: itself, or the note that shows it.
    pub(super) path: PathBuf,
    pub(super) inside: Option<Inside>,
    /// The part that is seen of one inside a note: where it starts and how tall it is.
    part: Rc<Cell<(f32, f32)>>,
    /// What it was read from.
    pub(super) index: Arc<KnowledgeIndex>,
    pub(super) base: Base,
    pub(super) view: usize,
    pub(super) now: chrono::NaiveDateTime,
    pub(super) table: Result<Table, String>,
    pub(super) scroll: ScrollHandle,
    pub(super) size: Rc<Cell<gpui::Size<Pixels>>>,
    pub(super) cell: Option<super::cells::Cell>,
    /// What is searched, and whether it has the keys.
    pub(super) search: Option<TextField>,
    pub(super) searching: bool,
    held: Option<Held>,
}

impl OpenBase {
    pub(in crate::shell) fn has_caret(&self) -> bool {
        self.cell.is_some() || self.searching
    }

    /// The properties that the view shows.
    pub(super) fn columns(&self) -> Vec<String> {
        let order = &self.base.views[self.view].order;
        if order.is_empty() { vec!["file.name".to_owned()] } else { order.clone() }
    }

    /// The size of its text: that of the interface, or that of the note.
    pub(super) fn letter(&self) -> f32 {
        if self.inside.is_some() { 14. } else { 13.125 }
    }

    /// The part of its content that is in sight: from where, and to where.
    pub(super) fn sight(&self) -> (f32, f32) {
        let (top, height) = match self.inside {
            Some(_) => self.part.get(),
            None => (-f32::from(self.scroll.offset().y), self.size.get().height.into()),
        };
        (top, top + height)
    }

    /// Keeps where it is painted.
    pub(super) fn measured(&self) -> gpui::Canvas<()> {
        let (size, part, inside) = (self.size.clone(), self.part.clone(), self.inside.is_some());
        canvas(
            move |bounds, window, _| {
                let seen = window.content_mask().bounds.intersect(&bounds);
                let (before, now) = (part.get(), (f32::from(seen.top() - bounds.top()), f32::from(seen.size.height)));
                // What is drawn outside the view covers the smaller moves.
                let moved = inside && ((before.0 - now.0).abs() > SPARE / 2. || (before.1 - now.1).abs() > SPARE / 2.);
                if moved {
                    part.set(now);
                }
                if size.replace(bounds.size) != bounds.size || moved {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    /// The last column takes what is left.
    pub(super) fn widths(&self) -> Vec<f32> {
        let mut widths: Vec<f32> = self.table.iter().flat_map(|table| &table.columns).map(|column| column.width).collect();
        let free = f32::from(self.size.get().width) - BAR - widths.iter().sum::<f32>();
        if let Some(last) = widths.last_mut() {
            *last += free.max(0.);
        }
        widths
    }
}

/// A part of what a cell shows.
pub(super) enum Piece {
    Text(String, FontWeight),
    Link(String, LinkTarget),
    /// The file of the row.
    Open(String),
    Tag(String),
    /// An item of a list that is written in the note, and whether it is a tag.
    Item(String, bool),
    Check(Option<bool>),
    Date(String),
    Source(String),
    Failure(String),
}

struct Look {
    pieces: Vec<Piece>,
    right: bool,
    /// Not a property that this file could have.
    locked: bool,
}

type Measure<'a> = dyn Fn(&str, f32, FontWeight) -> f32 + 'a;

impl Piece {
    fn width(&self, letter: f32, measure: &Measure) -> f32 {
        let text = |text: &str| measure(text, letter, FontWeight::NORMAL);
        match self {
            Self::Text(shown, weight) => measure(shown, letter, *weight) + 1.,
            Self::Link(shown, LinkTarget::Url(_)) => text(shown) + 0.9 * letter,
            Self::Link(shown, _) | Self::Open(shown) | Self::Source(shown) => text(shown),
            Self::Tag(tag) => measure(tag, 0.875 * letter, FontWeight::NORMAL) + 2. * 7.465,
            Self::Item(shown, true) => text(shown) + 30.6,
            Self::Item(shown, false) => text(shown) + 18.,
            Self::Check(_) => 16.,
            // With the button at its end.
            Self::Date(shown) => text(shown) + 2. * SLASH * 2. + 16. + 26.,
            Self::Failure(shown) => measure(shown, 12., FontWeight::NORMAL) + 18.,
        }
    }
}

/// The name of a column when the base gives it none.
pub(super) fn plain_name(column: &str) -> String {
    let shown = match column {
        "file.name" => "nombre",
        "file.basename" => "nombre de archivo base",
        "file.fullname" => "nombre de archivo completo",
        "file.backlinks" => "enlaces de retorno del archivo",
        "file.embeds" => "adjuntos del archivo",
        "file.path" => "ruta",
        "file.folder" => "carpeta",
        "file.ext" => "extensión",
        "file.size" => "tamaño de archivo",
        "file.ctime" => "creado",
        "file.mtime" => "modificado",
        "file.links" => "enlaces de archivo",
        "file.tags" => "etiquetas del archivo",
        _ => column.split_once('.').filter(|(kind, _)| ["file", "formula", "note"].contains(kind)).map_or(column, |(_, name)| name),
    };
    shown.to_owned()
}

pub(super) fn view_icon(view: &View) -> ObsidianIcon {
    match view.kind.as_str() {
        "cards" => ObsidianIcon::LayoutGrid,
        "list" => ObsidianIcon::List,
        _ => ObsidianIcon::Table,
    }
}

/// The property of the note that a column shows.
pub(super) fn note_property(column: &str) -> Option<&str> {
    match column.split_once('.') {
        Some(("file" | "formula", _)) => None,
        Some(("note", name)) => Some(name),
        _ => Some(column),
    }
}

/// What a value looks like where it cannot be edited.
pub(super) fn shown(value: &Value) -> Vec<Piece> {
    let link = |target: &str, alias: &Option<String>| {
        Piece::Link(alias.clone().unwrap_or_else(|| target.rsplit('/').next().unwrap_or(target).trim_end_matches(".md").to_owned()), LinkTarget::Note(target.to_owned()))
    };
    let day = |date: &chrono::NaiveDateTime, time: bool| date.format(if time { "%d/%m/%Y %H:%M" } else { "%d/%m/%Y" }).to_string();
    vec![match value {
        Value::Null => return Vec::new(),
        Value::Bool(on) => Piece::Check(Some(*on)),
        Value::Date(date, time) => Piece::Text(day(date, *time), FontWeight::NORMAL),
        Value::Tag(tag) => Piece::Tag(tag.clone()),
        Value::Link(target, alias) => link(target, alias),
        Value::Url(url, alias) => Piece::Link(alias.clone().unwrap_or_else(|| url.clone()), LinkTarget::Url(url.clone())),
        Value::File(_, place) => link(place, &None),
        Value::List(values) => return values.iter().flat_map(shown).collect(),
        // shortcut: only its text, the reading view can draw it when a base needs it.
        Value::Html(html) => Piece::Text(html.split('<').map(|part| part.split_once('>').map_or(part, |(_, text)| text)).collect(), FontWeight::NORMAL),
        value => Piece::Text(value.text(), FontWeight::NORMAL),
    }]
}

fn count_text(count: usize) -> String {
    format!("{count} resultado{}", if count == 1 { "" } else { "s" })
}

/// Lowercase and without the accents of our languages.
fn plain(text: &str) -> String {
    let bare = |c: char| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        c => c,
    };
    text.to_lowercase().chars().map(bare).collect()
}

impl AppShell {
    fn base_look(&self, open: &OpenBase, column: &str, file: &Path) -> Look {
        let scope = open.base.scope(&open.index, &open.path, file, open.now);
        let Some(name) = note_property(column) else {
            if column == "file.name" {
                let name = scope.field(scope.file_value(file), "name").unwrap_or_default().text();
                return Look { pieces: vec![Piece::Open(name)], right: false, locked: false };
            }
            let answer: Answer = open.base.cell(&scope, column);
            return match answer {
                Ok(value) => Look { right: matches!(value, Value::Number(_)), pieces: shown(&value), locked: false },
                Err(error) => Look { pieces: vec![Piece::Failure(error.replace("  ", " "))], right: false, locked: false },
            };
        };
        let mut look = Look { pieces: Vec::new(), right: false, locked: !rustdian_core::is_markdown_file(file) };
        if look.locked {
            return look;
        }
        let known = open.index.properties_of(file).iter().find(|property| property.key.eq_ignore_ascii_case(name)).cloned();
        let property = known.unwrap_or_else(|| Property { key: name.to_owned(), value: PropertyValue::Null });
        let kind = self.property_kind(&property);
        let texts = |value: &PropertyValue| match value {
            PropertyValue::Sequence(values) => values.iter().map(|value| Value::of_property("", value).text()).collect(),
            value => vec![Value::of_property("", value).text()],
        };
        look.right = kind == PropertyKind::Number;
        look.pieces = match (kind, &property.value) {
            (PropertyKind::Check, value) => vec![Piece::Check(value.as_bool())],
            (_, PropertyValue::Null) => Vec::new(),
            (PropertyKind::Date | PropertyKind::DateTime, value) => {
                let time = kind == PropertyKind::DateTime;
                match Value::of_property("", value) {
                    Value::Date(date, _) => vec![Piece::Date(date.format(if time { "%d/%m/%Y, %H:%M" } else { "%d/%m/%Y" }).to_string())],
                    value => vec![Piece::Text(value.text(), FontWeight::NORMAL)],
                }
            }
            (PropertyKind::Tags, value) => texts(value).into_iter().map(|tag| Piece::Item(tag.trim_start_matches('#').to_owned(), true)).collect(),
            (PropertyKind::List, value) => texts(value).into_iter().map(|item| Piece::Item(item, false)).collect(),
            (PropertyKind::Yaml, value) => vec![Piece::Source(serde_json::to_string(value).unwrap_or_default())],
            (_, value) => match Value::of_property("", value) {
                value @ (Value::Link(..) | Value::Url(..)) => shown(&value),
                // A date in a text is that text.
                _ => vec![Piece::Text(value.as_str().map_or_else(|| Value::of_property("", value).text(), str::to_owned), FontWeight::NORMAL)],
            },
        };
        look
    }

    fn lay_base_out(&self, open: &OpenBase, measure: &Measure) -> Result<Table, String> {
        let view: &View = &open.base.views[open.view];
        let groups = open.base.run(view, &open.index, &open.path, open.now)?;
        let name = |id: &str| {
            let given = open.base.names.iter().find(|(known, _)| same_property(known, id));
            given.map_or_else(|| plain_name(id), |(_, name)| name.clone())
        };
        let tall = open.base.raw.get("views").and_then(|views| views.get(open.view)?.get("rowHeight")).and_then(PropertyValue::as_str);
        let row = ROW * match tall { Some("medium") => 2., Some("tall") => 4., Some("extra") => 8., _ => 1. };
        let mut table = Table { row, ..Table::default() };
        let order = open.columns();
        // Every word has to be in some column, with accents or without.
        let words: Vec<String> = open.search.iter().flat_map(|field| field.text().split_whitespace()).map(plain).collect();
        let found = |file: &Path| words.is_empty() || {
            let text: Vec<String> = order.iter().map(|column| plain(&self.searched_text(open, file, column))).collect();
            words.iter().all(|word| text.iter().any(|text| text.contains(word)))
        };
        let summaries: Vec<Option<String>> = order.iter().map(|column| open.summary_of(column)).collect();
        let summed = summaries.iter().any(Option::is_some);
        let sums = |files: &[PathBuf]| -> Vec<Said> {
            let said = |(name, column): (&Option<String>, &String)| name.clone().map(|name| {
                let text = summary(&name, &open.column_values(files.iter(), column));
                (name, text)
            });
            summaries.iter().zip(&order).map(said).collect()
        };
        let mut y = 0.;
        for mut group in groups {
            table.whole += group.files.len();
            group.files.retain(|file| found(file));
            if group.files.is_empty() {
                continue;
            }
            if let (Some(key), Some((property, _))) = (&group.key, &view.group) {
                y += if table.lines.is_empty() { 0. } else { GAP };
                let key = if key.is_empty() { "Ninguno".to_owned() } else { key.text() };
                table.lines.push((y, Line::Head(name(property), key)));
                y += ROW;
                if summed {
                    table.lines.push((y, Line::Sums(sums(&group.files))));
                    y += ROW;
                }
            }
            for file in group.files {
                table.lines.push((y, Line::File(file)));
                table.files += 1;
                y += row;
            }
        }
        table.height = y;
        if summed {
            let files: Vec<PathBuf> = table.files().cloned().collect();
            table.sums = sums(&files);
        }
        table.columns = order.into_iter().map(|id| {
            let icon = match id.split_once('.') {
                Some(("file", _)) => ObsidianIcon::Info,
                Some(("formula", _)) => ObsidianIcon::SquareFunction,
                _ => self.property_icon(note_property(&id).unwrap_or(&id)),
            };
            let name = name(&id);
            let chosen = view.widths.iter().find(|(known, _)| same_property(known, &id)).map(|(_, width)| *width);
            let width = chosen.unwrap_or_else(|| {
                let sorted = view.sort.iter().any(|(known, _)| same_property(known, &id));
                let head = measure(&name, open.letter(), FontWeight::NORMAL) + if sorted { 54. } else { 34. };
                // As the original, by what is in sight when it opens.
                let files = table.lines.iter().filter_map(|(_, line)| if let Line::File(file) = line { Some(file) } else { None });
                let cells = files.take(50).map(|file| {
                    let look = self.base_look(open, &id, file);
                    let gaps = 4. * look.pieces.len().saturating_sub(1) as f32;
                    look.pieces.iter().map(|piece| piece.width(open.letter(), measure)).sum::<f32>() + gaps + 16.
                });
                (cells.fold(head, f32::max) + 0.4).ceil().clamp(40., 300.)
            });
            Column { id, name, icon, width }
        }).collect();
        Ok(table)
    }

    /// Opens, reads again and forgets the bases of the tabs.
    pub(in crate::shell) fn sync_bases(&mut self, window: &Window, cx: &mut Context<Self>) {
        let is_open = |tab: &&crate::workspace_state::TabItem| tab.kind == TabKind::Attachment;
        let tabs = self.layout.tabs().into_iter().filter(is_open);
        let tabs: Vec<(usize, PathBuf)> = tabs.filter_map(|tab| Some((tab.id, tab.file_path.clone().filter(|path| is_base(path))?))).collect();
        self.bases.retain(|id, open| open.inside.as_ref().map_or_else(|| tabs.iter().any(|(tab, path)| tab == id && *path == open.path), |inside| !inside.is_gone()));
        self.base_keys.retain(|_, id| self.bases.contains_key(id));
        for (id, path) in tabs {
            if !self.bases.get(&id).is_some_and(|open| Arc::ptr_eq(&open.index, &self.knowledge.index)) {
                self.load_base(id, Home::File(path.clone()), path, None, window, cx);
            }
        }
    }

    pub(super) fn load_base(&mut self, id: usize, home: Home, path: PathBuf, inside: Option<Inside>, window: &Window, cx: &mut Context<Self>) {
        let before = self.bases.remove(&id);
        let (base, error) = match home.read().and_then(|text| Base::read(&text)) {
            Ok(base) => (base, None),
            Err(error) => (Base::read("").expect("an empty base is one"), Some(error)),
        };
        let view = before.as_ref().map_or(0, |open| open.view).min(base.views.len() - 1);
        let open = OpenBase {
            home,
            path,
            inside,
            part: before.as_ref().map_or_else(Rc::default, |open| open.part.clone()),
            index: self.knowledge.index.clone(),
            base,
            view,
            now: chrono::Local::now().naive_local(),
            table: error.map_or(Ok(Table::default()), Err),
            scroll: before.as_ref().map_or_else(ScrollHandle::new, |open| open.scroll.clone()),
            size: before.as_ref().map_or_else(Rc::default, |open| open.size.clone()),
            searching: before.as_ref().is_some_and(|open| open.searching),
            held: None,
            search: before.as_ref().and_then(|open| open.search.clone()),
            cell: before.and_then(|open| open.cell),
        };
        self.bases.insert(id, open);
        if self.bases[&id].table.is_ok() {
            self.refresh_base(id, window, cx);
        }
    }

    pub(super) fn refresh_base(&mut self, id: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(open) = self.bases.get(&id) else { return };
        let family = cx.global::<AppTheme>().typography.font_interface.clone();
        let measure = |text: &str, size: f32, weight: FontWeight| {
            let text = SharedString::from(text.replace('\n', " "));
            let run = TextRun { len: text.len(), font: gpui::Font { weight, ..font(family.clone()) }, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().shape_line(text, px(size), &[run], None).width)
        };
        let table = self.lay_base_out(open, &measure);
        self.bases.get_mut(&id).expect("it is open").table = table;
        cx.notify();
    }

    pub(in crate::shell) fn render_base(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let whole = div().id(("base", id)).flex().flex_col().w_full().bg(theme.colors.background_primary);
        let Some(open) = self.bases.get(&id) else { return whole.into_any_element() };
        let whole = whole.when(open.inside.is_none(), |el| el.flex_1().min_h_0());
        let whole = whole.child(self.render_base_bar(id, open, theme, cx));
        let whole = whole.children(self.render_base_search(id, open, theme, cx));
        match &open.table {
            Ok(table) => match open.base.views[open.view].kind.as_str() {
                "cards" => whole.child(self.render_base_cards(id, open, table, theme, cx)).into_any_element(),
                "list" => whole.child(self.render_base_list(id, open, table, theme, cx)).into_any_element(),
                _ => whole.child(self.render_base_table(id, open, table, theme, cx)).into_any_element(),
            },
            Err(error) => {
                let text = div().p(px(16.)).text_size(px(LABEL)).text_color(theme.colors.text_muted).child(error.clone());
                whole.child(text).into_any_element()
            }
        }
    }

    fn render_base_bar(&self, id: usize, open: &OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let view = &open.base.views[open.view];
        // Only the name of the view and the count give way.
        let button = |icon: Option<ObsidianIcon>, label: String, color: Hsla, shrinks: bool| {
            let icon = icon.map(|icon| div().flex_none().mr(px(4.)).child(obsidian_icon(icon, px(16.), color)));
            div().flex().map(|el| if shrinks { el.flex_shrink().min_w_0() } else { el.flex_none() }).items_center().m(px(2.)).p(px(4.)).h(px(24.9)).rounded(theme.radius.s).text_size(px(LABEL)).line_height(px(16.9)).text_color(color).children(icon).child(fitted(label).mr(px(2.)))
        };
        let hover = colors.background_modifier_hover;
        // Each one opens its panel under it.
        let opens = |el: gpui::Div, key: &'static str, page: Page, cx: &mut Context<Self>| {
            let place = Rc::new(Cell::new(Bounds::default()));
            let drawn = place.clone();
            let lit = self.base_panel_shows(id, &page);
            el.id((key, id))
                .relative()
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .when(lit, |el| el.bg(hover))
                .child(canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |shell, _, window, cx| shell.open_base_panel(id, page.clone(), place.get(), window, cx)))
        };
        let views = button(Some(view_icon(view)), view.name.clone(), colors.text_normal, true)
            .child(div().flex_none().ml(px(4.)).child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(14.), colors.text_muted)));
        let views = opens(views, "base-views", Page::Views, cx);
        let count = open.table.as_ref().map_or(0, |table| table.whole);
        let count = button(None, count_text(count), colors.text_muted, true).text_size(px(12.));
        let count = opens(count, "base-results", Page::Results, cx);
        // What is in use has the color of the accent.
        let tool = |icon, label: &str, used: bool| button(Some(icon), label.to_owned(), if used { colors.text_accent } else { colors.text_muted }, false);
        let sort = opens(tool(ObsidianIcon::ArrowUpDown, "Ordenar", !view.sort.is_empty()), "base-sort", Page::Sort, cx);
        let group = opens(tool(ObsidianIcon::GroupRows, "Grupo", view.group.is_some()), "base-group", Page::Group, cx);
        let filter = opens(tool(ObsidianIcon::ListFilter, "Filtrar", view.is_filtered()), "base-filter", Page::Filter, cx);
        let properties = opens(tool(ObsidianIcon::List, "Propiedades", false), "base-properties", Page::Properties, cx);
        let search = tool(ObsidianIcon::Search, "Buscar", open.search.is_some())
            .id(("base-search", id))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .when(open.search.is_some(), |el| el.bg(colors.color_accent.opacity(0.1)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |shell, _, window, cx| shell.search_base(id, window, cx)));
        let place = Rc::new(Cell::new(Bounds::default()));
        let drawn = place.clone();
        let new = tool(ObsidianIcon::Plus, "Nuevo", false)
            .id(("base-new", id))
            .relative()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |shell, _, window, cx| shell.new_in_base(id, place.get(), window, cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(40.))
            .w_full()
            .map(|el| match &open.inside {
                Some(inside) => el.pr(px(if inside.button { 30. } else { 0. })),
                None => el.pl(px(6.)).pr(px(5.)).border_b_1(),
            })
            .overflow_hidden()
            .whitespace_nowrap()
            .border_color(colors.background_modifier_border)
            .child(views)
            .child(div().flex().min_w_0().ml(px(2.)).child(count))
            .child(div().flex_1())
            .child(sort)
            .child(group)
            .child(filter)
            .child(properties)
            .child(search)
            .child(new)
            .into_any_element()
    }

    /// What the search looks at: what a cell shows.
    fn searched_text(&self, open: &OpenBase, file: &Path, column: &str) -> String {
        let text = |piece: &Piece| match piece {
            Piece::Text(text, _) | Piece::Link(text, _) | Piece::Open(text) | Piece::Tag(text) | Piece::Item(text, _) | Piece::Date(text) | Piece::Source(text) => text.clone(),
            Piece::Check(_) | Piece::Failure(_) => String::new(),
        };
        self.base_look(open, column, file).pieces.iter().map(text).collect::<Vec<_>>().join(" ")
    }

    fn render_base_search(&self, id: usize, open: &OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = open.search.as_ref()?;
        let colors = &theme.colors;
        let shell = cx.entity();
        let text = FieldText {
            id: ("base-search-field", id).into(),
            field: field.clone(),
            placeholder: "Buscar".into(),
            focused: open.searching,
            caret_visible: self.caret_visible,
            placeholder_color: colors.text_faint,
            caret_color: colors.caret_color,
            selection_color: colors.selection_background,
            on_press: Rc::new(move |at, extend, clicks, window, cx| {
                shell.update(cx, |shell, cx| {
                    window.focus(&shell.focus_handle);
                    shell.finish_property_edit(cx);
                    let Some(open) = shell.bases.get_mut(&id) else { return };
                    (open.searching, open.cell) = (true, None);
                    if let Some(field) = &mut open.search {
                        field.press(at, extend, clicks);
                    }
                    shell.reset_caret_blink(cx);
                    cx.notify();
                })
            }),
        };
        let (found, whole) = open.table.as_ref().map_or((0, 0), |table| (table.files, table.whole));
        let count = if found < whole { count_text(found) } else { count_text(whole) };
        let close = div().id(("base-search-close", id)).ml(px(8.)).cursor_pointer().child(obsidian_icon(ObsidianIcon::X, px(14.), colors.text_muted)).on_click(cx.listener(move |shell, _, window, cx| shell.search_base(id, window, cx)));
        let bar = div().flex().flex_none().items_center().h(px(39.)).w_full().px(px(16.)).gap(px(6.)).border_b_1().border_color(colors.background_modifier_border).text_size(px(LABEL)).line_height(px(16.9)).text_color(colors.text_normal);
        Some(
            bar.child(obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted))
                .child(div().flex_1().min_w_0().overflow_hidden().child(text))
                .child(div().text_size(px(12.)).text_color(colors.text_muted).child(count))
                .child(close)
                .into_any_element(),
        )
    }

    /// The cells of a row of summaries. The ones without any say so under the pointer.
    #[allow(clippy::too_many_arguments)]
    fn render_sums(&self, id: usize, row: usize, sums: &[Said], table: &Table, columns: &[(&Column, f32, f32)], theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let colors = &theme.colors;
        let cells = columns.iter().map(|(column, x, width)| {
            let said = table.columns.iter().position(|known| known.id == column.id).and_then(|at| sums.get(at)?.clone());
            let column_id = column.id.clone();
            let place = Rc::new(Cell::new(Bounds::default()));
            let drawn = place.clone();
            let name = SharedString::from(format!("base-sum-{row}-{}", column.id));
            let cell = div().id(name.clone()).group(name.clone()).absolute().left(px(*x)).top_0().w(px(*width)).h_full().flex().items_center().justify_end().gap(px(6.)).pl(px(2.)).pr(px(8.)).overflow_hidden().whitespace_nowrap().text_color(colors.text_muted)
                .when(row > 0, |el| el.border_r_1().border_color(colors.background_modifier_border))
                .cursor_pointer()
                .child(canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |shell, _, window, cx| shell.open_base_panel(id, Page::Summary(column_id.clone()), place.get(), window, cx)));
            match said {
                Some((name, text)) => cell
                    .child(fitted(name).text_size(px(11.375)))
                    .child(div().flex_none().text_size(px(LABEL)).child(text.unwrap_or_else(|| "Sin valor".into()))),
                None => cell.child(div().invisible().group_hover(name, |el| el.visible()).text_size(px(12.)).child("Resumen")),
            }
            .into_any_element()
        });
        cells.collect()
    }

    /// The menu of a head, and the clicks on it.
    fn show_head_menu(&mut self, id: usize, column: String, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(open) = self.bases.get(&id) else { return };
        let view = &open.base.views[open.view];
        let way = view.sort.iter().find(|(known, _)| same_property(known, &column)).map(|(_, down)| *down);
        let button = self.head_place(open, position);
        let sorts = |label: &'static str, icon, down: Option<bool>| {
            let column = column.clone();
            MenuItem::new(label, Some(icon), move |shell: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                let Some(open) = shell.bases.get(&id) else { return };
                let mut sort = open.base.views[open.view].sort.clone();
                sort.retain(|(known, _)| !same_property(known, &column));
                if let Some(down) = down {
                    sort.insert(0, (column.clone(), down));
                }
                shell.change_view(id, window, cx, |view| edit::set_sort(view, &sort));
            })
        };
        let (hidden, grouped, edited, summed) = (column.clone(), column.clone(), column.clone(), column.clone());
        let mut items = vec![
            Some(MenuItem::new("Ocultar columna", Some(ObsidianIcon::EyeOff), move |shell, window, cx| shell.hide_column(id, &hidden, window, cx))),
            Some(MenuItem::new("Resumir...", Some(ObsidianIcon::Calculator), move |shell, window, cx| shell.open_base_panel(id, Page::Summary(summed.clone()), button, window, cx))),
            Some(MenuItem::new("Agrupar por esta propiedad", Some(ObsidianIcon::CreateGroup), move |shell, window, cx| {
                shell.change_view(id, window, cx, |view| edit::put(view, "groupBy", Some(edit::way(&grouped, false))));
            })),
            None,
            Some(sorts("Ordenar A → Z", ObsidianIcon::ArrowDownWideNarrow, Some(false)).checked(way == Some(false))),
            Some(sorts("Ordenar Z → A", ObsidianIcon::ArrowUpNarrowWide, Some(true)).checked(way == Some(true))),
        ];
        items.extend(way.map(|_| Some(sorts("Limpiar orden", ObsidianIcon::Eraser, None).danger())));
        items.push(None);
        items.push(Some(MenuItem::new("Editar propiedad...", Some(ObsidianIcon::EditThree), move |shell, window, cx| {
            shell.open_base_panel(id, Page::Properties, button, window, cx);
            shell.go_to_page(Page::Property(edited.clone()), cx);
        })));
        if let Some(name) = note_property(&column) {
            let kind = self.property_kind(&Property { key: name.to_owned(), value: PropertyValue::Null });
            let types = self.type_items(name, kind, Self::save_property_type);
            items.extend([None, Some(MenuItem::new("Tipo de propiedad", Some(ObsidianIcon::Info), |_, _, _| {}).submenu(types))]);
        }
        self.show_menu(position, items, cx);
    }

    fn head_place(&self, open: &OpenBase, position: Point<Pixels>) -> Bounds<Pixels> {
        Bounds::new(position, gpui::size(px(0.), px(0.))).intersect(&Bounds::new(position, open.size.get()))
    }

    fn head_moved(&mut self, id: usize, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.bases.get_mut(&id) else { return };
        let Some(held) = &mut open.held else { return };
        if !event.dragging() {
            return self.head_released(id, window, cx);
        }
        held.moved = event.position.x - held.from;
        if held.resizes && let Ok(table) = &mut open.table {
            table.columns[held.column].width = (held.width + f32::from(held.moved)).clamp(40., 2000.);
        }
        cx.notify();
    }

    /// Where a head that is moved would go: before which column.
    fn head_goal(open: &OpenBase) -> Option<(usize, f32)> {
        let held = open.held.as_ref().filter(|held| !held.resizes && held.moved.abs() > px(5.))?;
        let widths = open.widths();
        let middle = widths[..held.column].iter().sum::<f32>() + widths[held.column] / 2. + f32::from(held.moved);
        let mut x = 0.;
        for (at, width) in widths.iter().enumerate() {
            if middle < x + width / 2. {
                return Some((at, x));
            }
            x += width;
        }
        Some((widths.len(), x))
    }

    fn head_released(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.bases.get_mut(&id) else { return };
        let goal = Self::head_goal(open).map(|(goal, _)| goal);
        let Some(held) = open.held.take() else { return };
        cx.notify();
        let Ok(table) = &open.table else { return };
        let column = &table.columns[held.column];
        if held.resizes {
            let (name, width) = (if column.id.contains('.') { column.id.clone() } else { format!("note.{}", column.id) }, column.width.round() as i64);
            if held.moved != px(0.) {
                self.change_view(id, window, cx, |view| {
                    let sizes = edit::inside(view, "columnSize");
                    let known = sizes.keys().filter_map(PropertyValue::as_str).find(|known| same_property(known, &name)).map(str::to_owned);
                    edit::put(sizes, &known.unwrap_or(name), Some(width.into()));
                });
            }
        } else if let Some(goal) = goal {
            let mut order = open.columns();
            let moved = order.remove(held.column);
            order.insert(goal - usize::from(goal > held.column), moved);
            self.change_view(id, window, cx, |view| edit::set_order(view, &order));
        } else {
            let (name, mut sort) = (column.id.clone(), open.base.views[open.view].sort.clone());
            edit::turn_sort(&mut sort, &name);
            self.change_view(id, window, cx, |view| edit::set_sort(view, &sort));
        }
    }

    fn render_base_table(&self, id: usize, open: &OpenBase, table: &Table, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let line = colors.background_modifier_border;
        let area = open.size.get();
        let widths = open.widths();
        let total: f32 = widths.iter().sum();
        let offset = open.scroll.offset();
        let (left, top) = (-f32::from(offset.x), -f32::from(offset.y));
        let (first, last) = open.sight();
        let starts = widths.iter().scan(0., |x, width| Some(std::mem::replace(x, *x + width)));
        let columns: Vec<(&Column, f32, f32)> = table.columns.iter().zip(starts).zip(&widths).map(|((column, x), width)| (column, x, *width))
            .filter(|(_, x, width)| x + width > left - 100. && *x < left + f32::from(area.width) + 100.).collect();
        let square = |x: f32, width: f32| div().absolute().top_0().left(px(x)).w(px(width)).h_full().pt(px(if open.inside.is_some() { 2. } else { 0.5 })).overflow_hidden().whitespace_nowrap()
            .when(x + width < total - 0.5, |el| el.child(div().absolute().top_0().right_0().w(px(1.)).h_full().bg(line)));
        let hover = colors.background_modifier_hover;
        let sort = &open.base.views[open.view].sort;
        let heads: Vec<_> = columns.iter().map(|(column, x, width)| {
            let at = table.columns.iter().position(|known| known.id == column.id).expect("it is one of them");
            let way = sort.iter().find(|(known, _)| same_property(known, &column.id)).map(|(_, down)| if *down { ObsidianIcon::ChevronDown } else { ObsidianIcon::ChevronUp });
            let hold = |resizes: bool, width: f32| cx.listener(move |shell: &mut Self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                cx.stop_propagation();
                shell.close_base_panel(window, cx);
                shell.finish_property_edit(cx);
                shell.close_all_popups();
                if let Some(open) = shell.bases.get_mut(&id) {
                    open.cell = None;
                    open.held = Some(Held { column: at, from: event.position.x, width, resizes, moved: px(0.) });
                }
                cx.notify();
            });
            let menu = column.id.clone();
            square(*x, *width).id(("base-head", at)).flex().items_center().px(px(8.)).gap(px(4.)).text_color(colors.text_muted)
                .hover(move |el| el.bg(hover))
                .child(obsidian_icon(column.icon, px(14.), colors.text_muted).flex_none())
                .child(fitted(column.name.clone()).flex_1())
                .children(way.map(|icon| obsidian_icon(icon, px(16.), colors.text_muted).flex_none()))
                .on_mouse_down(MouseButton::Left, hold(false, *width))
                .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.show_head_menu(id, menu.clone(), event.position, cx);
                }))
                .child(div().absolute().top_0().right_0().w(px(6.)).h_full().cursor_col_resize().on_mouse_down(MouseButton::Left, hold(true, *width)))
        }).collect();
        let goal = Self::head_goal(open).map(|(_, x)| div().absolute().top_0().left(px(x - 1.)).w(px(2.)).h_full().bg(colors.interactive_accent));
        let head = div().absolute().top_0().left(px(-left)).w(px(total)).h(px(ROW)).border_b_1().border_color(line).children(heads).children(goal);
        let from = table.lines.partition_point(|(y, _)| *y + table.row.max(ROW) < first - SPARE);
        let seen = table.lines[from..].iter().take_while(|(y, _)| *y < last + SPARE);
        let rows: Vec<_> = seen.enumerate().map(|(at, (y, row))| {
            let bar = div().absolute().left_0().w(px(total)).border_b_1().border_color(line);
            match row {
                Line::Head(property, key) => {
                    let gap = if *y > 0. { GAP } else { 0. };
                    bar.top(px(ROW + y - gap)).h(px(ROW + gap)).pt(px(gap + 1.)).pl(px(8.)).flex().items_center().gap(px(4.)).bg(colors.background_primary_alt)
                        .child(div().mt(px(2.)).text_size(px(12.)).text_color(colors.text_muted).child(property.clone()))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(key.clone()))
                }
                Line::Sums(sums) => bar.top(px(ROW + y)).h(px(ROW)).bg(colors.background_primary_alt).children(self.render_sums(id, from + at + 1, sums, table, &columns, theme, cx)),
                Line::File(file) => bar.top(px(ROW + y)).h(px(table.row)).children(columns.iter().enumerate().map(|(place, (column, x, width))| {
                    let look = self.base_look(open, &column.id, file);
                    let pieces = look.pieces.iter().enumerate().map(|(piece, look)| self.render_base_piece((from + at) * 10_000 + place * 100 + piece, look, open.letter(), file, theme, cx)).collect::<Vec<_>>();
                    let centred = matches!(look.pieces[..], [Piece::Check(_)]) && note_property(&column.id).is_some();
                    let dated = matches!(look.pieces[..], [Piece::Date(_)]);
                    let (chosen, name) = (file.clone(), column.id.clone());
                    let press = cx.listener(move |shell: &mut Self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        shell.close_base_panel(window, cx);
                        if centred && !shell.editing_property() {
                            shell.turn_cell(id, chosen.clone(), name.clone(), window, cx);
                        } else {
                            shell.choose_cell(id, chosen.clone(), name.clone(), true, window, cx);
                        }
                    });
                    let whole_row = table.row <= ROW;
                    square(*x, *width).flex().px(px(if dated { 7. } else { 8. })).gap(px(4.))
                        .map(|el| if whole_row { el.items_center() } else { el.items_start().flex_wrap().content_start().py(px(6.5)) })
                        .on_mouse_down(MouseButton::Left, press)
                        .when(look.locked, |el| el.bg(colors.background_primary_alt))
                        .when(look.right, |el| el.justify_end())
                        .when(centred, |el| el.justify_center())
                        .children(pieces)
                })),
            }
        }).collect();
        let cell = self.render_cell(open, id, theme, cx);
        let foot = if table.sums.is_empty() { 0. } else { ROW };
        // The bars stand beside the rows.
        let low = if total > f32::from(area.width) { BAR } else { 0. };
        let side = if open.inside.is_none() && ROW + table.height + foot + 1. > f32::from(area.height) - low { BAR } else { 0. };
        // Under the last row, or at the bottom of the view while there is more.
        let foot_top = (table.height + ROW).min(top + f32::from(area.height) - low - foot).max(ROW);
        let sums = (foot > 0.).then(|| {
            div().absolute().left_0().top(px(foot_top)).w(px(total)).h(px(ROW)).border_t_1().border_color(line).bg(colors.background_primary).children(self.render_sums(id, 0, &table.sums, table, &columns, theme, cx))
        });
        // One in a note fits whole, so the wheel moves the note.
        let spare = if open.inside.is_some() { 0. } else { 1. };
        let rows = div().relative().w(px(total)).h(px(ROW + table.height + foot + spare)).children(rows).children(cell).children(sums);
        div()
            .relative()
            .map(|el| match open.inside {
                // As tall as it needs, with a line around it.
                Some(_) => el.flex_none().h(px(ROW + table.height + foot + 2. + low)).border_1().border_color(line),
                None => el.flex_1().min_h_0(),
            })
            .w_full()
            .overflow_hidden()
            .text_size(px(open.letter()))
            .line_height(px(1.3 * open.letter()))
            .text_color(colors.text_normal)
            .on_mouse_move(cx.listener(move |shell, event, window, cx| shell.head_moved(id, event, window, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(move |shell, _, window, cx| shell.head_released(id, window, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, window, cx| {
                window.focus(&shell.focus_handle);
                shell.finish_property_edit(cx);
                if let Some(open) = shell.bases.get_mut(&id) {
                    (open.cell, open.searching) = (None, false);
                }
                cx.notify();
            }))
            .child(open.measured())
            .child(div().id(("base-rows", id)).absolute().top_0().left_0().right(px(side)).bottom(px(low)).overflow_scroll().track_scroll(&open.scroll).child(rows))
            .child(div().absolute().top_0().left_0().w_full().h(px(ROW)).overflow_hidden().bg(colors.background_primary).child(head))
            .children(bars_beside(("base-bars", id), &open.scroll, theme))
            .into_any_element()
    }

    pub(super) fn render_base_piece(&self, id: usize, piece: &Piece, letter: f32, file: &Path, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let source = file.to_path_buf();
        let link = |label: &str| {
            div().id(("base-link", id)).flex_none().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).cursor(CursorStyle::PointingHand).text_color(colors.text_accent).underline().hover(|style| style.text_color(colors.text_accent_hover)).child(label.to_owned())
        };
        match piece {
            Piece::Text(text, weight) => div().flex_none().font_weight(*weight).child(text.replace('\n', " ")).into_any_element(),
            Piece::Open(name) => {
                let open = cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| shell.explorer_open_file(source.clone(), event.modifiers().secondary(), cx));
                link(name).on_click(open).into_any_element()
            }
            Piece::Link(name, target) => {
                let away = matches!(target, LinkTarget::Url(_));
                let missing = matches!(target, LinkTarget::Note(target) if self.knowledge.index.resolve_from(file, target).is_none());
                let target = target.clone();
                link(name)
                    .when(missing, |el| el.opacity(0.7))
                    .flex()
                    .items_center()
                    .on_click(cx.listener(move |shell, _, _, cx| shell.follow_link(Some(&source), &target, cx)))
                    .children(away.then(|| obsidian_icon(ObsidianIcon::ExternalLink, px(letter * 0.8), colors.text_accent)))
                    .into_any_element()
            }
            Piece::Tag(tag) | Piece::Item(tag, true) => {
                let small = matches!(piece, Piece::Tag(_));
                let target = LinkTarget::Tag(tag.clone());
                div()
                    .id(("base-link", id))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex_none()
                    .px(px(if small { 7.465 } else { 8.53 }))
                    .h(px(if small { 19.7 } else { 20.6 }))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(colors.color_accent.opacity(0.1))
                    .text_size(px(if small { 0.875 * letter } else { letter }))
                    .text_color(colors.text_accent)
                    .cursor(CursorStyle::PointingHand)
                    .child(tag.clone())
                    .when(!small, |el| el.pr(px(6.)).gap(px(2.)).child(obsidian_icon(ObsidianIcon::X, px(14.), colors.text_accent)))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.follow_link(None, &target, cx)))
                    .into_any_element()
            }
            Piece::Item(item, false) => div().flex_none().flex().items_center().gap(px(2.)).child(item.clone()).child(obsidian_icon(ObsidianIcon::X, px(14.), colors.text_faint)).into_any_element(),
            Piece::Check(on) => check_box(*on == Some(true), px(16.), theme).when(on.is_none(), |el| el.child(div().w(px(8.)).h(px(2.)).rounded(px(1.)).bg(colors.text_normal))).into_any_element(),
            Piece::Date(date) => {
                let parts = date.split('/').enumerate().flat_map(|(at, part)| {
                    let slash = (at > 0).then(|| div().px(px(SLASH)).text_color(colors.text_faint).child("/"));
                    slash.into_iter().chain([div().child(part.to_owned())])
                });
                div().flex_none().flex().items_center().child(div().mr(px(6.)).child(obsidian_icon(ObsidianIcon::Calendar, px(12.), colors.text_muted))).children(parts).into_any_element()
            }
            Piece::Source(source) => div().flex_none().text_color(colors.text_warning).child(source.clone()).into_any_element(),
            Piece::Failure(error) => {
                let red = colors.background_modifier_error;
                div().flex_none().flex().items_center().gap(px(4.)).text_size(px(12.)).text_color(red)
                    .child(obsidian_icon(ObsidianIcon::AlertTriangle, px(14.), red.opacity(0.6)))
                    .child(div().text_decoration_1().underline().child(error.clone()))
                    .into_any_element()
            }
        }
    }
}
