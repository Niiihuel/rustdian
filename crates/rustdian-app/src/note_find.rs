//! Search and replace inside the open note (Fase 4 spec, §7).

use gpui::AnyElement;
use rustdian_editor::find_all;

use super::knowledge_ui::{ring, search_panel::SearchBox};
use super::*;
use crate::text_field::{FieldKey, FieldText, TextField};
use crate::workspace_state::TabItem;

/// The tab with the search bar open.
pub(super) struct NoteFind {
    tab: usize,
    replace: bool,
}

impl AppShell {
    pub(super) fn open_find(&mut self, replace: bool, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.finish_property_edit(cx);
        self.finish_name_edit(cx);
        let Some(tab) = self.layout.active_tab() else { return };
        let (id, reading) = (tab.id, tab.view_mode == ViewMode::Reading);
        let selected = tab.editor.doc.selected_text();
        if self.find.as_ref().is_some_and(|find| find.tab != id) {
            self.close_find(false);
        }
        let field = self.knowledge.filters.entry(SearchBox::NoteFind).or_default();
        if !reading && !selected.is_empty() && !selected.contains('\n') {
            *field = TextField::new(selected);
        }
        field.select_all();
        self.find = Some(NoteFind { tab: id, replace: replace && !reading });
        self.editing_search = false;
        self.knowledge.filter_focused = Some(SearchBox::NoteFind);
        self.search_note(cx);
    }

    fn find_text(&self, which: SearchBox) -> String {
        self.knowledge.filters.get(&which).map(|field| field.text().to_owned()).unwrap_or_default()
    }

    /// Looks for the text again, from the caret on.
    fn search_note(&mut self, cx: &mut Context<Self>) {
        self.reset_caret_blink(cx);
        cx.notify();
        let Some(id) = self.find.as_ref().map(|find| find.tab) else { return };
        self.refresh_find(id);
        let Some(tab) = self.layout.find_tab_by_id_mut(id) else { return };
        let (_, caret) = tab.editor.doc.selection_range();
        let caret = tab.editor.doc.char_to_byte(caret);
        let mut find = tab.editor.find();
        find.current = find.ranges.iter().position(|range| range.start >= caret).unwrap_or(0);
        find.all = false;
        drop(find);
        self.show_found(id);
    }

    /// Finds the matches after the text of the note or the mode of its tab changed.
    pub(super) fn refresh_find(&mut self, id: usize) {
        if self.find.as_ref().is_none_or(|find| find.tab != id) {
            return;
        }
        let query = self.find_text(SearchBox::NoteFind).to_lowercase();
        let Some(tab) = self.layout.find_tab_by_id(id) else { return };
        let reading = tab.view_mode == ViewMode::Reading;
        let visible = self.properties_line_count(tab);
        let start = tab.editor.doc.char_to_byte(tab.editor.doc.first_char_after_lines(visible));
        let text = if reading { String::new() } else { tab.editor.doc.text() };
        let mut find = tab.editor.find();
        find.ranges = find_all(text.get(start..).unwrap_or_default(), &query)
            .into_iter()
            .map(|range| range.start + start..range.end + start)
            .collect();
        find.query = if reading { query } else { String::new() };
        if !reading {
            find.current = find.current.min(find.ranges.len().saturating_sub(1));
        }
    }

    /// Takes the current match to the middle of the view.
    fn show_found(&mut self, id: usize) {
        let Some(tab) = self.layout.find_tab_by_id_mut(id) else { return };
        let mut find = tab.editor.find();
        find.seek = true;
        let place = find.ranges.get(find.current).map(|range| range.start);
        drop(find);
        if let Some(place) = place {
            tab.editor.unfold_at(place);
        }
    }

    fn found_count(tab: &TabItem) -> usize {
        let find = tab.editor.find();
        if tab.view_mode == ViewMode::Reading { find.seen } else { find.ranges.len() }
    }

    fn step_find(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(id) = self.find.as_ref().map(|find| find.tab) else { return };
        let Some(tab) = self.layout.find_tab_by_id(id) else { return };
        let count = Self::found_count(tab);
        if count > 0 {
            let mut find = tab.editor.find();
            find.all = false;
            find.current = (find.current + if forward { 1 } else { count - 1 }) % count;
        }
        self.show_found(id);
        cx.notify();
    }

    fn mark_all_found(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.find.as_ref().and_then(|find| self.layout.find_tab_by_id(find.tab)) {
            tab.editor.find().all = true;
        }
        cx.notify();
    }

    fn replace_found(&mut self, all: bool, cx: &mut Context<Self>) {
        let with = self.find_text(SearchBox::NoteReplace);
        let Some(id) = self.find.as_ref().map(|find| find.tab) else { return };
        let Some(tab) = self.layout.find_tab_by_id_mut(id).filter(|tab| tab.view_mode == ViewMode::LivePreview) else { return };
        let ranges = {
            let find = tab.editor.find();
            if all { find.ranges.clone() } else { find.ranges.get(find.current).cloned().into_iter().collect() }
        };
        if ranges.is_empty() {
            return;
        }
        tab.editor.doc.replace_all(&ranges, &with);
        tab.editor.ensure_syntax_up_to_date();
        self.note_edited(id, cx);
        self.show_found(id);
    }

    /// Leaves the current match selected.
    fn close_find(&mut self, select: bool) {
        let Some(open) = self.find.take() else { return };
        self.knowledge.filter_focused = None;
        let Some(tab) = self.layout.find_tab_by_id_mut(open.tab) else { return };
        let find = std::mem::take(&mut *tab.editor.find());
        if let Some(range) = find.ranges.get(find.current).filter(|_| select) {
            let place = tab.editor.doc.byte_to_char(range.start)..tab.editor.doc.byte_to_char(range.end);
            tab.editor.doc.set_cursor_char(place.start, false);
            tab.editor.doc.set_cursor_char(place.end, true);
        }
    }

    pub(super) fn handle_find_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(open) = &self.find else { return false };
        let (tab, with_replace) = (open.tab, open.replace);
        if self.layout.active_tab().is_none_or(|active| active.id != tab) {
            return false;
        }
        let (key, mods) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        if key == "f3" {
            self.step_find(!mods.shift, cx);
            return true;
        }
        let focused = self.knowledge.filter_focused.filter(|which| matches!(which, SearchBox::NoteFind | SearchBox::NoteReplace));
        let Some(which) = focused else { return false };
        match key {
            "escape" => {
                self.close_find(true);
                self.reset_caret_blink(cx);
            }
            "enter" if mods.secondary() && mods.alt => self.replace_found(true, cx),
            "enter" if mods.alt => self.mark_all_found(cx),
            "enter" if which == SearchBox::NoteReplace => self.replace_found(false, cx),
            "enter" => self.step_find(!mods.shift, cx),
            "tab" => {
                let next = if which == SearchBox::NoteFind && with_replace { SearchBox::NoteReplace } else { SearchBox::NoteFind };
                self.knowledge.filter_focused = Some(next);
                self.knowledge.filters.entry(next).or_default().select_all();
            }
            _ => match self.knowledge.filters.entry(which).or_default().key(event, cx) {
                FieldKey::Changed if which == SearchBox::NoteFind => {
                    self.search_note(cx);
                    // In reading mode the matches are only known once drawn.
                    window.on_next_frame(|window, _| window.refresh());
                }
                FieldKey::Ignored => return false,
                _ => self.reset_caret_blink(cx),
            },
        }
        cx.notify();
        true
    }

    fn find_field(&self, which: SearchBox, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let field = self.knowledge.filters.get(&which).cloned().unwrap_or_default();
        let focused = self.knowledge.filter_focused == Some(which);
        let end = field.text().len();
        let shell = cx.entity();
        let press = Rc::new(move |at: usize, extend: bool, clicks: usize, window: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| {
                shell.focus_search_box(which, window, cx);
                shell.knowledge.filters.entry(which).or_default().press(at, extend, clicks);
                cx.notify();
            })
        });
        let whole = press.clone();
        let search = which == SearchBox::NoteFind;
        div()
            .id(if search { "note-find" } else { "note-replace" })
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(30.))
            .pl(px(if search { 31. } else { 9. }))
            .pr(px(8.))
            .rounded(px(5.))
            .bg(colors.background_modifier_form_field)
            .when(focused, |el| el.child(ring(px(2.), px(5.), colors.background_modifier_border_focus)))
            .child(ring(px(0.), px(5.), if focused { colors.background_modifier_border_focus } else { colors.background_modifier_border }).border_1())
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                whole(end, event.modifiers.shift, event.click_count, window, cx);
            })
            .when(search, |el| {
                el.child(div().absolute().left(px(8.)).child(obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted)))
            })
            .child(FieldText {
                id: if search { "note-find-text" } else { "note-replace-text" }.into(),
                field,
                placeholder: if search { "Buscar" } else { "Reemplazar" }.into(),
                focused,
                caret_visible: self.caret_visible,
                placeholder_color: colors.text_faint,
                caret_color: colors.caret_color,
                selection_color: colors.selection_background,
                on_press: press,
            })
    }

    pub(super) fn render_find(&self, tab: &TabItem, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.find.as_ref().filter(|find| find.tab == tab.id)?;
        let reading = tab.view_mode == ViewMode::Reading;
        let count = Self::found_count(tab);
        let place = if count == 0 { 0 } else { tab.editor.find().current + 1 };
        let filled = !self.find_text(SearchBox::NoteFind).is_empty();
        let row = || div().flex().items_center().gap(px(8.)).px(px(8.)).h(px(30.));
        let buttons = || div().flex().gap(px(4.)).flex_shrink_0();
        let count = div()
            .flex_shrink_0()
            .pl(px(8.))
            .text_size(theme.typography.ui_smaller)
            .text_color(theme.colors.text_muted)
            .child(format!("{place} / {count}"));
        let search = row()
            .child(self.find_field(SearchBox::NoteFind, theme, cx).when(filled, |el| el.child(count)))
            .child(
                buttons()
                    .child(self.nav_button("find-previous", "Anterior\nShift + F3", ObsidianIcon::ArrowUp, false, theme, cx, |shell, _, _, cx| {
                        shell.step_find(false, cx);
                    }))
                    .child(self.nav_button("find-next", "Siguiente\nF3", ObsidianIcon::ArrowDown, false, theme, cx, |shell, _, _, cx| {
                        shell.step_find(true, cx);
                    }))
                    .when(!reading, |el| {
                        let all = |shell: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| shell.mark_all_found(cx);
                        el.child(self.nav_button("find-all", "Buscar todo\nAlt + Enter", ObsidianIcon::TextSelect, false, theme, cx, all))
                    }),
            )
            .child(div().flex_shrink_0().when(reading, |el| el.ml(px(-4.))).child(self.nav_button(
                "find-close",
                "Salir de la búsqueda",
                ObsidianIcon::X,
                false,
                theme,
                cx,
                |shell, _, _, cx| {
                    shell.close_find(true);
                    cx.notify();
                },
            )));
        let replace = (open.replace && !reading).then(|| {
            row().child(self.find_field(SearchBox::NoteReplace, theme, cx)).child(
                buttons()
                    .child(self.nav_button("replace-one", "Reemplazar\nEnter", ObsidianIcon::Replace, false, theme, cx, |shell, _, _, cx| {
                        shell.replace_found(false, cx);
                    }))
                    .child(self.nav_button(
                        "replace-all",
                        "Reemplazar todas\nCtrl + Alt + Enter",
                        ObsidianIcon::ReplaceAll,
                        false,
                        theme,
                        cx,
                        |shell, _, _, cx| shell.replace_found(true, cx),
                    )),
            )
        });
        let bar = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .py(px(8.))
            .w_full()
            .mx_auto()
            .when(self.config.settings.readable_line_length, |el| el.max_w(theme.shell.file_line_width))
            .child(search)
            .children(replace);
        Some(div().flex_shrink_0().px(px(16.)).child(bar).into_any_element())
    }
}
