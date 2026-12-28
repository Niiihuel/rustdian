//! Workspace integration for the knowledge index, note properties and links.

use gpui::{AppContext, ClipboardItem, Entity, anchored};
use rustdian_core::is_image_file;
use rustdian_core::Excluded;
use rustdian_core::knowledge::{KnowledgeIndex, Property, PropertyValue, parse_frontmatter};
use rustdian_editor::{Embed, LineBlockKind, LinkTarget, MarkdownEditorState, analyze_markdown};
use std::ops::Range;

use super::*;
use super::canvas_ui::small_board;
use super::popup_menu::MenuItem;
use crate::graph_view::{GraphColors, GraphNoteRequested, GraphView};
use crate::workspace_state::TabItem;

#[path = "knowledge_ui/bookmarks.rs"]
mod bookmarks;
#[path = "knowledge_ui/calendar.rs"]
mod calendar;
#[path = "knowledge_ui/copy_results.rs"]
pub(super) mod copy_results;
#[path = "knowledge_ui/date_field.rs"]
mod date_field;
#[path = "knowledge_ui/link_panels.rs"]
mod link_panels;
#[path = "knowledge_ui/pdf_ui.rs"]
pub(super) mod pdf_ui;
#[path = "knowledge_ui/properties.rs"]
pub(super) mod properties;
#[path = "knowledge_ui/property_rows.rs"]
mod property_rows;
#[path = "knowledge_ui/search_panel.rs"]
pub(super) mod search_panel;
#[path = "knowledge_ui/side_menus.rs"]
pub(super) mod side_menus;
#[path = "knowledge_ui/file_menu.rs"]
mod file_menu;
#[path = "knowledge_ui/footnotes_panel.rs"]
pub(super) mod footnotes_panel;
#[path = "knowledge_ui/side_panels.rs"]
mod side_panels;
#[path = "knowledge_ui/side_tree.rs"]
mod side_tree;
#[path = "knowledge_ui/suggest.rs"]
pub(super) mod suggest;

pub(super) use bookmarks::BookmarksUi;
pub(super) use suggest::{bold_matches, key_hints};

use link_panels::{BacklinkSort, MentionCache};
pub(super) use properties::tabular;
use properties::{Adapted, PropertyEditor, PropertyKind};
pub(crate) use side_panels::{clear_button, ring, round_clear_button};
use side_panels::{CountSort, flair, row_icon, row_icon_box, row_label, side_row, tree_row, wrap_words};
pub(super) use side_tree::Carried;
use side_tree::TreeRow;

#[derive(Default)]
pub(super) struct KnowledgeState {
    pub index: Arc<KnowledgeIndex>,
    /// Files that moved, with the index from before, until their links are reviewed.
    pub moves: Vec<(Arc<KnowledgeIndex>, rustdian_core::knowledge::Moved)>,
    /// A file got its new name in the window that asks for it, which is said after its links are reviewed.
    pub renamed: bool,
    revision: usize,
    graphs: HashMap<usize, Entity<GraphView>>,
    pub local_graphs: HashMap<usize, PathBuf>,
    graph_bookmarks: HashMap<usize, serde_json::Value>,
    linked_tabs: HashMap<usize, PathBuf>,
    inline_backlinks: HashSet<PathBuf>,
    pub(super) property_editor: Option<PropertyEditor>,
    /// The rows chosen besides the one with the keyboard, in the order in which they were.
    property_picks: Vec<String>,
    property_copied: String,
    /// Where each row of a tab, or of the side panel, was drawn.
    property_places: std::rc::Rc<std::cell::RefCell<HashMap<(usize, bool, String), gpui::Bounds<Pixels>>>>,
    property_drag: Option<property_rows::RowDrag>,
    adapted: Option<Adapted>,
    /// The row whose warning has the pointer over it.
    mismatch_over: Option<(usize, usize)>,
    /// Open under the date being edited.
    pub(super) calendar: Option<calendar::Calendar>,
    /// Types chosen by hand, by property name.
    property_types: HashMap<String, PropertyKind>,
    /// Types of the values found in the vault since it was opened.
    property_seen: HashMap<String, PropertyKind>,
    pub properties_folded: HashSet<usize>,
    pub properties: PropertiesMode,
    suggestions: Option<suggest::Suggestions>,
    /// The tab and the length of its text when it last changed: the list opens when writing, not when deleting.
    typed: (usize, usize),
    footnotes: std::cell::RefCell<footnotes_panel::Footnotes>,
    footnote_hovered: Option<usize>,
    /// Text of each visible panel filter.
    pub filters: HashMap<search_panel::SearchBox, crate::text_field::TextField>,
    pub filter_focused: Option<search_panel::SearchBox>,
    collapse: bool,
    full_context: bool,
    sort: BacklinkSort,
    tag_sort: CountSort,
    property_sort: CountSort,
    pub sort_menu: Option<(Panel, Point<Pixels>)>,
    flat_tags: bool,
    /// Rows and sections whose folding differs from their default.
    toggled: HashSet<String>,
    /// The row being folded and a number that identifies its animation.
    folding: Option<(String, usize)>,
    /// Extra blocks shown before and after a mention.
    context: HashMap<String, (usize, usize)>,
    mentions: std::cell::RefCell<MentionCache>,
    hovered_missing: usize,
    outline_follow: bool,
    outline_active: std::cell::Cell<Option<usize>>,
    outline_scroll: gpui::ScrollHandle,
    trees: HashMap<Panel, side_tree::TreePicks>,
    /// The panel that has the keyboard while this is what is open.
    pub tree_keys: Option<(Panel, explorer_pick::Shown)>,
    tree_drop: Option<(Panel, side_tree::Spot)>,
    /// The closed row that opens if the drag stays over it.
    tree_opening: Option<String>,
    pub carried: Option<side_tree::Carried>,
    /// The properties being edited are the ones in the sidebar.
    property_side: bool,
    pub anchors: HashMap<Panel, side_menus::Anchor>,
    pub linking: Option<side_menus::Linking>,
    /// The note and the row that each linked tab showed; `None` for one that has just been moved.
    synced: HashMap<usize, Option<(PathBuf, f32)>>,
    /// The tabs with this link light up.
    pub lit_link: Option<usize>,
    /// The row whose menu was opened.
    property_focus: Option<String>,
    property_rename: Option<(String, crate::text_field::TextField)>,
    property_merge: Option<(String, String)>,
}

/// `target` as `format_link_target` writes it, maybe with a part; `note` when it is a Markdown file.
fn format_generated_link(target: &str, alias: Option<&str>, note: bool, use_wikilinks: bool) -> String {
    let alias = alias.filter(|alias| !alias.is_empty());
    if use_wikilinks {
        return match alias {
            Some(alias) if alias.to_lowercase() == target.to_lowercase() => format!("[[{alias}]]"),
            Some(alias) => format!("[[{target}|{alias}]]"),
            None => format!("[[{target}]]"),
        };
    }
    let (file, part) = target.split_at(target.find('#').unwrap_or(target.len()));
    let name = file.rsplit('/').next().filter(|name| note && !name.is_empty()).unwrap_or_default();
    let extension = if name.is_empty() { "" } else { ".md" };
    format!("[{}]({})", alias.unwrap_or(name), rustdian_core::knowledge::escape_link(&format!("{file}{extension}{part}")))
}

impl AppShell {
    /// How the links of `source` write a file of the vault, which may be too new for the index.
    pub(super) fn target_of(&self, path: &Path, source: Option<&Path>) -> Option<String> {
        let relative_path = path.strip_prefix(self.explorer.vault_root.as_deref()?).ok()?.to_path_buf();
        let file = rustdian_core::knowledge::NoteNode { path: path.to_path_buf(), relative_path, label: String::new() };
        self.knowledge.index.format_link_target(&file, source, self.config.settings.link_path_format)
    }

    pub(super) fn link_to(&self, path: &Path, source: Option<&Path>) -> Option<String> {
        self.link_to_part(path, "", None, source)
    }

    /// `part` is what follows the name of the file, as `#Heading`.
    fn link_to_part(&self, path: &Path, part: &str, alias: Option<&str>, source: Option<&Path>) -> Option<String> {
        let itself = !part.is_empty() && source == Some(path);
        let target = format!("{}{part}", if itself { String::new() } else { self.target_of(path, source)? });
        Some(format_generated_link(&target, alias, is_markdown_file(path), self.config.settings.use_wikilinks))
    }

    /// The links that dragged files, headings or bookmarks leave in a note.
    pub(super) fn dropped_links(&self, paths: &[PathBuf], carried: Option<&Carried>, source: Option<&Path>) -> Vec<String> {
        let link = |path: &Path, part: &str, alias: Option<&str>| {
            let embed = if rustdian_core::is_listed_file(path) && !is_markdown_file(path) { "!" } else { "" };
            Some(format!("{embed}{}", self.link_to_part(path, part, alias, source)?))
        };
        match carried {
            Some(carried) => carried.files(self.explorer.vault_root.as_deref()).filter_map(|(path, item)| {
                link(&path, item.subpath.as_deref().unwrap_or_default(), item.title.as_deref())
            }).collect(),
            None => paths.iter().filter_map(|path| link(path, "", None)).collect(),
        }
    }
}

fn graph_colors(theme: &AppTheme) -> GraphColors {
    let colors = &theme.colors;
    let (edge, tag, attachment) = match theme.mode {
        ThemeMode::Dark => (0x3F3F3F, 0x44CF6E, 0xE0DE71),
        ThemeMode::Light => (0xDADADA, 0x08B94E, 0xE0AC00),
    };
    GraphColors {
        background: colors.background_primary,
        text: colors.text_normal,
        node: colors.text_muted,
        focused_node: colors.text_accent,
        highlight: colors.interactive_accent,
        edge: gpui::rgb(edge).into(),
        tag: gpui::rgb(tag).into(),
        attachment: gpui::rgb(attachment).into(),
        missing: colors.text_faint,
        menu_background: colors.background_secondary,
        menu_border: colors.background_modifier_border,
    }
}

impl AppShell {
    pub(super) fn rebuild_knowledge_async(&mut self, cx: &mut Context<Self>) {
        self.knowledge.revision = self.knowledge.revision.wrapping_add(1);
        let revision = self.knowledge.revision;
        let vault = self.watcher_gen;
        let tree = self.explorer.tree.clone();
        let files = self.switcher_files.clone();
        let excluded = Excluded::new(&self.config.settings.excluded);
        cx.spawn(async move |shell, cx| {
            let index = cx
                .background_executor()
                .spawn(async move { KnowledgeIndex::rebuild_with_inventory(&tree, &files).map(|index| index.without(excluded)) })
                .await;
            let _ = shell.update(cx, |shell, cx| {
                if revision != shell.knowledge.revision || vault != shell.watcher_gen {
                    return;
                }
                match index {
                    Ok(index) => {
                        let index = Arc::new(index);
                        shell.knowledge.index = index.clone();
                        shell.remember_property_types();
                        shell.run_global_search(cx);
                        shell.review_moved_links(cx);
                        for graph in shell.knowledge.graphs.values() {
                            graph.update(cx, |view, cx| view.set_index(index.clone(), cx));
                        }
                    }
                    Err(error) => {
                        shell.explorer.status_notice =
                            Some(format!("Error al indexar enlaces: {error}"))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Linked notes open the same one and scroll together.
    fn sync_linked_notes(&mut self, cx: &mut Context<Self>) {
        let linked = |tab: &&TabItem| tab.kind == TabKind::MarkdownFile && self.layout.is_linked(tab);
        let now: Vec<_> = self.layout.tabs().into_iter().filter(linked).filter_map(|tab| Some((tab.id, tab.link, (tab.file_path.clone()?, tab.editor.top_row())))).collect();
        let active = self.layout.active_tab().map(|tab| tab.id);
        let moved = |(id, _, state): &&(usize, Option<usize>, (PathBuf, f32))| {
            self.knowledge.synced.get(id).and_then(Option::as_ref).is_some_and(|before| before.0 != state.0 || (before.1 - state.1).abs() > 0.02)
        };
        let source = now.iter().filter(moved).max_by_key(|(id, ..)| Some(*id) == active).cloned();
        self.knowledge.synced = now.iter().map(|(id, _, state)| (*id, Some(state.clone()))).collect();
        let Some((from, link, (path, row))) = source else { return };
        self.flush_tab_before_close(from);
        for (id, _, state) in now.into_iter().filter(|(id, other, _)| *id != from && *other == link) {
            if state.0 != path {
                let Some(relative) = self.vault_path(&path).filter(|_| self.flush_tab_before_close(id)) else { continue };
                let (title, content) = (path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), crate::workspace_state::read_note(&path));
                if let Some(tab) = self.layout.find_tab_by_id_mut(id) {
                    tab.show_file(path.clone(), relative, title, &content, true);
                }
            } else if let Some(tab) = self.layout.find_tab_by_id(id) {
                tab.editor.scroll_to_row(row);
            }
            self.knowledge.synced.insert(id, None);
        }
        cx.notify();
    }

    fn follow_linked_notes(&mut self, cx: &mut Context<Self>) {
        let KnowledgeState { linked_tabs, local_graphs, graphs, .. } = &mut self.knowledge;
        let open = self.layout.note_tab().filter(|tab| tab.kind == TabKind::MarkdownFile).and_then(|tab| tab.file_path.clone());
        for (&id, path) in linked_tabs.iter_mut().chain(local_graphs.iter_mut()) {
            let Some(tab) = self.layout.find_tab_by_id(id) else { continue };
            // Only a view that is linked or pinned says of which note it is; the others follow the one in use.
            let bound = tab.pinned || self.layout.is_linked(tab);
            let current = match self.layout.linked_note(id) {
                Some(note) => note.file_path.clone(),
                None if tab.pinned || tab.kind == TabKind::LocalGraph => None,
                None => open.clone(),
            };
            if let Some(current) = current.filter(|current| current != path) {
                if let Some(graph) = graphs.get(&id) {
                    graph.update(cx, |view, cx| view.follow(current.clone(), cx));
                }
                *path = current;
            }
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let title = match tab.kind {
                TabKind::Linked(panel) if !bound => panel.title().to_owned(),
                TabKind::Linked(Panel::FileProperties) => format!("Propiedades de los archivos para {name}"),
                TabKind::Linked(panel) => format!("{} de {name}", panel.title()),
                _ => format!("Gráfico de {name}"),
            };
            if tab.title.as_ref() != title && let Some(tab) = self.layout.find_tab_by_id_mut(id) {
                tab.title = title.into();
            }
        }
    }

    pub(super) fn sync_graph_tabs(
        &mut self,
        theme: &AppTheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_boards(cx);
        self.sync_pdfs(window, cx);
        self.sync_bases(window, cx);
        self.sync_media(cx);
        self.track_recent_notes(cx);
        self.keep_workspace(cx);
        self.sync_linked_notes(cx);
        self.follow_linked_notes(cx);
        self.layout.track_note();
        let open = &self.layout;
        // What a panel was told goes when it closes.
        self.knowledge.anchors.retain(|panel, _| open.panel_tab_id(*panel).is_some());
        let tabs: HashSet<_> = open.tabs().iter().filter(|tab| matches!(tab.kind, TabKind::GraphView | TabKind::LocalGraph)).map(|tab| tab.id).collect();
        let closed = self.layout.closed_tab_ids().collect::<HashSet<_>>();
        self.knowledge.graphs.retain(|id, _| tabs.contains(id) || closed.contains(id));
        self.knowledge
            .local_graphs
            .retain(|id, _| tabs.contains(id) || closed.contains(id));
        self.knowledge
            .linked_tabs
            .retain(|id, _| self.layout.group_of_tab(*id).is_some() || closed.contains(id));
        let colors = graph_colors(theme);
        for id in tabs {
            if let Some(graph) = self.knowledge.graphs.get(&id) {
                graph.update(cx, |view, cx| view.set_colors(colors, cx));
                continue;
            }
            let local = self.knowledge.local_graphs.get(&id).cloned();
            let index = self.knowledge.index.clone();
            let bookmark = self.knowledge.graph_bookmarks.remove(&id);
            let root = self.explorer.vault_root.clone().filter(|_| local.is_none());
            let graph = cx.new(|cx| {
                let mut view = GraphView::new(colors, local);
                view.set_index(index, cx);
                if let Some(settings) = bookmark {
                    view.restore(settings, cx);
                } else if let Some(root) = root {
                    view.keep_in(&root, cx);
                }
                view
            });
            cx.subscribe_in(
                &graph,
                window,
                move |shell, _, event: &GraphNoteRequested, window, cx| match event {
                    GraphNoteRequested::Open(path, new_tab) => {
                        window.focus(&shell.focus_handle);
                        if let Some(group) = shell.layout.group_of_tab(id) {
                            shell.layout.focus_group(group);
                            shell.open_knowledge_note(path.clone(), None, *new_tab, cx);
                        }
                    }
                    GraphNoteRequested::Hover(node) => {
                        let node = node.clone().map(|(node, position)| {
                            (node.map_or_else(|missing| Goal::Link(None, missing), |path| Goal::File(path, None)), position)
                        });
                        shell.node_hovered(node, window.modifiers().secondary(), cx);
                    }
                    GraphNoteRequested::Menu(path, position) => {
                        shell.show_graph_node_menu(path.clone(), *position, cx);
                    }
                    GraphNoteRequested::Tag(tag) => {
                        window.focus(&shell.focus_handle);
                        shell.open_global_search(cx);
                        shell.set_global_search_query(format!("tag:{tag}"), cx);
                    }
                    GraphNoteRequested::Attachment(path) => {
                        if let Some(root) = shell.explorer.vault_root.as_deref()
                            && path.starts_with(root)
                            && std::fs::canonicalize(path)
                                .as_ref()
                                .is_ok_and(|canonical| canonical == path)
                        {
                            cx.reveal_path(path);
                        }
                    }
                    GraphNoteRequested::Missing(target) => {
                        window.focus(&shell.focus_handle);
                        shell.create_wikilink_note(target, cx);
                    }
                },
            )
            .detach();
            self.knowledge.graphs.insert(id, graph);
        }
    }

    pub(super) fn graph_view(&self, id: usize) -> Option<Entity<GraphView>> {
        self.knowledge.graphs.get(&id).cloned()
    }

    pub(super) fn open_graph(&mut self, cx: &mut Context<Self>) {
        // It may take the place of a note.
        if self.layout.active_tab().map(|tab| tab.id).is_none_or(|id| self.flush_tab_before_close(id)) {
            self.layout.open_graph_tab();
        }
        cx.notify();
    }

    pub(super) fn open_bookmarked_graph(
        &mut self,
        settings: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        self.open_graph(cx);
        if let Some(tab) = self.layout.active_tab().filter(|tab| tab.kind == TabKind::GraphView) {
            self.knowledge.graphs.remove(&tab.id);
            self.knowledge.graph_bookmarks.insert(tab.id, settings);
        }
        cx.notify();
    }

    pub(super) fn open_local_graph(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let source = self.layout.active_tab().map(|tab| tab.id);
        let title = format!("Gráfico de {}", path.file_stem().unwrap_or_default().to_string_lossy());
        let id = self.layout.open_tool_tab(TabKind::LocalGraph, title.into(), ObsidianIcon::GitFork, SplitAxis::Vertical);
        self.knowledge.local_graphs.insert(id, path);
        if let Some(source) = source {
            self.layout.link_tabs(id, source);
        }
        cx.notify();
    }

    pub(super) fn open_knowledge_note(
        &mut self,
        path: PathBuf,
        line: Option<usize>,
        new_tab: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.explorer.vault_root.as_deref() else {
            return;
        };
        if !open_vault_note(&mut self.layout, root, &path, line, new_tab) {
            return;
        }
        self.close_previews();
        self.close_all_popups();
        self.finish_name_edit(cx);
        self.editing_search = false;
        self.knowledge.suggestions = None;
        self.knowledge.filter_focused = None;
        self.explorer.selected_path = Some(path);
        cx.notify();
    }

    pub(super) fn link_exists(&self, source: Option<&Path>, target: &str) -> bool {
        let index = &self.knowledge.index;
        match source {
            Some(source) => index.resolve_from(source, target).is_some(),
            None => index.resolve(target).is_some(),
        }
    }

    /// What `![[target]]` shows in the note `source`, which is in the tab that `holder` tells.
    pub(super) fn embed(&self, holder: (&Entity<Self>, usize), source: Option<&Path>, target: &str) -> Embed {
        use super::bases::{inside::{BLOCK, BaseInside}, table::{Home, is_base}};
        let live = |home, view| {
            let base = BaseInside::new(holder, home, source, view);
            Embed::Live(Box::new(move |button| base.clone().with_room(button).into_any_element()))
        };
        if let Some(code) = target.strip_prefix(BLOCK) {
            return live(Home::Block(source.map(Path::to_path_buf).unwrap_or_default(), code.to_owned()), None);
        }
        let index = &self.knowledge.index;
        let note = match source {
            Some(source) => index.resolve_from(source, target),
            None => index.resolve(target),
        };
        let Some(note) = note else { return Embed::Missing };
        if is_base(&note.path) {
            return live(Home::File(note.path.clone()), target.split_once('#').map(|(_, view)| view));
        }
        if is_image_file(&note.path) {
            return Embed::Image(note.path.clone());
        }
        if pdf_ui::is_pdf(&note.path) {
            let inside = pdf_ui::PdfInside::new(holder, note.path.clone(), source, target);
            return Embed::Live(Box::new(move |button| inside.clone().with_room(button).into_any_element()));
        }
        if super::media_ui::is_media(&note.path) {
            let inside = super::media_ui::MediaInside::new(holder, note.path.clone());
            return Embed::Live(Box::new(move |button| inside.clone().with_room(button).into_any_element()));
        }
        if let Some(board) = index.board(&note.path) {
            let canvas = board.canvas.clone();
            let title = note.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            return Embed::Board { title, draw: Box::new(move |theme| small_board(canvas.clone(), 1., theme)) };
        }
        let Some(text) = index.note_text(&note.path) else {
            return Embed::File(note.path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        };
        let start = parse_frontmatter(text).ok().flatten().map_or(0, |fm| fm.span.end);
        let body = &text[start..];
        let Some((_, part)) = target.split_once('#') else {
            return Embed::Note { title: note.label.clone(), text: body.to_owned() };
        };
        match part_of_note(text, part) {
            Some(range) => Embed::Note { title: format!("{} > {part}", note.label), text: text[range].trim_end_matches('\n').to_owned() },
            None => Embed::Missing,
        }
    }

    /// What a click on a link of the text does.
    pub(super) fn follow_link(&mut self, source: Option<&Path>, target: &LinkTarget, cx: &mut Context<Self>) {
        match target {
            LinkTarget::Note(target) => {
                if !self.navigate_wikilink(source, target, cx) && !self.link_exists(source, target) {
                    self.create_wikilink_note(target, cx);
                }
            }
            // Notes can come from anyone: other schemes could start programs.
            LinkTarget::Url(url) if ["https://", "http://", "mailto:"].iter().any(|scheme| url.starts_with(scheme)) => cx.open_url(url),
            LinkTarget::Url(_) => {}
            LinkTarget::Footnote(_) | LinkTarget::FootnoteUse(..) => {
                self.dismiss_previews();
                if let Some(tab) = self.layout.active_tab_mut() {
                    tab.editor.seek_footnote(target);
                }
            }
            LinkTarget::Tag(tag) => {
                self.open_global_search(cx);
                self.set_global_search_query(format!("tag:{tag}"), cx);
            }
        }
    }

    pub(super) fn navigate_wikilink(
        &mut self,
        source: Option<&Path>,
        target: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let resolved = if let Some(source) = source {
            self.knowledge.index.resolve_from(source, target)
        } else {
            self.knowledge.index.resolve(target)
        };
        let Some(note) = resolved else { return false };
        let path = note.path.clone();
        if !is_markdown_file(&path) {
            if let Some(root) = self.explorer.vault_root.as_deref()
                && path.starts_with(root)
                && std::fs::canonicalize(&path)
                    .as_ref()
                    .is_ok_and(|canonical| canonical == &path)
            {
                if let Some((_, part)) = target.split_once('#') {
                    self.aim_pdf(&path, part);
                }
                self.explorer_open_file(path, false, cx);
                return true;
            }
            return false;
        }
        let lines = target.split_once('#').and_then(|(_, fragment)| self.fragment_lines(&path, fragment));
        self.open_note_part(path, lines, false, cx);
        true
    }

    /// Opens a note with a part of it lit up.
    fn open_note_part(&mut self, path: PathBuf, lines: Option<Range<usize>>, new_tab: bool, cx: &mut Context<Self>) {
        self.open_knowledge_note(path.clone(), lines.as_ref().map(|lines| lines.start), new_tab, cx);
        if let Some(tab) = self.layout.active_tab_mut().filter(|tab| tab.file_path.as_deref() == Some(&path))
            && let Some(lines) = lines.filter(|_| tab.view_mode == ViewMode::LivePreview)
        {
            tab.editor.light_lines(lines);
        }
    }

    /// The lines of a section, a block (`^id`) or a footnote (`[^name]`) of a note.
    fn fragment_lines(&self, path: &Path, fragment: &str) -> Option<Range<usize>> {
            let text = if self.layout.active_file_path() == Some(path) {
                self.layout.active_tab()?.editor.doc.text()
            } else {
                self.knowledge.index.note_text(path)?.to_owned()
            };
            if let Some(id) = fragment.strip_prefix("[^").and_then(|id| id.strip_suffix(']')) {
                let found = rustdian_core::knowledge::footnotes(&text).into_iter().find(|note| note.id == id.to_lowercase())?;
                let line = |at: usize| text[..at].matches('\n').count();
                Some(line(found.body.start)..line(found.body.end) + 1)
            } else if let Some(block) = fragment.strip_prefix('^') {
                block_lines(&text, block)
            } else {
                let heading = fragment.rsplit('#').next()?.trim();
                let headings = rustdian_editor::analyze_markdown(&text).headings;
                let wanted = suggest::heading_target(heading).to_lowercase();
                let at = headings.iter().position(|item| suggest::heading_target(&item.text).to_lowercase() == wanted)?;
                let next = headings[at + 1..].iter().find(|next| next.level <= headings[at].level);
                Some(headings[at].line..next.map_or(text.split('\n').count(), |next| next.line))
            }
    }
}

/// The lines of the block that ends with `^id`: a paragraph, or an item with what hangs from it.
/// On a line of its own the mark is of the block above.
/// The bytes of the section or the block that the part of a link after `#` names, up to where the next one starts.
pub(super) fn part_of_note(text: &str, part: &str) -> Option<Range<usize>> {
    let start = parse_frontmatter(text).ok().flatten().map_or(0, |fm| fm.span.end);
    let body = &text[start..];
    let row = |row: usize| start + body.split_inclusive('\n').take(row).map(str::len).sum::<usize>();
    if let Some(id) = part.strip_prefix('^') {
        let lines = block_lines(body, id)?;
        let end = row(lines.end);
        return Some(row(lines.start)..end - usize::from(text[..end].ends_with('\n')));
    }
    let wanted = suggest::heading_target(part.rsplit('#').next().unwrap_or(part).trim()).to_lowercase();
    let headings = analyze_markdown(body).headings;
    let at = headings.iter().position(|known| suggest::heading_target(&known.text).to_lowercase() == wanted)?;
    let end = headings[at + 1..].iter().find(|next| next.level <= headings[at].level).map_or(text.len(), |next| row(next.line));
    Some(row(headings[at].line)..end)
}

fn block_lines(text: &str, id: &str) -> Option<Range<usize>> {
    let lines: Vec<_> = text.lines().collect();
    let mark = format!("^{id}");
    let marked = lines.iter().position(|line| line.split_whitespace().last().is_some_and(|last| last.eq_ignore_ascii_case(&mark)))?;
    let empty = |at: usize| lines[at].trim().is_empty();
    let at = if lines[marked].trim() == mark { (0..marked).rev().find(|at| !empty(*at))? } else { marked };
    let indent = |at: usize| lines[at].len() - lines[at].trim_start().len();
    let item = |at: usize| {
        let line = lines[at].trim_start();
        let number = line.trim_start_matches(|digit: char| digit.is_ascii_digit());
        line.starts_with(['-', '*', '+']) && line[1..].starts_with(' ') || number.len() < line.len() && (number.starts_with(". ") || number.starts_with(") "))
    };
    if at == marked && item(at) {
        let end = (at + 1..lines.len()).find(|next| empty(*next) || indent(*next) <= indent(at)).unwrap_or(lines.len());
        return Some(at..end);
    }
    let start = (0..at).rev().find(|before| empty(*before)).map_or(0, |before| before + 1);
    let end = (at..lines.len()).find(|next| empty(*next) || (*next == marked && marked != at)).unwrap_or(lines.len());
    Some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_a_paragraph_an_item_or_what_is_above() {
        let text = "uno\n\ndos\ntres ^a\n\n- x\n- y ^b\n  - hijo\n- z\n\n> cita\n> más\n\n^c\n";
        assert_eq!(block_lines(text, "a"), Some(2..4));
        assert_eq!(block_lines(text, "b"), Some(6..8));
        assert_eq!(block_lines(text, "c"), Some(10..12));
        assert_eq!(block_lines(text, "d"), None);
    }
}
