//! Plugins, pinned commands, ribbon buttons, fonts and exclusions: the pages that are lists.

use super::pages::{Plugin, Sub};
use super::*;
use crate::shell::daily::RIBBON;

/// A row being dragged to another place of its list.
#[derive(Clone)]
struct DraggedRow {
    at: usize,
    label: String,
    theme: AppTheme,
}

impl Render for DraggedRow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(16.))
            .py(px(11.))
            .rounded(px(8.))
            .bg(self.theme.colors.background_secondary)
            .shadow(self.theme.shadow_s())
            .font_family(self.theme.typography.font_interface.clone())
            .text_size(px(13.))
            .text_color(self.theme.colors.text_normal)
            .child(self.label.clone())
    }
}

struct ListRow {
    icon: Option<ObsidianIcon>,
    label: String,
}

impl AppShell {
    pub(super) fn render_plugins(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let query = self.setting_text(Field::Plugins).to_lowercase();
        let found = PLUGINS.iter().filter(|plugin| [plugin.name, plugin.description].iter().any(|text| text.to_lowercase().contains(&query)));
        let rows: Vec<_> = found.enumerate().map(|(at, plugin)| self.render_plugin(at == 0, plugin, theme, cx)).collect();
        let none = rows.is_empty();
        card(theme)
            .child(div().p(px(16.)).pb(px(8.)).child(self.setting_box(Field::Plugins, "Buscar complementos...", true, theme, cx)))
            .children(rows)
            .when(none, |el| el.child(div().p(px(16.)).text_color(theme.colors.text_muted).child("No se encontraron complementos.")))
            .into_any_element()
    }

    fn render_plugin(&self, first: bool, plugin: &'static Plugin, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let (id, on) = (plugin.id, self.plugin_on(plugin.id));
        list_row(first, theme)
            .child(
                div().flex_1().min_w_0().child(plugin.name).child(
                    div().pt(px(4.)).text_size(px(12.)).line_height(px(15.6)).text_color(colors.text_muted).child(plugin.description),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .children(plugin.page.filter(|_| on).map(|page| {
                        icon_button(SharedString::from(format!("plugin-page-{id}")), ObsidianIcon::Settings, theme)
                            .hover(move |el| el.bg(hover))
                            .on_click(cx.listener(move |shell, _, _, cx| shell.go_to_settings(page, None, cx)))
                    }))
                    .when(plugin.commands && on, |el| {
                        el.child(icon_button(SharedString::from(format!("plugin-keys-{id}")), ObsidianIcon::PlusCircle, theme).hover(move |el| el.bg(hover)).on_click(
                            cx.listener(move |shell, _, _, cx| {
                                shell.go_to_settings(Page::Hotkeys, None, cx);
                                shell.write_setting(Field::Hotkeys, plugin.name, cx);
                            }),
                        ))
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("plugin-{id}")))
                            .ml(px(4.))
                            .child(toggle_sized(id, on, self.settings_ui.switched == Some(id), SMALL_TOGGLE, theme))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.settings_ui.switched = Some(id);
                                shell.change_settings(cx, |settings| settings.toggle_plugin(id));
                                shell.plugins_changed(cx);
                            })),
                    ),
            )
    }

    pub(super) fn render_preview_keys(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let query = self.setting_text(Field::Preview).to_lowercase();
        let group = self.settings_groups(Page::Preview).remove(0);
        let found = group.rows.into_iter().filter(|row| row.name.to_lowercase().contains(query.trim()));
        let rows: Vec<_> = found
            .enumerate()
            .filter_map(|(at, row)| {
                let Control::Switch(on, value) = row.control else { return None };
                let name = row.name;
                Some(list_row(at == 0, theme).min_h(px(35.)).child(div().flex_1().min_w_0().child(name)).child(
                    div()
                        .id(name)
                        .child(toggle_sized(name, on, self.settings_ui.switched == Some(name), SMALL_TOGGLE, theme))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.settings_ui.switched = Some(name);
                            shell.change_settings(cx, |settings| {
                                let value = value(settings);
                                *value = !*value;
                            });
                        })),
                ))
            })
            .collect();
        div()
            .child(group_title(group.title))
            .child(
                card(theme)
                    .child(div().p(px(16.)).pb(px(8.)).child(self.setting_box(Field::Preview, "Filtrar...", true, theme, cx)))
                    .children(rows),
            )
            .into_any_element()
    }

    pub(super) fn render_pinned(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let hover = theme.colors.background_modifier_hover;
        let pinned = &self.config.settings.pinned_commands;
        let rows = pinned
            .iter()
            .map(|key| match ALL_COMMANDS.iter().find(|command| command.config_key() == *key) {
                Some(command) => ListRow { icon: Some(command.id.icon()), label: command.full_label() },
                None => ListRow { icon: Some(ObsidianIcon::QuestionMarkGlyph), label: key.clone() },
            })
            .collect();
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(24.))
                    .mb(px(16.))
                    .px(px(16.))
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Comandos fijados")
                    .child(icon_button("pin-command", ObsidianIcon::Plus, theme).hover(move |el| el.bg(hover)).on_click(cx.listener(|shell, _, _, cx| {
                        shell.settings_ui.input = None;
                        shell.pick_command(cx);
                    }))),
            )
            .child(self.render_list(rows, "No se encontraron comandos.", |settings| Some(&mut settings.pinned_commands), theme, cx))
            .into_any_element()
    }

    pub(super) fn render_settings_sub(&self, sub: Sub, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        match sub {
            Sub::Ribbon => self.render_ribbon_list(theme, cx),
            Sub::Excluded => {
                let hover = theme.colors.background_modifier_hover;
                let rows = self.config.settings.excluded.iter().map(|label| ListRow { icon: None, label: label.clone() }).collect();
                div()
                    .child(div().flex().justify_end().h(px(24.)).mb(px(16.)).px(px(16.)).child(
                        icon_button("add-exclusion", ObsidianIcon::Plus, theme).hover(move |el| el.bg(hover)).on_click(cx.listener(|shell, _, _, cx| {
                            shell.settings_ui.adding_exclusion = true;
                            shell.settings_ui.texts.remove(&Field::Exclusion);
                            shell.focus_setting(Field::Exclusion, cx);
                        })),
                    ))
                    .child(self.render_list(rows, "No se han añadido exclusiones.", |settings| Some(&mut settings.excluded), theme, cx))
                    .into_any_element()
            }
            Sub::InterfaceFont | Sub::TextFont | Sub::MonoFont => self.render_fonts(sub, theme, cx),
        }
    }

    /// The buttons that are shown, in their order, and then the rest to add them back.
    fn render_ribbon_list(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let items = self.ribbon_items();
        let hidden = &self.config.settings.hidden_ribbon;
        let (shown, gone): (Vec<_>, Vec<_>) = items.into_iter().partition(|(label, ..)| !hidden.iter().any(|name| name == label));
        let rows = |items: Vec<super::super::daily::RibbonItem>, shown: bool, cx: &mut Context<Self>| -> Vec<gpui::Stateful<gpui::Div>> {
            items
                .into_iter()
                .enumerate()
                .map(|(at, (label, icon, _))| {
                    let button = icon_button(("ribbon-item", at + if shown { 0 } else { RIBBON.len() }), if shown { ObsidianIcon::X } else { ObsidianIcon::Plus }, theme)
                        .hover(move |el| el.bg(hover))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.change_settings(cx, |settings| match shown {
                                true => settings.hidden_ribbon.push(label.into()),
                                false => settings.hidden_ribbon.retain(|name| name != label),
                            })
                        }));
                    self.draggable_row(at, Some(icon), label.to_owned(), shown, button.into_any_element(), move |shell, from, to, cx| {
                        let mut order: Vec<String> = shell.ribbon_items().iter().map(|(label, ..)| (*label).to_owned()).collect();
                        let hidden = shell.config.settings.hidden_ribbon.clone();
                        order.sort_by_key(|label| hidden.contains(label));
                        let moved = order.remove(from);
                        order.insert(to, moved);
                        shell.change_settings(cx, |settings| settings.ribbon_order = order);
                    }, theme, cx)
                })
                .collect()
        };
        let shown_rows = rows(shown, true, cx);
        let gone_rows = rows(gone, false, cx);
        div()
            .child(card(theme).children(shown_rows))
            .when(!gone_rows.is_empty(), |el| el.child(card(theme).mt(px(24.)).children(gone_rows)))
            .into_any_element()
    }

    fn render_fonts(&self, sub: Sub, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let chosen = sub.fonts(&mut self.config.settings.clone()).map(|fonts| fonts.clone()).unwrap_or_default();
        let typed = self.setting_text(Field::Font).trim().to_owned();
        let known = |name: &str| self.settings_ui.fonts.iter().any(|font| font.eq_ignore_ascii_case(name));
        let query = typed.to_lowercase();
        // shortcut: 200 rows at most, a virtual list when someone has more fonts than that and scrolls to them.
        let found = self.settings_ui.fonts.iter().filter(|name| name.to_lowercase().contains(&query) && !chosen.contains(name)).take(200);
        let new = (!typed.is_empty() && !known(&typed)).then(|| typed.clone());
        let rows: Vec<_> = new.iter().chain(found).cloned().collect();
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(at, name)| {
                let missing = !known(&name);
                let family: SharedString = name.clone().into();
                list_row(at == 0, theme)
                    .id(("font", at))
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().when(!missing, |el| el.font_family(family)).child(name.clone()))
                            .when(missing, |el| {
                                el.child(
                                    div()
                                        .pt(px(4.))
                                        .text_size(px(12.))
                                        .line_height(px(15.6))
                                        .text_color(colors.syntax_important)
                                        .child("No se ha detectado esta fuente en su sistema."),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| shell.add_font(Some(name.clone()), cx)))
            })
            .collect();
        let empty = chosen.is_empty();
        let used = chosen.into_iter().map(|label| ListRow { icon: None, label }).collect();
        let list: fn(&mut Settings) -> Option<&mut Vec<String>> = match sub {
            Sub::InterfaceFont => |settings| Some(&mut settings.interface_fonts),
            Sub::TextFont => |settings| Some(&mut settings.text_fonts),
            _ => |settings| Some(&mut settings.mono_fonts),
        };
        div()
            .map(|el| match empty {
                true => el.child(
                    div()
                        .px(px(12.))
                        .pt(px(14.))
                        .pb(px(27.))
                        .text_size(px(15.))
                        .line_height(px(22.5))
                        .child("No hay ninguna fuente personalizada en uso ahora mismo. Añada una abajo."),
                ),
                false => el.child(div().mt(px(12.)).mb(px(24.)).child(self.render_list(used, "", list, theme, cx))),
            })
            .child(
                card(theme)
                    .child(div().p(px(16.)).pb(px(8.)).child(self.setting_box(Field::Font, "Introducir nombre de la fuente...", true, theme, cx)))
                    .children(rows),
            )
            .into_any_element()
    }

    /// Adds the font that was pressed, or the one written.
    pub(super) fn add_font(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        let name = name.unwrap_or_else(|| self.setting_text(Field::Font).trim().to_owned());
        let Some(sub) = self.settings_ui.sub.filter(|_| !name.is_empty()) else { return };
        self.change_settings(cx, |settings| {
            if let Some(fonts) = sub.fonts(settings)
                && !fonts.contains(&name)
            {
                fonts.push(name);
            }
        });
        self.settings_ui.texts.remove(&Field::Font);
        self.settings_ui.input = None;
        self.focus_setting(Field::Font, cx);
    }

    /// A list of the settings: each row can be removed or dragged to another place.
    fn render_list(&self, rows: Vec<ListRow>, empty: &'static str, list: fn(&mut Settings) -> Option<&mut Vec<String>>, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let hover = theme.colors.background_modifier_hover;
        if rows.is_empty() {
            return card(theme).child(div().p(px(16.)).text_color(theme.colors.text_muted).child(empty));
        }
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(at, row)| {
                let remove = icon_button(("setting-remove", at), ObsidianIcon::X, theme).hover(move |el| el.bg(hover)).on_click(cx.listener(move |shell, _, _, cx| {
                    shell.change_settings(cx, |settings| {
                        if let Some(list) = list(settings).filter(|list| at < list.len()) {
                            list.remove(at);
                        }
                    })
                }));
                self.draggable_row(at, row.icon, row.label, true, remove.into_any_element(), move |shell, from, to, cx| {
                    shell.change_settings(cx, |settings| {
                        if let Some(list) = list(settings).filter(|list| from.max(to) < list.len()) {
                            let moved = list.remove(from);
                            list.insert(to, moved);
                        }
                    })
                }, theme, cx)
            })
            .collect();
        card(theme).children(rows)
    }

    #[allow(clippy::too_many_arguments)]
    fn draggable_row(
        &self,
        at: usize,
        icon: Option<ObsidianIcon>,
        label: String,
        drags: bool,
        button: AnyElement,
        drop_at: impl Fn(&mut Self, usize, usize, &mut Context<Self>) + 'static,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let accent = colors.interactive_accent;
        let dragged = DraggedRow { at, label: label.clone(), theme: theme.clone() };
        list_row(at == 0, theme)
            .id(SharedString::from(format!("list-row-{drags}-{at}")))
            .children(icon.map(|icon| obsidian_icon(icon, px(16.), colors.icon_color).flex_none()))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .child(div().flex().flex_none().gap(px(8.)).child(button).when(drags, |el| {
                el.child(
                    icon_button(("setting-drag", at), ObsidianIcon::Menu, theme)
                        .cursor(CursorStyle::OpenHand)
                        .on_drag(dragged, |row, _, _, cx| cx.new(|_| row.clone())),
                )
            }))
            .when(drags, |el| {
                el.drag_over::<DraggedRow>(move |el, _, _, _| el.border_color(accent))
                    .on_drop(cx.listener(move |shell, row: &DraggedRow, _, cx| {
                        if row.at != at {
                            drop_at(shell, row.at, at, cx);
                        }
                    }))
            })
    }

    pub(super) fn render_exclusion_dialog(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.settings_ui.adding_exclusion {
            return None;
        }
        let colors = &theme.colors;
        let cancel = |shell: &mut Self, cx: &mut Context<Self>| {
            shell.settings_ui.adding_exclusion = false;
            shell.settings_ui.input = None;
            cx.notify();
        };
        let card = dialog_card("exclusion", theme)
            .font_family(theme.typography.font_interface.clone())
            .child(div().mb(px(34.25)).font_weight(FontWeight::SEMIBOLD).child("Añadir exclusión"))
            .child(self.setting_box(Field::Exclusion, "", false, theme, cx).w_full())
            .child(
                div()
                    .pt(px(8.))
                    .text_size(px(13.))
                    .line_height(px(16.9))
                    .text_color(colors.text_faint)
                    .child("Introduce una ruta o una expresión regular, p. ej., /daily-.*/"),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .pt(px(37.5))
                    .child(dialog_button("exclusion-done", "Listo", ButtonKind::Accent, false, theme).on_click(cx.listener(|shell, _, _, cx| shell.add_exclusion(cx))))
                    .child(dialog_button("exclusion-cancel", "Cancelar", ButtonKind::Normal, false, theme).on_click(cx.listener(move |shell, _, _, cx| cancel(shell, cx)))),
            )
            .child(close_button("exclusion-close", theme).on_click(cx.listener(move |shell, _, _, cx| cancel(shell, cx))));
        let backdrop = dialog_backdrop("exclusion-backdrop", card, theme).on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| {
            cx.stop_propagation();
            cancel(shell, cx);
        }));
        Some(backdrop.into_any_element())
    }

    pub(super) fn add_exclusion(&mut self, cx: &mut Context<Self>) {
        let text = self.setting_text(Field::Exclusion).trim().to_owned();
        self.settings_ui.texts.remove(&Field::Exclusion);
        self.settings_ui.adding_exclusion = false;
        self.settings_ui.input = None;
        if !text.is_empty() {
            self.change_settings(cx, |settings| {
                if !settings.excluded.contains(&text) {
                    settings.excluded.push(text);
                }
            });
        }
        cx.notify();
    }
}

/// `.mod-list .setting-item`
pub(super) fn list_row(first: bool, theme: &AppTheme) -> gpui::Div {
    div()
        .relative()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(40.))
        .px(px(16.))
        .py(px(8.))
        .when(!first, |el| {
            // The line does not reach the edges.
            el.child(div().absolute().top_0().left(px(16.)).right(px(16.)).h(px(1.)).bg(theme.colors.background_modifier_border))
        })
}
