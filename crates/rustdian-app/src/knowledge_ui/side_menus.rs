//! Right-click menus of the right sidebar and what they do (spec de la Fase 5, §11).

use super::properties::{fixed_type, rewrite_header, same_name};
use super::side_panels::ring;
use super::*;
use crate::text_field::{FieldKey, FieldText, TextField};

/// What a sidebar tab shows instead of the active note.
#[derive(Clone, PartialEq)]
pub(in crate::shell) enum Anchor {
    Pinned(Option<PathBuf>),
    Linked(usize),
}

/// What waits for a click on the note to link it with.
#[derive(Clone, Copy, PartialEq)]
pub(in crate::shell) enum Linking {
    Panel(Panel),
    Tab(usize),
}

impl KnowledgeState {
    /// The note that a tab is about without being it.
    pub fn viewed_note(&self, tab: usize) -> Option<&Path> {
        self.linked_tabs.get(&tab).or_else(|| self.local_graphs.get(&tab)).map(PathBuf::as_path)
    }

    /// Notes that views opened again are about.
    pub fn set_viewed(&mut self, views: Vec<(usize, TabKind, PathBuf)>) {
        for (id, kind, path) in views {
            if kind == TabKind::LocalGraph { &mut self.local_graphs } else { &mut self.linked_tabs }.insert(id, path);
        }
    }

    /// A new tab shows the same as another one, which may not be a note.
    pub fn copy_view(&mut self, from: usize, to: usize) {
        for notes in [&mut self.linked_tabs, &mut self.local_graphs] {
            if let Some(path) = notes.get(&from).cloned() {
                notes.insert(to, path);
            }
        }
    }

    pub fn property_merge_open(&self) -> bool {
        self.property_merge.is_some()
    }
}

impl AppShell {
    // --- Tabs

    pub(super) fn panel_tab(&self, panel: Panel) -> Option<&TabItem> {
        let tab = match self.knowledge.anchors.get(&panel) {
            Some(Anchor::Linked(tab)) => self.layout.find_tab_by_id(*tab),
            Some(Anchor::Pinned(Some(path))) => self.layout.find_tab_by_path(path),
            _ => None,
        };
        // A panel in a tab does not take the note away from the others.
        let shown = || {
            let active = self.layout.note_tab()?;
            match self.knowledge.linked_tabs.get(&active.id) {
                Some(path) => self.layout.find_tab_by_path(path),
                None => Some(active),
            }
        };
        tab.or_else(shown).filter(|tab| matches!(tab.kind, TabKind::MarkdownFile | TabKind::Attachment))
    }

    /// The note of a links panel. A pinned one stays even after its tab closes.
    pub(in crate::shell) fn panel_path(&self, panel: Panel) -> Option<PathBuf> {
        match self.knowledge.anchors.get(&panel) {
            Some(Anchor::Pinned(Some(path))) => Some(path.clone()),
            _ => self.panel_tab(panel)?.file_path.clone(),
        }
    }

    /// Pinning a panel to its note and linking it with a tab.
    pub(super) fn anchor_items(&self, tab: Panel) -> [Option<MenuItem>; 2] {
        let anchor = self.knowledge.anchors.get(&tab);
        let pinned = matches!(anchor, Some(Anchor::Pinned(_)));
        let linked = matches!(anchor, Some(Anchor::Linked(_)));
        [
            Some(MenuItem::new(if pinned { "Desfijar" } else { "Fijar" }, Some(ObsidianIcon::Pin), move |shell, _, cx| {
                let path = shell.panel_path(tab);
                shell.set_anchor(tab, (!pinned).then_some(Anchor::Pinned(path)), cx);
            })),
            Some(MenuItem::new(
                if linked { "Desvincular pestaña" } else { "Vincular con pestaña..." },
                Some(ObsidianIcon::Link),
                move |shell, _, cx| {
                    shell.knowledge.linking = (!linked).then_some(Linking::Panel(tab));
                    if linked {
                        shell.set_anchor(tab, None, cx);
                    }
                },
            )),
        ]
    }

    pub(in crate::shell) fn set_anchor(&mut self, tab: Panel, anchor: Option<Anchor>, cx: &mut Context<Self>) {
        match anchor {
            Some(anchor) => self.knowledge.anchors.insert(tab, anchor),
            None => self.knowledge.anchors.remove(&tab),
        };
        cx.notify();
    }

    /// While choosing the tab to link with, the note under the pointer is tinted.
    pub(in crate::shell) fn link_overlay(&self, tab: Option<&crate::workspace_state::TabItem>, top: Pixels, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let linking = self.knowledge.linking?;
        let tab = tab.filter(|tab| tab.file_path.is_some() && linking != Linking::Tab(tab.id))?.id;
        let tint = theme.colors.interactive_accent.opacity(0.5);
        let overlay = div()
            .id(("link-overlay", tab))
            .occlude()
            .absolute()
            .top(top)
            .bottom_0()
            .left_0()
            .right_0()
            .hover(move |el| el.bg(tint))
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.knowledge.linking = None;
                match linking {
                    Linking::Panel(panel) => shell.set_anchor(panel, Some(Anchor::Linked(tab)), cx),
                    Linking::Tab(other) => shell.layout.link_tabs(other, tab),
                }
                cx.notify();
            }));
        Some(overlay.into_any_element())
    }

    // --- Properties of the whole vault

    pub(super) fn show_vault_property_menu(&mut self, key: String, automatic: PropertyKind, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.tree_keeps_keys(Panel::AllProperties);
        let picked = self.picks(Panel::AllProperties).rows;
        if picked.len() > 1 && picked.contains(&key) {
            return self.show_picked_properties_menu(key, picked, position, cx);
        }
        let types = self.type_items(&key, automatic, Self::save_property_type);
        let fixed = fixed_type(&key).is_some();
        let (rename, delete) = (key.clone(), key.clone());
        let items = vec![
            Some(MenuItem::new("Renombrar", Some(ObsidianIcon::EditThree), move |shell, _, cx| {
                let mut field = TextField::new(rename.clone());
                field.select_all();
                shell.knowledge.property_rename = Some((rename.clone(), field));
                shell.editing_search = false;
                shell.knowledge.filter_focused = None;
                shell.reset_caret_blink(cx);
            }).disabled(fixed)),
            Some(MenuItem::new("Tipo de propiedad", Some(ObsidianIcon::Menu), |_, _, _| {}).submenu(types)),
            None,
            // Like the original, this does not ask first.
            Some(
                MenuItem::new("Eliminar propiedad", Some(ObsidianIcon::Trash2), move |shell, _, cx| shell.delete_vault_property(&delete, cx)).danger().disabled(fixed),
            ),
        ];
        self.show_menu(position, items, cx);
        self.knowledge.property_focus = Some(key);
    }

    /// What is chosen is for all of them.
    fn show_picked_properties_menu(&mut self, key: String, picked: Vec<String>, position: Point<Pixels>, cx: &mut Context<Self>) {
        let fixed = picked.iter().any(|name| fixed_type(name).is_some());
        let mut types = Vec::new();
        for (label, icon, kind) in [("Automático", ObsidianIcon::Loader, None)].into_iter().filter(|_| !fixed).chain(PropertyKind::CHOICES.map(|kind| (kind.label(), kind.icon(), Some(kind)))) {
            let picked = picked.clone();
            let item = MenuItem::new(label, Some(icon), move |shell, _, cx| picked.iter().for_each(|name| shell.save_property_type(name.clone(), kind, cx)));
            types.push(Some(if kind.is_none() { item.danger() } else { item.disabled(fixed) }));
        }
        let items = vec![
            Some(MenuItem::new("Tipo de propiedad", Some(ObsidianIcon::Menu), |_, _, _| {}).submenu(types)),
            Some(
                MenuItem::new("Eliminar propiedades", Some(ObsidianIcon::Trash2), move |shell, _, cx| picked.iter().for_each(|name| shell.delete_vault_property(name, cx)))
                    .danger()
                    .disabled(fixed),
            ),
        ];
        self.show_menu(position, items, cx);
        self.knowledge.property_focus = Some(key);
    }

    pub(super) fn delete_vault_property(&mut self, name: &str, cx: &mut Context<Self>) {
        let key = name.to_lowercase();
        self.change_vault_property(name, cx, |properties| properties.retain(|p| p.key.to_lowercase() != key));
    }

    /// Rewrites the header of every note that has the property.
    fn change_vault_property(&mut self, key: &str, cx: &mut Context<Self>, change: impl Fn(&mut Vec<Property>)) {
        let Some(root) = self.explorer.vault_root.clone() else {
            return;
        };
        let mut failed = Vec::new();
        for path in self.knowledge.index.notes_with_property(key) {
            let open = self.layout.find_tab_by_path(&path).map(|tab| tab.id);
            let done = match open {
                Some(tab) => self.change_properties(tab, cx, &change),
                None => load_search_hit(&root, &path).is_some_and(|text| {
                    rewrite_header(&text, &change)
                        .is_ok_and(|(yaml, header)| std::fs::write(&path, format!("{yaml}{}", &text[header..])).is_ok())
                }),
            };
            if !done {
                failed.push(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
            }
        }
        if !failed.is_empty() {
            self.explorer.status_notice = Some(format!("No se pudo cambiar la propiedad en: {}", failed.join(", ")));
        }
        self.refresh_explorer_tree(cx);
        cx.notify();
    }

    pub(super) fn commit_property_rename(&mut self, cx: &mut Context<Self>) {
        let Some((from, field)) = self.knowledge.property_rename.take() else {
            return;
        };
        cx.notify();
        let to = field.text().trim().to_owned();
        if to.is_empty() || to == from {
            return;
        }
        let lower = to.to_lowercase();
        let existing = self.knowledge.index.properties().find(|property| property.key.to_lowercase() == lower);
        match existing.filter(|_| lower != from.to_lowercase()).map(|property| property.key.clone()) {
            Some(existing) => self.knowledge.property_merge = Some((from, existing)),
            None => self.rename_vault_property(&from, &to, cx),
        }
    }

    fn rename_vault_property(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        self.change_vault_property(from, cx, |properties| rename_property(properties, from, to));
        if let Some(kind) = self.knowledge.property_types.get(from).copied() {
            self.save_property_type(from.to_owned(), None, cx);
            if !self.knowledge.property_types.contains_key(to) {
                self.save_property_type(to.to_owned(), Some(kind), cx);
            }
        }
    }

    fn finish_property_merge(&mut self, accept: bool, cx: &mut Context<Self>) {
        if let Some((from, to)) = self.knowledge.property_merge.take().filter(|_| accept) {
            self.rename_vault_property(&from, &to, cx);
        }
        cx.notify();
    }

    pub(in crate::shell) fn handle_side_menu_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        if self.knowledge.property_merge.is_some() {
            if matches!(key, "enter" | "escape") {
                self.finish_property_merge(key == "enter", cx);
            }
            return true;
        }
        if self.knowledge.linking.is_some() && key == "escape" {
            self.knowledge.linking = None;
            cx.notify();
            return true;
        }
        let Some((_, field)) = &mut self.knowledge.property_rename else {
            return false;
        };
        match key {
            "enter" => self.commit_property_rename(cx),
            "escape" => self.knowledge.property_rename = None,
            _ => {
                if field.key(event, cx) == FieldKey::Ignored {
                    return false;
                }
                self.reset_caret_blink(cx);
            }
        }
        cx.notify();
        true
    }

    /// The name of a property while it is being changed.
    pub(super) fn property_rename_field(&self, key: &str, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, field) = self.knowledge.property_rename.as_ref().filter(|(name, _)| name == key)?;
        let text = self.field_text("property-rename", field, "", true, theme, cx, |shell| {
            shell.knowledge.property_rename.as_mut().map(|(_, field)| field)
        });
        Some(div().flex_1().min_w_0().text_color(theme.colors.text_normal).cursor_text().child(text).into_any_element())
    }

    /// The text of a field whose value `get` finds.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::shell) fn field_text(
        &self,
        id: &'static str,
        field: &TextField,
        placeholder: impl Into<SharedString>,
        focused: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
        get: fn(&mut Self) -> Option<&mut TextField>,
    ) -> FieldText {
        let shell = cx.entity();
        FieldText {
            id: id.into(),
            field: field.clone(),
            placeholder: placeholder.into(),
            focused,
            caret_visible: self.caret_visible,
            placeholder_color: theme.colors.text_faint,
            caret_color: theme.colors.caret_color,
            selection_color: theme.colors.selection_background,
            on_press: std::rc::Rc::new(move |at, extend, clicks, _, cx| {
                shell.update(cx, |shell, cx| {
                    if let Some(field) = get(shell) {
                        field.press(at, extend, clicks);
                    }
                    shell.reset_caret_blink(cx);
                    cx.notify();
                })
            }),
        }
    }

    pub(in crate::shell) fn render_property_merge(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (from, to) = self.knowledge.property_merge.as_ref()?;
        let colors = &theme.colors;
        let button = |id: &'static str, label: &'static str, accept: bool, cx: &mut Context<Self>| {
            let (bg, hover, text) = if accept {
                (colors.interactive_accent, colors.interactive_accent_hover, colors.text_on_accent)
            } else {
                (colors.interactive_normal, colors.interactive_hover, colors.text_normal)
            };
            div()
                .id(id)
                .relative()
                .flex()
                .items_center()
                .h(px(30.))
                .px(px(12.))
                .rounded(px(5.))
                .bg(bg)
                .hover(move |el| el.bg(hover))
                .cursor_pointer()
                .text_size(theme.typography.ui_small)
                .text_color(text)
                .when(accept, |el| el.child(ring(px(3.), px(5.), colors.background_modifier_border_focus)))
                .child(label)
                .on_click(cx.listener(move |shell, _, _, cx| shell.finish_property_merge(accept, cx)))
        };
        let card = div()
            .id("property-merge")
            .relative()
            .w(px(560.))
            .p(px(16.))
            .rounded(theme.radius.l)
            .border_1()
            .border_color(colors.background_modifier_border_hover)
            .bg(colors.background_primary)
            .shadow(theme.modal_shadow())
            .text_size(px(15.))
            .line_height(px(19.5))
            .text_color(colors.text_normal)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                crate::shell::dialogs::close_button("property-merge-close", theme)
                    .on_click(cx.listener(|shell, _, _, cx| shell.finish_property_merge(false, cx))),
            )
            .child(
                div()
                    .mb(px(11.25))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("Combinar la propiedad “{from}” con “{to}”?")),
            )
            .child(format!("En caso de conflicto, los valores serán combinados o se usará el valor de “{from}”."))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .mt(px(22.5))
                    .child(button("property-merge-cancel", "Cancelar", false, cx))
                    .child(button("property-merge-accept", "Guardar", true, cx)),
            );
        let backdrop = div()
            .id("property-merge-backdrop")
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(colors.modal_backdrop_color)
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.finish_property_merge(false, cx)))
            .child(card);
        Some(deferred(backdrop).with_priority(4).into_any_element())
    }

    // --- Types, kept in the same file as the original

    pub(in crate::shell) fn load_property_types(&mut self) {
        let types = self.explorer.vault_root.as_deref().and_then(|root| read_types(root).ok()).unwrap_or_default();
        let types = types.get("types").and_then(|types| types.as_object());
        self.knowledge.property_types = types
            .into_iter()
            .flatten()
            .filter_map(|(key, kind)| Some((key.clone(), PropertyKind::from_name(kind.as_str()?)?)))
            .collect();
    }

    /// `None` goes back to the automatic type.
    pub(in crate::shell) fn save_property_type(&mut self, key: String, kind: Option<PropertyKind>, cx: &mut Context<Self>) {
        let saved = self.explorer.vault_root.as_deref().map(|root| {
            let mut file = read_types(root)?;
            let object = file.as_object_mut().ok_or(std::io::ErrorKind::InvalidData)?;
            let types = object.entry("types").or_insert_with(|| serde_json::json!({}));
            let types = types.as_object_mut().ok_or(std::io::ErrorKind::InvalidData)?;
            let written = types.keys().find(|name| same_name(name, &key)).unwrap_or(&key).clone();
            match kind {
                Some(kind) => types.insert(written, kind.name().into()),
                None => types.remove(&written),
            };
            std::fs::create_dir_all(root.join(".obsidian"))?;
            std::fs::write(root.join(TYPES_FILE), serde_json::to_string_pretty(&file)?)
        });
        if let Some(Err(error)) = saved {
            self.explorer.status_notice = Some(format!("No se pudo guardar el tipo de la propiedad: {error}"));
        }
        self.knowledge.property_types.retain(|name, _| !same_name(name, &key));
        if let Some(kind) = kind {
            self.knowledge.property_types.insert(key, kind);
        }
        cx.notify();
    }
}

const TYPES_FILE: &str = ".obsidian/types.json";

/// An unreadable file is an error, so that saving never replaces it.
fn read_types(root: &Path) -> std::io::Result<serde_json::Value> {
    match std::fs::read_to_string(root.join(TYPES_FILE)) {
        Ok(text) => Ok(serde_json::from_str(&text)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(serde_json::json!({})),
        Err(error) => Err(error),
    }
}

/// When both names exist, lists are joined; otherwise the renamed value wins unless it is empty.
fn rename_property(properties: &mut Vec<Property>, from: &str, to: &str) {
    let (from, lower) = (from.to_lowercase(), to.to_lowercase());
    let find = |properties: &[Property], name: &str| properties.iter().position(|p| p.key.to_lowercase() == name);
    let Some(at) = find(properties, &from) else {
        return;
    };
    match find(properties, &lower).filter(|target| *target != at) {
        None => properties[at].key = to.to_owned(),
        Some(target) => {
            let moved = properties[at].value.clone();
            rustdian_core::knowledge::merge_property(&mut properties[target].value, moved);
            properties.remove(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected headers are what the original wrote for the same notes.
    #[test]
    fn renaming_joins_lists_and_keeps_the_renamed_value() {
        for (before, after) in [
            ("zuno: 1\notro: 2\n", "zdos: 1\notro: 2\n"),
            ("zuno: 1\nzdos: \"dos\"\n", "zdos: 1\n"),
            ("zuno:\n  - a\n  - b\nmedio: x\nzdos:\n  - b\n  - c\n", "medio: x\nzdos:\n  - b\n  - c\n  - a\n"),
            ("zuno: x\nzdos:\n  - a\n", "zdos: x\n"),
            ("zuno:\nzdos: 3\n", "zdos: 3\n"),
        ] {
            let text = format!("---\n{before}---\ncuerpo\n");
            let (yaml, header) = rewrite_header(&text, |p| rename_property(p, "zuno", "zdos")).unwrap();
            assert_eq!(format!("{yaml}{}", &text[header..]), format!("---\n{after}---\ncuerpo\n"));
        }
    }
}
