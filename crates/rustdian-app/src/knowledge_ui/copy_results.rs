//! The window that writes the found files as a list to copy (Fase 4 spec, §2.3).

use gpui::{ClipboardItem, FontWeight, HighlightStyle, StyledText};

use super::*;
use crate::graph_view::{TOGGLE, toggle_sized};
use crate::shell::dialogs::{ButtonKind, Question, close_button, dialog_button, dialog_card};

/// What `.obsidian/global-search.json` calls each choice, and its name on screen.
const LINKS: [(&str, &str); 3] = [("none", "Ninguno"), ("wikilink", "Enlace wiki"), ("markdown", "Enlace Markdown")];
const LISTS: [(&str, &str); 4] = [("none", "Ninguno"), ("-", "Guion (-)"), ("*", "Asterisco (*)"), ("num", "Lista numerada")];
const PLUGIN: &str = "global-search";
const LINK: &str = "Estilo de enlace";
const LIST: &str = "Prefijo de lista";
const FULL_PATH: &str = "Mostrar ruta";

#[derive(Clone, Copy, Default)]
pub(in crate::shell) struct CopyStyle {
    full_path: bool,
    link: usize,
    list: usize,
    /// The switch was just flipped, to animate it.
    flipped: bool,
}

/// `files` are paths of the vault.
fn written(files: &[String], style: CopyStyle) -> String {
    let lines = files.iter().enumerate().map(|(at, path)| {
        let file = path.rsplit('/').next().unwrap_or(path);
        let name = file.strip_suffix(".md").unwrap_or(file);
        let place = if style.full_path { path } else { name };
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let link = match LINKS[style.link].0 {
            "wikilink" => format!("[[{place}]]"),
            "markdown" => format!("[{stem}]({place})"),
            _ => place.to_owned(),
        };
        match LISTS[style.list].0 {
            "none" => link,
            "num" => format!("{}. {link}", at + 1),
            mark => format!("{mark} {link}"),
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

impl AppShell {
    pub(super) fn ask_copy_results(&mut self, cx: &mut Context<Self>) {
        let place = |key, choices: &[(&str, &str)]| {
            let kept = self.plugin_text(PLUGIN, key).unwrap_or_default();
            choices.iter().position(|(id, _)| *id == kept).unwrap_or(0)
        };
        let style = CopyStyle {
            full_path: self.plugin_text(PLUGIN, "showFullPath").is_some_and(|on| on == "true"),
            link: place("linkStyle", &LINKS),
            list: place("listStyle", &LISTS),
            flipped: false,
        };
        self.ask(Question::CopyResults(style), cx);
    }

    fn results_text(&self, style: CopyStyle) -> String {
        let files: Vec<_> = self.global_search.results.iter().filter_map(|file| self.vault_path(&file.path)).collect();
        written(&files, style)
    }

    fn change_copy_style(&mut self, change: impl FnOnce(&mut CopyStyle), cx: &mut Context<Self>) {
        let Some(Question::CopyResults(style)) = self.dialog.as_mut().map(|dialog| &mut dialog.question) else { return };
        style.flipped = false;
        change(style);
        let style = *style;
        let kept = [
            ("showFullPath", style.full_path.into()),
            ("linkStyle", LINKS[style.link].0.into()),
            ("listStyle", LISTS[style.list].0.into()),
        ];
        for (key, value) in kept {
            if let Err(error) = self.write_plugin_text(PLUGIN, key, value) {
                eprintln!("Advertencia: no se pudo guardar {PLUGIN}.json: {error}");
            }
        }
        cx.notify();
    }

    fn choose_copy_style(&mut self, name: &str, at: usize, cx: &mut Context<Self>) {
        self.change_copy_style(|style| if name == LINK { style.link = at } else { style.list = at }, cx);
    }

    pub(in crate::shell) fn copy_results_key(&mut self, style: CopyStyle, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let menu = self.settings_ui.menu;
        match (event.keystroke.key.as_str(), menu) {
            ("escape", None) => self.answer(usize::MAX, cx),
            ("escape", Some(_)) => self.settings_ui.menu = None,
            ("up", Some((name, at))) => self.settings_ui.menu = Some((name, at.saturating_sub(1))),
            ("down", Some((name, at))) => {
                let last = if name == LINK { LINKS.len() } else { LISTS.len() } - 1;
                self.settings_ui.menu = Some((name, (at + 1).min(last)));
            }
            ("enter", Some((name, at))) => {
                self.settings_ui.menu = None;
                self.choose_copy_style(name, at, cx);
            }
            ("c", None) if event.keystroke.modifiers.secondary() => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.results_text(style)));
            }
            _ => {}
        }
        cx.notify();
    }

    pub(in crate::shell) fn render_copy_results(&self, style: CopyStyle, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let text = self.results_text(style);
        // shortcut: the list can be copied but not edited first, use a text area with several lines if someone needs it.
        let selected = HighlightStyle { background_color: Some(colors.selection_background), ..HighlightStyle::default() };
        let all = 0..text.len();
        let list = div()
            .relative()
            .flex_none()
            .h(px(172.))
            .rounded(px(5.))
            .border_1()
            .border_color(gpui::transparent_black())
            .bg(colors.background_modifier_form_field)
            .text_size(px(13.))
            .line_height(px(16.9))
            .child(ring(px(3.), px(4.), colors.background_modifier_border_focus))
            .child(
                div()
                    .id("copy-results")
                    .size_full()
                    .px(px(8.))
                    .py(px(4.))
                    .child(StyledText::new(text).with_highlights([(all, selected)]))
                    .scrollable(&scroll_handle("copy-results", cx), theme),
            );
        let switch = div()
            .id("copy-full-path")
            .flex_none()
            .child(toggle_sized(FULL_PATH, style.full_path, style.flipped, TOGGLE, theme))
            .on_click(cx.listener(|shell, _, _, cx| {
                shell.change_copy_style(|style| (style.full_path, style.flipped) = (!style.full_path, true), cx);
            }));
        let names = |choices: &[(&'static str, &'static str)]| choices.iter().map(|(_, name)| (*name).into()).collect();
        let link = self.render_select(LINK, names(&LINKS), style.link, |shell, at, cx| shell.choose_copy_style(LINK, at, cx), theme, cx);
        let prefix = self.render_select(LIST, names(&LISTS), style.list, |shell, at, cx| shell.choose_copy_style(LIST, at, cx), theme, cx);
        let rows = [
            (FULL_PATH, "Muestra la ruta completa del archivo en lugar de solo el nombre de archivo.", switch.into_any_element()),
            (LINK, "Opcionalmente convierte cada archivo en un enlace.", link.into_any_element()),
            (LIST, "Opcionalmente añade un prefijo de elemento de lista a cada resultado.", prefix.into_any_element()),
        ];
        let rows = rows.into_iter().enumerate().map(|(at, (name, about, control))| {
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.))
                .border_t_1()
                // The box above covers the first line.
                .border_color(if at == 0 { gpui::transparent_black() } else { colors.background_modifier_border })
                .pt(px(16.))
                .when(at < 2, |el| el.pb(px(16.)))
                .text_size(px(13.))
                .line_height(px(16.9))
                .child(
                    div().child(name).child(div().pt(px(4.)).text_size(px(12.)).line_height(px(15.6)).text_color(colors.text_muted).child(about)),
                )
                .child(control)
        });
        let copy = dialog_button("copy-results-button", "Copiar resultados", ButtonKind::Accent, false, theme).on_click(cx.listener(move |shell, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(shell.results_text(style)));
            shell.notice("Resultados copiados al portapapeles.", cx);
        }));
        let done = dialog_button("copy-results-done", "Listo", ButtonKind::Normal, false, theme)
            .on_click(cx.listener(|shell, _, _, cx| shell.answer(usize::MAX, cx)));
        dialog_card("dialog", theme)
            .font_family(theme.typography.font_interface.clone())
            .child(close_button("dialog-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.answer(usize::MAX, cx))))
            .child(div().mb(px(11.25)).font_weight(FontWeight::SEMIBOLD).child("Copiar resultados de búsqueda"))
            .child(list)
            .children(rows)
            .child(div().flex().justify_end().gap(px(8.)).mt(px(22.5)).child(copy).child(done))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_are_written_as_asked() {
        let files = ["Carpeta/Nota.md".to_owned(), "Foto.png".to_owned()];
        let text = |full_path, link, list| written(&files, CopyStyle { full_path, link, list, flipped: false });
        assert_eq!(text(false, 0, 0), "Nota\nFoto.png");
        assert_eq!(text(true, 1, 1), "- [[Carpeta/Nota.md]]\n- [[Foto.png]]");
        assert_eq!(text(true, 2, 3), "1. [Nota](Carpeta/Nota.md)\n2. [Foto](Foto.png)");
    }
}
