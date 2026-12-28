//! Properties block: YAML shown as rows and edited in place. Measurements in the spec, §10.

use super::*;
use super::side_panels::{turning_chevron, unfolding};
use crate::shell::dialogs::Question;
use super::date_field::DateField;
use crate::text_field::{FieldKey, LongText, TextField, TextPlace, move_by_lines, text_index};
// The cards of a board show it larger or smaller.
use rustdian_editor::px;

const KEY_WIDTH: f32 = 144.;
/// Same column in the narrower sidebar panel, §11.
const SIDE_KEY_WIDTH: f32 = 135.;
const EMPTY: &str = "Sin valor";
const CHOICES: &str = "property-choice-list";
/// The place of a row that is out of the list.
const DRAGGED: usize = 1023;

fn fold_key(tab: usize) -> String {
    format!("properties-{tab}")
}

impl AppShell {
    /// The lines of the header that are not shown in the text.
    pub(in crate::shell) fn properties_line_count(&self, tab: &TabItem) -> usize {
        let (editor, reading) = (&tab.editor, tab.view_mode == ViewMode::Reading);
        if self.knowledge.properties == PropertiesMode::Source || tab.source && !reading {
            return 0;
        }
        let bad = editor.bad_header.filter(|_| reading);
        let Some(end) = editor.frontmatter.as_ref().map(|frontmatter| frontmatter.span.end).or(bad) else {
            return 0;
        };
        let mut line = 0;
        while line < editor.doc.len_lines()
            && editor.doc.line_start_byte(line) < end
        {
            line += 1;
        }
        line
    }

    /// `side` renders the "Propiedades del archivo" panel instead of the block in the note.
    pub(in crate::shell) fn render_properties(
        &self,
        tab: &TabItem,
        side: bool,
        width: Pixels,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Nothing is measured before the first frame.
        let narrow = width > px(0.) && width < px(250.);
        if !side && self.knowledge.properties != PropertiesMode::Visible {
            return None;
        }
        let reading = tab.view_mode == ViewMode::Reading;
        if !side && tab.source && !reading {
            return None;
        }
        if tab.editor.bad_header.is_some() {
            return (side || reading).then(|| self.bad_properties(tab.id, side, theme, cx));
        }
        let editor = self
            .knowledge
            .property_editor
            .as_ref()
            .filter(|editor| editor.tab == tab.id && self.knowledge.property_side == side);
        let part = editor.filter(|editor| editor.key.is_none()).map(|editor| editor.part);
        let adding = editor.filter(|_| part == Some(Part::Key));
        let properties = tab
            .editor
            .frontmatter
            .as_ref()
            .map_or(&[][..], |frontmatter| &frontmatter.properties);
        if !side && properties.is_empty() && adding.is_none() && !self.is_new_note(tab.id) {
            return None;
        }
        let tab_id = tab.id;
        let folded = !side && self.knowledge.properties_folded.contains(&tab_id);
        let turning = self.folding(&fold_key(tab_id)).filter(|_| !side);
        let focus = theme.colors.background_modifier_border_focus;
        let mut block = div()
            .flex()
            .flex_col()
            .items_start()
            .capture_any_mouse_down(cx.listener(move |shell, _, _, _| {
                shell.knowledge.property_side = side;
            }))
            .map(|el| {
                if side {
                    el.text_size(px(13.)).line_height(px(16.9))
                } else {
                    el.ml(px(-4.)).mr(px(4.)).py(px(8.)).mb(px(32.)).text_size(px(14.)).line_height(px(21.))
                }
            })
            .when(!side, |el| el.child(
                div()
                    .id(("properties-heading", tab_id))
                    .group("properties-heading")
                    .relative()
                    .flex()
                    .items_center()
                    .h(px(27.2))
                    .px(px(4.))
                    .mb(px(8.))
                    .text_size(px(16.))
                    .line_height(px(19.2))
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        div()
                            .absolute()
                            .left(px(-16.))
                            .when(!folded, |el| {
                                el.invisible()
                                    .group_hover("properties-heading", |el| el.visible())
                            })
                            .child(turning_chevron(!folded, turning, px(10.), if folded { theme.colors.text_accent } else { theme.colors.text_faint })),
                    )
                    .when(part == Some(Part::Heading), |el| el.child(ring(px(2.), px(4.), focus)))
                    .child("Propiedades")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.finish_property_edit(cx);
                        shell.fold_properties(tab_id, !folded, cx);
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        shell.show_properties_menu(tab_id, event.position, cx);
                    })),
            ));
        let width = properties.first().and_then(|property| self.knowledge.property_places.borrow().get(&(tab_id, side, property.key.clone())).map(|place| place.size.width));
        let moving = turning.zip(width);
        if folded && moving.is_none() {
            return Some(block.into_any_element());
        }
        let mut rows = div().flex().flex_col().items_start().w_full();
        for index in self.rows_order(tab_id, side, properties) {
            let property = &properties[index];
            let editor = editor.filter(|editor| editor.key.as_ref() == Some(&property.key));
            rows = rows.child(self.property_row(tab, index, Some(property), editor, (side, narrow), theme, cx));
        }
        if adding.is_some() {
            rows = rows.child(self.property_row(tab, properties.len(), None, adding, (side, narrow), theme, cx));
        }
        let hover = theme.colors.background_modifier_hover;
        let text = theme.colors.text_normal;
        let rows = rows
                .child(
                    div()
                        .id(("property-add", tab_id))
                        .relative()
                        .when(part == Some(Part::Add), |el| el.child(ring(px(2.), px(3.), focus)))
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .h(px(if side { 24.9 } else { 29. }))
                        .mt(px(if side { 6.5 } else { 4. }))
                        .when(!side, |el| el.pt(px(2.)))
                        .pl(px(6.))
                        .pr(px(4.))
                        .rounded(px(5.))
                        .text_color(theme.colors.text_muted)
                        .group("property-add")
                        .hover(move |el| el.bg(hover))
                        .child(obsidian_icon(
                            ObsidianIcon::Plus,
                            px(if side { 14. } else { 16. }),
                            theme.colors.text_muted,
                        ))
                        .child(hover_text("property-add", text, || "Añadir propiedad"))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |shell, _, window, cx| {
                            window.focus(&shell.focus_handle);
                            shell.edit_property(tab_id, None, Part::Key, cx);
                        })),
                )
                .into_any_element();
        block = block.child(match moving {
            Some((turn, width)) => unfolding(rows, width, !folded, turn),
            None => rows,
        });
        Some(block.into_any_element())
    }

    pub(in crate::shell) fn fold_properties(&mut self, tab: usize, folded: bool, cx: &mut Context<Self>) {
        let changed = if folded { self.knowledge.properties_folded.insert(tab) } else { self.knowledge.properties_folded.remove(&tab) };
        if changed {
            self.animate_fold(fold_key(tab), cx);
        }
    }

    /// What is shown for a header that cannot be read.
    fn bad_properties(&self, tab: usize, side: bool, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (colors, hover) = (&theme.colors, theme.colors.background_modifier_hover);
        let error = colors.background_modifier_error;
        div()
            .w_full()
            .when(!side, |el| el.ml(px(-4.)).py(px(8.)).mb(px(32.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .w_full()
                    .px(px(8.))
                    .pt(px(5.))
                    .pb(px(3.))
                    .rounded(px(4.))
                    .bg(error.opacity(0.1))
                    .text_size(px(if side { 15. } else { 16. }))
                    .line_height(px(if side { 19.5 } else { 24. }))
                    .child(div().font_weight(FontWeight::MEDIUM).text_color(error).child("Propiedades inválidas"))
                    .child(
                        div()
                            .id(("properties-source", tab))
                            .group("properties-source")
                            .mt(px(if side { 6.5 } else { 7. }))
                            .pl(px(6.))
                            .pr(px(6.))
                            .py(px(4.))
                            .rounded(px(5.))
                            .text_size(px(if side { 13. } else { 14. }))
                            .line_height(px(if side { 16.9 } else { 21. }))
                            .text_color(colors.text_muted)
                            .hover(move |el| el.bg(hover))
                            .child(hover_text("properties-source", colors.text_normal, || "Mostrar fuente"))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                if let Some(tab) = shell.layout.find_tab_by_id_mut(tab) {
                                    tab.view_mode = ViewMode::LivePreview;
                                    tab.editor.doc.set_cursor_char(0, false);
                                }
                                shell.reset_caret_blink(cx);
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    /// The value being written in a cell of a base.
    pub(in crate::shell) fn property_cell(&self, note: &TabItem, property: &Property, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let kind = self.property_kind(property);
        let cell = |_: Part, id: &'static str, _: &mut Context<Self>| div().id(id).flex().items_center().min_h(px(31.)).cursor_text();
        self.property_value(note, 0, property, kind, self.knowledge.property_editor.as_ref(), false, cell, theme, cx)
    }

    /// The copy of a row that follows the pointer.
    pub(super) fn dragged_row(&self, tab: &TabItem, property: &Property, side: bool, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        self.property_row(tab, DRAGGED, Some(property), None, (side, false), theme, cx)
    }

    #[allow(clippy::too_many_arguments)]
    fn property_row(
        &self,
        tab: &TabItem,
        index: usize,
        property: Option<&Property>,
        editor: Option<&PropertyEditor>,
        (side, narrow): (bool, bool),
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab_id = tab.id;
        let kind = property.map_or(PropertyKind::Text, |property| self.property_kind(property));
        let chosen = property.and_then(|property| self.assigned_type(&property.key));
        let mismatch = chosen.filter(|chosen| *chosen != kind);
        let key = property.map(|property| property.key.clone());
        let part = editor.map(|editor| editor.part);
        let editing = theme.colors.background_modifier_hover;
        let outline = theme.colors.background_modifier_border_hover;
        let height = match kind {
            // The line under each row takes the pixel left.
            _ if side => px(28.),
            PropertyKind::Date | PropertyKind::DateTime | PropertyKind::Check | PropertyKind::Number => px(28.),
            _ => px(29.),
        };
        let typing_list = editor.filter(|editor| {
            editor.part == Part::Value && matches!(kind, PropertyKind::List | PropertyKind::Tags)
        });
        // The outline sits outside the row, so the border is compensated with a negative inset.
        let ring = if editor.is_some() { px(2.) } else { px(1.) };
        let dragged = index == DRAGGED;
        let (shift, hole) = key.as_ref().filter(|_| !dragged).map_or((px(0.), None), |key| self.row_shift(tab_id, side, key));
        if let Some(height) = hole {
            return div().flex_shrink_0().w_full().h(height).when(!side, |el| el.mb(px(3.))).rounded(px(5.)).bg(theme.colors.interactive_accent.opacity(0.3)).into_any_element();
        }
        let picked = self.knowledge.property_side == side
            && self.knowledge.property_editor.as_ref().is_some_and(|editor| editor.tab == tab_id)
            && key.as_ref().is_some_and(|key| self.knowledge.property_picks.contains(key));
        let (places, place) = (self.knowledge.property_places.clone(), key.clone().filter(|_| !dragged).map(|key| (tab_id, side, key)));
        let zoom = f32::from(px(1.));
        let (drag_key, menu_key) = (key.clone(), key.clone());
        let cell = |target: Part, id: &'static str, cx: &mut Context<Self>| {
            let key = key.clone();
            div()
                .id((id, (tab_id << 10) | index))
                .flex()
                .items_center()
                .min_h(height)
                // The browser rounds the half pixel down.
                .when(!side, |el| el.pt(px(2.)))
                .when(part == Some(target), |el| el.bg(editing))
                .cursor_text()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |shell, _, window, cx| {
                    window.focus(&shell.focus_handle);
                    shell.edit_property(tab_id, key.clone(), target, cx);
                }))
        };
        let icon_key = key.clone();
        let key_cell = cell(Part::Key, "property-key", cx)
            .flex_1()
            .min_w_0()
            .px(px(8.))
            .text_color(theme.colors.text_muted);
        let key_cell = match editor.filter(|editor| editor.part == Part::Key) {
            Some(editor) => key_cell
                .child(self.property_text_field(editor, theme, cx)),
            None => {
                let text = gpui::StyledText::new(key.clone().unwrap_or_default());
                let press = self.property_press(&text, tab_id, key.clone(), Part::Key, cx);
                key_cell.child(div().truncate().on_mouse_down(MouseButton::Left, press).child(text))
            }
        };
        div()
            .relative()
            .top(shift)
            .children(place.map(|place| gpui::canvas(move |bounds, _, _| { places.borrow_mut().insert(place, bounds); }, |_, _, _, _| {}).absolute().size_full()))
            .when(picked, |el| el.child(div().absolute().size_full().rounded(px(5.)).bg(theme.colors.color_accent.opacity(0.15))))
            .flex()
            .items_start()
            // Without room the value goes under the name.
            .when(narrow, |el| el.flex_col())
            .w_full()
            .min_h(height)
            .map(|el| {
                if side {
                    el.border_b_1().border_color(theme.colors.background_modifier_border)
                } else {
                    el.when(!dragged, |el| el.mb(px(3.)))
                }
            })
            .child(
                div()
                    .absolute()
                    .top(-ring)
                    .bottom(-ring)
                    .left(-ring)
                    .right(-ring)
                    .rounded(px(6.))
                    .map(|el| {
                        if editor.is_some() {
                            el.border_2().border_color(
                                if editor.is_some_and(|editor| editor.invalid) {
                                    theme.colors.background_modifier_error
                                } else {
                                    theme.colors.background_modifier_border_focus
                                },
                            )
                        } else {
                            el.border_1()
                                .border_color(gpui::transparent_black())
                                .when(!side && !dragged, |el| el.hover(move |el| el.border_color(outline)))
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_start()
                    .map(|el| match (narrow, side) {
                        (true, _) => el.w_full(),
                        (_, false) if dragged => el.w(px(135.)),
                        (false, true) => el.w(px(SIDE_KEY_WIDTH)),
                        (false, false) => el.w(px(KEY_WIDTH)),
                    })
                    .child(
                        div()
                            .id(("property-icon", (tab_id << 10) | index))
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .map(|el| if side { el.w(px(18.)).justify_center() } else { el.w(px(20.)).pl(px(4.)) })
                            .h(px(28.))
                            .child(obsidian_icon(
                                if key.as_deref() == Some("aliases") {
                                    ObsidianIcon::Forward
                                } else {
                                    chosen.unwrap_or(kind).icon()
                                },
                                px(if side { 14. } else { 16. }),
                                theme.colors.text_muted,
                            ))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                if let Some(key) = &drag_key {
                                    shell.press_property_row(tab_id, side, key, zoom, event.position);
                                }
                            }))
                            .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                                let Some(key) = menu_key.clone() else { return };
                                cx.stop_propagation();
                                window.focus(&shell.focus_handle);
                                let picks = std::mem::take(&mut shell.knowledge.property_picks);
                                shell.edit_property(tab_id, Some(key.clone()), Part::Row, cx);
                                shell.knowledge.property_picks = picks;
                                shell.show_property_menu(tab_id, key, event.position, cx);
                            }))
                            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, window, cx| {
                                if shell.knowledge.property_drag.as_ref().is_some_and(|drag| drag.moving) {
                                    return;
                                }
                                window.focus(&shell.focus_handle);
                                if let Some(key) = icon_key.clone()
                                    && !shell.pick_property(tab_id, &key, event.modifiers(), cx)
                                {
                                    shell.show_property_menu(tab_id, key, event.position(), cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(key_cell),
            )
            .child(div().flex().min_w_0().map(|el| if narrow { el.w_full().mt(px(-2.)).pl(px(if side { 18. } else { 22. })) } else { el.flex_1() }).child(match property {
                Some(property) => {
                    self.property_value(tab, index, property, kind, editor, side, cell, theme, cx)
                }
                None => cell(Part::Value, "property-value", cx)
                    .flex_1()
                    .px(px(8.))
                    .text_color(theme.colors.text_faint)
                    .child(EMPTY)
                    .into_any_element(),
            }))
            .when(typing_list.is_none(), |el| {
                el.children(editor.and_then(|_| self.property_choices_popup(theme, cx)))
            })
            .children(mismatch.zip(key).map(|(chosen, key)| self.mismatch_button((tab_id, index), key, chosen, theme, cx)))
            .into_any_element()
    }

    /// Tells that the value is not of the type chosen for the property, and offers to adapt it.
    fn mismatch_button(&self, row: (usize, usize), key: String, chosen: PropertyKind, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        const TIP: &str = "property-mismatch";
        let orange = theme.colors.text_warning;
        let label = if key == "aliases" { "Alias" } else { chosen.label() };
        let over = self.knowledge.mismatch_over == Some(row) && self.hovered_tooltip == Some(TIP) && self.popup_menu.is_none();
        div().absolute().right(px(2.)).top(px(2.)).bottom(px(2.)).child(
            div()
                .id((TIP, (row.0 << 10) | row.1))
                .flex()
                .items_center()
                .h_full()
                .px(px(6.))
                .rounded(theme.radius.s)
                .hover(move |el| el.bg(orange.opacity(0.15)))
                .child(obsidian_icon(ObsidianIcon::AlertTriangle, px(16.), orange))
                .on_hover(cx.listener(move |shell, inside: &bool, _, cx| {
                    if *inside {
                        shell.knowledge.mismatch_over = Some(row);
                    }
                    shell.set_hovered_tooltip(TIP, *inside, cx);
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |shell, _, window, cx| {
                    window.focus(&shell.focus_handle);
                    shell.edit_property(row.0, Some(key.clone()), Part::Row, cx);
                    shell.ask_to_adapt(row.0, &key, cx);
                    if let Some(dialog) = &mut shell.dialog {
                        dialog.pressed = true;
                    }
                }))
                .when(over, |el| el.child(render_anchored_tooltip(TIP, format!("Error de tipeo, se esperaba {label}"), TooltipPlacement::Bottom, theme))),
        )
    }

    fn ask_to_adapt(&mut self, tab: usize, key: &str, cx: &mut Context<Self>) {
        let (Some(property), Some(to)) = (self.find_property(tab, key), self.assigned_type(key)) else { return };
        let from = PropertyKind::of(&property.value).name();
        let to = if key == "aliases" { "aliases" } else { to.name() };
        self.ask(Question::Adapt { tab, key: key.to_owned(), from, to }, cx);
    }

    /// Shows the value as the type chosen for the property. The note only changes once it is edited or left.
    pub(in crate::shell) fn adapt_property(&mut self, tab: usize, key: String, cx: &mut Context<Self>) {
        let Some(property) = self.find_property(tab, &key) else { return };
        self.knowledge.adapted = Some(Adapted { tab, key: key.clone(), value: property.value });
        self.focus_property(tab, Some(key), Part::Value, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn property_value(
        &self,
        tab: &TabItem,
        index: usize,
        property: &Property,
        kind: PropertyKind,
        editor: Option<&PropertyEditor>,
        side: bool,
        cell: impl Fn(Part, &'static str, &mut Context<Self>) -> gpui::Stateful<gpui::Div>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab_id = tab.id;
        let source = tab.file_path.clone();
        let accent = theme.colors.interactive_accent;
        let typing = editor.filter(|editor| editor.part == Part::Value);
        let base = cell(Part::Value, "property-value", cx)
            .flex_1()
            .min_w_0()
            .px(px(8.))
            .text_color(theme.colors.text_normal);
        match kind {
            PropertyKind::Check => {
                let checked = is_true(&property.value);
                let key = property.key.clone();
                div()
                    .flex()
                    .flex_1()
                    .child(
                        div()
                            .id(("property-check", (tab_id << 10) | index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .mx(px(8.))
                            .mt(px(6.))
                            .size(px(16.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if checked {
                                accent
                            } else {
                                theme.colors.text_faint
                            })
                            .when(checked, |el| {
                                el.bg(accent).child(obsidian_icon(
                                    ObsidianIcon::CheckboxMark,
                                    px(10.4),
                                    theme.colors.background_primary,
                                ))
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |shell, _, window, cx| {
                                window.focus(&shell.focus_handle);
                                shell.edit_property(tab_id, Some(key.clone()), Part::Row, cx);
                                shell.set_property_value(tab_id, &key, (!checked).into(), cx);
                            })),
                    )
                    .into_any_element()
            }
            PropertyKind::List | PropertyKind::Tags => {
                let items = list_items(&property.value);
                let popup = typing.and_then(|_| self.property_choices_popup(theme, cx));
                let tags = kind == PropertyKind::Tags;
                let color = if tags { theme.colors.text_accent } else { theme.colors.text_normal };
                base.flex_wrap()
                    .gap(px(6.))
                    .py(px(4.))
                    .children(items.iter().enumerate().map(|(position, item)| {
                        let selected =
                            editor.is_some_and(|editor| editor.part == Part::Pill(position));
                        let (label, link) = if property.key == "aliases" {
                            (item.clone(), None)
                        } else {
                            link_label(item)
                        };
                        let source = source.clone();
                        let key = property.key.clone();
                        div()
                            .id(("property-pill", (tab_id << 20) | (index << 10) | position))
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .h(px(if side { 20. } else { 21. }))
                            .rounded_full()
                            .when(tags, |el| el.pl(px(9.1)).pr(px(6.)).bg(accent.opacity(0.1)))
                            .when(selected, |el| el.bg(accent.opacity(0.2)))
                            .text_color(color)
                            .line_height(px(14.))
                            .child(div().child(label).when_some(link, |el, link| {
                                el.relative().child(preview_spot(LinkFrom::Properties, Goal::Link(source.clone(), link.clone()), cx)).text_color(theme.colors.text_accent).underline().cursor_pointer().on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |shell, _, _, cx| {
                                        cx.stop_propagation();
                                        shell.navigate_wikilink(source.as_deref(), &link, cx);
                                    }),
                                )
                            }))
                            .child(
                                div()
                                    .id("remove")
                                    .cursor_pointer()
                                    .child(obsidian_icon(
                                        ObsidianIcon::X,
                                        px(14.),
                                        if tags { color } else { theme.colors.text_faint },
                                    ))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |shell, _, _, cx| {
                                        cx.stop_propagation();
                                        shell.remove_list_item(tab_id, &key, position, cx);
                                    })),
                            )
                    }))
                    .map(|el| match typing {
                        Some(editor) => el.child(
                            div()
                                .relative()
                                .flex_1()
                                .min_w(px(40.))
                                .child(self.property_text_field(editor, theme, cx))
                                .children(popup),
                        ),
                        None if items.is_empty() => {
                            el.child(div().text_color(theme.colors.text_faint).child(EMPTY))
                        }
                        None => el,
                    })
                    .into_any_element()
            }
            PropertyKind::Date | PropertyKind::DateTime => {
                let editing = typing.and_then(|editor| editor.date.clone());
                let stored = || kind.date_field(&property.value);
                let field = editing.clone().unwrap_or_else(stored);
                let day = field.value().and_then(|text| text.get(..10).map(str::to_owned));
                let colors = theme.colors.clone();
                let dark = theme.mode == ThemeMode::Dark;
                let calendar = typing.and_then(|_| self.render_calendar(field.day(), theme, cx));
                let key = property.key.clone();
                // The selection and the ring of the system, which the original keeps here.
                let (chosen, chosen_text, ring) = match dark {
                    true => (gpui::rgb(0x99C8FF), gpui::black(), gpui::rgb(0x959595)),
                    false => (gpui::rgb(0x3064CE), gpui::white(), gpui::rgb(0xE9C277)),
                };
                let on_button = editing.as_ref().is_some_and(DateField::on_button);
                let parts = field.shown().into_iter().enumerate().map(|(at, (text, filled, on, after))| {
                    let on = on && editing.is_some();
                    let color = match (on, filled) {
                        (true, true) => chosen_text,
                        (_, false) if editing.is_none() => colors.text_faint,
                        _ => colors.text_normal,
                    };
                    let key = key.clone();
                    let text_is_pair = text.len() == 2;
                    let part = div()
                        .px(px(1.))
                        .whitespace_nowrap()
                        .h(px(19.))
                        .line_height(px(19.))
                        .text_color(color)
                        .when(on, |el| el.bg(chosen))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, window, cx| {
                            cx.stop_propagation();
                            window.focus(&shell.focus_handle);
                            shell.edit_property(tab_id, Some(key.clone()), Part::Value, cx);
                            shell.knowledge.calendar = None;
                            if let Some(date) = shell.knowledge.property_editor.as_mut().and_then(|editor| editor.date.as_mut()) {
                                date.select(at);
                            }
                            cx.notify();
                        }))
                        .child(text);
                    // The separators of the original are a little narrower than their text.
                    let gap = match after {
                        "/" => 5.,
                        ", " => 7.,
                        ":" => 4.,
                        " " => 3.,
                        _ => 0.,
                    };
                    let after = div().w(px(gap)).h(px(19.)).line_height(px(19.)).whitespace_nowrap().text_color(colors.text_faint).child(after);
                    div().flex().flex_shrink_0().child(part.when(filled && text_is_pair, |el| el.w(px(20.)))).child(after)
                });
                let parts = tabular(div()).flex().ml(px(4.)).mt(px(1.)).min_w_0().overflow_hidden().children(parts.collect::<Vec<_>>());
                let glyph = date_glyph(theme.colors.text_muted.opacity(0.76))
                    .when(on_button, |el| {
                        el.child(div().absolute().left(px(-3.)).top(px(-1.)).size(px(18.)).border_2().border_color(ring))
                    })
                    .id(("property-calendar", (tab_id << 10) | index))
                    .cursor_pointer()
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        cx.stop_propagation();
                        window.focus(&shell.focus_handle);
                        shell.open_calendar(tab_id, &key, cx);
                    }));
                base.relative()
                    .pl(px(7.))
                    .when(side, |el| el.pr(px(6.)))
                    .child(glyph)
                    .children(calendar)
                    .child(parts)
                    .when_some(day.filter(|_| kind == PropertyKind::Date), |el, day| {
                        let hover = theme.colors.background_modifier_hover;
                        el.child(
                            div()
                                .id(("property-day", (tab_id << 10) | index))
                                .relative()
                                .child(preview_spot(LinkFrom::Properties, Goal::Link(source.clone(), day.clone()), cx))
                                .flex_shrink_0()
                                .ml(px(if side { 5.5 } else { 8. }))
                                .p(px(4.))
                                .rounded(px(4.))
                                .cursor_pointer()
                                .hover(move |el| el.bg(hover))
                                .child(obsidian_icon(
                                    ObsidianIcon::Link,
                                    px(14.),
                                    theme.colors.text_muted,
                                ))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |shell, _, _, cx| {
                                    cx.stop_propagation();
                                    shell.navigate_wikilink(source.as_deref(), &day, cx);
                                })),
                        )
                    })
                    .into_any_element()
            }
            PropertyKind::Yaml => base
                .text_color(theme.colors.text_warning)
                .child(div().min_w_0().truncate().child(as_json(&property.value)))
                .into_any_element(),
            PropertyKind::Text | PropertyKind::Number => match typing {
                Some(editor) => base
                    .when(kind == PropertyKind::Text, |el| el.py(px(4.)))
                    .child(self.property_text_field(editor, theme, cx))
                    .into_any_element(),
                None => {
                    let text = property_text(&kind.convert(&property.value));
                    let (label, link) = link_label(&text);
                    if label.is_empty() {
                        return base
                            .child(div().text_color(theme.colors.text_faint).child(EMPTY))
                            .into_any_element();
                    }
                    let linked = link.is_some();
                    let label = gpui::StyledText::new(label);
                    let press = self.property_press(&label, tab_id, Some(property.key.clone()), Part::Value, cx);
                    base.group("property-value").when(kind == PropertyKind::Text, |el| el.py(px(4.)))
                        // Without a width of its own, a tight pane wraps the text at every letter.
                        .child(div().map(|el| if linked { el.flex_shrink_0().max_w_full() } else { el.flex_1().min_w_0().on_mouse_down(MouseButton::Left, press) }).child(label).when_some(link, |el, link| {
                        el.relative().child(preview_spot(LinkFrom::Properties, Goal::Link(source.clone(), link.clone()), cx)).text_color(theme.colors.text_accent)
                            .underline()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |shell, _, _, cx| {
                                    cx.stop_propagation();
                                    shell.navigate_wikilink(source.as_deref(), &link, cx);
                                }),
                            )
                    }))
                    .when(linked, |el| {
                        el.child(
                            div()
                                .ml_auto()
                                .invisible()
                                .group_hover("property-value", |el| el.visible())
                                .child(obsidian_icon(
                                    ObsidianIcon::Pencil,
                                    px(14.),
                                    theme.colors.text_muted,
                                )),
                        )
                    })
                    .into_any_element()
                }
            },
        }
    }

    fn show_property_menu(&mut self, tab: usize, key: String, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(property) = self.find_property(tab, &key) else { return };
        let types = self.type_items(&key, self.property_kind(&property), Self::set_property_type);
        let items = vec![
            Some(MenuItem::new("Tipo de propiedad", Some(ObsidianIcon::Info), |_, _, _| {}).submenu(types)),
            Some(MenuItem::new("Cortar", Some(ObsidianIcon::Scissors), |shell, _, cx| {
                shell.copy_property(cx);
                shell.delete_picked_properties(cx);
            })),
            Some(MenuItem::new("Copiar", Some(ObsidianIcon::Copy), |shell, _, cx| shell.copy_property(cx))),
            Some(MenuItem::new("Pegar", Some(ObsidianIcon::ClipboardCheck), |shell, _, cx| shell.paste_property(cx))),
            None,
            Some(MenuItem::new("Eliminar", Some(ObsidianIcon::Trash2), move |shell, _, cx| shell.delete_properties(vec![key.clone()], cx)).danger()),
        ];
        self.show_menu(position, items, cx);
    }

    /// The types to choose for a property; those with a fixed one only show it.
    pub(in crate::shell) fn type_items(
        &self,
        key: &str,
        automatic: PropertyKind,
        choose: impl Fn(&mut Self, String, Option<PropertyKind>, &mut Context<Self>) + Copy + 'static,
    ) -> Vec<Option<MenuItem>> {
        let (fixed, chosen) = (fixed_type(key), self.assigned_type(key));
        let item = |label: String, icon, kind: Option<PropertyKind>| {
            let key = key.to_owned();
            MenuItem::new(label, Some(icon), move |shell: &mut Self, _, cx| choose(shell, key.clone(), kind, cx))
        };
        let mut items = Vec::new();
        if fixed.is_none() {
            let label = if chosen.is_some() { "Automático".to_owned() } else { format!("Automático ({})", automatic.label()) };
            items.push(item(label, ObsidianIcon::Loader, None).checked(chosen.is_none()));
        }
        let alias = key == "aliases";
        if alias {
            items.push(item("Alias".into(), ObsidianIcon::Forward, None).checked(true));
        }
        for kind in PropertyKind::CHOICES {
            if kind == PropertyKind::Text && fixed == Some(PropertyKind::Tags) {
                items.push(item(PropertyKind::Tags.label().into(), PropertyKind::Tags.icon(), None).checked(true));
            }
            items.push(item(kind.label().into(), kind.icon(), Some(kind)).checked(!alias && chosen == Some(kind)));
        }
        items.into_iter().map(|item| Some(item.disabled(fixed.is_some()))).collect()
    }
}

/// The type of the properties that Obsidian itself uses.
pub(super) fn fixed_type(key: &str) -> Option<PropertyKind> {
    match key {
        "tags" => Some(PropertyKind::Tags),
        "aliases" | "cssclasses" => Some(PropertyKind::List),
        _ => None,
    }
}

/// A value that is shown, but not yet kept, as the type chosen for its property.
pub(super) struct Adapted {
    tab: usize,
    key: String,
    value: PropertyValue,
}

/// What the keyboard is acting on inside a property row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::shell) enum Part {
    /// "Propiedades" and "Añadir propiedad", which are of no row.
    Heading,
    Add,
    Row,
    Key,
    Value,
    Pill(usize),
}

pub(in crate::shell) struct PropertyEditor {
    pub tab: usize,
    /// `None` while a new property has no name yet.
    pub key: Option<String>,
    pub part: Part,
    pub field: TextField,
    /// Instead of the text, in a date.
    date: Option<DateField>,
    /// Where the text was drawn, for the keys that go by lines.
    layout: TextPlace,
    choice: usize,
    /// Keeps the suggestion list closed until the text changes.
    dismissed: bool,
    invalid: bool,
}

impl PropertyEditor {
    /// Moves the caret by the lines that are seen. `false` for the keys that are not for that.
    fn move_by_lines(&mut self, key: &str, extend: bool, whole: bool) -> bool {
        let Some(layout) = self.layout.borrow().clone() else { return false };
        move_by_lines(&mut self.field, &layout, key, extend, whole, false)
    }

    fn insert(&mut self, text: &str) {
        self.field.insert(text);
        self.text_changed();
    }

    fn text_changed(&mut self) {
        self.choice = 0;
        self.dismissed = false;
    }

}

pub(in crate::shell) struct PropertyChoice {
    text: String,
    matched: Vec<usize>,
    icon: Option<ObsidianIcon>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::shell) enum PropertyKind {
    Text,
    List,
    Number,
    Check,
    Date,
    DateTime,
    Tags,
    Yaml,
}

impl PropertyKind {
    /// The name of the type in `types.json`.
    pub(in crate::shell) fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::List => "multitext",
            Self::Number => "number",
            Self::Check => "checkbox",
            Self::Date => "date",
            Self::DateTime => "datetime",
            Self::Tags => "tags",
            Self::Yaml => "unknown",
        }
    }

    pub(in crate::shell) fn from_name(name: &str) -> Option<Self> {
        if name == "aliases" {
            return Some(Self::List);
        }
        [Self::Tags].into_iter().chain(Self::CHOICES).find(|kind| kind.name() == name)
    }

    /// Types offered by the menu, in its order.
    pub(in crate::shell) const CHOICES: [Self; 6] = [
        Self::Check,
        Self::Date,
        Self::DateTime,
        Self::List,
        Self::Number,
        Self::Text,
    ];

    pub(in crate::shell) fn label(self) -> &'static str {
        match self {
            Self::Text => "Texto",
            Self::List => "Lista",
            Self::Number => "Número",
            Self::Check => "Casilla de verificación",
            Self::Date => "Fecha",
            Self::DateTime => "Fecha y hora",
            Self::Tags => "Etiquetas",
            Self::Yaml => "Desconocido",
        }
    }

    pub(in crate::shell) fn icon(self) -> ObsidianIcon {
        match self {
            Self::Text => ObsidianIcon::TextLines,
            Self::Yaml => ObsidianIcon::FileQuestion,
            Self::List => ObsidianIcon::List,
            Self::Number => ObsidianIcon::Binary,
            Self::Check => ObsidianIcon::SquareCheck,
            Self::Date => ObsidianIcon::Calendar,
            Self::DateTime => ObsidianIcon::Clock,
            Self::Tags => ObsidianIcon::Tags,
        }
    }

    /// What the value looks like.
    pub(super) fn of(value: &PropertyValue) -> Self {
        match value {
            PropertyValue::Bool(_) => Self::Check,
            PropertyValue::Number(_) => Self::Number,
            PropertyValue::Sequence(_) if Self::List.holds(value) => Self::List,
            PropertyValue::String(text) if iso_date(text) && text.len() == 10 => Self::Date,
            PropertyValue::String(text)
                // With seconds it is a text.
                if iso_date(text) && text.len() == 16 && text.as_bytes()[10] == b'T' =>
            {
                Self::DateTime
            }
            PropertyValue::String(_) | PropertyValue::Null => Self::Text,
            _ => Self::Yaml,
        }
    }

    /// Whether the value can be shown and edited as this type without changing it.
    fn holds(self, value: &PropertyValue) -> bool {
        match (self, value) {
            (Self::Yaml, _) | (_, PropertyValue::Null) => true,
            (Self::List | Self::Tags, PropertyValue::Sequence(items)) => items.iter().all(|item| item.is_string() || item.is_null()),
            (Self::Text | Self::List | Self::Tags, value) => value.is_string(),
            (Self::Number, value) => value.is_number(),
            (Self::Check, value) => value.is_bool(),
            (Self::Date | Self::DateTime, value) => value.as_str().is_some_and(|text| text.is_empty() || iso_date(text)),
        }
    }

    fn date_field(self, value: &PropertyValue) -> DateField {
        DateField::new(self.convert(value).as_str().unwrap_or_default(), self == Self::DateTime)
    }

    /// The value as one of this type.
    fn convert(self, value: &PropertyValue) -> PropertyValue {
        let text = property_text(value);
        match self {
            Self::List | Self::Tags => PropertyValue::Sequence(list_items(value).into_iter().map(Into::into).collect()),
            Self::Text | Self::Yaml => {
                if text.is_empty() {
                    PropertyValue::Null
                } else {
                    text.into()
                }
            }
            Self::Check => is_true(value).into(),
            Self::Number => parse_number(&text).unwrap_or(PropertyValue::Null),
            Self::Date => match text.get(..10).filter(|day| iso_date(day)) {
                Some(day) => day.into(),
                None => PropertyValue::Null,
            },
            Self::DateTime if iso_date(&text) && text.len() == 10 => format!("{text}T00:00:00").into(),
            Self::DateTime if iso_date(&text) => value.clone(),
            Self::DateTime => PropertyValue::Null,
        }
    }
}

fn property_text(value: &PropertyValue) -> String {
    match value {
        PropertyValue::Null => String::new(),
        PropertyValue::Bool(value) => value.to_string(),
        PropertyValue::String(value) => value.clone(),
        PropertyValue::Number(value) => value.to_string(),
        PropertyValue::Sequence(values) => values
            .iter()
            .map(property_text)
            .collect::<Vec<_>>()
            .join(","),
        // Obsidian writes "[object Object]" here, which loses the value.
        PropertyValue::Mapping(_) => as_json(value),
        PropertyValue::Tagged(value) => property_text(&value.value),
    }
}

pub(super) fn same_name(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

fn as_json(value: &PropertyValue) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// Whether a value shown as a box has the mark.
fn is_true(value: &PropertyValue) -> bool {
    match value {
        PropertyValue::Null => false,
        PropertyValue::Bool(value) => *value,
        PropertyValue::Number(value) => value.as_f64().is_some_and(|value| value != 0. && !value.is_nan()),
        PropertyValue::String(text) => !text.is_empty(),
        _ => true,
    }
}

pub(super) fn iso_date(value: &str) -> bool {
    let Some(date) = value.get(..10) else {
        return false;
    };
    let parts = date.split('-').collect::<Vec<_>>();
    parts.len() == 3
        && parts[0].len() == 4
        && parts[1].len() == 2
        && parts[2].len() == 2
        && parts[0].bytes().all(|byte| byte.is_ascii_digit())
        && parts[1]
            .parse::<u8>()
            .is_ok_and(|month| (1..=12).contains(&month))
        && parts[2]
            .parse::<u8>()
            .is_ok_and(|day| (1..=31).contains(&day))
}

/// Same-width digits, as in the date field and the status bar.
pub(in crate::shell) fn tabular(mut el: gpui::Div) -> gpui::Div {
    let features = gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)]));
    el.text_style().get_or_insert_default().font_features = Some(features);
    el
}

/// The native picker glyph, in a box that leaves the text where the 12 px sheet does.
fn date_glyph(color: Hsla) -> gpui::Div {
    let icon = obsidian_icon(ObsidianIcon::DatePicker, px(16.), color).w(px(14.));
    div().relative().flex_shrink_0().w(px(13.)).h(px(16.)).child(icon.absolute().left(px(-1.)).top(px(-1.)))
}

fn list_items(value: &PropertyValue) -> Vec<String> {
    match value {
        PropertyValue::Null => Vec::new(),
        PropertyValue::Sequence(values) => values.iter().filter(|value| !value.is_null()).map(property_text).collect(),
        PropertyValue::String(text) if text.is_empty() => Vec::new(),
        value => vec![property_text(value)],
    }
}

fn parse_number(text: &str) -> Option<PropertyValue> {
    rustdian_core::knowledge::parse_property_value(text.trim())
        .ok()
        .filter(PropertyValue::is_number)
}

/// Display text and target when the whole value is one wikilink.
fn link_label(text: &str) -> (String, Option<String>) {
    let link = rustdian_core::knowledge::parse_wikilinks(text)
        .into_iter()
        .find(|link| link.range == (0..text.len()));
    match link {
        Some(link) => (
            link.alias.unwrap_or_else(|| link.target.clone()),
            Some(link.target),
        ),
        None => (text.to_owned(), None),
    }
}

impl AppShell {
    /// The type chosen for a property of this name.
    pub(super) fn assigned_type(&self, key: &str) -> Option<PropertyKind> {
        let mut types = self.knowledge.property_types.iter();
        fixed_type(key).or_else(|| types.find(|(name, _)| same_name(name, key)).map(|(_, kind)| *kind))
    }

    /// The type that a value is shown as: the one chosen for its name, if it can be.
    pub(in crate::shell) fn property_kind(&self, property: &Property) -> PropertyKind {
        let adapted = self.knowledge.adapted.as_ref().is_some_and(|adapted| {
            adapted.key == property.key && adapted.value == property.value && self.with_note(adapted.tab, |_| ()).is_some()
        });
        match self.assigned_type(&property.key) {
            Some(kind) if adapted || kind.holds(&property.value) => kind,
            _ if property.value.is_null() => self.knowledge.property_seen.get(&property.key.to_lowercase()).copied().unwrap_or(PropertyKind::Text),
            _ => PropertyKind::of(&property.value),
        }
    }

    /// The icon of the properties with a name.
    pub(in crate::shell) fn property_icon(&self, name: &str) -> ObsidianIcon {
        if name.eq_ignore_ascii_case("aliases") {
            return ObsidianIcon::Forward;
        }
        self.property_kind(&Property { key: name.to_owned(), value: PropertyValue::Null }).icon()
    }

    /// The type of a name in the whole vault: the chosen one, or that of the first value.
    pub(super) fn vault_kind(&self, property: &Property) -> PropertyKind {
        self.assigned_type(&property.key).unwrap_or_else(|| PropertyKind::of(&property.value))
    }

    /// Remembers the type of the values in the vault, which an empty property takes.
    pub(super) fn remember_property_types(&mut self) {
        let index = self.knowledge.index.clone();
        let seen = index.properties().filter(|property| !property.value.is_null());
        self.knowledge.property_seen.extend(seen.map(|property| (property.key.to_lowercase(), PropertyKind::of(&property.value))));
    }

    fn property_text_field(&self, editor: &PropertyEditor, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        if editor.field.lines {
            return self.property_long_text(editor, theme, cx);
        }
        let text = self.field_text("property-field", &editor.field, "", true, theme, cx, |shell| {
            shell.knowledge.property_editor.as_mut().map(|editor| &mut editor.field)
        });
        div().flex_1().min_w_0().child(text).into_any_element()
    }

    /// Text that wraps, with its caret and its selection.
    fn property_long_text(&self, editor: &PropertyEditor, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let text = LongText {
            field: editor.field.clone(),
            place: editor.layout.clone(),
            centered: false,
            caret_visible: self.caret_visible,
            caret_color: theme.colors.caret_color,
            selection_color: theme.colors.selection_background,
            on_press: Rc::new(move |at, extend, clicks, _, cx| {
                view.update(cx, |shell, cx| {
                    if let Some(editor) = &mut shell.knowledge.property_editor {
                        editor.field.press(at, extend, clicks);
                        shell.reset_caret_blink(cx);
                        cx.notify();
                    }
                })
            }),
        };
        text.render().flex_1().min_w_0().into_any_element()
    }

    /// Starts editing with the caret at the letter pressed.
    fn property_press(
        &self,
        text: &gpui::StyledText,
        tab: usize,
        key: Option<String>,
        part: Part,
        cx: &mut Context<Self>,
    ) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
        let layout = text.layout().clone();
        cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
            cx.stop_propagation();
            window.focus(&shell.focus_handle);
            shell.edit_property(tab, key.clone(), part, cx);
            let editor = shell.knowledge.property_editor.as_mut().filter(|editor| editor.part == part);
            if let Some(editor) = editor {
                editor.field.press(text_index(&layout, event.position, false), false, event.click_count);
            }
        })
    }

    fn find_property(&self, tab: usize, key: &str) -> Option<Property> {
        self.properties_of(tab).into_iter().find(|property| property.key == key)
    }

    pub(super) fn properties_of(&self, tab: usize) -> Vec<Property> {
        let found = self.with_note(tab, |tab| tab.editor.frontmatter.as_ref().map(|frontmatter| frontmatter.properties.clone()));
        found.flatten().unwrap_or_default()
    }

    pub(in crate::shell) fn editing_property(&self) -> bool {
        self.knowledge.property_editor.is_some()
    }

    pub(in crate::shell) fn set_properties_mode(
        &mut self,
        mode: PropertiesMode,
        cx: &mut Context<Self>,
    ) {
        self.finish_property_edit(cx);
        self.change_settings(cx, |settings| settings.properties = mode);
        self.knowledge.properties = mode;
        if let Some(tab) = self.layout.active_tab_mut()
            && mode == PropertiesMode::Source
        {
            tab.editor.reveal_line(0);
        }
        cx.notify();
    }

    pub(in crate::shell) fn add_property(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self
            .layout
            .active_tab()
            .filter(|tab| tab.kind == TabKind::MarkdownFile)
        else {
            return;
        };
        let id = tab.id;
        if rustdian_core::knowledge::parse_frontmatter(&tab.editor.doc.text()).is_err() {
            self.set_properties_mode(PropertiesMode::Source, cx);
            if let Some(tab) = self.layout.active_tab_mut() {
                tab.view_mode = ViewMode::LivePreview;
            }
            self.explorer.status_notice =
                Some("Corregí el YAML antes de añadir una propiedad.".into());
            return;
        }
        self.knowledge.properties = PropertiesMode::Visible;
        self.knowledge.property_side = false;
        self.knowledge.properties_folded.remove(&id);
        self.edit_property(id, None, Part::Key, cx);
    }

    pub(in crate::shell) fn add_alias(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.layout.active_tab().filter(|tab| tab.kind == TabKind::MarkdownFile).map(|tab| tab.id) else { return };
        let empty = || Property { key: "aliases".into(), value: PropertyValue::Null };
        if self.find_property(id, "aliases").is_none() && !self.change_properties(id, cx, |all| all.push(empty())) {
            // The block cannot be read: this explains it.
            return self.add_property(cx);
        }
        self.knowledge.properties = PropertiesMode::Visible;
        self.knowledge.property_side = false;
        self.knowledge.properties_folded.remove(&id);
        self.edit_property(id, Some("aliases".into()), Part::Value, cx);
    }

    pub(in crate::shell) fn clear_properties(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.layout.active_tab().filter(|tab| tab.kind == TabKind::MarkdownFile).map(|tab| tab.id) {
            self.finish_property_edit(cx);
            self.change_properties(id, cx, Vec::clear);
        }
    }

    pub(in crate::shell) fn edit_property(
        &mut self,
        tab: usize,
        key: Option<String>,
        part: Part,
        cx: &mut Context<Self>,
    ) {
        if self.knowledge.property_editor.as_ref().is_some_and(|editor| {
            editor.tab == tab && editor.key == key && editor.part == part
        }) {
            return;
        }
        self.finish_property_edit(cx);
        self.focus_property(tab, key, part, cx);
        if let Some(editor) = &mut self.knowledge.property_editor {
            editor.field.go(editor.field.text().len(), false);
        }
    }

    /// Moves the keyboard to a part of a row, discarding whatever was typed before.
    pub(super) fn focus_property(
        &mut self,
        tab: usize,
        key: Option<String>,
        part: Part,
        cx: &mut Context<Self>,
    ) {
        let property = key.as_ref().and_then(|key| self.find_property(tab, key));
        if key.is_some() && property.is_none() {
            self.knowledge.property_editor = None;
            return;
        }
        let kind = property.as_ref().map(|property| self.property_kind(property));
        // Nested YAML is edited in source mode.
        let part = match (part, kind) {
            (Part::Value, Some(PropertyKind::Yaml)) => Part::Row,
            (Part::Value, None) => Part::Key,
            (part, _) => part,
        };
        let date = match (part, kind, &property) {
            (Part::Value, Some(kind @ (PropertyKind::Date | PropertyKind::DateTime)), Some(property)) => {
                Some(kind.date_field(&property.value))
            }
            _ => None,
        };
        let input = match (part, property) {
            (Part::Key, _) => key.clone().unwrap_or_default(),
            (Part::Value, Some(property)) => match kind {
                Some(PropertyKind::Check | PropertyKind::List | PropertyKind::Tags | PropertyKind::Date | PropertyKind::DateTime) => String::new(),
                Some(kind) => property_text(&kind.convert(&property.value)),
                None => String::new(),
            },
            _ => String::new(),
        };
        let mut field = TextField::new(input);
        field.lines = part == Part::Value && kind == Some(PropertyKind::Text);
        if part == Part::Value {
            field.select_all();
        }
        if part != Part::Row {
            self.knowledge.property_picks.clear();
        }
        self.knowledge.calendar = None;
        self.knowledge.property_editor = Some(PropertyEditor {
            tab,
            key,
            part,
            field,
            date,
            layout: Default::default(),
            choice: 0,
            dismissed: false,
            invalid: false,
        });
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Leaves the block, keeping what was typed when it is valid.
    pub(in crate::shell) fn finish_property_edit(&mut self, cx: &mut Context<Self>) {
        if self.knowledge.property_editor.is_some() {
            self.commit_property(cx);
            self.knowledge.property_editor = None;
            self.knowledge.property_picks.clear();
            self.knowledge.calendar = None;
            cx.notify();
        }
    }

    fn open_calendar(&mut self, tab: usize, key: &str, cx: &mut Context<Self>) {
        self.edit_property(tab, Some(key.to_owned()), Part::Value, cx);
        let typed = self.knowledge.property_editor.as_ref().and_then(|editor| editor.date.as_ref()?.day());
        // A time that was typed is kept with the day that is picked.
        if typed.is_some() {
            self.commit_property(cx);
        }
        self.knowledge.calendar = Some(calendar::Calendar::new(typed));
        cx.notify();
    }

    /// Stores a day of the calendar, or empties the property. A time already there is kept.
    pub(super) fn pick_date(&mut self, day: Option<chrono::NaiveDate>, cx: &mut Context<Self>) {
        self.knowledge.calendar = None;
        let Some((tab, key)) = self.knowledge.property_editor.as_ref().and_then(|editor| Some((editor.tab, editor.key.clone()?))) else {
            return;
        };
        let Some(property) = self.find_property(tab, &key) else { return };
        let value = match day {
            None => PropertyValue::Null,
            Some(day) if self.property_kind(&property) == PropertyKind::DateTime => {
                let time = property.value.as_str().filter(|text| text.get(..10).is_some_and(iso_date)).and_then(|text| text.get(11..16).and(text.get(10..)));
                format!("{day}{}", time.unwrap_or("T00:00:00")).into()
            }
            Some(day) => day.to_string().into(),
        };
        self.set_property_value(tab, &key, value, cx);
        self.focus_property(tab, Some(key), Part::Value, cx);
    }

    pub(in crate::shell) fn handle_property_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let active = self.layout.active_tab().map(|tab| tab.id);
        let Some(of) = self.knowledge.property_editor.as_ref().map(|editor| editor.tab) else {
            return false;
        };
        // The one of a card or of a preview is in no tab.
        if active != Some(of) && (self.layout.find_tab_by_id(of).is_some() || self.with_note(of, |_| ()).is_none()) {
            self.finish_property_edit(cx);
            return false;
        }
        let Some(editor) = self.knowledge.property_editor.as_mut() else { return false };
        let (tab, key, part) = (editor.tab, editor.key.clone(), editor.part);
        let empty = editor.field.text().is_empty();
        let mods = event.keystroke.modifiers;
        let pressed = event.keystroke.key.as_str();
        if let Some(open) = self.knowledge.calendar.as_mut().filter(|_| !mods.secondary()) {
            let action = open.key(pressed);
            cx.notify();
            match action {
                calendar::CalendarKey::Pick(day) => self.pick_date(Some(day), cx),
                calendar::CalendarKey::Close => self.knowledge.calendar = None,
                calendar::CalendarKey::Moved => {}
            }
            // A digit edits the field.
            if self.knowledge.calendar.is_some() || !pressed.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
        }
        if let Some(date) = self.knowledge.property_editor.as_mut().and_then(|editor| editor.date.as_mut()) {
            let taken = match pressed {
                "c" | "x" if mods.secondary() => {
                    cx.write_to_clipboard(ClipboardItem::new_string(date.value().unwrap_or_default()));
                    true
                }
                "v" if mods.secondary() => {
                    date.paste(&cx.read_from_clipboard().and_then(|clip| clip.text()).unwrap_or_default());
                    true
                }
                _ if mods.secondary() => return false,
                "tab" if mods.shift && !date.go(true) => {
                    self.commit_property(cx);
                    self.focus_property(tab, key.clone(), Part::Key, cx);
                    true
                }
                "tab" => mods.shift || date.go(false),
                "enter" | "space" if date.on_button() => {
                    let key = key.clone().unwrap_or_default();
                    self.open_calendar(tab, &key, cx);
                    true
                }
                "enter" | "escape" => false,
                _ => {
                    if !date.key(pressed) && let Some(typed) = event.keystroke.key_char.as_deref().filter(|_| !mods.alt) {
                        date.type_text(typed);
                    }
                    true
                }
            };
            if taken {
                cx.notify();
                return true;
            }
        }
        if matches!(part, Part::Row | Part::Heading | Part::Add) {
            return self.property_row_key(tab, key, part, event, cx);
        }
        let checked = key.as_ref().filter(|_| part == Part::Value).and_then(|key| self.find_property(tab, key)).filter(|property| self.property_kind(property) == PropertyKind::Check);
        if let Some(property) = checked.filter(|_| !matches!(pressed, "enter" | "escape" | "tab") && !mods.secondary()) {
            if pressed == "space" {
                self.set_property_value(tab, &property.key, (!is_true(&property.value)).into(), cx);
            }
            return true;
        }
        let choices = self.property_choices();
        if !matches!(pressed, "up" | "down" | "enter") {
            scroll_handle(CHOICES, cx).scroll_to_item(0);
        }
        if !choices.is_empty() {
            let selected = self.selected_choice();
            let last = choices.len() - 1;
            let counted = part == Part::Value && self.list_len(tab, key.as_deref()).is_some();
            match pressed {
                "up" | "down" => {
                    if let Some(editor) = &mut self.knowledge.property_editor {
                        editor.choice = match (selected, pressed) {
                            (None, "down") => 0,
                            (None, _) => last,
                            (Some(index), "down") => if index >= last { 0 } else { index + 1 },
                            (Some(index), _) => index.checked_sub(1).unwrap_or(last),
                        };
                        scroll_handle(CHOICES, cx).scroll_to_item(editor.choice);
                        editor.choice += usize::from(counted);
                    }
                    cx.notify();
                    return true;
                }
                "escape" => {
                    if let Some(editor) = &mut self.knowledge.property_editor {
                        editor.dismissed = true;
                    }
                    cx.notify();
                    return true;
                }
                "enter" if !mods.shift => {
                    if let Some(choice) = selected.and_then(|index| choices.into_iter().nth(index)) {
                        self.accept_property_choice(choice.text, cx);
                        return true;
                    }
                }
                _ => {}
            }
        }
        match (part, pressed) {
            // Leave application shortcuts alone.
            (_, name) if mods.secondary() && !matches!(name, "a" | "c" | "v" | "x") => return false,
            (_, "escape") if key.is_none() => self.knowledge.property_editor = None,
            (_, "escape") => self.focus_property(tab, key, Part::Row, cx),
            (Part::Pill(_), "c") if mods.secondary() => self.copy_property(cx),
            (Part::Pill(index), "backspace" | "delete") => {
                if let Some(key) = &key {
                    self.remove_list_item(tab, key, index, cx);
                }
                let part = index.checked_sub(1).map_or(Part::Value, Part::Pill);
                self.focus_property(tab, key, part, cx);
            }
            (Part::Pill(index), "left") => {
                self.focus_property(tab, key, Part::Pill(index.saturating_sub(1)), cx)
            }
            (Part::Pill(index), "right") => {
                let count = self.list_len(tab, key.as_deref()).unwrap_or(0);
                let part = if index + 1 < count { Part::Pill(index + 1) } else { Part::Value };
                self.focus_property(tab, key, part, cx);
            }
            (Part::Pill(_), "tab") => self.focus_property(tab, key, Part::Value, cx),
            (Part::Key, "enter" | "tab") => {
                if self.commit_property(cx) {
                    let key = self
                        .knowledge
                        .property_editor
                        .as_ref()
                        .and_then(|editor| editor.key.clone());
                    match key {
                        Some(key) => self.focus_property(tab, Some(key), Part::Value, cx),
                        None => self.knowledge.property_editor = None,
                    }
                }
            }
            (Part::Value, "enter") if mods.shift => {
                if let Some(editor) = &mut self.knowledge.property_editor {
                    editor.field.insert("\n");
                    editor.text_changed();
                }
            }
            (Part::Value, "enter" | "tab") => {
                let list = self.list_len(tab, key.as_deref()).is_some();
                if self.commit_property(cx) {
                    if pressed == "tab" {
                        match self.neighbor_property(tab, key.as_deref(), true) {
                            Some(next) => self.focus_property(tab, Some(next), Part::Key, cx),
                            None => self.finish_property_edit(cx),
                        }
                    } else {
                        let part = if list { Part::Value } else { Part::Row };
                        self.focus_property(tab, key, part, cx);
                    }
                }
            }
            (Part::Value, "backspace")
                if empty && self.list_len(tab, key.as_deref()).is_some() =>
            {
                if let Some(last) = self.list_len(tab, key.as_deref()).and_then(|len| len.checked_sub(1)) {
                    self.focus_property(tab, key, Part::Pill(last), cx);
                }
            }
            (Part::Key | Part::Value, name) => {
                let Some(editor) = self.knowledge.property_editor.as_mut() else {
                    return true;
                };
                editor.invalid = false;
                if editor.field.lines && editor.move_by_lines(name, mods.shift, mods.secondary()) {
                    self.reset_caret_blink(cx);
                    cx.notify();
                    return true;
                }
                match name {
                    "v" if mods.secondary() => {
                        if let Some(text) = cx.read_from_clipboard().and_then(|clip| clip.text()) {
                            self.type_in_property(&text);
                        }
                    }
                    _ => {
                        let typed = event.keystroke.key_char.as_deref().filter(|typed| {
                            !mods.secondary() && !mods.alt && !typed.chars().all(char::is_control)
                        });
                        if let Some(typed) = typed {
                            self.type_in_property(typed);
                        } else if editor.field.key(event, cx) == FieldKey::Changed {
                            editor.text_changed();
                        }
                    }
                }
                self.reset_caret_blink(cx);
            }
            _ => {}
        }
        cx.notify();
        true
    }

    /// Suggestions for the text being edited, best match first.
    pub(in crate::shell) fn property_choices(&self) -> Vec<PropertyChoice> {
        let Some(editor) = self.knowledge.property_editor.as_ref().filter(|e| !e.dismissed) else {
            return Vec::new();
        };
        let present = &self.properties_of(editor.tab)[..];
        let index = &self.knowledge.index;
        let mut query = editor.field.text();
        let mut found: Vec<(String, Option<ObsidianIcon>)> = Vec::new();
        match (editor.part, &editor.key) {
            (Part::Key, current) => {
                found = [("aliases", ObsidianIcon::Forward), ("cssclasses", ObsidianIcon::List), ("tags", ObsidianIcon::Tags)]
                    .map(|(name, icon)| (name.to_owned(), Some(icon)))
                    .into();
                found.extend(index.properties().map(|property| {
                    (property.key.clone(), Some(self.vault_kind(property).icon()))
                }));
                found.retain(|(name, _)| {
                    Some(name) == current.as_ref() || !present.iter().any(|p| &p.key == name)
                });
            }
            (Part::Value, Some(key)) => {
                let Some(property) = present.iter().find(|p| &p.key == key) else {
                    return Vec::new();
                };
                let kind = self.property_kind(property);
                if !matches!(kind, PropertyKind::Text | PropertyKind::List | PropertyKind::Tags) {
                    return Vec::new();
                }
                if let Some(link) = query.strip_prefix("[[").filter(|link| !link.contains(']')) {
                    query = link;
                    found.extend(index.suggest(link, 50).into_iter().map(|note| (note.label.clone(), None)));
                } else {
                    if kind == PropertyKind::Tags {
                        for note in index.notes() {
                            found.extend(index.tags(&note.path).map(|tag| (tag.to_owned(), None)));
                        }
                    }
                    for property in index.properties().filter(|p| &p.key == key) {
                        found.extend(list_items(&property.value).into_iter().filter(|item| !item.contains('\n')).map(|item| (item, None)));
                    }
                    if kind != PropertyKind::Text {
                        let items = list_items(&property.value);
                        found.retain(|(item, _)| !items.contains(item));
                    }
                }
            }
            _ => return Vec::new(),
        }
        let mut seen = HashSet::new();
        let mut scored: Vec<(u32, PropertyChoice)> = found
            .into_iter()
            .filter(|(text, _)| !text.is_empty() && seen.insert(text.clone()))
            .filter_map(|(text, icon)| {
                let found = rustdian_core::fuzzy_match(&text, query)?;
                Some((found.score, PropertyChoice { text, matched: found.matched_char_indices, icon }))
            })
            .collect();
        scored.sort_by_key(|(score, choice)| (std::cmp::Reverse(*score), choice.text.chars().count()));
        scored.into_iter().take(100).map(|(_, choice)| choice).collect()
    }

    /// Lists preselect nothing while empty, so Enter can add the typed text.
    fn selected_choice(&self) -> Option<usize> {
        let editor = self.knowledge.property_editor.as_ref()?;
        let list = editor.part == Part::Value
            && self.list_len(editor.tab, editor.key.as_deref()).is_some();
        // In lists `choice` counts from one, zero being the default selection.
        match (list, editor.choice) {
            (true, 0) => (!editor.field.text().is_empty()).then_some(0),
            (true, choice) => Some(choice - 1),
            (false, choice) => Some(choice),
        }
    }

    fn accept_property_choice(&mut self, text: String, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.knowledge.property_editor else {
            return;
        };
        let link = editor.part == Part::Value && editor.field.text().starts_with("[[");
        editor.field = TextField::new(if link { format!("[[{text}]]") } else { text });
        let (tab, part) = (editor.tab, editor.part);
        if self.commit_property(cx) {
            let key = self.knowledge.property_editor.as_ref().and_then(|editor| editor.key.clone());
            let part = if part == Part::Key || self.list_len(tab, key.as_deref()).is_some() {
                Part::Value
            } else {
                Part::Row
            };
            self.focus_property(tab, key, part, cx);
        }
        cx.notify();
    }

    /// Popup placed under the edited cell; `text` cells also explain how to link.
    fn property_choices_popup(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let choices = self.property_choices();
        let editor = self.knowledge.property_editor.as_ref().filter(|_| !choices.is_empty())?;
        let selected = self.selected_choice();
        let list = self.list_len(editor.tab, editor.key.as_deref()).is_some();
        let key_part = editor.part == Part::Key;
        let link = !key_part && editor.field.text().starts_with("[[");
        let hints: &[(&str, &str)] = match (key_part || list, link) {
            (_, true) => &suggest::LINK_HINTS,
            (false, false) => &[("Escriba [[", "para enlazar una nota")],
            _ => &[],
        };
        // Lists hang from the text being typed, after the pills.
        let (left, top) = match (key_part, list) {
            (true, _) => (px(20.), px(33.)),
            (false, true) => (px(-2.), px(26.)),
            (false, false) => (px(KEY_WIDTH), px(34.)),
        };
        // Its size does not change with that of a card.
        let theme = &theme.scaled(1. / f32::from(px(1.)));
        let hover = theme.colors.background_modifier_hover;
        let popup = rustdian_editor::with_zoom(1., || div()
            .id("property-choices")
            .occlude()
            .max_w(px(500.))
            .when(link, |el| el.w(px(500.)))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(theme.colors.background_modifier_border)
            .bg(theme.colors.background_primary)
            .shadow(theme.shadow_s())
            .text_color(theme.colors.text_normal)
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .id(CHOICES)
                    .p(px(6.))
                    .max_h(px(300.))
                    .children(choices.into_iter().enumerate().map(|(index, choice)| {
                        let label = suggest::bold_matches(&choice.text, &choice.matched);
                        div()
                            .id(("property-choice", index))
                            .flex()
                            .items_center()
                            .h(px(28.9))
                            .mb(px(1.))
                            .px(px(8.))
                            .rounded(theme.radius.s)
                            .whitespace_nowrap()
                            .when(selected == Some(index), |el| el.bg(hover))
                            .hover(move |el| el.bg(hover))
                            .children(choice.icon.map(|icon| {
                                div().mr(px(12.)).child(obsidian_icon(icon, px(16.), theme.colors.text_muted))
                            }))
                            .child(label)
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.accept_property_choice(choice.text.clone(), cx)
                            }))
                    }))
                    .scrollable(&scroll_handle(CHOICES, cx), theme),
            )
            .when(!hints.is_empty(), |el| el.child(suggest::key_hints(hints, theme))));
        Some(
            div()
                .absolute()
                .left(left)
                .top(top)
                .child(deferred(anchored().snap_to_window().child(popup)).with_priority(2))
                .into_any_element(),
        )
    }

    fn type_in_property(&mut self, text: &str) {
        let Some(editor) = &self.knowledge.property_editor else {
            return;
        };
        let kind = editor
            .key
            .as_deref()
            .filter(|_| editor.part == Part::Value)
            .and_then(|key| self.find_property(editor.tab, key))
            .map(|property| self.property_kind(&property));
        let Some(editor) = &mut self.knowledge.property_editor else {
            return;
        };
        match kind {
            Some(PropertyKind::Number) => editor.insert(
                &text
                    .chars()
                    .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
                    .collect::<String>(),
            ),
            _ => editor.insert(&text.chars().filter(|c| !c.is_control()).collect::<String>()),
        }
    }

    /// Number of items when the property is a list.
    fn list_len(&self, tab: usize, key: Option<&str>) -> Option<usize> {
        key.and_then(|key| self.find_property(tab, key))
            .filter(|property| {
                matches!(
                    self.property_kind(property),
                    PropertyKind::List | PropertyKind::Tags
                )
            })
            .map(|property| list_items(&property.value).len())
    }

    fn neighbor_property(&self, tab: usize, key: Option<&str>, next: bool) -> Option<String> {
        let properties = self.properties_of(tab);
        let index = properties.iter().position(|p| Some(p.key.as_str()) == key)?;
        let index = if next { index + 1 } else { index.checked_sub(1)? };
        properties.get(index).map(|property| property.key.clone())
    }

    /// Saves the text being edited. Returns false when it is not valid yet.
    fn commit_property(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(editor) = &self.knowledge.property_editor else {
            return true;
        };
        let (tab, old, input, date) = (editor.tab, editor.key.clone(), editor.field.text().to_owned(), editor.date.clone());
        match editor.part {
            Part::Row | Part::Pill(_) | Part::Heading | Part::Add => true,
            Part::Key => {
                let name = input.trim().to_owned();
                if name.is_empty() || Some(&name) == old.as_ref() {
                    return true;
                }
                if self.find_property(tab, &name).is_some() {
                    if let Some(editor) = &mut self.knowledge.property_editor {
                        editor.invalid = true;
                    }
                    return false;
                }
                let saved = self.change_properties(tab, cx, |properties| {
                    match properties.iter_mut().find(|p| Some(&p.key) == old.as_ref()) {
                        Some(property) => property.key = name.clone(),
                        None => properties.push(Property {
                            key: name.clone(),
                            value: PropertyValue::Null,
                        }),
                    }
                });
                if saved && let Some(editor) = &mut self.knowledge.property_editor {
                    editor.key = Some(name);
                }
                saved
            }
            Part::Value => {
                let Some(property) = old.and_then(|key| self.find_property(tab, &key)) else {
                    return true;
                };
                let kind = self.property_kind(&property);
                let value = match kind {
                    PropertyKind::List | PropertyKind::Tags => {
                        let item = input.trim();
                        if item.is_empty() {
                            return true;
                        }
                        let mut items = match kind.convert(&property.value) {
                            PropertyValue::Sequence(items) => items,
                            _ => Vec::new(),
                        };
                        items.push(item.into());
                        PropertyValue::Sequence(items)
                    }
                    // A date that does not exist empties it, as in the original; one that was not touched stays.
                    PropertyKind::Date | PropertyKind::DateTime => match date {
                        Some(date) if date.changed => date.value().map_or(PropertyValue::Null, Into::into),
                        _ => return true,
                    },
                    _ if input.is_empty() => PropertyValue::Null,
                    PropertyKind::Number => match parse_number(&input) {
                        Some(value) => value,
                        None => return true,
                    },
                    _ => input.into(),
                };
                value == property.value || self.set_property_value(tab, &property.key, value, cx)
            }
        }
    }

    pub(in crate::shell) fn set_property_value(
        &mut self,
        tab: usize,
        key: &str,
        value: PropertyValue,
        cx: &mut Context<Self>,
    ) -> bool {
        self.change_properties(tab, cx, |properties| {
            match properties.iter_mut().find(|p| p.key == key) {
                Some(property) => property.value = value,
                // The cell of a base for a property that the note does not have.
                None if !value.is_null() => properties.push(Property { key: key.to_owned(), value }),
                None => {}
            }
        })
    }

    fn remove_list_item(&mut self, tab: usize, key: &str, index: usize, cx: &mut Context<Self>) {
        self.change_properties(tab, cx, |properties| {
            if let Some(property) = properties.iter_mut().find(|p| p.key == key) {
                let mut items = list_items(&property.value);
                if index < items.len() {
                    items.remove(index);
                    property.value = PropertyValue::Sequence(items.into_iter().map(Into::into).collect());
                }
            }
        });
    }

    fn set_property_type(&mut self, key: String, kind: Option<PropertyKind>, cx: &mut Context<Self>) {
        let Some(tab) = self.knowledge.property_editor.as_ref().map(|editor| editor.tab) else { return };
        self.knowledge.adapted = None;
        self.save_property_type(key.clone(), kind, cx);
        let fits = |property: Property| kind.is_none_or(|kind| kind.holds(&property.value));
        if !self.find_property(tab, &key).is_none_or(fits) {
            self.ask_to_adapt(tab, &key, cx);
        }
    }

    /// Rewrites the YAML header and leaves the body untouched. An invalid header is never replaced.
    pub(in crate::shell) fn change_properties(
        &mut self,
        tab: usize,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Vec<Property>),
    ) -> bool {
        let Some(text) = self.with_note(tab, |tab| tab.editor.doc.text()) else {
            return false;
        };
        let Ok((yaml, header)) = rewrite_header(&text, change) else {
            return false;
        };
        let Some(tab) = self.layout.find_tab_by_id_mut(tab) else {
            return self.write_header(tab, &yaml, header, cx);
        };
        tab.editor.doc.replace_range(0..text[..header].chars().count(), &yaml);
        tab.editor.ensure_syntax_up_to_date();
        let id = tab.id;
        if let Some(path) = tab.file_path.clone() {
            let content = tab.editor.doc.text();
            self.layout.sync_same_file_tabs(id, &path, &content);
            self.schedule_autosave(id, path, cx);
        }
        cx.notify();
        true
    }
}

/// Returns the new header and the byte length of the one it replaces.
pub(super) fn rewrite_header(
    text: &str,
    change: impl FnOnce(&mut Vec<Property>),
) -> Result<(String, usize), rustdian_core::knowledge::FrontmatterError> {
    let original = rustdian_core::knowledge::parse_frontmatter(text)?;
    let header = original.as_ref().map_or(0, |frontmatter| frontmatter.span.end);
    let mut properties = original.map_or_else(Vec::new, |frontmatter| frontmatter.properties);
    change(&mut properties);
    let crlf = if header == 0 { text } else { &text[..header] }.contains("\r\n");
    let bom = text.starts_with('\u{feff}');
    let yaml = rustdian_core::knowledge::format_frontmatter(&properties, crlf, bom)?;
    Ok((yaml, if header == 0 && bom { 3 } else { header }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_a_header_keeps_the_body_and_refuses_invalid_yaml() {
        let note = "---\ntitle: Inicio\nhecho: true\n---\n# Ñandú\n";
        let (yaml, header) = rewrite_header(note, |p| p.retain(|p| p.key != "title")).unwrap();
        assert_eq!(format!("{yaml}{}", &note[header..]), "---\nhecho: true\n---\n# Ñandú\n");
        let (yaml, header) = rewrite_header("texto", |p| {
            p.push(Property { key: "a".into(), value: 1.into() })
        })
        .unwrap();
        assert_eq!((yaml.as_str(), header), ("---\na: 1\n---\n", 0));
        let (yaml, header) = rewrite_header(note, Vec::clear).unwrap();
        assert_eq!((yaml.as_str(), &note[header..]), ("", "# Ñandú\n"));
        assert!(rewrite_header("---\na: [\n---\n", |_| {}).is_err());
    }

    #[test]
    fn choosing_a_type_converts_the_value() {
        let text = PropertyValue::from("2026-01-15");
        assert_eq!(PropertyKind::List.convert(&text), PropertyValue::Sequence(vec![text.clone()]));
        assert_eq!(PropertyKind::Number.convert(&"42".into()), PropertyValue::from(42));
        assert_eq!(PropertyKind::Number.convert(&text), PropertyValue::Null);
        assert_eq!(PropertyKind::DateTime.convert(&text), PropertyValue::from("2026-01-15T00:00:00"));
        assert_eq!(PropertyKind::Text.convert(&true.into()), PropertyValue::from("true"));
        assert_eq!(PropertyKind::List.convert(&PropertyValue::Null), PropertyValue::Sequence(vec![]));
        assert_eq!(PropertyKind::Check.convert(&"no".into()), PropertyValue::from(true));
    }

    #[test]
    fn lists_that_are_not_of_text_and_nested_values_have_no_type() {
        let value = |yaml: &str| rustdian_core::knowledge::parse_property_value(yaml).unwrap();
        for yaml in ["[a, 1]", "[1, 2]", "[true]", "{y: 1}", "[{q: 1}]"] {
            assert_eq!(PropertyKind::of(&value(yaml)), PropertyKind::Yaml, "{yaml}");
        }
        assert_eq!(PropertyKind::of(&value("[a, null]")), PropertyKind::List);
        assert_eq!(PropertyKind::of(&value("[]")), PropertyKind::List);
        assert!(PropertyKind::List.holds(&"hola".into()) && !PropertyKind::List.holds(&value("[a, 1]")));
        assert!(!PropertyKind::Text.holds(&42.into()) && PropertyKind::Number.holds(&PropertyValue::Null));
        assert_eq!(property_text(&value("[a, 1]")), "a,1");
        assert_eq!(property_text(&value("{y: 1}")), r#"{"y":1}"#);
    }
}
