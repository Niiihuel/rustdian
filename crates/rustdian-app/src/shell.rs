//! App Shell y Layout de `rustdian` (Fase 1).
//!
//! Implementación fiel a `docs/specs/fase-1-app-shell.md` y al layout integrado
//! `is-hidden-frameless` de Obsidian 1.15.1:
//! - Pestaña activa con silueta continua `PathBuilder` (sin costura horizontal ni vertical).
//! - Tooltips direccionales anclados al elemento exacto (`.tooltip` + `.tooltip-arrow`).
//! - Animación suave al abrir Y al cerrar ambas sidebars (`220ms`, ease-out cúbico).
//! - Íconos SVG de Lucide.

#[cfg(unix)]
#[path = "control.rs"]
pub mod control;
#[path = "canvas_ui.rs"]
mod canvas_ui;
#[path = "knowledge_ui.rs"]
mod knowledge_ui;
#[path = "popup_menu.rs"]
mod popup_menu;
#[path = "hover_fade.rs"]
pub(crate) mod hover_fade;
use hover_fade::{button_face, hover_fade, mix};
#[path = "starter.rs"]
pub mod starter;
#[path = "prompt.rs"]
mod prompt;
#[path = "dialogs.rs"]
mod dialogs;
#[path = "orphans.rs"]
mod orphans;
#[path = "explorer_pick.rs"]
pub(crate) mod explorer_pick;
#[path = "note_find.rs"]
mod note_find;
#[path = "page_preview.rs"]
pub(crate) mod page_preview;
#[path = "notices.rs"]
mod notices;
#[path = "bases.rs"]
mod bases;
#[path = "media_ui.rs"]
mod media_ui;
#[path = "daily.rs"]
mod daily;
#[path = "layouts.rs"]
mod layouts;
#[path = "tab_drag.rs"]
mod tab_drag;
#[path = "unique.rs"]
mod unique;
#[path = "recovery.rs"]
mod recovery;
#[path = "attachments.rs"]
mod attachments;
#[path = "image_viewer.rs"]
mod image_viewer;
#[path = "editor_menu.rs"]
mod editor_menu;
#[path = "name_edit.rs"]
pub(crate) mod name_edit;
use name_edit::NamePlace;
#[path = "tab_group_ui.rs"]
mod tab_group_ui;
#[path = "settings_ui.rs"]
mod settings_ui;
#[path = "help.rs"]
mod help;
#[path = "empty_tab.rs"]
mod empty_tab;
#[path = "saved_workspace.rs"]
mod saved_workspace;
pub(crate) use saved_workspace::inside;
use saved_workspace::SavedWorkspace;

use page_preview::{Goal, LinkFrom, preview_spot};
use prompt::PromptKind;
use settings_ui::SettingsUi;

use tab_group_ui::TabGroupUi;

use knowledge_ui::{BookmarksUi, KnowledgeState};
pub(crate) use knowledge_ui::{clear_button, ring};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, CursorStyle, DefiniteLength,
    FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    PathBuilder, PathPromptOptions, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, WindowControlArea, actions, canvas, deferred, div,
    point, prelude::FluentBuilder, px,
};
use rustdian_core::{
    AppConfig, ColorScheme, FileTreeNode, Settings, SortOrder, VaultFileEntry,
    VaultWatcher, create_folder, create_note, create_note_if_missing,
    PropertiesMode, delete_entry, duplicate_entry, ensure_vault_directory, is_markdown_file,
    scan_vault_with_inventory,
};
use rustdian_editor::{
    EditCommand, EditorClick, EditorKeyAction, EditorView, NoteContext, TableCommand, handle_editor_key_down,
    render_editor_lines, render_reading_content,
};
use rustdian_theme::{ICON_GROUP, ICON_OPACITY, Scrollable, scroll_handle, ObsidianIcon, obsidian_icon};

use crate::{
    command_modal::{CommandDescriptor, CommandId, LinkPlace, command_bindings, switcher_note_stem},
    file_drag::{DropPlace, FileDrag, drop_place},
    file_explorer::{how_many,
        FileExplorerState, render_file_explorer,
    },
    theme::{AppTheme, ThemeMode},
    tooltip::{TooltipPlacement, render_anchored_tooltip},
    workspace_state::{
        PaneGroup, Panel, SplitAxis, SplitNode, TabKind, ViewMode,
        WorkspaceLayout, Zone,
    },
};

pub const WINDOW_SIZE: (f32, f32) = (1360., 860.);

actions!(
    rustdian_shell,
    [
        ToggleLeftSidebar,
        ToggleRightSidebar,
        ToggleRibbon,
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        ReopenTab,
        CloseWindow,
        OpenSettings,
        SplitVertical,
        SplitHorizontal,
        ToggleTheme,
        OpenQuickSwitcher,
        OpenCommandPalette,
        OpenGlobalSearch,
        CreateNewNote,
        ToggleViewMode,
        OpenGraphView,
        AddProperty,
        NavigateBack,
        NavigateForward,
    ]
);

/// Registra los atajos de teclado globales del App Shell.
fn bind_keys(cx: &mut App, settings: &Settings) {
    cx.clear_key_bindings();
    cx.bind_keys(command_bindings(settings));
}

/// Curva ease-out (`--anim-motion-swing`).
fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Dibuja la silueta completa de una pestaña activa de Obsidian como UN SOLO trazo continuo:
/// - Relleno `--background-primary` que cubre también la línea inferior de `1px` (cero costura horizontal).
/// - Trazo `1px` continuo en `--divider-color`: curva cóncava inferior izquierda (`10px`) ->
///   borde izquierdo -> esquina superior izquierda (`10px`) -> borde superior -> esquina superior derecha (`10px`) ->
///   borde derecho -> curva cóncava inferior derecha (`10px`), sin líneas verticales intermedias.
fn render_active_tab_chrome(
    fill_color: Hsla,
    border_color: Hsla,
    top_radius: Pixels,
    bottom_curve: Pixels,
) -> impl IntoElement {
    let r = f32::from(top_radius);
    let c = f32::from(bottom_curve);

    canvas(
        |_bounds, _window, _cx| (),
        move |bounds: Bounds<Pixels>, _, window, _cx| {
            let x = f32::from(bounds.origin.x);
            let y = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);

            // Relleno continuo que sobresale `c` a izquierda/derecha en la base y cubre 1px inferior
            let mut fill = PathBuilder::fill();
            fill.move_to(point(px(x - c), px(y + h)));
            fill.line_to(point(px(x - c), px(y + h - 0.5)));
            fill.curve_to(
                point(px(x), px(y + h - c)),
                point(px(x), px(y + h - 0.5)),
            );
            fill.line_to(point(px(x), px(y + r)));
            fill.curve_to(point(px(x + r), px(y)), point(px(x), px(y)));
            fill.line_to(point(px(x + w - r), px(y)));
            fill.curve_to(point(px(x + w), px(y + r)), point(px(x + w), px(y)));
            fill.line_to(point(px(x + w), px(y + h - c)));
            fill.curve_to(
                point(px(x + w + c), px(y + h - 0.5)),
                point(px(x + w), px(y + h - 0.5)),
            );
            fill.line_to(point(px(x + w + c), px(y + h)));
            fill.close();
            if let Ok(built) = fill.build() {
                window.paint_path(built, fill_color);
            }

            // Trazo abierto de 1px continuo alrededor del contorno superior y las dos curvas cóncavas
            let mut stroke = PathBuilder::stroke(px(1.0));
            stroke.move_to(point(px(x - c), px(y + h - 0.5)));
            stroke.curve_to(
                point(px(x + 0.5), px(y + h - c)),
                point(px(x + 0.5), px(y + h - 0.5)),
            );
            stroke.line_to(point(px(x + 0.5), px(y + r)));
            stroke.curve_to(
                point(px(x + r), px(y + 0.5)),
                point(px(x + 0.5), px(y + 0.5)),
            );
            stroke.line_to(point(px(x + w - r), px(y + 0.5)));
            stroke.curve_to(
                point(px(x + w - 0.5), px(y + r)),
                point(px(x + w - 0.5), px(y + 0.5)),
            );
            stroke.line_to(point(px(x + w - 0.5), px(y + h - c)));
            stroke.curve_to(
                point(px(x + w + c), px(y + h - 0.5)),
                point(px(x + w - 0.5), px(y + h - 0.5)),
            );
            if let Ok(built) = stroke.build() {
                window.paint_path(built, border_color);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

#[derive(Debug, Clone, Copy)]
enum ActiveDrag {
    LeftSidebar {
        start_x: f32,
        start_width: f32,
    },
    RightSidebar {
        start_x: f32,
        start_width: f32,
    },
    SplitDivider {
        split_id: usize,
        axis: SplitAxis,
        start_pos: f32,
        start_ratio: f32,
        container_extent: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppScreen {
    Starter,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SidebarAnimMode {
    Static,
    Opening,
    Closing,
}

const SIDEBAR_ANIM_MS: u64 = 220;
const AUTOSAVE_DEBOUNCE_MS: u64 = 500;
pub(crate) const CARET_BLINK_MS: u64 = 530;
const RIGHT_SIDEBAR_TOGGLE_SIZE: f32 = 28.0;

/// Text that changes color while the pointer is over `group`. GPUI 0.2 fixes text colors at
/// layout, before it knows what is hovered, so `.hover(text_color)` alone does nothing.
pub(crate) fn hover_text<T: IntoElement>(group: &'static str, color: Hsla, text: impl Fn() -> T) -> gpui::Div {
    div()
        .relative()
        .min_w_0()
        .child(div().group_hover(group, |el| el.invisible()).child(text()))
        .child(
            div()
                .absolute()
                .inset_0()
                // Rounding would cut a text that just fits.
                .right(px(-0.5))
                .invisible()
                .group_hover(group, |el| el.visible())
                .text_color(color)
                .child(text()),
        )
}

/// The line between two panes, at the side of its box that `edge` tells; the whole box fills up under the pointer.
fn divider_face(edge: gpui::Corner, dragging: bool, theme: &AppTheme) -> gpui::Canvas<gpui::Hitbox> {
    let (line, thin) = (theme.colors.divider_color, theme.shell.divider_width);
    let full = theme.colors.divider_color_hover;
    hover_fade("line", Duration::from_millis(200), dragging, move |amount, bounds, window| {
        window.paint_quad(gpui::fill(bounds, full.opacity(amount)));
        let mut thin_box = bounds;
        match edge {
            gpui::Corner::TopLeft => thin_box.size.width = thin,
            gpui::Corner::TopRight => (thin_box.origin.x, thin_box.size.width) = (bounds.right() - thin, thin),
            _ => (thin_box.origin.y, thin_box.size.height) = (bounds.bottom() - thin, thin),
        }
        window.paint_quad(gpui::fill(thin_box, mix(line, full, amount)));
    })
    .absolute()
    .inset_0()
}

/// One line that ends in "…" when it does not fit. Unlike `truncate()`, it works at any width,
/// because it is cut once the layout is known.
pub(crate) fn fit_text(text: SharedString) -> gpui::Canvas<gpui::ShapedLine> {
    fit_bold_text(text, 0..0)
}

/// The same, as wide as its text when there is room.
pub(crate) fn fitted(text: impl Into<SharedString>) -> gpui::Div {
    let text = text.into();
    div().relative().min_w_0().overflow_hidden().whitespace_nowrap().child(div().invisible().child(text.clone())).child(fit_text(text).absolute().inset_0())
}

/// The same, with a part in bold.
fn fit_bold_text(text: SharedString, bold: std::ops::Range<usize>) -> gpui::Canvas<gpui::ShapedLine> {
    canvas(
        move |bounds: Bounds<Pixels>, window, _| {
            let style = window.text_style();
            let size = style.font_size.to_pixels(window.rem_size());
            let system = window.text_system().clone();
            let mut runs = [bold.start, bold.len(), text.len() - bold.end].map(|length| style.to_run(length));
            runs[1].font.weight = FontWeight::BOLD;
            // GPUI joins the runs of a line that only differ in their font.
            runs[1].color.a *= 0.999;
            let mut runs = runs.into_iter().filter(|run| run.len > 0).collect::<Vec<_>>();
            let line = system.shape_line(text.clone(), size, &runs, None);
            if line.width <= bounds.size.width + px(0.5) {
                return line;
            }
            let cut = system.line_wrapper(style.font(), size).truncate_line(text.clone(), bounds.size.width, "…", &mut runs);
            system.shape_line(cut, size, &runs, None)
        },
        |bounds, line, window, cx| {
            line.paint(bounds.origin, bounds.size.height, window, cx).ok();
        },
    )
    .w_full()
    .h_full()
}

/// `.view-content` of an image: `padding: 12px 12px 32px`, centred, never wider than the pane.
fn render_attachment(tab: usize, path: Option<&Path>, theme: &AppTheme, cx: &mut Context<AppShell>) -> AnyElement {
    let (size, color) = (theme.typography.ui_small, theme.colors.text_muted);
    let notice = move |text: String| div().w_full().text_center().text_size(size).text_color(color).child(text).into_any_element();
    let content = match path {
        Some(path) if rustdian_core::is_image_file(path) => {
            use gpui::StyledImage;
            let image = gpui::img(path.to_path_buf()).max_w_full().object_fit(gpui::ObjectFit::ScaleDown);
            image.with_fallback(move || notice("No se pudo mostrar la imagen.".into())).into_any_element()
        }
        Some(path) => {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            notice(format!("No hay vista previa disponible para «{name}»."))
        }
        None => div().into_any_element(),
    };
    div()
        .id(("attachment", tab))
        .flex_1()
        .min_h_0()
        .w_full()
        .px(px(12.))
        .pt(px(12.))
        .pb(px(32.))
        .child(div().flex().justify_center().w_full().child(content))
        .scrollable(&scroll_handle(("attachment", tab), cx), theme)
        .into_any_element()
}

fn window_buttons_width(theme: &AppTheme) -> Pixels {
    let window_button = theme.shell.window_control_icon + theme.spacing.size_4_4 * 2.0;
    window_button * 3.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellModal {
    Settings,
}

/// Reads the tree again and gives the files.
fn list_vault(explorer: &mut FileExplorerState, all_types: bool) -> Option<Vec<VaultFileEntry>> {
    let (tree, files) = scan_vault_with_inventory(explorer.vault_root.as_deref()?, explorer.sort_order, true, all_types).ok()?;
    explorer.tree = tree;
    Some(files)
}

#[cfg(test)]
mod quick_switcher_tests {
    use rustdian_core::rename_entry;
    use super::*;
    use rustdian_core::scan_vault;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestVault(PathBuf);

    impl TestVault {
        fn new() -> Self {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let root = std::env::temp_dir()
                .join(format!("rustdian-switcher-{}-{nonce}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for TestVault {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn local_crud_refreshes_explorer_and_quick_switcher_without_watcher() {
        let vault = TestVault::new();
        let root = &vault.0;
        fs::write(root.join("Manual.pdf"), "").unwrap();
        let mut explorer = FileExplorerState::new(SortOrder::NameDesc);
        explorer.vault_root = Some(root.clone());

        let mut check = |operation: &str, expected_files: &[&str]| {
            let files = list_vault(&mut explorer, false).unwrap();
            assert_eq!(
                explorer.tree,
                scan_vault(root, SortOrder::NameDesc, true).unwrap(),
                "{operation}: explorer tree"
            );
            let mut listed: Vec<_> = files.iter().map(|file| file.relative_path.clone()).collect();
            listed.sort_unstable();
            assert_eq!(listed, expected_files, "{operation}: switcher rows");
        };

        let note = create_note(root, Some("Note")).unwrap();
        check("create", &["Manual.pdf", "Note.md"]);

        let copy = duplicate_entry(&note).unwrap();
        check("duplicate", &["Manual.pdf", "Note 1.md", "Note.md"]);

        let renamed = rename_entry(&note, "Renamed").unwrap();
        check("rename", &["Manual.pdf", "Note 1.md", "Renamed.md"]);

        // Delete only a fixture file, without involving the system trash.
        fs::remove_file(renamed).unwrap();
        check("delete", &["Manual.pdf", "Note 1.md"]);
        assert!(copy.is_file());
    }
}

use knowledge_ui::search_panel::GlobalSearchState;
use knowledge_ui::side_menus::Anchor;

/// Opens a note of the vault, saving the active one first, with the caret at `line`.
fn open_vault_note(layout: &mut WorkspaceLayout, root: &Path, path: &Path, line: Option<usize>, new_tab: bool) -> bool {
    // Reject invalid paths before saving; a stale click must not recreate a deleted note.
    let Some(mut content) = load_search_hit(root, path) else {
        return false;
    };
    let saves_target =
        layout.active_tab().is_some_and(|tab| tab.is_dirty() && tab.file_path.as_deref() == Some(path));
    if !flush_active_note(layout, /* create_missing */ false) {
        return false;
    }
    if saves_target {
        // The first read predates the save. Both open modes need the saved text.
        let Some(saved) = load_search_hit(root, path) else {
            return false;
        };
        content = saved;
    }
    open_note(layout, root, path.to_path_buf(), new_tab, content);
    if let Some(line) = line
        && let Some(tab) = layout.active_tab_mut().filter(|tab| tab.file_path.as_deref() == Some(path))
    {
        if tab.editor.reveal_line(line) && tab.view_mode == ViewMode::Reading {
            tab.editor.seek_line(line);
        }
        tab.editor.put_out();
    }
    true
}

fn load_search_hit(root: &Path, path: &Path) -> Option<String> {
    if !path.starts_with(root)
        || std::fs::canonicalize(path).ok()?.as_path() != path
        || !path.is_file()
    {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn flush_active_note(layout: &mut WorkspaceLayout, create_missing: bool) -> bool {
    layout.active_tab_mut().is_none_or(|tab| flush_note(tab, create_missing))
}

fn flush_note(tab: &mut crate::workspace_state::TabItem, create_missing: bool) -> bool {
    write_note(tab, create_missing).is_ok()
}

/// Manual saves and navigation must both leave attachments and unchanged files alone.
fn write_note(
    tab: &mut crate::workspace_state::TabItem,
    create_missing: bool,
) -> std::io::Result<Option<String>> {
    use std::io::Write;

    if !tab.is_dirty() {
        return Ok(None);
    }
    let Some(path) = tab.file_path.as_deref() else {
        return Err(std::io::ErrorKind::NotFound.into());
    };
    let content = tab.editor.doc.text();
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .create(create_missing)
        .open(path)?
        .write_all(content.as_bytes())?;
    tab.editor.doc.mark_saved();
    Ok(Some(content))
}

fn open_explorer_note(
    layout: &mut WorkspaceLayout,
    root: Option<&Path>,
    path: PathBuf,
    in_new_tab: bool,
) -> bool {
    if !flush_active_note(layout, /* create_missing */ true) {
        return false;
    }
    let Some(root) = root else {
        return false;
    };
    if !path.is_file() {
        return false;
    }
    let content = crate::workspace_state::read_note(&path);
    open_note(layout, root, path, in_new_tab, content);
    true
}

fn open_note(
    layout: &mut WorkspaceLayout,
    root: &Path,
    path: PathBuf,
    in_new_tab: bool,
    content: String,
) {
    let rel = path.strip_prefix(root).unwrap_or(&path).display().to_string();
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Nota".into());
    if in_new_tab {
        layout.open_file_in_new_tab(path, rel, title, content);
    } else {
        layout.open_file_in_active_tab(path, rel, title, content, true);
    }
}

#[cfg(test)]
mod global_search_tests {
    use super::*;

    struct SearchFixture {
        root: PathBuf,
        _dir: tempfile::TempDir,
    }

    impl SearchFixture {
        fn new(name: &str) -> Self {
            let dir = tempfile::Builder::new().prefix(name).tempdir().unwrap();
            Self {
                root: dir.path().canonicalize().unwrap(),
                _dir: dir,
            }
        }
    }

    const DISK: &str = "first\nmatch\n";
    const DIRTY: &str = "edited first\nmatch\n";

    fn dirty_layout(path: &Path) -> WorkspaceLayout {
        let mut layout = WorkspaceLayout::new(200.0);
        layout.open_file_in_active_tab(
            path.into(), "Note.md".into(), "Note".into(), DISK.into(), false,
        );
        let tab = layout.active_tab_mut().unwrap();
        tab.editor.doc.insert_text("edited ");
        tab.view_mode = ViewMode::Reading;
        assert_eq!(tab.editor.doc.text(), DIRTY);
        layout
    }

    fn assert_dirty_tab(layout: &WorkspaceLayout, id: usize, path: &Path) {
        let tab = layout.active_tab().unwrap();
        assert_eq!(tab.id, id);
        assert_eq!(tab.file_path.as_deref(), Some(path));
        assert_eq!(tab.editor.doc.text(), DIRTY);
        assert!(tab.is_dirty());
        assert!(tab.view_mode == ViewMode::Reading);
        assert_eq!(tab.editor.doc.cursor_line_col().line, 0);
        let group = layout.find_group(layout.active_group_id).unwrap();
        assert_eq!(group.tabs.len(), 1);
    }

    fn assert_same_file_hit_uses_saved_content(in_new_tab: bool, name: &str) {
        let fixture = SearchFixture::new(name);
        let path = fixture.root.join("Note.md");
        std::fs::write(&path, DISK).unwrap();
        let mut layout = dirty_layout(&path);
        let original_id = layout.active_tab().unwrap().id;
        assert!(open_vault_note(&mut layout, &fixture.root, &path, Some(1), in_new_tab));
        let tab = layout.active_tab().unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DIRTY);
        assert_eq!(tab.file_path.as_deref(), Some(path.as_path()));
        assert_eq!(tab.editor.doc.text(), DIRTY);
        assert!(!tab.is_dirty());
        assert_eq!(tab.id != original_id, in_new_tab);
        assert_eq!(tab.editor.doc.cursor_line_col().line, 1);
        // The original jumps inside the reading view; it does not leave it.
        assert!(tab.view_mode == if in_new_tab { ViewMode::LivePreview } else { ViewMode::Reading });
        let group = layout.find_group(layout.active_group_id).unwrap();
        assert_eq!(group.tabs.len(), if in_new_tab { 2 } else { 1 });
        assert_eq!(group.tabs[0].editor.doc.text(), DIRTY);
        assert!(!group.tabs[0].is_dirty());
    }

    #[test]
    fn same_file_search_click_opens_saved_content() {
        assert_same_file_hit_uses_saved_content(false, "same-tab");
    }

    #[test]
    fn same_file_search_ctrl_click_opens_saved_content() {
        assert_same_file_hit_uses_saved_content(true, "new-tab");
    }

    #[test]
    fn stale_deleted_or_invalid_utf8_hits_do_not_flush_or_navigate() {
        let fixture = SearchFixture::new("stale");
        let path = fixture.root.join("Note.md");
        for in_new_tab in [false, true] {
            let mut layout = dirty_layout(&path);
            let id = layout.active_tab().unwrap().id;
            assert!(!open_vault_note(&mut layout, &fixture.root, &path, Some(1), in_new_tab));
            assert!(!path.exists());
            assert_dirty_tab(&layout, id, &path);

            std::fs::write(&path, [0xff]).unwrap();
            assert!(!open_vault_note(&mut layout, &fixture.root, &path, Some(1), in_new_tab));
            assert_eq!(std::fs::read(&path).unwrap(), [0xff]);
            assert_dirty_tab(&layout, id, &path);
            std::fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn failed_active_note_write_cancels_search_navigation() {
        let fixture = SearchFixture::new("failed-write");
        let active_path = fixture.root.join("Note.md");
        // A directory at the active path makes the write fail even when running as root.
        std::fs::create_dir(&active_path).unwrap();
        let hit_path = fixture.root.join("Hit.md");
        std::fs::write(&hit_path, DISK).unwrap();
        for in_new_tab in [false, true] {
            let mut layout = dirty_layout(&active_path);
            let id = layout.active_tab().unwrap().id;
            assert!(!open_vault_note(&mut layout, &fixture.root, &hit_path, Some(1), in_new_tab));
            assert_dirty_tab(&layout, id, &active_path);
            assert!(active_path.is_dir());
            assert_eq!(std::fs::read_to_string(&hit_path).unwrap(), DISK);
        }
    }

    #[test]
    fn saving_an_attachment_leaves_its_bytes_untouched() {
        let fixture = SearchFixture::new("save-attachment");
        let path = fixture.root.join("image.png");
        let bytes = [0x89, b'P', b'N', b'G', 0xff];
        std::fs::write(&path, bytes).unwrap();
        let mut layout = WorkspaceLayout::new(200.0);
        assert!(open_explorer_note(&mut layout, Some(&fixture.root), path.clone(), false));
        let tab = layout.active_tab_mut().unwrap();
        assert_eq!(tab.kind, TabKind::Attachment);
        assert!(write_note(tab, true).unwrap().is_none());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn saving_a_clean_tab_does_not_overwrite_an_external_edit() {
        let fixture = SearchFixture::new("save-clean");
        let path = fixture.root.join("Note.md");
        let mut layout = dirty_layout(&path);
        let tab = layout.active_tab_mut().unwrap();
        assert_eq!(write_note(tab, true).unwrap().as_deref(), Some(DIRTY));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), DIRTY);
        std::fs::write(&path, DISK).unwrap();
        assert!(write_note(tab, true).unwrap().is_none());
        assert_eq!(std::fs::read_to_string(path).unwrap(), DISK);
    }

    #[test]
    fn explorer_keeps_the_unsaved_tab_when_the_write_fails() {
        let fixture = SearchFixture::new("explorer-save-error");
        let active = fixture.root.join("Note.md");
        std::fs::create_dir(&active).unwrap();
        let other = fixture.root.join("Other.md");
        std::fs::write(&other, DISK).unwrap();
        for new_tab in [false, true] {
            let mut layout = dirty_layout(&active);
            let id = layout.active_tab().unwrap().id;
            assert!(!open_explorer_note(&mut layout, Some(&fixture.root), other.clone(), new_tab));
            assert_dirty_tab(&layout, id, &active);
            assert_eq!(std::fs::read_to_string(&other).unwrap(), DISK);
        }
    }

    #[test]
    fn explorer_keeps_flush_before_file_check_and_empty_fallback() {
        let fixture = SearchFixture::new("explorer");
        let active_path = fixture.root.join("Note.md");
        let invalid_path = fixture.root.join("Invalid.md");
        std::fs::write(&invalid_path, [0xff]).unwrap();
        let mut layout = dirty_layout(&active_path);
        assert!(open_explorer_note(&mut layout, Some(&fixture.root), active_path.clone(), false));
        assert_eq!(std::fs::read_to_string(&active_path).unwrap(), DIRTY);
        assert_eq!(layout.active_tab().unwrap().editor.doc.text(), DIRTY);
        assert!(open_explorer_note(&mut layout, Some(&fixture.root), invalid_path.clone(), true));
        assert_eq!(layout.active_file_path(), Some(invalid_path.as_path()));
        assert_eq!(layout.active_tab().unwrap().editor.doc.text(), "");
    }
}

pub struct AppShell {
    focus_handle: FocusHandle,
    screen: AppScreen,
    starter: starter::StarterUi,
    /// The window was the small one of the vaults until now.
    grow: bool,
    pub config: AppConfig,
    pub explorer: FileExplorerState,
    vault_name: SharedString,
    layout: WorkspaceLayout,
    active_drag: Option<ActiveDrag>,
    /// The pointer that takes a selection past the edges of a note.
    selecting_at: Option<Point<Pixels>>,
    notices: Vec<notices::Notice>,
    previews: page_preview::Previews,
    /// Opens at the caret, whose place is only known while drawing.
    /// The menu to open at the caret when the next frame knows where it is.
    caret_menu: Option<CommandId>,
    closing: bool,
    /// What to do with the graph of the active tab once there is a window at hand.
    graph_task: Option<CommandId>,
    /// The note last shown in the explorer by itself.
    revealed: Option<PathBuf>,
    hovered_tooltip: Option<&'static str>,
    hovered_tab: Option<usize>,
    tab_drop: tab_drag::TabDrop,
    /// A command opened a field: the next frame takes the keyboard from the graph or the editor.
    take_focus: bool,

    autosave_gen: HashMap<PathBuf, Arc<Mutex<u64>>>,
    active_modal: Option<ShellModal>,
    prompt: Option<prompt::Prompt>,
    dialog: Option<dialogs::Dialog>,
    recovery: recovery::Recovery,
    /// Notes left for another one, the last first.
    recent_notes: Vec<PathBuf>,
    last_note: Option<PathBuf>,
    /// What was open when it was last kept.
    saved_workspace: Option<SavedWorkspace>,
    saved_workspace_gen: usize,
    switcher_files: Vec<VaultFileEntry>,
    global_search: GlobalSearchState,
    popup_menu: Option<popup_menu::PopupMenu>,
    /// The files of the boards that are not to be changed.
    readonly_boards: Vec<PathBuf>,
    /// The boards, by the tab that shows them.
    boards: HashMap<usize, crate::canvas_board::Board>,
    /// The PDF of each tab that shows one.
    bases: HashMap<usize, bases::table::OpenBase>,
    base_panel: Option<bases::panel::Panel>,
    /// The bases written in a note whose text changed, by what they are now.
    base_keys: HashMap<usize, usize>,
    pdfs: HashMap<usize, crate::pdf_view::PdfView>,
    /// How the last ones were being read.
    pdf_places: Vec<crate::pdf_view::PdfPlace>,
    /// Their pages take the colors of the theme.
    pdf_themed: bool,
    /// How the searches in them are done, kept for the next one.
    pdf_find: crate::pdf_view::FindOptions,
    /// The field of one that had the keyboard before the button went down.
    pdf_field: Option<knowledge_ui::search_panel::SearchBox>,
    /// The one inside a note that has the keyboard, and the tab where it is.
    pdf_used: Option<(usize, usize)>,
    /// The one under the pointer and the one being drawn, because their buttons have the same names.
    pdf_over: usize,
    pdf_drawn: std::cell::Cell<usize>,
    /// Where to go in the one that is being opened.
    /// The sounds and videos that are open, by tab or by a number of their own.
    media: HashMap<usize, media_ui::MediaView>,
    /// The last one that was pressed, in its tab.
    media_used: Option<(usize, usize)>,
    /// The one that fills the screen.
    media_full: Option<usize>,
    pdf_goal: Option<(PathBuf, Vec<crate::pdf_view::Jump>)>,
    /// Copied cards, with the text that went to the clipboard.
    board_clip: Option<(String, rustdian_core::canvas::Canvas)>,
    board_help: bool,
    /// The button of a new card under the pointer.
    hovered_card_button: Option<&'static str>,
    knowledge: KnowledgeState,
    tab_ui: TabGroupUi,
    bookmarks: BookmarksUi,
    settings_ui: SettingsUi,
    /// When the wheel last turned without Ctrl.
    plain_wheel: Rc<std::cell::Cell<Option<Instant>>>,
    help_window: Option<gpui::AnyWindowHandle>,
    debug_info: Option<String>,
    viewer: Option<image_viewer::Viewer>,
    /// The button of an image under the pointer, and its name.
    image_tip: Option<(gpui::Bounds<Pixels>, &'static str)>,
    /// Where the image is that goes away if its file is deleted.
    doomed_image: Option<(PathBuf, usize, std::ops::Range<usize>)>,
    editing_search: bool,
    find: Option<note_find::NoteFind>,
    caret_visible: bool,
    window_active: bool,
    caret_blink_task: Option<gpui::Task<()>>,

    vault_watcher: Option<VaultWatcher>,
    watcher_gen: usize,

    left_anim_gen: usize,
    left_anim_mode: SidebarAnimMode,
    right_anim_gen: usize,
    right_anim_mode: SidebarAnimMode,
}

impl AppShell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        // The system can close the window too; what was just written goes to disk first.
        let shell = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let saved = shell.update(cx, |shell, cx| {
                shell.close_previews();
                let saved = shell.save_open_notes(cx);
                if saved {
                    shell.save_workspace();
                    shell.close_settings(cx);
                }
                saved
            });
            saved.unwrap_or(true)
        });

        let config = AppConfig::load();
        let default_sidebar_width = f32::from(cx.global::<AppTheme>().shell.sidebar_default_width);
        let explorer = FileExplorerState::new(config.sort_order);
        let saved_vault = config.valid_last_vault();

        let mut shell = Self {
            focus_handle,
            screen: AppScreen::Starter,
            starter: starter::StarterUi::default(),
            grow: false,
            config,
            explorer,
            vault_name: "Obsidian Vault".into(),
            layout: WorkspaceLayout::new(default_sidebar_width),
            active_drag: None,
            selecting_at: None,
            notices: Vec::new(),
            previews: Default::default(),
            caret_menu: None,
            closing: false,
            graph_task: None,
            revealed: None,
            hovered_tooltip: None,
            hovered_tab: None,
            tab_drop: Default::default(),
            take_focus: false,
            autosave_gen: HashMap::new(),
            active_modal: None,
            prompt: None,
            dialog: None,
            recovery: recovery::Recovery::default(),
            recent_notes: Vec::new(),
            last_note: None,
            saved_workspace: None,
            saved_workspace_gen: 0,
            switcher_files: Vec::new(),
            global_search: GlobalSearchState::default(),
            popup_menu: None,
            readonly_boards: Vec::new(),
            boards: HashMap::new(),
            bases: HashMap::new(),
            base_panel: None,
            base_keys: HashMap::new(),
            pdfs: HashMap::new(),
            pdf_places: Vec::new(),
            pdf_themed: false,
            pdf_find: Default::default(),
            media: HashMap::new(),
            media_used: None,
            media_full: None,
            pdf_goal: None,
            pdf_field: None,
            pdf_used: None,
            pdf_over: 0,
            pdf_drawn: Default::default(),
            board_clip: None,
            board_help: false,
            hovered_card_button: None,
            knowledge: KnowledgeState::default(),
            tab_ui: TabGroupUi::default(),
            bookmarks: BookmarksUi::default(),
            settings_ui: SettingsUi::default(),
            plain_wheel: Rc::default(),
            help_window: None,
            debug_info: None,
            viewer: None,
            image_tip: None,
            doomed_image: None,
            editing_search: false,
            find: None,
            caret_visible: true,
            window_active: window.is_window_active(),
            caret_blink_task: None,
            vault_watcher: None,
            watcher_gen: 0,
            left_anim_gen: 0,
            left_anim_mode: SidebarAnimMode::Static,
            right_anim_gen: 0,
            right_anim_mode: SidebarAnimMode::Static,
        };

        shell.apply_settings_theme(cx);
        cx.observe_window_appearance(window, |shell, _, cx| {
            shell.apply_settings_theme(cx);
            cx.refresh_windows();
        })
        .detach();
        cx.observe_window_activation(window, |shell, window, cx| {
            let active = window.is_window_active();
            if shell.window_active != active {
                shell.window_active = active;
                if !active {
                    shell.caret_blink_task = None;
                    if !shell.caret_visible {
                        shell.caret_visible = true;
                        cx.notify();
                    }
                }
            }
        })
        .detach();
        bind_keys(cx, &shell.config.settings);
        if let Some(vault_path) = saved_vault {
            shell.open_vault_path(vault_path, false, cx);
            shell.grow = false;
        }

        shell
    }

    /// Whether a text caret is currently shown on screen and should blink.
    fn has_blinking_caret(&self, cx: &App) -> bool {
        let secondary_open = self.settings_window().is_some()
            || self.starter_window(cx).is_some()
            || self.screen == AppScreen::Starter
            || self.active_modal == Some(ShellModal::Settings);
        if secondary_open {
            return true;
        }
        if !self.window_active {
            return false;
        }
        if self.prompt.is_some()
            || self.dialog.is_some()
            || self.find.is_some()
            || self.editing_search
            || self.editing_property()
            || self.editing_footnote()
            || self.editing_preview()
            || self.explorer.renaming.is_some()
            || self.knowledge.filter_focused.is_some()
            || self.used_pdf().is_some()
            || self.bookmarks.editing()
            || self.base_panel.is_some()
            || self.recovery_open(false)
            || self.recovery_open(true)
            || self.boards.values().any(|board| board.editing.is_some())
            || self.bases.values().any(bases::table::OpenBase::has_caret)
        {
            return true;
        }
        if self.explorer_has_keys() || self.tree_with_keys().is_some() || self.viewer.is_some() {
            return false;
        }
        self.layout.view_tab().is_some_and(|tab| {
            tab.kind == TabKind::MarkdownFile && tab.view_mode == ViewMode::LivePreview
        })
    }

    /// Reinicia el ciclo de parpadeo del cursor (`530 ms`), dejándolo visible al instante
    /// tras cualquier tecla o clic (idéntico a CodeMirror / Obsidian).
    fn reset_caret_blink(&mut self, cx: &mut Context<Self>) {
        self.caret_visible = true;
        self.caret_blink_task = None;
        if !self.has_blinking_caret(cx) {
            return;
        }
        self.caret_blink_task = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(CARET_BLINK_MS))
                    .await;
                let keep_going = this
                    .update(cx, |shell, cx| {
                        if !shell.has_blinking_caret(cx) {
                            shell.caret_visible = true;
                            shell.caret_blink_task = None;
                            return false;
                        }
                        shell.caret_visible = !shell.caret_visible;
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    pub fn set_hovered_tooltip(
        &mut self,
        key: &'static str,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        if hovered {
            if self.hovered_tooltip != Some(key) {
                self.hovered_tooltip = Some(key);
                cx.notify();
            }
        } else if self.hovered_tooltip == Some(key) {
            self.hovered_tooltip = None;
            cx.notify();
        }
    }

    /// Abre una carpeta local como bóveda, la persiste en `config.json`, escanea el árbol
    /// e inicia el file watcher `notify` en segundo plano.
    pub fn open_vault_path(
        &mut self,
        vault_path: PathBuf,
        create_welcome_if_empty: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // The vault that is left keeps what it had open.
        self.save_workspace();
        if let Err(err) = ensure_vault_directory(&vault_path, create_welcome_if_empty) {
            self.vault_notice(format!("Error al abrir. {err}."), cx);
            return false;
        }

        let canonical = std::fs::canonicalize(&vault_path).unwrap_or(vault_path);
        let (tree, files) = match scan_vault_with_inventory(
            &canonical,
            self.explorer.sort_order,
            true,
            self.config.settings.show_all_types,
        ) {
            Ok(nodes) => nodes,
            Err(err) => {
                self.vault_notice(format!("Error al abrir. {err}."), cx);
                return false;
            }
        };

        let prev_last = self.config.last_vault.clone();
        let prev_recent = self.config.recent_vaults.clone();
        self.config.record_opened_vault(canonical.clone());
        if (self.config.last_vault != prev_last || self.config.recent_vaults != prev_recent)
            && let Err(err) = self.config.save()
        {
            eprintln!("Advertencia: no se pudo guardar config.json: {err}");
        }

        let vault_label = canonical
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| canonical.display().to_string());

        let has_saved_workspace = self
            .config
            .workspaces
            .get(canonical.to_string_lossy().as_ref())
            .and_then(saved_workspace::SavedWorkspace::read)
            .is_some();

        let initial_file = if has_saved_workspace {
            None
        } else {
            FileTreeNode::first_markdown_file(&tree).map(|path| {
                let rel = path
                    .strip_prefix(&canonical)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                let title = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Nota".into());
                let content = std::fs::read_to_string(&path).unwrap_or_default();
                (path, rel, title, content)
            })
        };

        self.vault_name = vault_label.into();
        self.explorer.vault_root = Some(canonical.clone());
        self.explorer.tree = tree;
        self.switcher_files = files;
        self.prompt = None;
        self.dialog = None;
        self.recent_notes.clear();
        self.readonly_boards.clear();
        self.last_note = None;
        self.knowledge.moves.clear();
        self.explorer.expanded_folders.clear();
        self.explorer.selected_path = initial_file.as_ref().map(|(p, _, _, _)| p.clone());
        self.explorer.renaming = None;
        self.explorer.context_menu = None;
        self.explorer.status_notice = None;
        self.active_modal = None;
        self.editing_search = false;
        if let Some((ref first_path, _, _, _)) = initial_file {
            self.explorer.expand_ancestors_of(first_path);
        }

        self.global_search = GlobalSearchState::default();
        let properties = self.knowledge.properties;
        self.knowledge = KnowledgeState::default();
        self.tab_ui = TabGroupUi::default();
        self.bookmarks = BookmarksUi::default();
        self.knowledge.properties = properties;
        self.load_property_types();
        self.load_bookmarks();
        self.layout.reset_for_vault(initial_file);
        self.restore_workspace(cx);
        self.hovered_tooltip = None;
        self.grow = self.screen == AppScreen::Starter;
        self.screen = AppScreen::Workspace;

        self.start_vault_watcher(canonical.clone(), cx);
        self.start_recovery(cx);
        self.rebuild_knowledge_async(cx);
        cx.notify();
        true
    }

    pub fn pick_vault_folder_dialog(&mut self, cx: &mut Context<Self>) {
        self.ask_for_folder("Abrir una carpeta como bóveda", cx, |shell, folder, cx| {
            shell.open_vault_path(folder, false, cx);
        });
    }

    /// Inicia el `VaultWatcher` (`notify`) en un hilo de fondo y escucha eventos sin bloquear la UI.
    fn start_vault_watcher(&mut self, vault_root: PathBuf, cx: &mut Context<Self>) {
        self.watcher_gen = self.watcher_gen.wrapping_add(1);
        let current_gen = self.watcher_gen;
        self.vault_watcher = None;

        let (watcher, rx) = match VaultWatcher::start(vault_root.clone()) {
            Ok(pair) => pair,
            Err(err) => {
                self.explorer.status_notice =
                    Some(format!("File watcher inactivo: {err}"));
                return;
            }
        };
        self.vault_watcher = Some(watcher);

        let rx = Arc::new(Mutex::new(rx));
        cx.spawn(async move |this, cx| {
            loop {
                let rx_bg = Arc::clone(&rx);
                let signal = cx
                    .background_executor()
                    .spawn(async move {
                        let Ok(guard) = rx_bg.lock() else {
                            return None;
                        };
                        match guard.recv() {
                            Ok(mut changed) => {
                                while let Ok(more) = guard.try_recv() {
                                    changed.extend(more);
                                }
                                Some(changed)
                            }
                            Err(_) => None,
                        }
                    })
                    .await;

                match signal {
                    None => break,
                    Some(changed) if changed.is_empty() => continue,
                    Some(changed) => {
                        let params = this
                            .update(cx, |shell, cx| {
                                if shell.watcher_gen != current_gen {
                                    return None;
                                }
                                changed.into_iter().for_each(|path| shell.note_changed(path, cx));
                                Some((shell.explorer.sort_order, shell.config.settings.show_all_types))
                            })
                            .ok()
                            .flatten();

                        let Some((sort_order, all_types)) = params else {
                            break;
                        };

                        let scan_root = vault_root.clone();
                        let rescanned = cx
                            .background_executor()
                            .spawn(async move {
                                scan_vault_with_inventory(&scan_root, sort_order, true, all_types)
                            })
                            .await;

                        let _ = this.update(cx, |shell, cx| {
                            if shell.watcher_gen != current_gen {
                                return;
                            }
                            if let Ok((new_tree, files)) = rescanned {
                                shell.explorer.tree = new_tree;
                                shell.set_files(files);
                                for gone in shell.layout.reload_clean_tabs_from_disk() {
                                    shell.forget_file(&gone);
                                }
                                shell.reload_boards(cx);
                                shell.reload_pdfs(cx);
                                shell.rebuild_knowledge_async(cx);
                                cx.notify();
                            }
                        });
                    }
                }
            }
        })
        .detach();
    }

    fn refresh_explorer_tree(&mut self, cx: &mut Context<Self>) {
        let all_types = self.config.settings.show_all_types;
        if let Some(files) = list_vault(&mut self.explorer, all_types) {
            self.set_files(files);
        }
        self.rebuild_knowledge_async(cx);
    }

    fn close_all_popups(&mut self) {
        if self.settings_ui.picks_cards() {
            self.settings_ui.close_picker();
        }
        self.popup_menu = None;
        self.starter.menu = false;
        self.explorer.context_menu = None;
        self.knowledge.sort_menu = None;
    }

    // --- Operaciones del File Explorer (Fase 2) ---

    pub fn explorer_toggle_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_all_popups();
        if self.explorer.expanded_folders.contains(&path) {
            self.explorer.expanded_folders.remove(&path);
        } else {
            self.explorer.expanded_folders.insert(path.clone());
        }
        self.explorer.selected_path = Some(path);
        cx.notify();
    }

    pub fn explorer_toggle_collapse_all(&mut self, cx: &mut Context<Self>) {
        self.close_all_popups();
        if self.explorer.any_folder_expanded() {
            self.explorer.expanded_folders.clear();
        } else {
            let mut all = Vec::new();
            FileTreeNode::collect_folder_paths(&self.explorer.tree, &mut all);
            self.explorer.expanded_folders.extend(all);
        }
        cx.notify();
    }

    pub fn show_sort_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let current = self.explorer.sort_order;
        let item = |&order: &SortOrder| popup_menu::MenuItem::new(order.label(), None, move |shell, _, cx| shell.explorer_set_sort_order(order, cx)).checked(order == current);
        let mut items: Vec<_> = SortOrder::ALL.iter().map(|order| Some(item(order))).collect();
        items.insert(4, None);
        items.insert(2, None);
        self.show_menu(position, items, cx);
    }

    pub fn toggle_auto_reveal(&mut self, cx: &mut Context<Self>) {
        self.change_settings(cx, |settings| settings.auto_reveal = !settings.auto_reveal);
        self.revealed = None;
        cx.notify();
    }

    /// Nothing is being dragged any more, or something else is.
    pub fn put_down(&mut self) {
        self.leave_drop_place();
        (self.explorer.dragged, self.knowledge.carried) = (Vec::new(), None);
    }

    fn leave_drop_place(&mut self) -> Option<DropPlace> {
        let place = self.explorer.drop_place.take();
        if let Some(DropPlace::Note(tab)) = place
            && let Some(tab) = self.layout.find_tab_by_id(tab)
        {
            tab.editor.drag_leaves();
        }
        place
    }

    /// What letting go here does, for the label under the pointer.
    pub fn drop_label(&self) -> Option<String> {
        match self.explorer.drop_place.as_ref()? {
            DropPlace::Folder(folder) => Some(format!("Mover a \"{}\"", folder.file_name()?.to_string_lossy())),
            DropPlace::Note(_) if self.explorer.dragged.len() > 1 && self.knowledge.carried.is_none() => Some("Insertar enlaces aquí".into()),
            DropPlace::Note(_) => Some("Insertar enlace aquí".into()),
            DropPlace::Board(_) => None,
            DropPlace::Tab(_) => Some("Abrir en esta pestaña".into()),
            DropPlace::Strip(..) => Some("Abrir en una pestaña nueva".into()),
        }
    }

    pub fn dragged_over(&mut self, place: Option<DropPlace>, position: Point<Pixels>, cx: &mut Context<Self>) {
        let taken = match &place {
            // Where one of them does not fit, the folder around takes them.
            Some(DropPlace::Folder(_)) if self.knowledge.carried.is_some() => false,
            Some(DropPlace::Folder(folder)) => self.explorer.dragged.iter().all(|path| explorer_pick::fits(path, folder)),
            Some(DropPlace::Note(_)) => self.explorer.dragged.iter().any(|path| path.is_file()),
            _ => true,
        };
        if !taken {
            return;
        }
        if let Some(DropPlace::Note(tab)) = place
            && let Some(tab) = self.layout.find_tab_by_id(tab)
        {
            tab.editor.drag_over(position);
        }
        if self.explorer.drop_place == place {
            return cx.notify();
        }
        self.leave_drop_place();
        self.explorer.drop_place = place.clone();
        cx.notify();
        let Some(DropPlace::Folder(folder)) = place else { return };
        // It opens even if the drag has left the explorer by then, unless it went over another folder.
        let same = self.explorer.opening.replace(folder.clone()).as_ref() == Some(&folder);
        if same || self.explorer.expanded_folders.contains(&folder) {
            return;
        }
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(crate::file_drag::OPENS_AFTER).await;
            shell
                .update(cx, |shell, cx| {
                    if cx.has_active_drag() && shell.explorer.opening.as_ref() == Some(&folder) {
                        shell.explorer.expanded_folders.insert(folder);
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    pub fn drop_files(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.explorer.opening = None;
        let (paths, carried) = (std::mem::take(&mut self.explorer.dragged), self.knowledge.carried.take());
        let Some(place) = self.leave_drop_place() else { return };
        cx.notify();
        match place {
            DropPlace::Folder(folder) => {
                let closed = !self.explorer.expanded_folders.contains(&folder) && self.explorer.vault_root.as_ref() != Some(&folder);
                let several = paths.len() > 1;
                self.move_all(paths, &folder, cx);
                if several && closed {
                    self.explorer.picks.rows.clear();
                }
            }
            DropPlace::Tab(_) | DropPlace::Strip(..) => match carried {
                Some(carried) => self.drop_on_tabs(carried.into_tabs(), place, cx, |shell, item, new_tab, cx| shell.open_bookmark(&item, new_tab, cx)),
                None => {
                    let files = paths.into_iter().filter(|path| path.is_file()).collect();
                    self.drop_on_tabs(files, place, cx, Self::explorer_open_file);
                }
            },
            DropPlace::Board(_) if carried.is_some() => {}
            DropPlace::Board(id) => self.drop_on_board(id, paths, window.mouse_position(), cx),
            DropPlace::Note(id) => {
                let Some(tab) = self.layout.find_tab_by_id(id) else { return };
                let links = self.dropped_links(&paths, carried.as_ref(), tab.file_path.as_deref());
                if links.is_empty() {
                    return;
                }
                if let Some(tab) = self.layout.find_tab_by_id_mut(id) {
                    if let Some((line, byte)) = tab.editor.hit_test(window.mouse_position()) {
                        tab.editor.doc.set_cursor_line_byte(line, byte, false);
                    }
                    tab.editor.doc.insert_text(&links.join("\n"));
                }
                self.note_edited(id, cx);
                self.layout.select_tab_by_id(id);
                self.note_takes_keys();
            }
        }
    }

    pub fn explorer_set_sort_order(&mut self, order: SortOrder, cx: &mut Context<Self>) {
        self.explorer.sort_order = order;
        self.config.sort_order = order;
        let _ = self.config.save();
        self.refresh_explorer_tree(cx);
        cx.notify();
    }

    pub fn explorer_reveal_active_file(&mut self, cx: &mut Context<Self>) {
        self.close_all_popups();
        if let Some(active_path) = self.layout.active_file_path().map(Path::to_path_buf) {
            self.explorer.show(active_path, cx);
            cx.notify();
        }
    }

    /// The first tooltip takes a second; going from row to row shows the next one at once.
    pub fn explorer_row_hovered(&mut self, path: &Path, over: bool, cx: &mut Context<Self>) {
        use std::time::{Duration, Instant};
        let explorer = &mut self.explorer;
        if !over {
            if explorer.under_pointer.as_deref() == Some(path) {
                explorer.under_pointer = None;
            }
            if explorer.tip.as_deref() == Some(path) {
                explorer.tip = None;
                explorer.tip_left = Some(Instant::now());
                cx.notify();
            }
            return;
        }
        explorer.under_pointer = Some(path.to_path_buf());
        let next = explorer.tip.is_some() || explorer.tip_left.is_some_and(|left| left.elapsed() < Duration::from_millis(100));
        if next {
            explorer.tip = Some(path.to_path_buf());
            return cx.notify();
        }
        let path = path.to_path_buf();
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            shell
                .update(cx, |shell, cx| {
                    if shell.explorer.under_pointer.as_ref() == Some(&path) {
                        shell.explorer.tip = Some(path);
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    pub fn explorer_open_file(
        &mut self,
        path: PathBuf,
        in_new_tab: bool,
        cx: &mut Context<Self>,
    ) {
        self.close_all_popups();
        self.finish_name_edit(cx);
        self.editing_search = false;
        if open_explorer_note(
            &mut self.layout, self.explorer.vault_root.as_deref(), path.clone(), in_new_tab,
        ) {
            self.explorer.selected_path = Some(path);
            cx.notify();
        } else if let Some(tab) = self.layout.active_tab().filter(|tab| tab.is_dirty()) {
            self.explorer.status_notice = Some(format!("No se pudo guardar «{}». La pestaña sigue abierta.", tab.title));
            cx.notify();
        }
    }

    pub fn explorer_open_file_to_right(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.finish_name_edit(cx);
        self.editing_search = false;
        let Some(root) = self.explorer.vault_root.as_deref() else {
            return;
        };
        if !path.is_file() {
            return;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Nota".into());
        let content = crate::workspace_state::read_note(&path);
        self.explorer.selected_path = Some(path.clone());
        self.layout
            .open_file_to_the_right(path, rel, title, content, ViewMode::LivePreview);
        cx.notify();
    }

    // --- Editor, Auto-guardado, Título Inline, Breadcrumbs e Historial (Fase 3) ---

    fn save_tab_immediately(&mut self, tab_id: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) else {
            return;
        };
        let Some(path) = tab.file_path.clone() else {
            return;
        };
        match write_note(tab, true) {
            Ok(None) => return,
            Ok(Some(content)) => {
                self.layout.sync_same_file_tabs(tab_id, &path, &content);
                if self.vault_watcher.is_none() {
                    self.note_changed(path, cx);
                    self.rebuild_knowledge_async(cx);
                }
            }
            Err(err) => {
                self.explorer.status_notice = Some(format!("No se pudo guardar {}: {err}", path.display()));
            }
        }
        cx.notify();
    }

    fn unlink_tab(&mut self, tab_id: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) {
            tab.link = None;
        }
        self.knowledge.lit_link = None;
        cx.notify();
    }

    fn flush_tab_before_close(&mut self, tab_id: usize) -> bool {
        let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) else {
            return true;
        };
        if !tab.is_dirty() {
            return true;
        }
        let generation = tab.file_path.as_ref().and_then(|path| self.autosave_gen.get(path));
        let mut write_guard = generation.map(|generation| generation.lock().unwrap_or_else(|err| err.into_inner()));
        if let Some(generation) = &mut write_guard {
            **generation = generation.wrapping_add(1);
        }
        if flush_note(tab, false) {
            true
        } else {
            self.explorer.status_notice = Some(format!("No se pudo guardar «{}». La pestaña sigue abierta.", tab.title));
            false
        }
    }

    fn schedule_autosave(&mut self, tab_id: usize, path: PathBuf, cx: &mut Context<Self>) {
        let generation = self.autosave_gen.entry(path.clone()).or_default().clone();
        let next_gen = {
            let mut current = generation.lock().unwrap_or_else(|err| err.into_inner());
            *current = current.wrapping_add(1);
            *current
        };

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(AUTOSAVE_DEBOUNCE_MS))
                .await;

            let payload = this
                .update(cx, |shell, _| {
                    if *generation.lock().unwrap_or_else(|err| err.into_inner()) != next_gen {
                        return None;
                    }
                    let tab = shell.layout.find_tab_by_id_mut(tab_id)?;
                    if tab.file_path.as_deref() != Some(path.as_path()) || !tab.editor.doc.is_dirty()
                    {
                        return None;
                    }
                    let rev = tab.editor.doc.revision();
                    Some((tab.editor.doc.text(), rev))
                })
                .ok()
                .flatten();

            let Some((content, expected_rev)) = payload else {
                return;
            };

            let write_path = path.clone();
            let write_content = content.clone();
            let writer_generation = generation.clone();
            let write_res = cx
                .background_executor()
                .spawn(async move {
                    let current = writer_generation.lock().unwrap_or_else(|err| err.into_inner());
                    (*current == next_gen).then(|| std::fs::write(&write_path, &write_content))
                })
                .await;

            let _ = this.update(cx, |shell, cx| {
                let Some(write_res) = write_res else { return };
                if *generation.lock().unwrap_or_else(|err| err.into_inner()) != next_gen {
                    return;
                }
                match write_res {
                    Ok(()) => {
                        if let Some(tab) = shell.layout.find_tab_by_id_mut(tab_id) {
                            if tab.editor.doc.revision() == expected_rev {
                                tab.editor.doc.mark_saved();
                            }
                        }
                        shell.layout.sync_same_file_tabs(tab_id, &path, &content);
                        if shell.vault_watcher.is_none() {
                            shell.note_changed(path.clone(), cx);
                            shell.rebuild_knowledge_async(cx);
                        }
                    }
                    Err(err) => {
                        shell.explorer.status_notice =
                            Some(format!("Error al auto-guardar: {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn travel(&mut self, group_id: usize, back: bool, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.finish_name_edit(cx);
        let Some(id) = self.layout.find_group(group_id).and_then(|g| g.active()).map(|tab| tab.id) else {
            return;
        };
        if !self.flush_tab_before_close(id) {
            cx.notify();
            return;
        }
        let Some(root) = self.explorer.vault_root.clone() else {
            return;
        };
        if self.layout.travel(group_id, back, &root) {
            if let Some(p) = self.layout.active_file_path().map(Path::to_path_buf) {
                self.explorer.selected_path = Some(p);
            }
            cx.notify();
        }
    }

    fn reveal_folder_in_explorer(&mut self, folder_path: PathBuf, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.show_panel(Panel::Files, cx);
        self.explorer.expanded_folders.insert(folder_path.clone());
        self.explorer_point_at(folder_path, cx);
    }

    fn toggle_pane_view_mode(
        &mut self,
        group_id: usize,
        open_in_split: bool,
        cx: &mut Context<Self>,
    ) {
        self.close_all_popups();
        self.finish_name_edit(cx);
        if open_in_split {
            let split_info = self.layout.find_group(group_id).and_then(|g| g.active()).and_then(|t| {
                let path = t.file_path.clone()?;
                let rel = t.relative_path.as_ref()?.to_string();
                let title = t.title.to_string();
                let content = t.editor.doc.text();
                let target_mode = t.view_mode.toggle();
                Some((path, rel, title, content, target_mode))
            });
            if let Some((path, rel, title, content, mode)) = split_info {
                self.layout.focus_group(group_id);
                let from = self.layout.active_tab().map(|tab| (tab.id, tab.source));
                self.layout
                    .open_file_to_the_right(path, rel, title, content, mode);
                if let Some(((from, source), new)) = from.zip(self.layout.active_tab_mut()) {
                    new.source = source;
                    let new = new.id;
                    self.layout.link_tabs(new, from);
                }
                cx.notify();
                return;
            }
        }
        self.layout.toggle_group_view_mode(group_id);
        cx.notify();
    }

    /// What a press on something other than text does.
    fn editor_click(&mut self, tab_id: usize, click: EditorClick, place: LinkPlace, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) else { return };
        let path = tab.file_path.clone();
        match click {
            EditorClick::Link(target) => self.follow_to(path.as_deref(), &target, place, cx),
            EditorClick::Task(line) => self.toggle_reading_task(tab_id, line, cx),
            EditorClick::Fold(line) => tab.editor.toggle_fold(line),
            EditorClick::Copy(line) => {
                if let Some(code) = tab.editor.code_at(line) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
                }
            }
            // The editor takes it by itself.
            EditorClick::Handle(_) => {}
            EditorClick::Image(_, image) => return self.open_viewer(tab_id, image, cx),
            EditorClick::Changed => return self.note_edited(tab_id, cx),
            EditorClick::AddRow(line) | EditorClick::AddColumn(line) => {
                let changed = tab.editor.grow_table(line, matches!(click, EditorClick::AddColumn(_)));
                if let Some(path) = path.filter(|_| changed) {
                    self.schedule_autosave(tab_id, path, cx);
                }
            }
        }
        cx.notify();
    }

    fn toggle_reading_task(&mut self, tab_id: usize, line_idx: usize, cx: &mut Context<Self>) {
        let changed_path = if let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) {
            if tab.editor.doc.toggle_task_checkbox_on_line(line_idx) {
                tab.editor.ensure_syntax_up_to_date();
                tab.file_path.clone()
            } else {
                None
            }
        } else {
            None
        };
        if let Some(path) = changed_path {
            self.schedule_autosave(tab_id, path, cx);
            cx.notify();
        }
    }

    fn jump_to_outline_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.note_takes_keys();
        let note = self.outline_note();
        if let Some(tab) = note.and_then(|id| self.layout.find_tab_by_id_mut(id)) {
            if tab.view_mode == ViewMode::Reading {
                tab.editor.seek_line(line);
                return cx.notify();
            }
            tab.editor.light_lines(line..line + 1);
            cx.notify();
        }
    }

    // --- Fase 4: Quick Switcher (Ctrl+O), Command Palette (Ctrl+P) y Búsqueda Global (Ctrl+Shift+F) ---

    pub fn open_global_search(&mut self, cx: &mut Context<Self>) {
        if self.screen != AppScreen::Workspace {
            return;
        }
        self.close_all_popups();
        self.prompt = None;
        self.active_modal = None;
        self.finish_name_edit(cx);
        self.show_panel(Panel::Search, cx);
        self.editing_search = true;
        self.note_takes_keys();
        self.reset_caret_blink(cx);
        self.knowledge.filter_focused = None;
        self.global_search.field.select_all();
        self.take_focus = true;
        cx.notify();
    }

    pub fn activate_palette_command(
        &mut self,
        command: CommandDescriptor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(action) = command.action() {
            window.dispatch_action(action, cx);
        } else {
            self.execute_command(command.id, cx);
        }
    }

    /// What follows any change to the text of a note.
    fn note_edited(&mut self, tab_id: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.layout.find_tab_by_id_mut(tab_id) {
            // Drawing with the marks of an older text would cut it at the wrong places.
            tab.editor.ensure_syntax_up_to_date();
        }
        self.refresh_find(tab_id);
        self.link_text_changed();
        self.reset_caret_blink(cx);
        if let Some(tab) = self.layout.find_tab_by_id(tab_id)
            && let Some(path) = tab.file_path.clone()
        {
            let content = tab.editor.doc.text();
            self.layout.sync_same_file_tabs(tab_id, &path, &content);
            self.schedule_autosave(tab_id, path, cx);
        }
        cx.notify();
    }

    /// Whether a command has something to work on now.
    pub(super) fn offers(&self, command: CommandId) -> bool {
        if command.plugin().is_some_and(|id| !self.plugin_on(id)) {
            return false;
        }
        let tab = self.layout.active_tab().filter(|_| self.active_tab_is_editable());
        match command {
            CommandId::Edit(EditCommand::Table(command)) => tab.and_then(|tab| tab.editor.table_place()).is_some_and(|((row, column), (rows, columns))| match command {
                TableCommand::RowUp => row > 0,
                TableCommand::RowDown => row + 1 < rows,
                TableCommand::ColumnLeft => column > 0,
                TableCommand::ColumnRight => column + 1 < columns,
                _ => true,
            }),
            // A cell holds a single line.
            CommandId::Edit(
                EditCommand::Blockquote | EditCommand::BulletList | EditCommand::NumberedList | EditCommand::CycleList | EditCommand::ChecklistStatus
                | EditCommand::InsertCallout | EditCommand::InsertCodeBlock,
            ) => tab.is_some_and(|tab| !tab.editor.in_table()),
            CommandId::CloseOthersInGroup | CommandId::CloseOthers => !self.tabs_closed_by(command).is_empty(),
            CommandId::FindInNote => self.layout.active_tab().is_some_and(|tab| matches!(tab.kind, TabKind::GraphView | TabKind::LocalGraph) || tab.file_path.is_some()),
            CommandId::BookmarkTab | CommandId::TogglePin => self.layout.active_tab().is_some_and(|tab| tab.kind != TabKind::Empty),
            CommandId::Edit(EditCommand::ClearFormatting) => tab.is_some_and(|tab| tab.editor.doc.has_selection()),
            CommandId::RenameHeading | CommandId::ExtractHeading => self.heading_at_caret().is_some(),
            CommandId::ExtractSelection => self.extractable(false).is_some(),
            CommandId::StepDaily(_) => self.is_daily(),
            CommandId::JumpToGroup => self.layout.active_tab().is_some_and(|tab| self.boards.contains_key(&tab.id)),
            CommandId::CardToFile => self.picked_text_card().is_some(),
            CommandId::FocusPane(toward) => self.layout.beside(toward).is_some(),
            CommandId::SelectTab(number) if number < 9 => self.layout.find_group(self.layout.active_group_id).is_some_and(|group| group.tabs.len() >= usize::from(number)),
            CommandId::Unbookmark => self.layout.active_file_path().is_some_and(|path| self.is_bookmarked(path)),
            CommandId::AnimateGraph => self.layout.active_tab().is_some_and(|tab| tab.kind == TabKind::GraphView),
            CommandId::ShowTrash => self.config.settings.trash == rustdian_core::TrashKind::Vault,
            CommandId::FollowLink(_) => tab.is_some_and(|tab| tab.editor.link_at_caret().is_some()),
            _ if command.needs_editor() => tab.is_some(),
            _ => !command.needs_note() || self.layout.active_file_path().is_some(),
        }
    }

    /// Shows what the active tab has in a second pane.
    fn split_view(&mut self, axis: SplitAxis, cx: &mut Context<Self>) {
        if let Some(tab) = self.layout.active_tab().map(|tab| tab.id) {
            self.split_tab(tab, axis, cx);
        }
    }

    fn split_tab(&mut self, source: usize, axis: SplitAxis, cx: &mut Context<Self>) {
        let Some(kind) = self.layout.find_tab_by_id(source).map(|tab| tab.kind) else { return };
        if !self.flush_tab_before_close(source) {
            return;
        }
        let note = match kind {
            TabKind::Panel(panel) => self.panel_path(panel),
            _ => None,
        };
        if let Some(id) = self.layout.split_tab(source, axis) {
            self.knowledge.copy_view(source, id);
            self.knowledge.set_viewed(note.map(|note| (id, kind, note)).into_iter().collect());
        }
        cx.notify();
    }

    /// Changes the panes. A sidebar that is left without tabs closes.
    fn change_layout(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut WorkspaceLayout)) {
        let empty = |layout: &WorkspaceLayout| [Zone::Left, Zone::Right].map(|side| layout.is_side_empty(side));
        let before = empty(&self.layout);
        change(&mut self.layout);
        let now = empty(&self.layout);
        if now[0] && !before[0] && self.layout.left_sidebar_open {
            self.toggle_left_sidebar(cx);
        }
        if now[1] && !before[1] && self.layout.right_sidebar_open {
            self.toggle_right_sidebar(cx);
        }
        cx.notify();
    }

    fn show_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        let zone = self.layout.show_panel(panel);
        match zone {
            Zone::Left if !self.layout.left_sidebar_open => self.toggle_left_sidebar(cx),
            Zone::Right if !self.layout.right_sidebar_open => self.toggle_right_sidebar(cx),
            _ => {}
        }
        if let Some(group) = self.layout.panel_tab_id(panel).and_then(|tab| self.layout.find_group(self.layout.group_of_tab(tab)?)) {
            let at = group.tabs[..group.active_tab].iter().filter(|tab| self.tab_on(tab)).count();
            scroll_handle(("side-tabs", group.id), cx).scroll_to_item(at);
        }
        cx.notify();
    }

    fn go_to_panel(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.show_panel(panel, cx);
        self.panel_takes_keys(panel, cx);
    }

    fn panel_takes_keys(&mut self, panel: Panel, cx: &mut Context<Self>) {
        match panel {
            Panel::Files => self.explorer_takes_keys(cx),
            Panel::Search => self.open_global_search(cx),
            _ => self.tree_takes_keys(panel, cx),
        }
    }

    /// Whether the part of the application that a tab belongs to is on.
    fn tab_on(&self, tab: &crate::workspace_state::TabItem) -> bool {
        !matches!(tab.kind, TabKind::Panel(panel) if !self.plugin_on(panel.plugin()))
    }

    /// The width that a panel has now.
    fn panel_width(&self, panel: Panel) -> f32 {
        let group = self.layout.panel_tab_id(panel).and_then(|tab| self.layout.group_of_tab(tab));
        match group.and_then(|group| self.layout.zone_of(group)) {
            Some(Zone::Left) => self.layout.left_sidebar_width,
            Some(Zone::Right) => self.layout.right_sidebar_width,
            _ => group.and_then(|group| self.tab_drop.widths.borrow().get(&group).copied()).map_or(300., f32::from),
        }
    }

    fn run_edit(&mut self, command: EditCommand, cx: &mut Context<Self>) {
        if !self.offers(CommandId::Edit(command)) {
            return;
        }
        let Some(tab) = self.layout.active_tab() else { return };
        let visible_start = self.properties_line_count(tab);
        let Some(tab) = self.layout.active_tab_mut() else { return };
        let body_start = tab.editor.doc.first_char_after_lines(visible_start);
        let id = tab.id;
        if tab.editor.run(command, body_start, !tab.source) {
            self.note_edited(id, cx);
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn show_caret_menu(&mut self, menu: CommandId, theme: &AppTheme, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab() else { return };
        let Some(position) = tab.editor.position_of(tab.editor.doc.cursor_line_col(), theme, window) else { return };
        if menu == CommandId::TextMenu {
            return self.show_text_menu(point(position.left(), position.center().y), None, cx);
        }
        let icons = [
            ObsidianIcon::Type,
            ObsidianIcon::Heading1,
            ObsidianIcon::Heading2,
            ObsidianIcon::Heading3,
            ObsidianIcon::Heading4,
            ObsidianIcon::Heading5,
            ObsidianIcon::Heading6,
        ];
        let items = icons.into_iter().zip(0u8..).map(|(icon, level)| {
            let label = if level == 0 { "Sin encabezado".to_owned() } else { format!("Encabezado {level}") };
            Some(popup_menu::MenuItem::new(label, Some(icon), move |shell, _, cx| shell.run_edit(EditCommand::Heading(level), cx)))
        });
        self.show_menu(position.origin, items.collect(), cx);
    }

    fn follow_link_at_caret(&mut self, place: LinkPlace, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab() else { return };
        let Some(target) = tab.editor.link_at_caret() else { return };
        let source = tab.file_path.clone();
        self.follow_to(source.as_deref(), &target, place, cx);
    }

    pub(super) fn follow_to(&mut self, source: Option<&Path>, target: &rustdian_editor::LinkTarget, place: LinkPlace, cx: &mut Context<Self>) {
        let behind = (place == LinkPlace::NewTab && !self.layout.focus_new_tabs).then(|| self.layout.active_tab().map(|tab| tab.id)).flatten();
        if matches!(target, rustdian_editor::LinkTarget::Note(_)) {
            let group = self.layout.active_group_id;
            match place {
                LinkPlace::Here => {}
                LinkPlace::NewTab => self.layout.new_tab_beside(group),
                LinkPlace::Right => self.layout.split_group(group, SplitAxis::Vertical),
            }
        }
        self.follow_link(source, target, cx);
        if let Some(tab) = behind {
            self.layout.select_tab_by_id(tab);
        }
    }

    /// The tabs around the active one, or all of its group.
    fn tabs_closed_by(&self, command: CommandId) -> Vec<usize> {
        let group = self.layout.active_group_id;
        let active = self.layout.active_tab().map(|tab| tab.id);
        let closes = |tab: &&crate::workspace_state::TabItem| match command {
            CommandId::CloseGroup => self.layout.group_of_tab(tab.id) == Some(group),
            CommandId::CloseOthersInGroup => Some(tab.id) != active && !tab.pinned && self.layout.group_of_tab(tab.id) == Some(group),
            _ => Some(tab.id) != active && !tab.pinned,
        };
        let tabs: Vec<_> = match command {
            CommandId::CloseGroup | CommandId::CloseOthersInGroup => self.layout.tabs(),
            _ => self.layout.center_tabs(),
        };
        tabs.into_iter().filter(closes).map(|tab| tab.id).collect()
    }

    fn close_tabs(&mut self, ids: Vec<usize>, cx: &mut Context<Self>) {
        for id in ids {
            if !self.flush_tab_before_close(id) {
                break;
            }
            let place = self.layout.group_of_tab(id).and_then(|group| {
                Some((group, self.layout.find_group(group)?.tabs.iter().position(|tab| tab.id == id)?))
            });
            if let Some((group, at)) = place {
                self.finish_property_edit(cx);
                self.change_layout(cx, |layout| layout.close_tab(group, at));
            }
        }
        cx.notify();
    }

    fn copy_active_path(&mut self, full: bool, cx: &mut Context<Self>) {
        let Some(path) = self.layout.active_file_path() else { return };
        let relative = self.explorer.vault_root.as_deref().and_then(|root| path.strip_prefix(root).ok());
        let path = if full { path } else { relative.unwrap_or(path) };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.to_string_lossy().into_owned()));
    }

    fn execute_command(&mut self, cmd: CommandId, cx: &mut Context<Self>) {
        if cmd.plugin().is_some_and(|id| !self.plugin_on(id)) {
            return;
        }
        self.close_previews();
        match cmd {
            CommandId::Edit(command) => self.run_edit(command, cx),
            CommandId::FindInNote if self.layout.active_tab().is_some_and(|tab| matches!(tab.kind, TabKind::GraphView | TabKind::LocalGraph)) => {
                self.graph_task = Some(cmd);
                cx.notify();
            }
            CommandId::FindInNote if self.find_in_pdf(None, cx) => {}
            CommandId::FindInNote => self.open_find(false, cx),
            CommandId::ReplaceInNote => self.open_find(true, cx),
            CommandId::ToggleSource | CommandId::ToggleFold | CommandId::CursorAbove | CommandId::CursorBelow | CommandId::FoldMore | CommandId::FoldLess | CommandId::FoldAll | CommandId::UnfoldAll => {
                if let Some(tab) = self.layout.active_tab_mut() {
                    match cmd {
                        CommandId::ToggleSource => tab.source = !tab.source,
                        CommandId::ToggleFold => tab.editor.toggle_fold(tab.editor.doc.cursor_line_col().line),
                        CommandId::CursorAbove | CommandId::CursorBelow => tab.editor.add_cursor(cmd == CommandId::CursorBelow),
                        CommandId::FoldMore => tab.editor.fold_around(true),
                        CommandId::FoldLess => tab.editor.fold_around(false),
                        CommandId::FoldAll => tab.editor.fold_all(),
                        _ => tab.editor.unfold_all(),
                    }
                }
                cx.notify();
            }
            CommandId::SelectTab(number) => {
                let group = self.layout.active_group_id;
                let last = self.layout.find_group(group).map_or(0, |group| group.tabs.len().saturating_sub(1));
                self.layout.select_tab(group, if number == 9 { last } else { usize::from(number) - 1 });
                cx.notify();
            }
            CommandId::TogglePin => {
                if let Some(tab) = self.layout.active_tab().map(|tab| tab.id) {
                    self.layout.toggle_pin(tab);
                }
                cx.notify();
            }
            CommandId::ToggleStackedTabs => {
                self.layout.toggle_tab_stack(self.layout.active_group_id);
                cx.notify();
            }
            CommandId::ToggleLineNumbers => {
                self.change_settings(cx, |settings| settings.line_numbers = !settings.line_numbers);
            }
            CommandId::IncreaseFont => self.step_font(true, cx),
            CommandId::DecreaseFont => self.step_font(false, cx),
            CommandId::CopyPath => self.copy_active_path(false, cx),
            CommandId::CopyFullPath => self.copy_active_path(true, cx),
            CommandId::OpenWithDefaultApp => {
                if let Some(path) = self.layout.active_file_path() {
                    cx.open_with_system(path);
                }
            }
            CommandId::ShowInFolder => {
                if let Some(path) = self.layout.active_file_path() {
                    cx.reveal_path(path);
                }
            }
            CommandId::EditTitle => {
                if let Some(path) = self.layout.active_file_path().map(Path::to_path_buf) {
                    self.edit_active_title(&path, cx);
                }
            }
            CommandId::OpenQuickSwitcher => self.open_prompt(PromptKind::Files, cx),
            CommandId::OpenCommandPalette => self.open_prompt(PromptKind::Commands, cx),
            CommandId::OpenGlobalSearch => {
                self.open_global_search(cx);
                self.global_search.suggestion = Some(0);
            }
            CommandId::CreateNewNote => {
                self.layout.new_tab_beside(self.layout.active_group_id);
                self.explorer_create_note(None, cx);
            }
            CommandId::NewNoteHere => self.explorer_create_note(None, cx),
            CommandId::NewNoteRight => {
                self.layout.split_group(self.layout.active_group_id, SplitAxis::Vertical);
                self.explorer_create_note(None, cx);
            }
            CommandId::NewCanvas => self.create_board(None, cx),
            CommandId::JumpToGroup => self.jump_to_group(cx),
            CommandId::CardToFile => self.convert_picked_card(cx),
            CommandId::OpenToday => self.open_today(cx),
            CommandId::OpenRandom => self.open_random_note(cx),
            CommandId::NewUnique => self.create_unique_note(cx),
            CommandId::UniqueLink => self.insert_unique_link(cx),
            CommandId::ManageLayouts => self.manage_layouts(cx),
            CommandId::SaveLayout => self.save_layout(cx),
            CommandId::LoadLayout => self.open_prompt(PromptKind::Layout { save_first: false }, cx),
            CommandId::SaveAndLoadLayout => self.open_prompt(PromptKind::Layout { save_first: true }, cx),
            CommandId::ShowFootnotes => self.go_to_panel(Panel::Footnotes, cx),
            CommandId::OpenRecovery => self.open_recovery(false, cx),
            CommandId::StepDaily(forward) => self.step_daily(forward, cx),
            CommandId::InsertTemplate => self.choose_template(cx),
            CommandId::InsertDate => self.insert_now(false, cx),
            CommandId::InsertTime => self.insert_now(true, cx),
            CommandId::FollowLink(place) => self.follow_link_at_caret(place, cx),
            CommandId::FocusEditor => {
                self.note_takes_keys();
                cx.notify();
            }
            CommandId::RenameHeading => self.ask_heading_name(cx),
            CommandId::ExtractHeading => self.choose_extract(true, cx),
            CommandId::ExtractSelection => self.choose_extract(false, cx),
            CommandId::HeadingMenu | CommandId::TextMenu => {
                self.caret_menu = Some(cmd);
                cx.notify();
            }
            CommandId::FocusPane(toward) => {
                if let Some(group) = self.layout.beside(toward) {
                    self.layout.focus_group(group);
                    cx.notify();
                }
            }
            CommandId::CloseGroup | CommandId::CloseOthersInGroup | CommandId::CloseOthers => self.close_tabs(self.tabs_closed_by(cmd), cx),
            CommandId::ToggleDefaultMode => {
                self.change_settings(cx, |settings| settings.open_in_reading = !settings.open_in_reading);
                let text = match self.config.settings.open_in_reading {
                    true => "El modo de visualización por defecto ha sido cambiado a modo lectura.",
                    false => "Cambió el modo de visualización por defecto a modo editor.",
                };
                self.notice(text, cx);
            }
            CommandId::FoldProperties => {
                if let Some(tab) = self.layout.active_tab() {
                    let id = tab.id;
                    self.fold_properties(id, !self.knowledge.properties_folded.contains(&id), cx);
                }
            }
            CommandId::CreateNewFolder => self.explorer_create_folder(None, cx),
            CommandId::NewTab => {
                self.layout.new_tab_in(self.layout.active_group_id);
                cx.notify();
            }
            CommandId::CloseTab => {
                if let Some(tab_id) = self.layout.active_tab().map(|tab| tab.id)
                    && self.flush_tab_before_close(tab_id)
                {
                    self.layout.close_active_tab();
                }
                cx.notify();
            }
            CommandId::NextTab | CommandId::PreviousTab => {
                self.layout.cycle_tabs(cmd == CommandId::NextTab);
                cx.notify();
            }
            CommandId::ReopenTab => {
                self.layout.reopen_closed_tab();
                cx.notify();
            }
            CommandId::SaveActiveNote => {
                if let Some(tab_id) = self.layout.active_tab().map(|t| t.id) {
                    self.save_tab_immediately(tab_id, cx);
                }
            }
            CommandId::ToggleViewMode => {
                self.toggle_pane_view_mode(self.layout.active_group_id, false, cx);
            }
            CommandId::SplitVertical => {
                self.split_view(SplitAxis::Vertical, cx);
            }
            CommandId::SplitHorizontal => self.split_view(SplitAxis::Horizontal, cx),
            CommandId::ToggleLeftSidebar => self.toggle_left_sidebar(cx),
            CommandId::ToggleRightSidebar => self.toggle_right_sidebar(cx),
            CommandId::ToggleRibbon => self.toggle_ribbon(cx),
            CommandId::OpenGraphView => self.open_graph(cx),
            CommandId::OpenLocalGraph => {
                if let Some(path) = self.layout.active_file_path().map(Path::to_path_buf) {
                    self.open_local_graph(path, cx);
                }
            }
            CommandId::ShowBacklinks => self.go_to_panel(Panel::Backlinks, cx),
            CommandId::ShowOutgoing => self.go_to_panel(Panel::OutgoingLinks, cx),
            CommandId::ShowTags => self.go_to_panel(Panel::Tags, cx),
            CommandId::ShowOutline => self.go_to_panel(Panel::Outline, cx),
            CommandId::ShowAllProperties => self.go_to_panel(Panel::AllProperties, cx),
            CommandId::ShowFileProperties => self.go_to_panel(Panel::FileProperties, cx),
            CommandId::OpenLinkedBacklinks => self.open_linked_tab(Panel::Backlinks, cx),
            CommandId::OpenLinkedOutgoing => self.open_linked_tab(Panel::OutgoingLinks, cx),
            CommandId::OpenLinkedOutline => self.open_linked_tab(Panel::Outline, cx),
            CommandId::ToggleInlineBacklinks => self.toggle_inline_backlinks(cx),
            CommandId::AddProperty => self.add_property(cx),
            CommandId::AddAlias => self.add_alias(cx),
            CommandId::ClearProperties => self.clear_properties(cx),
            CommandId::CopyUrl => self.copy_url(cx),
            CommandId::SwitchVault => self.open_prompt(PromptKind::Vault, cx),
            CommandId::SwitchTheme => self.open_prompt(PromptKind::Theme, cx),
            CommandId::CloseWindow => {
                self.closing = true;
                cx.notify();
            }
            CommandId::ShowExplorer => self.go_to_panel(Panel::Files, cx),
            CommandId::AttachFile => self.pick_attachments(cx),
            CommandId::BookmarkBlock => self.bookmark_block(cx),
            CommandId::AnimateGraph => {
                self.open_graph(cx);
                self.graph_task = Some(cmd);
                cx.notify();
            }
            CommandId::RevealActiveFile => self.explorer_reveal_active_file(cx),
            CommandId::ToggleReadableLineLength => {
                self.change_settings(cx, |settings| settings.readable_line_length = !settings.readable_line_length);
            }
            CommandId::ToggleTheme => self.toggle_theme(cx),
            CommandId::OpenVaultStarter => self.open_starter(cx),
            CommandId::Reload => {
                if let Some(root) = self.explorer.vault_root.clone() {
                    self.open_vault_path(root, false, cx);
                }
            }
            CommandId::OpenSettings => self.open_settings(cx),
            CommandId::NavigateBack => self.travel(self.layout.active_group_id, true, cx),
            CommandId::NavigateForward => self.travel(self.layout.active_group_id, false, cx),
            CommandId::ShowBookmarks => self.go_to_panel(Panel::Bookmarks, cx),
            CommandId::BookmarkTab => self.bookmark_active_tab(Vec::new(), cx),
            CommandId::BookmarkSearch => self.bookmark_search(cx),
            CommandId::BookmarkHeading => self.bookmark_heading(cx),
            CommandId::BookmarkAllTabs => self.bookmark_tabs(None, cx),
            CommandId::MoveFile | CommandId::MergeFile | CommandId::DuplicateFile | CommandId::DeleteFile | CommandId::Unbookmark => {
                let Some(path) = self.layout.active_file_path().map(Path::to_path_buf) else { return };
                match cmd {
                    CommandId::MoveFile => self.request_move(path, cx),
                    CommandId::MergeFile => self.choose_merge(path, cx),
                    CommandId::DuplicateFile => self.explorer_duplicate(path, cx),
                    CommandId::Unbookmark => self.unbookmark(&path, cx),
                    _ => self.request_delete(path, false, cx),
                }
            }
            CommandId::OpenHelp => self.open_help(cx),
            CommandId::OpenSandbox => self.open_sandbox(cx),
            CommandId::ShowDebugInfo => self.show_debug_info(cx),
            CommandId::ShowTrash => {
                if let Some(root) = &self.explorer.vault_root {
                    let trash = root.join(".trash");
                    if let Err(error) = std::fs::create_dir_all(&trash) {
                        return self.notice(format!("No se pudo abrir la papelera: {error}"), cx);
                    }
                    cx.open_with_system(&trash);
                }
            }
        }
    }

    pub fn explorer_create_note(
        &mut self,
        parent_override: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.close_all_popups();
        let Some(parent_dir) = parent_override.or_else(|| self.new_note_directory()) else {
            if self.explorer.vault_root.is_some() {
                self.explorer.status_notice = Some("La carpeta de destino no está disponible.".into());
                cx.notify();
            } else {
                self.pick_vault_folder_dialog(cx);
            }
            return;
        };
        match create_note(&parent_dir, None) {
            Ok(created) => {
                self.explorer.status_notice = None;
                self.explorer.expand_ancestors_of(&created);
                self.refresh_explorer_tree(cx);
                self.explorer_open_file(created.clone(), false, cx);
                self.edit_active_title(&created, cx);
            }
            Err(err) => {
                self.explorer.status_notice = Some(format!("No se pudo crear la nota: {err}"));
                cx.notify();
            }
        }
    }

    pub fn explorer_create_folder(
        &mut self,
        parent_override: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        self.close_all_popups();
        let Some(parent_dir) = parent_override.or_else(|| self.explorer.target_parent_dir()) else {
            self.pick_vault_folder_dialog(cx);
            return;
        };
        match create_folder(&parent_dir, None) {
            Ok(created) => {
                self.explorer.status_notice = None;
                self.explorer.expand_ancestors_of(&created);
                self.explorer.selected_path = Some(created.clone());
                self.refresh_explorer_tree(cx);
                self.start_name_edit(NamePlace::Explorer, created, None, cx);
            }
            Err(err) => {
                self.explorer.status_notice = Some(format!("No se pudo crear la carpeta: {err}"));
                cx.notify();
            }
        }
    }

    pub fn explorer_duplicate(&mut self, source_path: PathBuf, cx: &mut Context<Self>) {
        self.close_all_popups();
        match duplicate_entry(&source_path) {
            Ok(copy_path) => {
                self.explorer.status_notice = None;
                self.explorer.expand_ancestors_of(&copy_path);
                self.refresh_explorer_tree(cx);
                if copy_path.is_dir() {
                    self.start_name_edit(NamePlace::Explorer, copy_path, None, cx);
                } else {
                    self.explorer_open_file(copy_path.clone(), false, cx);
                    self.edit_active_title(&copy_path, cx);
                }
            }
            Err(err) => {
                self.explorer.status_notice = Some(format!("No se pudo duplicar: {err}"));
                cx.notify();
            }
        }
    }

    pub fn explorer_open_context_menu(
        &mut self,
        target_path: PathBuf,
        is_folder: bool,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.show_explorer_menu(target_path.clone(), is_folder, position, cx);
        self.explorer.context_menu = Some(target_path);
        cx.notify();
    }

    fn active_tab_is_editable(&self) -> bool {
        self.layout.active_tab().is_some_and(|tab| {
            tab.kind == TabKind::MarkdownFile
                && tab.view_mode == ViewMode::LivePreview
        })
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if self.active_modal == Some(ShellModal::Settings) {
            self.handle_settings_key(event, window, cx);
            cx.stop_propagation();
            return;
        }

        if self.viewer.is_some() {
            self.handle_viewer_key(event, cx);
            cx.stop_propagation();
            return;
        }

        if self.debug_info.is_some() {
            if matches!(key, "escape" | "enter") {
                self.debug_info = None;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }

        // 2. Modal `.prompt` (Quick Switcher Ctrl+O / Command Palette Ctrl+P)
        if self.dialog.is_some() {
            self.handle_dialog_key(event, cx);
            cx.stop_propagation();
            return;
        }
        if self.recovery_open(false) {
            self.handle_recovery_key(event, cx);
            cx.stop_propagation();
            return;
        }
        if self.prompt.is_some() {
            self.handle_prompt_key(event, window, cx);
            cx.stop_propagation();
            return;
        }

        if self.handle_bookmark_key(event, cx) {
            cx.stop_propagation();
            return;
        }

        if self.board_help {
            if key == "escape" {
                self.board_help = false;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }

        // 2b. Modal de Settings / Ayuda o confirmación de borrado abierto
        if self.active_modal.is_some() {
            if key == "escape" {
                self.active_modal = None;
                cx.notify();
                cx.stop_propagation();
            }
            return;
        }

        // 3. Nombre en edición, en el explorador o en el título de la nota
        if self.explorer.renaming.is_some() {
            self.name_key(event, cx);
            return;
        }

        // 5. Búsqueda global en la sidebar izquierda
        if self.handle_search_key(event, cx) {
            cx.stop_propagation();
            return;
        }

        if key == "escape"
            && self.explorer.context_menu.is_some()
        {
            self.close_all_popups();
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if self.handle_explorer_key(event, cx) || self.handle_tree_key(event, cx) {
            cx.stop_propagation();
            return;
        }
        let command = self.custom_command(&event.keystroke).or_else(|| self.editor_command(&event.keystroke));
        if command == Some(CommandId::OpenHelp) {
            self.open_help(cx);
            cx.stop_propagation();
            return;
        }
        if command == Some(CommandId::EditTitle) {
            let target = self
                .explorer
                .selected_path
                .clone()
                .or_else(|| self.layout.active_file_path().map(Path::to_path_buf));
            if let Some(path) = target {
                if self.layout.active_file_path() == Some(path.as_path()) {
                    // With a card picked, the title is still that of its board.
                    let shown = self.layout.view_tab().and_then(|tab| tab.file_path.clone()).unwrap_or(path);
                    self.edit_active_title(&shown, cx);
                    cx.stop_propagation();
                } else if path.exists() {
                    self.start_name_edit(NamePlace::Explorer, path, None, cx);
                    cx.stop_propagation();
                }
            }
            return;
        }

        // 7. Editor Core (Rope + Tree-sitter) cuando la pestaña activa está en modo Edición
        if self.handle_menu_key(event, window, cx) || self.handle_base_key(event, window, cx) || self.handle_table_key(event, window, cx) || self.handle_board_key(event, window, cx) || self.handle_pdf_key(event, window, cx) || self.handle_media_key(event, window, cx) || self.handle_preview_key(event, cx) || self.handle_property_key(event, cx) || self.handle_footnote_key(event, cx) {
            cx.stop_propagation();
            return;
        }
        if matches!(key, ";" | "semicolon") && mods.secondary() && self.active_tab_is_editable() {
            self.add_property(cx);
            cx.stop_propagation();
            return;
        }
        if self.handle_find_key(event, window, cx)
            || self.handle_side_menu_key(event, cx)
            || self.handle_link_filter_key(event, cx)
        {
            cx.stop_propagation();
            return;
        }
        if let Some(command) = command {
            self.execute_command(command, cx);
            cx.stop_propagation();
            return;
        }
        if mods.secondary() && !mods.shift && !mods.alt && key.len() == 1
            && let Ok(index) = key.parse::<usize>()
            && index > 0
        {
            let group_id = self.layout.active_group_id;
            if let Some(group) = self.layout.find_group(group_id) {
                let index = if index == 9 { group.tabs.len().saturating_sub(1) } else { index - 1 };
                self.layout.select_tab(group_id, index);
                cx.notify();
                cx.stop_propagation();
                return;
            }
        }
        if key == "s" && mods.secondary() && self.config.settings.hotkeys.contains_key("SaveActiveNote") {
            cx.stop_propagation();
            return;
        }
        if mods.secondary() && !mods.shift && !mods.alt && matches!(key, "a" | "c")
            && let Some(tab) = self.layout.active_tab_mut().filter(|tab| tab.view_mode == ViewMode::Reading)
        {
            if key == "a" {
                tab.editor.pick_all();
            } else {
                let text = tab.editor.picked_text();
                if !text.is_empty() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
            }
            cx.stop_propagation();
            return cx.notify();
        }
        if self.active_tab_is_editable() {
            if self.handle_completion_key(event, cx) {
                cx.stop_propagation();
                return;
            }
            if key == "v" && mods.secondary() && !mods.shift && !mods.alt && (self.paste_image(cx) || self.paste_rows_in_text(cx)) {
                cx.stop_propagation();
                return;
            }
            let visible_start = self
                .layout
                .active_tab()
                .map_or(0, |tab| self.properties_line_count(tab));
            let (action, tab_id) = if let Some(tab) = self.layout.active_tab_mut() {
                let body_start = tab.editor.doc.first_char_after_lines(visible_start);
                tab.editor.doc.clamp_to_body(body_start);
                if key == "up" && !mods.modified() && !tab.editor.doc.has_selection() && tab.editor.at_top(visible_start) && self.enter_properties(true, cx) {
                    return cx.stop_propagation();
                }
                let Some(tab) = self.layout.active_tab_mut() else { return };
                let needs_separator = visible_start >= tab.editor.doc.len_lines();
                let act =
                    handle_editor_key_down(&mut tab.editor, event, cx, body_start, needs_separator, !tab.source);
                (act, tab.id)
            } else {
                (EditorKeyAction::Ignored, 0)
            };

            match action {
                EditorKeyAction::TextChanged => {
                    self.note_edited(tab_id, cx);
                    cx.stop_propagation();
                }
                EditorKeyAction::CursorMoved => {
                    if let Some(tab) = self.layout.active_tab_mut() {
                        tab.editor
                            .doc
                            .clamp_to_body(tab.editor.doc.first_char_after_lines(visible_start));
                    }
                    self.reset_link_suggestion();
                    self.reset_caret_blink(cx);
                    cx.notify();
                    cx.stop_propagation();
                }
                EditorKeyAction::SaveRequested => {
                    self.save_tab_immediately(tab_id, cx);
                    cx.stop_propagation();
                }
                EditorKeyAction::ViewImage(image) => {
                    self.open_viewer(tab_id, image, cx);
                    cx.stop_propagation();
                }
                EditorKeyAction::Ignored => {}
            }
        }
    }

    fn toggle_left_sidebar(&mut self, cx: &mut Context<Self>) {
        self.hovered_tooltip = None;
        self.left_anim_gen = self.left_anim_gen.wrapping_add(1);
        let anim_gen = self.left_anim_gen;

        if self.layout.left_sidebar_open {
            self.layout.left_sidebar_open = false;
            self.left_anim_mode = SidebarAnimMode::Closing;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(SIDEBAR_ANIM_MS + 15))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.left_anim_gen == anim_gen
                        && shell.left_anim_mode == SidebarAnimMode::Closing
                    {
                        shell.left_anim_mode = SidebarAnimMode::Static;
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.layout.left_sidebar_open = true;
            self.left_anim_mode = SidebarAnimMode::Opening;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(SIDEBAR_ANIM_MS + 15))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.left_anim_gen == anim_gen
                        && shell.left_anim_mode == SidebarAnimMode::Opening
                    {
                        shell.left_anim_mode = SidebarAnimMode::Static;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn toggle_right_sidebar(&mut self, cx: &mut Context<Self>) {
        self.hovered_tooltip = None;
        self.right_anim_gen = self.right_anim_gen.wrapping_add(1);
        let anim_gen = self.right_anim_gen;

        if self.layout.right_sidebar_open {
            self.layout.right_sidebar_open = false;
            self.right_anim_mode = SidebarAnimMode::Closing;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(SIDEBAR_ANIM_MS + 15))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.right_anim_gen == anim_gen
                        && shell.right_anim_mode == SidebarAnimMode::Closing
                    {
                        shell.right_anim_mode = SidebarAnimMode::Static;
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.layout.right_sidebar_open = true;
            self.right_anim_mode = SidebarAnimMode::Opening;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(SIDEBAR_ANIM_MS + 15))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    if shell.right_anim_gen == anim_gen
                        && shell.right_anim_mode == SidebarAnimMode::Opening
                    {
                        shell.right_anim_mode = SidebarAnimMode::Static;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn toggle_ribbon(&mut self, cx: &mut Context<Self>) {
        self.hovered_tooltip = None;
        self.change_settings(cx, |settings| settings.show_ribbon = !settings.show_ribbon);
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let dark = cx.global::<AppTheme>().mode == ThemeMode::Dark;
        self.change_settings(cx, |settings| {
            settings.color_scheme = match settings.color_scheme {
                ColorScheme::Dark => ColorScheme::Light,
                ColorScheme::Light => ColorScheme::Dark,
                ColorScheme::System if dark => ColorScheme::Light,
                ColorScheme::System => ColorScheme::Dark,
            };
        });
    }

    /// Helper para adjuntar un tooltip direccional anclado al bounding box exacto del botón.
    fn with_tooltip(
        &self,
        key: &'static str,
        label: &'static str,
        placement: TooltipPlacement,
        theme: &AppTheme,
        child: impl IntoElement,
    ) -> impl IntoElement {
        let show = self.hovered_tooltip == Some(key) && self.popup_menu.is_none() && !self.of_another_pdf(key) && self.tab_ui.tips_here();
        div()
            .relative()
            .flex_shrink_0()
            .child(child)
            .when(show, |el| {
                el.child(render_anchored_tooltip(key, label, placement, theme))
            })
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer_moved(event.position, cx);
        if event.pressed_button != Some(MouseButton::Left) {
            self.property_dropped(cx);
        } else if self.property_dragged(event.position, cx) {
            return;
        }
        if self.drag_in_preview(event, cx) || self.drag_footnote(event, cx) {
            return;
        }
        if let Some(tab) = self.layout.active_tab_mut() {
            if tab.editor.handle_mouse_move(event) {
                self.scroll_with_selection(event.position, cx);
                cx.notify();
                return;
            }
        }

        let Some(drag) = self.active_drag else {
            return;
        };

        let theme = cx.global::<AppTheme>().clone();
        let viewport = window.viewport_size();
        let workspace_width = f32::from(viewport.width);
        let min_sidebar = f32::from(theme.shell.sidebar_min_width);
        let collapse_threshold = f32::from(theme.shell.sidebar_collapse_threshold);
        let max_sidebar = (workspace_width * 0.8).max(min_sidebar);

        match drag {
            ActiveDrag::LeftSidebar {
                start_x,
                start_width,
            } => {
                self.left_anim_mode = SidebarAnimMode::Static;
                let delta = f32::from(event.position.x) - start_x;
                let proposed = start_width + delta;
                if proposed < collapse_threshold {
                    self.layout.left_sidebar_open = false;
                    self.active_drag = None;
                } else {
                    self.layout.left_sidebar_open = true;
                    self.layout.left_sidebar_width = proposed.clamp(min_sidebar, max_sidebar);
                }
                cx.notify();
            }
            ActiveDrag::RightSidebar {
                start_x,
                start_width,
            } => {
                self.right_anim_mode = SidebarAnimMode::Static;
                let delta = start_x - f32::from(event.position.x);
                let proposed = start_width + delta;
                if proposed < collapse_threshold {
                    self.layout.right_sidebar_open = false;
                    self.active_drag = None;
                } else {
                    self.layout.right_sidebar_open = true;
                    self.layout.right_sidebar_width = proposed.clamp(min_sidebar, max_sidebar);
                }
                cx.notify();
            }
            ActiveDrag::SplitDivider {
                split_id,
                axis,
                start_pos,
                start_ratio,
                container_extent,
            } => {
                let current_pos = match axis {
                    SplitAxis::Vertical => f32::from(event.position.x),
                    SplitAxis::Horizontal => f32::from(event.position.y),
                };
                let delta = current_pos - start_pos;
                let new_ratio = start_ratio + (delta / container_extent.max(200.0));
                self.layout.set_split_ratio(split_id, new_ratio);
                cx.notify();
            }
        }
    }

    /// Goes on moving the note while text is selected past its edges, until the pointer comes back or lets go.
    fn scroll_with_selection(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.selecting_at.replace(position).is_some() {
            return;
        }
        cx.spawn(async move |shell, cx| {
            loop {
                let moving = shell.update(cx, |shell, cx| {
                    let at = shell.selecting_at?;
                    let editor = &mut shell.layout.active_tab_mut()?.editor;
                    let step = editor.drag_scroll(at);
                    if step == px(0.) || !editor.select_to(at) {
                        return None;
                    }
                    let mut offset = editor.scroll.offset();
                    offset.y = (offset.y + step).clamp(-editor.scroll.max_offset().height, px(0.));
                    editor.scroll.set_offset(offset);
                    cx.notify();
                    Some(())
                });
                if !matches!(moving, Ok(Some(()))) {
                    let _ = shell.update(cx, |shell, _| shell.selecting_at = None);
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(50)).await;
            }
        })
        .detach();
    }

    fn handle_mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.property_dropped(cx) {
            self.selecting_at = None;
            return;
        }
        self.drop_in_preview(event.position, event.modifiers, cx);
        self.drop_footnote(event.position, event.modifiers, cx);
        self.release_in_editor(event, cx);
        if self.active_drag.is_some() {
            self.active_drag = None;
            cx.notify();
        }
    }

    fn release_in_editor(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        self.selecting_at = None;
        if let Some(tab) = self.layout.active_tab_mut() {
            let (id, click) = (tab.id, tab.editor.handle_mouse_up(event.position, event.modifiers.secondary()));
            if let Some(click) = click {
                self.editor_click(id, click, LinkPlace::of(event.modifiers), cx);
            }
            cx.notify();
        }
    }

    /// Botón de la barra derecha, al final de las pestañas de arriba a la derecha.
    fn render_right_sidebar_toggle(&self, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let hover_bg = theme.colors.background_modifier_hover;
        let right_open = self.layout.right_sidebar_open;
        let right_toggle_icon = if right_open {
            ObsidianIcon::SidebarToggleRightOpen
        } else {
            ObsidianIcon::SidebarToggleRightCollapsed
        };
        div().flex_shrink_0().child(self.with_tooltip(
                "tip-right-sidebar",
                if right_open {
                    "Colapsar sidebar derecha (Ctrl+Alt+B)"
                } else {
                    "Expandir sidebar derecha (Ctrl+Alt+B)"
                },
                TooltipPlacement::Left,
                theme,
                div()
                    .id("top-toggle-right-sidebar")
                    .group(ICON_GROUP)
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(RIGHT_SIDEBAR_TOGGLE_SIZE))
                    .h(px(24.))
                    .rounded(theme.shell.clickable_icon_radius)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_hover(cx.listener(|this, hovered, _window, cx| {
                        this.set_hovered_tooltip("tip-right-sidebar", *hovered, cx);
                    }))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.toggle_right_sidebar(cx);
                    }))
                    .child(obsidian_icon(
                        right_toggle_icon,
                        theme.shell.icon_m,
                        theme.colors.icon_color,
                    )),
            ))
    }

    /// Controles de ventana integrados en la franja superior derecha (`40px`, `.is-hidden-frameless`).
    fn render_top_right_window_controls(
        &self,
        window: &Window,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_maximized = window.is_maximized();
        let hover_bg = theme.colors.background_modifier_hover;
        let error_bg = theme.colors.background_modifier_error;

        div()
            .absolute()
            .top_0()
            .right_0()
            .flex()
            .items_center()
            .h(px(39.0))
            .bg(theme.colors.background_secondary)
            // Minimizar
            .child(
                div()
                    .id("window-btn-minimize")
                    .window_control_area(WindowControlArea::Min)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .px(theme.spacing.size_4_4)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(|_event, window, _cx| {
                        window.minimize_window();
                    })
                    .child(obsidian_icon(
                        ObsidianIcon::WindowMinimize,
                        theme.shell.window_control_icon,
                        theme.colors.icon_color_focused,
                    )),
            )
            // Maximizar / Restaurar
            .child(
                div()
                    .id("window-btn-maximize")
                    .window_control_area(WindowControlArea::Max)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .px(theme.spacing.size_4_4)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_click(|_event, window, _cx| {
                        window.zoom_window();
                    })
                    .child(obsidian_icon(
                        if is_maximized {
                            ObsidianIcon::WindowRestore
                        } else {
                            ObsidianIcon::WindowMaximize
                        },
                        theme.shell.window_control_icon,
                        theme.colors.icon_color_focused,
                    )),
            )
            // Cerrar
            .child(
                div()
                    .id("window-btn-close")
                    .window_control_area(WindowControlArea::Close)
                    .flex()
                    .items_center()
                    .justify_center()
                    .h_full()
                    .px(theme.spacing.size_4_4)
                    .cursor_pointer()
                    .text_color(theme.colors.icon_color_focused)
                    .hover(move |s| s.bg(error_bg))
                    .on_click(cx.listener(|shell, _, _, cx| shell.execute_command(CommandId::CloseWindow, cx)))
                    .child(obsidian_icon(
                        ObsidianIcon::WindowClose,
                        theme.shell.window_control_icon,
                        theme.colors.icon_color_focused,
                    )),
            )
    }

    /// `.workspace-split.mod-left-split` — animada al abrir Y al cerrar.
    fn render_left_sidebar(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let hover_bg = theme.colors.background_modifier_hover;
        let target_width = self.layout.left_sidebar_width;
        let button = |id: &'static str, icon| {
            div()
                .id(id)
                .group(ICON_GROUP)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(24.))
                .rounded(theme.shell.clickable_icon_radius)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg))
                .child(obsidian_icon(icon, theme.shell.icon_m, theme.colors.icon_color))
        };
        let chevron = theme.colors.text_muted;
        let shell = cx.entity();
        let vault_tip = gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |at, hitbox, window, _| {
                window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Bubble && hitbox.is_hovered(window) {
                        shell.update(cx, |shell, cx| {
                            if let Some(root) = &shell.explorer.vault_root {
                                let text = format!("{}\n\n{}", root.display(), how_many(&shell.explorer.tree));
                                shell.tip_over(at, text, cx);
                            }
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        let sidebar = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(target_width))
            .h_full()
            .bg(theme.colors.background_secondary)
            .overflow_hidden()
            .child(div().flex().flex_1().w_full().min_h_0().child(self.render_split_node(&self.layout.trees[Zone::Left as usize], true, true, false, theme, cx)))
            // `.workspace-sidedock-vault-profile`
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(px(41.9))
                    .px(theme.spacing.size_4_2)
                    .border_t(theme.shell.divider_width)
                    .border_color(theme.colors.divider_color)
                    .child(
                        div()
                            .id("left-sidebar-vault-switcher")
                            .group(ICON_GROUP)
                            .relative()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(theme.spacing.size_4_2)
                            .px(theme.spacing.size_4_2)
                            .py(theme.spacing.size_4_1)
                            .line_height(px(16.9))
                            .rounded(theme.radius.s)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.open_starter(cx);
                            }))
                            .child(vault_tip)
                            .child(obsidian_icon(
                                ObsidianIcon::ChevronsUpDown,
                                theme.shell.icon_m,
                                theme.colors.text_faint,
                            ).group_hover(ICON_GROUP, move |icon| icon.text_color(chevron)))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme.typography.ui_small)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.colors.text_normal)
                                    .child(self.vault_name.clone()),
                            ),
                    )
                    .child(button("left-sidebar-help-btn", ObsidianIcon::HelpCircle).on_click(cx.listener(|this, _event, _window, cx| {
                        this.close_all_popups();
                        this.open_help(cx);
                    })))
                    .child(button("left-sidebar-settings-btn", ObsidianIcon::Settings).on_click(cx.listener(|this, _event, window, cx| {
                        this.close_all_popups();
                        window.focus(&this.focus_handle);
                        this.open_settings(cx);
                    }))),
            );

        match self.left_anim_mode {
            SidebarAnimMode::Opening => sidebar
                .with_animation(
                    ("left-sidebar-anim", self.left_anim_gen),
                    Animation::new(Duration::from_millis(SIDEBAR_ANIM_MS))
                        .with_easing(ease_out_cubic),
                    move |el, delta| el.w(px(target_width * delta)),
                )
                .into_any_element(),
            SidebarAnimMode::Closing => sidebar
                .with_animation(
                    ("left-sidebar-anim", self.left_anim_gen),
                    Animation::new(Duration::from_millis(SIDEBAR_ANIM_MS))
                        .with_easing(ease_out_cubic),
                    move |el, delta| el.w(px(target_width * (1.0 - delta))),
                )
                .into_any_element(),
            SidebarAnimMode::Static => sidebar.into_any_element(),
        }
    }

    /// `.workspace-split.mod-right-split` — animada al abrir Y al cerrar.
    fn render_right_sidebar(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let target_width = self.layout.right_sidebar_width;
        let sidebar = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(target_width))
            .h_full()
            .bg(theme.colors.background_secondary)
            .overflow_hidden()
            .child(self.render_split_node(&self.layout.trees[Zone::Right as usize], true, false, true, theme, cx));

        match self.right_anim_mode {
            SidebarAnimMode::Opening => sidebar
                .with_animation(
                    ("right-sidebar-anim", self.right_anim_gen),
                    Animation::new(Duration::from_millis(SIDEBAR_ANIM_MS))
                        .with_easing(ease_out_cubic),
                    move |el, delta| el.w(px(target_width * delta)),
                )
                .into_any_element(),
            SidebarAnimMode::Closing => sidebar
                .with_animation(
                    ("right-sidebar-anim", self.right_anim_gen),
                    Animation::new(Duration::from_millis(SIDEBAR_ANIM_MS))
                        .with_easing(ease_out_cubic),
                    move |el, delta| el.w(px(target_width * (1.0 - delta))),
                )
                .into_any_element(),
            SidebarAnimMode::Static => sidebar.into_any_element(),
        }
    }

    /// A pane of a sidebar: the icons of its tabs and what the active one shows (Fase 1 spec, §14).
    fn render_side_group(&self, group: &PaneGroup, side: Zone, first: bool, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (group_id, hover_bg) = (group.id, theme.colors.background_modifier_hover);
        let leftmost = first && side == Zone::Left;
        if group.tabs.is_empty() {
            return div()
                .size_full()
                .px(px(30.))
                .pt(px(33.))
                .text_size(theme.typography.ui_small)
                .line_height(px(16.9))
                .text_color(theme.colors.text_muted)
                .child("La barra lateral esta vacía, intente arrastrar un panel aquí.")
                .into_any_element();
        }
        let tabs = group.tabs.iter().enumerate().filter(|(_, tab)| self.tab_on(tab)).map(|(at, tab)| {
            let (id, is_active, link) = (tab.id, at == group.active_tab, tab.link);
            let dragged = self.tab_drop.dragged == Some(id) && cx.has_active_drag();
            let headers = self.tab_drop.headers.clone();
            let mark = match tab.kind {
                TabKind::Panel(panel) => self.knowledge.anchors.get(&panel).map(|anchor| match anchor {
                    Anchor::Pinned(_) => ObsidianIcon::Pin,
                    Anchor::Linked(_) => ObsidianIcon::Link,
                }),
                _ if tab.pinned => Some(ObsidianIcon::Pin),
                _ => link.filter(|_| self.layout.is_linked(tab)).map(|_| ObsidianIcon::Link),
            };
            let kind = tab.kind;
            let header = self
                .draggable_tab(div().id(("side-tab", id)), tab, cx)
                .relative()
                .child(canvas(move |bounds, _, _| _ = headers.borrow_mut().insert(id, bounds), |_, _, _, _| {}).absolute().inset_0())
                .group(ICON_GROUP)
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .gap(px(2.))
                .w(px(if mark.is_some() { 48. } else { 28. }))
                .h(px(25.))
                .rounded(theme.shell.clickable_icon_radius)
                .cursor_pointer()
                .when(is_active || dragged, |el| el.bg(hover_bg))
                .hover(move |el| el.bg(hover_bg))
                .on_hover(cx.listener(move |shell, inside: &bool, _, cx| {
                    if *inside {
                        shell.hovered_tab = Some(id);
                    } else if shell.hovered_tab == Some(id) {
                        shell.hovered_tab = None;
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.hovered_tab = None;
                    shell.finish_property_edit(cx);
                    shell.layout.select_tab(group_id, at);
                    if let TabKind::Panel(panel) = kind {
                        shell.panel_takes_keys(panel, cx);
                    }
                    cx.notify();
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.show_note_tab_menu(id, event.position, cx);
                }))
                .on_mouse_down(MouseButton::Middle, cx.listener(move |shell, _, _, cx| {
                    cx.stop_propagation();
                    shell.close_tabs(vec![id], cx);
                }))
                .child(obsidian_icon(tab.icon, theme.shell.icon_m, if is_active { theme.colors.icon_color_focused } else { theme.colors.icon_color }))
                .children(mark.map(|icon| {
                    div()
                        .id(("side-tab-mark", id))
                        .group(ICON_GROUP)
                        .p(px(2.))
                        .child(obsidian_icon(icon, px(14.), theme.colors.icon_color))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            cx.stop_propagation();
                            match kind {
                                TabKind::Panel(panel) => shell.set_anchor(panel, None, cx),
                                _ if icon == ObsidianIcon::Pin => shell.layout.toggle_pin(id),
                                _ => shell.unlink_tab(id, cx),
                            }
                            cx.notify();
                        }))
                }));
            let tip = (self.hovered_tab == Some(id) && self.popup_menu.is_none() && !cx.has_active_drag())
                .then(|| render_anchored_tooltip("side-tab-tip", tab.title.clone(), TooltipPlacement::Bottom, theme));
            div().relative().flex_shrink_0().child(header).children(tip).into_any_element()
        });
        let tabs: Vec<_> = tabs.collect();
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(theme.shell.header_height)
            .pl(theme.spacing.size_4_2)
            .pr(if first && side == Zone::Right { window_buttons_width(theme) + px(2.) } else { theme.spacing.size_4_2 })
            .border_b(theme.shell.divider_width)
            .border_color(theme.colors.divider_color)
            .child(div().id(("side-tabs", group_id)).flex().min_w_0().gap(px(3.)).children(tabs).scrollable_without_bar(&scroll_handle(("side-tabs", group_id), cx), true, theme))
            .child(div().id(("side-drag-spacer", group_id)).flex_1().h_full().when(first, |el| {
                el.window_control_area(WindowControlArea::Drag).on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
                    if event.click_count == 2 {
                        window.zoom_window();
                    } else {
                        window.start_window_move();
                    }
                })
            }))
                    .when(leftmost && !self.config.settings.show_ribbon, |el| el.child(self.with_tooltip(
                        "tip-left-collapse",
                        "Colapsar sidebar izquierda (Ctrl+B)",
                        TooltipPlacement::Bottom,
                        theme,
                        div()
                            .id("left-sidebar-header-collapse")
                            .group(ICON_GROUP)
                            .flex()
                            .items_center()
                            .justify_center()
                            .w(px(28.))
                            .h(px(24.))
                            .rounded(theme.shell.clickable_icon_radius)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_hover(cx.listener(|this, hovered, _window, cx| {
                                this.set_hovered_tooltip("tip-left-collapse", *hovered, cx);
                            }))
                            .on_click(cx.listener(|this, _event, _window, cx| {
                                this.toggle_left_sidebar(cx);
                            }))
                            .child(obsidian_icon(
                                ObsidianIcon::SidebarToggleLeftOpen,
                                theme.shell.icon_m,
                                theme.colors.icon_color,
                            )),
                    )));
        // What is a note is a little smaller than in the centre.
        let mut small = theme.clone();
        small.typography.text_size *= 0.9;
        let shown = group.active().filter(|tab| self.tab_on(tab));
        let content = shown.map(|tab| self.render_tab_content(group_id, tab, None, if tab.file_path.is_some() { &small } else { theme }, cx));
        div()
            .id(("side-group", group_id))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| {
                shell.layout.focus_group(group_id);
                cx.notify();
            }))
            .child(header)
            .child(div().flex().flex_col().flex_1().min_h_0().children(content))
            .children(self.link_overlay(group.active(), theme.shell.header_height, theme, cx))
            .into_any_element()
    }

    /// What a tab shows. `above` is the header with its name, for the panels that have buttons over it.
    fn render_tab_content(&self, group_id: usize, tab: &crate::workspace_state::TabItem, above: Option<AnyElement>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        match tab.kind {
            TabKind::Empty => self.render_empty_tab(tab.id, theme, cx),
            TabKind::GraphView | TabKind::LocalGraph => div().flex_1().min_h_0().min_w_0().children(self.graph_view(tab.id)).into_any_element(),
            TabKind::Attachment if tab.file_path.as_deref().is_some_and(canvas_ui::is_board) => self.render_board(tab.id, theme, cx),
            TabKind::Attachment if tab.file_path.as_deref().is_some_and(knowledge_ui::pdf_ui::is_pdf) => self.render_pdf(tab.id, theme, cx),
            TabKind::Attachment if tab.file_path.as_deref().is_some_and(bases::table::is_base) => self.render_base(tab.id, theme, cx),
            TabKind::Attachment if tab.file_path.as_deref().is_some_and(media_ui::is_media) => self.render_media_tab(tab.id, theme, cx),
            TabKind::Attachment => render_attachment(tab.id, tab.file_path.as_deref(), theme, cx),
            TabKind::Linked(panel) => self.render_linked_tab(tab.id, panel, above, theme, cx),
            TabKind::Panel(Panel::Files) => div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(render_file_explorer(
                    &self.explorer,
                    self.layout.active_file_path(),
                    self.explorer.picks.focus.as_deref().filter(|_| self.explorer_has_keys()),
                    self.name_field(NamePlace::Explorer, theme, cx),
                    self.hovered_tooltip,
                    self.popup_menu.is_some(),
                    self.config.settings.auto_reveal,
                    theme,
                    cx,
                ))
                .into_any_element(),
            TabKind::Panel(Panel::Search) => self.render_search_panel(theme, cx),
            TabKind::Panel(Panel::Bookmarks) => self.render_bookmarks(above, theme, cx),
            TabKind::Panel(panel) => self.render_side_panel(panel, above, theme, cx),
            TabKind::MarkdownFile => {
                let focused = self.in_use(group_id, Some(tab));
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .children(self.render_find(tab, theme, cx))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .children(self.font_wheel(cx))
                            .child(self.render_markdown_note_view(group_id, tab, focused, theme, cx)),
                    )
                    .into_any_element()
            }
        }
    }

    /// Menú flotante estilo `.menu` de Obsidian (usado en `ChevronDown` y `MoreVertical`).
    /// Divisor vertical redimensionable para sidebars (`1px` reposo / `3px` acento en hover/drag).
    fn render_sidebar_divider(
        &self,
        id: &'static str,
        is_left: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_dragging = matches!(
            (is_left, self.active_drag),
            (true, Some(ActiveDrag::LeftSidebar { .. }))
                | (false, Some(ActiveDrag::RightSidebar { .. }))
        );
        let hover_width = theme.shell.divider_width_hover;

        div()
            .id(id)
            .flex_shrink_0()
            .w(hover_width)
            // Drawn over the edge of the sidebar, whose width includes it.
            .map(|el| if is_left {
                el.relative().ml(-hover_width)
            } else {
                el.absolute().top_0().right(px(self.layout.right_sidebar_width) - hover_width)
            })
            .h_full()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(divider_face(if is_left { gpui::Corner::TopRight } else { gpui::Corner::TopLeft }, is_dragging, theme))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    let start_x = f32::from(event.position.x);
                    this.active_drag = Some(if is_left {
                        ActiveDrag::LeftSidebar {
                            start_x,
                            start_width: this.layout.left_sidebar_width,
                        }
                    } else {
                        ActiveDrag::RightSidebar {
                            start_x,
                            start_width: this.layout.right_sidebar_width,
                        }
                    });
                    cx.notify();
                }),
            )
    }

    /// Render recursivo del árbol de splits en `.workspace-split.mod-root`.
    fn render_split_node(
        &self,
        node: &SplitNode,
        is_top_row: bool,
        is_left_edge: bool,
        is_right_edge: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            SplitNode::Leaf(group) => {
                let show_left_expand = is_top_row
                    && is_left_edge
                    && !self.layout.left_sidebar_open
                    && !self.config.settings.show_ribbon;
                let zone = self.layout.zone_of(group.id).unwrap_or(Zone::Center);
                if zone != Zone::Center {
                    let pane = self.render_side_group(group, zone, is_top_row, theme, cx);
                    return self.tab_landing(group, theme.shell.header_height, pane, theme, cx);
                }
                let pane = self
                    .render_pane_group(
                        group,
                        is_top_row,
                        show_left_expand,
                        is_top_row && is_right_edge,
                        theme,
                        cx,
                    )
                    .into_any_element();
                self.tab_landing(group, theme.shell.header_height, pane, theme, cx)
            }
            SplitNode::Split {
                id,
                axis,
                first,
                second,
                ratio,
            } => {
                let split_id = *id;
                let split_axis = *axis;
                let split_ratio = *ratio;
                let is_dragging = matches!(
                    self.active_drag,
                    Some(ActiveDrag::SplitDivider { split_id: active_id, .. }) if active_id == split_id
                );

                let hover_width = theme.shell.divider_width_hover;
                let area = Rc::new(std::cell::Cell::new(Bounds::<Pixels>::default()));
                let (drawn, extent) = (area.clone(), move |axis| {
                    let size = area.get().size;
                    f32::from(if axis == SplitAxis::Vertical { size.width } else { size.height })
                });
                let measure = canvas(move |bounds, _, _| drawn.set(bounds), |_, _, _, _| {}).absolute().size_full();
                let side_by_side = split_axis == SplitAxis::Vertical;
                let first = self.render_split_node(first, is_top_row, is_left_edge, is_right_edge && !side_by_side, theme, cx);
                let second = self.render_split_node(second, is_top_row && side_by_side, is_left_edge && !side_by_side, is_right_edge, theme, cx);
                // Inside a block the width of a nested split would be that of its contents.
                let place = || div().flex().min_w_0().min_h_0().map(|el| if side_by_side { el.h_full() } else { el.w_full() });
                let share = DefiniteLength::Fraction(split_ratio);
                // It is drawn over the end of the first pane.
                let divider = div()
                    .id(("split-divider", split_id))
                    .absolute()
                    .map(|el| match side_by_side {
                        true => el.top_0().left(share).ml(-hover_width).w(hover_width).h_full().cursor(CursorStyle::ResizeLeftRight),
                        false => el.left_0().top(share).mt(-hover_width).h(hover_width).w_full().cursor(CursorStyle::ResizeUpDown),
                    })
                    .child(divider_face(if side_by_side { gpui::Corner::TopRight } else { gpui::Corner::BottomLeft }, is_dragging, theme))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.active_drag = Some(ActiveDrag::SplitDivider {
                                split_id,
                                axis: split_axis,
                                start_pos: f32::from(if side_by_side { event.position.x } else { event.position.y }),
                                start_ratio: split_ratio,
                                container_extent: extent(split_axis),
                            });
                            cx.notify();
                        }),
                    );
                div()
                    .relative()
                    .flex()
                    .map(|el| if side_by_side { el.flex_row() } else { el.flex_col() })
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .child(measure)
                    .child(place().map(|el| if side_by_side { el.w(share) } else { el.h(share) }).child(first))
                    .child(place().flex_1().child(second))
                    .child(divider)
                    .into_any_element()
            }
        }
    }

    /// Whether a tab is the one in use, and not only shown beside it.
    fn in_use(&self, group_id: usize, tab: Option<&crate::workspace_state::TabItem>) -> bool {
        self.layout.active_group_id == group_id && self.layout.active_tab().map(|tab| tab.id) == tab.map(|tab| tab.id)
    }

    /// `.workspace-leaf`: the header of a tab and what it shows.
    fn render_view(&self, group_id: usize, active_tab: Option<&crate::workspace_state::TabItem>, theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_focused_group = self.in_use(group_id, active_tab);
        let hover_bg = theme.colors.background_modifier_hover;
        let active_tab_title = active_tab
            .map(|t| t.title.clone())
            .unwrap_or_else(|| "Sin título".into());
        let active_tab_kind = active_tab.map(|t| t.kind).unwrap_or(TabKind::Empty);
        let more_button = Rc::new(std::cell::Cell::new(Bounds::default()));
        let more_bounds = more_button.clone();
        let active_tab_id = active_tab.map(|t| t.id).unwrap_or(0);
        let active_tab_path = active_tab.and_then(|t| t.file_path.clone());
        let can_go_back = active_tab.is_some_and(|t| !t.back_history.is_empty());
        let can_go_forward = active_tab.is_some_and(|t| !t.forward_history.is_empty());
        let breadcrumbs = active_tab
            .map(crate::workspace_state::TabItem::parent_breadcrumbs)
            .unwrap_or_default();
        let view_mode = active_tab
            .map(|t| t.view_mode)
            .unwrap_or(ViewMode::LivePreview);

            // 2. `.view-header`: historial, ruta, título y acciones.
        let panel = match active_tab_kind {
            TabKind::Panel(panel) | TabKind::Linked(panel) => Some(panel),
            _ => None,
        };
        let shows_header = self.config.settings.show_tab_header && panel.is_none_or(Panel::has_header);
        let mut view_header = shows_header.then(|| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .h(theme.shell.view_header_height)
                    .pb(px(1.))
                    .px(theme.spacing.size_4_3)
                    .gap(theme.spacing.size_4_2)
                    .bg(theme.colors.background_primary)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(px(4.))
                            // `.view-header-nav-buttons` (`←` / `→`)
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .child(self.with_tooltip(
                                        if group_id == 1 { "tip-nav-back-1" } else { "tip-nav-back-o" },
                                        "Ir atrás",
                                        TooltipPlacement::Bottom,
                                        theme,
                                        div()
                                            .id(("view-nav-back", group_id))
                                            .group(ICON_GROUP)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .w(px(28.))
                                            .h(px(24.))
                                            .rounded(theme.radius.s)
                                            .when(can_go_back, |el| {
                                                el.cursor_pointer().hover(move |s| s.bg(hover_bg))
                                            })
                                            .on_hover(cx.listener(move |this, hovered, _window, cx| {
                                                let k = if group_id == 1 { "tip-nav-back-1" } else { "tip-nav-back-o" };
                                                this.set_hovered_tooltip(k, *hovered, cx);
                                            }))
                                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                                if can_go_back {
                                                    this.travel(group_id, true, cx);
                                                }
                                            }))
                                            .child(obsidian_icon(
                                                ObsidianIcon::ArrowLeft,
                                                theme.shell.icon_s,
                                                if can_go_back {
                                                    theme.colors.icon_color
                                                } else {
                                                    theme.colors.icon_color.opacity(0.4)
                                                },
                                            )),
                                    ))
                                    .child(self.with_tooltip(
                                        if group_id == 1 { "tip-nav-fwd-1" } else { "tip-nav-fwd-o" },
                                        "Ir adelante",
                                        TooltipPlacement::Bottom,
                                        theme,
                                        div()
                                            .id(("view-nav-forward", group_id))
                                            .group(ICON_GROUP)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .w(px(28.))
                                            .h(px(24.))
                                            .rounded(theme.radius.s)
                                            .when(can_go_forward, |el| {
                                                el.cursor_pointer().hover(move |s| s.bg(hover_bg))
                                            })
                                            .on_hover(cx.listener(move |this, hovered, _window, cx| {
                                                let k = if group_id == 1 { "tip-nav-fwd-1" } else { "tip-nav-fwd-o" };
                                                this.set_hovered_tooltip(k, *hovered, cx);
                                            }))
                                            .on_click(cx.listener(move |this, _event, _window, cx| {
                                                if can_go_forward {
                                                    this.travel(group_id, false, cx);
                                                }
                                            }))
                                            .child(obsidian_icon(
                                                ObsidianIcon::ArrowRight,
                                                theme.shell.icon_s,
                                                if can_go_forward {
                                                    theme.colors.icon_color
                                                } else {
                                                    theme.colors.icon_color.opacity(0.4)
                                                },
                                            )),
                                    )),
                            )
                            // `.view-header-title-container` (breadcrumbs + título editable)
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(px(2.0))
                                    .overflow_hidden()
                                    .children(breadcrumbs.into_iter().enumerate().map(
                                        |(b_idx, (seg, folder_path))| {
                                            let seg_str: SharedString = seg.into();
                                            let text_normal = theme.colors.text_normal;
                                            div()
                                                .flex()
                                                .flex_shrink_0()
                                                .items_center()
                                                .child(
                                                    div()
                                                        .id(("view-breadcrumb", group_id * 100 + b_idx))
                                                        .px(px(4.0))
                                                        .py(px(2.0))
                                                        .rounded(theme.radius.s)
                                                        .text_size(theme.typography.ui_small)
                                                        .text_color(theme.colors.text_muted)
                                                        .cursor_pointer()
                                                        .group("breadcrumb")
                                                        .hover(move |s| s.bg(hover_bg))
                                                        .on_click(cx.listener(
                                                            move |this, _event, _window, cx| {
                                                                this.reveal_folder_in_explorer(
                                                                    folder_path.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(hover_text("breadcrumb", text_normal, || seg_str.clone())),
                                                )
                                                .child(
                                                    div()
                                                        .px(px(2.0))
                                                        .text_size(theme.typography.ui_small)
                                                        .text_color(theme.colors.text_faint)
                                                        .child("/"),
                                                )
                                        },
                                    ))
                                    .child({
                                        let rename_path = active_tab_path.clone();
                                        let place = NamePlace::Header(active_tab_id);
                                        let editing = self.name_field(place, theme, cx);
                                        let is_editing_here = editing.is_some();
                                        let text = gpui::StyledText::new(active_tab_title.clone());
                                        let layout = text.layout().clone();
                                        div()
                                            .id(("view-header-title", group_id))
                                            .relative()
                                            .flex()
                                            .items_center()
                                            .min_w_0()
                                            .overflow_x_hidden()
                                            .whitespace_nowrap()
                                            .px(px(4.0))
                                            .py(px(2.0))
                                            .when(is_editing_here, |el| el.flex_1())
                                            .when(rename_path.is_some(), |el| el.cursor_text())
                                            .text_size(theme.typography.ui_small)
                                            .text_color(if is_focused_group || is_editing_here {
                                                theme.colors.text_normal
                                            } else {
                                                theme.colors.text_muted
                                            })
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                                    if let Some(ref p) = rename_path {
                                                        cx.stop_propagation();
                                                        if !is_editing_here {
                                                            let at = crate::text_field::text_index(&layout, event.position, false);
                                                            this.layout.focus_group(group_id);
                                                            this.start_name_edit(place, p.clone(), Some(at), cx);
                                                        }
                                                    }
                                                }),
                                            )
                                            .child(editing.unwrap_or_else(|| div().truncate().child(text).into_any_element()))
                                            .when(is_editing_here, |el| el.children(self.name_error(theme)))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .children(self.bookmark_mark(group_id, active_tab.and_then(|tab| tab.file_path.as_deref().or_else(|| self.knowledge.viewed_note(tab.id))), theme, cx))
                            .when(active_tab_kind == TabKind::MarkdownFile, |el| {
                                let mode_icon = match view_mode {
                                    ViewMode::LivePreview => ObsidianIcon::BookOpen,
                                    ViewMode::Reading => ObsidianIcon::EditThree,
                                };
                                let mode_tip = match view_mode {
                                    ViewMode::LivePreview => {
                                        "Vista actual: edición\nClic para leer\nCtrl+Clic para abrir en una nueva pestaña"
                                    }
                                    ViewMode::Reading => {
                                        "Vista actual: lectura\nClic para editar\nCtrl+Clic para abrir en una nueva pestaña"
                                    }
                                };
                                el.child(self.with_tooltip(
                                    if group_id == 1 { "tip-view-mode-1" } else { "tip-view-mode-o" },
                                    mode_tip,
                                    TooltipPlacement::Left,
                                    theme,
                                    div()
                                        .id(("view-header-mode-toggle", group_id))
                                        .group(ICON_GROUP)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .w(px(28.))
                                        .h(px(24.))
                                        .rounded(theme.shell.clickable_icon_radius)
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover_bg))
                                        .on_hover(cx.listener(move |this, hovered, _window, cx| {
                                            let k = if group_id == 1 {
                                                "tip-view-mode-1"
                                            } else {
                                                "tip-view-mode-o"
                                            };
                                            this.set_hovered_tooltip(k, *hovered, cx);
                                        }))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                                                cx.stop_propagation();
                                                let open_split = event.modifiers.control
                                                    || event.modifiers.platform;
                                                this.toggle_pane_view_mode(group_id, open_split, cx);
                                            }),
                                        )
                                        .child(obsidian_icon(
                                            mode_icon,
                                            theme.shell.icon_s,
                                            theme.colors.icon_color,
                                        )),
                                ))
                            })
                            .child(
                                div()
                                    .relative()
                                    .child(self.with_tooltip(
                                        if group_id == 1 {
                                            "tip-pane-more-1"
                                        } else {
                                            "tip-pane-more-other"
                                        },
                                        "Más opciones",
                                        TooltipPlacement::Left,
                                        theme,
                                        div()
                                            .id(("view-header-more", group_id))
                                            .group(ICON_GROUP)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .w(px(28.))
                                            .h(px(24.))
                                            .rounded(theme.shell.clickable_icon_radius)
                                            .cursor_pointer()
                                            .relative()
                                            .bg(if self.menu_hangs_from(active_tab_id) {
                                                theme.colors.background_modifier_hover
                                            } else {
                                                gpui::transparent_black()
                                            })
                                            .hover(move |s| s.bg(hover_bg))
                                            .on_hover(cx.listener(
                                                move |this, hovered, _window, cx| {
                                                    let k = if group_id == 1 {
                                                        "tip-pane-more-1"
                                                    } else {
                                                        "tip-pane-more-other"
                                                    };
                                                    this.set_hovered_tooltip(k, *hovered, cx);
                                                },
                                            ))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                |_event, _window, cx| {
                                                    cx.stop_propagation();
                                                },
                                            )
                                            .on_click(cx.listener(
                                                move |this, _event, _window, cx| {
                                                    cx.stop_propagation();
                                                    this.layout.focus_group(group_id);
                                                    this.show_pane_menu(active_tab_id, more_button.get(), cx);
                                                },
                                            ))
                                            .child(canvas(move |bounds, _, _| more_bounds.set(bounds), |_, _, _, _| {}).absolute().size_full())
                                            .child(obsidian_icon(
                                                ObsidianIcon::MoreVertical,
                                                theme.shell.icon_s,
                                                theme.colors.icon_color,
                                            )),
                                    )),
                            ),
                    )
                    .into_any_element()
        });
        // The buttons of these go over it.
        let above = view_header.take_if(|_| matches!(panel, Some(Panel::Outline | Panel::AllProperties | Panel::Bookmarks)));
        let content = active_tab.map(|tab| self.render_tab_content(group_id, tab, above, theme, cx));
        view_header.into_iter().chain(content).collect()
    }

    /// `.workspace-tabs` + `.workspace-tab-header-container` (trazo curvo continuo sin costuras) + `.view-header` + `.view-content`.
    fn render_pane_group(
        &self,
        group: &PaneGroup,
        is_top_row: bool,
        show_left_expand: bool,
        is_top_right: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let group_id = group.id;
        let is_focused_group = self.layout.active_group_id == group_id;
        let hover_bg = theme.colors.background_modifier_hover;

        div()
            .id(("pane-group", group_id))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(theme.colors.background_primary)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, _window, cx| {
                    this.layout.focus_group(group_id);
                    cx.notify();
                }),
            )
            // 1. `.workspace-tab-header-container` (`40px`)
            //    La línea inferior `1px` se dibuja DEBAJO de las pestañas para que la pestaña activa
            //    la cubra limpiamente sin ninguna línea horizontal debajo.
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_shrink_0()
                    .items_end()
                    .w_full()
                    .h(theme.shell.header_height)
                    .pl(px(8.))
                    .pr(if is_top_right && !self.layout.right_sidebar_open {
                        window_buttons_width(theme) + px(2.)
                    } else {
                        theme.spacing.size_4_2
                    })
                    .bg(theme.colors.background_secondary)
                    // Línea inferior 1px detrás de las pestañas
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(theme.shell.divider_width)
                            .bg(theme.colors.divider_color),
                    )
                    // Botón de expandir sidebar izquierda si está colapsada y sin ribbon
                    .when(show_left_expand, |el| {
                        el.child(self.with_tooltip(
                            "tip-left-expand",
                            "Expandir sidebar izquierda (Ctrl+B)",
                            TooltipPlacement::Right,
                            theme,
                            div()
                                .id("top-left-expand-sidebar")
                                .group(ICON_GROUP)
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .mb(px(6.0))
                                .mr(theme.spacing.size_4_3)
                                .w(px(28.)).h(px(24.))
                                .rounded(theme.shell.clickable_icon_radius)
                                .cursor_pointer()
                                .hover(move |s| s.bg(hover_bg))
                                .on_hover(cx.listener(|this, hovered, _window, cx| {
                                    this.set_hovered_tooltip("tip-left-expand", *hovered, cx);
                                }))
                                .on_click(cx.listener(|this, _event, _window, cx| {
                                    this.toggle_left_sidebar(cx);
                                }))
                                .child(obsidian_icon(
                                    ObsidianIcon::SidebarToggleLeftCollapsed,
                                    theme.shell.icon_m,
                                    theme.colors.icon_color,
                                )),
                        ))
                    })
                    // Pestañas + botón `+`
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .min_w_0()
                            .h_full()
                            .child(
                                div()
                                    .id(("tab-strip-scroll", group_id))
                                    .flex()
                                    .items_end()
                                    .min_w_0()
                                    .h_full()
                                    .children(group.tabs.iter().enumerate().filter(|_| !group.stacked).map(|(tab_idx, tab)| {
                                let is_active = tab_idx == group.active_tab;
                                let tab_title = tab.title.clone();
                                let tab_icon = tab.icon;
                                let tab_id = tab.id;
                                let hovered = self.hovered_tab == Some(tab_id);
                                let last_or_before_active = is_active || tab_idx + 1 == group.active_tab;
                                let takes_file = cx.has_active_drag() && self.explorer.drop_place == Some(DropPlace::Tab(tab_id));
                                let text = match (is_active, is_focused_group) {
                                    _ if takes_file => theme.colors.text_accent,
                                    (true, true) => theme.colors.text_normal,
                                    _ => theme.colors.text_muted,
                                };
                                self.tab_header(group_id, tab_idx, tab, cx)
                                    .w(theme.shell.tab_width)
                                    .min_w_0()
                                    .h(px(34.))
                                    .px(px(4.))
                                    .pt(px(1.))
                                    .pb(px(4.))
                                    .when(is_active, |el| {
                                        // The outline is drawn around the tab, not inside it.
                                        el.child(div().absolute().top(px(-1.)).bottom_0().left(px(-1.)).right(px(-1.)).child(render_active_tab_chrome(
                                            theme.colors.background_primary,
                                            theme.colors.divider_color,
                                            theme.shell.tab_radius_active,
                                            theme.shell.tab_curve,
                                        )))
                                    })
                                    .when(!last_or_before_active, |el| {
                                        el.child(div().absolute().top(px(8.)).right(px(-0.5)).w(px(1.)).h(px(15.)).bg(theme.colors.tab_divider_color))
                                    })
                                    .child(
                                        div()
                                            .relative()
                                            .flex()
                                            .items_center()
                                            .size_full()
                                            .pl(px(6.))
                                            .pr(px(3.))
                                            .gap(px(2.))
                                            .overflow_hidden()
                                            .rounded(theme.radius.s)
                                            .text_color(text)
                                            .when(hovered && !is_active, |el| el.bg(hover_bg))
                                            .when(!matches!(tab.kind, TabKind::MarkdownFile | TabKind::Empty), |el| {
                                                el.child(div().flex_shrink_0().pr(px(4.)).child(obsidian_icon(tab_icon, theme.shell.icon_xs, if hovered { text } else { text.opacity(ICON_OPACITY) })))
                                            })
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .text_size(theme.typography.ui_small)
                                                    .child(fit_text(tab_title).h(px(16.9))),
                                            )
                                            .children(self.tab_buttons(tab, is_active || hovered, hovered, theme, cx)),
                                    )
                                    })),
                            )
                            // Botón `+` (Nueva pestaña)
                            .child(div().flex_shrink_0().mb(px(7.5)).ml(px(if group.stacked { 0. } else { 8. })).mr(px(4.)).child(self.with_tooltip(
                                if group_id == 1 {
                                    "tip-new-tab-1"
                                } else {
                                    "tip-new-tab-other"
                                },
                                "Nueva pestaña (Ctrl+T)",
                                TooltipPlacement::Bottom,
                                theme,
                                div()
                                    .id(("new-tab-btn", group_id))
                                    .group(ICON_GROUP)
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .justify_center()
                                    .size(px(24.0))
                                    .rounded(theme.shell.clickable_icon_radius)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg))
                                    .on_hover(cx.listener(move |this, hovered, _window, cx| {
                                        let k = if group_id == 1 {
                                            "tip-new-tab-1"
                                        } else {
                                            "tip-new-tab-other"
                                        };
                                        this.set_hovered_tooltip(k, *hovered, cx);
                                    }))
                                    .on_click(cx.listener(move |this, _event, _window, cx| {
                                        this.layout.new_tab_in(group_id);
                                        cx.notify();
                                    }))
                                    .child(obsidian_icon(
                                        ObsidianIcon::Plus,
                                        theme.shell.icon_m,
                                        theme.colors.icon_color,
                                    )),
                            ))),
                    )
                    // `.workspace-tab-header-spacer` (arrastrable en fila superior)
                    .child(
                        div()
                            .id(("tab-header-spacer", group_id))
                            .flex_1()
                            .h_full()
                            .when(is_top_row, |el| {
                                el.window_control_area(WindowControlArea::Drag)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        |event: &MouseDownEvent, window, _cx| {
                                            if event.click_count == 2 {
                                                window.zoom_window();
                                            } else {
                                                window.start_window_move();
                                            }
                                        },
                                    )
                            }),
                    )
                    // Únicamente `ChevronDown` (`v`) a la derecha
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .h_full()
                            .pt(px(1.))
                            .mr(px(2.))
                            .child(self.with_tooltip(
                                if group_id == 1 {
                                    "tip-tab-menu-1"
                                } else {
                                    "tip-tab-menu-other"
                                },
                                "Opciones de pestañas y paneles",
                                TooltipPlacement::Left,
                                theme,
                                div()
                                    .id(("tab-list-btn", group_id))
                                    .group(ICON_GROUP)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(24.0))
                                    .rounded(theme.shell.clickable_icon_radius)
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover_bg))
                                    .on_hover(cx.listener(move |this, hovered, _window, cx| {
                                        let k = if group_id == 1 {
                                            "tip-tab-menu-1"
                                        } else {
                                            "tip-tab-menu-other"
                                        };
                                        this.set_hovered_tooltip(k, *hovered, cx);
                                    }))
                                    .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                                        cx.stop_propagation();
                                        window.focus(&this.focus_handle);
                                        this.show_tab_list(group_id, event.position(), cx);
                                    }))
                                    .child(obsidian_icon(
                                        ObsidianIcon::ChevronDown,
                                        theme.shell.icon_s,
                                        theme.colors.icon_color,
                                    )),
                            )),
                    )
                    .when(is_top_right, |el| {
                        el.child(
                            self.render_right_sidebar_toggle(theme, cx)
                                .flex()
                                .items_center()
                                .h_full()
                                .mr(px(8.)),
                        )
                    }),
            )
            .map(|el| match group.stacked {
                true => el.child(self.render_tab_stack(group, theme, cx)),
                false => el.children(self.render_view(group_id, group.active(), theme, cx)).children(self.tab_overlays(group.active(), theme.shell.header_height, theme, cx)),
            })
    }

    /// Placeholder visual de `Vista gráfica` con tooltips direccionales a la izquierda (`TooltipPlacement::Left`).
    /// Vista principal de edición (`.markdown-source-view`) y lectura (`.markdown-preview-view`)
    /// con margen centrado `--file-line-width: 700px`, `.inline-title` editable y resaltado Tree-sitter.
    fn step_font(&mut self, larger: bool, cx: &mut Context<Self>) {
        let (smallest, largest) = rustdian_core::Settings::FONT_RANGE;
        self.change_settings(cx, |settings| {
            let size = if larger { settings.font_size + 1 } else { settings.font_size - 1 };
            settings.font_size = size.clamp(smallest, largest);
        });
    }

    /// Ctrl and the wheel change the size of the text over a note, if the settings say so.
    fn font_wheel(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.config.settings.wheel_font_size {
            return None;
        }
        let (shell, plain) = (cx.weak_entity(), self.plain_wheel.clone());
        let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            window.on_mouse_event(move |event: &gpui::ScrollWheelEvent, phase, window, cx| {
                if phase != gpui::DispatchPhase::Capture || !bounds.contains(&event.position) {
                    return;
                }
                // A scroll that is still going on does not turn into a change of size.
                let scrolling = plain.get().is_some_and(|last| last.elapsed() < Duration::from_millis(500));
                if !event.modifiers.control || scrolling {
                    return plain.set(Some(Instant::now()));
                }
                let turned = event.delta.pixel_delta(window.line_height()).y;
                if turned != px(0.) {
                    let _ = shell.update(cx, |shell, cx| shell.step_font(turned > px(0.), cx));
                }
                cx.stop_propagation();
            });
        };
        Some(canvas(|_, _, _| {}, paint).absolute().inset_0())
    }

    fn render_markdown_note_view(
        &self,
        group_id: usize,
        tab: &crate::workspace_state::TabItem,
        is_focused_group: bool,
        theme: &AppTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let margin = if self.layout.zone_of(group_id) == Some(Zone::Center) { theme.spacing.size_4_8 } else { px(20.) };
        let tab_id = tab.id;
        let editor_focused = is_focused_group
            && tab.view_mode == ViewMode::LivePreview
            && !self.editing_property()
            && !self.editing_footnote()
            && !self.editing_preview()
            && self.explorer.renaming.is_none()
            && !self.editing_search
            && !self.explorer_has_keys()
            && self.tree_with_keys().is_none()
            && self.knowledge.filter_focused.is_none()
            && self.used_pdf().is_none()
            && self.active_modal.is_none()
            && self.prompt.is_none()
            && self.viewer.is_none()
            && self.dialog.is_none();

        let body_start_line = self.properties_line_count(tab);
        let shell = cx.entity();
        let holder = shell.clone();
        let note = NoteContext {
            theme,
            is_known: &|target| self.link_exists(tab.file_path.as_deref(), target),
            embed: &|target| self.embed((&holder, tab_id), tab.file_path.as_deref(), target),
            on_click: Rc::new(move |click, window, cx| {
                shell.update(cx, |this, cx| {
                    window.focus(&this.focus_handle);
                    this.layout.focus_group(group_id);
                    this.editor_click(tab_id, click, LinkPlace::of(window.modifiers()), cx);
                });
            }),
        };
        let mut below = None;
        let body_element: AnyElement = match tab.view_mode {
            ViewMode::LivePreview => {
                let press = Rc::new(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus_handle);
                    this.knowledge.filter_focused = None;
                    this.finish_property_edit(cx);
                    this.reset_link_suggestion();
                    this.close_all_popups();
                    this.finish_name_edit(cx);
                    this.editing_search = false;
                    this.layout.focus_group(group_id);
                    this.explorer.selected_path = this.layout.active_file_path().map(Path::to_path_buf);
                    let Some(tab) = this.layout.find_tab_by_id_mut(tab_id) else { return };
                    let click = tab.editor.handle_mouse_down(event);
                    if click.is_none() && !tab.source && tab.editor.align_entered_table() {
                        this.note_edited(tab_id, cx);
                    }
                    if let Some(click) = click {
                        this.editor_click(tab_id, click, LinkPlace::of(event.modifiers), cx);
                    }
                    this.reset_caret_blink(cx);
                    cx.notify();
                }));
                below = Some(press.clone());
                render_editor_lines(
                tab_id,
                &tab.editor,
                &EditorView {
                    focused: editor_focused,
                    caret_visible: self.caret_visible,
                    live: !tab.source,
                    first_line: body_start_line,
                    menu: self.popup_menu.is_some(),
                    top_fraction: px(if body_start_line == 0 { 0.19 } else { 0. }),
                    line_numbers: self.config.settings.line_numbers,
                    note: &note,
                },
                move |event, window, cx| press(event, window, cx),
                )
            }
            ViewMode::Reading => {
                // The untouched YAML is shown literally when source mode is selected for properties.
                let source = self.knowledge.properties == PropertiesMode::Source;
                let markdown = if source { tab.editor.doc.text() } else { String::new() };
                let end = tab.editor.frontmatter.as_ref().filter(|_| source).map_or(0, |fm| fm.span.end);
                let first = if source { markdown[..end].matches('\n').count() } else { body_start_line };
                let yaml = markdown[..end].lines().map(|line| div().child(SharedString::from(line.to_owned())));
                let yaml = div().font_family(theme.typography.font_monospace.clone()).children(yaml.collect::<Vec<_>>());
                let blocks = render_reading_content(&tab.editor, first, &note);
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if let Some(tab) = this.layout.find_tab_by_id_mut(tab_id) {
                            tab.editor.pick(event);
                        }
                        cx.notify();
                    }))
                    .when(body_start_line == 0, |el| el.pt(px(0.19)))
                    .when(end > 0, |el| el.child(yaml))
                    .children(blocks)
                    .into_any_element()
            }
        };

        let mut inner = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .font_family(theme.typography.font_text.clone());
        if self.config.settings.readable_line_length {
            inner = inner.max_w(theme.shell.file_line_width);
        }

        let scroll = match tab.view_mode {
            ViewMode::LivePreview => tab.editor.scroll.clone(),
            _ => scroll_handle(("reading", tab_id), cx),
        };
        tab.editor.find().scroll = Some(scroll.clone()).filter(|_| tab.view_mode == ViewMode::Reading);
        div()
            .id(("markdown-note-scroll", tab_id))
            .capture_any_mouse_down(cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                // What is under the press may start another selection.
                if event.button == MouseButton::Left && !event.modifiers.shift && let Some(tab) = shell.layout.find_tab_by_id(tab_id) {
                    tab.editor.unpick();
                    cx.notify();
                }
            }))
            .on_mouse_move(cx.listener(move |shell, event: &MouseMoveEvent, _, cx| shell.note_hovered(tab_id, event, cx)))
            .on_mouse_up(MouseButton::Middle, cx.listener(move |shell, event: &MouseUpEvent, _, cx| {
                let link = shell.layout.find_tab_by_id(tab_id).and_then(|tab| tab.editor.link_under(event.position));
                if let Some((_, target)) = link {
                    shell.layout.focus_group(group_id);
                    shell.editor_click(tab_id, EditorClick::Link(target), LinkPlace::NewTab, cx);
                }
            }))
            .when(tab.view_mode == ViewMode::LivePreview, |el| {
                drop_place(el, DropPlace::Note(tab_id), true, cx).on_drop(cx.listener(|shell, _: &FileDrag, window, cx| shell.drop_files(window, cx))).on_drop(cx.listener(move |shell, files: &gpui::ExternalPaths, window, cx| {
                    shell.drop_outside_files(tab_id, files.paths(), window.mouse_position(), cx)
                }))
            })
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .pl(margin) // --file-margins: 32px, 20px in a sidebar
            .pr(margin + px(12.)) // plus the stable scrollbar gutter
            .py(margin)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _event, _window, cx| {
                    this.finish_property_edit(cx);
                    this.close_all_popups();
                    this.finish_name_edit(cx);
                    this.editing_search = false;
                    this.layout.focus_group(group_id);
                    this.explorer.selected_path = this.layout.active_file_path().map(Path::to_path_buf);
                    cx.notify();
                }),
            )
            // In a row, so that what is inside takes the width that is left after the maximum.
            .child(div().flex().flex_shrink_0().justify_center().child(
                inner
                    .children(self.config.settings.inline_title.then(|| self.note_title(tab, theme, cx)))
                    .children(self.render_properties(tab, false, tab.editor.scroll.bounds().size.width - px(64.), theme, cx))
                    .child({
                        let pressed = Rc::new(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&this.focus_handle);
                            this.finish_property_edit(cx);
                            this.finish_name_edit(cx);
                            this.layout.focus_group(group_id);
                            this.text_right_clicked(tab_id, event.position, cx);
                        }));
                        let on_margin = pressed.clone();
                        // The handles of the rows of a table are outside the text.
                        let margin = div().absolute().left(px(-24.)).w(px(24.)).top_0().bottom_0();
                        div()
                            .relative()
                            .w_full()
                            .child(body_element)
                            .on_mouse_down(MouseButton::Right, move |event, window, cx| pressed(event, window, cx))
                            .child(margin.on_mouse_down(MouseButton::Right, move |event, window, cx| on_margin(event, window, cx)))
                    })
                    .children(self.render_inline_backlinks(tab, theme, cx))
                    .child({
                        // Half the view, so the last line can go up to the middle. A press there goes to the end.
                        let room = div().h(scroll.bounds().size.height / 2.);
                        match below {
                            Some(press) => room.cursor_text().on_mouse_down(MouseButton::Left, move |event, window, cx| press(event, window, cx)),
                            None => room,
                        }
                    }),
            ))
            .scrollable_with_room(&scroll, theme)
    }

    /// `.status-bar` — Barra de estado anclada abajo a la derecha con conteo real de palabras/caracteres y acciones reales.
    fn render_status_bar(&self, theme: &AppTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_bg = theme.colors.background_modifier_hover;
        let text_normal = theme.colors.text_normal;

        let note = self.layout.view_tab();
        let (words, chars) = note
            .map(|tab| tab.text_stats())
            .unwrap_or((0, 0));
        let backlinks = self
            .layout
            .active_file_path()
            .map_or(0, |path| self.knowledge.index.incoming(path).iter().map(|note| note.mentions.len()).sum());
        let active_mode = note.map_or(ViewMode::LivePreview, |tab| tab.view_mode);
        let source = note.is_some_and(|tab| tab.source);
        let mode_icon = match active_mode {
            ViewMode::LivePreview if source => ObsidianIcon::CodeTwo,
            ViewMode::LivePreview => ObsidianIcon::EditThree,
            ViewMode::Reading => ObsidianIcon::BookOpen,
        };
        let properties = note
            .and_then(|tab| tab.editor.frontmatter.as_ref())
            .map_or(0, |frontmatter| frontmatter.properties.len());
        let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });

        let is_note = note.is_some_and(|tab| tab.kind != TabKind::Attachment);
        knowledge_ui::tabular(div())
            .absolute()
            .bottom_0()
            .right_0()
            .flex()
            .items_center()
            .h(theme.shell.status_bar_height)
            .pl(theme.spacing.size_4_1)
            .pr(theme.spacing.size_4_2)
            .gap(theme.spacing.size_4_1)
            .bg(theme.colors.background_secondary)
            .border_t(theme.shell.divider_width)
            .border_l(theme.shell.divider_width)
            .border_color(theme.colors.divider_color)
            .rounded_tl(theme.radius.m)
            .text_size(theme.typography.ui_smaller)
            .line_height(px(14.0))
            .text_color(theme.colors.text_muted)
            .when(self.plugin_on("backlink"), |el| el.child(self.with_tooltip(
                "tip-status-backlinks",
                "Ver enlaces entrantes en sidebar derecha",
                TooltipPlacement::Top,
                theme,
                div()
                    .id("status-bar-backlinks")
                    .flex()
                    .items_center()
                    .px(theme.spacing.size_2_2)
                    .py(px(3.0))
                    .rounded(theme.radius.s)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover_bg))
                    .on_hover(cx.listener(|this, hovered, _window, cx| {
                        this.set_hovered_tooltip("tip-status-backlinks", *hovered, cx);
                    }))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.go_to_panel(Panel::Backlinks, cx);
                    }))
                    .group("status-backlinks")
                    .child(hover_text("status-backlinks", text_normal, || {
                        count(backlinks, "enlace entrante", "entrantes")
                    })),
            )))
            .when(properties > 0 && self.plugin_on("properties"), |el| {
                el.child(
                    div()
                        .px(theme.spacing.size_2_2)
                        .py(px(3.0))
                        .id("status-bar-properties")
                        .rounded(theme.radius.s)
                        .cursor_pointer()
                        .group("status-properties")
                        .hover(move |s| s.bg(hover_bg))
                        .on_click(cx.listener(|this, _event, _window, cx| {
                            this.go_to_panel(Panel::FileProperties, cx);
                        }))
                        .child(hover_text("status-properties", text_normal, || {
                            count(properties, "propiedad", "propiedades")
                        })),
                )
            })
            .when(is_note && self.config.settings.show_editor_status, |el| el.child(self.with_tooltip(
                "tip-status-mode",
                match active_mode {
                    ViewMode::LivePreview if source => "Codigo fuente",
                    ViewMode::LivePreview => "Vista previa",
                    ViewMode::Reading => "Leyendo",
                },
                TooltipPlacement::Top,
                theme,
                div()
                    .id("status-bar-view-mode")
                    .flex()
                    .items_center()
                    .gap(theme.spacing.size_2_1)
                    .px(theme.spacing.size_2_2)
                    .py(px(3.0))
                    .rounded(theme.radius.s)
                    .cursor_pointer()
                    .group("status-mode")
                    .hover(move |s| s.bg(hover_bg))
                    .on_hover(cx.listener(|this, hovered, _window, cx| {
                        this.set_hovered_tooltip("tip-status-mode", *hovered, cx);
                    }))
                    .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _window, cx| {
                        let mode = |label, icon, mode, in_source| {
                            let checked = active_mode == mode && (mode == ViewMode::Reading || source == in_source);
                            Some(popup_menu::MenuItem::new(label, Some(icon), move |this: &mut Self, _: &mut Window, cx| {
                                if let Some(tab) = this.layout.active_tab_mut() {
                                    tab.set_mode(mode);
                                    tab.source = in_source;
                                }
                                cx.notify();
                            })
                            .checked(checked))
                        };
                        let items = vec![
                            mode("Leyendo", ObsidianIcon::BookOpen, ViewMode::Reading, source),
                            mode("Codigo fuente", ObsidianIcon::CodeTwo, ViewMode::LivePreview, true),
                            mode("Vista previa", ObsidianIcon::EditThree, ViewMode::LivePreview, false),
                        ];
                        this.show_menu(event.position(), items, cx);
                    }))
                    .child(obsidian_icon(
                        mode_icon,
                        px(16.),
                        theme.colors.text_muted,
                    )
                    .group_hover("status-mode", move |icon| icon.text_color(text_normal))),
            )))
            .when(is_note && self.plugin_on("word-count"), |el| el.child(
                div()
                    .id("status-bar-word-count")
                    .flex()
                    .items_center()
                    .gap(theme.spacing.size_4_2)
                    .px(theme.spacing.size_2_2)
                    .py(px(3.0))
                    .rounded(theme.radius.s)
                    .child(count(words, "palabra", "palabras"))
                    .child(count(chars, "carácter", "caracteres")),
            ))
    }
}

impl Focusable for AppShell {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        if self.popup_menu.is_none() {
            self.explorer.context_menu = None;
        }
        if std::mem::take(&mut self.take_focus) {
            window.focus(&self.focus_handle);
        }

        if self.screen == AppScreen::Starter {
            let focus = self.focus_handle.clone();
            return self.render_starter(&focus, window, cx);
        }
        if std::mem::take(&mut self.grow) {
            window.defer(cx, |window, _| window.resize(gpui::size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1))));
        }

        self.sync_graph_tabs(&theme, window, cx);
        if let Some(task) = self.graph_task.take()
            && let Some(graph) = self.layout.active_tab().and_then(|tab| self.graph_view(tab.id))
        {
            graph.update(cx, |graph, cx| match task {
                CommandId::FindInNote => graph.search(window, cx),
                _ => graph.start_history(cx),
            });
        }
        if std::mem::take(&mut self.closing) && self.save_open_notes(cx) {
            window.remove_window();
        }
        let active = self.layout.active_file_path();
        if self.config.settings.auto_reveal && active.is_some() && active != self.revealed.as_deref() {
            self.revealed = active.map(Path::to_path_buf);
            if let Some(path) = self.revealed.clone() {
                self.explorer.show(path, cx);
            }
        }
        if let Some(menu) = self.caret_menu.take() {
            self.show_caret_menu(menu, &theme, window, cx);
        }
        self.step_property_drag(window);
        let link_suggestions = self.render_link_suggestions(&theme, window, cx);
        let show_left_sidebar =
            self.layout.left_sidebar_open || self.left_anim_mode == SidebarAnimMode::Closing;
        let show_right_sidebar =
            self.layout.right_sidebar_open || self.right_anim_mode == SidebarAnimMode::Closing;

        div()
            .id("app-container")
            .key_context("RustdianShell")
            .track_focus(&self.focus_handle)
            // An open menu takes the keys wherever the focus is.
            // Not a listener of this element: it would miss the presses on what covers it, such as a board.
            .child({
                let shell = cx.entity();
                gpui::canvas(|_, _, _| {}, move |_, _, window, _| {
                    window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture {
                            shell.update(cx, |shell, cx| {
                                // The one that is pressed takes it back.
                                shell.pdf_used = None;
                                shell.media_used = None;
                                shell.name_pressed_outside(event, cx);
                            });
                        }
                    });
                })
                .absolute()
            })
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
                    this.put_down();
                    return cx.stop_propagation();
                }
                if !this.starter.menu && this.handle_menu_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_key_down(event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event, _window, cx| {
                    if this.explorer.context_menu.is_some() {
                        this.close_all_popups();
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &OpenGraphView, _window, cx| {
                this.execute_command(CommandId::OpenGraphView, cx);
            }))
            .on_action(cx.listener(|this, _: &AddProperty, _window, cx| {
                this.execute_command(CommandId::AddProperty, cx);
            }))
            .on_action(cx.listener(|this, _: &NavigateBack, _window, cx| {
                this.execute_command(CommandId::NavigateBack, cx);
            }))
            .on_action(cx.listener(|this, _: &NavigateForward, _window, cx| {
                this.execute_command(CommandId::NavigateForward, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleLeftSidebar, _window, cx| {
                this.execute_command(CommandId::ToggleLeftSidebar, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleRightSidebar, _window, cx| {
                this.execute_command(CommandId::ToggleRightSidebar, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleRibbon, _window, cx| {
                this.execute_command(CommandId::ToggleRibbon, cx);
            }))
            .on_action(cx.listener(|this, _: &NewTab, _window, cx| {
                this.execute_command(CommandId::NewTab, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, _window, cx| {
                this.execute_command(CommandId::CloseTab, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                window.focus(&this.focus_handle);
                this.open_settings(cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                window.focus(&this.focus_handle);
                this.execute_command(CommandId::NextTab, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
                window.focus(&this.focus_handle);
                this.execute_command(CommandId::PreviousTab, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, _, cx| this.execute_command(CommandId::CloseWindow, cx)))
            .on_action(cx.listener(|this, _: &ReopenTab, window, cx| {
                window.focus(&this.focus_handle);
                this.execute_command(CommandId::ReopenTab, cx);
            }))
            .on_action(cx.listener(|this, _: &SplitVertical, _window, cx| {
                this.execute_command(CommandId::SplitVertical, cx);
            }))
            .on_action(cx.listener(|this, _: &SplitHorizontal, _window, cx| {
                this.execute_command(CommandId::SplitHorizontal, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleTheme, _window, cx| {
                this.execute_command(CommandId::ToggleTheme, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenQuickSwitcher, _window, cx| {
                this.execute_command(CommandId::OpenQuickSwitcher, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenCommandPalette, _window, cx| {
                this.execute_command(CommandId::OpenCommandPalette, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenGlobalSearch, _window, cx| {
                this.execute_command(CommandId::OpenGlobalSearch, cx);
            }))
            .on_action(cx.listener(|this, _: &CreateNewNote, _window, cx| {
                this.execute_command(CommandId::CreateNewNote, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleViewMode, _window, cx| {
                this.execute_command(CommandId::ToggleViewMode, cx);
            }))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.release_board_space(cx);
                }
            }))
            .on_modifiers_changed(cx.listener(|this, event: &gpui::ModifiersChangedEvent, _, cx| {
                if event.modifiers.secondary() {
                    this.preview_key(cx);
                }
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.handle_mouse_move(event, window, cx);
            }))
            .map(|el| self.landing_limits(el, &theme, cx))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    this.handle_mouse_up(event, cx);
                }),
            )
            // Also over what covers the text: a PDF, a panel.
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, event, _, cx| this.release_in_editor(event, cx)))
            .flex()
            .flex_row()
            .relative()
            .size_full()
            .bg(theme.colors.background_primary)
            .text_color(theme.colors.text_normal)
            .font_family(theme.typography.font_interface.clone())
            // `.workspace-ribbon.mod-primary`
            .when(self.config.settings.show_ribbon, |el| {
                el.child(self.render_ribbon(&theme, cx))
            })
            // `.workspace-split.mod-left-split` (abierta o cerrándose suavemente) + divisor
            .when(show_left_sidebar, |el| {
                el.child(self.render_left_sidebar(&theme, cx)).when(
                    self.layout.left_sidebar_open,
                    |el| {
                        el.child(self.render_sidebar_divider(
                            "left-sidebar-divider",
                            true,
                            &theme,
                            cx,
                        ))
                    },
                )
            })
            // `.workspace-split.mod-root`
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .bg(theme.colors.background_primary)
                    .child(self.render_split_node(
                        &self.layout.trees[0],
                        true,
                        true,
                        true,
                        &theme,
                        cx,
                    )),
            )
            // divisor + `.workspace-split.mod-right-split` (abierta o cerrándose suavemente)
            .when(show_right_sidebar, |el| {
                el.child(self.render_right_sidebar(&theme, cx)).when(self.layout.right_sidebar_open, |el| {
                    el.child(self.render_sidebar_divider(
                        "right-sidebar-divider",
                        false,
                        &theme,
                        cx,
                    ))
                })
            })
            .children(self.render_landing(&theme, cx))
            .children(self.render_dragged_property(&theme, cx))
            // Controles de ventana integrados en la franja superior (`40px`)
            .child(self.render_top_right_window_controls(window, &theme, cx))
            // `.status-bar` anclada abajo a la derecha
            .when(self.layout.view_tab().is_some_and(|tab| matches!(
                tab.kind, TabKind::MarkdownFile | TabKind::Attachment
            )), |el| el.child(self.render_status_bar(&theme, cx)))
            .children(link_suggestions)
            .children(self.render_previews(window, &theme, cx))
            .children(self.render_link_tip(window, &theme))
            .children(self.render_image_tip(&theme))
            .children(self.render_bookmark_editor(&theme, cx))
            .children(self.render_panel_sort_menu(&theme, window, cx))
            .children(self.render_base_panel(window, &theme, cx))
            .children(self.render_full_media(&theme, window, cx))
            .children(self.render_popup_menu(&theme, window, cx).filter(|_| !self.starter.menu))
            .children(self.render_property_merge(&theme, cx))
            .when_some(self.active_modal, |el, modal| {
                match modal {
                    ShellModal::Settings => el.child(self.render_settings_modal(window, &theme, cx)),
                }
            })
            .children(self.render_board_help(&theme, cx))
            .children(self.render_prompt(window.viewport_size(), &theme, cx))
            .children(self.render_recovery(false, window.viewport_size(), &theme, cx))
            .children(self.render_dialog(false, &theme, cx))
            .children(self.render_debug_info(&theme, cx))
            .children(self.render_viewer(window, &theme, cx))
            .children(self.render_notices(false, &theme, cx))
            .into_any_element()
    }
}
