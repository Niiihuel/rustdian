//! Rows and their controls.

use gpui::{Corner, anchored, ease_in_out};

use super::pages::Line;
use super::*;

/// 40 × 22 with a thumb of 18.
const FORMAT_REFERENCE: &str = "https://momentjs.com/docs/#/displaying/format/";
const SOUGHT_FLASH: Duration = Duration::from_millis(1500);

impl AppShell {
    pub(super) fn render_setting_row(
        &mut self,
        first: bool,
        row: Row,
        scroll: &ScrollHandle,
        window: &mut Window,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = &theme.colors;
        let name = row.name;
        let opens = match row.control {
            Control::Open(sub) => Some(sub),
            _ => None,
        };
        let lines: Vec<_> = row.lines.iter().map(|line| description_line(name, line, theme)).collect();
        let control = self.render_control(name, row.control, window, theme, cx);
        let sought = self.settings_ui.sought.get() == Some(name);
        let place = sought.then(|| {
            let (sought, scroll) = (self.settings_ui.sought.clone(), scroll.clone());
            // The first frame of a page does not know its height yet.
            let ready = scroll.bounds().size.height > px(0.);
            canvas(
                move |bounds, window, _| {
                    window.request_animation_frame();
                    if ready {
                        let view = scroll.bounds();
                        let hidden = scroll.max_offset().height;
                        let down = bounds.top() - scroll.offset().y - view.top() - view.size.height / 3.;
                        scroll.set_offset(point(px(0.), -down.clamp(px(0.), hidden)));
                        sought.set(None);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        });
        if sought {
            self.settings_ui.found = Some(name);
        }
        let flash = (self.settings_ui.found == Some(name)).then(|| {
            div().absolute().inset_0().rounded(px(12.)).with_animation(
                ("setting-found", name.len()),
                Animation::new(SOUGHT_FLASH).with_easing(ease_in_out),
                {
                    let color = colors.background_modifier_hover;
                    move |el, t| el.bg(color.opacity(1. - t))
                },
            )
        });
        div()
            .id(name)
            .relative()
            .px(px(20.))
            .children(place)
            .children(flash)
            .child(
                div()
                    .relative()
                    .flex()
                    .map(|el| if opens.is_some() { el.items_center() } else { el.items_start() })
                    .gap(px(12.))
                    .py(px(20.))
                    .when(!first, |el| el.child(div().absolute().top(px(-1.)).left_0().right_0().h(px(1.)).bg(colors.background_modifier_border)))
                    .child(div().flex_1().min_w_0().child(name).when(!lines.is_empty(), |el| el.child(div().pt(px(4.)).children(lines))))
                    .children(control),
            )
            .when_some(opens, |el, sub| {
                el.cursor_pointer().on_click(cx.listener(move |shell, _, _, cx| {
                    let page = shell.settings_ui.page;
                    shell.go_to_settings(page, Some(sub), cx);
                }))
            })
            .into_any_element()
    }

    fn render_control(&mut self, name: &'static str, control: Control, window: &mut Window, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = &theme.colors;
        Some(match control {
            Control::None => return None,
            Control::Switch(value, field) => div()
                .id(SharedString::from(format!("switch-{name}")))
                .flex_none()
                .child(toggle_sized(name, value, self.settings_ui.switched == Some(name), TOGGLE, theme))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.settings_ui.switched = Some(name);
                    shell.change_settings(cx, |settings| {
                        let value = field(settings);
                        *value = !*value;
                    });
                }))
                .into_any_element(),
            Control::Select(options, selected, set) => self.render_select(name, options, selected, set, theme, cx).into_any_element(),
            Control::Slider(slider) => {
                let value = slider.value(&self.config.settings);
                let default = slider.value(&Settings::default());
                let reset = move |shell: &mut Self, cx: &mut Context<Self>| shell.change_settings(cx, |settings| slider.set(settings, default));
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(self.reset_button(name, value == default, reset, theme, cx))
                    .child(div().ml(px(8.)).mr(px(11.)).child(slider.shown(value)))
                    .child(self.render_slider(slider, value, theme, cx))
                    .into_any_element()
            }
            Control::Text(field, placeholder) => self.setting_box(field, placeholder, false, theme, cx).w(px(220.)).into_any_element(),
            Control::File(field) => self.render_file_button(field, theme, cx),
            Control::Button(label, kind, act) => dialog_button(SharedString::from(name), label, kind, false, theme)
                .on_click(cx.listener(move |shell, _, _, cx| act(shell, cx)))
                .into_any_element(),
            Control::Accent => {
                let color = self.config.settings.accent.unwrap_or(DEFAULT_ACCENT);
                let picker = self.settings_ui.picker.as_ref().filter(|picker| picker.group == 0).map(|picker| self.color_picker(picker, theme, cx));
                let _ = window;
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .child(self.reset_button(name, self.config.settings.accent.is_none(), |shell, cx| shell.change_settings(cx, |settings| settings.accent = None), theme, cx))
                    .child(
                        div()
                            .id("accent")
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(26.))
                            .h(px(22.))
                            .cursor_pointer()
                            .child(div().size(px(22.)).rounded_full().bg(gpui::rgb(color)).border_1().border_color(match theme.mode {
                                ThemeMode::Dark => gpui::white().opacity(0.15),
                                ThemeMode::Light => gpui::black().opacity(0.15),
                            }))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.settings_ui.input = None;
                                shell.settings_ui.picker = Some(ColorPicker::new(0, color));
                                cx.notify();
                            }))
                            .children(picker.map(|picker| div().absolute().left_0().top(px(22.)).child(picker))),
                    )
                    .into_any_element()
            }
            Control::Open(_) => obsidian_icon(ObsidianIcon::ChevronRight, px(16.), colors.text_faint).flex_none().into_any_element(),
        })
    }

    /// Goes back to the value of a new installation.
    fn reset_button(&self, name: &'static str, same: bool, reset: impl Fn(&mut Self, &mut Context<Self>) + 'static, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        const LABEL: &str = "Restaurar valor predeterminado";
        let hover = theme.colors.background_modifier_hover;
        let button = icon_button(SharedString::from(format!("reset-{name}")), ObsidianIcon::RotateCcw, theme);
        if same {
            return button.opacity(0.5).cursor_default().into_any_element();
        }
        let button = button
            .hover(move |el| el.bg(hover))
            .on_hover(cx.listener(move |shell, hovered, _, cx| shell.set_hovered_tooltip(name, *hovered, cx)))
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.hovered_tooltip = None;
                reset(shell, cx);
            }));
        self.with_tooltip(name, LABEL, TooltipPlacement::Bottom, theme, button).into_any_element()
    }

    pub(in crate::shell) fn render_select(
        &self,
        name: &'static str,
        options: Vec<SharedString>,
        selected: usize,
        set: fn(&mut Self, usize, &mut Context<Self>),
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let open = self.settings_ui.menu.filter(|(id, _)| *id == name).map(|(_, at)| at);
        let shown = options.get(selected).cloned().unwrap_or_default();
        let widths = self.settings_ui.select_widths.clone();
        let width = widths.borrow().get(name).copied().unwrap_or_default();
        let list = open.map(|at| {
            // Laid out like the list that Chromium draws.
            let rows = options.into_iter().enumerate().map(|(index, option)| {
                let (background, text) = if index == at { (gpui::rgb(0x99c8ff).into(), gpui::rgb(0x444444).into()) } else { (colors.background_primary, colors.text_normal) };
                div()
                    .id(("option", index))
                    .flex()
                    .items_center()
                    .h(px(24.))
                    .px(px(11.))
                    .bg(background)
                    .text_color(text)
                    .child(option)
                    .on_mouse_move(cx.listener(move |shell, _, _, cx| {
                        if shell.settings_ui.menu != Some((name, index)) {
                            shell.settings_ui.menu = Some((name, index));
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.settings_ui.menu = None;
                        set(shell, index, cx);
                        cx.notify();
                    }))
            });
            let list = div()
                .occlude()
                .border_1()
                .border_color(gpui::rgb(0x858585))
                .whitespace_nowrap()
                .min_w(width)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                    shell.settings_ui.menu = None;
                    cx.notify();
                }))
                .children(rows);
            div().absolute().left_0().top(px(30.)).child(deferred(anchored().anchor(Corner::TopLeft).snap_to_window().child(list)).with_priority(4))
        });
        select_look(theme)
            .id(SharedString::from(format!("select-{name}")))
            .pl(px(10.4))
            .pr(px(31.2))
            .child(canvas(move |bounds, _, _| _ = widths.borrow_mut().insert(name, bounds.size.width), |_, _, _, _| {}).absolute().inset_0())
            .child(shown)
            .child(div().absolute().right(px(8.45)).top(px(8.5)).child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(13.), colors.text_normal.blend(if theme.mode == ThemeMode::Dark { gpui::white() } else { gpui::black() }).opacity(0.6))))
            .children(list)
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.settings_ui.input = None;
                shell.settings_ui.menu = if open.is_some() { None } else { Some((name, selected)) };
                cx.notify();
            }))
    }

    pub(super) fn settings_menu_key(&mut self, id: &'static str, at: usize, key: &str, cx: &mut Context<Self>) {
        let rows = self.settings_groups(self.settings_ui.page);
        let row = rows.into_iter().flat_map(|group| group.rows).find(|row| row.name == id);
        let Some(Control::Select(options, _, set)) = row.map(|row| row.control) else {
            self.settings_ui.menu = None;
            return cx.notify();
        };
        match key {
            "up" => self.settings_ui.menu = Some((id, at.saturating_sub(1))),
            "down" => self.settings_ui.menu = Some((id, (at + 1).min(options.len() - 1))),
            "enter" | "space" => {
                self.settings_ui.menu = None;
                set(self, at, cx);
            }
            "escape" => self.settings_ui.menu = None,
            _ => {}
        }
        cx.notify();
    }

    fn render_slider(&self, slider: Slider, value: i16, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (min, max) = slider.range();
        let fraction = f32::from(value - min) / f32::from(max - min);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let track = slider_track(fraction, bounds.clone(), theme);
        let at = move |position: Point<Pixels>| min + (crate::graph_view::slider_fraction(bounds.get(), position) * f32::from(max - min)).round() as i16;
        let pressed = at.clone();
        div()
            .id(("setting-slider", slider as usize))
            .w(px(100.))
            .h(px(18.))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                shell.settings_ui.slider = Some(slider);
                let value = pressed(event.position);
                shell.change_settings(cx, |settings| slider.set(settings, value));
            }))
            .on_mouse_move(cx.listener(move |shell, event: &MouseMoveEvent, _, cx| {
                if shell.settings_ui.slider == Some(slider) && event.pressed_button == Some(MouseButton::Left) {
                    let value = at(event.position);
                    shell.change_settings(cx, |settings| slider.set(settings, value));
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.release_slider(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.release_slider(cx)))
            .child(track)
            .into_any_element()
    }

    fn release_slider(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.slider.take().is_some() {
            self.save_settings_now(cx);
            cx.notify();
        }
    }

    /// The text of a field, which takes the presses to move its caret.
    pub(in crate::shell) fn setting_field_text(&self, field: Field, placeholder: &'static str, theme: &AppTheme, cx: &mut Context<Self>) -> FieldText {
        let typed = self.settings_ui.input.as_ref().filter(|(open, _)| *open == field).map(|(_, text)| text.clone());
        let focused = typed.is_some();
        let shell = cx.entity();
        FieldText {
            id: SharedString::from(format!("setting-{field:?}")).into(),
            field: typed.unwrap_or_else(|| TextField::new(self.setting_text(field))),
            placeholder: placeholder.into(),
            focused,
            caret_visible: self.caret_visible,
            placeholder_color: theme.colors.text_faint,
            caret_color: theme.colors.caret_color,
            selection_color: theme.colors.selection_background,
            on_press: Rc::new(move |at, extend, clicks, _, cx| {
                shell.update(cx, |shell, cx| {
                    shell.focus_setting(field, cx);
                    if let Some((_, text)) = &mut shell.settings_ui.input {
                        text.press(at, extend, clicks);
                    }
                    shell.reset_caret_blink(cx);
                    cx.notify();
                })
            }),
        }
    }

    /// A box to write in, with a lens and a cross if it looks for something.
    pub(in crate::shell) fn setting_box(&self, field: Field, placeholder: &'static str, search: bool, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let focused = self.settings_ui.input.as_ref().is_some_and(|(open, _)| *open == field);
        let filled = !self.setting_text(field).is_empty();
        let hover = colors.background_modifier_border_hover;
        let border = if focused { colors.background_modifier_border_focus } else { colors.background_modifier_border };
        div()
            .id(SharedString::from(format!("setting-box-{field:?}")))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(30.))
            .pl(px(if search { 29. } else { 8. }))
            .pr(px(if search { 27. } else { 7. }))
            .rounded(px(5.))
            .bg(colors.background_modifier_form_field)
            .border_1()
            .border_color(border)
            .when(!focused, |el| el.hover(move |el| el.border_color(hover)))
            .cursor_text()
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                shell.focus_setting(field, cx);
            }))
            .when(focused, |el| el.child(ring(px(3.), px(5.), colors.background_modifier_border_focus).border(px(2.))))
            .when(search, |el| el.child(div().absolute().left(px(7.)).child(obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted))))
            .child(self.setting_field_text(field, placeholder, theme, cx))
            .when(search && filled, |el| {
                el.child(clear_button("setting-clear", theme).on_click(cx.listener(move |shell, _, _, cx| {
                    shell.settings_ui.input = None;
                    shell.write_setting(field, "", cx);
                    shell.focus_setting(field, cx);
                })))
            })
            .children(self.render_offers(field, theme, cx).filter(|_| focused && !search))
    }

    /// The list under a field, as wide as its longest row.
    fn render_offers(&self, field: Field, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = self.settings_ui.offer?;
        let (_, text) = self.settings_ui.input.as_ref().filter(|(open, _)| *open == field)?;
        let files = field.offer() == Offer::Files;
        let rows = self.setting_offers(field, text.text());
        if rows.is_empty() && !files {
            return None;
        }
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let none = rows.is_empty();
        let rows = rows.into_iter().enumerate().map(|(at, (name, marks))| {
            let label = bold_matches(&name, &marks);
            div()
                .id(("setting-offer", at))
                .flex_none()
                .mb(px(1.))
                .map(|el| if files { el.h(px(29.)).py(px(6.)).px(px(8.)) } else { el.py(px(6.)).px(px(12.)) })
                .rounded(theme.radius.s)
                .truncate()
                .when(at == selected, |el| el.bg(hover))
                .child(label)
                .on_mouse_move(cx.listener(move |shell, _, _, cx| {
                    if shell.settings_ui.offer.is_some_and(|open| open != at) {
                        shell.settings_ui.offer = Some(at);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |shell, _, _, cx| shell.accept_offer(&name, cx)))
        });
        let list = div()
            .id("setting-offers")
            .flex()
            .flex_col()
            .flex_shrink()
            .min_h_0()
            .p(px(6.))
            .children(rows)
            .when(none, |el| el.child(div().py(px(6.)).px(px(8.)).text_color(colors.text_muted).child("No se encontraron resultados.")))
            .scrollable(&self.settings_ui.offer_scroll, theme);
        let panel = div()
            .occlude()
            .flex()
            .flex_col()
            .max_w(px(500.))
            .max_h(px(300.))
            .when(files, |el| el.w(px(242.)))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .shadow(theme.shadow_s())
            .text_color(colors.text_normal)
            .cursor_default()
            .map(|el| if files { el.text_size(px(13.)).line_height(px(16.9)) } else { el.text_size(px(15.)).line_height(px(19.5)) })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(files, |el| {
                el.child(
                    div()
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .h(px(33.))
                        .pl(px(29.))
                        .pr(px(8.))
                        .border_b_1()
                        .border_color(colors.background_modifier_border)
                        .child(div().absolute().left(px(8.)).child(obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted)))
                        .child(self.setting_field_text(field, "Escriba para empezar a buscar...", theme, cx)),
                )
            })
            .child(list);
        let panel = deferred(anchored().snap_to_window().child(panel)).with_priority(4);
        Some(div().absolute().left(px(-1.)).top(px(if files { 35. } else { 34. })).child(panel).into_any_element())
    }

    /// The button with the chosen file, which opens the list of notes.
    fn render_file_button(&self, field: Field, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let open = self.settings_ui.input.as_ref().is_some_and(|(input, _)| *input == field);
        let chosen = self.setting_text(field);
        let empty = chosen.is_empty();
        let (width, hint) = match field {
            Field::MergeTemplate => (px(167.), "Ejemplo: carpeta/nota"),
            Field::UniqueTemplate => (px(172.), "Ejemplo: carpeta1/nota"),
            _ => (px(250.), "No hay ningún archivo seleccionado"),
        };
        select_look(theme)
            .id(SharedString::from(format!("setting-file-{field:?}")))
            .w(width)
            .pl(px(8.))
            .pr(px(6.))
            .gap(px(4.))
            .when(open, |el| el.child(ring(px(3.), px(5.), colors.background_modifier_border_focus)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(empty, |el| el.text_color(colors.text_faint))
                    .child(if empty { hint.to_owned() } else { chosen }),
            )
            .when(!empty, |el| {
                el.child(clear_button("setting-file-clear", theme).relative().right_0().on_click(cx.listener(move |shell, _, _, cx| {
                    cx.stop_propagation();
                    shell.settings_ui.input = None;
                    shell.write_setting(field, "", cx);
                })))
            })
            .child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(14.), colors.text_normal).flex_none())
            .children(self.render_offers(field, theme, cx))
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                match open {
                    true => shell.settings_ui.input = None,
                    false => shell.focus_setting(field, cx),
                }
                cx.notify();
            }))
            .into_any_element()
    }
}

/// `#8a5cf5`
const DEFAULT_ACCENT: u32 = 0x8a5cf5;

impl PicksColor for AppShell {
    fn picker(&mut self) -> &mut Option<ColorPicker> {
        &mut self.settings_ui.picker
    }

    fn caret_shown(&self) -> bool {
        self.caret_visible
    }

    fn caret_moved(&mut self, cx: &mut Context<Self>) {
        self.reset_caret_blink(cx);
    }

    fn color_picked(&mut self, group: usize, color: u32, cx: &mut Context<Self>) {
        if group == crate::graph_view::color_picker::CARDS {
            return self.tint_cards(color, cx);
        }
        self.change_settings(cx, |settings| settings.accent = (color != DEFAULT_ACCENT).then_some(color));
    }
}

fn select_look(theme: &AppTheme) -> gpui::Div {
    let colors = &theme.colors;
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .h(px(30.))
        .rounded(px(5.))
        .whitespace_nowrap()
        .cursor_pointer()
        .child(button_face(colors.interactive_normal, colors.interactive_hover, true, theme))
}

fn description_line(row: &'static str, line: &Line, theme: &AppTheme) -> AnyElement {
    let colors = &theme.colors;
    let hover = colors.text_normal;
    div()
        .flex()
        .text_size(px(12.))
        .line_height(px(15.6))
        .text_color(colors.text_muted)
        .child(div().min_w_0().child(line.text.clone()))
        .when(line.reference, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("reference-{row}")))
                    .underline()
                    .cursor_pointer()
                    .hover(move |el| el.text_color(hover))
                    .child("referencia de formato")
                    .on_click(|_, _, cx| cx.open_url(FORMAT_REFERENCE)),
            )
        })
        .children(line.sample.clone().map(|sample| div().font_weight(FontWeight::SEMIBOLD).text_color(colors.text_accent).child(sample)))
        .into_any_element()
}
