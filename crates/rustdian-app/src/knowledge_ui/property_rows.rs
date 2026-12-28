//! Keys, selection and order of the rows of properties. "Filas de propiedades" in `docs/specs/fase-5-knowledge-graph.md`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, Bounds, Context, IntoElement, KeyDownEvent, ParentElement, Pixels, Point, Styled, Window, div, point, px, size,
};
use rustdian_core::knowledge::{Property, format_frontmatter, merge_properties, parse_frontmatter};
use rustdian_theme::{AppTheme, ObsidianIcon, bezier};

use super::PropertiesMode;
use super::properties::Part;
use crate::shell::AppShell;
use crate::shell::name_edit::NamePlace;
use crate::shell::popup_menu::MenuItem;
use crate::workspace_state::{TabItem, TabKind, ViewMode};

const REACH: f64 = 10.;
const SLIDE: Duration = Duration::from_millis(300);
const FADE: f32 = 140.;

/// The row that is being moved to another place.
pub(super) struct RowDrag {
    pub tab: usize,
    pub side: bool,
    pub key: String,
    zoom: f32,
    pressed: Point<Pixels>,
    at: Point<Pixels>,
    row: Bounds<Pixels>,
    /// The other rows and how much each one takes, with its margin.
    others: Vec<(String, Pixels)>,
    own: Pixels,
    top: Pixels,
    to: usize,
    pub moving: bool,
    /// How far each row was from its place, and when.
    slides: HashMap<String, (Pixels, Instant)>,
    dropped: Option<(Instant, Point<Pixels>)>,
}

impl RowDrag {
    fn slot(&self, to: usize) -> Pixels {
        self.others[..to].iter().fold(self.top, |top, (_, height)| top + *height)
    }

    fn corner(&self) -> Point<Pixels> {
        self.row.origin + (self.at - self.pressed)
    }

    fn slide(&self, key: &str, now: Instant) -> Pixels {
        self.slides.get(key).map_or(px(0.), |(far, since)| {
            let part = now.duration_since(*since).as_secs_f32() / SLIDE.as_secs_f32();
            *far * (1. - bezier([0.2, 0., 0., 1.], part))
        })
    }

    fn move_to(&mut self, at: Point<Pixels>, now: Instant) {
        self.moving |= (at - self.pressed).magnitude() >= REACH;
        if !self.moving {
            return;
        }
        self.at = at;
        let y = self.corner().y;
        let far = |to: usize| (self.slot(to) - y).abs();
        let to = (0..=self.others.len()).fold(self.to, |best, to| if far(to) < far(best) { to } else { best });
        let top = |index: usize, to: usize| self.slot(index) + if index >= to { self.own } else { px(0.) };
        let moved: Vec<_> = self
            .others
            .iter()
            .enumerate()
            .filter(|(index, _)| top(*index, self.to) != top(*index, to))
            .map(|(index, (key, _))| (key.clone(), (self.slide(key, now) + top(index, self.to) - top(index, to), now)))
            .collect();
        self.slides.extend(moved);
        self.to = to;
    }

    /// The names of the rows as they are seen.
    fn order(&self) -> Vec<&str> {
        let mut order: Vec<&str> = self.others.iter().map(|(key, _)| key.as_str()).collect();
        order.insert(self.to, &self.key);
        order
    }

    /// How long the row takes to reach its place once it is let go.
    fn landing(&self, from: Point<Pixels>) -> Duration {
        let way = (point(self.row.origin.x, self.slot(self.to)) - from).magnitude();
        // shortcut: without the push of the pointer, which only shortens it.
        Duration::from_millis((way / 1.2).clamp(150., 320.) as u64)
    }
}


impl AppShell {
    pub(super) fn property_names(&self, tab: usize) -> Vec<String> {
        self.properties_of(tab).into_iter().map(|property| property.key).collect()
    }

    /// Whether the block of properties is over the text of a note.
    fn shows_properties(&self, tab: &TabItem) -> bool {
        let written = tab.source && tab.view_mode == ViewMode::LivePreview;
        tab.kind == TabKind::MarkdownFile
            && !written
            && self.knowledge.properties == PropertiesMode::Visible
            && tab.editor.frontmatter.as_ref().is_some_and(|frontmatter| !frontmatter.properties.is_empty())
    }

    /// The names in the order in which they are drawn.
    pub(super) fn rows_order(&self, tab: usize, side: bool, properties: &[Property]) -> Vec<usize> {
        let drag = self.knowledge.property_drag.as_ref().filter(|drag| drag.moving && drag.dropped.is_none() && (drag.tab, drag.side) == (tab, side));
        let found: Vec<usize> = drag
            .map(|drag| drag.order().into_iter().filter_map(|key| properties.iter().position(|property| property.key == key)).collect())
            .unwrap_or_default();
        if found.len() == properties.len() { found } else { (0..properties.len()).collect() }
    }

    /// How far a row is from its place, and its height if it is being dragged.
    pub(super) fn row_shift(&self, tab: usize, side: bool, key: &str) -> (Pixels, Option<Pixels>) {
        let drag = self.knowledge.property_drag.as_ref().filter(|drag| drag.moving && (drag.tab, drag.side) == (tab, side));
        drag.map_or((px(0.), None), |drag| (drag.slide(key, Instant::now()), (drag.key == key).then_some(drag.row.size.height)))
    }

    // --- Keyboard ---

    /// The first thing over the text that takes the keyboard.
    pub(in crate::shell) fn enter_properties(&mut self, from_text: bool, cx: &mut Context<Self>) -> bool {
        let Some(tab) = self.layout.active_tab() else { return false };
        let (id, path) = (tab.id, tab.file_path.clone());
        if self.shows_properties(tab) {
            self.knowledge.property_side = false;
            let folded = self.knowledge.properties_folded.contains(&id);
            self.focus_property(id, None, if from_text && !folded { Part::Add } else { Part::Heading }, cx);
            return true;
        }
        let Some(path) = path.filter(|_| from_text && self.config.settings.inline_title && tab.kind == TabKind::MarkdownFile) else { return false };
        self.start_name_edit(NamePlace::Title(id), path, None, cx);
        true
    }

    /// Back to the text of the note. In a card the row keeps the keyboard.
    pub(in crate::shell) fn leave_property_row(&mut self, cx: &mut Context<Self>) {
        if self.knowledge.property_editor.as_ref().is_some_and(|editor| self.layout.find_tab_by_id(editor.tab).is_some()) {
            self.finish_property_edit(cx);
        }
    }

    fn leave_properties_up(&mut self, tab: usize, cx: &mut Context<Self>) {
        if self.knowledge.property_side || !self.config.settings.inline_title {
            return;
        }
        if let Some(path) = self.with_note(tab, |tab| tab.file_path.clone()).flatten() {
            self.start_name_edit(NamePlace::Title(tab), path, None, cx);
        }
    }

    fn leave_properties_down(&mut self, tab: usize, cx: &mut Context<Self>) {
        if self.knowledge.property_side {
            return;
        }
        self.finish_property_edit(cx);
        self.go_to_body(tab, cx);
    }

    pub(super) fn go_to_body(&mut self, tab: usize, cx: &mut Context<Self>) {
        let Some(rows) = self.layout.find_tab_by_id(tab).map(|tab| self.properties_line_count(tab)) else { return };
        if let Some(tab) = self.layout.find_tab_by_id_mut(tab) {
            tab.editor.reveal_line(rows);
            tab.editor.doc.set_cursor_char(tab.editor.doc.first_char_after_lines(rows), false);
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn focus_value(&mut self, tab: usize, key: Option<String>, end: Option<bool>, cx: &mut Context<Self>) {
        self.focus_property(tab, key, Part::Value, cx);
        if let (Some(end), Some(editor)) = (end, &mut self.knowledge.property_editor) {
            let to = if end { editor.field.text().len() } else { 0 };
            editor.field.go(to, false);
        }
    }

    /// Keys while a row, the heading or the button to add have the keyboard. `false` leaves them to the application.
    pub(super) fn property_row_key(&mut self, tab: usize, key: Option<String>, part: Part, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let mods = event.keystroke.modifiers;
        let (shift, alt, ctrl) = (mods.shift, mods.alt, mods.secondary());
        let pressed = event.keystroke.key.as_str();
        let letter = event.keystroke.key_char.as_deref().filter(|_| !alt && !ctrl).unwrap_or(pressed);
        let names = self.property_names(tab);
        let at = key.as_ref().and_then(|key| names.iter().position(|name| name == key));
        let back = pressed == "tab" && shift;
        let next = pressed == "tab" && !shift;
        cx.notify();
        if part == Part::Heading {
            let folded = self.knowledge.properties_folded.contains(&tab);
            match pressed {
                "escape" => self.finish_property_edit(cx),
                _ if back => self.leave_properties_up(tab, cx),
                _ if shift || alt || ctrl => return false,
                "left" => self.fold_properties(tab, true, cx),
                "right" => self.fold_properties(tab, false, cx),
                "up" => self.leave_properties_up(tab, cx),
                "down" | "j" | "tab" if folded => self.leave_properties_down(tab, cx),
                "down" | "j" | "tab" => self.focus_property(tab, names.into_iter().next(), Part::Row, cx),
                _ => {}
            }
            return true;
        }
        if part == Part::Add && !ctrl && !alt && matches!(pressed, "enter" | "space") {
            self.edit_property(tab, None, Part::Key, cx);
            return true;
        }
        if part == Part::Row && self.knowledge.property_picks.len() < 2 && !ctrl && !alt {
            match (pressed, letter) {
                ("enter" | "space", _) => {
                    self.focus_value(tab, key, None, cx);
                    return true;
                }
                (_, "A") | ("i", _) => {
                    self.focus_value(tab, key, Some(letter == "A"), cx);
                    return true;
                }
                ("left", _) | (_, "h") => {
                    self.focus_property(tab, key, Part::Key, cx);
                    return true;
                }
                ("right", _) | (_, "l") => {
                    self.focus_value(tab, key, None, cx);
                    return true;
                }
                _ => {}
            }
        }
        match (pressed, letter) {
            (_, "o") if !ctrl && !alt => self.edit_property(tab, None, Part::Key, cx),
            ("home", _) => self.leave_properties_down(tab, cx),
            ("down", _) if alt => self.leave_properties_down(tab, cx),
            ("up" | "down", _) if shift => {
                let Some(at) = at else { return true };
                let to = if pressed == "down" { at + 1 } else { at.wrapping_sub(1) };
                let Some(other) = names.get(to) else { return true };
                let picks = &mut self.knowledge.property_picks;
                let on = !(picks.contains(&names[at]) && picks.contains(other));
                pick(picks, &names[at], on);
                pick(picks, other, true);
                self.focus_property(tab, Some(other.clone()), Part::Row, cx);
            }
            (_, _) if (pressed == "up" || letter == "k" || back) && !ctrl && !alt => {
                self.knowledge.property_picks.clear();
                // The button comes after the last one.
                match at.unwrap_or(names.len()).checked_sub(1) {
                    Some(up) => self.focus_property(tab, Some(names[up].clone()), Part::Row, cx),
                    None if !self.knowledge.property_side => self.focus_property(tab, None, Part::Heading, cx),
                    None => {}
                }
            }
            (_, _) if (pressed == "down" || letter == "j" || next) && !ctrl && !alt => {
                self.knowledge.property_picks.clear();
                match at {
                    None => self.leave_properties_down(tab, cx),
                    Some(at) => match names.get(at + 1) {
                        Some(name) => self.focus_property(tab, Some(name.clone()), Part::Row, cx),
                        None => self.focus_property(tab, None, Part::Add, cx),
                    },
                }
            }
            ("a", _) if ctrl => self.knowledge.property_picks = names,
            ("escape", _) if !self.knowledge.property_picks.is_empty() => self.knowledge.property_picks.clear(),
            ("escape", _) => self.leave_property_row(cx),
            ("delete", _) if !ctrl && !alt => self.delete_picked_properties(cx),
            ("c", _) if ctrl && part == Part::Row => self.copy_property(cx),
            ("x", _) if ctrl && part == Part::Row => {
                self.copy_property(cx);
                self.delete_picked_properties(cx);
            }
            ("v", _) if ctrl => self.paste_property(cx),
            _ => return !ctrl && !alt,
        }
        true
    }

    /// The chosen rows, or the one with the keyboard.
    fn picked_properties(&self) -> Vec<String> {
        match &self.knowledge.property_editor {
            Some(editor) if self.knowledge.property_picks.is_empty() => editor.key.iter().cloned().collect(),
            _ => self.knowledge.property_picks.clone(),
        }
    }

    pub(super) fn delete_picked_properties(&mut self, cx: &mut Context<Self>) {
        let gone = self.picked_properties();
        self.delete_properties(gone, cx);
    }

    pub(super) fn delete_properties(&mut self, gone: Vec<String>, cx: &mut Context<Self>) {
        let Some((tab, key)) = self.knowledge.property_editor.as_ref().map(|editor| (editor.tab, editor.key.clone())) else { return };
        if gone.is_empty() {
            return;
        }
        let names = self.property_names(tab);
        let at = names.iter().position(|name| Some(name) == key.as_ref());
        let before = names.iter().take(at.map_or(0, |at| at + 1)).filter(|name| gone.contains(name)).count();
        self.knowledge.property_picks.clear();
        if !self.change_properties(tab, cx, |properties| properties.retain(|property| !gone.contains(&property.key))) {
            return;
        }
        let left = self.property_names(tab);
        match left.len().checked_sub(1) {
            Some(last) => {
                let to = at.map_or(0, |at| (at + 1).saturating_sub(before + 1)).min(last);
                self.focus_property(tab, Some(left[to].clone()), Part::Row, cx);
            }
            None => {
                self.knowledge.property_editor = None;
                self.go_to_body(tab, cx);
            }
        }
        cx.notify();
    }

    pub(super) fn copy_property(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.knowledge.property_editor.as_ref().map(|editor| editor.tab) else { return };
        let all = self.properties_of(tab);
        let picked: Vec<Property> = self.picked_properties().iter().filter_map(|key| all.iter().find(|property| property.key == *key).cloned()).collect();
        if let Ok(yaml) = format_frontmatter(&picked, false, false) {
            let yaml = yaml.trim_start_matches("---\n").trim_end_matches("---\n").to_owned();
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(yaml.clone()));
            self.knowledge.property_copied = yaml;
        }
    }

    fn pasted_properties(cx: &gpui::App) -> Option<(String, Vec<Property>)> {
        let text = cx.read_from_clipboard()?.text()?;
        let read = parse_frontmatter(&format!("---\n{}\n---\n", text.trim_end())).ok()??;
        Some((text, read.properties))
    }

    pub(super) fn paste_property(&mut self, cx: &mut Context<Self>) {
        let tab = self.knowledge.property_editor.as_ref().map(|editor| editor.tab);
        if let Some((tab, (_, pasted))) = tab.zip(Self::pasted_properties(cx)) {
            self.change_properties(tab, cx, |properties| merge_properties(properties, pasted));
        }
    }

    /// Copied rows go to the properties of a note even if they are pasted in its text.
    pub(in crate::shell) fn paste_rows_in_text(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((text, pasted)) = Self::pasted_properties(cx) else { return false };
        let Some(tab) = self.layout.active_tab().map(|tab| tab.id).filter(|_| text == self.knowledge.property_copied) else { return false };
        self.change_properties(tab, cx, |properties| merge_properties(properties, pasted))
    }

    /// What has the keyboard, for the tests: its name, the row, the caret and the chosen rows.
    pub(in crate::shell) fn properties_state(&self) -> String {
        let title = self.explorer.renaming.as_ref().filter(|edit| edit.place != NamePlace::Explorer);
        let caret = |field: &crate::text_field::TextField| { let range = field.selection(); format!("{}-{}", range.start, range.end) };
        let Some(editor) = &self.knowledge.property_editor else {
            return title.map_or_else(|| "texto".into(), |edit| format!("título {}", caret(edit.field())));
        };
        let caret = if matches!(editor.part, Part::Key | Part::Value) { caret(&editor.field) } else { String::new() };
        format!(
            "{:?}({}) {caret} sel={} {} {}",
            editor.part,
            editor.key.as_deref().unwrap_or_default(),
            self.knowledge.property_picks.join(","),
            if self.knowledge.properties_folded.contains(&editor.tab) { "plegado" } else { "" },
            self.property_names(editor.tab).join(","),
        )
    }

    // --- Mouse ---

    /// A click on the icon of a row. Says whether it was only to choose rows.
    pub(super) fn pick_property(&mut self, tab: usize, key: &str, mods: gpui::Modifiers, cx: &mut Context<Self>) -> bool {
        let from = self.knowledge.property_editor.as_ref().filter(|editor| editor.tab == tab).and_then(|editor| editor.key.clone());
        let mut picks = std::mem::take(&mut self.knowledge.property_picks);
        self.edit_property(tab, Some(key.to_owned()), Part::Row, cx);
        let only = mods.alt || mods.shift;
        let names = self.property_names(tab);
        let place = |key: &str| names.iter().position(|name| name == key);
        match (from.as_deref().and_then(place), place(key)) {
            (_, Some(to)) if mods.alt && !mods.shift => {
                let on = !picks.contains(&names[to]);
                pick(&mut picks, &names[to], on);
            }
            (Some(from), Some(to)) if mods.shift => {
                let on = !(picks.contains(&names[from]) && picks.contains(&names[to]));
                names[from.min(to)..=from.max(to)].iter().for_each(|name| pick(&mut picks, name, on));
            }
            (None, Some(to)) if mods.shift => pick(&mut picks, &names[to], true),
            _ => picks.clear(),
        }
        self.knowledge.property_picks = picks;
        cx.notify();
        only
    }

    pub(super) fn show_properties_menu(&mut self, tab: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.finish_property_edit(cx);
        let sort = |label: &'static str, down: bool| {
            Some(MenuItem::new(label, None, move |shell: &mut Self, _, cx| {
                shell.change_properties(tab, cx, |properties| {
                    properties.sort_by(|a, b| {
                        let order = rustdian_core::compare_names(&a.key, &b.key);
                        if down { order.reverse() } else { order }
                    });
                });
            }))
        };
        let items = vec![
            Some(MenuItem::new("Añadir propiedad", None, move |shell, _, cx| {
                shell.fold_properties(tab, false, cx);
                shell.edit_property(tab, None, Part::Key, cx);
            })),
            None,
            Some(MenuItem::new("Ordenar", Some(ObsidianIcon::SortAsc), |_, _, _| {}).submenu(vec![sort("Nombre (A-Z)", false), sort("Nombre (Z-A)", true)])),
            None,
            Some(MenuItem::new("Borrar propiedades", None, move |shell, _, cx| {
                shell.change_properties(tab, cx, Vec::clear);
            }).danger()),
        ];
        self.show_menu(position, items, cx);
    }

    // --- Order ---

    pub(super) fn press_property_row(&mut self, tab: usize, side: bool, key: &str, zoom: f32, at: Point<Pixels>) {
        let places = self.knowledge.property_places.borrow();
        let place = |key: &String| places.get(&(tab, side, key.clone())).copied();
        let names = self.property_names(tab);
        let Some(rows) = names.iter().map(place).collect::<Option<Vec<_>>>().filter(|rows| rows.len() > 1) else { return };
        let Some(to) = names.iter().position(|name| name == key) else { return };
        let gap = rows[1].top() - rows[0].bottom();
        let mut others: Vec<_> = names.iter().cloned().zip(rows.iter().map(|row| row.size.height + gap)).collect();
        let (_, own) = others.remove(to);
        let (top, row) = (rows[0].top(), rows[to]);
        drop(places);
        let drag = RowDrag { tab, side, key: key.to_owned(), zoom, pressed: at, at, row, others, own, top, to, moving: false, slides: HashMap::new(), dropped: None };
        self.knowledge.property_drag = Some(drag);
    }

    pub(in crate::shell) fn property_dragged(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.knowledge.property_drag.as_mut().filter(|drag| drag.dropped.is_none()) else { return false };
        drag.move_to(at, Instant::now());
        if drag.moving {
            cx.notify();
        }
        true
    }

    pub(in crate::shell) fn property_dropped(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.knowledge.property_drag.as_mut().filter(|drag| drag.dropped.is_none()) else { return false };
        cx.notify();
        if !drag.moving {
            self.knowledge.property_drag = None;
            return false;
        }
        drag.dropped = Some((Instant::now(), drag.corner()));
        let (tab, order) = (drag.tab, drag.order().into_iter().map(str::to_owned).collect::<Vec<_>>());
        if order != self.property_names(tab) {
            self.change_properties(tab, cx, |properties| {
                properties.sort_by_key(|property| order.iter().position(|name| *name == property.key));
            });
        }
        true
    }

    /// Moves what is still on its way. Before drawing.
    pub(in crate::shell) fn step_property_drag(&mut self, window: &mut Window) {
        let Some(drag) = self.knowledge.property_drag.as_ref().filter(|drag| drag.moving) else { return };
        if drag.dropped.is_some_and(|(since, from)| since.elapsed() >= drag.landing(from)) {
            self.knowledge.property_drag = None;
        }
        window.request_animation_frame();
    }

    /// The row that follows the pointer, over everything else.
    pub(in crate::shell) fn render_dragged_property(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drag = self.knowledge.property_drag.as_ref().filter(|drag| drag.moving)?;
        let (corner, solid) = match drag.dropped {
            None => (drag.corner(), 1.),
            Some((since, from)) => {
                let part = since.elapsed().as_secs_f32() / drag.landing(from).as_secs_f32();
                let part = bezier([0.33, 0.116, 0.2, 1.], part);
                let to = point(drag.row.origin.x, drag.slot(drag.to));
                (from + (to - from) * part, (1. - since.elapsed().as_secs_f32() * 1000. / FADE).max(0.))
            }
        };
        let theme = &theme.scaled(drag.zoom);
        let row = self.with_note(drag.tab, |tab| {
            let property = tab.editor.frontmatter.as_ref()?.properties.iter().find(|property| property.key == drag.key)?;
            let area = size(drag.row.size.width, drag.row.size.height);
            Some(rustdian_editor::zoomed(drag.zoom, area, || self.dragged_row(tab, property, drag.side, theme, cx)))
        })??;
        let shadow = gpui::BoxShadow { color: gpui::black().opacity(0.3 * solid), offset: point(px(0.), px(2.)), blur_radius: px(8.), spread_radius: px(0.) };
        Some(
            div()
                .absolute()
                .left(corner.x)
                .top(corner.y)
                .w(drag.row.size.width)
                .h(drag.row.size.height)
                .rounded(px(4.))
                .bg(theme.colors.background_primary.opacity(solid))
                .shadow(vec![shadow])
                .text_size(px((if drag.side { 13. } else { 13.125 }) * drag.zoom))
                .line_height(px(19.5 * drag.zoom))
                .font_family(theme.typography.font_text.clone())
                .cursor(gpui::CursorStyle::ClosedHand)
                .child(row)
                .into_any_element(),
        )
    }
}

fn pick(picks: &mut Vec<String>, name: &String, on: bool) {
    picks.retain(|other| other != name);
    if on {
        picks.push(name.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_row_takes_the_nearest_place() {
        let row = Bounds { origin: point(px(10.), px(100.)), size: size(px(600.), px(28.)) };
        let others = ["b", "c", "d"].map(|key| (key.to_owned(), px(30.))).to_vec();
        let pressed = point(px(20.), px(110.));
        let mut drag = RowDrag {
            tab: 1, side: false, key: "a".into(), zoom: 1., pressed, at: pressed, row, others, own: px(31.), top: px(100.), to: 0, moving: false,
            slides: HashMap::new(), dropped: None,
        };
        let now = Instant::now();
        drag.move_to(point(px(20.), px(119.)), now);
        assert!(!drag.moving);
        drag.move_to(point(px(20.), px(124.)), now);
        assert_eq!((drag.moving, drag.order()), (true, vec!["a", "b", "c", "d"]));
        drag.move_to(point(px(300.), px(160.)), now);
        assert_eq!(drag.order(), ["b", "c", "a", "d"]);
        assert_eq!((drag.slide("b", now), drag.slide("d", now)), (px(31.), px(0.)));
        assert_eq!(drag.slide("b", now + SLIDE), px(0.));
        drag.move_to(point(px(20.), px(-900.)), now);
        assert_eq!(drag.order(), ["a", "b", "c", "d"]);
        assert!((bezier([0.2, 0., 0., 1.], 0.5) - 0.872).abs() < 0.03);
    }
}
