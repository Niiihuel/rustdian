//! File Explorer de `rustdian` (Fase 2).
//!
//! Implementación fiel a `docs/specs/fase-2-file-explorer.md`:
//! - `.nav-header` + `.nav-buttons-container` (Nueva nota, Nueva carpeta, Ordenar, Revelar, Colapsar/Expandir todo).
//! - `.nav-files-container` con árbol recursivo, guías verticales de indentación (`1px`), flechas `right-triangle` (`10px`).
//! - Renombrado inline con teclado (`Enter` confirma, `Escape` cancela, `F2` activa).
//! - Menú contextual por clic derecho para archivos y carpetas.
//! - Modal de confirmación antes de mover a la papelera del sistema.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled,
    Window, div, ease_in_out, prelude::FluentBuilder, px,
};
use rustdian_core::{FileTreeNode, SortOrder, is_markdown_file};

use crate::shell::page_preview::{Goal, LinkFrom, preview_spot};
use crate::file_drag::{DropPlace, FileDrag, drop_place, draggable};
use rustdian_theme::{ICON_GROUP, ICON_OPACITY, Scrollable, scroll_handle, ObsidianIcon, obsidian_icon};

use crate::shell::explorer_pick::{FLASH, Picks};
use crate::shell::name_edit::{NameEdit, NamePlace};
use crate::shell::{hover_text, ring};
use crate::{
    shell::AppShell,
    theme::AppTheme,
    tooltip::{TooltipPlacement, render_anchored_tooltip},
};

/// The field of the name being edited and what is wrong with it.
type NameField = (AnyElement, Option<AnyElement>);

/// Estado completo del Explorador de archivos en la sidebar izquierda.
#[derive(Debug, Clone)]
pub struct FileExplorerState {
    pub vault_root: Option<PathBuf>,
    pub tree: Vec<FileTreeNode>,
    pub expanded_folders: HashSet<PathBuf>,
    pub selected_path: Option<PathBuf>,
    pub sort_order: SortOrder,
    pub picks: Picks,
    pub dragged: Vec<PathBuf>,
    pub drop_place: Option<DropPlace>,
    /// The pane with the dragged file over it.
    pub over_pane: Option<usize>,
    /// The closed folder waiting to open under the pointer.
    pub opening: Option<PathBuf>,
    /// The row under the pointer, and the one whose tooltip shows.
    pub under_pointer: Option<PathBuf>,
    pub tip: Option<PathBuf>,
    pub tip_left: Option<std::time::Instant>,
    pub renaming: Option<NameEdit>,
    /// The file or folder whose menu is open.
    pub context_menu: Option<PathBuf>,
    pub status_notice: Option<String>,
}

impl FileExplorerState {
    pub fn new(sort_order: SortOrder) -> Self {
        Self {
            vault_root: None,
            tree: Vec::new(),
            expanded_folders: HashSet::new(),
            selected_path: None,
            sort_order,
            picks: Picks::default(),
            dragged: Vec::new(),
            drop_place: None,
            over_pane: None,
            opening: None,
            under_pointer: None,
            tip: None,
            tip_left: None,
            renaming: None,
            context_menu: None,
            status_notice: None,
        }
    }

    /// Devuelve `true` si hay al menos una carpeta expandida actualmente.
    pub fn any_folder_expanded(&self) -> bool {
        let mut all_folders = Vec::new();
        FileTreeNode::collect_folder_paths(&self.tree, &mut all_folders);
        all_folders.iter().any(|p| self.expanded_folders.contains(p))
    }

    /// Expande todas las carpetas ancestras de `file_path` dentro del vault.
    pub fn expand_ancestors_of(&mut self, file_path: &Path) {
        let Some(root) = self.vault_root.as_deref() else {
            return;
        };
        let mut cur = file_path.parent();
        while let Some(dir) = cur {
            if dir == root || !dir.starts_with(root) {
                break;
            }
            self.expanded_folders.insert(dir.to_path_buf());
            cur = dir.parent();
        }
    }

    /// The rows in view, from the top.
    pub fn rows(&self) -> Vec<PathBuf> {
        fn add(nodes: &[FileTreeNode], open: &HashSet<PathBuf>, rows: &mut Vec<PathBuf>) {
            for node in nodes {
                rows.push(node.path().to_path_buf());
                if let FileTreeNode::Folder { path, children, .. } = node
                    && open.contains(path)
                {
                    add(children, open, rows);
                }
            }
        }
        let mut rows = Vec::new();
        add(&self.tree, &self.expanded_folders, &mut rows);
        rows
    }

    /// Opens the folders of `path` and scrolls just enough to see its row.
    pub fn show(&mut self, path: PathBuf, cx: &mut gpui::App) {
        self.expand_ancestors_of(&path);
        self.scroll_to(&path, 4., cx);
        self.selected_path = Some(path);
    }

    /// Scrolls just enough to see a row and this much around it.
    pub fn scroll_to(&self, path: &Path, around: f32, cx: &mut gpui::App) {
        let Some(row) = self.rows().iter().position(|row| row == path) else { return };
        let list = scroll_handle("files", cx);
        let (top, view) = (px(4. + 26.9 * row as f32), list.bounds().size.height);
        let (above, below) = (top - px(around), top + px(26.9 + around));
        let scrolled = -list.offset().y;
        let next = if above < scrolled { above.max(px(0.)) } else { scrolled.max(below - view) };
        if view > px(0.) {
            list.set_offset(gpui::point(px(0.), -next));
        }
    }

    /// Determina el directorio destino para crear una nota o carpeta desde la barra superior.
    pub fn target_parent_dir(&self) -> Option<PathBuf> {
        let root = self.vault_root.as_ref()?;
        if let Some(selected) = self.selected_path.as_ref() {
            if selected.is_dir() && selected.starts_with(root) {
                return Some(selected.clone());
            }
            if let Some(parent) = selected.parent() {
                if parent.is_dir() && parent.starts_with(root) {
                    return Some(parent.to_path_buf());
                }
            }
        }
        Some(root.clone())
    }

    /// Actualiza claves de `expanded_folders` y `selected_path` tras renombrar una ruta.
    pub fn remap_paths_after_rename(&mut self, old_path: &Path, new_path: &Path) {
        let updated_expanded: HashSet<PathBuf> = self
            .expanded_folders
            .iter()
            .map(|p| {
                if p == old_path {
                    new_path.to_path_buf()
                } else if let Ok(suffix) = p.strip_prefix(old_path) {
                    new_path.join(suffix)
                } else {
                    p.clone()
                }
            })
            .collect();
        self.expanded_folders = updated_expanded;
        self.picks.renamed(old_path, new_path);

        if let Some(sel) = self.selected_path.as_ref() {
            if sel == old_path {
                self.selected_path = Some(new_path.to_path_buf());
            } else if let Ok(suffix) = sel.strip_prefix(old_path) {
                self.selected_path = Some(new_path.join(suffix));
            }
        }
    }
}

/// Renderiza el cuerpo completo del Explorador de archivos dentro de la sidebar izquierda.
pub fn render_file_explorer(
    state: &FileExplorerState,
    active_file_path: Option<&Path>,
    // The row with the keyboard.
    focus: Option<&Path>,
    mut rename_field: Option<AnyElement>,
    hovered_tooltip: Option<&'static str>,
    has_other_menu_open: bool,
    auto_reveal: bool,
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
) -> impl IntoElement {
    let hover_bg = theme.colors.background_modifier_hover;
    let any_expanded = state.any_folder_expanded();
    let collapse_icon = if any_expanded {
        ObsidianIcon::ChevronsDownUp
    } else {
        ObsidianIcon::ChevronsUpDown
    };
    let collapse_tooltip = if any_expanded {
        "Colapsar todo"
    } else {
        "Expandir todo"
    };

    let suppress_tooltips = has_other_menu_open || state.context_menu.is_some();

    let mut row_counter = 0usize;
    let tree_elements = render_tree_level(
        &state.tree,
        state,
        active_file_path,
        focus,
        &mut rename_field,
        theme,
        cx,
        &mut row_counter,
        0.,
    );

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .w_full()
        // 1. `.nav-header` (`padding: 8px`) -> `.nav-buttons-container` (`gap: 2px`, centered)
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w_full()
                .p(theme.spacing.size_4_2)
                .gap(theme.spacing.size_2_1)
                // Botón 1: Nueva nota
                .child(nav_header_button(
                    "nav-btn-new-note",
                    "tip-nav-new-note",
                    "Nueva nota",
                    ObsidianIcon::Edit,
                    false,
                    hovered_tooltip,
                    suppress_tooltips,
                    theme,
                    hover_bg,
                    cx,
                    cx.listener(|this, _event, _window, cx| {
                        this.explorer_create_note(None, cx);
                    }),
                ))
                // Botón 2: Nueva carpeta
                .child(nav_header_button(
                    "nav-btn-new-folder",
                    "tip-nav-new-folder",
                    "Nueva carpeta",
                    ObsidianIcon::FolderPlus,
                    false,
                    hovered_tooltip,
                    suppress_tooltips,
                    theme,
                    hover_bg,
                    cx,
                    cx.listener(|this, _event, _window, cx| {
                        this.explorer_create_folder(None, cx);
                    }),
                ))
                // Botón 3: Cambiar orden de clasificación (con menú flotante `.menu`)
                .child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .child(nav_header_button(
                            "nav-btn-sort",
                            "tip-nav-sort",
                            "Cambiar el orden",
                            ObsidianIcon::SortAsc,
                            false,
                            hovered_tooltip,
                            suppress_tooltips,
                            theme,
                            hover_bg,
                            cx,
                            cx.listener(|this, _event, window: &mut Window, cx| {
                                cx.stop_propagation();
                                this.show_sort_menu(window.mouse_position(), cx);
                            }),
                        )),
                )
                // Botón 4: Mostrar archivo activo
                .child(nav_header_button(
                    "nav-btn-reveal",
                    "tip-nav-reveal",
                    "Mostrar automáticamente el archivo actual",
                    ObsidianIcon::GalleryVertical,
                    auto_reveal,
                    hovered_tooltip,
                    suppress_tooltips,
                    theme,
                    hover_bg,
                    cx,
                    cx.listener(|this, _event, _window, cx| {
                        this.toggle_auto_reveal(cx);
                    }),
                ))
                // Botón 5: Colapsar / Expandir todo
                .child(nav_header_button(
                    "nav-btn-collapse-all",
                    "tip-nav-collapse",
                    collapse_tooltip,
                    collapse_icon,
                    false,
                    hovered_tooltip,
                    suppress_tooltips,
                    theme,
                    hover_bg,
                    cx,
                    cx.listener(|this, _event, _window, cx| {
                        this.explorer_toggle_collapse_all(cx);
                    }),
                )),
        )
        // 2. `.nav-files-container` (`padding: 4px 12px 24px 12px`, scroll vertical)
        .child(
            div()
                .id("nav-files-container")
                .map(|el| match &state.vault_root {
                    Some(root) => drop_place(el, DropPlace::Folder(root.clone()), true, cx),
                    None => el,
                })
                .on_click(cx.listener(|this, _, _, cx| this.explorer_empty_pressed(cx)))
                .on_drop(cx.listener(|this, _: &FileDrag, window, cx| this.drop_files(window, cx)))
                .on_drop(cx.listener(|this, files: &gpui::ExternalPaths, _, cx| {
                    if let Some(DropPlace::Folder(folder)) = this.explorer.drop_place.take() {
                        let _ = this.import_files(files.paths(), &folder, cx);
                    }
                }))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .w_full()
                .pt(theme.spacing.size_4_1)
                .px(theme.spacing.size_4_3)
                .pb(theme.spacing.size_4_6)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event, _window, cx| {
                        this.explorer.context_menu = None;
                        cx.notify();
                    }),
                )
                .when(state.vault_root.is_none(), |el| {
                    el.child(render_no_vault_empty_state(theme, cx))
                })
                .when(state.vault_root.is_some() && state.tree.is_empty(), |el| {
                    el.child(render_empty_vault_state(theme, cx))
                })
                .when(!tree_elements.is_empty(), |el| el.children(tree_elements))
                .scrollable(&scroll_handle("files", cx), theme),
        )
}

#[allow(clippy::too_many_arguments)]
fn nav_header_button(
    id: &'static str,
    tip_key: &'static str,
    tooltip: &'static str,
    icon: ObsidianIcon,
    is_active: bool,
    hovered_tooltip: Option<&'static str>,
    suppress_tooltips: bool,
    theme: &AppTheme,
    hover_bg: Hsla,
    cx: &mut Context<AppShell>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let show_tip = !suppress_tooltips && hovered_tooltip == Some(tip_key);
    div()
        .relative()
        .flex_shrink_0()
        .child(
            div()
                .id(id)
                .group(ICON_GROUP)
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(24.))
                .rounded(theme.shell.clickable_icon_radius)
                .cursor_pointer()
                .bg(if is_active {
                    theme.colors.background_modifier_hover
                } else {
                    gpui::transparent_black()
                })
                .hover(move |s| s.bg(hover_bg))
                .on_hover(cx.listener(move |this, hovered, _window, cx| {
                    this.set_hovered_tooltip(tip_key, *hovered, cx);
                }))
                .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                    cx.stop_propagation();
                })
                .on_click(on_click)
                .child(obsidian_icon(
                    icon,
                    theme.shell.icon_m,
                    if is_active {
                        theme.colors.icon_color_focused
                    } else {
                        theme.colors.icon_color
                    },
                )),
        )
        .when(show_tip, |el| {
            el.child(render_anchored_tooltip(
                tip_key,
                tooltip,
                TooltipPlacement::Bottom,
                theme,
            ))
        })
}

fn render_tree_level(
    nodes: &[FileTreeNode],
    state: &FileExplorerState,
    active_file_path: Option<&Path>,
    focus: Option<&Path>,
    rename_field: &mut Option<AnyElement>,
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
    row_counter: &mut usize,
    depth: f32,
) -> Vec<AnyElement> {
    let mut items = Vec::with_capacity(nodes.len());
    let tip = |node: &FileTreeNode, cx: &Context<AppShell>| {
        let shown = state.tip.as_deref() == Some(node.path()) && !cx.has_active_drag() && state.context_menu.is_none();
        shown.then(|| row_tip(node).into())
    };
    let being_dragged = |path: &Path, cx: &Context<AppShell>| cx.has_active_drag() && matches!(&state.dragged[..], [dragged] if dragged == path);
    for node in nodes {
        let row_id = *row_counter;
        *row_counter += 1;
        let look = RowLook {
            ringed: focus == Some(node.path()) || state.context_menu.as_deref() == Some(node.path()),
            cut: state.picks.cut.iter().any(|path| path == node.path()),
            flashes: state.picks.flash.as_deref() == Some(node.path()),
            picked: &state.picks.rows,
            // Every row is as wide as the list.
            inset: (theme.shell.nav_indent_margin + theme.shell.nav_indent_padding + theme.shell.divider_width) * depth,
        };

        match node {
            FileTreeNode::Folder {
                name,
                path,
                children,
                ..
            } => {
                let is_expanded = state.expanded_folders.contains(path);
                let renaming = state.renaming.as_ref().filter(|edit| edit.place == NamePlace::Explorer && edit.path == *path);
                let name_field = renaming.and_then(|edit| Some((rename_field.take()?, edit.error(theme).map(IntoElement::into_any_element))));

                let child_elements = if is_expanded && !children.is_empty() {
                    render_tree_level(children, state, active_file_path, focus, rename_field, theme, cx, row_counter, depth + 1.)
                } else {
                    Vec::new()
                };

                items.push(
                    render_folder_node(
                        row_id,
                        name,
                        path,
                        is_expanded,
                        look,
                        name_field,
                        child_elements,
                        being_dragged(path, cx),
                        state.drop_place.as_ref(),
                        tip(node, cx),
                        theme,
                        cx,
                    )
                    .into_any_element(),
                );
            }
            FileTreeNode::File {
                display_name,
                path,
                ..
            } => {
                let is_active = active_file_path == Some(path.as_path());
                let renaming = state.renaming.as_ref().filter(|edit| edit.place == NamePlace::Explorer && edit.path == *path);
                let name_field = renaming.and_then(|edit| Some((rename_field.take()?, edit.error(theme).map(IntoElement::into_any_element))));

                items.push(
                    render_file_node(
                        row_id,
                        display_name,
                        path,
                        is_active,
                        look,
                        name_field,
                        being_dragged(path, cx),
                        tip(node, cx),
                        theme,
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }
    }
    items
}

fn row_tip(node: &FileTreeNode) -> String {
    let time = |ms: u64| match chrono::DateTime::from_timestamp_millis(ms as i64) {
        Some(time) => time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string(),
        None => String::new(),
    };
    match node {
        FileTreeNode::File { modified_ms, created_ms, .. } => {
            format!("Última modificación: {}\nCreado: {}", time(*modified_ms), time(*created_ms))
        }
        FileTreeNode::Folder { children, .. } => how_many(children),
    }
}

pub(super) fn how_many(nodes: &[FileTreeNode]) -> String {
    let (files, folders) = FileTreeNode::count(nodes);
    let many = |n: usize| if n == 1 { "" } else { "s" };
    format!("{files} archivo{}, {folders} carpeta{}", many(files), many(folders))
}

/// The tooltip starts 8 px after the sidebar, 20 px from the row.
fn tip_beside(text: SharedString, theme: &AppTheme) -> impl IntoElement {
    let tip = render_anchored_tooltip("explorer-tip", text, TooltipPlacement::Right, theme);
    div().absolute().top_0().bottom_0().left_0().right(px(-9.)).child(tip)
}

/// `.nav-file-tag`
fn file_tag(extension: String, active: bool, theme: &AppTheme) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px(px(4.))
        .text_size(px(9.))
        .line_height(px(13.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { theme.colors.text_muted } else { theme.colors.text_faint })
        .child(extension.to_uppercase())
}

/// How a row differs from the others.
#[derive(Clone, Copy)]
struct RowLook<'a> {
    ringed: bool,
    cut: bool,
    flashes: bool,
    picked: &'a [PathBuf],
    inset: Pixels,
}

impl RowLook<'_> {
    /// `.has-focus`, `.is-cut` and `.is-flashing`
    fn on<E: ParentElement + Styled + FluentBuilder>(self, row: E, theme: &AppTheme) -> E {
        let mark = theme.colors.highlight_background;
        row.when(self.cut, |el| el.opacity(0.5))
            .when(self.ringed, |el| el.child(ring(px(2.), theme.radius.m, theme.colors.background_modifier_border_focus)))
            .when(self.flashes, |el| {
                let flash = div().absolute().inset_0().rounded(theme.radius.s);
                let arrive = |t: f32| (t * FLASH.as_secs_f32() / 0.25).min(1.);
                el.child(flash.with_animation("explorer-flash", Animation::new(FLASH), move |el, t| el.bg(mark.opacity(ease_in_out(arrive(t))))))
            })
    }
}

/// `.is-being-dragged`
fn dragged_look<E: Styled>(row: E, dragged: bool, theme: &AppTheme) -> E {
    if dragged { row.bg(theme.colors.interactive_accent).text_color(theme.colors.text_on_accent) } else { row }
}

#[allow(clippy::too_many_arguments)]
fn render_folder_node(
    row_id: usize,
    name: &str,
    path: &Path,
    is_expanded: bool,
    look: RowLook,
    name_field: Option<NameField>,
    child_elements: Vec<AnyElement>,
    being_dragged: bool,
    drop_target: Option<&DropPlace>,
    tip: Option<SharedString>,
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
) -> impl IntoElement {
    let picked = look.picked.iter().any(|row| row == path);
    let picked_bg = theme.colors.color_accent.opacity(0.15);
    let hover_bg = if picked { picked_bg } else { theme.colors.background_modifier_hover };
    let text_normal = theme.colors.text_normal;
    let is_renaming = name_field.is_some();

    let path_click = path.to_path_buf();
    let path_hover = path.to_path_buf();
    let path_right = path.to_path_buf();
    let label: SharedString = name.to_string().into();


    let collapse_icon = if is_expanded {
        ObsidianIcon::RightTriangleExpanded
    } else {
        ObsidianIcon::RightTriangleCollapsed
    };

    let over = cx.has_active_drag() && drop_target.is_some_and(|place| *place == DropPlace::Folder(path.to_path_buf()));
    let faint = if over { theme.colors.text_accent } else { theme.colors.text_faint };
    drop_place(div(), DropPlace::Folder(path.to_path_buf()), false, cx)
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w_full()
        .rounded(theme.radius.m)
        .when(over, |el| el.bg(theme.colors.interactive_accent.opacity(0.1)))
        // `.tree-item-self.nav-folder-title` (`padding: 4px 8px 4px 24px`, `margin-bottom: 2px`, `radius: 8px`)
        .child(
            div()
                .id(("nav-folder-row", row_id))
                .relative()
                .flex()
                .flex_shrink_0()
                .items_center()
                .ml(-look.inset)
                .pl(theme.spacing.size_4_6 + look.inset) // 24px
                .pr(theme.spacing.size_4_2) // 8px
                .py(theme.spacing.size_4_1) // 4px
                .mb(theme.spacing.size_2_1) // 2px
                .rounded(theme.radius.m) // 8px (--nav-item-radius)
                .when(picked && !is_renaming, |el| el.bg(picked_bg))
                .map(|el| look.on(el, theme))
                .text_size(theme.typography.ui_small) // 13px
                .line_height(px(16.9))
                .text_color(if is_renaming || picked {
                    theme.colors.text_normal
                } else if over {
                    theme.colors.text_accent
                } else {
                    theme.colors.text_muted
                })
                .cursor_pointer()
                .map(|el| dragged_look(el, being_dragged, theme))
                .when(!is_renaming, |el| {
                    let el = if being_dragged { el } else { el.group("explorer-row").hover(move |s| s.bg(hover_bg)) };
                    draggable(el, path, name, true, look.picked, cx)
                        .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.explorer_row_pressed(path_click.clone(), true, event.modifiers(), cx);
                        }))
                        .on_hover(cx.listener(move |this, over, _, cx| this.explorer_row_hovered(&path_hover, *over, cx)))
                })
                .children(tip.map(|text| tip_beside(text, theme)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.explorer_row_menu(path_right.clone(), true, event.position, cx);
                    }),
                )
                // `.tree-item-icon.collapse-icon` (`width: 16px`, posicionado a `4px` del borde izquierdo)
                .child(
                    div()
                        .absolute()
                        .left(theme.spacing.size_4_1 + look.inset)
                        .top_0()
                        .bottom_0()
                        .w(theme.spacing.size_4_4)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(obsidian_icon(
                            collapse_icon,
                            theme.shell.collapse_icon_size,
                            faint.opacity(ICON_OPACITY),
                        )),
                )
                // Contenido del título o campo de renombrado inline
                .children(match name_field {
                    Some((field, error)) => {
                        let around = ring(px(2.), theme.radius.m, theme.colors.interactive_accent).into_any_element();
                        [field, around].into_iter().chain(error).collect()
                    }
                    None => vec![div()
                        .flex_1()
                        .min_w_0()
                        .child(hover_text("explorer-row", text_normal, || div().truncate().child(label.clone())))
                        .into_any_element()],
                }),
        )
        // `.tree-item-children.nav-folder-children` (`ml: 12px`, `pl: 4px`, `border-left: 1px solid guide`)
        .when(is_expanded && !child_elements.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .ml(theme.shell.nav_indent_margin)
                    .pl(theme.shell.nav_indent_padding)
                    .border_l(theme.shell.divider_width)
                    .border_color(theme.colors.indentation_guide_color)
                    .children(child_elements),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn render_file_node(
    row_id: usize,
    display_name: &str,
    path: &Path,
    is_active: bool,
    look: RowLook,
    name_field: Option<NameField>,
    being_dragged: bool,
    tip: Option<SharedString>,
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
) -> impl IntoElement {
    let picked = look.picked.iter().any(|row| row == path);
    let picked_bg = theme.colors.color_accent.opacity(0.15);
    let hover_bg = if picked { picked_bg } else { theme.colors.background_modifier_hover };
    let text_normal = theme.colors.text_normal;
    let is_renaming = name_field.is_some();

    let path_left = path.to_path_buf();
    let path_hover = path.to_path_buf();
    let path_mid = path.to_path_buf();
    let path_right = path.to_path_buf();
    let tag = path.extension().filter(|_| !is_markdown_file(path)).map(|ext| ext.to_string_lossy().into_owned());
    let label: SharedString = match &tag {
        Some(_) => path.file_stem().unwrap_or_default().to_string_lossy().into_owned().into(),
        None => display_name.to_string().into(),
    };

    let row_bg = if is_renaming {
        gpui::transparent_black()
    } else if picked {
        picked_bg
    } else if is_active {
        theme.colors.background_modifier_hover
    } else {
        gpui::transparent_black()
    };

    div()
        .id(("nav-file-row", row_id))
        .relative()
        .child(preview_spot(LinkFrom::Explorer, Goal::File(path.to_path_buf(), None), cx))
        .flex()
        .flex_shrink_0()
        .items_center()
        .ml(-look.inset)
        .pl(theme.spacing.size_4_6 + look.inset) // 24px (--nav-item-padding)
        .pr(theme.spacing.size_4_2) // 8px
        .py(theme.spacing.size_4_1) // 4px
        .mb(theme.spacing.size_2_1) // 2px
        .rounded(theme.radius.m) // 8px (--nav-item-radius)
        .bg(row_bg)
        .map(|el| look.on(el, theme))
        .text_size(theme.typography.ui_small) // 13px
        .line_height(px(16.9))
        .text_color(if is_active || is_renaming || picked {
            theme.colors.text_normal
        } else {
            theme.colors.text_muted
        })
        .cursor_pointer()
        .map(|el| dragged_look(el, being_dragged, theme))
        .when(!is_renaming, |el| {
            let el = if being_dragged { el } else { el.group("explorer-row").hover(move |s| s.bg(hover_bg)) };
            draggable(el, path, display_name, false, look.picked, cx).on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                cx.stop_propagation();
                this.explorer_row_pressed(path_left.clone(), false, event.modifiers(), cx);
            }))
            .on_hover(cx.listener(move |this, over, _, cx| this.explorer_row_hovered(&path_hover, *over, cx)))
        })
        .children(tip.map(|text| tip_beside(text, theme)))
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                if is_renaming {
                    return;
                }
                this.explorer_open_file(path_mid.clone(), true, cx);
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.explorer_row_menu(path_right.clone(), false, event.position, cx);
            }),
        )
        .children(match name_field {
            Some((field, error)) => {
                        let around = ring(px(2.), theme.radius.m, theme.colors.interactive_accent).into_any_element();
                        [field, around].into_iter().chain(error).collect()
                    }
            None => vec![div()
                .flex_1()
                .min_w_0()
                .child(hover_text("explorer-row", text_normal, || div().truncate().child(label.clone())))
                .into_any_element()],
        })
        .children(tag.map(|tag| file_tag(tag, is_active, theme)))
}

fn render_no_vault_empty_state(
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
) -> impl IntoElement {
    let accent_hover = theme.colors.interactive_accent_hover;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.spacing.size_4_3)
        .p(theme.spacing.size_4_4)
        .rounded(theme.radius.m)
        .bg(theme.colors.background_primary_alt)
        .border_1()
        .border_color(theme.colors.divider_color)
        .child(
            div()
                .text_size(theme.typography.ui_small)
                .text_color(theme.colors.text_muted)
                .child("No hay ninguna bóveda local abierta."),
        )
        .child(
            div()
                .id("explorer-pick-vault-btn")
                .flex()
                .items_center()
                .justify_center()
                .h(theme.shell.input_height)
                .px(theme.spacing.size_4_3)
                .rounded(theme.radius.input)
                .bg(theme.colors.interactive_accent)
                .text_size(theme.typography.ui_small)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.colors.text_on_accent)
                .cursor_pointer()
                .hover(move |s| s.bg(accent_hover))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.pick_vault_folder_dialog(cx);
                }))
                .child("Abrir carpeta como bóveda"),
        )
}

fn render_empty_vault_state(
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
) -> impl IntoElement {
    let hover_bg = theme.colors.background_modifier_hover;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.spacing.size_4_2)
        .p(theme.spacing.size_4_4)
        .child(
            div()
                .text_size(theme.typography.ui_smaller)
                .text_color(theme.colors.text_faint)
                .child("Esta bóveda todavía no tiene notas .md."),
        )
        .child(
            div()
                .id("explorer-empty-new-note")
                .flex()
                .items_center()
                .gap(theme.spacing.size_2_2)
                .px(theme.spacing.size_4_3)
                .py(theme.spacing.size_2_2)
                .rounded(theme.radius.s)
                .bg(theme.colors.interactive_normal)
                .border_1()
                .border_color(theme.colors.background_modifier_border)
                .text_size(theme.typography.ui_smaller)
                .text_color(theme.colors.text_normal)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .on_click(cx.listener(|this, _event, _window, cx| {
                    this.explorer_create_note(None, cx);
                }))
                .child(obsidian_icon(
                    ObsidianIcon::Edit,
                    theme.shell.icon_xs,
                    theme.colors.text_normal,
                ))
                .child("Crear primera nota"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_open_folders_show_their_rows() {
        let file = |path: &str| FileTreeNode::File {
            name: path.into(),
            display_name: path.into(),
            path: path.into(),
            relative_path: path.into(),
            modified_ms: 0,
            created_ms: 0,
        };
        let folder = FileTreeNode::Folder {
            name: "a".into(),
            path: "a".into(),
            relative_path: "a".into(),
            modified_ms: 0,
            created_ms: 0,
            children: vec![file("a/1.md"), file("a/2.md")],
        };
        let mut state = FileExplorerState::new(SortOrder::NameAsc);
        state.tree = vec![folder, file("b.md")];
        assert_eq!(state.rows(), ["a", "b.md"].map(PathBuf::from));
        state.expanded_folders.insert("a".into());
        assert_eq!(state.rows(), ["a", "a/1.md", "a/2.md", "b.md"].map(PathBuf::from));
    }
}
