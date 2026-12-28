//! The suggestions under a search field, the same in the search panel and in the graph
//! (spec de la Fase 4, "Panel de búsqueda").

use std::rc::Rc;

use gpui::{AnyElement, App, FontWeight, MouseButton, Window, anchored, deferred, div, prelude::*, px};
use rustdian_core::knowledge::KnowledgeIndex;
use rustdian_theme::{ICON_GROUP, AppTheme, ObsidianIcon, Scrollable, obsidian_icon, scroll_handle};

use crate::text_field::TextField;

const OPTIONS: [(&str, &str); 6] = [
    ("path:", "coincidir la ruta del archivo"),
    ("file:", "coincidir el nombre de archivo"),
    ("tag:", "buscar por etiquetas"),
    ("line:", "buscar palabras clave en la misma línea"),
    ("section:", "buscar palabras clave bajo el mismo encabezado"),
    ("[property]", "coincidir la propiedad"),
];

pub(crate) struct SuggestionGroup {
    pub title: &'static str,
    /// What accepting a row writes over the last word, the row and its explanation.
    pub rows: Vec<(String, String, &'static str)>,
}

pub(crate) enum Suggested {
    Point(usize),
    Take(String),
    ForgetHistory,
    Close,
}

pub(crate) fn search_suggestions(field: &TextField, index: &KnowledgeIndex, history: &[String]) -> Vec<SuggestionGroup> {
    let text = field.before_caret();
    let word = last_word(text);
    let mut groups = Vec::new();
    let mut group = |title, rows: Vec<_>| {
        if !rows.is_empty() {
            groups.push(SuggestionGroup { title, rows });
        }
    };
    if let Some(tag) = word.strip_prefix("tag:") {
        let typed = tag.trim_start_matches('#').to_lowercase();
        let mut tags: Vec<_> = index.tag_counts().into_iter().collect();
        tags.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let rows = tags.into_iter().filter(|(tag, _)| tag.to_lowercase().contains(&typed) && *tag != typed);
        group("Etiquetas", rows.map(|(tag, _)| (format!("tag:#{tag} "), format!("#{tag}"), "")).collect());
    } else if let Some(folder) = word.strip_prefix("path:") {
        let typed = folder.trim_matches('"').to_lowercase();
        let mut folders: Vec<_> = index
            .notes()
            .flat_map(|note| note.relative_path.ancestors().skip(1))
            .filter(|folder| !folder.as_os_str().is_empty())
            .map(|folder| folder.display().to_string())
            .filter(|folder| folder.to_lowercase().contains(&typed) && folder.to_lowercase() != typed)
            .collect();
        folders.sort();
        folders.dedup();
        let quoted = |folder: &str| match folder.contains(char::is_whitespace) {
            true => format!("path:\"{folder}\" "),
            false => format!("path:{folder} "),
        };
        group("", folders.into_iter().map(|folder| (quoted(&folder), folder, "")).collect());
    } else if let Some(name) = word.strip_prefix('[').filter(|name| !name.contains([':', ']'])) {
        let typed = name.trim_matches('"').to_lowercase();
        let mut names: Vec<_> = ["aliases", "cssclasses", "tags"].map(str::to_owned).into();
        for property in index.properties() {
            if !names.contains(&property.key) {
                names.push(property.key.clone());
            }
        }
        names.retain(|name| name.to_lowercase().contains(&typed));
        group("Propiedades", names.into_iter().map(|name| (format!("[\"{name}\":"), name, "")).collect());
    } else {
        let options = OPTIONS.iter().filter(|(option, _)| option.starts_with(word));
        let insert = |option: &str| if option.starts_with('[') { "[".to_owned() } else { option.to_owned() };
        group("Opciones de búsqueda", options.map(|(option, help)| (insert(option), option.to_string(), *help)).collect());
        if text.is_empty() {
            let history = history.iter();
            group("Historial", history.map(|old| (old.clone(), old.clone(), "")).collect());
        }
    }
    groups
}

/// Writes a suggestion over the word before the caret.
pub(crate) fn take_suggestion(field: &mut TextField, insert: &str) {
    let end = field.before_caret().len();
    let start = end - last_word(field.before_caret()).len();
    field.replace(start..end, insert);
}

/// Hangs from the top left corner of the element it is put in.
pub(crate) fn suggestion_list(
    groups: Vec<SuggestionGroup>,
    selected: usize,
    theme: &AppTheme,
    cx: &mut App,
    act: Rc<dyn Fn(Suggested, &mut Window, &mut App)>,
) -> AnyElement {
    let colors = &theme.colors;
    let hover = colors.background_modifier_hover;
    let selected = selected.min(groups.iter().map(|group| group.rows.len()).sum::<usize>() - 1);
    let mut row = 0;
    let mut children = Vec::new();
    for (order, group) in groups.into_iter().enumerate() {
        let history = group.title == "Historial";
        if !group.title.is_empty() {
            let button = (history || group.title == "Opciones de búsqueda").then(|| {
                div()
                    .id(group.title)
                    .group(ICON_GROUP)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(24.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .child(obsidian_icon(if history { ObsidianIcon::X } else { ObsidianIcon::Info }, px(16.), colors.icon_color))
                    .on_click({
                        let act = act.clone();
                        move |_, window, cx| match history {
                            true => act(Suggested::ForgetHistory, window, cx),
                            false => cx.open_url("https://help.obsidian.md/plugins/search"),
                        }
                    })
            });
            children.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(24.))
                    .pl(px(8.))
                    .when(order > 0, |el| {
                        el.h(px(31.)).mt(px(6.)).mx(px(-6.)).pt(px(6.)).pl(px(14.)).pr(px(6.)).border_t_1()
                            .border_color(colors.background_modifier_border)
                    })
                    .text_size(px(12.))
                    .line_height(px(15.6))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.text_muted)
                    .child(group.title)
                    .children(button)
                    .into_any_element(),
            );
        }
        for (insert, label, help) in group.rows {
            let at = row;
            row += 1;
            let start = label.len();
            let text = if help.is_empty() { label } else { format!("{label} {help}") };
            let muted = gpui::HighlightStyle { color: Some(colors.text_muted), ..Default::default() };
            let marks = (!help.is_empty()).then(|| (start..text.len(), muted));
            children.push(
                div()
                    .id(("search-suggestion", at))
                    .mb(px(1.))
                    .py(px(4.))
                    .px(px(8.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(at == selected, |el| el.bg(hover))
                    .child(gpui::StyledText::new(text).with_highlights(marks))
                    .when(at != selected, |el| {
                        let act = act.clone();
                        el.on_mouse_move(move |_, window, cx| act(Suggested::Point(at), window, cx))
                    })
                    .on_click({
                        let act = act.clone();
                        move |_, window, cx| act(Suggested::Take(insert.clone()), window, cx)
                    })
                    .into_any_element(),
            );
        }
    }
    let scroll = scroll_handle("search-suggestions", cx);
    deferred(anchored().snap_to_window_with_margin(px(10.)).child(div()
        .id("search-suggestions")
        .occlude()
        .w(px(300.))
        .max_h(px(400.))
        .p(px(6.))
        .rounded(theme.radius.m)
        .border_1()
        .border_color(colors.background_modifier_border_hover)
        .bg(colors.background_secondary)
        .shadow(theme.shadow_s())
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .text_color(colors.text_normal)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(move |_, window, cx| act(Suggested::Close, window, cx))
        .children(children)
        .scrollable(&scroll, theme)))
    .with_priority(2)
    .into_any_element()
}

/// The part of the search being typed; a quote or a parenthesis does not end it.
fn last_word(text: &str) -> &str {
    let at = text.rfind(char::is_whitespace);
    at.map_or(text, |at| text[at..].trim_start())
}
