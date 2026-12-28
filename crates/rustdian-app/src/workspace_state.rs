//! Estado del layout del App Shell: sidebars, pestañas, historial de navegación y splits.

use std::path::{Path, PathBuf};

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use rustdian_core::{is_audio_file, is_image_file, is_markdown_file};
use rustdian_editor::MarkdownEditorState;
use rustdian_theme::ObsidianIcon;

use crate::command_modal::Toward;

/// Dirección de división de paneles en `.workspace-split.mod-root`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    Vertical,
    Horizontal,
}

/// Where a tab lands in a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Among its tabs, before the one at this position.
    Between(usize),
    Left,
    Right,
    Top,
    Bottom,
}

/// Tipo de contenido mostrado en cada pestaña.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    /// Nothing open: it offers what to open.
    Empty,
    GraphView,
    /// The graph around a note. Notes don't open over it.
    LocalGraph,
    /// A panel opened for a note.
    Linked(Panel),
    /// The only one of its kind, which follows the note in use.
    Panel(Panel),
    MarkdownFile,
    /// An image or another file that is not a note.
    Attachment,
}

impl TabKind {
    pub fn of_file(path: &Path) -> (Self, ObsidianIcon) {
        if is_markdown_file(path) {
            return (Self::MarkdownFile, ObsidianIcon::File);
        }
        let icon = if is_image_file(path) {
            ObsidianIcon::Image
        } else if is_audio_file(path) {
            ObsidianIcon::FileAudio
        } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")) {
            ObsidianIcon::FileText
        } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("canvas")) {
            ObsidianIcon::LayoutDashboard
        } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("base")) {
            ObsidianIcon::Table
        } else {
            ObsidianIcon::File
        };
        (Self::Attachment, icon)
    }

    /// Views about a note, which stay when another one opens.
    fn stays(self) -> bool {
        matches!(self, Self::LocalGraph | Self::Linked(_) | Self::Panel(_))
    }
}

/// The text of a note; other files are not read.
pub fn read_note(path: &Path) -> String {
    if is_markdown_file(path) { std::fs::read_to_string(path).unwrap_or_default() } else { String::new() }
}

/// Modo de lectura/edición por pestaña.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    LivePreview,
    Reading,
}

impl ViewMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::LivePreview => Self::Reading,
            Self::Reading => Self::LivePreview,
        }
    }

}

/// Where a tab was before going elsewhere.
#[derive(Clone)]
pub struct Visit {
    /// None is the graph.
    file: Option<PathBuf>,
    view_mode: ViewMode,
    source: bool,
    selection: (usize, usize),
    row: f32,
}

/// Pestaña dentro de un grupo de pestañas (`.workspace-tabs`).
#[derive(Clone)]
pub struct TabItem {
    pub id: usize,
    pub title: SharedString,
    pub icon: ObsidianIcon,
    pub kind: TabKind,
    pub view_mode: ViewMode,
    /// Editing shows the source with every mark instead of Live Preview.
    pub source: bool,
    pub pinned: bool,
    /// Tabs with the same number are linked: they follow the same note and are pinned together.
    pub link: Option<usize>,
    pub file_path: Option<PathBuf>,
    pub relative_path: Option<SharedString>,
    pub editor: MarkdownEditorState,
    /// In a board, the file of the only picked card: it is then the one in use.
    pub card: Option<Box<TabItem>>,
    pub back_history: Vec<Visit>,
    pub forward_history: Vec<Visit>,
}

impl TabItem {
    fn empty(id: usize) -> Self {
        Self {
            id,
            title: "Nueva pestaña".into(),
            icon: ObsidianIcon::File,
            kind: TabKind::Empty,
            view_mode: ViewMode::LivePreview,
            source: false,
            file_path: None,
            relative_path: None,
            editor: MarkdownEditorState::new(""),
            card: None,
            pinned: false,
            link: None,
            back_history: Vec::new(),
            forward_history: Vec::new(),
        }
    }

    fn panel(id: usize, panel: Panel) -> Self {
        Self { title: panel.title().into(), icon: panel.icon(), kind: TabKind::Panel(panel), ..Self::empty(id) }
    }

    pub fn show_file(&mut self, path: PathBuf, relative: String, title: String, content: &str, record_history: bool) {
        if record_history && self.file_path.as_ref() != Some(&path) {
            self.remember();
        }
        self.card = None;
        (self.kind, self.icon) = TabKind::of_file(&path);
        self.title = title.into();
        self.file_path = Some(path);
        self.relative_path = Some(relative.into());
        self.editor = MarkdownEditorState::new(content);
        if self.view_mode == ViewMode::Reading {
            self.editor.open_at(0.);
        }
    }

    fn of_file(id: usize, path: PathBuf, relative: String, title: String, content: &str) -> Self {
        let mut tab = Self::empty(id);
        tab.show_file(path, relative, title, content, false);
        tab
    }

    fn show_graph(&mut self) {
        (self.kind, self.title, self.icon) = (TabKind::GraphView, "Vista gráfica".into(), ObsidianIcon::GitFork);
        (self.file_path, self.relative_path, self.card) = (None, None, None);
        self.editor = MarkdownEditorState::new("");
    }

    /// Editing or reading, with the same row at the top.
    pub fn set_mode(&mut self, mode: ViewMode) {
        if mode != self.view_mode {
            self.editor.open_at(self.editor.top_row());
            self.view_mode = mode;
        }
    }

    fn visit(&self) -> Option<Visit> {
        let shown = matches!(self.kind, TabKind::GraphView) || self.file_path.is_some();
        shown.then(|| Visit {
            file: self.file_path.clone(),
            view_mode: self.view_mode,
            source: self.source,
            // Reading has no caret.
            selection: if self.view_mode == ViewMode::Reading { (0, 0) } else { (self.editor.doc.anchor(), self.editor.doc.head()) },
            row: self.editor.top_row(),
        })
    }

    fn remember(&mut self) {
        if let Some(visit) = self.visit() {
            self.back_history.push(visit);
            self.forward_history.clear();
        }
    }

    /// Goes to the last place that is still there.
    fn travel(&mut self, back: bool, vault: &Path) -> bool {
        let here = self.visit();
        let visits = if back { &mut self.back_history } else { &mut self.forward_history };
        let gone = |visit: &Visit| visit.file.as_ref().is_some_and(|file| !file.is_file());
        let Some(visit) = std::iter::from_fn(|| visits.pop()).find(|visit| !gone(visit)) else { return false };
        if back { &mut self.forward_history } else { &mut self.back_history }.extend(here);
        (self.view_mode, self.source) = (visit.view_mode, visit.source);
        let Some(file) = visit.file else {
            self.show_graph();
            return true;
        };
        load_path_into_tab(self, file, vault);
        self.editor.doc.set_cursor_char(visit.selection.0, false);
        self.editor.doc.set_cursor_char(visit.selection.1, true);
        self.editor.open_at(visit.row);
        true
    }

    /// A note, or a part of one, that is only looked at.
    pub fn preview(id: usize, path: PathBuf, text: &str) -> Self {
        let title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Self { title: title.into(), kind: TabKind::MarkdownFile, view_mode: ViewMode::Reading, file_path: Some(path), editor: MarkdownEditorState::new(text), ..Self::empty(id) }
    }

    /// Words and characters of the body, without the YAML header.
    pub fn text_stats(&self) -> (usize, usize) {
        match self.kind {
            TabKind::MarkdownFile => self
                .editor
                .doc
                .text_stats(self.editor.frontmatter.as_ref().map_or(0, |fm| fm.span.end)),
            _ => (0, 0),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.kind == TabKind::MarkdownFile && self.editor.doc.is_dirty()
    }

    /// Segmentos de carpetas padre relativos al vault para renderizar breadcrumbs en `.view-header`.
    pub fn parent_breadcrumbs(&self) -> Vec<(String, PathBuf)> {
        let (Some(rel_str), Some(full_path)) = (self.relative_path.as_ref(), self.file_path.as_ref())
        else {
            return Vec::new();
        };
        let rel = Path::new(rel_str.as_ref());
        let Some(parent_rel) = rel.parent() else {
            return Vec::new();
        };
        if parent_rel.as_os_str().is_empty() {
            return Vec::new();
        }
        // Determinar vault_root = full_path sin rel
        let depth = rel.components().count();
        let mut vault_root = full_path.as_path();
        for _ in 0..depth {
            if let Some(p) = vault_root.parent() {
                vault_root = p;
            }
        }
        let mut acc = vault_root.to_path_buf();
        let mut out = Vec::new();
        for comp in parent_rel.components() {
            let seg = comp.as_os_str().to_string_lossy().to_string();
            if !seg.is_empty() {
                acc = acc.join(&seg);
                out.push((seg, acc.clone()));
            }
        }
        out
    }
}

/// Grupo de pestañas (hoja del árbol de splits).
#[derive(Clone)]
pub struct PaneGroup {
    pub id: usize,
    pub tabs: Vec<TabItem>,
    pub active_tab: usize,
    pub stacked: bool,
}

impl PaneGroup {
    pub fn active(&self) -> Option<&TabItem> {
        self.tabs.get(self.active_tab)
    }

    pub fn active_mut(&mut self) -> Option<&mut TabItem> {
        self.tabs.get_mut(self.active_tab)
    }

    /// The empty tab in use, or a new one after it.
    fn tab_beside(&mut self, new_id: &mut usize, front: bool) -> &mut TabItem {
        if self.active().is_none_or(|tab| tab.kind != TabKind::Empty) {
            let at = (self.active_tab + 1).min(self.tabs.len());
            self.tabs.insert(at, TabItem::empty(*new_id));
            *new_id += 1;
            if !front {
                return &mut self.tabs[at];
            }
            self.active_tab = at;
        }
        &mut self.tabs[self.active_tab]
    }
}

/// Árbol recursivo de splits dentro de `.workspace-split.mod-root`.
#[derive(Clone)]
pub enum SplitNode {
    Leaf(PaneGroup),
    Split {
        id: usize,
        axis: SplitAxis,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
        /// Proporción del primer hijo (`0.15..=0.85`).
        ratio: f32,
    },
}

/// What the sidebars show. There is one of each, in any of the three areas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Panel {
    Files,
    Search,
    Bookmarks,
    Backlinks,
    OutgoingLinks,
    Tags,
    AllProperties,
    Outline,
    FileProperties,
    Footnotes,
}

impl Panel {
    /// The ones that open at the left.
    pub const LEFT: &'static [Self] = &[Self::Files, Self::Search, Self::Bookmarks];
    /// The ones that open at the right. The rest only exist once opened.
    pub const RIGHT: &'static [Self] = &[Self::Backlinks, Self::OutgoingLinks, Self::Tags, Self::AllProperties, Self::Outline];

    /// The part of the application that it belongs to.
    pub const fn plugin(self) -> &'static str {
        match self {
            Self::Files => "file-explorer",
            Self::Search => "global-search",
            Self::Bookmarks => "bookmarks",
            Self::Backlinks => "backlink",
            Self::OutgoingLinks => "outgoing-link",
            Self::Tags => "tag-pane",
            Self::AllProperties | Self::FileProperties => "properties",
            Self::Outline => "outline",
            Self::Footnotes => "footnotes",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Files => "Explorador de archivos",
            Self::Search => "Buscar",
            Self::Bookmarks => "Marcadores",
            Self::Backlinks => "Enlaces entrantes",
            Self::OutgoingLinks => "Enlaces salientes",
            Self::Tags => "Etiquetas",
            Self::AllProperties => "Todas las propiedades",
            Self::Outline => "Esquema",
            Self::FileProperties => "Propiedades del archivo",
            Self::Footnotes => "Notas al pie",
        }
    }

    pub const fn icon(self) -> ObsidianIcon {
        match self {
            Self::Files => ObsidianIcon::FolderClosed,
            Self::Search => ObsidianIcon::Search,
            Self::Bookmarks => ObsidianIcon::Bookmark,
            Self::Backlinks => ObsidianIcon::LinksComingIn,
            Self::OutgoingLinks => ObsidianIcon::LinksGoingOut,
            Self::Tags => ObsidianIcon::Tags,
            Self::AllProperties => ObsidianIcon::Archive,
            Self::Outline => ObsidianIcon::List,
            Self::FileProperties => ObsidianIcon::Info,
            Self::Footnotes => ObsidianIcon::FileSignature,
        }
    }

    /// Whether it is about a note, so that it can be pinned to one.
    pub const fn follows_note(self) -> bool {
        matches!(self, Self::Backlinks | Self::OutgoingLinks | Self::Outline | Self::FileProperties | Self::Footnotes)
    }

    /// Whether it has the header with its name when it is in the centre.
    pub const fn has_header(self) -> bool {
        !matches!(self, Self::Files | Self::Search | Self::Tags)
    }
}

/// The areas of the window that hold panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Center,
    Left,
    Right,
}

/// Estado completo del App Shell (sidebars, pestañas, splits y barra de estado).
#[derive(Clone)]
pub struct WorkspaceLayout {
    pub left_sidebar_open: bool,
    pub left_sidebar_width: f32,

    pub right_sidebar_open: bool,
    pub right_sidebar_width: f32,

    /// The panes of each `Zone`. A sidebar may have one without tabs.
    pub trees: [SplitNode; 3],
    /// The last note in use, for the panels.
    pub last_note: Option<usize>,
    pub active_group_id: usize,

    next_tab_id: usize,
    next_node_id: usize,
    closed_tabs: Vec<(usize, TabItem)>,
    /// How a tab shows its first note.
    pub opening_mode: ViewMode,
    /// Whether that editing shows the source.
    pub opening_source: bool,
    /// Whether a note opened in another tab comes to the front.
    pub focus_new_tabs: bool,
}

/// The panes of a window as they are kept on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SavedNode {
    Tabs { tabs: Vec<SavedTab>, active: usize, stacked: bool, focused: bool },
    Split { side_by_side: bool, ratio: f32, first: Box<SavedNode>, second: Box<SavedNode> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedTab {
    /// From the vault; without one it is an empty tab or the graph.
    path: Option<String>,
    graph: bool,
    /// The panel shown for the note, instead of the note.
    #[serde(default)]
    panel: Option<Panel>,
    /// That panel is the one that follows the note in use.
    #[serde(default)]
    own: bool,
    #[serde(default)]
    link: Option<usize>,
    reading: bool,
    source: bool,
    pinned: bool,
}

impl SavedNode {
    /// One pane with these panels.
    pub fn panels(panels: &[Panel], shown: Panel) -> Self {
        let tab = |panel: &Panel| SavedTab { path: None, graph: false, panel: Some(*panel), own: true, link: None, reading: false, source: false, pinned: false };
        let active = panels.iter().position(|panel| *panel == shown).unwrap_or(0);
        Self::Tabs { tabs: panels.iter().map(tab).collect(), active, stacked: false, focused: false }
    }
}

impl WorkspaceLayout {
    /// `viewed` tells the note that a view is about.
    pub fn saved<'a>(&self, vault: &Path, viewed: &dyn Fn(usize) -> Option<&'a Path>) -> [SavedNode; 3] {
        fn save<'a>(node: &SplitNode, vault: &Path, focused: usize, viewed: &dyn Fn(usize) -> Option<&'a Path>) -> SavedNode {
            let group = match node {
                SplitNode::Leaf(group) => group,
                SplitNode::Split { axis, first, second, ratio, .. } => {
                    return SavedNode::Split {
                        side_by_side: *axis == SplitAxis::Vertical,
                        ratio: *ratio,
                        first: Box::new(save(first, vault, focused, viewed)),
                        second: Box::new(save(second, vault, focused, viewed)),
                    };
                }
            };
            let tabs = group.tabs.iter().map(|tab| SavedTab {
                path: tab.file_path.as_deref().or_else(|| viewed(tab.id)).and_then(|path| path.strip_prefix(vault).ok()).map(|path| path.to_string_lossy().into_owned()),
                graph: matches!(tab.kind, TabKind::GraphView | TabKind::LocalGraph),
                panel: match tab.kind {
                    TabKind::Linked(panel) | TabKind::Panel(panel) => Some(panel),
                    _ => None,
                },
                own: matches!(tab.kind, TabKind::Panel(_)),
                link: tab.link,
                reading: tab.view_mode == ViewMode::Reading,
                source: tab.source,
                pinned: tab.pinned,
            });
            SavedNode::Tabs { tabs: tabs.collect(), active: group.active_tab, stacked: group.stacked, focused: group.id == focused }
        }
        self.trees.each_ref().map(|tree| save(tree, vault, self.active_group_id, viewed))
    }

    /// Opens again what was saved. Files that are gone leave no tab. Answers the notes that views are about.
    pub fn restore(&mut self, saved: &[SavedNode; 3], vault: &Path) -> Vec<(usize, TabKind, PathBuf)> {
        let mut focused = None;
        let mut viewed = Vec::new();
        // The numbers saved must not meet the new ones.
        let link_base = self.next_tab_id;
        let mut own = Vec::new();
        let [center, left, right] = saved;
        self.trees = [(center, false), (left, true), (right, true)].map(|(saved, side)| self.restored(saved, side, vault, &mut focused, &mut viewed, &mut own));
        self.last_note = None;
        self.active_group_id = 0;
        self.focus_group(focused.unwrap_or(0));
        let mut top = self.next_tab_id;
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            tab.link = tab.link.map(|link| link.saturating_add(link_base));
            top = top.max(tab.link.map_or(0, |link| link.saturating_add(1)));
        });
        self.next_tab_id = top;
        viewed
    }

    fn restored(
        &mut self,
        saved: &SavedNode,
        side: bool,
        vault: &Path,
        focused: &mut Option<usize>,
        viewed: &mut Vec<(usize, TabKind, PathBuf)>,
        own: &mut Vec<Panel>,
    ) -> SplitNode {
        let id = self.next_node_id;
        self.next_node_id += 1;
        let (saved_tabs, active, stacked) = match saved {
            SavedNode::Split { side_by_side, ratio, first, second } => {
                return SplitNode::Split {
                    id,
                    axis: if *side_by_side { SplitAxis::Vertical } else { SplitAxis::Horizontal },
                    first: Box::new(self.restored(first, side, vault, focused, viewed, own)),
                    second: Box::new(self.restored(second, side, vault, focused, viewed, own)),
                    ratio: ratio.clamp(0.15, 0.85),
                };
            }
            SavedNode::Tabs { tabs, active, stacked, focused: this } => {
                if *this {
                    *focused = Some(id);
                }
                (tabs, *active, *stacked)
            }
        };
        let mut tabs = Vec::with_capacity(saved_tabs.len());
        let mut active_tab = 0;
        for (at, saved) in saved_tabs.iter().enumerate() {
            let path = saved.path.as_ref().map(|path| crate::shell::inside(vault, path).filter(|path| path.is_file()));
            if path == Some(None) || saved.panel.is_some_and(|panel| saved.own && own.contains(&panel)) {
                continue;
            }
            let mut tab = self.create_empty_tab();
            if saved.graph {
                tab.show_graph();
                if path.is_some() {
                    tab.kind = TabKind::LocalGraph;
                }
            } else if let Some(panel) = saved.panel {
                let kind = if saved.own { TabKind::Panel(panel) } else { TabKind::Linked(panel) };
                (tab.kind, tab.title, tab.icon) = (kind, panel.title().into(), panel.icon());
                own.extend(saved.own.then_some(panel));
            }
            match path.flatten() {
                Some(path) if tab.kind != TabKind::Empty => viewed.push((tab.id, tab.kind, path)),
                Some(path) => load_path_into_tab(&mut tab, path, vault),
                None => {}
            }
            tab.link = saved.link;
            tab.view_mode = if saved.reading { ViewMode::Reading } else { ViewMode::LivePreview };
            (tab.source, tab.pinned) = (saved.source, saved.pinned);
            if at <= active {
                active_tab = tabs.len();
            }
            tabs.push(tab);
        }
        if tabs.is_empty() && !side {
            tabs.push(self.create_empty_tab());
        }
        SplitNode::Leaf(PaneGroup { id, tabs, active_tab, stacked })
    }

    /// Layout inicial fiel a Obsidian 1.15.1:
    /// - Sidebar izquierda abierta (`300px`), Sidebar derecha colapsada.
    /// - Una sola pestaña vacía en el área central.
    pub fn new(default_sidebar_width: f32) -> Self {
        let mut next = 1;
        let mut leaf = |id, tabs: Vec<TabItem>, active_tab| {
            next += tabs.len();
            SplitNode::Leaf(PaneGroup { id, tabs, active_tab, stacked: false })
        };
        let panels = |first: usize, panels: &[Panel]| panels.iter().enumerate().map(|(at, panel)| TabItem::panel(first + at, *panel)).collect();
        let trees = [
            leaf(1, vec![TabItem::empty(1)], 0),
            leaf(2, panels(2, Panel::LEFT), 0),
            leaf(3, panels(2 + Panel::LEFT.len(), Panel::RIGHT), Panel::RIGHT.len() - 1),
        ];

        Self {
            left_sidebar_open: true,
            left_sidebar_width: default_sidebar_width,
            right_sidebar_open: false,
            right_sidebar_width: default_sidebar_width,
            trees,
            last_note: None,
            active_group_id: 1,
            next_tab_id: next,
            next_node_id: 4,
            closed_tabs: Vec::new(),
            opening_mode: ViewMode::LivePreview,
            opening_source: false,
            focus_new_tabs: true,
        }
    }

    /// Reinicia el árbol de paneles al abrir un nuevo vault, abriendo el primer `.md` encontrado si existe.
    pub fn reset_for_vault(&mut self, initial_file: Option<(PathBuf, String, String, String)>) {
        let left_width = self.left_sidebar_width;
        let right_width = self.right_sidebar_width;
        let (opening_mode, opening_source, focus_new_tabs) = (self.opening_mode, self.opening_source, self.focus_new_tabs);
        *self = Self { opening_mode, opening_source, focus_new_tabs, ..Self::new(left_width) };
        self.right_sidebar_width = right_width;

        if let Some((path, relative, title, content)) = initial_file {
            self.open_file_in_active_tab(path, relative, title, content, false);
        }
    }

    pub fn active_tab(&self) -> Option<&TabItem> {
        self.find_group(self.active_group_id)
            .and_then(PaneGroup::active)
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabItem> {
        let gid = self.active_group_id;
        find_group_mut(&mut self.trees, gid).and_then(PaneGroup::active_mut)
    }

    pub fn active_file_path(&self) -> Option<&Path> {
        self.note_tab().and_then(|t| t.file_path.as_deref())
    }

    /// The active tab, or the last note in use while a panel is active.
    pub fn note_tab(&self) -> Option<&TabItem> {
        self.view_tab().map(|tab| tab.card.as_deref().unwrap_or(tab))
    }

    /// As `note_tab`, without looking inside a board.
    pub fn view_tab(&self) -> Option<&TabItem> {
        let active = self.active_tab()?;
        if !matches!(active.kind, TabKind::Panel(_)) {
            return Some(active);
        }
        self.last_note.and_then(|note| self.find_tab_by_id(note)).filter(|tab| tab.file_path.is_some())
    }

    /// Remembers which note is in use.
    pub fn track_note(&mut self) {
        if let Some(tab) = self.active_tab().filter(|tab| tab.file_path.is_some()) {
            self.last_note = Some(tab.id);
        }
    }

    /// Goes to a tab where a note may be opened, or to a new one.
    fn leave_view(&mut self) {
        fn free(node: &SplitNode) -> Option<usize> {
            match node {
                SplitNode::Leaf(group) => {
                    group.active().filter(|tab| !tab.pinned && !tab.kind.stays()).map(|tab| tab.id)
                }
                SplitNode::Split { first, second, .. } => free(first).or_else(|| free(second)),
            }
        }
        let last = self.last_note.and_then(|note| self.find_tab_by_id(note)).filter(|tab| !tab.pinned).map(|tab| tab.id);
        match last.or_else(|| free(&self.trees[0])) {
            Some(tab) => self.select_tab_by_id(tab),
            None => self.new_tab_in(self.active_group_id),
        }
    }

    /// Opens an empty tab after the active one, which is used again if it is empty.
    pub fn new_tab_beside(&mut self, group_id: usize) {
        if let Some(group) = find_group_mut(&mut self.trees, group_id) {
            group.tab_beside(&mut self.next_tab_id, true);
            self.active_group_id = group_id;
        }
    }

    pub fn new_tab_in(&mut self, group_id: usize) {
        let tab = self.create_empty_tab();
        if let Some(group) = find_group_mut(&mut self.trees, group_id) {
            group.tabs.push(tab);
            group.active_tab = group.tabs.len() - 1;
            self.active_group_id = group_id;
        }
    }

    /// Opens a file in the active tab. `record_history` keeps what was there, to go back to it.
    pub fn open_file_in_active_tab(
        &mut self,
        path: PathBuf,
        relative: String,
        title: String,
        content: String,
        record_history: bool,
    ) {
        if self.active_tab().is_none_or(|tab| tab.pinned || tab.kind.stays()) {
            self.leave_view();
        }
        let (mode, source) = (self.opening_mode, self.opening_source);
        let Some(tab) = self.active_tab_mut() else { return };
        if tab.file_path.as_ref() == Some(&path) {
            if !tab.editor.doc.is_dirty() {
                tab.editor.reload_external(&content);
            }
            return;
        }
        if record_history {
            tab.remember();
        }
        if tab.kind != TabKind::MarkdownFile {
            (tab.view_mode, tab.source) = (mode, source);
        }
        tab.show_file(path, relative, title, &content, false);
    }

    /// Goes back or forward in the history of a pane's active tab.
    pub fn travel(&mut self, group_id: usize, back: bool, vault_root: &Path) -> bool {
        let moved = find_group_mut(&mut self.trees, group_id).and_then(PaneGroup::active_mut).is_some_and(|tab| tab.travel(back, vault_root));
        if moved {
            self.active_group_id = group_id;
        }
        moved
    }

    /// Opens a file in a tab after the active one (`Ctrl+Clic` / `Cmd+Clic`).
    pub fn open_file_in_new_tab(
        &mut self,
        path: PathBuf,
        relative: String,
        title: String,
        content: String,
    ) {
        let Some(group) = find_group_mut(&mut self.trees, self.active_group_id) else { return };
        let tab = group.tab_beside(&mut self.next_tab_id, self.focus_new_tabs);
        (tab.view_mode, tab.source) = (self.opening_mode, self.opening_source);
        tab.show_file(path, relative, title, &content, false);
    }

    /// Abre un archivo `.md` en un nuevo panel dividido a la derecha con el modo especificado.
    pub fn open_file_to_the_right(
        &mut self,
        path: PathBuf,
        relative: String,
        title: String,
        content: String,
        view_mode: ViewMode,
    ) {
        let tab_id = self.next_tab_id;
        self.next_tab_id += 1;

        let new_tab = TabItem { view_mode, ..TabItem::of_file(tab_id, path, relative, title, &content) };
        self.split_with(self.active_group_id, SplitAxis::Vertical, new_tab);
    }

    /// Alterna el modo Edición ↔ Lectura de la pestaña activa en `group_id`.
    pub fn toggle_group_view_mode(&mut self, group_id: usize) {
        if let Some(tab) = find_group_mut(&mut self.trees, group_id).and_then(PaneGroup::active_mut)
        {
            if matches!(
                tab.kind,
                TabKind::MarkdownFile
            ) {
                tab.set_mode(tab.view_mode.toggle());
            }
        }
    }

    pub fn find_tab_by_path(&self, path: &Path) -> Option<&TabItem> {
        fn find<'a>(node: &'a SplitNode, path: &Path) -> Option<&'a TabItem> {
            match node {
                SplitNode::Leaf(group) => group.tabs.iter().find(|tab| tab.file_path.as_deref() == Some(path)),
                SplitNode::Split { first, second, .. } => find(first, path).or_else(|| find(second, path)),
            }
        }
        self.trees.iter().find_map(|tree| find(tree, path))
    }

    pub fn tabs(&self) -> Vec<&TabItem> {
        fn collect<'a>(node: &'a SplitNode, out: &mut Vec<&'a TabItem>) {
            match node {
                SplitNode::Leaf(group) => out.extend(&group.tabs),
                SplitNode::Split { first, second, .. } => {
                    collect(first, out);
                    collect(second, out);
                }
            }
        }
        let mut out = Vec::new();
        self.trees.iter().for_each(|tree| collect(tree, &mut out));
        out
    }

    /// Links two tabs; `with` brings the tabs it is already linked to.
    pub fn link_tabs(&mut self, tab_id: usize, with: usize) {
        let Some(link) = self.find_tab_by_id(with).map(|tab| tab.link.unwrap_or(with)) else { return };
        for id in [tab_id, with] {
            if let Some(tab) = self.find_tab_by_id_mut(id) {
                tab.link = Some(link);
            }
        }
        let pinned = self.tabs().iter().any(|tab| tab.link == Some(link) && tab.pinned);
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            if tab.link == Some(link) {
                tab.pinned = pinned;
            }
        });
    }

    pub fn is_linked(&self, tab: &TabItem) -> bool {
        tab.link.is_some() && self.tabs().iter().any(|other| other.id != tab.id && other.link == tab.link)
    }

    /// The open note that a linked view follows.
    pub fn linked_note(&self, tab_id: usize) -> Option<&TabItem> {
        let link = self.find_tab_by_id(tab_id)?.link?;
        self.tabs().into_iter().find(|tab| tab.link == Some(link) && tab.kind == TabKind::MarkdownFile && tab.file_path.is_some())
    }

    pub fn select_tab_by_id(&mut self, tab_id: usize) {
        let Some(group_id) = self.group_of_tab(tab_id) else { return };
        if let Some(group) = find_group_mut(&mut self.trees, group_id) {
            group.active_tab = group.tabs.iter().position(|tab| tab.id == tab_id).unwrap_or(group.active_tab);
        }
        self.focus_group(group_id);
    }

    pub fn toggle_pin(&mut self, tab_id: usize) {
        let Some((pinned, link)) = self.find_tab_by_id(tab_id).map(|tab| (!tab.pinned, tab.link)) else { return };
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            if tab.id == tab_id || (link.is_some() && tab.link == link) {
                tab.pinned = pinned;
            }
        });
    }

    pub fn find_tab_by_id(&self, tab_id: usize) -> Option<&TabItem> {
        self.trees.iter().find_map(|tree| find_tab(tree, tab_id))
    }

    /// Busca una pestaña por ID en todo el árbol de splits.
    pub fn find_tab_by_id_mut(&mut self, tab_id: usize) -> Option<&mut TabItem> {
        self.trees.iter_mut().find_map(|tree| find_tab_mut(tree, tab_id))
    }

    pub fn find_tab_by_path_mut(&mut self, path: &Path) -> Option<&mut TabItem> {
        let mut found = None;
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            if found.is_none() && tab.file_path.as_deref() == Some(path) {
                found = Some(tab.id);
            }
        });
        self.find_tab_by_id_mut(found?)
    }

    /// Sincroniza el contenido de todas las demás pestañas que tienen abierto el mismo archivo
    /// (por ejemplo al editar en un split mientras el otro split muestra Modo Lectura).
    pub fn unsaved_tabs(&self) -> Vec<usize> {
        self.tabs().iter().filter(|tab| tab.is_dirty() && tab.file_path.is_some()).map(|tab| tab.id).collect()
    }

    /// The file was rewritten: every tab that shows it takes the new text.
    pub fn reload_file(&mut self, path: &Path, content: &str) {
        self.sync_same_file_tabs(usize::MAX, path, content);
    }

    pub fn sync_same_file_tabs(&mut self, source_tab_id: usize, path: &Path, content: &str) {
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            if tab.id != source_tab_id && tab.file_path.as_deref() == Some(path) {
                tab.editor.reload_external(content);
            }
        });
    }

    /// Recarga en disco cualquier pestaña abierta que NO tenga cambios locales sin guardar
    /// (preservando el cursor intacto).
    /// Returns the open files that are not there any more.
    pub fn reload_clean_tabs_from_disk(&mut self) -> Vec<PathBuf> {
        let mut gone = Vec::new();
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            if !matches!(tab.kind, TabKind::MarkdownFile | TabKind::Attachment) || tab.editor.doc.is_dirty() {
                return;
            }
            let Some(path) = tab.file_path.as_ref() else { return };
            if !path.exists() {
                gone.push(path.clone());
            } else if tab.kind == TabKind::MarkdownFile
                && let Ok(disk_content) = std::fs::read_to_string(path)
            {
                tab.editor.reload_external(&disk_content);
            }
        });
        gone
    }

    /// Actualiza rutas y títulos de pestañas abiertas cuando un archivo o carpeta es renombrado.
    pub fn update_paths_after_rename(
        &mut self,
        old_path: &Path,
        new_path: &Path,
        vault_root: &Path,
    ) {
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            let Some(current) = tab.file_path.as_ref() else {
                return;
            };
            let updated = if current == old_path {
                Some(new_path.to_path_buf())
            } else if let Ok(suffix) = current.strip_prefix(old_path) {
                Some(new_path.join(suffix))
            } else {
                None
            };
            if let Some(updated_path) = updated {
                let title = updated_path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Nota".into());
                let rel = updated_path
                    .strip_prefix(vault_root)
                    .unwrap_or(&updated_path)
                    .display()
                    .to_string();
                tab.title = title.into();
                tab.relative_path = Some(rel.into());
                tab.file_path = Some(updated_path);
            }
            // Actualizar historial de navegación también
            for hist in tab.back_history.iter_mut().chain(&mut tab.forward_history).filter_map(|visit| visit.file.as_mut()) {
                if hist == old_path {
                    *hist = new_path.to_path_buf();
                } else if let Ok(suffix) = hist.strip_prefix(old_path) {
                    *hist = new_path.join(suffix);
                }
            }
        });
    }

    /// Desvincula pestañas cuyo archivo o carpeta ancestra fue eliminado.
    /// Its tabs go back to the last file they had, or close when there was none and the pane has more tabs.
    pub fn handle_deleted_path(&mut self, deleted_path: &Path, vault_root: &Path) {
        let mut without_file = Vec::new();
        visit_tabs_mut(&mut self.trees, &mut |tab| {
            if !tab.file_path.as_ref().is_some_and(|path| path.starts_with(deleted_path)) {
                return;
            }
            tab.editor.doc.mark_saved();
            if !matches!(tab.kind, TabKind::MarkdownFile | TabKind::Attachment) {
                (tab.file_path, tab.relative_path) = (None, None);
                return;
            }
            if tab.travel(true, vault_root) {
                return;
            }
            *tab = TabItem { pinned: tab.pinned, link: tab.link, ..TabItem::empty(tab.id) };
            without_file.push(tab.id);
        });
        for id in without_file {
            let Some(group) = self.group_of_tab(id).and_then(|group| self.find_group(group)) else { continue };
            let (group_id, at) = (group.id, group.tabs.iter().position(|tab| tab.id == id));
            if let Some(at) = at.filter(|_| group.tabs.len() > 1) {
                self.take_tab(group_id, at);
            }
        }
    }

    pub fn open_graph_tab(&mut self) {
        if self.active_tab().is_none_or(|tab| tab.pinned || tab.kind.stays()) {
            self.leave_view();
        }
        if let Some(tab) = self.active_tab_mut().filter(|tab| tab.kind != TabKind::GraphView) {
            tab.remember();
            tab.show_graph();
        }
    }

    /// Opens a view in a new pane beside the active one (`Vertical`) or below.
    pub fn open_tool_tab(
        &mut self,
        kind: TabKind,
        title: SharedString,
        icon: ObsidianIcon,
        axis: SplitAxis,
    ) -> usize {
        let group_id = self.active_group_id;
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = TabItem { title, icon, kind, ..TabItem::empty(id) };
        self.split_with(group_id, axis, tab);
        id
    }

    pub fn select_tab(&mut self, group_id: usize, tab_idx: usize) {
        if let Some(group) = find_group_mut(&mut self.trees, group_id) {
            if tab_idx < group.tabs.len() {
                group.active_tab = tab_idx;
                self.focus_group(group_id);
            }
        }
    }

    /// A panel of a sidebar does not take the place of the note in use.
    pub fn focus_group(&mut self, group_id: usize) {
        let takes = |group: &PaneGroup| self.zone_of(group.id) == Some(Zone::Center) || group.active().is_some_and(|tab| !matches!(tab.kind, TabKind::Panel(_)));
        if self.find_group(group_id).is_some_and(takes) {
            self.active_group_id = group_id;
        } else if !self.find_group(self.active_group_id).is_some_and(takes) {
            let last = self.last_note.and_then(|note| self.group_of_tab(note)).filter(|group| self.zone_of(*group) == Some(Zone::Center));
            self.active_group_id = last.or_else(|| first_group_id(&self.trees[0])).unwrap_or(1);
        }
    }

    /// Where a pane is.
    pub fn zone_of(&self, group_id: usize) -> Option<Zone> {
        let at = self.trees.iter().position(|tree| find_group_ref(tree, group_id).is_some())?;
        Some([Zone::Center, Zone::Left, Zone::Right][at])
    }

    pub fn is_side_empty(&self, side: Zone) -> bool {
        matches!(&self.trees[side as usize], SplitNode::Leaf(group) if group.tabs.is_empty())
    }

    /// The panes of an area, in order.
    pub fn groups(&self, zone: Zone) -> Vec<&PaneGroup> {
        fn collect<'a>(node: &'a SplitNode, out: &mut Vec<&'a PaneGroup>) {
            match node {
                SplitNode::Leaf(group) => out.push(group),
                SplitNode::Split { first, second, .. } => {
                    collect(first, out);
                    collect(second, out);
                }
            }
        }
        let mut out = Vec::new();
        collect(&self.trees[zone as usize], &mut out);
        out
    }

    pub fn center_tabs(&self) -> Vec<&TabItem> {
        self.groups(Zone::Center).into_iter().flat_map(|group| &group.tabs).collect()
    }

    pub fn panel_tab_id(&self, panel: Panel) -> Option<usize> {
        self.tabs().iter().find(|tab| tab.kind == TabKind::Panel(panel)).map(|tab| tab.id)
    }

    /// Whether a panel can be seen, unless its sidebar is closed.
    fn on_top(&self, panel: Panel) -> Option<Zone> {
        let group = self.find_group(self.group_of_tab(self.panel_tab_id(panel)?)?)?;
        group.active().filter(|tab| tab.kind == TabKind::Panel(panel)).and_then(|_| self.zone_of(group.id))
    }

    pub fn shows(&self, panel: Panel) -> bool {
        self.on_top(panel).is_some_and(|zone| match zone {
            Zone::Center => true,
            Zone::Left => self.left_sidebar_open,
            Zone::Right => self.right_sidebar_open,
        })
    }

    /// Brings a panel to the front, in its own sidebar if it was closed. Answers where it is.
    pub fn show_panel(&mut self, panel: Panel) -> Zone {
        let id = self.panel_tab_id(panel).unwrap_or_else(|| {
            let id = self.next_tab_id;
            self.next_tab_id += 1;
            let side = if Panel::LEFT.contains(&panel) { Zone::Left } else { Zone::Right };
            if let Some(group) = first_group_id(&self.trees[side as usize]).and_then(|group| find_group_mut(&mut self.trees, group)) {
                group.tabs.push(TabItem::panel(id, panel));
            }
            id
        });
        self.select_tab_by_id(id);
        self.group_of_tab(id).and_then(|group| self.zone_of(group)).unwrap_or(Zone::Center)
    }

    /// The nearest group on that side of the active one.
    pub fn beside(&self, toward: Toward) -> Option<usize> {
        type Place = (usize, [f32; 4]);
        fn places(node: &SplitNode, [x, y, w, h]: [f32; 4], out: &mut Vec<Place>) {
            match node {
                SplitNode::Leaf(group) => out.push((group.id, [x, y, w, h])),
                SplitNode::Split { axis, first, second, ratio, .. } => {
                    let (a, b) = match axis {
                        SplitAxis::Vertical => ([x, y, w * ratio, h], [x + w * ratio, y, w * (1. - ratio), h]),
                        SplitAxis::Horizontal => ([x, y, w, h * ratio], [x, y + h * ratio, w, h * (1. - ratio)]),
                    };
                    places(first, a, out);
                    places(second, b, out);
                }
            }
        }
        let mut all = Vec::new();
        places(&self.trees[0], [0., 0., 1., 1.], &mut all);
        let Some(&(_, [x, y, w, h])) = all.iter().find(|(id, _)| *id == self.active_group_id) else { return None };
        let distance = |[ox, oy, ow, oh]: [f32; 4]| {
            let (gap, overlap) = match toward {
                Toward::Left => (x - (ox + ow), (y + h).min(oy + oh) - y.max(oy)),
                Toward::Right => (ox - (x + w), (y + h).min(oy + oh) - y.max(oy)),
                Toward::Up => (y - (oy + oh), (x + w).min(ox + ow) - x.max(ox)),
                Toward::Down => (oy - (y + h), (x + w).min(ox + ow) - x.max(ox)),
            };
            (gap > -0.001 && overlap > 0.001).then_some(gap)
        };
        let near = all.iter().filter_map(|(id, place)| Some((distance(*place)?, *id))).min_by(|a, b| a.0.total_cmp(&b.0));
        near.map(|(_, id)| id)
    }

    pub fn close_tab(&mut self, group_id: usize, tab_idx: usize) {
        let Some(closed) = self.take_tab(group_id, tab_idx) else { return };
        self.closed_tabs.push((group_id, closed));
        self.close_if_empty(group_id);
        self.limit_closed_tabs();
    }

    /// May leave the pane without tabs.
    fn take_tab(&mut self, group_id: usize, tab_idx: usize) -> Option<TabItem> {
        let group = find_group_mut(&mut self.trees, group_id).filter(|group| tab_idx < group.tabs.len())?;
        let taken = group.tabs.remove(tab_idx);
        if tab_idx < group.active_tab || group.active_tab >= group.tabs.len() {
            group.active_tab = group.active_tab.saturating_sub(1);
        }
        Some(taken)
    }

    /// Takes a tab to a place of a pane, and leaves it active.
    pub fn move_tab(&mut self, tab_id: usize, to: usize, side: Side) {
        let Some(from) = self.group_of_tab(tab_id).filter(|_| self.find_group(to).is_some()) else { return };
        let Some(source) = self.find_group(from) else { return };
        let Some(index) = source.tabs.iter().position(|tab| tab.id == tab_id) else { return };
        let same = match side {
            Side::Between(at) => at == index || at == index + 1,
            _ => source.tabs.len() == 1,
        };
        if from == to && same {
            return;
        }
        let Some(tab) = self.take_tab(from, index) else { return };
        let (axis, before) = match side {
            Side::Between(at) => {
                let at = if from == to && at > index { at - 1 } else { at };
                if let Some(group) = find_group_mut(&mut self.trees, to) {
                    let at = at.min(group.tabs.len());
                    group.tabs.insert(at, tab);
                    group.active_tab = at;
                }
                self.focus_group(to);
                return self.close_if_empty(from);
            }
            Side::Left => (SplitAxis::Vertical, true),
            Side::Right => (SplitAxis::Vertical, false),
            Side::Top => (SplitAxis::Horizontal, true),
            Side::Bottom => (SplitAxis::Horizontal, false),
        };
        self.split_beside(to, axis, before, tab);
        self.close_if_empty(from);
    }

    fn close_if_empty(&mut self, group_id: usize) {
        if self.find_group(group_id).is_some_and(|group| group.tabs.is_empty()) {
            self.finish_closing_group(group_id);
        }
    }

    pub fn toggle_tab_stack(&mut self, group_id: usize) {
        if let Some(group) = find_group_mut(&mut self.trees, group_id) {
            group.stacked = !group.stacked;
        }
    }

    pub fn close_unpinned_tabs(&mut self, group_id: usize) {
        let Some(group) = find_group_mut(&mut self.trees, group_id) else { return };
        let active = group.active().map(|tab| tab.id);
        let closed: Vec<_> = group.tabs.extract_if(.., |tab| !tab.pinned).map(|tab| (group_id, tab)).collect();
        group.active_tab = group.tabs.iter().position(|tab| Some(tab.id) == active).unwrap_or(0);
        if group.tabs.is_empty() {
            self.finish_closing_group(group_id);
        }
        self.closed_tabs.extend(closed);
        self.limit_closed_tabs();
    }

    fn limit_closed_tabs(&mut self) {
        const HISTORY_LIMIT: usize = 20;
        if self.closed_tabs.len() > HISTORY_LIMIT {
            self.closed_tabs.drain(..self.closed_tabs.len() - HISTORY_LIMIT);
        }
    }

    pub fn closed_tab_ids(&self) -> impl Iterator<Item = usize> + '_ {
        self.closed_tabs.iter().map(|(_, tab)| tab.id)
    }

    pub fn reopen_closed_tab(&mut self) {
        let Some((preferred, tab)) = self.closed_tabs.pop() else { return };
        if let TabKind::Panel(panel) = tab.kind && let Some(open) = self.panel_tab_id(panel) {
            return self.select_tab_by_id(open);
        }
        let id = if self.find_group(preferred).is_some() { preferred } else { self.active_group_id };
        if let Some(group) = find_group_mut(&mut self.trees, id) {
            group.tabs.push(tab);
            group.active_tab = group.tabs.len() - 1;
            self.focus_group(id);
        }
    }

    pub fn cycle_tabs(&mut self, forward: bool) {
        if let Some(group) = find_group_mut(&mut self.trees, self.active_group_id) {
            let count = group.tabs.len();
            if count > 1 {
                group.active_tab = (group.active_tab + if forward { 1 } else { count - 1 }) % count;
            }
        }
    }

    fn finish_closing_group(&mut self, group_id: usize) {
        let Some(zone) = self.zone_of(group_id) else { return };
        let active = self.active_group_id;
        let tree = &mut self.trees[zone as usize];
        if count_leaves(tree) > 1 {
            if let Some(remaining) = remove_empty_leaf(tree, group_id) {
                *tree = remaining;
            }
        } else if zone == Zone::Center {
            self.new_tab_in(group_id);
        }
        self.focus_group(active);
    }

    pub fn close_active_tab(&mut self) {
        let group_id = self.active_group_id;
        if let Some(active_idx) = self.find_group(group_id).map(|g| g.active_tab) {
            self.close_tab(group_id, active_idx);
        }
    }

    pub fn split_group(&mut self, group_id: usize, axis: SplitAxis) {
        let new_tab = self.create_empty_tab();
        self.split_with(group_id, axis, new_tab);
    }

    /// Opens what a tab shows in a new pane too, and says which tab it is.
    pub fn split_tab(&mut self, source: usize, axis: SplitAxis) -> Option<usize> {
        let group = self.group_of_tab(source)?;
        let mut tab = self.find_tab_by_id(source)?.clone();
        // There is only one of the panel itself.
        if let TabKind::Panel(panel) = tab.kind {
            tab.kind = TabKind::Linked(panel);
        }
        tab.id = self.next_tab_id;
        self.next_tab_id += 1;
        (tab.pinned, tab.link) = (false, None);
        // The clone would move with the first one.
        tab.editor = MarkdownEditorState::new(&tab.editor.doc.text());
        let id = tab.id;
        self.split_with(group, axis, tab);
        Some(id)
    }

    fn split_with(&mut self, group_id: usize, axis: SplitAxis, new_tab: TabItem) {
        self.split_beside(group_id, axis, false, new_tab);
    }

    /// `before` puts the new pane at the left or above.
    fn split_beside(&mut self, group_id: usize, axis: SplitAxis, before: bool, new_tab: TabItem) {
        let new_split_id = self.alloc_node_id();
        let new_group_id = self.alloc_node_id();
        let new_leaf = SplitNode::Leaf(PaneGroup {
            id: new_group_id,
            tabs: vec![new_tab],
            active_tab: 0,
            stacked: false,
        });

        let Some(zone) = self.zone_of(group_id) else { return };
        let tree = &mut self.trees[zone as usize];
        if split_leaf_in_place(tree, group_id, new_split_id, axis, before, new_leaf) {
            if zone != Zone::Center {
                share_height(tree);
            }
            self.focus_group(new_group_id);
        }
    }

    pub fn set_split_ratio(&mut self, split_id: usize, ratio: f32) {
        let clamped = ratio.clamp(0.15, 0.85);
        self.trees.iter_mut().any(|tree| update_split_ratio(tree, split_id, clamped));
    }

    pub fn find_group(&self, group_id: usize) -> Option<&PaneGroup> {
        self.trees.iter().find_map(|tree| find_group_ref(tree, group_id))
    }

    pub fn group_of_tab(&self, tab_id: usize) -> Option<usize> {
        fn locate(node: &SplitNode, tab_id: usize) -> Option<usize> {
            match node {
                SplitNode::Leaf(group) => group
                    .tabs
                    .iter()
                    .any(|tab| tab.id == tab_id)
                    .then_some(group.id),
                SplitNode::Split { first, second, .. } => {
                    locate(first, tab_id).or_else(|| locate(second, tab_id))
                }
            }
        }
        self.trees.iter().find_map(|tree| locate(tree, tab_id))
    }

    fn alloc_node_id(&mut self) -> usize {
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    fn create_empty_tab(&mut self) -> TabItem {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        TabItem::empty(id)
    }
}

fn load_path_into_tab(tab: &mut TabItem, path: PathBuf, vault_root: &Path) {
    let content = read_note(&path);
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Nota".into());
    let rel = path
        .strip_prefix(vault_root)
        .unwrap_or(&path)
        .display()
        .to_string();
    tab.title = title.into();
    (tab.kind, tab.icon) = TabKind::of_file(&path);
    tab.file_path = Some(path);
    tab.relative_path = Some(rel.into());
    tab.editor = MarkdownEditorState::new(&content);
}

fn visit_tabs_mut(trees: &mut [SplitNode], f: &mut impl FnMut(&mut TabItem)) {
    trees.iter_mut().for_each(|tree| visit_tree(tree, f));
}

fn visit_tree(node: &mut SplitNode, f: &mut impl FnMut(&mut TabItem)) {
    match node {
        SplitNode::Leaf(group) => {
            for tab in &mut group.tabs {
                f(tab);
            }
        }
        SplitNode::Split { first, second, .. } => {
            visit_tree(first, f);
            visit_tree(second, f);
        }
    }
}

fn find_tab(node: &SplitNode, tab_id: usize) -> Option<&TabItem> {
    match node {
        SplitNode::Leaf(group) => group.tabs.iter().find(|tab| tab.id == tab_id),
        SplitNode::Split { first, second, .. } => {
            find_tab(first, tab_id).or_else(|| find_tab(second, tab_id))
        }
    }
}

fn find_tab_mut(node: &mut SplitNode, tab_id: usize) -> Option<&mut TabItem> {
    match node {
        SplitNode::Leaf(group) => group.tabs.iter_mut().find(|t| t.id == tab_id),
        SplitNode::Split { first, second, .. } => {
            find_tab_mut(first, tab_id).or_else(|| find_tab_mut(second, tab_id))
        }
    }
}

fn count_leaves(node: &SplitNode) -> usize {
    match node {
        SplitNode::Leaf(_) => 1,
        SplitNode::Split { first, second, .. } => count_leaves(first) + count_leaves(second),
    }
}

fn first_group_id(node: &SplitNode) -> Option<usize> {
    match node {
        SplitNode::Leaf(group) => Some(group.id),
        SplitNode::Split { first, .. } => first_group_id(first),
    }
}

fn find_group_ref(node: &SplitNode, group_id: usize) -> Option<&PaneGroup> {
    match node {
        SplitNode::Leaf(group) if group.id == group_id => Some(group),
        SplitNode::Leaf(_) => None,
        SplitNode::Split { first, second, .. } => {
            find_group_ref(first, group_id).or_else(|| find_group_ref(second, group_id))
        }
    }
}

/// The panes of a sidebar are all as tall.
fn share_height(node: &mut SplitNode) -> usize {
    match node {
        SplitNode::Leaf(_) => 1,
        SplitNode::Split { first, second, ratio, .. } => {
            let (above, below) = (share_height(first), share_height(second));
            *ratio = above as f32 / (above + below) as f32;
            above + below
        }
    }
}

fn find_group_mut(trees: &mut [SplitNode], group_id: usize) -> Option<&mut PaneGroup> {
    trees.iter_mut().find_map(|tree| group_in(tree, group_id))
}

fn group_in(node: &mut SplitNode, group_id: usize) -> Option<&mut PaneGroup> {
    match node {
        SplitNode::Leaf(group) if group.id == group_id => Some(group),
        SplitNode::Leaf(_) => None,
        SplitNode::Split { first, second, .. } => {
            group_in(first, group_id).or_else(|| group_in(second, group_id))
        }
    }
}

fn split_leaf_in_place(
    node: &mut SplitNode,
    target_group_id: usize,
    new_split_id: usize,
    axis: SplitAxis,
    before: bool,
    new_leaf: SplitNode,
) -> bool {
    match node {
        SplitNode::Leaf(group) if group.id == target_group_id => {
            let existing = SplitNode::Leaf(group.clone());
            let (first, second) = if before { (new_leaf, existing) } else { (existing, new_leaf) };
            *node = SplitNode::Split {
                id: new_split_id,
                axis,
                first: Box::new(first),
                second: Box::new(second),
                ratio: 0.5,
            };
            true
        }
        SplitNode::Leaf(_) => false,
        SplitNode::Split { first, second, .. } => {
            if split_leaf_in_place(first, target_group_id, new_split_id, axis, before, new_leaf.clone()) {
                true
            } else {
                split_leaf_in_place(second, target_group_id, new_split_id, axis, before, new_leaf)
            }
        }
    }
}

fn remove_empty_leaf(node: &SplitNode, target_group_id: usize) -> Option<SplitNode> {
    match node {
        SplitNode::Leaf(group) => {
            if group.id == target_group_id {
                None
            } else {
                Some(SplitNode::Leaf(group.clone()))
            }
        }
        SplitNode::Split {
            id,
            axis,
            first,
            second,
            ratio,
        } => {
            let left = remove_empty_leaf(first, target_group_id);
            let right = remove_empty_leaf(second, target_group_id);
            match (left, right) {
                (Some(l), Some(r)) => Some(SplitNode::Split {
                    id: *id,
                    axis: *axis,
                    first: Box::new(l),
                    second: Box::new(r),
                    ratio: *ratio,
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            }
        }
    }
}

fn update_split_ratio(node: &mut SplitNode, split_id: usize, ratio: f32) -> bool {
    match node {
        SplitNode::Leaf(_) => false,
        SplitNode::Split {
            id,
            first,
            second,
            ratio: current,
            ..
        } => {
            if *id == split_id {
                *current = ratio;
                true
            } else {
                update_split_ratio(first, split_id, ratio)
                    || update_split_ratio(second, split_id, ratio)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_all_keeps_pinned_tabs_and_the_group_stack() {
        let mut layout = WorkspaceLayout::new(300.);
        layout.split_group(1, SplitAxis::Vertical);
        let graph_group = layout.active_group_id;
        layout.open_graph_tab();
        layout.active_tab_mut().unwrap().pinned = true;
        let graph_id = layout.active_tab().unwrap().id;
        layout.new_tab_in(graph_group);
        layout.toggle_tab_stack(graph_group);
        let group = layout.find_group(graph_group).unwrap();
        assert!(group.stacked);
        assert_eq!(group.tabs.len(), 2);

        layout.close_unpinned_tabs(graph_group);
        let group = layout.find_group(graph_group).unwrap();
        assert!(group.stacked);
        assert_eq!(group.tabs.len(), 1);
        assert_eq!(group.active().unwrap().id, graph_id);

        layout.active_tab_mut().unwrap().pinned = false;
        layout.close_unpinned_tabs(graph_group);
        assert!(layout.find_group(graph_group).is_none());
        assert_eq!(layout.active_group_id, 1);
        layout.close_unpinned_tabs(1);
        assert_eq!(layout.active_tab().unwrap().kind, TabKind::Empty);
    }

    #[test]
    fn a_tab_goes_back_when_its_file_is_deleted() {
        let (note, root) = (Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"), Path::new("/"));
        let mut layout = WorkspaceLayout::new(300.);
        let mut open = |path: &Path, new: bool| {
            let (path, name) = (path.to_path_buf(), path.display().to_string());
            match new {
                true => layout.open_file_in_new_tab(path, name.clone(), name, String::new()),
                false => layout.open_file_in_active_tab(path, name.clone(), name, String::new(), true),
            }
        };
        open(&note, false);
        open(Path::new("/no/A.md"), false);
        open(Path::new("/no/B.md"), true);
        layout.handle_deleted_path(Path::new("/no"), root);
        let tabs = layout.find_group(1).unwrap();
        assert_eq!(tabs.tabs.iter().map(|tab| tab.file_path.clone()).collect::<Vec<_>>(), [Some(note.clone())]);
        layout.handle_deleted_path(&note, root);
        assert_eq!(layout.active_tab().unwrap().kind, TabKind::Empty);
    }

    #[test]
    fn new_tabs_go_beside_and_the_history_keeps_the_place() {
        let vault = tempfile::tempdir().unwrap();
        let note = vault.path().join("C.md");
        std::fs::write(&note, "text").unwrap();
        let mut layout = WorkspaceLayout::new(300.);
        let names = |layout: &WorkspaceLayout| layout.find_group(1).unwrap().tabs.iter().map(|tab| tab.title.to_string()).collect::<Vec<_>>();
        layout.open_file_in_new_tab("/A.md".into(), "A.md".into(), "A".into(), String::new());
        layout.open_file_in_new_tab("/B.md".into(), "B.md".into(), "B".into(), String::new());
        layout.select_tab(1, 0);
        layout.open_file_in_new_tab(note.clone(), "C".into(), "C".into(), "text".into());
        assert_eq!(names(&layout), ["A", "C", "B"]);
        layout.active_tab_mut().unwrap().editor.doc.set_cursor_char(3, false);
        layout.open_graph_tab();
        assert_eq!(names(&layout), ["A", "Vista gráfica", "B"]);
        assert!(layout.travel(1, true, Path::new("/")));
        let tab = layout.active_tab().unwrap();
        assert_eq!((tab.file_path.as_ref(), tab.editor.doc.head()), (Some(&note), 3));
        assert!(layout.travel(1, false, Path::new("/")));
        assert_eq!(layout.active_tab().unwrap().kind, TabKind::GraphView);
        // An open note opens again where it is asked for.
        layout.open_file_in_active_tab("/B.md".into(), "B.md".into(), "B".into(), String::new(), true);
        assert_eq!(names(&layout), ["A", "B", "B"]);
    }

    #[test]
    fn linked_tabs_share_the_note_and_the_pin() {
        let mut layout = WorkspaceLayout::new(300.);
        layout.open_file_in_active_tab("A.md".into(), "A.md".into(), "A".into(), String::new(), true);
        let note = layout.active_tab().unwrap().id;
        let view = layout.open_tool_tab(TabKind::Linked(Panel::Backlinks), "".into(), ObsidianIcon::Link, SplitAxis::Horizontal);
        assert!(layout.linked_note(view).is_none());
        layout.link_tabs(view, note);
        assert_eq!(layout.linked_note(view).unwrap().id, note);

        layout.open_file_in_active_tab("B.md".into(), "B.md".into(), "B".into(), String::new(), true);
        assert_eq!(layout.active_tab().unwrap().id, note);
        layout.select_tab_by_id(view);

        layout.toggle_pin(view);
        assert!(layout.find_tab_by_id(note).unwrap().pinned);

        layout.close_tab(layout.active_group_id, 0);
        assert!(!layout.is_linked(layout.find_tab_by_id(note).unwrap()));
    }

    #[test]
    fn opening_a_note_preserves_the_pinned_tab() {
        let mut layout = WorkspaceLayout::new(300.);
        let original_id = layout.active_tab().unwrap().id;
        layout.active_tab_mut().unwrap().pinned = true;
        layout.open_file_in_active_tab("Another.md".into(), "Another.md".into(), "Another".into(), String::new(), true);
        let group = layout.find_group(1).unwrap();
        assert_eq!(group.tabs.len(), 2);
        assert_eq!(group.tabs[0].id, original_id);
        assert_eq!(group.active().unwrap().kind, TabKind::MarkdownFile);
    }

    #[test]
    fn default_layout_has_one_tab_and_splits_prune_cleanly() {
        let mut layout = WorkspaceLayout::new(300.0);
        assert!(layout.left_sidebar_open);
        assert!(!layout.right_sidebar_open);
        assert_eq!(layout.groups(Zone::Center).len(), 1);
        assert_eq!(layout.find_group(1).unwrap().tabs[0].kind, TabKind::Empty);

        layout.new_tab_in(1);
        assert_eq!(layout.find_group(1).unwrap().tabs.len(), 2);

        layout.split_group(1, SplitAxis::Vertical);
        let second_group = layout.active_group_id;
        layout.split_group(second_group, SplitAxis::Horizontal);
        assert_eq!(layout.groups(Zone::Center).len(), 3);

        layout.close_tab(layout.active_group_id, 0);
        assert_eq!(layout.groups(Zone::Center).len(), 2);

        layout.close_tab(second_group, 0);
        assert_eq!(layout.groups(Zone::Center).len(), 1);
    }

    #[test]
    fn a_dragged_tab_reorders_joins_and_splits() {
        let mut layout = WorkspaceLayout::new(300.);
        layout.new_tab_in(1);
        layout.new_tab_in(1);
        let ids: Vec<_> = layout.center_tabs().iter().map(|tab| tab.id).collect();
        let order = |layout: &WorkspaceLayout| layout.center_tabs().iter().map(|tab| tab.id).collect::<Vec<_>>();
        let first = layout.active_group_id;
        layout.move_tab(ids[0], first, Side::Between(3));
        assert_eq!((order(&layout), layout.active_tab().unwrap().id), (vec![ids[1], ids[2], ids[0]], ids[0]));
        layout.move_tab(ids[2], first, Side::Left);
        assert_eq!((order(&layout), layout.groups(Zone::Center).len(), layout.active_tab().unwrap().id), (vec![ids[2], ids[1], ids[0]], 2, ids[2]));
        // Its pane has nothing else, so there is nothing to split.
        layout.move_tab(ids[2], layout.active_group_id, Side::Top);
        assert_eq!(layout.groups(Zone::Center).len(), 2);
        layout.move_tab(ids[2], first, Side::Between(1));
        assert_eq!((order(&layout), layout.groups(Zone::Center).len(), layout.active_group_id), (vec![ids[1], ids[2], ids[0]], 1, first));
    }

    #[test]
    fn panels_and_notes_go_from_one_area_to_another() {
        let mut layout = WorkspaceLayout::new(300.);
        layout.open_file_in_active_tab("A.md".into(), "A.md".into(), "A".into(), "text".into(), true);
        layout.track_note();
        let note = layout.active_tab().unwrap().id;
        let group = |layout: &WorkspaceLayout, zone, at: usize| layout.groups(zone)[at].id;
        let kinds = |layout: &WorkspaceLayout, zone, at: usize| layout.groups(zone)[at].tabs.iter().map(|tab| tab.kind).collect::<Vec<_>>();

        // A panel in the centre: the note in use is still the last one, and files open in its tab.
        let outline = layout.panel_tab_id(Panel::Outline).unwrap();
        let center = group(&layout, Zone::Center, 0);
        layout.move_tab(outline, center, Side::Between(1));
        assert_eq!((layout.active_tab().unwrap().id, layout.note_tab().unwrap().id), (outline, note));
        layout.open_file_in_active_tab("B.md".into(), "B.md".into(), "B".into(), String::new(), true);
        assert_eq!((layout.active_tab().unwrap().id, layout.active_file_path()), (note, Some(Path::new("B.md"))));

        // A sidebar that is divided shares its height, and its panels do not take the focus.
        let left = group(&layout, Zone::Left, 0);
        layout.move_tab(outline, left, Side::Bottom);
        layout.move_tab(layout.panel_tab_id(Panel::Tags).unwrap(), left, Side::Bottom);
        assert_eq!(kinds(&layout, Zone::Left, 1), [TabKind::Panel(Panel::Tags)]);
        assert!(matches!(&layout.trees[Zone::Left as usize], SplitNode::Split { ratio, .. } if (ratio - 2. / 3.).abs() < 0.01));
        assert_eq!(layout.active_group_id, center);

        // A note does take it there, and an emptied centre has a new tab.
        layout.move_tab(note, left, Side::Between(0));
        assert_eq!((layout.active_group_id, layout.active_tab().unwrap().id), (left, note));
        assert_eq!(kinds(&layout, Zone::Center, 0), [TabKind::Empty]);
        layout.select_tab(left, 1);
        assert_eq!(layout.zone_of(layout.active_group_id), Some(Zone::Center));

        // A closed panel comes back to its own sidebar, once.
        while let Some(group) = layout.groups(Zone::Right).first().filter(|group| !group.tabs.is_empty()).map(|group| group.id) {
            layout.close_tab(group, 0);
        }
        assert!(layout.is_side_empty(Zone::Right));
        assert_eq!((layout.show_panel(Panel::Backlinks), layout.show_panel(Panel::Files)), (Zone::Right, Zone::Left));
        layout.reopen_closed_tab();
        let tabs = layout.tabs().len();
        layout.show_panel(Panel::AllProperties);
        assert_eq!(layout.tabs().len(), tabs);

        let vault = Path::new("/none");
        let mut opened = WorkspaceLayout::new(300.);
        opened.restore(&layout.saved(vault, &|_| None), vault);
        assert_eq!(opened.groups(Zone::Left).len(), 3);
        assert_eq!(kinds(&opened, Zone::Right, 0), kinds(&layout, Zone::Right, 0));
    }

    #[test]
    fn a_split_shows_the_same_note_twice() {
        let mut layout = WorkspaceLayout::new(300.);
        layout.open_file_in_active_tab("A.md".into(), "A.md".into(), "A".into(), "text".into(), true);
        let first = layout.active_tab().unwrap().id;
        layout.toggle_pin(first);
        let second = layout.split_tab(first, SplitAxis::Vertical).unwrap();
        let tab = layout.active_tab().unwrap();
        assert_eq!((tab.id, tab.pinned, tab.editor.doc.text().as_str()), (second, false, "text"));
        assert_ne!(first, second);
        assert_eq!(layout.groups(Zone::Center).len(), 2);
    }

    #[test]
    fn opening_and_renaming_markdown_files_updates_tabs_and_breadcrumbs() {
        let mut layout = WorkspaceLayout::new(300.0);
        let root = PathBuf::from("/vault");
        let file_a = root.join("Notas/Idea.md");
        let file_b = root.join("Otra.md");

        layout.open_file_in_active_tab(
            file_a.clone(),
            "Notas/Idea.md".into(),
            "Idea".into(),
            "# Idea\nHola mundo".into(),
            true,
        );
        let active = layout.active_tab().unwrap();
        assert_eq!(active.title, "Idea");
        assert_eq!(active.text_stats().0, 3);
        assert_eq!(active.parent_breadcrumbs().len(), 1);
        assert_eq!(active.parent_breadcrumbs()[0].0, "Notas");

        layout.open_file_in_new_tab(
            file_b.clone(),
            "Otra.md".into(),
            "Otra".into(),
            "Texto".into(),
        );
        assert_eq!(layout.find_group(1).unwrap().tabs.len(), 2);
        assert_eq!(layout.active_tab().unwrap().title, "Otra");

        layout.update_paths_after_rename(&root.join("Notas"), &root.join("Archivo"), &root);
        assert_eq!(
            layout.find_group(1).unwrap().tabs[0].file_path.as_deref(),
            Some(root.join("Archivo/Idea.md").as_path())
        );
        assert_eq!(
            layout.find_group(1).unwrap().tabs[0]
                .relative_path
                .as_ref()
                .map(|s| s.as_ref()),
            Some("Archivo/Idea.md")
        );
    }

    #[test]
    fn a_saved_layout_opens_again_without_the_files_that_are_gone() {
        let vault = std::env::temp_dir().join(format!("rustdian-layout-{}", std::process::id()));
        std::fs::create_dir_all(&vault).unwrap();
        std::fs::write(vault.join("A.md"), "uno").unwrap();
        std::fs::write(vault.join("B.md"), "dos").unwrap();
        let mut layout = WorkspaceLayout::new(300.);
        for name in ["B", "A"] {
            layout.open_file_in_active_tab(vault.join(name).with_extension("md"), format!("{name}.md"), name.into(), String::new(), true);
            layout.split_group(layout.active_group_id, SplitAxis::Vertical);
        }
        let view = layout.open_tool_tab(TabKind::Linked(Panel::Outline), "".into(), ObsidianIcon::List, SplitAxis::Vertical);
        let note = vault.join("A.md");
        let about = |tab| (tab == view).then_some(note.as_path());
        layout.active_tab_mut().unwrap().view_mode = ViewMode::Reading;
        let saved = layout.saved(&vault, &about);
        let text = serde_json::to_string(&saved).unwrap();
        std::fs::remove_file(vault.join("B.md")).unwrap();

        let mut opened = WorkspaceLayout::new(300.);
        let viewed = opened.restore(&serde_json::from_str(&text).unwrap(), &vault);
        assert_eq!(viewed.iter().map(|(_, kind, path)| (*kind, path.clone())).collect::<Vec<_>>(), [(TabKind::Linked(Panel::Outline), note.clone())]);
        std::fs::remove_dir_all(&vault).unwrap();
        assert_eq!(opened.groups(Zone::Center).len(), layout.groups(Zone::Center).len());
        assert_eq!(opened.active_tab().unwrap().view_mode, ViewMode::Reading);
        let names: Vec<_> = opened.tabs().iter().filter_map(|tab| tab.relative_path.clone()).collect();
        assert!(names.contains(&"A.md".into()) && !names.contains(&"B.md".into()));
    }
}
