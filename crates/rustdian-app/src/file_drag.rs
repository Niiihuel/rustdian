//! Dragging files and folders of the explorer (Fase 2 spec, §8).

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    Context, DragMoveEvent, ExternalPaths, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use rustdian_theme::{ObsidianIcon, obsidian_icon};

use crate::shell::AppShell;
use crate::theme::AppTheme;

/// How long a closed folder waits under the pointer before it opens.
pub const OPENS_AFTER: Duration = Duration::from_millis(750);

pub struct FileDrag;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropPlace {
    Folder(PathBuf),
    Note(usize),
    /// Where the pointer is in a canvas.
    Board(usize),
    /// In place of what this tab shows.
    Tab(usize),
    /// In a new tab of this pane, at this position.
    Strip(usize, usize),
}

struct Ghost {
    shell: WeakEntity<AppShell>,
    label: SharedString,
    icon: ObsidianIcon,
    offset: Point<Pixels>,
}

/// The label beside the pointer.
pub fn ghost_box(cx: &gpui::App) -> gpui::Div {
    div()
        .absolute()
        .max_w(px(300.))
        .px(px(8.))
        .py(px(6.))
        .rounded(px(4.))
        .bg(gpui::black().opacity(0.85))
        .text_color(gpui::white())
        .font_family(cx.global::<AppTheme>().typography.font_interface.clone())
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(13.))
        .line_height(px(16.9))
        .whitespace_nowrap()
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = self.shell.upgrade().map(|shell| shell.read(cx));
        let action = shell.and_then(|shell| shell.drop_label());
        div().child(
            ghost_box(cx)
                .left(self.offset.x + px(5.))
                .top(self.offset.y + px(5.))
                .child(
                    div().flex().items_center().gap(px(4.)).child(obsidian_icon(self.icon, px(14.), gpui::white().opacity(0.7))).child(self.label.clone()),
                )
                .children(action.map(|action| div().pt(px(2.)).text_size(px(12.)).line_height(px(15.6)).opacity(0.7).child(action))),
        )
    }
}

/// Lets a file be dragged. `picked` are the rows that go together if it is one of them.
pub fn draggable<E: StatefulInteractiveElement>(row: E, path: &Path, name: &str, folder: bool, picked: &[PathBuf], cx: &mut Context<AppShell>) -> E {
    let label = SharedString::from(name.to_owned());
    let path = path.to_path_buf();
    let (paths, icon, label) = match picked {
        [_, _, ..] if picked.contains(&path) => (picked.to_vec(), ObsidianIcon::Files, several(picked).into()),
        _ => (vec![path], if folder { ObsidianIcon::Folder } else { ObsidianIcon::File }, label),
    };
    lifts(row, icon, cx, move |shell| {
        shell.explorer.dragged = paths.clone();
        label.clone()
    })
}

/// Lets something be dragged. `start` leaves it in the shell and answers how it is called.
pub fn lifts<E: StatefulInteractiveElement>(
    row: E,
    icon: ObsidianIcon,
    cx: &mut Context<AppShell>,
    start: impl Fn(&mut AppShell) -> SharedString + 'static,
) -> E {
    let shell = cx.weak_entity();
    row.on_drag(FileDrag, move |_, offset, _, cx| {
        let lifted = shell.update(cx, |shell, _| {
            shell.put_down();
            start(shell)
        });
        let (shell, label) = (shell.clone(), lifted.unwrap_or_default());
        gpui::AppContext::new(cx, |_| Ghost { shell, label, icon, offset })
    })
}

/// The original does not translate it.
fn several(paths: &[PathBuf]) -> String {
    let folders = paths.iter().filter(|path| path.is_dir()).count();
    match (paths.len() - folders, folders) {
        (files, 0) => format!("{files} files"),
        (0, folders) => format!("{folders} folders"),
        (files, folders) => format!("{files} files and {folders} folders"),
    }
}

/// Makes an element the place to drop. The one drawn last under the pointer wins, so inner ones do.
pub fn drop_place<E: InteractiveElement + FluentBuilder>(el: E, place: DropPlace, outer: bool, cx: &mut Context<AppShell>) -> E {
    let from_outside = place.clone();
    el.on_drag_move(cx.listener(move |shell, event: &DragMoveEvent<FileDrag>, _, cx| {
        let inside = event.bounds.contains(&event.event.position);
        if inside {
            shell.dragged_over(Some(place.clone()), event.event.position, cx);
        } else if outer && shell.explorer.drop_place.as_ref() == Some(&place) {
            shell.dragged_over(None, event.event.position, cx);
        }
    }))
    .when(matches!(from_outside, DropPlace::Folder(_)), |el| {
        el.on_drag_move(cx.listener(move |shell, event: &DragMoveEvent<ExternalPaths>, _, cx| {
            let at = event.event.position;
            if event.bounds.contains(&at) {
                shell.dragged_over(Some(from_outside.clone()), at, cx);
            } else if outer && shell.explorer.drop_place.as_ref() == Some(&from_outside) {
                shell.dragged_over(None, at, cx);
            }
        }))
    })
}
