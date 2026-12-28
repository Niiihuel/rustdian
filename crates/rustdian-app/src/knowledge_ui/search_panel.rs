//! The search tab of the left sidebar (spec de la Fase 4, "Panel de búsqueda").

use rustdian_core::{Explanation, Query, SearchFileResult};

use super::link_panels::{BacklinkSort, Mention, rows_by_line};
use super::*;
use crate::file_drag::draggable;
use crate::search_suggest::{Suggested, SuggestionGroup, search_suggestions, suggestion_list, take_suggestion};
use crate::text_field::{FieldKey, FieldText, TextField};

/// Rows drawn at first, and added each time the end gets near.
/// shortcut: every row drawn is laid out, draw only the visible ones if thousands get slow.
const ROWS: usize = 300;
const NEAR_END: Pixels = px(1000.);
const HISTORY: usize = 10;
const TOGGLED: &str = "search:";

/// The text fields of the sidebars.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::shell) enum SearchBox {
    Vault,
    Filter(Panel),
    Bookmarks,
    NoteFind,
    NoteReplace,
    /// Of the PDF in a tab.
    PdfFind(usize),
    PdfPage(usize),
    PdfPassword(usize),
}

impl From<Panel> for SearchBox {
    fn from(panel: Panel) -> Self {
        Self::Filter(panel)
    }
}

pub(in crate::shell) struct GlobalSearchState {
    pub field: TextField,
    match_case: bool,
    collapse: bool,
    full_context: bool,
    explain: bool,
    options: bool,
    /// The switch that was just flipped, to animate it.
    toggled: Option<&'static str>,
    /// `None` sorts by relevance.
    sort: Option<BacklinkSort>,
    query: Query,
    run: usize,
    /// The most to draw, and the ones drawn last.
    rows: std::cell::Cell<usize>,
    drawn: std::cell::Cell<usize>,
    pub results: Vec<SearchFileResult>,
    /// The notes the results point into.
    index: Arc<KnowledgeIndex>,
    pub history: Vec<String>,
    /// Row chosen in the open suggestion list.
    pub(in crate::shell) suggestion: Option<usize>,
}

impl Default for GlobalSearchState {
    fn default() -> Self {
        Self {
            field: TextField::default(),
            match_case: false,
            collapse: false,
            full_context: false,
            explain: false,
            options: false,
            toggled: None,
            sort: Some(BacklinkSort::Name),
            query: Query::default(),
            run: 0,
            rows: ROWS.into(),
            drawn: 0.into(),
            results: Vec::new(),
            index: Arc::default(),
            history: Vec::new(),
            suggestion: None,
        }
    }
}

impl GlobalSearchState {
    fn remember(&mut self) {
        let text = self.field.text().trim().to_owned();
        if !text.is_empty() {
            self.history.retain(|old| *old != text);
            self.history.insert(0, text);
            self.history.truncate(HISTORY);
        }
    }

    fn sort_results(&mut self) {
        let index = self.index.clone();
        match self.sort {
            Some(sort) => {
                let notes: HashMap<_, _> =
                    index.notes().chain(index.attachments()).map(|note| (note.path.as_path(), note)).collect();
                self.results.sort_by(|a, b| match (notes.get(a.path.as_path()), notes.get(b.path.as_path())) {
                    (Some(a), Some(b)) => sort.compare(a, b, &index),
                    _ => a.path.cmp(&b.path),
                });
            }
            None => self.results.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.path.cmp(&b.path))),
        }
    }
}

impl AppShell {
    // --- Running the search

    pub(in crate::shell) fn run_global_search(&mut self, cx: &mut Context<Self>) {
        let search = &mut self.global_search;
        search.run += 1;
        search.query = Query::parse(search.field.text(), search.match_case);
        let (run, query, index) = (search.run, search.query.clone(), self.knowledge.index.clone());
        cx.spawn(async move |shell, cx| {
            let searched = index.clone();
            let results = cx.background_executor().spawn(async move { query.search(&searched) }).await;
            let _ = shell.update(cx, |shell, cx| {
                let search = &mut shell.global_search;
                if search.run == run {
                    (search.results, search.index) = (results, index);
                    search.sort_results();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub fn set_global_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.global_search.remember();
        self.global_search.field = TextField::new(query);
        self.global_search.field.select_all();
        self.search_text_changed(cx);
        self.global_search.suggestion = None;
    }

    fn search_text_changed(&mut self, cx: &mut Context<Self>) {
        self.global_search.rows.set(ROWS);
        self.knowledge.toggled.retain(|key| !key.starts_with(TOGGLED));
        self.knowledge.context.retain(|key, _| !key.starts_with(TOGGLED));
        self.global_search.suggestion = Some(0);
        self.reset_caret_blink(cx);
        self.run_global_search(cx);
    }

    // --- Text fields

    pub(in crate::shell) fn search_box_mut(&mut self, which: SearchBox) -> Option<&mut TextField> {
        match which {
            SearchBox::Vault => Some(&mut self.global_search.field),
            _ => self.knowledge.filters.get_mut(&which),
        }
    }

    pub(in crate::shell) fn focus_search_box(&mut self, which: SearchBox, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.finish_property_edit(cx);
        self.close_all_popups();
        self.finish_name_edit(cx);
        self.knowledge.suggestions = None;
        self.editing_search = which == SearchBox::Vault;
        self.knowledge.filter_focused = (which != SearchBox::Vault).then_some(which);
        self.reset_caret_blink(cx);
    }

    /// The field with its icons. `inside` goes between the text and the clear button.
    pub(super) fn render_search_box(
        &self,
        which: SearchBox,
        inside: Option<AnyElement>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let (field, focused, id) = match which {
            SearchBox::Vault => (self.global_search.field.clone(), self.editing_search, "search-box"),
            _ => (
                self.knowledge.filters.get(&which).cloned().unwrap_or_default(),
                self.knowledge.filter_focused == Some(which),
                "side-filter",
            ),
        };
        // Only the search of a PDF tells that nothing was found.
        let red = matches!(which, SearchBox::PdfFind(id) if self.pdf_finds_nothing(id)).then_some(colors.background_modifier_error);
        let edge = red.map_or(colors.background_modifier_border_focus, |red| red.opacity(0.6));
        let filled = !field.text().is_empty();
        let clear = if filled { px(28.) } else { px(0.) };
        let extra = if inside.is_some() { px(28.) } else { px(0.) };
        let shell = cx.entity();
        let press = move |at: usize, extend: bool, clicks: usize, window: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| {
                let arriving = which == SearchBox::Vault && !shell.editing_search;
                shell.focus_search_box(which, window, cx);
                if let Some(field) = shell.search_box_mut(which) {
                    field.press(at, extend, clicks);
                }
                if arriving && shell.global_search.field.text().is_empty() {
                    shell.global_search.suggestion = Some(0);
                }
                cx.notify();
            })
        };
        let press = std::rc::Rc::new(press);
        let whole = press.clone();
        let end = field.text().len();
        div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .h(px(30.))
            .pl(px(31.))
            .pr(if filled { clear + extra + px(6.) } else { px(8.) })
            .rounded(px(5.))
            .bg(red.map_or(colors.background_modifier_form_field, |red| red.opacity(0.1)))
            .when(focused, |el| el.child(ring(px(2.), px(5.), edge)))
            .child(ring(px(0.), px(5.), if focused { edge } else { colors.background_modifier_border }).border_1())
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .cursor_text()
            // Beside the text the caret goes to the end.
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                whole(end, event.modifiers.shift, event.click_count, window, cx);
            })
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .child(obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted)),
            )
            .child(FieldText {
                id: id.into(),
                field,
                placeholder: "Escriba para empezar a buscar...".into(),
                focused,
                caret_visible: self.caret_visible,
                placeholder_color: colors.text_faint,
                caret_color: colors.caret_color,
                selection_color: colors.selection_background,
                on_press: press,
            })
            .children(inside.map(|inside| div().absolute().right(clear + px(4.)).child(inside)))
            .when(filled, |el| {
                el.child(
                    clear_button("clear-text", theme)
                        .on_click(cx.listener(move |shell, _, window, cx| {
                            cx.stop_propagation();
                            shell.focus_search_box(which, window, cx);
                            if let Some(field) = shell.search_box_mut(which) {
                                *field = TextField::default();
                            }
                            match which {
                                SearchBox::Vault => shell.search_text_changed(cx),
                                SearchBox::PdfFind(id) => shell.pdf_search_changed(id, cx),
                                _ => {}
                            }
                            cx.notify();
                        })),
                )
            })
    }

    pub(in crate::shell) fn handle_search_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let shown = self.layout.shows(Panel::Search);
        if !self.editing_search || !shown {
            return false;
        }
        let rows: Vec<_> = self.search_suggestions().into_iter().flat_map(|group| group.rows).collect();
        let selected = self.global_search.suggestion.filter(|_| !rows.is_empty()).map(|at| at.min(rows.len() - 1));
        match (event.keystroke.key.as_str(), selected) {
            ("escape", Some(_)) => self.global_search.suggestion = None,
            ("escape", None) => self.editing_search = false,
            ("down", Some(at)) => self.global_search.suggestion = Some((at + 1) % rows.len()),
            ("up", Some(at)) => self.global_search.suggestion = Some((at + rows.len() - 1) % rows.len()),
            ("down" | "up", None) => {}
            ("enter" | "tab", Some(at)) => self.accept_search_suggestion(&rows[at].0, cx),
            ("enter", None) => self.global_search.remember(),
            _ => match self.global_search.field.key(event, cx) {
                FieldKey::Changed => self.search_text_changed(cx),
                FieldKey::Moved => self.reset_caret_blink(cx),
                FieldKey::Ignored => return false,
            },
        }
        cx.notify();
        true
    }

    // --- Suggestions

    fn search_suggestions(&self) -> Vec<SuggestionGroup> {
        search_suggestions(&self.global_search.field, &self.knowledge.index, &self.global_search.history)
    }

    fn accept_search_suggestion(&mut self, insert: &str, cx: &mut Context<Self>) {
        take_suggestion(&mut self.global_search.field, insert);
        self.search_text_changed(cx);
    }

    pub(in crate::shell) fn render_search_suggestions(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.layout.shows(Panel::Search);
        let selected = self.global_search.suggestion.filter(|_| self.editing_search && shown)?;
        let groups = self.search_suggestions();
        if groups.is_empty() || self.prompt.is_some() || self.active_modal.is_some() {
            return None;
        }
        let shell = cx.entity();
        let act = move |act, _: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| {
                match act {
                    Suggested::Point(at) => shell.global_search.suggestion = Some(at),
                    Suggested::Take(insert) => shell.accept_search_suggestion(&insert, cx),
                    Suggested::ForgetHistory => shell.global_search.history.clear(),
                    Suggested::Close => shell.global_search.suggestion = None,
                }
                cx.notify();
            })
        };
        let list = suggestion_list(groups, selected, theme, cx, std::rc::Rc::new(act));
        Some(div().absolute().left_0().top(px(35.)).child(list).into_any_element())
    }

    // --- Panel

    pub(in crate::shell) fn render_search_panel(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let search = &self.global_search;
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let letter_case = div()
            .id("search-case")
            .group(ICON_GROUP)
            .flex()
            .items_center()
            .justify_center()
            .w(px(24.))
            .h(px(20.))
            .rounded(px(4.))
            .cursor_pointer()
            .when(search.match_case, |el| el.bg(hover))
            .hover(move |el| el.bg(hover))
            .child(obsidian_icon(
                ObsidianIcon::LetterCase,
                px(16.),
                if search.match_case { colors.text_accent } else { colors.icon_color },
            ))
            .on_hover(cx.listener(|shell, hovered, _, cx| shell.set_hovered_tooltip("search-case", *hovered, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|shell, _, _, cx| {
                cx.stop_propagation();
                shell.global_search.match_case = !shell.global_search.match_case;
                shell.run_global_search(cx);
            }));
        let letter_case = self.with_tooltip(
            "search-case",
            "Coincidir mayúsculas y minúsculas",
            TooltipPlacement::Bottom,
            theme,
            letter_case,
        );
        let settings = self.nav_button("search-options", "Ajustes de búsqueda", ObsidianIcon::SlidersHorizontal, search.options, theme, cx, |shell, _, _, cx| {
            shell.global_search.options = !shell.global_search.options;
            shell.editing_search = false;
            cx.notify();
        });
        let row = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .mt(px(12.))
            .mx(px(12.))
            .mb(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.render_search_box(SearchBox::Vault, Some(letter_case.into_any_element()), theme, cx)),
            )
            .child(settings)
            .children(self.render_search_suggestions(theme, cx));

        let options = search.options.then(|| {
            div().flex().flex_col().flex_shrink_0().my(px(4.)).mx(px(16.)).children([
                self.search_option("Colapsar resultados", search.collapse, theme, cx, |shell| {
                    shell.global_search.collapse = !shell.global_search.collapse;
                    shell.knowledge.toggled.retain(|key| !key.starts_with(TOGGLED));
                }),
                self.search_option("Mostrar más contexto", search.full_context, theme, cx, |shell| {
                    shell.global_search.full_context = !shell.global_search.full_context;
                    shell.knowledge.context.retain(|key, _| !key.starts_with(TOGGLED));
                }),
                self.search_option("Explicar término de búsqueda", search.explain, theme, cx, |shell| {
                    shell.global_search.explain = !shell.global_search.explain;
                }),
            ])
        });

        let explained = search.query.explain().filter(|_| search.explain || search.query.error.is_some());
        let explained = explained.map(|explained| {
            div()
                .flex_shrink_0()
                .pt(px(4.))
                .px(px(16.))
                .pb(px(8.))
                .text_size(px(12.))
                .line_height(px(15.6))
                .text_color(colors.text_muted)
                .child(explanation(&explained, theme))
        });

        let total: usize = search.results.iter().map(|file| file.total).sum();
        let count = div()
            .id("search-count")
            .flex()
            .flex_none()
            .items_center()
            .h(px(23.6))
            .px(px(6.))
            .rounded(px(4.))
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            .child(format!("{total} {}", if total == 1 { "resultado" } else { "resultados" }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .ml(px(6.))
                    .size(px(11.))
                    .rounded_full()
                    .bg(colors.icon_color)
                    .child(obsidian_icon(ObsidianIcon::MoreHorizontal, px(10.), colors.background_secondary)),
            )
            .on_click(cx.listener(|shell, event: &gpui::ClickEvent, _, cx| {
                let empty = shell.global_search.results.is_empty();
                let items = vec![
                    Some(MenuItem::new("Copiar resultados de búsqueda", Some(ObsidianIcon::Copy), |shell, _, cx| shell.ask_copy_results(cx)).disabled(empty)),
                    Some(MenuItem::new("Marcar...", Some(ObsidianIcon::Bookmark), |shell, _, cx| shell.bookmark_search(cx))),
                ];
                shell.show_menu(event.position(), items, cx);
            }));
        let sort_label = search_sorts().find(|(_, sort)| *sort == search.sort).map_or("", |(label, _)| label);
        let sort = div()
            .id("search-sort")
            .relative()
            .flex()
            .items_center()
            .h(px(24.))
            .pl(px(9.6))
            .pr(px(28.8))
            .rounded(px(5.))
            .cursor_pointer()
            .hover(move |el| el.bg(hover))
            // The ellipsis needs a known width, and only the short label fits in less than the limit.
            .child(
                div()
                    .map(|el| if search.sort.is_some() {
                        el.w(px((self.panel_width(Panel::Search) - 24.) * 0.6 - 38.4)).child(fit_text(sort_label.into()).h(px(15.6)))
                    } else {
                        el.child(sort_label)
                    }),
            )
            .child(div().absolute().right(px(8.)).child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(12.), colors.text_normal)))
            .on_click(cx.listener(|shell, event: &gpui::ClickEvent, _, cx| {
                let current = shell.global_search.sort;
                let items = search_sorts().map(|(label, sort)| {
                    let choose = move |shell: &mut AppShell, _: &mut Window, cx: &mut Context<AppShell>| {
                        shell.global_search.sort = sort;
                        shell.global_search.sort_results();
                        cx.notify();
                    };
                    Some(MenuItem::new(label, None, choose).checked(sort == current))
                });
                let items = items.collect();
                shell.show_menu(event.position(), items, cx);
            }));
        let info = div()
            .flex()
            .flex_shrink_0()
            .items_start()
            .justify_between()
            .h(px(33.))
            .px(px(12.))
            .border_b_1()
            .border_color(colors.background_modifier_border)
            .text_size(px(12.))
            .line_height(px(15.6))
            .text_color(colors.text_muted)
            .child(count)
            .child(sort);

        let scroll = scroll_handle("search-results", cx);
        let bar = if scroll.max_offset().height > px(0.) { 12. } else { 0. };
        let width = px(self.panel_width(Panel::Search) - 24. - bar);
        if scroll.max_offset().height > px(0.) && scroll.max_offset().height + scroll.offset().y < NEAR_END && search.rows.get() <= search.drawn.get() {
            search.rows.set(search.rows.get() + ROWS);
        }
        let limit = search.rows.get();
        let mut drawn = 0;
        let mut rows = Vec::new();
        for file in &search.results {
            if drawn >= limit {
                break;
            }
            drawn += 1;
            let group = self.search_result(file, limit - drawn, width, theme, cx);
            drawn += group.1;
            rows.extend(group.0.into_iter().flatten());
        }
        search.drawn.set(drawn);
        let results = div()
            .id("search-results")
            .flex_1()
            .min_h_0()
            .p(px(12.))
            .when(rows.is_empty(), |el| {
                el.child(
                    div()
                        .pl(px(8.))
                        .text_size(theme.typography.ui_small)
                        .line_height(px(16.9))
                        .text_color(colors.text_faint)
                        .child("No hay coincidencias."),
                )
            })
            .children(rows)
            .scrollable(&scroll, theme);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(row)
            .children(explained)
            .children(options)
            .when(!search.field.text().trim().is_empty(), |el| el.child(info))
            .child(results)
            .into_any_element()
    }

    /// The row of a note, its matches and how many of them there are.
    fn search_result(
        &self,
        file: &SearchFileResult,
        room: usize,
        width: Pixels,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> ([Option<AnyElement>; 2], usize) {
        let colors = &theme.colors;
        let search = &self.global_search;
        let key = format!("{TOGGLED}{}", file.path.display());
        let by_default = !search.collapse;
        let text = search.index.searchable_text(&file.path).unwrap_or_default();
        let mut mentions: Vec<_> = file.properties.iter().map(|property| Mention::property(property.clone(), Vec::new())).collect();
        mentions.extend(rows_by_line(text, file.hits.iter().cloned()).into_iter().map(Mention::plain));
        mentions.truncate(room);
        let lines = mentions.len();
        let mark = gpui::HighlightStyle { background_color: Some(colors.highlight_background), ..Default::default() };
        let marks: Vec<_> = file.title_marks.iter().cloned().map(|range| (range, mark)).collect();
        let title = gpui::StyledText::new(file.title.clone()).with_highlights(marks);
        let (path, menu_path, fold_key) = (file.path.clone(), file.path.clone(), key.clone());
        let row = draggable(side_row(SharedString::from(key.clone()), px(24.), theme), &file.path, &file.title, false, &[], cx)
            .child(preview_spot(LinkFrom::Search, Goal::File(file.path.clone(), None), cx))
            .text_color(colors.text_normal)
            .when(lines > 0, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(4.))
                        .top_0()
                        .bottom_0()
                        .w(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.chevron(&key, by_default, theme)),
                )
            })
            .child(div().min_w_0().truncate().child(title))
            .when(file.count > 0, |el| el.child(flair(file.count, theme)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.explorer_open_context_menu(menu_path.clone(), false, event.position, cx);
                }),
            )
            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                if lines == 0 || event.modifiers().secondary() {
                    shell.open_search_file(path.clone(), event.modifiers().secondary(), cx);
                } else {
                    shell.toggle_fold(fold_key.clone(), cx);
                }
            }))
            .into_any_element();
        let body = (lines > 0)
            .then(|| {
                self.fold(&key, by_default, Some(width), || {
                    self.matches_box(&key, &file.path, text, mentions, search.full_context, Some(width), theme, cx)
                })
            })
            .flatten();
        ([Some(row), body], lines)
    }

    pub(super) fn open_search_file(&mut self, path: PathBuf, new_tab: bool, cx: &mut Context<Self>) {
        if is_markdown_file(&path) {
            self.open_knowledge_note(path, None, new_tab, cx);
        } else {
            self.explorer_open_file(path, new_tab, cx);
        }
    }

    /// shortcut: the original first asks for the format, copy a list of links until that dialog exists.
    fn search_option(
        &self,
        label: &'static str,
        value: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
        change: fn(&mut Self),
    ) -> AnyElement {
        div()
            .id(label)
            .flex()
            .items_center()
            .justify_between()
            .h(px(19.))
            .mb(px(16.))
            .when(label.starts_with("Explicar"), |el| el.mb(px(8.)))
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .text_color(theme.colors.text_normal)
            .child(label)
            .child(crate::graph_view::toggle(label, value, self.global_search.toggled == Some(label), theme))
            .on_click(cx.listener(move |shell, _, _, cx| {
                change(shell);
                shell.global_search.toggled = Some(label);
                cx.notify();
            }))
            .into_any_element()
    }
}

fn search_sorts() -> impl Iterator<Item = (&'static str, Option<BacklinkSort>)> {
    std::iter::once(("Relevancia", None))
        .chain(BacklinkSort::CHOICES.into_iter().flatten().map(|(label, sort)| (label, Some(sort))))
}

fn explanation(explained: &Explanation, theme: &AppTheme) -> gpui::Div {
    div().child(explained.text.clone()).when(!explained.children.is_empty(), |el| {
        el.child(
            div()
                .my(px(1.))
                .pl(px(20.))
                .border_l_1()
                .border_color(theme.colors.background_modifier_border)
                .children(explained.children.iter().map(|child| explanation(child, theme))),
        )
    })
}
