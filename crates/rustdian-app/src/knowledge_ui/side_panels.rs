//! Shared pieces of the right sidebar, and its tags, properties and outline panels.
//! Measurements in the spec, §11.

use super::*;
use gpui::{ContentMask, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Transformation, ease_in_out, radians};
use rustdian_core::bookmarks::Bookmark;
use rustdian_editor::OutlineHeading;
use crate::file_drag::{FileDrag, lifts};
use std::collections::BTreeMap;

const ROW: Pixels = px(24.9);
const FOLD: Duration = Duration::from_millis(100);
/// Properties the original lists even when no note uses them.
const BUILT_IN: [&str; 3] = ["tags", "aliases", "cssclasses"];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum CountSort {
    #[default]
    Most,
    Least,
    Name,
    ReverseName,
}

impl CountSort {
    fn compare(self, a: (&str, usize), b: (&str, usize)) -> std::cmp::Ordering {
        let by_name = rustdian_core::compare_names(a.0, b.0);
        match self {
            Self::Most => b.1.cmp(&a.1).then(by_name),
            Self::Least => a.1.cmp(&b.1).then(by_name),
            Self::Name => by_name,
            Self::ReverseName => by_name.reverse(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelSort {
    Files(BacklinkSort),
    Tags(CountSort),
    Properties(CountSort),
}

impl PanelSort {
    /// Menu entries of a panel; `None` is a separator.
    fn choices(panel: Panel) -> Vec<Option<(&'static str, Self)>> {
        use CountSort::*;
        let counts = |names: [&'static str; 4], wrap: fn(CountSort) -> Self| {
            let [a, z, most, least] = names;
            vec![
                Some((a, wrap(Name))),
                Some((z, wrap(ReverseName))),
                None,
                Some((most, wrap(Most))),
                Some((least, wrap(Least))),
            ]
        };
        match panel {
            Panel::Tags => counts(
                [
                    "Nombre de etiqueta (A-Z)",
                    "Nombre de etiqueta (Z-A)",
                    "Frecuencia (alta-baja)",
                    "Frecuencia (baja-alta)",
                ],
                Self::Tags,
            ),
            Panel::AllProperties => counts(
                [
                    "Nombre de la propiedad (A-Z)",
                    "Nombre de la propiedad (Z-A)",
                    "Frecuencia (alta a baja)",
                    "Frecuencia (baja a alta)",
                ],
                Self::Properties,
            ),
            _ => BacklinkSort::CHOICES
                .map(|choice| choice.map(|(label, sort)| (label, Self::Files(sort))))
                .to_vec(),
        }
    }
}

/// The rows on screen, from top to bottom.
fn visible_rows(nodes: &[TreeNode], depth: usize, open: &dyn Fn(&str) -> bool, out: &mut Vec<TreeRow>) {
    for node in nodes {
        let fold = (!node.children.is_empty()).then(|| node.key.clone());
        out.push(TreeRow { id: node.id(), depth, fold });
        if open(&node.key) {
            visible_rows(&node.children, depth + 1, open, out);
        }
    }
}

/// A row of the tags or outline tree.
#[derive(Debug, PartialEq)]
struct TreeNode {
    /// Identifies the row while it is folded.
    key: String,
    label: String,
    count: Option<usize>,
    line: usize,
    children: Vec<TreeNode>,
}

impl TreeNode {
    /// Two headings can have the same key.
    fn id(&self) -> String {
        format!("{}#{}", self.key, self.line)
    }
}

fn tag_tree(
    counts: &BTreeMap<&str, usize>,
    nested: bool,
    sort: CountSort,
    filter: &str,
) -> Vec<TreeNode> {
    // Tags ignore case: the first spelling is shown and every use of a child counts for its parents.
    let mut totals: BTreeMap<String, (&str, usize)> = BTreeMap::new();
    let used: HashSet<String> = counts.keys().map(|tag| tag.to_lowercase()).collect();
    for (tag, count) in counts {
        let ends = tag.match_indices('/').map(|(at, _)| at).chain([tag.len()]);
        for end in ends {
            let key = tag[..end].to_lowercase();
            if nested || used.contains(&key) {
                totals.entry(key).or_insert((&tag[..end], 0)).1 += count;
            }
        }
    }
    fn level(
        totals: &BTreeMap<String, (&str, usize)>,
        parent: Option<&str>,
        nested: bool,
        sort: CountSort,
        filter: &str,
    ) -> Vec<TreeNode> {
        let mut nodes: Vec<_> = totals
            .iter()
            .filter(|(key, _)| !nested || key.rsplit_once('/').map(|(up, _)| up) == parent)
            .filter_map(|(key, (tag, count))| {
                let children = if nested {
                    level(totals, Some(key), nested, sort, filter)
                } else {
                    Vec::new()
                };
                (key.contains(filter) || !children.is_empty()).then(|| TreeNode {
                    key: format!("tag:{key}"),
                    label: if nested { tag.rsplit('/').next().unwrap_or(tag) } else { tag }.to_owned(),
                    count: Some(*count),
                    line: 0,
                    children,
                })
            })
            .collect();
        nodes.sort_by(|a, b| {
            sort.compare(
                (&a.label, a.count.unwrap_or_default()),
                (&b.label, b.count.unwrap_or_default()),
            )
        });
        nodes
    }
    level(&totals, None, nested, sort, filter)
}

fn outline_tree(headings: &[OutlineHeading], filter: &str) -> Vec<TreeNode> {
    fn level(rest: &mut &[OutlineHeading], above: u8, path: &str, filter: &str) -> Vec<TreeNode> {
        let mut nodes = Vec::new();
        while let Some((heading, tail)) = rest.split_first().filter(|(next, _)| next.level > above) {
            *rest = tail;
            let key = format!("{path}/{}", heading.text);
            let children = level(rest, heading.level, &key, filter);
            if heading.text.to_lowercase().contains(filter) || !children.is_empty() {
                nodes.push(TreeNode {
                    key,
                    label: heading.text.clone(),
                    count: None,
                    line: heading.line,
                    children,
                });
            }
        }
        nodes
    }
    level(&mut &headings[..], 0, "outline:", filter)
}

fn parent_keys(nodes: &[TreeNode]) -> Vec<String> {
    let mut keys = Vec::new();
    for node in nodes.iter().filter(|node| !node.children.is_empty()) {
        keys.push(node.key.clone());
        keys.extend(parent_keys(&node.children));
    }
    keys
}

/// Shows part of its child's height, for the folding animation.
struct Fold {
    child: AnyElement,
    width: Pixels,
    shown: f32,
}

impl IntoElement for Fold {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Fold {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let space = gpui::size(self.width.into(), gpui::AvailableSpace::MinContent);
        let full = self.child.layout_as_root(space, window, cx);
        let mut style = gpui::Style::default();
        style.flex_shrink = 0.;
        style.size = gpui::size(self.width.into(), (full.height * self.shown).into());
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: gpui::Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.child.prepaint_at(bounds.origin, window, cx)
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: gpui::Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.child.paint(window, cx)
        });
    }
}

pub(super) fn unfolding(child: AnyElement, width: Pixels, open: bool, turn: usize) -> AnyElement {
    let animation = Animation::new(FOLD).with_easing(ease_in_out);
    Fold { child, width, shown: 1. }
        .with_animation(("fold", turn), animation, move |mut fold, delta| {
            fold.shown = if open { delta } else { 1. - delta };
            fold
        })
        .into_any_element()
}

/// The arrow of what folds, on its way while `turn` is known.
pub(super) fn turning_chevron(open: bool, turn: Option<usize>, size: Pixels, color: Hsla) -> AnyElement {
    let icon = |icon| obsidian_icon(icon, size, color);
    match turn {
        Some(turn) => gpui::svg()
            .path(ObsidianIcon::RightTriangleExpanded.path())
            .size(size)
            .text_color(color)
            .with_animation(("chevron", turn), Animation::new(FOLD).with_easing(ease_in_out), move |icon, delta| {
                let closed = if open { 1. - delta } else { delta };
                icon.with_transformation(Transformation::rotate(radians(-std::f32::consts::FRAC_PI_2 * closed)))
            })
            .into_any_element(),
        None if open => icon(ObsidianIcon::RightTriangleExpanded).into_any_element(),
        None => icon(ObsidianIcon::RightTriangleCollapsed).into_any_element(),
    }
}

/// A row of any right sidebar list.
pub(super) fn side_row(
    id: impl Into<ElementId>,
    indent: Pixels,
    theme: &AppTheme,
) -> gpui::Stateful<gpui::Div> {
    side_row_hovered(id, indent, theme.colors.background_modifier_hover, theme)
}

/// A row of a tree. A picked one looks the same under the pointer.
pub(super) fn tree_row(id: String, indent: Pixels, (picked, focused): (bool, bool), theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    let colors = &theme.colors;
    let back = colors.color_accent.opacity(0.15);
    let hover = if picked { back } else { colors.background_modifier_hover };
    side_row_hovered(SharedString::from(id), indent, hover, theme)
        .when(picked, |el| el.bg(back).text_color(colors.text_normal))
        .when(focused, |el| el.child(ring(px(2.), theme.radius.m, colors.background_modifier_border_focus)))
}

fn side_row_hovered(id: impl Into<ElementId>, indent: Pixels, hover: Hsla, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group("side-row")
        .relative()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(ROW)
        .mb(px(2.))
        .pl(indent)
        .pr(px(8.))
        .rounded(theme.radius.m)
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .text_color(theme.colors.text_muted)
        .w_full()
        .cursor_pointer()
        .hover(move |el| el.bg(hover))
}

/// Extra looks of a row while something is dragged.
pub(super) trait Tinted: Sized {
    fn tinted(self, dragged: bool, over: bool, theme: &AppTheme) -> Self;
}

impl Tinted for gpui::Stateful<gpui::Div> {
    // A row has one hover color, so the accent goes on top.
    fn tinted(self, dragged: bool, over: bool, theme: &AppTheme) -> Self {
        let accent = theme.colors.interactive_accent;
        self.when(dragged, |el| el.child(div().absolute().inset_0().rounded(theme.radius.m).bg(accent)))
            .when(over, |el| el.bg(accent.opacity(0.1)))
    }
}

pub(super) fn tree_label(text: impl Into<SharedString>, dragged: bool, over: bool, theme: &AppTheme) -> gpui::Div {
    match (dragged, over) {
        (true, _) => div().relative().min_w_0().truncate().text_color(theme.colors.text_on_accent).child(text.into()),
        (_, true) => div().min_w_0().truncate().text_color(theme.colors.text_accent).child(text.into()),
        _ => row_label(text, theme),
    }
}

/// The text of a `side_row`.
pub(super) fn row_label(text: impl Into<SharedString>, theme: &AppTheme) -> gpui::Div {
    let text = text.into();
    hover_text("side-row", theme.colors.text_normal, || div().truncate().child(text.clone()))
}

/// The number at the right end of a row.
pub(super) fn flair(count: impl ToString, theme: &AppTheme) -> gpui::Div {
    tabular(div())
        .ml_auto()
        .pl(px(4.))
        .text_size(px(12.))
        .line_height(px(12.))
        .text_color(theme.colors.text_faint)
        .child(hover_text("side-row", theme.colors.text_muted, || count.to_string()))
}

pub(super) fn row_icon(icon: ObsidianIcon, size: Pixels, color: Hsla) -> gpui::Div {
    row_icon_box().child(obsidian_icon(icon, size, color.opacity(ICON_OPACITY)))
}

pub(super) fn row_icon_box() -> gpui::Div {
    div()
        .absolute()
        .left(px(4.))
        .top_0()
        .h(ROW)
        .w(px(16.))
        .flex()
        .items_center()
        .justify_center()
}

impl AppShell {
    pub(super) fn is_open(&self, key: &str, by_default: bool) -> bool {
        self.knowledge.toggled.contains(key) != by_default
    }

    pub(in crate::shell) fn toggle_fold(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.knowledge.toggled.remove(&key) {
            self.knowledge.toggled.insert(key.clone());
        }
        self.animate_fold(key, cx);
    }

    pub(super) fn animate_fold(&mut self, key: String, cx: &mut Context<Self>) {
        let turn = self.knowledge.folding.as_ref().map_or(0, |(_, turn)| turn + 1);
        self.knowledge.folding = Some((key, turn));
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(FOLD).await;
            let _ = shell.update(cx, |shell, cx| {
                // Keep the turn: a new fold needs a different animation id.
                if let Some((key, last)) = &mut shell.knowledge.folding
                    && *last == turn
                {
                    key.clear();
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn folding(&self, key: &str) -> Option<usize> {
        let (moving, turn) = self.knowledge.folding.as_ref()?;
        (moving == key).then_some(*turn)
    }

    /// The contents of a foldable row. `width` is only known, and animated, in the sidebar.
    pub(in crate::shell) fn fold(
        &self,
        key: &str,
        by_default: bool,
        width: Option<Pixels>,
        body: impl FnOnce() -> AnyElement,
    ) -> Option<AnyElement> {
        let open = self.is_open(key, by_default);
        match width.zip(self.folding(key)) {
            Some((width, turn)) => Some(unfolding(body(), width, open, turn)),
            None => open.then(body),
        }
    }

    pub(in crate::shell) fn chevron(&self, key: &str, by_default: bool, theme: &AppTheme) -> AnyElement {
        let open = self.is_open(key, by_default);
        turning_chevron(open, self.folding(key), theme.shell.collapse_icon_size, theme.colors.text_faint.opacity(ICON_OPACITY))
    }

    /// "Menciones con enlaces" and the other section headings.
    pub(super) fn section_head(
        &self,
        key: &'static str,
        title: &'static str,
        count: Option<usize>,
        by_default: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.is_open(key, by_default);
        self.with_tooltip(
            key,
            if open { "Clic para colapsar" } else { "Clic para expandir" },
            TooltipPlacement::Left,
            theme,
            side_row(key, px(8.), theme)
                .font_weight(FontWeight::MEDIUM)
                .text_color(if open { theme.colors.text_normal } else { theme.colors.text_faint })
                .on_hover(cx.listener(move |shell, hovered, _, cx| {
                    shell.set_hovered_tooltip(key, *hovered, cx)
                }))
                .on_click(cx.listener(move |shell, _, _, cx| shell.toggle_fold(key.into(), cx)))
                .child(row_label(title, theme))
                .children(count.map(|count| flair(count, theme).font_weight(FontWeight::NORMAL))),
        )
        .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::shell) fn nav_button(
        &self,
        key: &'static str,
        label: &'static str,
        icon: ObsidianIcon,
        active: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, &gpui::ClickEvent, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let active = active || (self.menu_opened_by(key) && !self.of_another_pdf(key));
        let accent = active && matches!(key, "search-options" | "pdf-side" | "pdf-find-settings");
        let hover = if accent { theme.colors.interactive_accent.opacity(0.1) } else { theme.colors.background_modifier_hover };
        self.with_tooltip(
            key,
            label,
            if key.starts_with("pdf-") { TooltipPlacement::BottomNear } else { TooltipPlacement::Bottom },
            theme,
            div()
                .id(key)
                .group(ICON_GROUP)
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(24.))
                .rounded(px(4.))
                .cursor_pointer()
                .when(active, |el| el.bg(hover))
                .hover(move |el| el.bg(hover))
                .on_hover(cx.listener(move |shell, hovered, _, cx| {
                    shell.set_hovered_tooltip(key, *hovered, cx)
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |shell, event, window, cx| {
                    shell.hovered_tooltip = None;
                    run(shell, event, window, cx);
                }))
                .child(obsidian_icon(
                    icon,
                    px(16.),
                    match (active, key) {
                        // The only ones of these buttons that the original paints with the accent.
                        (true, "search-options" | "pdf-side" | "pdf-find-settings") => theme.colors.text_accent,
                        (true, _) => theme.colors.icon_color_focused,
                        _ => theme.colors.icon_color,
                    },
                )),
        )
        .into_any_element()
    }

    pub(super) fn sort_button(
        &self,
        key: &'static str,
        panel: Panel,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.nav_button(key, "Cambiar el orden", ObsidianIcon::SortAsc, false, theme, cx, move |shell, event, _, cx| {
            shell.knowledge.sort_menu = Some((panel, event.position()));
            cx.notify();
        })
    }

    pub(super) fn filter_button(
        &self,
        key: &'static str,
        which: impl Into<search_panel::SearchBox>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let which = which.into();
        let active = self.knowledge.filters.contains_key(&which);
        self.nav_button(key, "Mostrar filtro de búsqueda", ObsidianIcon::Search, active, theme, cx, move |shell, _, window, cx| {
            window.focus(&shell.focus_handle);
            shell.finish_property_edit(cx);
            shell.knowledge.filter_focused = match shell.knowledge.filters.remove(&which) {
                Some(_) => None,
                None => {
                    shell.knowledge.filters.insert(which, Default::default());
                    Some(which)
                }
            };
            cx.notify();
        })
    }

    /// Lowercase filter text of a panel, empty when the filter is hidden.
    pub(super) fn panel_filter(&self, which: impl Into<search_panel::SearchBox>) -> String {
        self.knowledge.filters.get(&which.into()).map(|field| field.text().to_lowercase()).unwrap_or_default()
    }

    /// The row of buttons above a panel, with its filter field.
    pub(super) fn nav_header(
        &self,
        which: impl Into<search_panel::SearchBox>,
        buttons: Vec<AnyElement>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let which = which.into();
        let field = self.knowledge.filters.contains_key(&which).then(|| {
            self.render_search_box(which, None, theme, cx).my(px(4.))
        });
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .p(px(8.))
            .child(div().flex().justify_center().gap(px(2.)).children(buttons))
            .children(field)
            .into_any_element()
    }

    pub(in crate::shell) fn render_side_panel(
        &self,
        panel: Panel,
        above: Option<AnyElement>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scroll = self.tree_scroll(panel, cx);
        let tree = matches!(panel, Panel::Outline | Panel::Tags | Panel::AllProperties);
        let bar = if scroll.max_offset().height > px(0.) { 12. } else { 0. };
        let width = px(self.panel_width(panel) - 24. - bar);
        let path = self.panel_path(panel);
        let (header, top, body) = self.panel_parts(panel, self.panel_tab(panel), path.as_deref(), Some(width), width, theme, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when(panel == Panel::Outline, |el| {
                el.on_drag_move(cx.listener(move |shell, event, _, cx| shell.dragged_over_tree(panel, event, cx)))
                    .on_drop(cx.listener(move |shell, _: &FileDrag, _, cx| shell.drop_on_tree(panel, cx)))
            })
            .children(header)
            .children(above)
            .child(
                div()
                    .id(("side-pane", panel as usize))
                    .flex_1()
                    .min_h_0()
                    .px(px(12.))
                    .pt(px(top))
                    .pb(px(32.))
                    .when(tree, |el| el.on_click(cx.listener(move |shell, _, _, cx| shell.tree_empty_pressed(panel, cx))))
                    .child(div().relative().child(body).children(self.tree_drop_line(panel, theme, cx)))
                    .scrollable(&scroll, theme),
            )
            .into_any_element()
    }

    /// The buttons of a panel, the space over its contents and the contents. Without a fixed width it fills a tab; `seen` is what it had.
    pub(super) fn panel_parts(
        &self,
        panel: Panel,
        note: Option<&TabItem>,
        path: Option<&Path>,
        width: Option<Pixels>,
        seen: Pixels,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, f32, AnyElement) {
        match panel {
            Panel::Backlinks | Panel::OutgoingLinks => {
                let Some(path) = path else {
                    return (None, 0., div().into_any_element());
                };
                if panel == Panel::OutgoingLinks {
                    let links = match note.filter(|tab| tab.file_path.as_deref() == Some(path)) {
                        // Only notes have links here.
                        _ if !is_markdown_file(path) => Vec::new(),
                        Some(tab) => tab.editor.wikilinks.clone(),
                        None => rustdian_core::knowledge::parse_internal_links(self.knowledge.index.note_text(path).unwrap_or_default()),
                    };
                    (None, 12., self.render_outgoing(&links, path, width, theme, cx))
                } else {
                    let body = self.render_backlinks(path, width, theme, cx);
                    (Some(self.backlinks_header(theme, cx)), 4., body)
                }
            }
            Panel::Tags => {
                let nested = !self.knowledge.flat_tags;
                let tree = self.tag_tree();
                let mut buttons = vec![
                    self.sort_button("nav-tags-sort", panel, theme, cx),
                    self.nav_button("nav-tags-nested", "Mostrar etiquetas anidadas", ObsidianIcon::FolderTree, nested, theme, cx, |shell, _, _, cx| {
                        shell.knowledge.flat_tags = !shell.knowledge.flat_tags;
                        cx.notify();
                    }),
                ];
                buttons.push(self.fold_all_button("nav-tags-fold", &tree, true, theme, cx, Self::tag_tree));
                buttons.push(self.filter_button("nav-tags-filter", panel, theme, cx));
                let body = self.render_tree(&tree, 0, None, width, theme, cx);
                (Some(self.nav_header(panel, buttons, theme, cx)), 12., body)
            }
            Panel::AllProperties => {
                let buttons = vec![
                    self.sort_button("nav-props-sort", panel, theme, cx),
                    self.filter_button("nav-props-filter", panel, theme, cx),
                ];
                let body = self.render_all_properties(theme, cx);
                (Some(self.nav_header(panel, buttons, theme, cx)), 4., body)
            }
            Panel::Outline => {
                let tree = self.outline_of(note);
                let follow = self.knowledge.outline_follow;
                let mut buttons = vec![
                    self.filter_button("nav-outline-filter", panel, theme, cx),
                    self.nav_button("nav-outline-follow", "Autodesplazar a la sección actual", ObsidianIcon::GalleryVertical, follow, theme, cx, |shell, _, _, cx| {
                        shell.knowledge.outline_follow = !shell.knowledge.outline_follow;
                        cx.notify();
                    }),
                ];
                buttons.push(self.fold_all_button("nav-outline-fold", &tree, false, theme, cx, Self::outline_tree));
                // The caret of a note just opened is in the hidden frontmatter: count it as the body.
                let caret = note.map(|tab| {
                    let body = self.properties_line_count(tab);
                    tab.editor.doc.cursor_line_col().line.max(body)
                });
                let active = note.zip(caret).and_then(|(tab, caret)| {
                    tab.editor.syntax.headings.iter().rev().find(|heading| heading.line <= caret)
                }).map(|heading| heading.line);
                if follow && width.is_some() && self.knowledge.outline_active.replace(active) != active {
                    self.scroll_outline_to(&tree, active);
                }
                let no_headings = note.is_none_or(|tab| tab.editor.syntax.headings.is_empty());
                let body = if no_headings {
                    empty_panel("No se encontraron encabezados.", theme).into_any_element()
                } else {
                    self.render_tree(&tree, 0, active, width, theme, cx)
                };
                (Some(self.nav_header(panel, buttons, theme, cx)), 4., body)
            }
            // These are drawn by themselves.
            Panel::Files | Panel::Search | Panel::Bookmarks => (None, 0., div().into_any_element()),
            Panel::Footnotes => (None, 12., self.render_footnotes(note, theme, cx)),
            Panel::FileProperties => (
                None,
                12.,
                match note {
                    Some(tab) if tab.kind != TabKind::MarkdownFile => empty_panel("No se han encontrado propiedades.", theme).into_any_element(),
                    note => note.and_then(|tab| self.render_properties(tab, true, seen, theme, cx)).unwrap_or_else(|| div().into_any_element()),
                },
            ),
        }
    }

    fn tag_tree(&self) -> Vec<TreeNode> {
        let filter = self.panel_filter(Panel::Tags);
        let state = &self.knowledge;
        tag_tree(&state.index.tag_counts(), !state.flat_tags, state.tag_sort, &filter)
    }

    /// The rows of the tags or of the outline.
    pub(super) fn node_rows(&self, panel: Panel) -> Vec<TreeRow> {
        let tree = if panel == Panel::Tags { self.tag_tree() } else { self.outline_tree() };
        let mut rows = Vec::new();
        visible_rows(&tree, 0, &|key| self.is_open(key, true), &mut rows);
        rows
    }

    fn carry_heading(&mut self, row: String, line: usize, path: &Path, label: &str) -> SharedString {
        if let Some(file) = self.vault_path(path) {
            let item = Bookmark { subpath: Some(format!("#{}", suggest::heading_target(label))), ..Bookmark::file(file) };
            self.explorer.dragged = vec![path.to_path_buf()];
            self.knowledge.carried = Some(Carried { items: vec![item], heading: Some((row, line)), ..Carried::default() });
        }
        label.to_owned().into()
    }

    fn outline_tree(&self) -> Vec<TreeNode> {
        self.outline_of(self.panel_tab(Panel::Outline))
    }

    /// The tab whose outline is in use.
    pub(in crate::shell) fn outline_note(&self) -> Option<usize> {
        self.panel_tab(Panel::Outline).map(|tab| tab.id)
    }

    fn outline_of(&self, note: Option<&TabItem>) -> Vec<TreeNode> {
        let filter = self.panel_filter(Panel::Outline);
        note.map(|tab| outline_tree(&tab.editor.syntax.headings, &filter))
            .unwrap_or_default()
    }

    fn scroll_outline_to(&self, tree: &[TreeNode], line: Option<usize>) {
        fn visible<'a>(shell: &AppShell, nodes: &'a [TreeNode], rows: &mut Vec<&'a TreeNode>) {
            for node in nodes {
                rows.push(node);
                if shell.is_open(&node.key, true) {
                    visible(shell, &node.children, rows);
                }
            }
        }
        let mut rows = Vec::new();
        visible(self, tree, &mut rows);
        let Some(row) = rows.iter().position(|node| Some(node.line) == line) else {
            return;
        };
        let scroll = &self.knowledge.outline_scroll;
        let (top, view) = (px(26.9) * row as f32, scroll.bounds().size.height);
        let y = -scroll.offset().y;
        if top < y || top + ROW > y + view {
            let limit = scroll.max_offset().height;
            scroll.set_offset(point(px(0.), -(top - view / 2.).clamp(px(0.), limit.max(px(0.)))));
        }
    }

    fn fold_all_button(
        &self,
        key: &'static str,
        tree: &[TreeNode],
        fixed_label: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
        rebuild: fn(&Self) -> Vec<TreeNode>,
    ) -> AnyElement {
        let parents = parent_keys(tree);
        let any_open = parents.is_empty() || parents.iter().any(|key| self.is_open(key, true));
        // The tags button of the original toggles without ever changing its label.
        let (label, icon) = if any_open && !fixed_label {
            ("Colapsar todo", ObsidianIcon::ChevronsDownUp)
        } else {
            ("Expandir todo", ObsidianIcon::ChevronsUpDown)
        };
        self.nav_button(key, label, icon, false, theme, cx, move |shell, _, _, cx| {
            for key in parent_keys(&rebuild(shell)) {
                if any_open {
                    shell.knowledge.toggled.insert(key);
                } else {
                    shell.knowledge.toggled.remove(&key);
                }
            }
            cx.notify();
        })
    }

    fn render_tree(
        &self,
        nodes: &[TreeNode],
        depth: usize,
        active: Option<usize>,
        width: Option<Pixels>,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let indent = px(17. * depth as f32);
        let mut list = div().flex().flex_col().map(|el| match width {
            Some(width) => el.w(width),
            None => el.w_full(),
        });
        let outlined = self.panel_tab(Panel::Outline).and_then(|tab| tab.file_path.clone());
        for node in nodes {
            let id = node.id();
            let line = node.count.is_none().then_some(node.line);
            let panel = if line.is_some() { Panel::Outline } else { Panel::Tags };
            let children = (!node.children.is_empty())
                .then(|| {
                    self.fold(&node.key, true, width, || {
                        div()
                            .relative()
                            .child(self.render_tree(&node.children, depth + 1, active, width, theme, cx))
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(indent + px(12.))
                                    .w(px(1.))
                                    .bg(theme.colors.indentation_guide_color),
                            )
                            .into_any_element()
                    })
                })
                .flatten();
            let (dragged, over) = if width.is_some() { self.tree_dragged(panel, &id, cx) } else { (false, false) };
            let is_active = line.is_some() && line == active;
            let carried = line.zip(outlined.clone()).map(|(line, path)| (id.clone(), line, path, node.label.clone()));
            // The rows of an outline in a tab do not take the keyboard.
            let look = if width.is_some() { self.tree_look(panel, &id) } else { (false, false) };
            let row = tree_row(id.clone(), px(24.) + indent, look, theme)
            .children(line.zip(outlined.clone()).map(|(_, path)| {
                let heading = format!("#{}", suggest::heading_target(&node.label));
                preview_spot(LinkFrom::Outline, Goal::Link(Some(path), heading), cx)
            }))
            .tinted(dragged, over, theme)
            .when(is_active && !look.0 && !dragged && !over, |el| {
                el.bg(theme.colors.background_modifier_hover).text_color(theme.colors.text_normal)
            })
            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                match line {
                    Some(line) => shell.jump_to_outline_line(line, cx),
                    None => shell.search_tag(&id, event.modifiers().secondary(), cx),
                }
            }))
            .when(!node.children.is_empty(), |el| {
                let key = node.key.clone();
                el.child(
                    div()
                        .id("fold")
                        .absolute()
                        .left(indent + px(4.))
                        .top_0()
                        .bottom_0()
                        .w(px(16.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.chevron(&node.key, true, theme))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            cx.stop_propagation();
                            shell.toggle_fold(key.clone(), cx);
                        })),
                )
            })
            .child(tree_label(node.label.clone(), dragged, over, theme))
            .children(node.count.map(|count| flair(count, theme)));
            let row = match carried {
                Some((row_id, line, path, label)) => lifts(row, ObsidianIcon::HeadingGlyph, cx, move |shell| shell.carry_heading(row_id.clone(), line, &path, &label)),
                None => row,
            };
            list = list.child(row).children(children);
        }
        list.into_any_element()
    }

    /// Each property with its uses, its type and the one it would have by itself.
    pub(super) fn vault_properties(&self) -> Vec<(String, usize, PropertyKind, PropertyKind)> {
        let filter = self.panel_filter(Panel::AllProperties);
        let mut names: BTreeMap<String, (String, usize, PropertyKind, PropertyKind)> = BTreeMap::new();
        // An empty value says nothing about the type: any other one goes first.
        for empty in [false, true] {
            for property in self.knowledge.index.properties().filter(|property| property.value.is_null() == empty) {
                names
                    .entry(property.key.to_lowercase())
                    .or_insert_with(|| (property.key.clone(), 0, self.vault_kind(property), PropertyKind::of(&property.value)))
                    .1 += 1;
            }
        }
        for (name, kind) in &self.knowledge.property_types {
            names.entry(name.to_lowercase()).or_insert((name.clone(), 0, *kind, *kind));
        }
        for name in BUILT_IN {
            let kind = if name == "tags" { PropertyKind::Tags } else { PropertyKind::List };
            names.entry(name.into()).or_insert((name.into(), 0, kind, kind));
        }
        let mut names: Vec<_> = names
            .into_iter()
            .filter(|(key, _)| key.contains(&filter))
            .map(|(_, value)| value)
            .collect();
        let sort = self.knowledge.property_sort;
        names.sort_by(|a, b| sort.compare((&a.0, a.1), (&b.0, b.1)));
        names
    }

    fn render_all_properties(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let menu = self.popup_menu.is_some();
        div()
            .flex()
            .flex_col()
            .children(self.vault_properties().into_iter().map(|(name, count, kind, automatic)| {
                let icon = if name == "aliases" { ObsidianIcon::Forward } else { kind.icon() };
                let look = self.tree_look(Panel::AllProperties, &name);
                let pressed = name.clone();
                tree_row(format!("property:{name}"), px(24.), look, theme)
                    .child(row_icon(icon, px(14.), theme.colors.text_muted))
                    .map(|el| match self.property_rename_field(&name, theme, cx) {
                        Some(field) => el
                            .bg(theme.colors.background_modifier_hover)
                            .child(ring(px(2.), theme.radius.m, theme.colors.interactive_accent))
                            .on_mouse_down_out(cx.listener(|shell, _, _, cx| shell.commit_property_rename(cx)))
                            .child(field),
                        None => el
                            .when(menu && self.knowledge.property_focus.as_ref() == Some(&name), |el| {
                                el.when(!look.0, |el| el.bg(theme.colors.background_modifier_hover))
                                    .child(ring(px(2.), theme.radius.m, theme.colors.background_modifier_border_focus))
                            })
                            .child(row_label(name.clone(), theme))
                            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                                cx.stop_propagation();
                                let mods = event.modifiers();
                                if !shell.tree_row_pressed(Panel::AllProperties, &pressed, false, mods, cx) {
                                    shell.search_term(format!("[\"{pressed}\"]"), mods.secondary(), cx);
                                }
                            })),
                    })
                    .child(flair(count, theme))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            shell.show_vault_property_menu(name.clone(), automatic, event.position, cx);
                        }),
                    )
            }))
            .into_any_element()
    }

    pub(in crate::shell) fn render_panel_sort_menu(
        &self,
        theme: &AppTheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (panel, position) = self.knowledge.sort_menu?;
        let state = &self.knowledge;
        let current = [
            PanelSort::Files(state.sort),
            PanelSort::Tags(state.tag_sort),
            PanelSort::Properties(state.property_sort),
        ];
        let hover = theme.colors.background_modifier_hover;
        let menu = div()
            .id("panel-sort-menu")
            .occlude()
            .p(px(6.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(theme.colors.background_modifier_border_hover)
            .bg(theme.colors.background_secondary)
            .shadow(theme.shadow_s())
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .text_color(theme.colors.text_normal)
            .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                shell.knowledge.sort_menu = None;
                cx.notify();
            }))
            .children(PanelSort::choices(panel).into_iter().map(|choice| match choice {
                None => div()
                    .h(px(1.))
                    .mx(px(-6.))
                    .my(px(6.))
                    .bg(theme.colors.background_modifier_border)
                    .into_any_element(),
                Some((label, sort)) => div()
                    .id(label)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(ROW)
                    .px(px(8.))
                    .rounded(px(4.))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(move |el| el.bg(hover))
                    .child(div().flex_1().child(label))
                    .when(current.contains(&sort), |el| {
                        el.child(obsidian_icon(ObsidianIcon::Check, px(16.), theme.colors.text_muted))
                    })
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        let state = &mut shell.knowledge;
                        match sort {
                            PanelSort::Files(sort) => state.sort = sort,
                            PanelSort::Tags(sort) => state.tag_sort = sort,
                            PanelSort::Properties(sort) => state.property_sort = sort,
                        }
                        state.sort_menu = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            }));
        // Like the original, a menu that does not fit opens towards the left of the click.
        let fits = position.x + px(230.) < window.viewport_size().width;
        let (corner, x) = if fits { (gpui::Corner::TopLeft, 2.) } else { (gpui::Corner::TopRight, -2.) };
        Some(
            deferred(
                anchored()
                    .anchor(corner)
                    .position(position + point(px(x), px(2.)))
                    .snap_to_window()
                    .child(menu),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

/// A line around a `relative` element that takes no room, like a CSS shadow with only spread.
/// The round cross inside a search field.
pub(crate) fn clear_button(id: &'static str, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    round_clear_button(id, 13., 11., theme)
}

pub(crate) fn round_clear_button(id: &'static str, size: f32, icon: f32, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .right(px(9.5))
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(theme.colors.text_muted)
        .cursor_pointer()
        .child(obsidian_icon(ObsidianIcon::XBold, px(icon), theme.colors.background_primary))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// `.pane-empty`
pub(super) fn empty_panel(text: &'static str, theme: &AppTheme) -> gpui::Div {
    div()
        .my(px(8.))
        .px(px(16.))
        .py(px(24.))
        .text_center()
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .text_color(theme.colors.text_faint)
        .child(text)
}

pub(crate) fn ring(width: Pixels, radius: Pixels, color: Hsla) -> gpui::Div {
    div()
        .absolute()
        .top(-width)
        .bottom(-width)
        .left(-width)
        .right(-width)
        .rounded(radius + width)
        .border(width)
        .border_color(color)
}

/// Breaks lines only at spaces, as the original does; GPUI also breaks around punctuation.
/// Each break replaces one space, so byte ranges into the text stay valid.
pub(super) fn wrap_words(text: &str, width: Pixels, size: Pixels, theme: &AppTheme, cx: &App) -> String {
    let system = cx.text_system();
    let font = system.resolve_font(&gpui::font(theme.typography.font_interface.clone()));
    let measure = |text: &str| -> Pixels {
        text.chars()
            .filter_map(|ch| system.advance(font, size, ch).ok())
            .fold(px(0.), |total, advance| total + advance.width)
    };
    // shortcut: our Inter runs 0.8 % narrower than the original's text, drop this if that is fixed.
    let width = width * 0.992;
    let mut wrapped = String::with_capacity(text.len());
    for (row, line) in text.split('\n').enumerate() {
        if row > 0 {
            wrapped.push('\n');
        }
        let (mut used, space) = (px(0.), measure(" "));
        for (at, word) in line.split(' ').enumerate() {
            let word_width = measure(word);
            if at > 0 {
                let fits = used + space + word_width <= width || word.is_empty();
                wrapped.push(if fits { ' ' } else { '\n' });
                used = if fits { used + space } else { px(0.) };
            }
            wrapped.push_str(word);
            used += word_width;
        }
    }
    wrapped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(nodes: &[TreeNode], depth: usize) -> Vec<String> {
        nodes
            .iter()
            .flat_map(|node| {
                let count = node.count.map(|count| count.to_string()).unwrap_or_default();
                let mut rows = vec![format!("{}{}{count}", "-".repeat(depth), node.label)];
                rows.extend(flat(&node.children, depth + 1));
                rows
            })
            .collect()
    }

    #[test]
    fn tags_nest_and_sort_like_the_original() {
        let counts = BTreeMap::from([
            ("rep", 2), ("rep/hija", 1), ("Demo", 1), ("demo", 1), ("etiqueta", 1),
            ("proyecto", 1), ("proyecto/activo", 1), ("solo/rama", 1),
        ]);
        let show = |nested, sort, filter| flat(&tag_tree(&counts, nested, sort, filter), 0).join(" ");
        assert_eq!(
            show(true, CountSort::Most, ""),
            "rep3 -hija1 Demo2 proyecto2 -activo1 etiqueta1 solo1 -rama1"
        );
        assert_eq!(
            show(false, CountSort::Most, ""),
            "rep3 Demo2 proyecto2 etiqueta1 proyecto/activo1 rep/hija1 solo/rama1"
        );
        assert_eq!(show(true, CountSort::ReverseName, "act"), "proyecto2 -activo1");
        assert_eq!(show(false, CountSort::Name, "act"), "proyecto/activo1");
    }

    #[test]
    fn outline_nests_by_level_and_keeps_parents_of_matches() {
        let headings: Vec<_> = [(1, "Beta"), (2, "Detalle"), (4, "Hondo"), (2, "Final"), (1, "Otra")]
            .into_iter()
            .enumerate()
            .map(|(line, (level, text))| OutlineHeading { level, text: text.into(), line })
            .collect();
        let show = |filter| flat(&outline_tree(&headings, filter), 0).join(" ");
        assert_eq!(show(""), "Beta -Detalle --Hondo -Final Otra");
        assert_eq!(show("hondo"), "Beta -Detalle --Hondo");
        assert_eq!(show("nada"), "");
    }
}
