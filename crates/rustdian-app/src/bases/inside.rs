//! A base inside a note: `![[x.base]]`, or written in a block of code (Fase 2 spec, «Bases»).

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use gpui::Entity;

use super::super::*;
use super::table::{Home, OpenBase};

/// What the block of code of a base starts with; no name of a file does.
pub const BLOCK: &str = "```base\n";
/// One that is scrolled out of the view stays for a while.
const OUT_OF_VIEW: Duration = Duration::from_secs(10);

pub(super) struct Inside {
    /// The tab, or the preview, that shows the note.
    holder: usize,
    seen: Instant,
    /// Leaves room for the button that shows the source.
    pub button: bool,
}

impl Inside {
    pub fn is_gone(&self) -> bool {
        self.seen.elapsed() > OUT_OF_VIEW
    }
}

#[derive(Clone, IntoElement)]
pub struct BaseInside {
    shell: Entity<AppShell>,
    holder: usize,
    key: usize,
    home: Home,
    note: PathBuf,
    /// The one that its link names.
    view: Option<String>,
    button: bool,
}

/// Never the number of a tab or of a preview.
// shortcut: the same base twice in a note shares its state; telling them apart needs their place in the text.
fn key_of(holder: usize, home: &Home, view: Option<&str>) -> usize {
    let mut hasher = DefaultHasher::new();
    (holder, home, view).hash(&mut hasher);
    hasher.finish() as usize >> 3 | 1 << (usize::BITS - 3)
}

impl BaseInside {
    pub fn new((shell, holder): (&Entity<AppShell>, usize), home: Home, note: Option<&Path>, view: Option<&str>) -> Self {
        let note = note.map(Path::to_path_buf).unwrap_or_default();
        Self { shell: shell.clone(), holder, key: key_of(holder, &home, view), home, note, view: view.map(str::to_owned), button: false }
    }

    pub fn with_room(self, button: bool) -> Self {
        Self { button, ..self }
    }
}

impl gpui::RenderOnce for BaseInside {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.shell.clone().update(cx, |shell, cx| shell.render_base_inside(self, window, cx))
    }
}

impl AppShell {
    fn render_base_inside(&mut self, asked: BaseInside, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = self.base_keys.get(&asked.key).copied().unwrap_or(asked.key);
        let theme = cx.global::<AppTheme>().clone();
        let known = self.bases.get(&id).is_some_and(|open| open.home == asked.home && std::sync::Arc::ptr_eq(&open.index, &self.knowledge.index));
        let inside = Inside { holder: asked.holder, seen: Instant::now(), button: asked.button };
        if known {
            self.bases.get_mut(&id).expect("it is open").inside = Some(inside);
        } else {
            let new = !self.bases.contains_key(&id);
            self.load_base(id, asked.home, asked.note, Some(inside), window, cx);
            let open = self.bases.get_mut(&id).expect("it was just open");
            let named = open.base.views.iter().position(|view| Some(&view.name) == asked.view.as_ref()).filter(|at| new && *at != open.view);
            if let Some(at) = named {
                open.view = at;
                self.refresh_base(id, window, cx);
            }
        }
        div()
            .id(("base-inside", id))
            .w_full()
            .cursor_default()
            .child(self.render_base(id, &theme, cx))
            // The note under it has nothing to do with these.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |shell, _, _, cx| {
                let writing = shell.editing_property();
                if let Some(open) = shell.bases.get_mut(&id).filter(|open| !writing && (open.cell.is_some() || open.searching)) {
                    (open.cell, open.searching) = (None, false);
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// Whether what holds a base is in front.
    pub(super) fn base_in_front(&self, id: usize) -> bool {
        let holder = self.bases.get(&id).and_then(|open| open.inside.as_ref()).map_or(id, |inside| inside.holder);
        self.layout.active_tab().is_some_and(|tab| tab.id == holder) || self.preview_note(holder).is_some()
    }

    /// The base that has the keys: that of the tab, or the one of a note where something was pressed.
    pub(super) fn base_with_keys(&self) -> Option<usize> {
        let active = self.layout.active_tab().map(|tab| tab.id).filter(|tab| self.bases.contains_key(tab));
        active.or_else(|| {
            let busy = |open: &OpenBase| open.inside.is_some() && (open.cell.is_some() || open.searching);
            self.bases.iter().find(|(id, open)| busy(open) && self.base_in_front(**id)).map(|(id, _)| *id)
        })
    }

    /// Puts another base where the block of a note was.
    pub(super) fn write_base_block(&mut self, id: usize, note: &Path, before: &str, after: &str, cx: &mut Context<Self>) -> Result<(), String> {
        const LOST: &str = "el bloque ya no está en la nota";
        let text = match self.layout.find_tab_by_path(note) {
            Some(tab) => tab.editor.doc.text(),
            None => std::fs::read_to_string(note).map_err(|error| error.to_string())?.replace("\r\n", "\n"),
        };
        let start = block_at(&text, before).ok_or(LOST)?;
        let end = start + before.len();
        let fresh = format!("{}{after}{}", &text[..start], &text[end..]);
        let home = Home::Block(note.to_path_buf(), after.to_owned());
        if let Some(inside) = self.bases.get(&id).and_then(|open| open.inside.as_ref()) {
            // It is still the same base, with another text.
            self.base_keys.insert(key_of(inside.holder, &home, None), id);
        }
        match self.write_note_header(note, (&text, fresh.clone()), &fresh[..start + after.len()], end, cx) {
            true => Ok(()),
            false => Err(LOST.into()),
        }
    }
}

/// Where the text of a block of a base starts.
fn block_at(text: &str, code: &str) -> Option<usize> {
    text.match_indices(code).map(|(at, _)| at).find(|at| {
        let fence = text[..*at].strip_suffix('\n').and_then(|before| before.lines().next_back());
        fence.is_some_and(|fence| fence.trim_start_matches(['`', '~', ' ', '>']).split_whitespace().next() == Some("base"))
    })
}

#[cfg(test)]
mod tests {
    use super::block_at;

    #[test]
    fn a_block_is_found_by_its_text_only_under_its_fence() {
        let text = "views:\n\n```yaml\nviews:\n```\n\n```base\nviews:\n```\n";
        assert_eq!(block_at(text, "views:"), text.rfind("views:"));
        assert_eq!(block_at(text, "otra"), None);
    }
}
