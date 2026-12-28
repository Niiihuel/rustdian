//! Linked and unlinked mentions in the workspace.

use super::*;
use rustdian_core::knowledge::{NoteNode, Wikilink, is_board, mention_snippet, unlinked_mentions};
use super::search_panel::SearchBox;
use crate::file_drag::draggable;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum BacklinkSort {
    #[default]
    Name,
    ReverseName,
    Modified,
    ReverseModified,
    Created,
    ReverseCreated,
}

impl BacklinkSort {
    /// Menu entries; `None` is a separator.
    pub(super) const CHOICES: [Option<(&'static str, Self)>; 8] = [
        Some(("Ordenar por nombre de archivo (A-Z)", Self::Name)),
        Some(("Ordenar por nombre de archivo (Z-A)", Self::ReverseName)),
        None,
        Some(("Ordenar por fecha de edición (más reciente)", Self::Modified)),
        Some(("Ordenar por fecha de edición (más antiguo)", Self::ReverseModified)),
        None,
        Some(("Creado (nuevo-antiguo)", Self::Created)),
        Some(("Creado (antiguo-nuevo)", Self::ReverseCreated)),
    ];

    pub(super) fn compare(self, a: &NoteNode, b: &NoteNode, index: &KnowledgeIndex) -> std::cmp::Ordering {
        match self {
            Self::Name => rustdian_core::compare_names(&a.label, &b.label),
            Self::ReverseName => rustdian_core::compare_names(&b.label, &a.label),
            Self::Modified => index.modified(&b.path).cmp(&index.modified(&a.path)),
            Self::ReverseModified => index.modified(&a.path).cmp(&index.modified(&b.path)),
            Self::Created => index.created(&b.path).cmp(&index.created(&a.path)),
            Self::ReverseCreated => index.created(&a.path).cmp(&index.created(&b.path)),
        }
        .then_with(|| a.relative_path.cmp(&b.relative_path))
    }
}

impl AppShell {
    pub(super) fn create_wikilink_note(&mut self, target: &str, cx: &mut Context<Self>) {
        use std::path::Component;

        if self.knowledge.index.resolve(target).is_some() {
            self.navigate_wikilink(None, target, cx);
            return;
        }
        let Some(root) = self.explorer.vault_root.as_deref() else {
            return;
        };
        let relative = Path::new(target.trim_start_matches('/'));
        if !relative.components().all(|part| {
            matches!(part, Component::Normal(name)
            if !name.to_string_lossy().starts_with('.'))
        }) {
            return;
        }
        let Some(filename) = relative.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        let stem = if is_markdown_file(relative) {
            relative
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or_default()
        } else {
            filename
        };
        let parent = if target.contains('/') {
            root.join(relative.parent().unwrap_or_else(|| Path::new("")))
        } else {
            self.new_note_directory().unwrap_or_else(|| root.to_path_buf())
        };
        if std::fs::canonicalize(&parent)
            .as_ref()
            .is_ok_and(|path| path == &parent)
        {
            match create_note_if_missing(&parent, stem) {
                Ok(path) => {
                    self.refresh_explorer_tree(cx);
                    self.open_knowledge_note(path, None, false, cx);
                }
                Err(error) => {
                    self.explorer.status_notice =
                        Some(format!("No se pudo crear la nota: {error}"));
                    cx.notify();
                }
            }
        }
    }

    pub(in crate::shell) fn handle_link_filter_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(which) = self.knowledge.filter_focused else {
            return false;
        };
        let linked_pane = || {
            self.layout.tabs().iter().any(|tab| tab.kind == TabKind::Linked(Panel::Backlinks))
                || self.config.settings.backlinks_in_note
                || !self.knowledge.inline_backlinks.is_empty()
        };
        let visible = match which {
            SearchBox::Filter(panel) => {
                self.layout.shows(panel) || self.layout.tabs().iter().any(|tab| tab.kind == TabKind::Linked(panel))
                    || panel == Panel::Backlinks && linked_pane()
            }
            SearchBox::Bookmarks => self.layout.shows(Panel::Bookmarks),
            _ => false,
        };
        let Some(filter) = self.knowledge.filters.get_mut(&which).filter(|_| visible) else {
            self.knowledge.filter_focused = None;
            return false;
        };
        if matches!(event.keystroke.key.as_str(), "escape" | "enter" | "tab") {
            self.knowledge.filter_focused = None;
        } else if filter.key(event, cx) == crate::text_field::FieldKey::Ignored {
            return false;
        }
        self.reset_caret_blink(cx);
        cx.notify();
        true
    }

}

/// One row of a matches box: the parts of `text` it highlights and how to turn it into a link.
pub(super) struct Mention {
    marks: Vec<Range<usize>>,
    /// Text found and link target, for mentions that are not links yet.
    link: Option<(String, String)>,
    /// Name of the destination, shown under outgoing mentions.
    destination: Option<String>,
    /// A property, shown instead of a part of the note.
    property: Option<(String, Vec<Range<usize>>)>,
}

impl Mention {
    pub(super) fn plain(marks: Vec<Range<usize>>) -> Self {
        Self { marks, link: None, destination: None, property: None }
    }

    pub(super) fn property(text: String, marks: Vec<Range<usize>>) -> Self {
        Self { property: Some((text, marks)), ..Self::plain(Vec::new()) }
    }
}

/// Unlinked mentions by note, for one index revision.
#[derive(Default)]
pub(super) struct MentionCache {
    index: std::sync::Weak<KnowledgeIndex>,
    backlinks: HashMap<PathBuf, Rc<Vec<(PathBuf, Vec<Range<usize>>)>>>,
    outgoing: HashMap<PathBuf, Rc<Vec<(PathBuf, Range<usize>)>>>,
}

/// Links that share a line share a row.
pub(super) fn rows_by_line(text: &str, links: impl IntoIterator<Item = Range<usize>>) -> Vec<Vec<Range<usize>>> {
    let mut rows: Vec<Vec<Range<usize>>> = Vec::new();
    for link in links {
        match rows.last_mut() {
            Some(row) if row.last().is_some_and(|last| {
                text.get(last.end..link.start).is_some_and(|between| !between.contains('\n'))
            }) => row.push(link),
            _ => rows.push(vec![link]),
        }
    }
    rows
}

impl AppShell {
    /// Every note with an unlinked mention of `path`, in index order.
    fn unlinked_backlinks(&self, path: &Path) -> Rc<Vec<(PathBuf, Vec<Range<usize>>)>> {
        let index = &self.knowledge.index;
        self.with_mentions(|cache| {
            cache
                .backlinks
                .entry(path.to_owned())
                .or_insert_with(|| {
                    let title = path.file_stem().unwrap_or_default().to_string_lossy();
                    let names: Vec<&str> = std::iter::once(title.as_ref())
                        .chain(index.aliases(path).iter().map(String::as_str))
                        .collect();
                    let notes = index.shown_notes().filter(|note| note.path != path);
                    Rc::new(
                        notes
                            .filter_map(|note| {
                                let found = unlinked_mentions(index.note_text(&note.path)?, &names);
                                (!found.is_empty()).then(|| {
                                    (note.path.clone(), found.into_iter().map(|(range, _)| range).collect())
                                })
                            })
                            .collect(),
                    )
                })
                .clone()
        })
    }

    /// Mentions of other notes in `path` that are not links, with the note each one names.
    fn unlinked_outgoing(&self, path: &Path) -> Rc<Vec<(PathBuf, Range<usize>)>> {
        let index = &self.knowledge.index;
        self.with_mentions(|cache| {
            cache
                .outgoing
                .entry(path.to_owned())
                .or_insert_with(|| {
                    let (mut names, mut notes) = (Vec::new(), Vec::new());
                    for note in index.shown_notes().filter(|note| note.path != path) {
                        for name in std::iter::once(&note.label).chain(index.aliases(&note.path)) {
                            names.push(name.as_str());
                            notes.push(&note.path);
                        }
                    }
                    let found = unlinked_mentions(index.note_text(path).unwrap_or_default(), &names);
                    Rc::new(found.into_iter().map(|(range, name)| (notes[name].clone(), range)).collect())
                })
                .clone()
        })
    }

    fn with_mentions<T>(&self, read: impl FnOnce(&mut MentionCache) -> T) -> T {
        let mut cache = self.knowledge.mentions.borrow_mut();
        let index = Arc::downgrade(&self.knowledge.index);
        if !cache.index.ptr_eq(&index) {
            *cache = MentionCache { index, ..Default::default() };
        }
        read(&mut cache)
    }

    pub(super) fn backlinks_header(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let panel = Panel::Backlinks;
        let state = &self.knowledge;
        let buttons = vec![
            self.nav_button("nav-links-collapse", "Colapsar resultados", ObsidianIcon::List, state.collapse, theme, cx, |shell, _, _, cx| {
                shell.knowledge.collapse = !shell.knowledge.collapse;
                shell.knowledge.toggled.retain(|key| !key.starts_with("file:"));
                cx.notify();
            }),
            self.nav_button("nav-links-context", "Mostrar más contexto", ObsidianIcon::MoveVertical, state.full_context, theme, cx, |shell, _, _, cx| {
                shell.knowledge.full_context = !shell.knowledge.full_context;
                shell.knowledge.context.clear();
                cx.notify();
            }),
            self.sort_button("nav-links-sort", panel, theme, cx),
            self.filter_button("nav-links-filter", panel, theme, cx),
        ];
        self.nav_header(panel, buttons, theme, cx)
    }

    pub(super) fn render_backlinks(
        &self,
        path: &Path,
        width: Option<Pixels>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const LINKED: &str = "section-linked";
        const UNLINKED: &str = "section-unlinked";
        let state = &self.knowledge;
        let index = &state.index;
        let filter = self.panel_filter(Panel::Backlinks);
        let shown = |note: &NoteNode| {
            note.label.to_lowercase().contains(&filter)
                || index
                    .searchable_text(&note.path)
                    .is_some_and(|text| text.to_lowercase().contains(&filter))
        };
        let mut linked = index.incoming(path);
        linked.retain(|group| shown(group.source));
        linked.sort_by(|a, b| state.sort.compare(a.source, b.source, index));
        let total = linked.iter().filter(|group| !is_board(&group.source.path)).map(|group| group.mentions.len()).sum();
        let linked_body = self.fold(LINKED, true, width, || {
            let mut results = results_box();
            if linked.is_empty() {
                results = results.child(empty_text("No se encontraron enlaces entrantes.", theme));
            }
            for group in &linked {
                let text = index.searchable_text(&group.source.path).unwrap_or_default();
                let header = rustdian_core::knowledge::parse_frontmatter(text).ok().flatten().map_or(0, |header| header.span.end);
                // An embed is marked with its `!`.
                let whole = |range: Range<usize>| if text[..range.start].ends_with('!') { range.start - 1..range.end } else { range };
                let links = group.mentions.iter().map(|mention| mention.link.range.clone()).filter(|range| !range.is_empty()).map(whole);
                let body = rows_by_line(text, links.filter(|link| link.start >= header));
                let properties = index.linking_properties(&group.source.path, path);
                let mentions = properties
                    .into_iter()
                    .map(|(text, marks)| Mention::property(text, marks))
                    .chain(body.into_iter().map(Mention::plain))
                    .collect();
                results = results
                    .children(self.file_group("file:linked", group.source, text, mentions, width, theme, cx).into_iter().flatten());
            }
            results.into_any_element()
        });

        let open = self.is_open(UNLINKED, false);
        let mut count = None;
        let unlinked_body = self.fold(UNLINKED, false, width, || {
            let found = self.unlinked_backlinks(path);
            let mut groups: Vec<_> = index
                .notes()
                .filter_map(|note| Some((note, &found.iter().find(|(path, _)| *path == note.path)?.1)))
                .filter(|(note, _)| shown(note))
                .collect();
            groups.sort_by(|a, b| state.sort.compare(a.0, b.0, index));
            count = Some(groups.iter().map(|(_, marks)| marks.len()).sum());
            let mut results = results_box();
            if groups.is_empty() {
                results = results.child(empty_text("No se encontraron menciones sin enlace.", theme));
            }
            let own = index.notes().find(|note| note.path == path);
            for (note, marks) in groups {
                let text = index.note_text(&note.path).unwrap_or_default();
                let target = own.and_then(|own| {
                    index.format_link_target(own, Some(&note.path), self.config.settings.link_path_format)
                });
                let mentions = marks
                    .iter()
                    .map(|mark| Mention {
                        marks: vec![mark.clone()],
                        link: target.clone().map(|target| (text[mark.clone()].to_owned(), target)),
                        destination: None,
                        property: None,
                    })
                    .collect();
                results = results
                    .children(self.file_group("file:unlinked", note, text, mentions, width, theme, cx).into_iter().flatten());
            }
            results.into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .child(self.section_head(LINKED, "Menciones con enlaces", Some(total), true, theme, cx))
            .children(linked_body)
            .child(self.section_head(UNLINKED, "Menciones sin enlace", count.filter(|_| open), false, theme, cx))
            .children(unlinked_body)
            .into_any_element()
    }

    /// The file row of a backlinks section and its matches.
    #[allow(clippy::too_many_arguments)]
    fn file_group(
        &self,
        section: &str,
        note: &NoteNode,
        text: &str,
        mentions: Vec<Mention>,
        width: Option<Pixels>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> [Option<AnyElement>; 2] {
        let key = format!("{section}:{}", note.path.display());
        let by_default = !self.knowledge.collapse;
        let bare = mentions.is_empty();
        let count: usize = mentions.iter().map(|mention| mention.marks.len() + mention.property.as_ref().map_or(0, |(_, marks)| marks.len())).sum();
        let (path, menu_path, fold_key) = (note.path.clone(), note.path.clone(), key.clone());
        let row = draggable(side_row(SharedString::from(key.clone()), px(24.), theme), &note.path, &note.label, false, &[], cx)
            .child(preview_spot(LinkFrom::Search, Goal::File(note.path.clone(), None), cx))
            .when(self.is_open(&key, by_default), |el| el.text_color(theme.colors.text_normal))
            .when(!bare, |el| el.child(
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
            ))
            .child(row_label(note.label.clone(), theme))
            .when(!is_board(&note.path), |el| el.child(flair(count, theme)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.explorer_open_context_menu(menu_path.clone(), false, event.position, cx);
                }),
            )
            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                if bare || event.modifiers().secondary() {
                    shell.open_search_file(path.clone(), event.modifiers().secondary(), cx);
                } else {
                    shell.toggle_fold(fold_key.clone(), cx);
                }
            }))
            .into_any_element();
        let inner = width.map(|width| width - px(2.));
        let body = (!bare).then(|| {
            self.fold(&key, by_default, inner, || {
                self.matches_box(&key, &note.path, text, mentions, self.knowledge.full_context, inner, theme, cx)
            })
        });
        [Some(row), body.flatten()]
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn matches_box(
        &self,
        key: &str,
        path: &Path,
        text: &str,
        mentions: Vec<Mention>,
        full: bool,
        width: Option<Pixels>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = &theme.colors;
        let last = mentions.len().saturating_sub(1);
        let mark = gpui::HighlightStyle {
            color: Some(colors.text_normal),
            background_color: Some(colors.highlight_background),
            ..Default::default()
        };
        let rows = mentions.into_iter().enumerate().map(|(row, mention)| {
            let first = mention.marks.first().cloned().unwrap_or_default();
            let id = match &mention.property {
                Some(_) => format!("{key}:property:{row}"),
                None => format!("{key}:{}", first.start),
            };
            let extra = self.knowledge.context.get(&id).copied().unwrap_or_default();
            let (snippet, marks) = match mention.property.clone() {
                Some(property) => property,
                None => mention_snippet(text, &mention.marks, full, extra),
            };
            let context = mention.property.is_none();
            let snippet = match width {
                Some(width) => wrap_words(&snippet, width - px(32.), px(12.), theme, cx),
                None => snippet,
            };
            let (hover, normal) = (colors.selection_background, colors.text_normal);
            let more = |name: &'static str, icon, step: (usize, usize), cx: &mut Context<Self>| {
                let id = id.clone();
                let hover = colors.background_modifier_hover;
                div()
                    .id(name)
                    .absolute()
                    .right(px(2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(22.))
                    .h(px(18.))
                    .rounded(px(4.))
                    .invisible()
                    .group_hover("mention", |el| el.visible())
                    .hover(move |el| el.bg(hover))
                    .child(obsidian_icon(icon, px(16.), colors.text_faint))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        cx.stop_propagation();
                        let extra = shell.knowledge.context.entry(id.clone()).or_default();
                        *extra = (extra.0 + step.0, extra.1 + step.1);
                        cx.notify();
                    }))
            };
            let before = more("more-before", ObsidianIcon::ChevronUp, (1, 0), cx).top(px(2.));
            let after = more("more-after", ObsidianIcon::ChevronDown, (0, 1), cx).bottom(px(2.));
            let link = mention.link.map(|(label, target)| {
                let (path, range) = (path.to_owned(), first.clone());
                let hover = colors.interactive_hover;
                div()
                    .id("link-mention")
                    .absolute()
                    .right(px(24.))
                    .bottom(px(5.))
                    .flex()
                    .items_center()
                    .h(px(23.))
                    .px(px(8.))
                    .rounded(px(5.))
                    .bg(colors.interactive_normal)
                    .shadow_xs()
                    .text_color(colors.text_normal)
                    .invisible()
                    .group_hover("mention", |el| el.visible())
                    .hover(move |el| el.bg(hover))
                    .child("Enlace")
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        cx.stop_propagation();
                        shell.link_mention(&path, range.clone(), &label, &target, cx);
                    }))
            });
            let path = path.to_owned();
            let line = text.get(..first.start).filter(|_| context).map(|before| before.matches('\n').count());
            div()
                .id(SharedString::from(id.clone()))
                .group("mention")
                .relative()
                .child(preview_spot(LinkFrom::Search, Goal::File(path.clone(), line), cx))
                .flex()
                .flex_col()
                .items_start()
                .py(px(8.))
                .pl(px(12.))
                .pr(px(20.))
                .cursor_pointer()
                .when(row < last, |el| el.border_b_1().border_color(colors.background_modifier_border))
                .hover(move |el| el.bg(hover))
                .child(
                    hover_text("mention", normal, || {
                        gpui::StyledText::new(snippet.clone())
                            .with_highlights(marks.iter().map(|range| (range.clone(), mark)))
                    })
                    .w_full(),
                )
                .children(mention.destination.map(|name| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .h(px(23.6))
                        .mt(px(6.))
                        .px(px(6.))
                        .rounded(px(4.))
                        .bg(colors.interactive_normal)
                        .child(obsidian_icon(ObsidianIcon::Link, px(14.), colors.text_faint))
                        .child(name)
                }))
                .when(context, |el| el.children([before, after]))
                .children(link)
                .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                    shell.open_mention(path.clone(), first.clone(), event.modifiers().secondary(), cx);
                }))
        });
        div()
            // The 2 px margin of the row above counts towards the 4 px of the box.
            .pt(px(2.))
            .pb(px(8.))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .rounded(px(4.))
                    .bg(colors.background_primary)
                    .child(ring(px(1.), px(4.), colors.background_modifier_border))
                    .text_size(px(12.))
                    .line_height(px(15.6))
                    .text_color(colors.text_muted)
                    .children(rows),
            )
            .into_any_element()
    }

    /// Opens a note with the caret at a mention and leaves the mention highlighted.
    fn open_mention(&mut self, path: PathBuf, range: Range<usize>, new_tab: bool, cx: &mut Context<Self>) {
        if let Some(card) = self.knowledge.index.board(&path).and_then(|board| board.card_at(range.start)).map(str::to_owned) {
            self.explorer_open_file(path, new_tab, cx);
            self.show_card(&card, cx);
            return;
        }
        let Some(line) = self.knowledge.index.note_text(&path).and_then(|text| {
            Some(text.get(..range.start)?.matches('\n').count())
        }) else {
            return;
        };
        self.open_knowledge_note(path.clone(), Some(line), new_tab, cx);
        if let Some(tab) = self.layout.active_tab_mut()
            && tab.file_path.as_deref() == Some(path.as_path())
            && let Some(before) = tab.editor.doc.text().get(..range.start)
        {
            tab.editor.doc.set_cursor_char(before.chars().count(), false);
            tab.editor.light(range);
        }
    }

    pub(super) fn render_outgoing(
        &self,
        links: &[Wikilink],
        path: &Path,
        width: Option<Pixels>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const LINKS: &str = "section-outgoing";
        const UNLINKED: &str = "section-outgoing-unlinked";
        const MISSING: &str = "tip-outgoing-missing";
        let index = &self.knowledge.index;
        let mut seen = HashSet::new();
        let links: Vec<_> = links
            .iter()
            .filter_map(|link| {
                let (target, heading) = match link.target.split_once('#') {
                    Some((target, heading)) => (target, Some(heading)),
                    None => (link.target.as_str(), None),
                };
                let note = index.resolve_from(path, target);
                let id = note.map_or_else(|| target.to_lowercase(), |note| note.path.display().to_string());
                // `[[#heading]]` points into this same note.
                (!target.is_empty() && seen.insert((id, heading))).then(|| match (note, heading) {
                    (None, _) => (link, ObsidianIcon::FilePlus, target.to_owned(), None),
                    (Some(note), Some(heading)) => {
                        (link, ObsidianIcon::Heading, heading.to_owned(), Some(note.label.clone()))
                    }
                    (Some(note), None) => {
                        let folder = note.relative_path.parent().map(|path| path.display().to_string());
                        (link, ObsidianIcon::Link, target.to_owned(), folder.filter(|path| !path.is_empty()))
                    }
                })
            })
            .collect();
        let total = links.len();
        let body = self.fold(LINKS, true, width, || {
            let rows = links.into_iter().enumerate().map(|(row, (link, icon, label, detail))| {
                let (source, target) = (path.to_owned(), link.target.clone());
                let resolved = icon != ObsidianIcon::FilePlus;
                let item = side_row(("outgoing-link", row), px(24.), theme)
                    .child(preview_spot(LinkFrom::Search, Goal::Link(Some(source.clone()), target.clone()), cx))
                    .child(row_icon(icon, px(14.), theme.colors.text_muted))
                    .when(detail.is_some(), |el| el.h(px(39.3)))
                    .child(
                        div().min_w_0().child(row_label(label, theme)).children(detail.map(|detail| {
                            div()
                                .truncate()
                                .text_size(px(11.05))
                                .line_height(px(14.4))
                                .text_color(theme.colors.text_faint)
                                .child(detail)
                        })),
                    )
                    .on_hover(cx.listener(move |shell, hovered, _, cx| {
                        if !resolved {
                            shell.knowledge.hovered_missing = row;
                            shell.set_hovered_tooltip(MISSING, *hovered, cx);
                        }
                    }))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.hovered_tooltip = None;
                        if !shell.navigate_wikilink(Some(&source), &target, cx) {
                            shell.create_wikilink_note(&target, cx);
                        }
                    }));
                if !resolved && self.knowledge.hovered_missing == row {
                    self.with_tooltip(MISSING, "No creado aún", TooltipPlacement::Bottom, theme, item)
                        .into_any_element()
                } else {
                    item.into_any_element()
                }
            });
            results_box().children(rows).into_any_element()
        });
        let found = self.unlinked_outgoing(path);
        let unlinked = self.fold(UNLINKED, true, width, || {
            let text = index.note_text(path).unwrap_or_default();
            let mentions: Vec<_> = found
                .iter()
                .filter_map(|(note, range)| {
                    let note = index.notes().find(|other| other.path == *note)?;
                    let target =
                        index.format_link_target(note, Some(path), self.config.settings.link_path_format)?;
                    Some(Mention {
                        marks: vec![range.clone()],
                        link: Some((text.get(range.clone())?.to_owned(), target)),
                        destination: Some(note.label.clone()),
                        property: None,
                    })
                })
                .collect();
            let results = results_box();
            if mentions.is_empty() {
                return results.into_any_element();
            }
            results
                .child(self.matches_box("outgoing", path, text, mentions, self.knowledge.full_context, width.map(|width| width - px(2.)), theme, cx))
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .child(self.section_head(LINKS, "Enlaces", Some(total), true, theme, cx))
            .children(body)
            .child(self.section_head(UNLINKED, "Menciones no enlazadas", Some(found.len()), true, theme, cx))
            .children(unlinked)
            .into_any_element()
    }

    /// Turns the text at `range` of a note into a link, on disk when the note is not open.
    fn link_mention(
        &mut self,
        path: &Path,
        range: Range<usize>,
        label: &str,
        target: &str,
        cx: &mut Context<Self>,
    ) {
        let link = super::format_generated_link(target, Some(label), true, self.config.settings.use_wikilinks);
        // shortcut: only tables with bars at the start of the row; ask the parser if someone writes them without.
        let link = |text: &str| {
            let line = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
            if text[line..].trim_start().starts_with('|') { link.replace('|', "\\|") } else { link.clone() }
        };
        if label.contains(['[', ']', '|', '\r', '\n']) {
            return;
        }
        let Some(tab) = self.layout.find_tab_by_path_mut(path) else {
            let Some(root) = self.explorer.vault_root.as_deref() else {
                return;
            };
            // The index may be older than the file: only touch the text it still describes.
            let Some(mut text) = load_search_hit(root, path) else {
                return;
            };
            if text.get(range.clone()) != Some(label) {
                return;
            }
            let link = link(&text);
            text.replace_range(range, &link);
            match std::fs::write(path, text) {
                Ok(()) => self.refresh_explorer_tree(cx),
                Err(error) => {
                    self.explorer.status_notice = Some(format!("No se pudo crear el enlace: {error}"));
                    cx.notify();
                }
            }
            return;
        };
        let text = tab.editor.doc.text();
        if text.get(range.clone()) != Some(label) {
            return;
        }
        let start = text[..range.start].chars().count();
        tab.editor.doc.set_cursor_char(start, false);
        tab.editor.doc.set_cursor_char(start + label.chars().count(), true);
        tab.editor.doc.insert_text(&link(&text));
        tab.editor.ensure_syntax_up_to_date();
        let id = tab.id;
        let text = tab.editor.doc.text();
        self.layout.sync_same_file_tabs(id, path, &text);
        self.schedule_autosave(id, path.to_owned(), cx);
        cx.notify();
    }
}

fn results_box() -> gpui::Div {
    div().flex().flex_col().pt(px(4.)).px(px(1.)).pb(px(16.))
}

fn empty_text(text: &'static str, theme: &AppTheme) -> AnyElement {
    div()
        .pl(px(8.))
        .mb(px(12.))
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .text_color(theme.colors.text_faint)
        .child(text)
        .into_any_element()
}

impl AppShell {
    pub(in crate::shell) fn open_linked_tab(
        &mut self,
        panel: Panel,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.layout.active_file_path().map(Path::to_path_buf) {
            self.open_panel_tab(panel, path, SplitAxis::Vertical, cx);
        }
    }

    pub(super) fn open_linked_tab_for(&mut self, panel: Panel, path: PathBuf, cx: &mut Context<Self>) {
        let source = self.layout.active_tab().map(|tab| tab.id);
        let id = self.open_panel_tab(panel, path, SplitAxis::Horizontal, cx);
        if let Some(source) = source {
            self.layout.link_tabs(id, source);
        }
    }

    fn open_panel_tab(&mut self, panel: Panel, path: PathBuf, axis: SplitAxis, cx: &mut Context<Self>) -> usize {
        let id = self.layout.open_tool_tab(TabKind::Linked(panel), panel.title().into(), panel.icon(), axis);
        self.knowledge.linked_tabs.insert(id, path);
        cx.notify();
        id
    }

    pub(in crate::shell) fn render_linked_tab(&self, id: usize, panel: Panel, above: Option<AnyElement>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let Some(path) = self.knowledge.linked_tabs.get(&id) else {
            return div().into_any_element();
        };
        // shortcut: the outline and the properties need the note open in some tab, read the file if that is missed.
        let note = self.layout.find_tab_by_path(path);
        let scroll = scroll_handle(("linked-pane", id), cx);
        let seen = scroll.bounds().size.width - px(24.);
        let (header, top, body) = self.panel_parts(panel, note, Some(path), None, seen, theme, cx);
        let pane = div()
            .id(("linked-pane", id))
            .flex_1()
            .min_h_0()
            .px(px(12.))
            .pt(px(top))
            .pb(px(32.))
            .child(body)
            .scrollable(&scroll, theme);
        div().flex_1().min_h_0().flex().flex_col().children(header).children(above).child(pane).into_any_element()
    }

    /// Whether a note shows its backlinks under the text: as the settings say, unless it was changed there.
    pub(super) fn backlinks_in(&self, path: &Path) -> bool {
        self.plugin_on("backlink") && self.knowledge.inline_backlinks.contains(path) != self.config.settings.backlinks_in_note
    }

    pub(in crate::shell) fn toggle_inline_backlinks(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.layout.active_file_path().map(Path::to_path_buf) {
            if !self.knowledge.inline_backlinks.remove(&path) {
                self.knowledge.inline_backlinks.insert(path);
            }
            cx.notify();
        }
    }

    pub(in crate::shell) fn render_inline_backlinks(
        &self,
        tab: &TabItem,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let path = tab.file_path.as_deref()?;
        if !self.backlinks_in(path) {
            return None;
        }
        Some(
            div()
                .mt(px(32.))
                .pt(px(12.))
                .border_t_1()
                .border_color(theme.colors.divider_color)
                .child(self.backlinks_header(theme, cx))
                .child(self.render_backlinks(path, None, theme, cx))
                .into_any_element(),
        )
    }
}
