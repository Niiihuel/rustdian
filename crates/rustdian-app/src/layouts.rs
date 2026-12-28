//! Layouts saved by name (Fase 6 spec, "Espacios de trabajo").

use chrono::Utc;
use gpui::{FontWeight, relative};
use serde::{Deserialize, Serialize};

use super::dialogs::{ButtonKind, Question, close_button, dialog_button, dialog_card};
use super::prompt::active_flair;
use super::recovery::time_ago;
use super::*;
use crate::text_field::TextField;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Layouts {
    pub active: String,
    pub saved: Vec<SavedLayout>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct SavedLayout {
    pub name: String,
    /// In milliseconds.
    modified: i64,
    /// Read only when it is loaded, so one from another version is not lost with the rest.
    layout: serde_json::Value,
}

impl Layouts {
    fn keep(&mut self, name: &str, modified: i64, layout: serde_json::Value) {
        let new = SavedLayout { name: name.into(), modified, layout };
        match self.saved.iter_mut().find(|saved| saved.name == name) {
            Some(saved) => *saved = new,
            None => self.saved.push(new),
        }
    }
}

impl AppShell {
    fn layouts_key(&self) -> Option<String> {
        self.explorer.vault_root.as_ref().map(|root| root.to_string_lossy().into_owned())
    }

    pub(super) fn layouts(&self) -> Layouts {
        let saved = self.layouts_key().and_then(|vault| self.config.layouts.get(&vault));
        saved.and_then(|saved| Layouts::deserialize(saved).ok()).unwrap_or_default()
    }

    fn write_layouts(&mut self, layouts: &Layouts) {
        let (Some(vault), Ok(layouts)) = (self.layouts_key(), serde_json::to_value(layouts)) else { return };
        self.config.layouts.insert(vault, layouts);
        if let Err(error) = self.config.save() {
            eprintln!("Advertencia: no se pudo guardar config.json: {error}");
        }
    }

    fn keep_layout(&self, layouts: &mut Layouts, name: &str) {
        if let Some(layout) = self.workspace_now().and_then(|(_, now)| serde_json::to_value(now).ok()) {
            layouts.keep(name, Utc::now().timestamp_millis(), layout);
        }
    }

    pub(super) fn manage_layouts(&mut self, cx: &mut Context<Self>) {
        self.ask(Question::Layouts { field: TextField::default(), over: None }, cx);
        self.reset_caret_blink(cx);
    }

    /// Over the one in use, or asking for a name when there is none.
    pub(super) fn save_layout(&mut self, cx: &mut Context<Self>) {
        let mut layouts = self.layouts();
        let active = layouts.active.clone();
        if active.is_empty() {
            self.manage_layouts(cx);
        } else if layouts.saved.iter().any(|saved| saved.name == active) {
            self.keep_layout(&mut layouts, &active);
            self.write_layouts(&layouts);
            self.notice("Disposición guardada satisfactoriamente.", cx);
        }
    }

    /// The name written in the window, which stays open.
    pub(super) fn save_layout_as(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.dialog.as_mut().and_then(|dialog| dialog.question.field_mut()) else { return };
        let name = field.text().trim().to_owned();
        if name.is_empty() {
            self.notice("Por favor ingrese un nombre para la nueva disposición.", cx);
            return;
        }
        *field = TextField::default();
        let mut layouts = self.layouts();
        self.keep_layout(&mut layouts, &name);
        layouts.active = name;
        self.write_layouts(&layouts);
        self.notice("Disposición guardada satisfactoriamente.", cx);
        cx.notify();
    }

    pub(super) fn load_layout(&mut self, name: &str, save_first: bool, cx: &mut Context<Self>) {
        let mut layouts = self.layouts();
        let active = layouts.active.clone();
        if save_first && layouts.saved.iter().any(|saved| saved.name == active) {
            self.keep_layout(&mut layouts, &active);
        }
        let Some(saved) = layouts.saved.iter().find(|saved| saved.name == name) else { return };
        let Some(layout) = SavedWorkspace::read(&saved.layout) else {
            self.notice(format!("No se pudo leer la disposición «{name}»."), cx);
            return;
        };
        // The open notes are about to close.
        let Some(root) = self.explorer.vault_root.clone().filter(|_| self.save_open_notes(cx)) else { return };
        layouts.active = name.into();
        self.write_layouts(&layouts);
        self.show_layout(layout, &root);
        self.explorer.selected_path = self.layout.active_file_path().map(Path::to_path_buf);
        self.plugins_changed(cx);
        self.take_focus = true;
        cx.notify();
    }

    fn delete_layout(&mut self, name: &str, cx: &mut Context<Self>) {
        let mut layouts = self.layouts();
        layouts.saved.retain(|saved| saved.name != name);
        self.write_layouts(&layouts);
        if let Some(Question::Layouts { over, .. }) = self.dialog.as_mut().map(|dialog| &mut dialog.question) {
            *over = None;
        }
        cx.notify();
    }

    pub(super) fn render_layouts(&self, field: &TextField, over: Option<usize>, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        const DELETE: &str = "Borrar disposición";
        let colors = &theme.colors;
        let layouts = self.layouts();
        let now = Utc::now().timestamp_millis();
        let hover = colors.background_modifier_hover;
        let empty = layouts.saved.is_empty();
        let rows = layouts.saved.into_iter().enumerate().map(|(at, saved)| {
            let (load, delete) = (saved.name.clone(), saved.name.clone());
            let cross = div()
                .id(("delete-layout", at))
                .relative()
                .group(ICON_GROUP)
                .flex()
                .items_center()
                .justify_center()
                .w(px(24.))
                .h(px(30.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .child(obsidian_icon(ObsidianIcon::X, px(16.), colors.icon_color))
                .on_hover(cx.listener(move |shell, hovered: &bool, _, cx| {
                    if let Some(Question::Layouts { over, .. }) = shell.dialog.as_mut().map(|dialog| &mut dialog.question) {
                        *over = hovered.then_some(at).or(over.filter(|over| *over != at));
                        cx.notify();
                    }
                }))
                .when(over == Some(at), |el| el.child(render_anchored_tooltip("delete-layout", DELETE, TooltipPlacement::Bottom, theme)))
                .on_click(cx.listener(move |shell, _, _, cx| shell.delete_layout(&delete, cx)));
            let name = div()
                .flex()
                .child(div().min_w_0().truncate().child(saved.name.clone()))
                .when(saved.name == layouts.active, |el| el.child(active_flair(theme).mt(px(2.4))));
            let modified = div()
                .text_size(px(12.))
                .line_height(px(15.6))
                .text_color(colors.text_faint)
                .child(format!("Modificada {}", time_ago(now - saved.modified)));
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(div().flex_1().min_w_0().child(name).child(modified))
                .child(dialog_button(("load-layout", at), "Cargar", ButtonKind::Normal, false, theme).on_click(cx.listener(
                    move |shell, _, _, cx| {
                        shell.dialog = None;
                        shell.load_layout(&load, false, cx);
                    },
                )))
                .child(cross)
        });
        let list = div()
            .id("layouts")
            .mt(px(16.))
            .pt(px(12.))
            .pb(px(8.))
            .border_t_1()
            .border_color(colors.divider_color)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(20.))
            .children(rows)
            .scrollable(&scroll_handle("layouts", cx), theme);
        let save = dialog_button("save-layout", "Guardar", ButtonKind::Normal, false, theme)
            .on_click(cx.listener(|shell, _, _, cx| shell.save_layout_as(cx)));
        let name = self
            .dialog_field(field, "Guardar la disposición de espacio de trabajo actual como...", theme, cx)
            .flex_1()
            .min_w_0()
            .h(px(30.))
            .py(px(5.55));
        dialog_card("dialog", theme)
            .max_h(relative(0.85))
            .font_family(theme.typography.font_interface.clone())
            .child(close_button("dialog-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.answer(usize::MAX, cx))))
            .child(div().mb(px(19.3)).font_weight(FontWeight::SEMIBOLD).child("Gestionar disposiciones de espacio de trabajo"))
            .child(div().flex().flex_none().gap(px(8.)).when(empty, |el| el.mb(px(8.))).child(name).child(save))
            .when(!empty, |el| el.child(list))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_a_known_name_takes_its_place() {
        let mut layouts = Layouts::default();
        for (name, modified) in [("a", 1), ("b", 2), ("a", 3)] {
            layouts.keep(name, modified, modified.into());
        }
        let layouts = Layouts::deserialize(serde_json::to_value(&layouts).unwrap()).unwrap();
        let saved: Vec<_> = layouts.saved.iter().map(|saved| (saved.name.as_str(), saved.modified)).collect();
        assert_eq!(saved, [("a", 3), ("b", 2)]);
    }
}
