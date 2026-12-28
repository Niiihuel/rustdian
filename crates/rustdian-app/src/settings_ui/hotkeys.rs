//! The keys of each command.

use super::lists::list_row;
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Assigned {
    #[default]
    All,
    Any,
    Mine,
    None,
    Conflicts,
}

impl AppShell {
    pub(in crate::shell) fn custom_command(&self, key: &Keystroke) -> Option<CommandId> {
        if !hotkey_allowed(key) {
            return None;
        }
        let key = key.unparse();
        ALL_COMMANDS.iter().find_map(|command| {
            let keys = self.config.settings.hotkeys.get(&command.config_key())?;
            keys.contains(&key).then_some(command.id)
        })
    }

    /// The keys the editor has by default.
    pub(in crate::shell) fn editor_command(&self, key: &Keystroke) -> Option<CommandId> {
        if !hotkey_allowed(key) {
            return None;
        }
        let key = key.unparse();
        let ours = |command: &&CommandDescriptor| {
            matches!(command.id, CommandId::Edit(_) | CommandId::FindInNote | CommandId::ReplaceInNote | CommandId::FollowLink(_) | CommandId::NewNoteRight | CommandId::OpenHelp | CommandId::EditTitle)
        };
        let command = ALL_COMMANDS.iter().filter(ours).find(|command| command.effective_hotkeys(&self.config.settings).contains(&key))?;
        Some(command.id).filter(|command| self.offers(*command))
    }

    /// Takes the keys of a command, or those to filter by. Escape leaves it.
    pub(super) fn capture_hotkey(&mut self, key: &Keystroke, cx: &mut Context<Self>) -> bool {
        let ui = &mut self.settings_ui;
        if !ui.capture_filter && ui.capture.is_none() {
            return false;
        }
        if key.key != "escape" && !hotkey_allowed(key) {
            return true;
        }
        let capture = ui.capture.take();
        let filter = std::mem::take(&mut ui.capture_filter);
        if key.key == "escape" {
        } else if filter {
            self.write_setting(Field::Hotkeys, &format_hotkey(&key.unparse()).replace('+', " + "), cx);
        } else if let Some(command) = ALL_COMMANDS.iter().find(|command| Some(command.id) == capture) {
            let mut keys = command.effective_hotkeys(&self.config.settings);
            if !keys.contains(&key.unparse()) {
                keys.push(key.unparse());
            }
            self.change_settings(cx, |settings| drop(settings.hotkeys.insert(command.config_key(), keys)));
        }
        // They were off so that the keys arrive here.
        bind_keys(cx, &self.config.settings);
        cx.notify();
        true
    }

    fn start_capture(&mut self, command: Option<CommandId>, cx: &mut Context<Self>) {
        self.settings_ui.input = None;
        self.settings_ui.capture = command;
        self.settings_ui.capture_filter = command.is_none();
        cx.clear_key_bindings();
        cx.notify();
    }

    pub(super) fn render_hotkeys(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let settings = &self.config.settings;
        let query = self.setting_text(Field::Hotkeys).to_lowercase();
        let mut uses: HashMap<String, usize> = HashMap::new();
        for key in ALL_COMMANDS.iter().flat_map(|command| command.effective_hotkeys(settings)) {
            *uses.entry(key).or_default() += 1;
        }
        let conflicts = uses.values().filter(|uses| **uses > 1).count();
        let shown = self.settings_ui.assigned;
        let mut rows: Vec<_> = ALL_COMMANDS
            .iter()
            .enumerate()
            .map(|(index, command)| (index, *command, command.full_label(), command.effective_hotkeys(settings)))
            .filter(|(_, command, label, keys)| {
                let wanted = match shown {
                    Assigned::All => true,
                    Assigned::Any => !keys.is_empty(),
                    Assigned::Mine => settings.hotkeys.contains_key(&command.config_key()),
                    Assigned::None => keys.is_empty(),
                    Assigned::Conflicts => keys.iter().any(|key| uses[key] > 1),
                };
                let written = |key: &String| format_hotkey(key).replace('+', " + ").to_lowercase().contains(&query);
                wanted && (label.to_lowercase().contains(&query) || keys.iter().any(written))
            })
            .collect();
        rows.sort_by_cached_key(|(.., label, _)| rustdian_core::name_key(label));
        let pill = |filter: Assigned, label: SharedString, cx: &mut Context<Self>| {
            let on = filter == shown;
            let red = colors.background_modifier_error;
            let edge = match (on, filter) {
                (true, _) => colors.interactive_accent,
                (_, Assigned::Conflicts) => red,
                _ => colors.background_modifier_border,
            };
            div()
                .id(("assigned", filter as usize))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(24.))
                .border_1()
                .border_color(edge)
                .text_size(px(12.))
                .line_height(px(15.6))
                .cursor_pointer()
                .text_color(if on { colors.text_on_accent } else if filter == Assigned::Conflicts { red } else { colors.text_muted })
                .map(|el| if on { el.bg(colors.interactive_accent) } else { el.hover(move |el| el.bg(hover)) })
                .child(label)
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.settings_ui.assigned = filter;
                    cx.notify();
                }))
        };
        let mut pills = Vec::new();
        if conflicts > 0 {
            pills.push(pill(Assigned::Conflicts, format!("Conflictos ({conflicts})").into(), cx));
        }
        for (filter, label) in [(Assigned::All, "Todos"), (Assigned::Any, "Asignados"), (Assigned::Mine, "Asignados por mí"), (Assigned::None, "No asignados")] {
            pills.push(pill(filter, label.into(), cx));
        }
        let filtering = self.settings_ui.capture_filter;
        let by_keys = icon_button("hotkeys-by-keys", ObsidianIcon::Keyboard, theme)
            .absolute()
            .right(px(3.))
            .size(px(20.))
            .when(filtering, |el| el.bg(colors.interactive_accent))
            .hover(move |el| el.bg(hover))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|shell, _, _, cx| shell.start_capture(None, cx)));
        let filter = if filtering { "Presione las teclas..." } else { "Filtrar..." };
        let filled = !query.is_empty();
        let search = self.setting_box(Field::Hotkeys, filter, true, theme, cx).child(by_keys.when(filled, |el| el.right(px(28.))));
        let none = rows.is_empty();
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(at, (index, command, label, keys))| self.render_hotkey_row(at == 0, index, command, label, keys, &uses, theme, cx))
            .collect();
        card(theme)
            .child(div().p(px(16.)).pb(px(8.)).child(search).child(div().flex().flex_wrap().gap(px(6.)).pt(px(12.)).pb(px(4.)).children(pills)))
            .children(rows)
            .when(none, |el| el.child(div().px(px(16.)).pb(px(16.)).text_color(colors.text_muted).child("No se encontraron atajos.")))
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_hotkey_row(
        &self,
        first: bool,
        index: usize,
        command: CommandDescriptor,
        label: String,
        keys: Vec<String>,
        uses: &HashMap<String, usize>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let capturing = self.settings_ui.capture == Some(command.id);
        let custom = self.config.settings.hotkeys.contains_key(&command.config_key());
        let chip = || div().flex().flex_none().items_center().gap(px(4.)).px(px(8.)).py(px(2.)).rounded(px(24.)).bg(hover).text_size(px(12.)).line_height(px(15.6));
        let empty = keys.is_empty() && !capturing;
        let chips: Vec<_> = keys
            .iter()
            .enumerate()
            .map(|(position, key)| {
                let mut rest = keys.clone();
                rest.remove(position);
                let text = format_hotkey(key).replace('+', " + ");
                chip()
                    .h(px(20.))
                    .pr(px(4.))
                    .when(uses.get(key).is_some_and(|uses| *uses > 1), |el| el.text_color(colors.background_modifier_error))
                    .child(text)
                    .child(
                        div()
                            .id(SharedString::from(format!("hotkey-{index}-{position}")))
                            .group(ICON_GROUP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(16.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(move |el| el.bg(hover))
                            .child(obsidian_icon(ObsidianIcon::X, px(14.), colors.text_muted))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.change_settings(cx, |settings| drop(settings.hotkeys.insert(command.config_key(), rest.clone())));
                            })),
                    )
            })
            .collect();
        list_row(first, theme)
            .child(div().flex_1().min_w_0().child(label))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .when(custom, |el| {
                        el.child(icon_button(("hotkey-reset", index), ObsidianIcon::RotateCcw, theme).hover(move |el| el.bg(hover)).on_click(cx.listener(
                            move |shell, _, _, cx| shell.change_settings(cx, |settings| drop(settings.hotkeys.remove(&command.config_key()))),
                        )))
                    })
                    .child(
                        div()
                            .flex()
                            .gap(px(4.))
                            .children(chips)
                            .when(empty, |el| el.child(chip().child("Vacío")))
                            .when(capturing, |el| el.child(chip().bg(colors.interactive_accent).text_color(colors.text_on_accent).child("Presione las teclas..."))),
                    )
                    .child(
                        div()
                            .id(("hotkey-add", index))
                            .group(ICON_GROUP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(24.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .hover(move |el| el.bg(hover))
                            .child(obsidian_icon(ObsidianIcon::PlusCircle, px(16.), if capturing { colors.text_accent } else { colors.icon_color }))
                            .on_click(cx.listener(move |shell, _, _, cx| match shell.settings_ui.capture == Some(command.id) {
                                true => drop(shell.capture_hotkey(&Keystroke::parse("escape").unwrap(), cx)),
                                false => shell.start_capture(Some(command.id), cx),
                            })),
                    ),
            )
    }
}

fn hotkey_allowed(key: &Keystroke) -> bool {
    let mods = key.modifiers;
    let name = key.key.as_str();
    let function = name.strip_prefix('f').is_some_and(|number| number.parse::<u8>().is_ok());
    if !(mods.control || mods.platform || mods.alt || function) {
        return false;
    }
    // What every text field does with Ctrl stays as it is.
    if mods.secondary()
        && !mods.alt
        && !mods.shift
        && matches!(name, "a" | "c" | "v" | "x" | "y" | "z" | "left" | "right" | "home" | "end" | "backspace" | "delete")
    {
        return false;
    }
    !matches!(name, "shift" | "alt" | "control" | "super" | "cmd" | "escape")
}
