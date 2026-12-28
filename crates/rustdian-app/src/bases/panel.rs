//! The panels that hang from the bar of a base and change its file (Fase 2 spec, «Bases»).

use std::cell::Cell;

use gpui::{FontWeight, anchored};
use rustdian_core::knowledge::{Property, PropertyMap, PropertyValue};
use rustdian_theme::scroll_handle;

use super::super::dialogs::check_box;
use crate::graph_view::{slider_fraction, slider_track, toggle};
use super::super::knowledge_ui::properties::PropertyKind;
use super::super::popup_menu::MenuItem;
use crate::text_field::{FieldKey, TextField};
use super::super::*;
use super::edit::{self, JOINTS, Kind, Literal, Node, Rule, put};
use super::summary::{choices, summary};
use super::table::{Home, note_property, plain_name, view_icon};
use super::{Base, Value};

const LABEL: f32 = 13.;
/// The fields of every file, in the order of the pickers.
const FILE_FIELDS: [&str; 12] = ["name", "basename", "fullname", "path", "folder", "ext", "ctime", "mtime", "size", "links", "embeds", "tags"];
const LIST: &str = "base-choices";
const PAGE: &str = "base-panel-page";

#[derive(Clone, PartialEq)]
pub enum Page {
    Sort,
    Group,
    Filter,
    Properties,
    Property(String),
    /// The summaries of a column.
    Summary(String),
    Views,
    View,
    Results,
}

/// Where a rule or a group is: in the filters of the base or of the view, and in which place.
pub type Place = (usize, Vec<usize>);

#[derive(Clone, PartialEq)]
pub enum Spot {
    Search,
    Name,
    Formula,
    Limit,
    Separator,
    Value(Place),
    Written(Place),
}

#[derive(Clone, PartialEq)]
enum Pick {
    SortProperty(usize),
    SortWay(usize),
    GroupProperty,
    GroupWay,
    Property(Place),
    Test(Place),
    Value(Place),
    Joint(Place),
    PropertyType(String),
    /// An option of the view, by its key.
    View(&'static str),
}

struct Choice {
    id: String,
    label: String,
    aux: Option<String>,
    icon: Option<ObsidianIcon>,
}

struct Picker {
    pick: Pick,
    button: Bounds<Pixels>,
    choices: Vec<Choice>,
    chosen: String,
    at: usize,
    field: TextField,
    drawn: Rc<Cell<Bounds<Pixels>>>,
}

impl Picker {
    fn found(&self) -> Vec<&Choice> {
        let wanted = self.field.text().to_lowercase();
        self.choices.iter().filter(|choice| choice.label.to_lowercase().contains(&wanted) || choice.id.to_lowercase().contains(&wanted)).collect()
    }
}

pub struct Panel {
    tab: usize,
    page: Page,
    button: Bounds<Pixels>,
    typing: Option<(Spot, TextField)>,
    picker: Option<Picker>,
    /// Those of the base and those of the view, with what is not finished.
    filters: [Node; 2],
    folded: [bool; 2],
    /// Rules shown as a formula by choice.
    written: Vec<Place>,
    /// The properties of the page, which do not move while it is open.
    listed: Vec<String>,
    at: usize,
}

type Measured = Rc<Cell<Bounds<Pixels>>>;

/// An element that keeps where it was drawn.
fn measured<E: ParentElement + Styled>(el: E) -> (E, Measured) {
    let place = Measured::default();
    let drawn = place.clone();
    (el.relative().child(canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().top_0().left_0().size_full()), place)
}

fn ways(kind: Kind) -> [&'static str; 2] {
    match kind {
        Kind::Number => ["0 → 1", "1 → 0"],
        Kind::Date => ["Antiguo a nuevo", "Nuevo a antiguo"],
        _ => ["A → Z", "Z → A"],
    }
}

/// Dates are typed as they are shown.
fn typed_date(text: &str) -> Option<String> {
    let text = text.trim();
    let date = chrono::NaiveDate::parse_from_str(text, "%d/%m/%Y").or_else(|_| chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d"));
    date.ok().map(|date| date.to_string())
}

impl AppShell {
    /// Writes a change over what the file has now, not over what was read before.
    pub(super) fn change_base(&mut self, tab: usize, window: &Window, cx: &mut Context<Self>, change: impl FnOnce(&mut PropertyMap)) {
        let Some(home) = self.bases.get(&tab).map(|open| open.home.clone()) else { return };
        let written = home.read().and_then(|text| Base::read(&text)?.changed(change));
        let done = written.and_then(|text| {
            Base::read(&text)?;
            match &home {
                Home::File(path) => std::fs::write(path, &text).map_err(|error| error.to_string())?,
                Home::Block(note, code) => self.write_base_block(tab, note, code, text.trim_end(), cx)?,
            }
            Ok(text)
        });
        match done {
            Ok(text) => {
                let same: Vec<usize> = self.bases.iter().filter(|(_, open)| open.home == home).map(|(id, _)| *id).collect();
                for id in same {
                    let (Some(open), Ok(base)) = (self.bases.get_mut(&id), Base::read(&text)) else { continue };
                    open.view = open.view.min(base.views.len() - 1);
                    open.base = base;
                    if let Home::Block(_, code) = &mut open.home {
                        *code = text.trim_end().to_owned();
                    }
                    self.refresh_base(id, window, cx);
                }
            }
            Err(error) => self.notice(format!("No se pudo cambiar la base: {error}"), cx),
        }
        cx.notify();
    }

    /// A change of the view that is shown.
    pub(super) fn change_view(&mut self, tab: usize, window: &Window, cx: &mut Context<Self>, change: impl FnOnce(&mut PropertyMap)) {
        let Some(at) = self.bases.get(&tab).map(|open| open.view) else { return };
        self.change_base(tab, window, cx, |root| if let Some(view) = edit::view(root, at) { change(view) });
    }

    pub(super) fn base_property_name(&self, tab: usize, id: &str) -> String {
        if id == "file" {
            return "archivo".into();
        }
        let given = self.bases.get(&tab).and_then(|open| open.base.names.iter().find(|(known, _)| edit::same_property(known, id)));
        given.map_or_else(|| plain_name(id), |(_, name)| name.clone())
    }

    pub(super) fn base_kind(&self, tab: usize, id: &str) -> Kind {
        match id.split_once('.') {
            None if id == "file" => return Kind::File,
            Some(("file", "ctime" | "mtime")) => return Kind::Date,
            Some(("file", "size")) => return Kind::Number,
            Some(("file", "links" | "embeds" | "tags" | "backlinks")) => return Kind::List,
            Some(("file", _)) => return Kind::Text,
            _ => {}
        }
        if let Some(name) = note_property(id) {
            return match self.property_kind(&Property { key: name.to_owned(), value: PropertyValue::Null }) {
                PropertyKind::Number => Kind::Number,
                PropertyKind::Date | PropertyKind::DateTime => Kind::Date,
                PropertyKind::Check => Kind::Check,
                PropertyKind::List | PropertyKind::Tags => Kind::List,
                PropertyKind::Text => Kind::Text,
                PropertyKind::Yaml => Kind::Other,
            };
        }
        // A formula is what it gives.
        let value = self.bases.get(&tab).and_then(|open| {
            let files = open.table.as_ref().ok()?.files().take(50);
            files.filter_map(|file| open.base.cell(&open.base.scope(&open.index, &open.path, file, open.now), id).ok()).find(|value| !value.is_empty())
        });
        match value {
            Some(Value::Number(_)) => Kind::Number,
            Some(Value::Date(..)) => Kind::Date,
            Some(Value::Bool(_)) => Kind::Check,
            Some(Value::List(_)) => Kind::List,
            Some(Value::Text(_) | Value::Link(..)) => Kind::Text,
            _ => Kind::Other,
        }
    }

    /// What a property is shown with in the pickers, where the fields of a file have the icon of their type.
    fn base_icon(&self, tab: usize, id: &str) -> ObsidianIcon {
        match id.split_once('.') {
            None if id == "file" => ObsidianIcon::File,
            Some(("file", "tags")) => ObsidianIcon::Tags,
            Some(("file", _)) => match self.base_kind(tab, id) {
                Kind::Date => ObsidianIcon::Clock,
                Kind::Number => ObsidianIcon::Binary,
                Kind::List => ObsidianIcon::List,
                _ => ObsidianIcon::TextLines,
            },
            Some(("formula", _)) => ObsidianIcon::SquareFunction,
            _ => self.property_icon(note_property(id).unwrap_or(id)),
        }
    }

    /// The properties of the notes, without their case, and the formulas of the base.
    fn base_properties(&self, tab: usize) -> Vec<String> {
        let Some(open) = self.bases.get(&tab) else { return Vec::new() };
        let mut names = std::collections::BTreeMap::new();
        for property in open.index.properties() {
            names.entry(property.key.to_lowercase()).or_insert_with(|| property.key.clone());
        }
        for name in ["aliases", "cssclasses", "tags"] {
            names.entry(name.into()).or_insert_with(|| name.into());
        }
        let formulas = open.base.formulas.iter().map(|(name, _)| format!("formula.{name}"));
        formulas.chain(names.into_values().map(|name| if name.contains('.') { format!("note.{name}") } else { name })).collect()
    }

    fn property_picks(&self, tab: usize, file: bool) -> Vec<Choice> {
        let own = file.then(|| "file".to_owned());
        let ids = own.into_iter().chain(FILE_FIELDS.iter().map(|field| format!("file.{field}"))).chain(self.base_properties(tab));
        ids.map(|id| {
            let label = self.base_property_name(tab, &id);
            Choice { aux: Some(id.clone()).filter(|id| *id != label && id.contains('.') && id.split_once('.').is_none_or(|(_, name)| name != label)), icon: Some(self.base_icon(tab, &id)), label, id }
        }).collect()
    }

    // --- Opening and closing

    pub(super) fn base_panel_shows(&self, tab: usize, page: &Page) -> bool {
        self.base_panel.as_ref().is_some_and(|panel| {
            let root = match &panel.page {
                Page::Property(_) => &Page::Properties,
                Page::View => &Page::Views,
                page => page,
            };
            panel.tab == tab && root == page
        })
    }

    pub(super) fn open_base_panel(&mut self, tab: usize, page: Page, button: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.base_panel_shows(tab, &page);
        self.close_base_panel(window, cx);
        if shown {
            return;
        }
        window.focus(&self.focus_handle);
        self.finish_property_edit(cx);
        self.close_all_popups();
        let Some(open) = self.bases.get_mut(&tab) else { return };
        open.searching = false;
        let view = open.base.raw.get("views").and_then(|views| views.get(open.view));
        let filters = [Node::root(open.base.raw.get("filters")), Node::root(view.and_then(|view| view.get("filters")))];
        // With one to fill when there is none.
        let filters = filters.map(|filter| match filter {
            Node::Group(joint, rules) if rules.is_empty() => Node::Group(joint, vec![new_rule()]),
            filter => filter,
        });
        self.base_panel = Some(Panel { tab, page: Page::Results, button, typing: None, picker: None, filters, folded: [true, false], written: Vec::new(), listed: Vec::new(), at: 0 });
        self.go_to_page(page, cx);
    }

    pub(super) fn go_to_page(&mut self, page: Page, cx: &mut Context<Self>) {
        let Some(tab) = self.base_panel.as_ref().map(|panel| panel.tab) else { return };
        let Some(open) = self.bases.get(&tab) else { return };
        let view = &open.base.views[open.view];
        let typing = match &page {
            Page::Properties | Page::Views | Page::Summary(_) => Some((Spot::Search, TextField::default())),
            Page::Property(id) => Some((Spot::Name, TextField::new(self.base_property_name(tab, id)))),
            Page::View => Some((Spot::Name, TextField::new(view.name.clone()))),
            _ => None,
        };
        let listed = if page == Page::Properties {
            let shown = open.columns();
            let mut fields: Vec<String> = FILE_FIELDS.iter().chain(&["backlinks"]).map(|field| format!("file.{field}")).collect();
            fields.sort_by_key(|id| (id != "file.name", id.clone()));
            let rest = fields.into_iter().chain(self.base_properties(tab)).filter(|id| !shown.iter().any(|known| edit::same_property(known, id)));
            shown.iter().cloned().chain(rest).collect()
        } else {
            Vec::new()
        };
        let Some(panel) = &mut self.base_panel else { return };
        panel.typing = typing.map(|(spot, mut field)| {
            field.select_all();
            (spot, field)
        });
        (panel.page, panel.listed, panel.at, panel.picker) = (page, listed, 0, None);
        scroll_handle(PAGE, cx).set_offset(Point::default());
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub(in crate::shell) fn close_base_panel(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.commit_base_typing(window, cx);
        if self.base_panel.take().is_some() {
            cx.notify();
        }
    }

    fn base_type_in(&mut self, spot: Spot, text: String, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.commit_base_typing(window, cx);
        let Some(panel) = &mut self.base_panel else { return };
        let mut field = TextField::new(text);
        field.lines = spot == Spot::Formula;
        panel.typing = Some((spot, field));
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Takes what was typed, wherever it belongs.
    fn commit_base_typing(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.base_panel else { return };
        let Some((spot, field)) = panel.typing.take() else { return };
        let (tab, page, text) = (panel.tab, panel.page.clone(), field.text().to_owned());
        match (spot, page) {
            (Spot::Name, Page::Property(id)) => {
                let name = Some(text.trim()).filter(|name| !name.is_empty() && *name != plain_name(&id));
                if name.unwrap_or(&plain_name(&id)) != self.base_property_name(tab, &id) {
                    self.change_base(tab, window, cx, |root| edit::set_shown_name(root, &id, name));
                }
            }
            (Spot::Name, _) => {
                let Some(open) = self.bases.get(&tab) else { return };
                let taken = open.base.views.iter().any(|view| view.name == text);
                if !text.trim().is_empty() && !taken {
                    self.change_view(tab, window, cx, |view| put(view, "name", Some(text.trim().into())));
                }
            }
            (Spot::Formula, Page::Property(id)) => {
                let Some(name) = id.strip_prefix("formula.").map(str::to_owned) else { return };
                if self.base_formula(tab, &name) != text {
                    self.change_base(tab, window, cx, |root| put(edit::inside(root, "formulas"), &name, Some(text.into())));
                }
            }
            (Spot::Separator, _) => self.change_view(tab, window, cx, |view| put(view, "separator", Some(text.into()).filter(|text: &PropertyValue| text.as_str() != Some(", ")))),
            (Spot::Written(place), _) => {
                self.set_node(&place, Node::Rule(text));
                self.save_filters(window, cx);
            }
            (Spot::Value(place), _) => self.commit_value(&place, &text, window, cx),
            _ => {}
        }
    }

    fn base_formula(&self, tab: usize, name: &str) -> String {
        let formulas = self.bases.get(&tab).and_then(|open| open.base.raw.get("formulas"));
        formulas.and_then(|formulas| formulas.get(name)).and_then(PropertyValue::as_str).unwrap_or_default().to_owned()
    }

    // --- Filters

    fn node(&mut self, (root, path): &Place) -> Option<&mut Node> {
        self.base_panel.as_mut()?.filters.get_mut(*root)?.at(path)
    }

    fn set_node(&mut self, place: &Place, node: Node) {
        if let Some(old) = self.node(place) {
            *old = node;
        }
    }

    fn rule_at(&mut self, place: &Place) -> Option<Rule> {
        self.node(place)?.rule()
    }

    fn save_filters(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(panel) = &self.base_panel else { return };
        let (tab, [all, own]) = (panel.tab, [panel.filters[0].write(), panel.filters[1].write()]);
        let Some(at) = self.bases.get(&tab).map(|open| open.view) else { return };
        let Some(open) = self.bases.get(&tab) else { return };
        let before = |value: Option<&PropertyValue>| Node::root(value).write();
        // A filter that was only looked at is left as it was written.
        let all_same = before(open.base.raw.get("filters")) == all;
        let own_same = before(open.base.raw.get("views").and_then(|views| views.get(at)?.get("filters"))) == own;
        if all_same && own_same {
            return cx.notify();
        }
        self.change_base(tab, window, cx, |root| {
            if !all_same {
                put(root, "filters", all);
            }
            if let Some(view) = edit::view(root, at).filter(|_| !own_same) {
                put(view, "filters", own);
            }
        });
    }

    fn commit_value(&mut self, place: &Place, text: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(tab) = self.base_panel.as_ref().map(|panel| panel.tab) else { return };
        let Some(mut rule) = self.rule_at(place) else { return };
        let kind = self.base_kind(tab, &rule.property);
        let value = match kind {
            _ if text.is_empty() => None,
            Kind::Date => typed_date(text).map(Literal::Text),
            kind => Literal::typed(text, kind == Kind::Number),
        };
        match rule.takes_many() {
            true => rule.values.extend(value),
            // What cannot be read leaves the value as it was.
            false if value.is_none() && !text.is_empty() => {}
            false => rule.values = value.into_iter().collect(),
        }
        self.set_node(place, Node::Draft(rule));
        self.save_filters(window, cx);
    }

    // --- Pickers

    fn open_picker(&mut self, pick: Pick, button: Bounds<Pixels>, choices: Vec<Choice>, chosen: String, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_base_typing(window, cx);
        window.focus(&self.focus_handle);
        let at = 0;
        scroll_handle(LIST, cx).set_offset(Point::default());
        if let Some(panel) = &mut self.base_panel {
            panel.picker = Some(Picker { pick, button, choices, chosen, at, field: TextField::default(), drawn: Rc::default() });
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn picked(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = &mut self.base_panel else { return };
        let (Some(picker), tab) = (panel.picker.take(), panel.tab) else { return };
        cx.notify();
        let Some(open) = self.bases.get(&tab) else { return };
        let view = &open.base.views[open.view];
        let mut sort = view.sort.clone();
        match picker.pick {
            Pick::SortProperty(at) => {
                match sort.get_mut(at) {
                    Some(way) => way.0 = id,
                    None => sort.push((id, false)),
                }
                self.change_view(tab, window, cx, |view| edit::set_sort(view, &sort));
            }
            Pick::SortWay(at) => {
                if let Some(way) = sort.get_mut(at) {
                    way.1 = id == "DESC";
                    self.change_view(tab, window, cx, |view| edit::set_sort(view, &sort));
                }
            }
            Pick::GroupProperty | Pick::GroupWay => {
                let before = view.group.clone().unwrap_or_default();
                let (property, down) = if picker.pick == Pick::GroupWay { (before.0, id == "DESC") } else { (id, before.1) };
                if !property.is_empty() {
                    self.change_view(tab, window, cx, |view| put(view, "groupBy", Some(edit::way(&property, down))));
                }
            }
            Pick::Property(place) => {
                let kind = self.base_kind(tab, &id);
                let Some(mut rule) = self.rule_at(&place) else { return };
                if self.base_kind(tab, &rule.property) != kind {
                    rule.values.clear();
                }
                if !kind.tests().iter().any(|(test, _)| *test == rule.test) {
                    rule.test = kind.tests()[0].0.to_owned();
                }
                if kind == Kind::Check && rule.values.is_empty() {
                    rule.values.push(Literal::Bool(true));
                }
                rule.property = id;
                self.set_node(&place, Node::Draft(rule));
                self.save_filters(window, cx);
            }
            Pick::Test(place) => {
                let Some(mut rule) = self.rule_at(&place) else { return };
                rule.test = id;
                if !rule.takes_values() {
                    rule.values.clear();
                } else if !rule.takes_many() {
                    rule.values.truncate(1);
                }
                self.set_node(&place, Node::Draft(rule));
                self.save_filters(window, cx);
            }
            Pick::Value(place) => {
                let Some(mut rule) = self.rule_at(&place) else { return };
                let value = Literal::Text(id);
                if !rule.takes_many() {
                    rule.values.clear();
                }
                if !rule.values.contains(&value) {
                    rule.values.push(value);
                }
                self.set_node(&place, Node::Draft(rule));
                self.save_filters(window, cx);
            }
            Pick::Joint(place) => {
                if let Some(Node::Group(joint, _)) = self.node(&place) {
                    *joint = id;
                }
                self.save_filters(window, cx);
            }
            Pick::PropertyType(name) => {
                self.save_property_type(name, PropertyKind::from_name(&id), cx);
                self.refresh_base(tab, window, cx);
            }
            Pick::View(key) => self.change_view(tab, window, cx, |view| put(view, key, Some(id).filter(|id| !id.is_empty()).map(Into::into))),
        }
    }

    // --- Keys

    pub(in crate::shell) fn handle_base_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.base_panel.as_ref().map(|panel| panel.tab) else { return false };
        if !self.base_in_front(tab) {
            self.close_base_panel(window, cx);
            return false;
        }
        let Some(panel) = &mut self.base_panel else { return false };
        cx.notify();
        let key = event.keystroke.key.as_str();
        if let Some(picker) = &mut panel.picker {
            let count = picker.found().len();
            match key {
                "escape" | "tab" => panel.picker = None,
                "down" | "up" if count > 0 => {
                    picker.at = (picker.at + if key == "down" { 1 } else { count - 1 }) % count;
                    scroll_handle(LIST, cx).scroll_to_item(picker.at);
                }
                "enter" => {
                    let typed = picker.field.text().trim().to_owned();
                    let free = matches!(picker.pick, Pick::Value(_)) && !typed.is_empty();
                    if let Some(id) = picker.found().get(picker.at).map(|choice| choice.id.clone()).or(free.then_some(typed)) {
                        self.picked(id, window, cx);
                    }
                }
                _ => {
                    if picker.field.key(event, cx) == FieldKey::Changed {
                        picker.at = 0;
                    }
                    self.reset_caret_blink(cx);
                }
            }
            return true;
        }
        let Some((spot, field)) = &mut panel.typing else {
            if key == "escape" {
                self.close_base_panel(window, cx);
            }
            return true;
        };
        let spot = spot.clone();
        match key {
            "escape" => self.close_base_panel(window, cx),
            "down" | "up" if spot == Spot::Search => {
                let count = self.base_rows().len().max(1);
                let Some(panel) = &mut self.base_panel else { return true };
                panel.at = (panel.at + if key == "down" { 1 } else { count - 1 }) % count;
                scroll_handle(PAGE, cx).scroll_to_item(panel.at);
            }
            "enter" if spot == Spot::Search => {
                let at = panel.at;
                if let Some(row) = self.base_rows().into_iter().nth(at) {
                    self.press_base_row(row, window, cx);
                }
            }
            "enter" if spot != Spot::Formula || !event.keystroke.modifiers.shift => {
                self.commit_base_typing(window, cx);
                match spot {
                    // The pills go on with the next one.
                    Spot::Value(place) if self.rule_at(&place).is_some_and(|rule| rule.takes_many()) => self.base_type_in(Spot::Value(place), String::new(), window, cx),
                    Spot::Name | Spot::Limit => self.close_base_panel(window, cx),
                    _ => {}
                }
            }
            "tab" => self.commit_base_typing(window, cx),
            _ => {
                let changed = field.key(event, cx) == FieldKey::Changed;
                let text = field.text().to_owned();
                if changed && spot == Spot::Search {
                    panel.at = 0;
                }
                if changed && spot == Spot::Limit {
                    let limit = text.trim().parse::<u64>().ok().filter(|limit| *limit > 0);
                    self.change_view(tab, window, cx, |view| put(view, "limit", limit.map(Into::into)));
                }
                self.reset_caret_blink(cx);
            }
        }
        true
    }

    // --- Pages

    pub(in crate::shell) fn render_base_panel(&self, window: &Window, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.base_panel.as_ref()?;
        let open = self.bases.get(&panel.tab)?;
        let colors = &theme.colors;
        let page = match &panel.page {
            Page::Sort => self.sort_page(panel, open, theme, cx),
            Page::Group => self.group_page(panel, open, theme, cx),
            Page::Filter => self.filter_page(panel, theme, cx),
            Page::Properties | Page::Views | Page::Summary(_) => self.list_page(panel, open, theme, cx),
            Page::Property(id) => self.property_page(panel, id, theme, cx),
            Page::View => self.view_page(panel, open, theme, cx),
            Page::Results => self.results_page(panel, open, theme, cx),
        };
        let top = panel.button.bottom() + px(4.);
        let room = window.viewport_size().height - top - px(10.);
        let shell = cx.entity();
        let body = div()
            .id("base-panel")
            .occlude()
            .flex()
            .flex_col()
            .max_h(room.max(px(120.)))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border_hover)
            .bg(colors.background_secondary)
            .shadow(theme.shadow_s())
            .text_size(px(LABEL))
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(move |event, window, cx| {
                shell.update(cx, |shell, cx| {
                    let Some(panel) = &shell.base_panel else { return };
                    let on_picker = panel.picker.as_ref().is_some_and(|picker| picker.drawn.get().contains(&event.position));
                    // The button closes it by itself, and a menu over it goes first.
                    if !on_picker && !panel.button.contains(&event.position) && shell.popup_menu.is_none() {
                        shell.close_base_panel(window, cx);
                    }
                });
            })
            .child(page);
        let place = anchored().position(point(panel.button.left(), top)).snap_to_window().child(body);
        let picker = panel.picker.as_ref().map(|picker| self.render_picker(picker, theme, cx));
        Some(div().child(deferred(place).with_priority(2)).children(picker).into_any_element())
    }

    fn render_picker(&self, picker: &Picker, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let rows: Vec<_> = picker.found().into_iter().enumerate().map(|(at, choice)| {
            let id = choice.id.clone();
            div()
                .id(("base-choice", at))
                .flex()
                .items_center()
                .flex_none()
                .h(px(28.9))
                .mb(px(1.))
                .px(px(8.))
                .rounded(theme.radius.s)
                .whitespace_nowrap()
                .cursor_pointer()
                .when(at == picker.at, |el| el.bg(hover))
                .hover(move |el| el.bg(hover))
                .children(choice.icon.map(|icon| div().flex_none().ml(px(4.)).mr(px(12.)).child(obsidian_icon(icon, px(16.), colors.text_muted))))
                .child(div().flex_1().child(choice.label.clone()))
                .children(choice.aux.clone().map(|aux| div().flex_none().ml(px(12.)).mr(px(4.)).text_size(px(10.4)).text_color(colors.text_muted).child(aux)))
                .when(choice.id == picker.chosen, |el| el.child(div().flex_none().ml(px(12.)).child(obsidian_icon(ObsidianIcon::Check, px(16.), colors.text_normal))))
                .on_click(cx.listener(move |shell, _, window, cx| shell.picked(id.clone(), window, cx)))
        }).collect();
        let empty = rows.is_empty().then(|| div().px(px(8.)).py(px(6.)).text_color(colors.text_muted).child("No se han encontrado resultados."));
        let field = self.base_field("base-picker-field", &picker.field, "Escriba para empezar a buscar...", true, theme, cx, |shell| {
            Some(&mut shell.base_panel.as_mut()?.picker.as_mut()?.field)
        });
        let drawn = picker.drawn.clone();
        let list = div()
            .id("base-picker")
            .relative()
            .occlude()
            .flex()
            .flex_col()
            .min_w(picker.button.size.width.max(px(240.)))
            .max_w(px(500.))
            .max_h(px(300.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .shadow(theme.shadow_s())
            .text_size(px(LABEL))
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .child(canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().size_full())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                if let Some(panel) = &mut shell.base_panel {
                    panel.picker = None;
                    cx.notify();
                }
            }))
            .child(search_line(field, theme).border_b_1().border_color(colors.background_modifier_border))
            .child(div().id(LIST).flex_1().min_h_0().p(px(6.)).flex().flex_col().children(rows).children(empty).scrollable(&scroll_handle(LIST, cx), theme));
        let place = point(picker.button.left(), picker.button.bottom() + px(5.));
        deferred(anchored().position(place).snap_to_window().child(list)).with_priority(3).into_any_element()
    }

    fn base_field(&self, id: &'static str, field: &TextField, placeholder: &'static str, focused: bool, theme: &AppTheme, cx: &mut Context<Self>, get: fn(&mut Self) -> Option<&mut TextField>) -> gpui::Div {
        div().flex_1().min_w_0().overflow_hidden().child(self.field_text(id, field, placeholder, focused, theme, cx, get))
    }

    /// The field that is typed in, or what it says until it is pressed.
    fn spot(&self, panel: &Panel, spot: Spot, text: String, placeholder: &'static str, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let id = SharedString::from(match &spot {
            Spot::Value((root, path)) | Spot::Written((root, path)) => format!("base-spot-{root}-{path:?}"),
            Spot::Search => "base-spot-search".into(),
            Spot::Name => "base-spot-name".into(),
            Spot::Formula => "base-spot-formula".into(),
            Spot::Limit => "base-spot-limit".into(),
            Spot::Separator => "base-spot-separator".into(),
        });
        let colors = &theme.colors;
        let typed = panel.typing.as_ref().filter(|(known, _)| *known == spot).map(|(_, field)| field);
        let content = match typed {
            Some(field) => self.base_field("base-typing", field, placeholder, panel.picker.is_none(), theme, cx, |shell| Some(&mut shell.base_panel.as_mut()?.typing.as_mut()?.1)),
            None if text.is_empty() => div().text_color(colors.text_faint).whitespace_nowrap().child(placeholder),
            None => fitted(text.clone()),
        };
        let open = typed.is_some();
        div().id(id).flex().items_center().min_w_0().overflow_hidden().cursor_text().child(content).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |shell, _, window, cx| {
                cx.stop_propagation();
                if let Some(panel) = &mut shell.base_panel {
                    panel.picker = None;
                }
                if !open {
                    shell.base_type_in(spot.clone(), text.clone(), window, cx);
                }
            }),
        )
    }

    /// A button that opens a list.
    #[allow(clippy::too_many_arguments)]
    fn combo(&self, id: impl Into<gpui::ElementId>, icon: Option<ObsidianIcon>, label: &str, placeholder: &'static str, pick: Pick, choices: impl Fn(&Self) -> Vec<Choice> + 'static, chosen: String, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let (button, place) = measured(div().id(id.into()));
        let empty = label.is_empty();
        let hover = colors.background_modifier_hover;
        button
            .flex()
            .items_center()
            .h(px(28.))
            .pl(px(8.))
            .pr(px(6.))
            .gap(px(4.))
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .children(icon.map(|icon| obsidian_icon(icon, px(16.), colors.text_muted).flex_none()))
            .child(fitted(if empty { placeholder.to_owned() } else { label.to_owned() }).flex_1().when(empty, |el| el.text_color(colors.text_faint)))
            .child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(14.), colors.text_normal).flex_none())
            .on_click(cx.listener(move |shell, _, window, cx| {
                cx.stop_propagation();
                let choices = choices(shell);
                shell.open_picker(pick.clone(), place.get(), choices, chosen.clone(), window, cx);
            }))
    }

    fn small_button(&self, id: impl Into<gpui::ElementId>, icon: ObsidianIcon, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
        let hover = theme.colors.background_modifier_hover;
        div().id(id.into()).flex().flex_none().items_center().justify_center().w(px(28.)).h(px(24.)).rounded(theme.radius.s).cursor_pointer().hover(move |el| el.bg(hover)).child(obsidian_icon(icon, px(16.), theme.colors.text_muted))
    }

    /// The property and the way of an order or of the groups.
    fn way_row(&self, panel: &Panel, at: usize, way: Option<&(String, bool)>, group: bool, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (tab, colors) = (panel.tab, &theme.colors);
        let (id, down) = way.cloned().unwrap_or_default();
        let labels = ways(if id.is_empty() { Kind::Text } else { self.base_kind(tab, &id) });
        let name = if id.is_empty() { String::new() } else { self.base_property_name(tab, &id) };
        let icon = way.map(|_| self.base_icon(tab, &id));
        let (first, second) = if group { (Pick::GroupProperty, Pick::GroupWay) } else { (Pick::SortProperty(at), Pick::SortWay(at)) };
        let property = self.combo(("base-way-property", at), icon, &name, "Propiedad", first, move |shell| shell.property_picks(tab, false), id, theme, cx).max_w(px(180.));
        let choices = move |_: &Self| labels.iter().zip(["ASC", "DESC"]).map(|(label, id)| Choice { id: id.into(), label: (*label).into(), aux: None, icon: None }).collect();
        let line = colors.background_modifier_border;
        let way = self.combo(("base-way", at), None, labels[usize::from(down)], "", second, choices, if down { "DESC" } else { "ASC" }.into(), theme, cx).border_l_1().border_color(line);
        div()
            .flex()
            .items_center()
            .h(px(28.))
            .mb(px(if group { 0. } else { 4. }))
            .gap(px(4.))
            .when(!group, |el| el.child(obsidian_icon(ObsidianIcon::GripVertical, px(16.), colors.text_faint).flex_none()))
            .child(framed(div().flex().flex_1().h(px(28.)).child(property.flex_1()).child(way), theme))
            .child(self.small_button(("base-way-remove", at), ObsidianIcon::Trash2, theme).on_click(cx.listener(move |shell, _, window, cx| {
                let Some(open) = shell.bases.get(&tab) else { return };
                let mut sort = open.base.views[open.view].sort.clone();
                if !group && at < sort.len() {
                    sort.remove(at);
                }
                if let Some(panel) = &mut shell.base_panel {
                    panel.at = 0;
                }
                shell.change_view(tab, window, cx, |view| if group { put(view, "groupBy", None); put(view, "groupOrder", None) } else { edit::set_sort(view, &sort) });
            })))
            .into_any_element()
    }

    fn sort_page(&self, panel: &Panel, open: &super::table::OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let sort = &open.base.views[open.view].sort;
        // One that is not chosen yet, always when there is none.
        let extra = sort.is_empty() || panel.at > 0;
        let rows: Vec<_> = sort.iter().enumerate().map(|(at, way)| self.way_row(panel, at, Some(way), false, theme, cx)).collect();
        let draft = extra.then(|| self.way_row(panel, sort.len(), None, false, theme, cx));
        let add = action_row("base-add-sort", ObsidianIcon::Plus, "Añadir orden", false, theme).on_click(cx.listener(|shell, _, _, cx| {
            if let Some(panel) = &mut shell.base_panel {
                panel.at = 1;
                cx.notify();
            }
        }));
        div()
            .min_w(px(219.))
            .child(section_title("Ordenar por"))
            .child(div().px(px(6.)).pt(px(4.)).pb(px(6.)).children(rows).children(draft))
            .child(div().border_t_1().border_color(theme.colors.background_modifier_border).p(px(4.)).child(add))
            .into_any_element()
    }

    fn group_page(&self, panel: &Panel, open: &super::table::OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let row = self.way_row(panel, 0, open.base.views[open.view].group.as_ref(), true, theme, cx);
        div().min_w(px(218.)).child(section_title("Agrupar por")).child(div().pl(px(12.)).pr(px(6.)).pt(px(4.)).pb(px(10.)).child(row)).into_any_element()
    }

    fn results_page(&self, panel: &Panel, open: &super::table::OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (tab, colors) = (panel.tab, &theme.colors);
        let limit = open.base.views[open.view].limit;
        let field = self.spot(panel, Spot::Limit, limit.map(|limit| limit.to_string()).unwrap_or_default(), "p. ej. 10", theme, cx);
        let all = action_row("base-show-all", ObsidianIcon::RotateCcw, "Mostrar todo", limit.is_none(), theme).on_click(cx.listener(move |shell, _, window, cx| {
            shell.change_view(tab, window, cx, |view| put(view, "limit", None));
            shell.go_to_page(Page::Results, cx);
        }));
        let copy = action_row("base-copy", ObsidianIcon::Copy, "Copiar al portapapeles", false, theme).on_click(cx.listener(move |shell, _, window, cx| {
            let text = shell.base_as_text(tab, '\t');
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            shell.close_base_panel(window, cx);
        }));
        let save = action_row("base-csv", ObsidianIcon::FileDown, "Exportar CSV...", false, theme).on_click(cx.listener(move |shell, _, window, cx| {
            shell.close_base_panel(window, cx);
            shell.export_base(tab, cx);
        }));
        div()
            .w(px(236.))
            .child(div().px(px(8.)).pt(px(4.)).pb(px(8.)).child(label_line("Limitar el número de resultados")).child(boxed(field, panel, &Spot::Limit, theme)))
            .child(div().border_t_1().border_color(colors.background_modifier_border).p(px(4.)).child(all).child(copy).child(save))
            .into_any_element()
    }

    /// The rows of the list of properties or of views that are found.
    fn base_rows(&self) -> Vec<Row> {
        let Some(panel) = &self.base_panel else { return Vec::new() };
        let Some(open) = self.bases.get(&panel.tab) else { return Vec::new() };
        let typed = panel.typing.as_ref().filter(|(spot, _)| *spot == Spot::Search).map(|(_, field)| field.text().trim().to_owned()).unwrap_or_default();
        let wanted = typed.to_lowercase();
        if panel.page == Page::Views {
            let views = open.base.views.iter().enumerate().filter(|(_, view)| view.name.to_lowercase().contains(&wanted));
            return views.map(|(at, _)| Row::View(at)).chain([Row::AddView]).collect();
        }
        if let Page::Summary(column) = &panel.page {
            let values = open.table.as_ref().map(|table| open.column_values(table.files(), column)).unwrap_or_default();
            let names = choices(self.base_kind(panel.tab, column)).iter().filter(|name| name.to_lowercase().contains(&wanted));
            let rows = names.map(|name| Row::Summary(name, summary(name, &values).unwrap_or_default()));
            return rows.chain(open.summary_of(column).map(|_| Row::HideSummary)).collect();
        }
        let found = panel.listed.iter().filter(|id| self.base_property_name(panel.tab, id).to_lowercase().contains(&wanted) || id.to_lowercase().contains(&wanted));
        let rows: Vec<Row> = found.map(|id| Row::Property(id.clone())).collect();
        let known = typed.is_empty() || panel.listed.iter().any(|id| edit::plain_id(id).eq_ignore_ascii_case(&typed));
        let add = (!known).then(|| Row::AddProperty(typed.clone()));
        rows.into_iter().chain(add).chain([Row::AddFormula(typed), Row::HideAll]).collect()
    }

    fn press_base_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.base_panel.as_ref().map(|panel| panel.tab) else { return };
        let summarised = self.base_panel.as_ref().and_then(|panel| if let Page::Summary(column) = &panel.page { Some(column.clone()) } else { None });
        let Some(open) = self.bases.get(&tab) else { return };
        let mut order = open.columns();
        match row {
            Row::Summary(..) | Row::HideSummary => {
                let (Some(column), name) = (summarised, if let Row::Summary(name, _) = row { Some(name) } else { None }) else { return };
                self.change_view(tab, window, cx, |view| edit::set_summary(view, &column, name));
                self.close_base_panel(window, cx);
            }
            Row::View(at) => {
                self.choose_view(tab, at, window, cx);
                self.close_base_panel(window, cx);
            }
            Row::AddView => {
                let name = free_name("Vista", |name| open.base.views.iter().any(|view| view.name == name));
                let at = open.base.views.len();
                self.change_base(tab, window, cx, |root| edit::views(root).push(edit::new_view("table", &name)));
                self.choose_view(tab, at, window, cx);
                self.go_to_page(Page::View, cx);
            }
            Row::Property(id) => {
                match order.iter().position(|known| edit::same_property(known, &id)) {
                    Some(at) => drop(order.remove(at)),
                    None => order.push(id),
                }
                self.change_view(tab, window, cx, |view| edit::set_order(view, &order));
            }
            Row::AddProperty(name) => {
                order.push(if name.contains('.') { format!("note.{name}") } else { name });
                self.change_view(tab, window, cx, |view| edit::set_order(view, &order));
                self.go_to_page(Page::Properties, cx);
            }
            Row::AddFormula(name) => {
                let name = free_name(if name.is_empty() { "Sin título" } else { &name }, |name| open.base.formulas.iter().any(|(known, _)| known == name));
                let id = format!("formula.{name}");
                order.push(id.clone());
                let at = open.view;
                self.change_base(tab, window, cx, |root| {
                    put(edit::inside(root, "formulas"), &name, Some("".into()));
                    if let Some(view) = edit::view(root, at) {
                        edit::set_order(view, &order);
                    }
                });
                self.go_to_page(Page::Property(id), cx);
            }
            Row::HideAll => {
                // The name of the file stays, as a table has to show something.
                self.change_view(tab, window, cx, |view| edit::set_order(view, &["file.name".to_owned()]));
                self.go_to_page(Page::Properties, cx);
            }
        }
    }

    fn list_page(&self, panel: &Panel, open: &super::table::OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let views = panel.page == Page::Views;
        let placeholder = if views { "Escriba para empezar a buscar..." } else { "Buscar o crear..." };
        let search = self.spot(panel, Spot::Search, String::new(), placeholder, theme, cx).flex_1();
        let shown = open.columns();
        let summarised = if let Page::Summary(column) = &panel.page { open.summary_of(column) } else { None };
        let (mut list, mut actions) = (Vec::new(), Vec::new());
        for (at, row) in self.base_rows().into_iter().enumerate() {
            let lit = at == panel.at;
            let press = row.clone();
            let listener = cx.listener(move |shell, _, window: &mut Window, cx| shell.press_base_row(press.clone(), window, cx));
            let mut value = None;
            let chosen = if let Row::Summary(name, _) = &row { summarised.as_deref() == Some(*name) } else { matches!(row, Row::View(at) if at == open.view) };
            let (icon, label, page, on) = match &row {
                Row::HideSummary => {
                    actions.push(action_row("base-hide-summary", ObsidianIcon::Trash2, "Ocultar resumen", false, theme).when(lit, |el| el.bg(hover)).on_click(listener));
                    continue;
                }
                Row::Summary(name, said) => {
                    value = Some(said.clone());
                    (ObsidianIcon::Binary, (*name).to_owned(), panel.page.clone(), None)
                }
                Row::AddView => {
                    actions.push(action_row("base-add-view", ObsidianIcon::Plus, "Añadir vista", false, theme).when(lit, |el| el.bg(hover)).on_click(listener));
                    continue;
                }
                Row::AddProperty(_) => {
                    actions.push(action_row("base-add-property", ObsidianIcon::Plus, "Agregar propiedad", false, theme).when(lit, |el| el.bg(hover)).on_click(listener));
                    continue;
                }
                Row::AddFormula(_) => {
                    actions.push(action_row("base-add-formula", ObsidianIcon::SquareFunction, "Agregar fórmula", false, theme).when(lit, |el| el.bg(hover)).on_click(listener));
                    continue;
                }
                Row::HideAll => {
                    actions.push(action_row("base-hide-all", ObsidianIcon::EyeOff, "Ocultar todo", false, theme).when(lit, |el| el.bg(hover)).on_click(listener));
                    continue;
                }
                Row::View(view) => (view_icon(&open.base.views[*view]), open.base.views[*view].name.clone(), Page::View, None),
                Row::Property(id) => {
                    let icon = if id.starts_with("file.") { ObsidianIcon::Info } else { self.base_icon(panel.tab, id) };
                    let on = shown.iter().any(|known| edit::same_property(known, id));
                    (icon, self.base_property_name(panel.tab, id), Page::Property(id.clone()), Some(on))
                }
            };
            let current = chosen;
            let (color, icon_color) = if current { (colors.text_normal, colors.text_normal) } else if on == Some(false) { (colors.text_faint, colors.text_faint) } else { (colors.text_normal, colors.text_muted) };
            let tab = panel.tab;
            let enter = cx.listener(move |shell: &mut Self, _, window: &mut Window, cx| {
                cx.stop_propagation();
                if let Row::View(at) = row {
                    shell.choose_view(tab, at, window, cx);
                }
                shell.go_to_page(page.clone(), cx);
            });
            list.push(
                div()
                    .id(("base-row", at))
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(24.9))
                    .mb(px(1.))
                    .pl(px(6.))
                    .rounded(theme.radius.s)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .when(lit, |el| el.bg(hover))
                    .when(current, |el| el.font_weight(FontWeight::MEDIUM))
                    .hover(move |el| el.bg(hover))
                    .children(on.map(|on| check_box(on, px(16.), theme).mr(px(14.))))
                    .child(obsidian_icon(icon, px(16.), icon_color).flex_none())
                    .child(div().flex_1().ml(px(8.)).mr(px(4.)).text_color(color).child(label))
                    .children(value.clone().map(|value| div().flex_none().mr(px(8.)).text_color(if current { colors.text_normal } else { colors.text_muted }).child(value)))
                    .when(value.is_none(), |el| el.child(div().id(("base-row-page", at)).flex().flex_none().items_center().justify_center().size(px(24.)).rounded(theme.radius.s).hover(move |el| el.bg(hover)).child(obsidian_icon(ObsidianIcon::ChevronRight, px(16.), if current { colors.text_normal } else { colors.text_muted })).on_click(enter)))
                    .on_click(listener),
            );
        }
        let any = !list.is_empty();
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w(px(if panel.page == Page::Properties { 260. } else { 240. }))
            .child(search_line(search, theme).border_b_1().border_color(colors.background_modifier_border))
            .when(any, |el| el.child(div().id(PAGE).flex().flex_col().flex_1().min_h_0().p(px(6.)).children(list).scrollable(&scroll_handle(PAGE, cx), theme)))
            .when(!actions.is_empty(), |el| el.child(div().flex_none().when(any, |el| el.border_t_1().border_color(colors.background_modifier_border)).p(px(4.)).children(actions)))
            .into_any_element()
    }

    fn page_header(&self, title: String, back: Page, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let more = self.small_button("base-page-more", ObsidianIcon::MoreVertical, theme).on_click(cx.listener(|shell, event: &gpui::ClickEvent, window, cx| shell.base_page_menu(event.position(), window, cx)));
        let close = self.small_button("base-page-close", ObsidianIcon::X, theme).w(px(24.)).on_click(cx.listener(|shell, _, window, cx| shell.close_base_panel(window, cx)));
        let hover = theme.colors.background_modifier_hover;
        div()
            .flex()
            .items_center()
            .p(px(4.))
            .child(
                div().id("base-page-back").flex().flex_1().min_w_0().items_center().gap(px(4.)).h(px(24.9)).p(px(4.)).rounded(theme.radius.s).cursor_pointer().hover(move |el| el.bg(hover))
                    .child(obsidian_icon(ObsidianIcon::ChevronLeft, px(16.), theme.colors.text_muted).flex_none())
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(title))
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        shell.commit_base_typing(window, cx);
                        shell.go_to_page(back.clone(), cx);
                    })),
            )
            .child(more)
            .child(close)
    }

    /// The three dots of the page of a view or of a property.
    fn base_page_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_base_typing(window, cx);
        let Some(panel) = &self.base_panel else { return };
        let (tab, page) = (panel.tab, panel.page.clone());
        let Some(open) = self.bases.get(&tab) else { return };
        let (at, alone) = (open.view, open.base.views.len() == 1);
        let items = match page {
            Page::Property(id) => {
                let (hidden, formula) = (id.clone(), id.strip_prefix("formula.").map(str::to_owned));
                let hide = MenuItem::new("Ocultar propiedad", Some(ObsidianIcon::EyeOff), move |shell, window, cx| {
                    shell.hide_column(tab, &hidden, window, cx);
                    shell.close_base_panel(window, cx);
                });
                let remove = formula.map(|name| {
                    MenuItem::new("Eliminar fórmula", Some(ObsidianIcon::Trash2), move |shell, window, cx| {
                        shell.base_panel = None;
                        shell.change_base(tab, window, cx, |root| edit::remove_formula(root, &name));
                    }).danger()
                });
                std::iter::once(hide).chain(remove).map(Some).collect()
            }
            _ => {
                let first = MenuItem::new("Vista predeterminada", Some(ObsidianIcon::Layers), move |shell, window, cx| {
                    shell.change_base(tab, window, cx, |root| {
                        let views = edit::views(root);
                        if at < views.len() {
                            let view = views.remove(at);
                            views.insert(0, view);
                        }
                    });
                    shell.choose_view(tab, 0, window, cx);
                });
                let copy = MenuItem::new("Duplicar vista", Some(ObsidianIcon::Files), move |shell, window, cx| {
                    let Some(open) = shell.bases.get(&tab) else { return };
                    let name = free_name(&open.base.views[at].name, |name| open.base.views.iter().any(|view| view.name == name));
                    let end = open.base.views.len();
                    shell.change_base(tab, window, cx, |root| {
                        let views = edit::views(root);
                        let Some(mut view) = views.get(at).cloned() else { return };
                        if let Some(view) = view.as_mapping_mut() {
                            put(view, "name", Some(name.into()));
                        }
                        views.push(view);
                    });
                    shell.choose_view(tab, end, window, cx);
                    shell.go_to_page(Page::View, cx);
                });
                let remove = MenuItem::new("Borrar vista", Some(ObsidianIcon::Trash2), move |shell, window, cx| {
                    shell.base_panel = None;
                    shell.change_base(tab, window, cx, |root| {
                        let views = edit::views(root);
                        if at < views.len() && views.len() > 1 {
                            views.remove(at);
                        }
                    });
                    shell.choose_view(tab, 0, window, cx);
                });
                vec![Some(first.checked(at == 0)), Some(copy), Some(remove.danger().disabled(alone))]
            }
        };
        self.show_menu(position, items, cx);
    }

    fn property_page(&self, panel: &Panel, id: &str, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (tab, colors) = (panel.tab, &theme.colors);
        let name = self.base_property_name(tab, id);
        let plain = id.split_once('.').map_or(id, |(_, name)| name);
        let field = self.spot(panel, Spot::Name, name, "", theme, cx);
        let kind = note_property(id).map(|property| {
            let kind = self.property_kind(&Property { key: property.to_owned(), value: PropertyValue::Null });
            let choices = |_: &Self| PropertyKind::CHOICES.into_iter().map(|kind| Choice { id: kind.name().into(), label: kind.label().into(), aux: None, icon: Some(kind.icon()) }).collect();
            let pick = Pick::PropertyType(property.to_owned());
            let button = self.combo("base-property-type", None, kind.label(), "", pick, choices, kind.name().into(), theme, cx).rounded(theme.radius.s).bg(colors.interactive_normal);
            div().mt(px(8.)).child(label_line("Tipo de propiedad")).child(button)
        });
        let formula = id.strip_prefix("formula.").map(|name| {
            let saved = self.base_formula(tab, name);
            let text = panel.typing.as_ref().filter(|(spot, _)| *spot == Spot::Formula).map_or(saved.clone(), |(_, field)| field.text().to_owned());
            let valid = super::formula::parse(&text).is_some();
            let (icon, words, color) = match (text.trim().is_empty(), valid) {
                (true, _) => (None, "", colors.text_muted),
                (_, true) => (Some(ObsidianIcon::CheckCircle), "Valid formula", colors.background_modifier_success),
                (_, false) => (Some(ObsidianIcon::AlertTriangle), "Invalid formula", colors.background_modifier_error),
            };
            let field = self.spot(panel, Spot::Formula, saved, "", theme, cx).h_full().items_start().font_family(theme.typography.font_monospace.clone()).text_size(px(12.));
            div()
                .mt(px(8.))
                .child(label_line("Fórmula"))
                .child(boxed(field, panel, &Spot::Formula, theme).h(px(87.)).py(px(4.)))
                .child(div().flex().items_center().gap(px(4.)).h(px(24.9)).text_color(color).children(icon.map(|icon| obsidian_icon(icon, px(14.), color))).child(words))
        });
        div()
            .w(px(236.))
            .child(self.page_header(format!("Editar {plain}"), Page::Properties, theme, cx))
            .child(div().px(px(8.)).pt(px(4.)).pb(px(8.)).child(label_line("Nombre para mostrar")).child(boxed(field, panel, &Spot::Name, theme)).children(kind).children(formula))
            .into_any_element()
    }

    fn view_page(&self, panel: &Panel, open: &super::table::OpenBase, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (tab, colors) = (panel.tab, &theme.colors);
        let view = &open.base.views[open.view];
        let raw = open.base.raw.get("views").and_then(|views| views.get(open.view)).cloned().unwrap_or_default();
        let word = |key: &str| raw.get(key).and_then(PropertyValue::as_str).unwrap_or_default().to_owned();
        let row = |label: &'static str, content: AnyElement| div().mt(px(8.)).child(label_line(label)).child(content).into_any_element();
        let list = |key: &'static str, options: &'static [(&'static str, &'static str, Option<ObsidianIcon>)], theme: &AppTheme, cx: &mut Context<Self>| {
            let chosen = word(key);
            let known = options.iter().find(|(id, ..)| *id == chosen).unwrap_or(&options[0]);
            let choices = move |_: &Self| options.iter().map(|(id, label, icon)| Choice { id: (*id).into(), label: (*label).into(), aux: None, icon: *icon }).collect();
            self.combo(key, known.2, known.1, "", Pick::View(key), choices, known.0.into(), theme, cx).rounded(theme.radius.s).bg(colors.interactive_normal).into_any_element()
        };
        let slide = |key: &'static str, (min, max, step, own): (f32, f32, f32, f32), theme: &AppTheme, cx: &mut Context<Self>| {
            let value = raw.get(key).and_then(PropertyValue::as_f64).map_or(own, |value| value as f32).clamp(min, max);
            let drawn = Measured::default();
            let bounds = drawn.clone();
            let set = move |shell: &mut Self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>| {
                let chosen = ((min + slider_fraction(bounds.get(), position) * (max - min)) / step).round() * step;
                if (chosen - value).abs() > step / 2. {
                    let written: PropertyValue = if step >= 1. { (chosen as i64).into() } else { ((f64::from(chosen) * 100.).round() / 100.).into() };
                    shell.change_view(tab, window, cx, |view| put(view, key, Some(written)));
                }
            };
            let drag = set.clone();
            div()
                .flex()
                .items_center()
                .h(px(28.))
                .child(div().flex_none().min_w(px(28.)).mr(px(4.)).child(if step >= 1. { format!("{value:.0}") } else { format!("{value:.2}") }))
                .child(
                    div()
                        .id(key)
                        .flex_1()
                        .h(px(18.))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            set(shell, event.position, window, cx);
                        }))
                        .on_mouse_move(cx.listener(move |shell, event: &MouseMoveEvent, window, cx| if event.dragging() { drag(shell, event.position, window, cx) }))
                        .child(slider_track((value - min) / (max - min), drawn, theme)),
                )
                .into_any_element()
        };
        let options = match view.kind.as_str() {
            "cards" => {
                let image = word("image");
                let name = if image.is_empty() { String::new() } else { self.base_property_name(tab, &image) };
                let icon = (!image.is_empty()).then(|| self.base_icon(tab, &image));
                let property = self.combo("image", icon, &name, "Propiedad", Pick::View("image"), move |shell| shell.property_picks(tab, false), image, theme, cx).rounded(theme.radius.s).bg(colors.interactive_normal);
                vec![
                    row("Tamaño de la tarjeta", slide("cardSize", (50., 800., 10., 200.), theme, cx)),
                    row("Propiedad de la imagen", property.into_any_element()),
                    row("Ajustar", list("imageFit", &[("", "Rellenar", None), ("contain", "Contener", None)], theme, cx)),
                    row("Proporción de aspecto de imagen", slide("imageAspectRatio", (0.25, 2.5, 0.05, 1.), theme, cx)),
                ]
            }
            "list" => {
                let on = raw.get("indentProperties").and_then(PropertyValue::as_bool).unwrap_or(false);
                let switch = div().id("base-indent").flex().items_center().h(px(28.)).cursor_pointer().child(toggle("base-indent-toggle", on, false, theme)).on_click(cx.listener(move |shell, _, window, cx| {
                    shell.change_view(tab, window, cx, |view| put(view, "indentProperties", (!on).then_some(true.into())));
                }));
                let separator = raw.get("separator").and_then(PropertyValue::as_str).unwrap_or(", ").to_owned();
                let separator = self.spot(panel, Spot::Separator, separator, "", theme, cx);
                vec![
                    row("Marcadores", list("markers", &[("bullet", "Viñeta", None), ("number", "Número", None), ("none", "Ninguno", None)], theme, cx)),
                    row("Aplicar sangría a las propiedades", switch.into_any_element()),
                    row("Separador de propiedades", boxed(separator, panel, &Spot::Separator, theme).into_any_element()),
                ]
            }
            _ => vec![row("Altura de fila", list("rowHeight", &[("", "Baja", None), ("medium", "Media", None), ("tall", "Alta", None), ("extra", "Extra alta", None)], theme, cx))],
        };
        let layouts = list("type", &[("table", "Tabla", Some(ObsidianIcon::Table)), ("cards", "Tarjetas", Some(ObsidianIcon::LayoutGrid)), ("list", "Lista", Some(ObsidianIcon::List))], theme, cx);
        let name = self.spot(panel, Spot::Name, view.name.clone(), "", theme, cx);
        div()
            .w(px(236.))
            .child(self.page_header("Configurar vista".into(), Page::Views, theme, cx))
            .child(div().px(px(8.)).pt(px(4.)).pb(px(8.)).child(boxed(name, panel, &Spot::Name, theme)).child(row("Disposición", layouts)).children(options))
            .into_any_element()
    }

    // --- The filter editor

    fn filter_page(&self, panel: &Panel, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let sections: Vec<_> = ["Todas las vistas", "Esta vista"].into_iter().enumerate().map(|(root, title)| {
            let (folded, count) = (panel.folded[root], panel.filters[root].count());
            let arrow = if folded { ObsidianIcon::RightTriangleCollapsed } else { ObsidianIcon::RightTriangleExpanded };
            let head = div()
                .id(("base-filter-section", root))
                .flex()
                .items_center()
                .gap(px(4.))
                .h(px(32.9))
                .m(px(2.))
                .px(px(12.))
                .rounded(theme.radius.s)
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .font_weight(FontWeight::MEDIUM)
                .child(obsidian_icon(arrow, px(10.), colors.text_faint))
                .child(title)
                .when(count > 0, |el| el.child(div().ml(px(4.)).px(px(4.)).py(px(2.)).rounded(theme.radius.s).bg(hover).text_size(px(10.)).line_height(px(13.)).text_color(colors.text_muted).child(count.to_string())))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if let Some(panel) = &mut shell.base_panel {
                        panel.folded[root] = !panel.folded[root];
                        cx.notify();
                    }
                }));
            div()
                .when(root > 0, |el| el.border_t_1().border_color(colors.background_modifier_border))
                .child(head)
                .when(!folded, |el| el.child(div().px(px(10.)).pt(px(6.)).pb(px(10.)).child(self.filter_group(panel, (root, Vec::new()), &panel.filters[root], theme, cx))))
        }).collect();
        div().id(PAGE).w(px(518.)).min_h_0().children(sections).scrollable(&scroll_handle(PAGE, cx), theme).into_any_element()
    }

    fn filter_group(&self, panel: &Panel, place: Place, group: &Node, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let Node::Group(joint, rules) = group else { return div().into_any_element() };
        let colors = &theme.colors;
        let key = |name: &str, place: &Place| SharedString::from(format!("base-{name}-{}-{:?}", place.0, place.1));
        let label = JOINTS.iter().find(|(id, _)| id == joint).map_or("", |(_, label)| label);
        let choices = |_: &Self| JOINTS.iter().map(|(id, label)| Choice { id: (*id).into(), label: (*label).into(), aux: None, icon: None }).collect();
        let nested = !place.1.is_empty();
        let head = self.combo(key("joint", &place), None, label, "", Pick::Joint(place.clone()), choices, joint.clone(), theme, cx).w(px(314.6)).pl(px(10.4)).pr(px(10.)).rounded(theme.radius.s);
        let gone = place.clone();
        let remove = nested.then(|| self.small_button(key("group-remove", &place), ObsidianIcon::X, theme).on_click(cx.listener(move |shell, _, window, cx| shell.remove_node(&gone, window, cx))));
        let word = match joint.as_str() { "or" => "o", "not" => "ni", _ => "y" };
        let rows: Vec<_> = rules.iter().enumerate().map(|(at, node)| {
            let mut path = place.1.clone();
            path.push(at);
            let here = (place.0, path);
            let row = match node {
                Node::Group(..) => div().flex_1().min_w_0().p(px(8.)).rounded(px(6.)).border_1().border_color(colors.background_modifier_border).child(self.filter_group(panel, here, node, theme, cx)).into_any_element(),
                node => self.filter_rule(panel, here, node, theme, cx),
            };
            div()
                .flex()
                .mb(px(4.))
                .child(div().flex_none().w(px(102.)).h(px(28.)).flex().items_center().justify_end().pr(px(8.)).child(if at == 0 { "donde" } else { word }))
                .child(row)
        }).collect();
        let add = |name: &'static str, words: &'static str, group: bool, theme: &AppTheme, cx: &mut Context<Self>| {
            let place = place.clone();
            let hover = colors.background_modifier_hover;
            div().id(key(name, &place)).flex().items_center().gap(px(4.)).h(px(24.9)).p(px(4.)).pr(px(6.)).rounded(theme.radius.s).cursor_pointer().hover(move |el| el.bg(hover)).text_color(colors.text_muted)
                .child(obsidian_icon(ObsidianIcon::Plus, px(16.), colors.text_muted))
                .child(words)
                .on_click(cx.listener(move |shell, _, window, cx| {
                    shell.commit_base_typing(window, cx);
                    let rule = new_rule();
                    if let Some(Node::Group(_, rules)) = shell.node(&place) {
                        rules.push(if group { Node::Group("and".into(), vec![rule]) } else { rule });
                    }
                    cx.notify();
                }))
        };
        let (one, many) = (add("add-rule", "Añadir filtro", false, theme, cx), add("add-group", "Añadir grupo de filtros", true, theme, cx));
        div()
            .child(div().flex().justify_between().h(px(30.)).mb(px(6.)).child(head).children(remove))
            .children(rows)
            .child(div().flex().pt(px(4.)).child(one).child(many))
            .into_any_element()
    }

    fn remove_node(&mut self, (root, path): &Place, window: &Window, cx: &mut Context<Self>) {
        self.commit_base_typing(window, cx);
        if let Some(panel) = &mut self.base_panel {
            panel.filters[*root].remove(path);
            // The places after it are others now.
            panel.written.clear();
        }
        self.save_filters(window, cx);
    }

    fn filter_rule(&self, panel: &Panel, place: Place, node: &Node, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (tab, colors) = (panel.tab, &theme.colors);
        let key = |name: &str| SharedString::from(format!("base-{name}-{}-{:?}", place.0, place.1));
        let line = colors.background_modifier_border;
        let rule = node.rule().filter(|_| !panel.written.contains(&place));
        let text = node.text();
        let whole = framed(div().flex().flex_1().min_w_0().items_center().min_h(px(28.)), theme);
        let whole = match &rule {
            None => {
                let field = self.spot(panel, Spot::Written(place.clone()), text.clone(), "Fórmula", theme, cx).flex_1().h(px(28.)).px(px(8.)).font_family(theme.typography.font_monospace.clone()).text_size(px(12.));
                whole.child(field)
            }
            Some(rule) => {
                let kind = self.base_kind(tab, &rule.property);
                let name = self.base_property_name(tab, &rule.property);
                let property = self.combo(key("rule-property"), Some(self.base_icon(tab, &rule.property)), &name, "Propiedad", Pick::Property(place.clone()), move |shell| shell.property_picks(tab, true), rule.property.clone(), theme, cx).flex_shrink().min_w_0().max_w(px(182.));
                let test = kind.tests().iter().find(|(test, _)| *test == rule.test).map_or(rule.test.as_str(), |(_, label)| label);
                let choices = move |_: &Self| kind.tests().iter().map(|(id, label)| Choice { id: (*id).into(), label: (*label).into(), aux: None, icon: None }).collect();
                let test = self.combo(key("rule-test"), None, test, "", Pick::Test(place.clone()), choices, rule.test.clone(), theme, cx).flex_shrink().min_w_0().max_w(px(130.)).border_l_1().border_color(line);
                whole.child(property).child(test).child(div().flex_grow().flex_shrink_0().w(px(182.)).min_h(px(28.)).border_l_1().border_color(line).children(rule.takes_values().then(|| self.rule_value(panel, &place, rule, kind, theme, cx))))
            }
        };
        let (switch, gone) = (place.clone(), place.clone());
        let readable = Rule::read(&text).is_some() || rule.is_some();
        let advanced = self.small_button(key("rule-advanced"), ObsidianIcon::CodeTwo, theme).when(rule.is_none(), |el| el.bg(colors.background_modifier_hover)).on_click(cx.listener(move |shell, _, window, cx| {
            shell.commit_base_typing(window, cx);
            let Some(panel) = &mut shell.base_panel else { return };
            match panel.written.iter().position(|known| *known == switch) {
                Some(at) => drop(panel.written.remove(at)),
                None if readable => panel.written.push(switch.clone()),
                None => {}
            }
            cx.notify();
        }));
        let remove = self.small_button(key("rule-remove"), ObsidianIcon::X, theme).on_click(cx.listener(move |shell, _, window, cx| shell.remove_node(&gone, window, cx)));
        whole.child(div().flex().flex_none().p(px(1.)).child(advanced).child(remove)).into_any_element()
    }

    fn rule_value(&self, panel: &Panel, place: &Place, rule: &Rule, kind: Kind, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let test = rule.test.trim_start_matches('!');
        let tab = panel.tab;
        let key = |name: &str| SharedString::from(format!("base-{name}-{}-{:?}", place.0, place.1));
        let first = rule.values.first().map(Literal::text).unwrap_or_default();
        if kind == Kind::Check {
            let on = rule.values.first() == Some(&Literal::Bool(true));
            let (place, rule) = (place.clone(), rule.clone());
            return div().id(key("rule-check")).flex().items_center().h(px(28.)).px(px(8.)).child(check_box(on, px(16.), theme)).on_click(cx.listener(move |shell, _, window, cx| {
                shell.set_node(&place, Node::Draft(Rule { values: vec![Literal::Bool(!on)], ..rule.clone() }));
                shell.save_filters(window, cx);
            })).into_any_element();
        }
        // What is in the vault is chosen from it.
        let from_vault: Option<fn(&Self, usize) -> Vec<Choice>> = match test {
            "hasLink" => Some(|shell, _| {
                let root = shell.explorer.vault_root.clone().unwrap_or_default();
                shell.knowledge.index.notes().map(|note| {
                    let path = note.path.strip_prefix(&root).unwrap_or(&note.path).with_extension("").to_string_lossy().into_owned();
                    Choice { label: path.clone(), id: path, aux: None, icon: None }
                }).collect()
            }),
            "inFolder" => Some(|shell, _| shell.vault_folders().into_iter().map(|path| Choice { label: path.clone(), id: path, aux: None, icon: None }).collect()),
            "hasTag" => Some(|shell, _| shell.knowledge.index.tag_counts().into_keys().map(|tag| Choice { id: tag.into(), label: tag.into(), aux: None, icon: None }).collect()),
            "hasProperty" => Some(|shell, tab| shell.property_picks(tab, false).into_iter().filter(|choice| note_property(&choice.id).is_some()).collect()),
            _ => None,
        };
        let pills: Vec<_> = rule.values.iter().enumerate().filter(|_| rule.takes_many()).map(|(at, value)| {
            let (place, mut rule) = (place.clone(), rule.clone());
            rule.values.remove(at);
            let tag = test == "hasTag";
            div().flex().flex_none().items_center().gap(px(2.)).h(px(20.6)).when(tag, |el| el.px(px(8.)).rounded_full().bg(colors.color_accent.opacity(0.1)).text_color(colors.text_accent)).child(value.text()).child(
                div().id(SharedString::from(format!("{}-{at}", key("rule-pill")))).cursor_pointer().child(obsidian_icon(ObsidianIcon::X, px(14.), if tag { colors.text_accent } else { colors.text_faint })).on_click(cx.listener(move |shell, _, window, cx| {
                    cx.stop_propagation();
                    shell.set_node(&place, Node::Draft(rule.clone()));
                    shell.save_filters(window, cx);
                })),
            )
        }).collect();
        let row = div().flex().flex_wrap().items_center().gap(px(4.)).min_h(px(28.)).px(px(8.));
        if let Some(choices) = from_vault {
            let (button, drawn) = measured(row.id(key("rule-vault")));
            let (shown, pick) = (if rule.takes_many() { String::new() } else { first.clone() }, Pick::Value(place.clone()));
            let empty = shown.is_empty() && pills.is_empty();
            return button
                .cursor_text()
                .children(pills)
                .child(div().min_w_0().truncate().when(empty, |el| el.text_color(colors.text_faint)).child(if empty { "Sin valor".to_owned() } else { shown }))
                .on_click(cx.listener(move |shell, _, window, cx| {
                    let choices = choices(shell, tab);
                    shell.open_picker(pick.clone(), drawn.get(), choices, first.clone(), window, cx);
                }))
                .into_any_element();
        }
        let shown = match kind {
            _ if rule.takes_many() => String::new(),
            Kind::Date => chrono::NaiveDate::parse_from_str(first.get(..10).unwrap_or(&first), "%Y-%m-%d").map_or(first, |date| date.format("%d/%m/%Y").to_string()),
            _ => first,
        };
        let placeholder = if kind == Kind::Date { "dd/mm/aaaa" } else if pills.is_empty() { "Sin valor" } else { "" };
        row.children(pills).child(self.spot(panel, Spot::Value(place.clone()), shown, placeholder, theme, cx).flex_1().h(px(26.))).into_any_element()
    }
}

#[derive(Clone)]
enum Row {
    Property(String),
    AddProperty(String),
    AddFormula(String),
    HideAll,
    View(usize),
    AddView,
    /// With what it says.
    Summary(&'static str, String),
    HideSummary,
}

/// A name that is not taken, with a number when it is.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let numbered = (1..).map(|number| format!("{name} {number}"));
    std::iter::once(name.to_owned()).chain(numbered).find(|name| !taken(name)).expect("there is always another number")
}

fn section_title(title: &'static str) -> gpui::Div {
    div().px(px(14.)).pt(px(10.)).pb(px(8.)).font_weight(FontWeight::MEDIUM).child(title)
}

fn label_line(label: &'static str) -> gpui::Div {
    div().h(px(24.9)).px(px(2.)).py(px(4.)).whitespace_nowrap().child(label)
}

fn search_line(field: impl IntoElement, theme: &AppTheme) -> gpui::Div {
    let icon = obsidian_icon(ObsidianIcon::Search, px(16.), theme.colors.text_muted).flex_none();
    div().flex().flex_none().items_center().gap(px(6.)).h(px(35.)).pl(px(8.)).pr(px(8.)).child(icon).child(field)
}

/// What a filter is before it is chosen.
fn new_rule() -> Node {
    Node::Draft(Rule { property: "file".into(), test: "hasLink".into(), values: Vec::new() })
}

/// The line around the parts of a rule, which is outside of them.
fn framed(parts: gpui::Div, theme: &AppTheme) -> gpui::Div {
    parts.relative().rounded(px(6.)).bg(theme.colors.background_modifier_form_field).child(ring(px(1.), px(6.), theme.colors.background_modifier_border_hover))
}

/// A field with its frame.
fn boxed(field: gpui::Stateful<gpui::Div>, panel: &Panel, spot: &Spot, theme: &AppTheme) -> gpui::Div {
    let colors = &theme.colors;
    let typing = panel.typing.as_ref().is_some_and(|(known, _)| known == spot);
    div()
        .relative()
        .flex()
        .items_center()
        .h(px(28.))
        .px(px(8.))
        .rounded(px(5.))
        .border_1()
        .border_color(if typing { colors.background_modifier_border_focus } else { colors.background_modifier_border })
        .bg(colors.background_modifier_form_field)
        .when(typing, |el| el.child(ring(px(2.), px(5.), colors.background_modifier_border_focus)))
        .child(field.flex_1())
}

fn action_row(id: &'static str, icon: ObsidianIcon, label: &'static str, disabled: bool, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    let colors = &theme.colors;
    let hover = colors.background_modifier_hover;
    let (color, icon_color) = if disabled { (colors.text_faint, colors.text_faint) } else { (colors.text_normal, colors.text_muted) };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(24.9))
        .mb(px(1.))
        .pl(px(6.))
        .rounded(theme.radius.s)
        .whitespace_nowrap()
        .text_color(color)
        .when(!disabled, |el| el.cursor_pointer().hover(move |el| el.bg(hover)))
        .child(obsidian_icon(icon, px(16.), icon_color))
        .child(label)
}
