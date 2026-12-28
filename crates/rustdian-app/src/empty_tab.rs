//! What a tab with nothing open offers (Fase 1 spec, §9).

use super::*;
use crate::command_modal::{ALL_COMMANDS, format_hotkey};

impl AppShell {
    pub(super) fn render_empty_tab(&self, tab: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let choices = [
            (ObsidianIcon::Edit, "Nueva nota", CommandId::CreateNewNote),
            (ObsidianIcon::Search, "Ir a archivo", CommandId::OpenQuickSwitcher),
        ];
        let buttons = choices.into_iter().filter(|(_, _, command)| self.offers(*command)).map(|(icon, label, command)| {
            let keys = ALL_COMMANDS.iter().find(|known| known.id == command);
            let keys = keys.and_then(|known| known.effective_hotkeys(&self.config.settings).into_iter().next());
            div()
                .id((label, tab))
                .flex()
                .items_center()
                .gap(px(8.))
                .h(px(if keys.is_some() { 38.9 } else { 34.9 }))
                .px(px(12.))
                .rounded(px(26.))
                .border_1()
                .border_color(colors.background_modifier_border)
                .hover(move |el| el.bg(hover))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.layout.select_tab_by_id(tab);
                    shell.execute_command(command, cx);
                }))
                .child(obsidian_icon(icon, px(16.), colors.text_normal))
                .child(div().flex_1().child(label))
                .children(keys.map(|keys| {
                    div()
                        .mr(px(-4.))
                        .pl(px(4.))
                        .pr(px(6.))
                        .py(px(2.))
                        .rounded(px(26.))
                        .bg(colors.background_modifier_hover)
                        .child(format_hotkey(&keys).replace('+', " + "))
                }))
        });
        // Centered in the pane, the header included.
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .pb(px(38.))
            .child(
                div()
                    .mt(px(40.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .line_height(px(16.9))
                    .text_color(colors.text_normal)
                    .children(buttons),
            )
            .into_any_element()
    }
}
