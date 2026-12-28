//! Controls for the graph view.

use super::*;
use gpui::{Animation, AnimationExt, AppContext, ease_in_out};
use std::time::Duration;
use crate::shell::hover_fade::button_face;
use crate::search_suggest::{Suggested, SuggestionGroup, search_suggestions, suggestion_list, take_suggestion};
use crate::shell::{clear_button, ring};
use crate::text_field::{FieldKey, FieldText};
use crate::theme::AppTheme;
use crate::tooltip::{TooltipPlacement, render_anchored_tooltip};
use rustdian_theme::{ICON_GROUP, ObsidianIcon, Scrollable, ThemeMode, obsidian_icon, scroll_handle, theme::shadows};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum GraphInput {
    Filter,
    Group(usize),
}

#[derive(Clone, Copy)]
pub(super) enum ControlSection {
    Filters,
    Groups,
    Display,
    Forces,
}

impl ControlSection {
    const ALL: [Self; 4] = [Self::Filters, Self::Groups, Self::Display, Self::Forces];

    const fn title(self) -> &'static str {
        match self {
            Self::Filters => "Filtros",
            Self::Groups => "Grupos",
            Self::Display => "Mostrar",
            Self::Forces => "Fuerzas",
        }
    }
}

#[derive(Clone, Copy)]
enum Slider {
    Depth,
    Labels,
    NodeSize,
    LinkWidth,
    Force(Force),
}

impl Slider {
    /// Label, bounds, step (0 is continuous) and current value.
    fn range(self, view: &GraphView) -> (&'static str, f32, f32, f32, f32) {
        match self {
            Self::Depth => ("Profundidad", 1., 5., 1., view.options.depth as f32),
            Self::Labels => (
                "Umbral de desvanecimiento",
                -3.,
                3.,
                0.1,
                view.options.text_fade,
            ),
            Self::NodeSize => ("Tamaño del nodo", 0.1, 5., 0., view.options.node_size),
            Self::LinkWidth => ("Grosor de la línea", 0.1, 5., 0., view.options.link_width),
            Self::Force(force) => {
                let (_, label, min, max) = force.spec();
                let step = if matches!(force, Force::Distance) { 1. } else { 0. };
                (label, min, max, step, view.forces.0[force as usize])
            }
        }
    }

    fn set(self, view: &mut GraphView, fraction: f32, cx: &mut Context<GraphView>) {
        let (_, min, max, step, _) = self.range(view);
        let offset = (max - min) * fraction;
        let offset = if step > 0. {
            (offset / step).round() * step
        } else {
            offset
        };
        let value = (min + offset).clamp(min, max);
        match self {
            Self::Depth => {
                view.options.depth = value as usize;
                view.apply_options(cx);
            }
            Self::Labels => view.options.text_fade = value,
            Self::NodeSize => view.options.node_size = value,
            Self::LinkWidth => view.options.link_width = value,
            Self::Force(force) => {
                view.forces.0[force as usize] = value;
                view.reheat();
            }
        }
        view.save_soon(cx);
        cx.notify();
    }
}

impl GraphView {
    pub(super) fn handle_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if self.picker.is_some() {
            self.picker_key(event, cx);
            return true;
        }
        if self.input.is_some() {
            return self.input_key(event, cx);
        }
        let mods = event.keystroke.modifiers;
        if mods.control || mods.platform || mods.alt {
            return false;
        }
        self.held.shift = mods.shift;
        let moves = self.held.set(&event.keystroke.key, true);
        if moves {
            self.save_soon(cx);
            cx.notify();
        }
        moves
    }

    // --- Text fields

    fn input_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let rows: Vec<_> = self.suggestions().into_iter().flat_map(|group| group.rows).collect();
        let selected = self.suggestion.filter(|_| !rows.is_empty()).map(|at| at.min(rows.len() - 1));
        match (event.keystroke.key.as_str(), selected) {
            ("escape", Some(_)) => self.suggestion = None,
            ("escape", None) => self.leave_input(),
            ("down", Some(at)) => self.suggestion = Some((at + 1) % rows.len()),
            ("up", Some(at)) => self.suggestion = Some((at + rows.len() - 1) % rows.len()),
            ("enter" | "tab", Some(at)) => self.take_suggestion(&rows[at].0, cx),
            ("down" | "up" | "enter", None) => {}
            _ => match self.field.key(event, cx) {
                FieldKey::Changed => self.input_changed(cx),
                FieldKey::Moved => self.restart_caret(cx),
                FieldKey::Ignored => return false,
            },
        }
        cx.notify();
        true
    }

    fn input_text(&mut self, input: GraphInput) -> Option<&mut String> {
        match input {
            GraphInput::Filter => Some(&mut self.options.query),
            GraphInput::Group(index) => self.options.groups.get_mut(index).map(|group| &mut group.query),
        }
    }

    fn input_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.field.text().to_owned();
        if let Some(stored) = self.input.and_then(|input| self.input_text(input)) {
            *stored = text;
        }
        self.suggestion = Some(0);
        self.restart_caret(cx);
        self.apply_options(cx);
    }

    fn enter_input(&mut self, input: GraphInput, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle(cx));
        self.picker = None;
        if self.input != Some(input) {
            self.field = TextField::new(self.input_text(input).cloned().unwrap_or_default());
            self.input = Some(input);
            self.suggestion = self.field.text().is_empty().then_some(0);
        }
        self.restart_caret(cx);
    }

    /// Goes to the filter, wherever it was hidden.
    pub fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.controls_open = true;
        self.sections[ControlSection::Filters as usize] = true;
        self.enter_input(GraphInput::Filter, window, cx);
        self.field.select_all();
        self.save_soon(cx);
        cx.notify();
    }

    pub(super) fn leave_input(&mut self) {
        self.input = None;
        self.suggestion = None;
        if self.picker.is_none() {
            self.blink = None;
        }
    }

    pub(super) fn restart_caret(&mut self, cx: &mut Context<Self>) {
        self.caret_visible = true;
        self.blink = Some(cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(crate::shell::CARET_BLINK_MS)).await;
                let blinked = view.update(cx, |view, cx| {
                    view.caret_visible = !view.caret_visible;
                    cx.notify();
                });
                if blinked.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn suggestions(&self) -> Vec<SuggestionGroup> {
        search_suggestions(&self.field, &self.index, &[])
    }

    fn take_suggestion(&mut self, insert: &str, cx: &mut Context<Self>) {
        take_suggestion(&mut self.field, insert);
        self.input_changed(cx);
    }

    pub(super) fn controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.colors;
        let theme = &cx.global::<AppTheme>().clone();
        let inset = theme.spacing.size_4_3;
        if !self.controls_open {
            return div()
                .absolute()
                .top(inset)
                .right(inset)
                .flex()
                .flex_col()
                .gap(theme.spacing.size_2_2)
                .child(
                    self.toolbar_button(
                        "graph-settings",
                        "Abrir ajustes de gráfico",
                        ObsidianIcon::Settings,
                        cx,
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        window.focus(&view.focus_handle(cx));
                        view.controls_open = true;
                        view.toggled = None;
                        view.control_hover = None;
                        view.save_soon(cx);
                        cx.notify();
                    })),
                )
                .children(self.local.is_none().then(|| {
                    self.toolbar_button(
                        "graph-animate",
                        "Iniciar animación histórica del gráfico",
                        ObsidianIcon::Wand2,
                        cx,
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        window.focus(&view.focus_handle(cx));
                        view.start_history(cx);
                    }))
                }))
                .into_any_element();
        }
        let panel = div()
            .id("graph-controls")
            .occlude()
            .rounded(theme.radius.m)
            .border_1()
            .border_color(theme.colors.background_modifier_border_hover)
            .bg(colors.menu_background)
            .shadow(theme.shadow_s())
            .text_color(colors.text)
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .w(PANEL_WIDTH)
            .min_h_0()
            .children(ControlSection::ALL.into_iter().map(|section| {
                let open = self.sections[section as usize];
                div()
                    .px(px(12.))
                    .py(px(6.))
                    .when(!matches!(section, ControlSection::Forces), |el| {
                        el.border_b_1().border_color(colors.menu_border)
                    })
                    .child(
                        div()
                            .id(("graph-section", section as usize))
                            .flex()
                            .items_center()
                            .h(px(24.9))
                            .mb(px(2.))
                            .cursor_pointer()
                            .font_weight(FontWeight::MEDIUM)
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .ml(px(-4.))
                                    .mr(px(4.))
                                    .w(px(16.))
                                    .opacity(0.85)
                                    .child(obsidian_icon(
                                        if open {
                                            ObsidianIcon::ChevronDown
                                        } else {
                                            ObsidianIcon::ChevronRight
                                        },
                                        theme.shell.icon_xs,
                                        theme.colors.text_faint,
                                    )),
                            )
                            .child(section.title())
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.sections[section as usize] = !open;
                                view.leave_input();
                                view.toggled = None;
                                view.save_soon(cx);
                                cx.notify();
                            })),
                    )
                    .when(open, |el| el.child(self.section(section, cx)))
            }))
            .child(
                div()
                    .absolute()
                    .top(px(6.))
                    .right(px(8.))
                    .flex()
                    .gap(px(4.))
                    .child(
                        self.toolbar_button(
                            "graph-reset",
                            "Restaurar ajustes por defecto",
                            ObsidianIcon::RotateCcw,
                            cx,
                        )
                        .size(px(24.))
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.options = GraphOptions::default();
                            view.forces = Forces::default();
                            view.leave_input();
                            view.toggled = None;
                            view.reheat();
                            view.apply_options(cx);
                        })),
                    )
                    .child(
                        self.toolbar_button(
                            "graph-close-settings",
                            "Cerrar",
                            ObsidianIcon::X,
                            cx,
                        )
                        .size(px(24.))
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.controls_open = false;
                            view.leave_input();
                            view.control_hover = None;
                            view.save_soon(cx);
                            cx.notify();
                        })),
                    ),
            );
        // `max-height: calc(100% - 16px)`.
        div().absolute().top(inset).right(inset).bottom(px(4.)).flex().flex_col().child(panel.scrollable(&scroll_handle("graph-controls", cx), theme)).into_any_element()
    }

    fn toolbar_button(
        &self,
        id: &'static str,
        label: &'static str,
        icon: ObsidianIcon,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.global::<AppTheme>();
        let hover = theme.colors.background_modifier_hover;
        let button = div()
            .id(id)
            .group(ICON_GROUP)
            .relative()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .size(theme.shell.icon_m + theme.spacing.size_2_3 * 2.0)
            .rounded(theme.shell.clickable_icon_radius)
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .child(obsidian_icon(icon, theme.shell.icon_s, theme.colors.icon_color));
        self.with_tooltip(button, (id, 0), label, TooltipPlacement::Left, cx)
    }

    fn section(&self, section: ControlSection, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().py(px(4.));
        match section {
            ControlSection::Filters => {
                let theme = &cx.global::<AppTheme>().clone();
                let filter = self.text_box(GraphInput::Filter, &self.options.query, "Buscar archivos...", theme, cx);
                body = body.child(div().flex().py(px(6.)).mb(px(4.)).child(filter));
                if self.local.is_some() {
                    body = body
                        .child(self.slider("depth", Slider::Depth, cx))
                        .child(self.checkbox(
                            "incoming",
                            "Enlaces entrantes",
                            self.options.incoming,
                            |settings| &mut settings.incoming,
                            cx,
                        ))
                        .child(self.checkbox(
                            "outgoing",
                            "Enlaces salientes",
                            self.options.outgoing,
                            |settings| &mut settings.outgoing,
                            cx,
                        ))
                        .child(self.checkbox(
                            "neighbors",
                            "Enlaces entre vecinos",
                            self.options.neighbors,
                            |settings| &mut settings.neighbors,
                            cx,
                        ));
                }
                body = body
                    .child(self.checkbox(
                        "tags",
                        "Etiquetas",
                        self.options.tags,
                        |settings| &mut settings.tags,
                        cx,
                    ))
                    .child(self.checkbox(
                        "attachments",
                        "Adjuntos",
                        self.options.attachments,
                        |settings| &mut settings.attachments,
                        cx,
                    ))
                    .child(self.checkbox(
                        "existing",
                        "Solo archivos existentes",
                        self.options.existing_only,
                        |settings| &mut settings.existing_only,
                        cx,
                    ));
                if self.local.is_none() {
                    body = body.child(self.checkbox(
                        "orphans",
                        "Huérfanos",
                        self.options.orphans,
                        |settings| &mut settings.orphans,
                        cx,
                    ));
                }
            }
            ControlSection::Groups => {
                for index in 0..self.options.groups.len() {
                    body = body.child(self.color_group(index, cx));
                }
                body = body.child(
                    push_button("graph-add-group", "Nuevo grupo", cx).mb(px(10.)).on_click(cx.listener(
                        |view, _, _, cx| {
                            let rgb = GROUP_COLORS[view.options.groups.len() % GROUP_COLORS.len()];
                            let color = GroupColor { a: 1.0, rgb };
                            view.options.groups.push(ColorGroup { query: String::new(), color });
                            view.apply_options(cx);
                        },
                    )),
                );
            }
            ControlSection::Display => {
                body = body
                    .child(self.checkbox(
                        "arrows",
                        "Flechas",
                        self.options.arrows,
                        |settings| &mut settings.arrows,
                        cx,
                    ))
                    .child(self.slider("labels", Slider::Labels, cx))
                    .child(self.slider("nodes", Slider::NodeSize, cx))
                    .child(self.slider("edges", Slider::LinkWidth, cx))
                    .children(self.local.is_none().then(|| {
                        div().flex().justify_end().py(px(6.)).mb(px(4.)).child(
                            push_button("graph-display-animate", "Animar", cx)
                                .on_click(cx.listener(|view, _, _, cx| view.start_history(cx))),
                        )
                    }));
            }
            ControlSection::Forces => {
                body = body.children(
                    Force::ALL.map(|force| self.slider(force.spec().0, Slider::Force(force), cx)),
                );
            }
        }
        body.into_any_element()
    }

    fn color_group(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &cx.global::<AppTheme>().clone();
        let group = self.options.groups[index].clone();
        let hidden = cx.has_active_drag() && self.dragged_group == Some(index);
        let hover = theme.colors.background_modifier_hover;
        let ghost = GroupGhost { group: group.clone(), theme: theme.clone(), shift: point(px(0.), px(0.)) };
        let view = cx.entity();
        let picker = self.picker.as_ref().filter(|picker| picker.group == index);
        let swatch = div()
            .id(("graph-group-color", index))
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(22.))
            .h(px(18.))
            .ml(px(6.))
            .mr(px(2.))
            .cursor_pointer()
            .child(swatch(group.color.rgb, theme.mode).when(picker.is_some(), |el| {
                el.child(ring(px(3.), px(8.), theme.colors.background_modifier_border_focus).border(px(2.)))
            }))
            .on_click(cx.listener(move |view, _, window, cx| {
                window.focus(&view.focus_handle(cx));
                view.leave_input();
                view.control_hover = None;
                view.picker = Some(ColorPicker::new(index, view.options.groups[index].color.rgb));
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|view, event: &gpui::MouseDownEvent, _, _| {
                view.pressed_at = event.position;
            }))
            .on_drag(GroupDrag, move |_, _, window, cx| {
                let pressed = view.update(cx, |view, _| {
                    view.leave_input();
                    (view.dragged_group, view.control_hover) = (Some(index), None);
                    view.pressed_at
                });
                // GPUI holds the row from where the drag was noticed, not from where it was pressed.
                let shift = window.mouse_position() - pressed;
                cx.new(|_| GroupGhost { shift, ..ghost.clone() })
            });
        let swatch = self
            .with_tooltip(swatch, ("graph-group-color", index), "Pinche para cambiar el color\nArrastre para reordenar los grupos", TooltipPlacement::Bottom, cx)
            .children(picker.map(|picker| div().absolute().left_0().top(px(18.)).child(self.color_picker(picker, theme, cx))));
        let remove = div()
            .id(("graph-group-remove", index))
            .group(ICON_GROUP)
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(theme.shell.clickable_icon_radius)
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .child(obsidian_icon(ObsidianIcon::X, px(16.), theme.colors.icon_color))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.options.groups.remove(index);
                view.leave_input();
                view.control_hover = None;
                view.apply_options(cx);
            }));
        let remove = self.with_tooltip(remove, ("graph-group-remove", index), "Eliminar grupo", TooltipPlacement::Bottom, cx);
        div()
            .flex()
            .items_center()
            .h(px(36.))
            .pb(px(6.))
            .when(hidden, |el| el.opacity(0.))
            .on_drag_move(cx.listener(move |view, event: &gpui::DragMoveEvent<GroupDrag>, _, cx| {
                let y = event.event.position.y;
                if let Some(from) = view.dragged_group
                    && from != index
                    && from < view.options.groups.len()
                    && (event.bounds.top()..event.bounds.bottom()).contains(&y)
                {
                    let group = view.options.groups.remove(from);
                    view.options.groups.insert(index, group);
                    view.dragged_group = Some(index);
                    view.apply_options(cx);
                }
            }))
            .child(self.text_box(GraphInput::Group(index), &group.query, "Ingresar consulta...", theme, cx))
            .child(swatch)
            .child(remove)
            .into_any_element()
    }

    fn text_box(
        &self,
        input: GraphInput,
        text: &str,
        placeholder: &'static str,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = &theme.colors;
        let focused = self.input == Some(input);
        let id = match input {
            GraphInput::Filter => 0,
            GraphInput::Group(index) => index + 1,
        };
        let filter = input == GraphInput::Filter;
        let clearable = filter && !text.is_empty();
        let field = if focused { self.field.clone() } else { TextField::new(text) };
        let end = field.text().len();
        let view = cx.entity();
        let press = Rc::new(move |at: usize, extend: bool, clicks: usize, window: &mut Window, cx: &mut gpui::App| {
            view.update(cx, |view, cx| {
                view.enter_input(input, window, cx);
                view.field.press(at, extend, clicks);
            })
        });
        let whole = press.clone();
        let suggestions = self.suggestion.filter(|_| focused).map(|at| (at, self.suggestions())).filter(|(_, rows)| !rows.is_empty());
        let suggestions = suggestions.map(|(selected, rows)| {
            let view = cx.entity();
            let act = move |act, _: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |view, cx| {
                    match act {
                        Suggested::Point(at) => view.suggestion = Some(at),
                        Suggested::Take(insert) => view.take_suggestion(&insert, cx),
                        Suggested::ForgetHistory => {}
                        Suggested::Close => view.suggestion = None,
                    }
                    cx.notify();
                })
            };
            let list = suggestion_list(rows, selected, theme, cx, Rc::new(act));
            div().absolute().left(px(-1.)).top(px(34.)).child(list)
        });
        div()
            .id(("graph-input", id))
            .relative()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .h(px(30.))
            .pl(px(if filter { 30. } else { 8. }))
            .pr(px(if clearable { 34. } else { 8. }))
            .rounded(px(5.))
            .bg(colors.background_modifier_form_field)
            .border_1()
            .border_color(if focused { colors.background_modifier_border_focus } else { colors.background_modifier_border })
            // Around the border, which the child is placed inside of.
            .when(focused, |el| {
                let around = ring(px(3.), px(3.), colors.background_modifier_border_focus);
                el.child(around.border(px(2.)))
            })
            .text_color(colors.text_normal)
            .cursor_text()
            // Beside the text the caret goes to the end.
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                whole(end, event.modifiers.shift, event.click_count, window, cx);
            })
            .when(filter, |el| {
                let icon = obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted);
                el.child(div().absolute().left(px(7.)).child(icon))
            })
            .child(FieldText {
                id: ("graph-input-text", id).into(),
                field,
                placeholder: placeholder.into(),
                focused,
                caret_visible: self.caret_visible,
                placeholder_color: colors.text_faint,
                caret_color: colors.caret_color,
                selection_color: colors.selection_background,
                on_press: press,
            })
            .when(clearable, |el| {
                el.child(clear_button("graph-clear", theme).on_click(cx.listener(move |view, _, window, cx| {
                    view.enter_input(input, window, cx);
                    view.field = TextField::default();
                    view.input_changed(cx);
                })))
            })
            .children(suggestions)
            .into_any_element()
    }

    fn checkbox(
        &self,
        id: &'static str,
        label: &'static str,
        value: bool,
        field: fn(&mut GraphOptions) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.global::<AppTheme>();
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_between()
            .h(px(31.))
            .mb(px(4.))
            .child(div().mb(px(2.)).child(label))
            .child(
                toggle(id, value, self.toggled == Some(id), theme),
            )
            .on_click(cx.listener(move |view, _, _, cx| {
                let selected = field(&mut view.options);
                *selected = !*selected;
                view.toggled = Some(id);
                view.apply_options(cx);
            }))
            .into_any_element()
    }

    fn slider(&self, id: &'static str, slider: Slider, cx: &mut Context<Self>) -> AnyElement {
        let (label, min, max, step, value) = slider.range(self);
        let fraction = (value - min) / (max - min);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let drawn = bounds.clone();
        let fraction_at = move |position: Point<Pixels>| slider_fraction(drawn.get(), position);
        let pressed = fraction_at.clone();
        let theme = cx.global::<AppTheme>();
        let readout = if step >= 1. {
            format!("{value:.0}")
        } else {
            format!("{value:.2}")
        };
        div()
            .flex()
            .flex_col()
            .justify_between()
            .h(px(69.8))
            .py(px(6.))
            .mb(px(4.))
            .child(label)
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(16.9))
                    .child(div().flex_shrink_0().min_w(px(28.)).mr(px(11.)).child(readout))
                    .child(
                        div()
                            .id(SharedString::from(format!("graph-slider-{id}")))
                            .flex_1()
                            .mr(px(2.))
                            .h(SLIDER_KNOB)
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |view, event: &gpui::MouseDownEvent, _, cx| {
                                    slider.set(view, pressed(event.position), cx);
                                    cx.stop_propagation();
                                }),
                            )
                            .on_mouse_move(cx.listener(
                                move |view, event: &gpui::MouseMoveEvent, _, cx| {
                                    if event.pressed_button == Some(MouseButton::Left) {
                                        slider.set(view, fraction_at(event.position), cx);
                                    }
                                },
                            ))
                            .child(
                                slider_track(fraction, bounds, theme),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn with_tooltip(
        &self,
        el: gpui::Stateful<gpui::Div>,
        id: (&'static str, usize),
        label: &'static str,
        placement: TooltipPlacement,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let shown = self.control_hover == Some(id) && self.picker.is_none() && !cx.has_active_drag();
        el.on_hover(cx.listener(move |view, hovered, _, cx| {
            if *hovered {
                view.control_hover = Some(id);
            } else if view.control_hover == Some(id) {
                view.control_hover = None;
            }
            cx.notify();
        }))
        .when(shown, |el| el.child(render_anchored_tooltip(id.0, label, placement, cx.global::<AppTheme>())))
    }
}

impl PicksColor for GraphView {
    fn picker(&mut self) -> &mut Option<ColorPicker> {
        &mut self.picker
    }

    fn caret_shown(&self) -> bool {
        self.caret_visible
    }

    fn caret_moved(&mut self, cx: &mut Context<Self>) {
        self.restart_caret(cx);
    }

    fn color_picked(&mut self, group: usize, color: u32, cx: &mut Context<Self>) {
        if let Some(group) = self.options.groups.get_mut(group)
            && group.color.rgb != color
        {
            group.color.rgb = color;
            self.apply_options(cx);
        }
    }
}

/// Dragging a color group by its color.
struct GroupDrag;

#[derive(Clone)]
struct GroupGhost {
    group: ColorGroup,
    theme: AppTheme,
    shift: Point<Pixels>,
}

impl Render for GroupGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = &self.theme.colors;
        let empty = self.group.query.is_empty();
        // The pointer keeps its place on the color.
        div().child(
            div()
                .relative()
                .left(self.shift.x - px(166.))
                .top(self.shift.y - px(6.))
                .flex()
                .items_center()
                .w(px(214.))
                .h(px(30.))
                .rounded(px(4.))
                .bg(colors.background_primary_alt)
                .font_family(self.theme.typography.font_interface.clone())
                .text_size(self.theme.typography.ui_small)
                .line_height(px(16.9))
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .w(px(160.))
                        .h_full()
                        .px(px(8.))
                        .rounded(px(5.))
                        .bg(colors.background_modifier_form_field)
                        .border_1()
                        .border_color(colors.background_modifier_border)
                        .text_color(if empty { colors.text_faint } else { colors.text_normal })
                        .child(div().truncate().child(if empty { "Ingresar consulta...".to_owned() } else { self.group.query.clone() })),
                )
                .child(div().flex().justify_center().w(px(22.)).ml(px(6.)).mr(px(2.)).child(swatch(self.group.color.rgb, self.theme.mode)))
                .child(
                    div().flex().items_center().justify_center().size(px(24.)).child(obsidian_icon(ObsidianIcon::X, px(16.), colors.icon_color)),
                ),
        )
    }
}

fn swatch(rgb: u32, mode: ThemeMode) -> gpui::Div {
    let ring = if mode == ThemeMode::Dark { gpui::white() } else { gpui::black() };
    div().size(px(18.)).rounded_full().bg(gpui::rgb(rgb)).border_1().border_color(ring.opacity(0.15))
}

const PANEL_WIDTH: Pixels = px(240.);
/// Width, height and thumb of the switch of the panels.
pub(crate) const TOGGLE: (f32, f32, f32) = (40., 22., 18.);
pub(crate) const SMALL_TOGGLE: (f32, f32, f32) = (34., 19., 15.);
const SLIDER_KNOB: Pixels = px(18.);

/// How far along its track a press falls, from 0 to 1.
pub(crate) fn slider_fraction(bounds: Bounds<Pixels>, position: Point<Pixels>) -> f32 {
    let travel = f32::from(bounds.size.width - SLIDER_KNOB).max(1.);
    (f32::from(position.x - bounds.origin.x - SLIDER_KNOB / 2.) / travel).clamp(0., 1.)
}

/// The bar and the knob of a slider; keeps in `drawn` where they are.
pub(crate) fn slider_track(fraction: f32, drawn: Rc<Cell<Bounds<Pixels>>>, theme: &AppTheme) -> impl IntoElement + use<> {
    let colors = &theme.colors;
    let (track, accent, knob) = (colors.background_modifier_border_hover, colors.interactive_accent, colors.text_on_accent);
    let shadow = theme.thumb_shadow();
    canvas(
        move |bounds, _, _| drawn.set(bounds),
        move |bounds, _, window, _| {
            let y = bounds.origin.y + bounds.size.height / 2.;
            // The knob stays inside the track, as a native range input.
            let x = bounds.origin.x + (bounds.size.width - SLIDER_KNOB) * fraction;
            let bar = |width, color| {
                let place = Bounds::new(point(bounds.origin.x, y - px(2.)), size(width, px(4.)));
                gpui::quad(place, px(2.), color, px(0.), color, gpui::BorderStyle::Solid)
            };
            window.paint_quad(bar(bounds.size.width, track));
            window.paint_quad(bar(x + SLIDER_KNOB / 2. - bounds.origin.x, accent));
            let place = Bounds::new(point(x, y - SLIDER_KNOB / 2.), size(SLIDER_KNOB, SLIDER_KNOB));
            window.paint_shadows(place, (SLIDER_KNOB / 2.).into(), &shadow);
            window.paint_quad(gpui::quad(place, SLIDER_KNOB / 2., knob, px(0.5), track, gpui::BorderStyle::Solid));
        },
    )
    .size_full()
}

/// Obsidian's switch; `moved` slides the thumb to its new place.
pub(crate) fn toggle(id: &'static str, value: bool, moved: bool, theme: &AppTheme) -> gpui::Div {
    toggle_sized(id, value, moved, SMALL_TOGGLE, theme)
}

pub(crate) fn toggle_sized(id: &'static str, value: bool, moved: bool, (width, height, size): (f32, f32, f32), theme: &AppTheme) -> gpui::Div {
    let (off, on) = (px(2.), px(width - size - 2.));
    let thumb = div()
        .absolute()
        .top(px(2.))
        .size(px(size))
        .rounded_full()
        .shadow(shadows(&[(0.15, 1., 2.)]))
        .bg(theme.colors.text_on_accent);
    let thumb = if moved {
        let slide = Animation::new(Duration::from_millis(150)).with_easing(ease_in_out);
        thumb
            .with_animation((id, value as usize), slide, move |el, t| {
                let t = if value { t } else { 1. - t };
                el.left(off + (on - off) * t)
            })
            .into_any_element()
    } else {
        thumb.left(if value { on } else { off }).into_any_element()
    };
    div()
        .relative()
        .flex_shrink_0()
        .w(px(width))
        .h(px(height))
        .rounded_full()
        .cursor_pointer()
        .bg(if value {
            theme.colors.interactive_accent
        } else {
            theme.colors.background_modifier_border_hover
        })
        // `inset 0 4px 10px rgba(0, 0, 0, .07)`: GPUI has no inner shadows.
        .child(div().absolute().inset_0().rounded_full().bg(gpui::linear_gradient(
            180.,
            gpui::linear_color_stop(gpui::black().opacity(0.055), 0.),
            gpui::linear_color_stop(gpui::black().opacity(0.), 0.6),
        )))
        .child(thumb)
}

fn push_button(
    id: &'static str,
    label: &'static str,
    cx: &gpui::App,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.global::<AppTheme>();
    let colors = &theme.colors;
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.))
        .px(px(12.))
        .rounded(px(5.))
        .cursor_pointer()
        .child(button_face(colors.interactive_normal, colors.interactive_hover, true, theme))
        .child(label)
}
