//! What a link leads to, shown beside it while the pointer rests there (Fase 5 spec, §14).

use std::{cell::Cell, ops::Range};

use gpui::{Hitbox, HitboxBehavior, ScrollHandle, Size, size};
use rustdian_core::{is_image_file, knowledge::Footnote};
use rustdian_editor::{EditorView, LinkTarget, MarkdownEditorState, handle_editor_key_down, render_editor_lines};
use rustdian_theme::Scrollable;

use super::*;
use crate::{tooltip::render_link_tooltip, workspace_state::TabItem};

/// Until it shows, and until it leaves.
const WAIT: Duration = Duration::from_millis(300);
/// It is read this long before it shows, to know its size.
const READ: Duration = Duration::from_millis(100);
const FADE: Duration = Duration::from_millis(80);
/// Until the tooltip of a link shows, and how soon the next one is shown at once.
const TIP_WAIT: Duration = Duration::from_secs(1);
const TIP_NEXT: Duration = Duration::from_millis(100);
/// How long Ctrl can come after the pointer stops.
const KEY_WAIT: Duration = Duration::from_secs(2);
const GAP: Pixels = px(10.);
const WIDTH: Pixels = px(450.);
const HEIGHT: Pixels = px(400.);
/// Far from the numbers of the tabs, whose properties are drawn the same way.
const FIRST_ID: usize = 1 << 30;

/// The kinds of places with links, each with its setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkFrom {
    Search,
    Reading,
    Editor,
    Tabs,
    Explorer,
    Properties,
    Bookmarks,
    Outline,
    Graph,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Goal {
    File(PathBuf, Option<usize>),
    /// As written in a note.
    Link(Option<PathBuf>, String),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hover {
    pub from: LinkFrom,
    pub at: Bounds<Pixels>,
    pub goal: Goal,
}

#[derive(Default)]
pub(super) struct Previews {
    open: Vec<Preview>,
    made: usize,
    /// What Ctrl would open, from which preview, and when the pointer last moved.
    pending: Option<(Hover, Option<usize>, Instant)>,
    /// The pointer is on a node of the graph, which has no box of its own.
    on_node: bool,
    /// What was pressed: it opens again once the pointer leaves it.
    dismissed: Option<Goal>,
    tip: Option<Tip>,
    /// When the last one left: the next shows at once.
    tip_left: Option<Instant>,
    unfolded: bool,
}

/// The link under the pointer and its tooltip.
type LinkUnder = (Option<(Bounds<Pixels>, LinkTarget)>, Option<(Bounds<Pixels>, String)>);

/// Where a link leads, above it.
struct Tip {
    at: Bounds<Pixels>,
    text: String,
    shown: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Waiting,
    Shown,
    Leaving,
}

struct Preview {
    id: usize,
    /// The preview its link is in.
    parent: Option<usize>,
    hover: Hover,
    over: bool,
    stage: Stage,
    /// Counts the times it was about to leave.
    turn: usize,
    body: Option<Body>,
    /// Where what it shows is in its note, and how it was when last taken there.
    part: Range<usize>,
    written: String,
    editing: bool,
    /// A note that was just made, with its name to be written.
    new: bool,
    /// Not in the file yet, because the note is in no tab.
    unsaved: bool,
    scroll: ScrollHandle,
    natural: Rc<Cell<Size<Pixels>>>,
    area: Rc<Cell<Bounds<Pixels>>>,
}

enum Body {
    /// A note, or a section of one with its title apart.
    Note(Box<TabItem>, Option<Box<MarkdownEditorState>>),
    Image(PathBuf),
    File(String),
    Missing(String),
    Footnote(Box<TabItem>, Footnote),
    /// The name of one that is not written.
    NoFootnote(String),
}

impl Body {
    fn tab(&self) -> Option<&TabItem> {
        match self {
            Body::Note(tab, _) | Body::Footnote(tab, _) => Some(tab),
            _ => None,
        }
    }

    fn tab_mut(&mut self) -> Option<&mut TabItem> {
        match self {
            Body::Note(tab, _) | Body::Footnote(tab, _) => Some(tab),
            _ => None,
        }
    }

    /// What to put in the place of its part of a note.
    fn written(&self, whole: &str, part: &Range<usize>, indent: &str) -> String {
        let Some(tab) = self.tab() else { return String::new() };
        let text = tab.editor.doc.text();
        match self {
            // `[^1]:` needs a space before what is written.
            Body::Footnote(_, note) if whole[..part.start].ends_with(':') => format!(" {}", note.written(&text, indent)),
            Body::Footnote(_, note) => note.written(&text, indent),
            _ => joined(text, &whole[part.end..]),
        }
    }
}

/// Below the link if it fits, else above, else where there is more room, with what is left as its height.
fn place(at: Bounds<Pixels>, panel: Size<Pixels>, view: Size<Pixels>) -> (Point<Pixels>, Option<Pixels>) {
    let (above, below) = (at.top() - GAP, view.height - GAP - at.bottom());
    let left = at.left().min(view.width - GAP - panel.width).max(GAP);
    let need = panel.height + GAP;
    let (top, limit) = if below >= need {
        (at.bottom() + GAP, None)
    } else if above >= need {
        (at.top() - need, None)
    } else if above > below {
        (GAP, Some(above - GAP))
    } else {
        (at.bottom() + GAP, Some(below - GAP))
    };
    (point(left, top), limit)
}

/// Opens a preview when the pointer rests on the element this is put in, which has to be `relative`.
pub(crate) fn preview_spot(from: LinkFrom, goal: Goal, cx: &Context<AppShell>) -> impl IntoElement + use<> {
    let shell = cx.entity();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox: Hitbox, window, _| {
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == gpui::DispatchPhase::Bubble && hitbox.is_hovered(window) {
                    let ctrl = window.modifiers().secondary();
                    let hover = Hover { from, at: hitbox.bounds, goal: goal.clone() };
                    shell.update(cx, |shell, cx| shell.link_hovered(hover, ctrl, window.mouse_position(), cx));
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

impl AppShell {
    fn preview_needs_ctrl(&self, from: LinkFrom) -> bool {
        let keys = &self.config.settings.preview_keys;
        match from {
            LinkFrom::Search => keys.search,
            LinkFrom::Reading => keys.reading,
            LinkFrom::Editor => keys.editor,
            LinkFrom::Tabs => keys.tabs,
            LinkFrom::Explorer => keys.explorer,
            LinkFrom::Properties => keys.properties,
            LinkFrom::Bookmarks => keys.bookmarks,
            LinkFrom::Outline => keys.outline,
            LinkFrom::Graph => keys.graph,
        }
    }

    pub(super) fn link_hovered(&mut self, hover: Hover, ctrl: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.plugin_on("page-preview") || cx.has_active_drag() {
            return;
        }
        if self.previews.dismissed.as_ref() == Some(&hover.goal) {
            return;
        }
        self.previews.dismissed = None;
        let parent = self.preview_at(position);
        if self.previews.open.iter().any(|open| open.parent == parent && open.hover == hover) {
            return;
        }
        if self.preview_needs_ctrl(hover.from) && !ctrl {
            self.previews.pending = Some((hover, parent, Instant::now()));
        } else {
            self.open_preview(hover, parent, cx);
        }
    }

    /// The links of the text of a note.
    pub(super) fn note_hovered(&mut self, tab: usize, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.find_tab_by_id(tab).filter(|_| event.pressed_button.is_none()) else { return };
        let from = if tab.view_mode == ViewMode::Reading { LinkFrom::Reading } else { LinkFrom::Editor };
        let source = tab.file_path.clone();
        let link = tab.editor.link_under(event.position);
        let tip = (from == LinkFrom::Reading).then(|| tab.editor.link_tip(event.position)).flatten();
        let button = tab.editor.image_button(event.position).map(|(at, part)| (at, if part == rustdian_editor::ImagePart::View { "Acercar" } else { "Editar este bloque" }));
        self.image_hovered(button, cx);
        self.tip_hovered(link.as_ref(), tip, from, event, cx);
        self.text_hovered(link, from, source, event, cx);
    }

    /// The links of the text of a footnote in its panel.
    pub(super) fn footnote_link_hovered(&mut self, (link, tip): LinkUnder, editing: bool, source: Option<PathBuf>, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button.is_some() {
            return;
        }
        let from = if editing { LinkFrom::Editor } else { LinkFrom::Reading };
        self.tip_hovered(link.as_ref(), tip.filter(|_| !editing), from, event, cx);
        self.text_hovered(link, from, source, event, cx);
    }

    /// Shows where a link leads after a second, unless a preview shows it.
    fn tip_hovered(&mut self, link: Option<&(Bounds<Pixels>, LinkTarget)>, tip: Option<(Bounds<Pixels>, String)>, from: LinkFrom, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((at, text)) = tip else { return };
        let previewed = matches!(link, Some((_, LinkTarget::Note(_)))) && self.plugin_on("page-preview") && (event.modifiers.secondary() || !self.preview_needs_ctrl(from));
        if !previewed {
            self.tip_over(at, text, cx);
        }
    }

    /// Shows `text` above `at` once the pointer has been there for a second.
    pub(super) fn tip_over(&mut self, at: Bounds<Pixels>, text: String, cx: &mut Context<Self>) {
        let previews = &mut self.previews;
        if previews.tip.as_ref().is_some_and(|tip| tip.at == at && tip.text == text) {
            return;
        }
        let shown = previews.tip.take().is_some_and(|tip| tip.shown) || previews.tip_left.is_some_and(|left| left.elapsed() < TIP_NEXT);
        previews.tip = Some(Tip { at, text: text.clone(), shown });
        if shown {
            return cx.notify();
        }
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(TIP_WAIT).await;
            shell
                .update(cx, |shell, cx| {
                    if let Some(tip) = shell.previews.tip.as_mut().filter(|tip| tip.at == at && tip.text == text) {
                        tip.shown = true;
                        cx.notify();
                    }
                })
                .ok();
        })
        .detach();
    }

    pub(super) fn hide_link_tip(&mut self, cx: &mut Context<Self>) {
        if self.previews.tip.take().is_some_and(|tip| tip.shown) {
            self.previews.tip_left = Some(Instant::now());
            cx.notify();
        }
    }

    pub(super) fn render_link_tip(&self, window: &Window, theme: &AppTheme) -> Option<impl IntoElement + use<>> {
        let tip = self.previews.tip.as_ref().filter(|tip| tip.shown)?;
        Some(render_link_tooltip(&tip.text, tip.at, window, theme))
    }

    fn text_hovered(&mut self, link: Option<(Bounds<Pixels>, LinkTarget)>, from: LinkFrom, source: Option<PathBuf>, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let link = link.and_then(|(at, target)| match target {
            LinkTarget::Note(target) => Some((at, target)),
            LinkTarget::Footnote(number) => {
                let text = self.note_source(source.as_deref())?;
                Some((at, format!("#[^{}]", rustdian_core::knowledge::footnotes(&text).get(number - 1)?.id)))
            }
            _ => None,
        });
        if let Some((at, target)) = link {
            let hover = Hover { from, at, goal: Goal::Link(source, target) };
            self.link_hovered(hover, event.modifiers.secondary(), event.position, cx);
        } else {
            self.previews.dismissed = None;
        }
    }

    /// A link that stays in the same note was pressed.
    pub(super) fn dismiss_previews(&mut self) {
        let goal = self.previews.open.last().map(|open| open.hover.goal.clone());
        self.close_previews();
        self.previews.dismissed = goal;
    }

    /// A node of the graph came under the pointer, or none.
    pub(super) fn node_hovered(&mut self, node: Option<(Goal, Point<Pixels>)>, ctrl: bool, cx: &mut Context<Self>) {
        self.previews.on_node = node.is_some();
        if let Some((goal, position)) = node {
            let at = Bounds { origin: position - point(px(0.), GAP), size: size(px(0.), GAP * 2.) };
            self.link_hovered(Hover { from: LinkFrom::Graph, at, goal }, ctrl, position, cx);
        }
        self.settle_previews(cx);
    }

    /// Ctrl was pressed.
    pub(super) fn preview_key(&mut self, cx: &mut Context<Self>) {
        if let Some((hover, parent, moved)) = self.previews.pending.take()
            && moved.elapsed() < KEY_WAIT
        {
            self.open_preview(hover, parent, cx);
        }
    }

    pub(super) fn close_previews(&mut self) {
        let ids: Vec<_> = self.previews.open.iter().map(|open| open.id).collect();
        ids.into_iter().for_each(|id| self.drop_preview(id));
        self.previews.pending = None;
        self.previews.tip = None;
    }

    fn open_preview(&mut self, hover: Hover, parent: Option<usize>, cx: &mut Context<Self>) {
        let previews = &mut self.previews;
        previews.pending = None;
        previews.made += 1;
        let id = FIRST_ID + previews.made;
        previews.open.push(Preview {
            id,
            parent,
            hover,
            over: true,
            stage: Stage::Waiting,
            turn: 0,
            body: None,
            part: 0..0,
            written: String::new(),
            editing: false,
            new: false,
            unsaved: false,
            scroll: ScrollHandle::new(),
            natural: Rc::default(),
            area: Rc::default(),
        });
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(WAIT - READ).await;
            let read = shell.update(cx, |shell, cx| {
                let at = shell.previews.open.iter().position(|open| open.id == id)?;
                if shell.previews.open[at].body.is_some() {
                    return Some(());
                }
                let (body, part) = shell.preview_body(id, &shell.previews.open[at].hover.goal);
                if !shell.previews.unfolded {
                    shell.knowledge.properties_folded.insert(id);
                }
                let open = &mut shell.previews.open[at];
                if let Some(tab) = body.tab() {
                    open.scroll = tab.editor.scroll.clone();
                }
                (open.body, (open.part, open.written)) = (Some(body), part);
                cx.notify();
                Some(())
            });
            if !matches!(read, Ok(Some(()))) {
                return;
            }
            cx.background_executor().timer(READ).await;
            let _ = shell.update(cx, |shell, cx| shell.show_preview(id, cx));
        })
        .detach();
    }

    /// A note that was just made, already being written.
    pub(super) fn preview_new_note(&mut self, path: PathBuf, text: String, at: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.open_preview(Hover { from: LinkFrom::Tabs, at, goal: Goal::File(path.clone(), None) }, None, cx);
        let Some(open) = self.previews.open.last_mut() else { return };
        let mut tab = TabItem::preview(open.id, path, &text);
        tab.view_mode = ViewMode::LivePreview;
        open.scroll = tab.editor.scroll.clone();
        (open.part, open.written) = (0..text.len(), text);
        open.body = Some(Body::Note(Box::new(tab), None));
        (open.editing, open.new) = (true, true);
        let id = open.id;
        let path = open.body.as_mut().and_then(Body::tab_mut).and_then(|tab| tab.file_path.clone());
        self.knowledge.properties_folded.insert(id);
        self.leave_other_fields(cx);
        if let Some(path) = path {
            self.start_name_edit(super::name_edit::NamePlace::Title(id), path, None, cx);
        }
    }

    pub(super) fn is_new_note(&self, id: usize) -> bool {
        self.previews.open.iter().any(|open| open.id == id && open.new)
    }

    pub(super) fn previews_follow(&mut self, from: &Path, to: &Path) {
        for open in &mut self.previews.open {
            let Some(tab) = open.body.as_mut().and_then(Body::tab_mut) else { continue };
            let Some(path) = tab.file_path.as_ref().and_then(|path| Some(match path.strip_prefix(from).ok()? {
                rest if rest.as_os_str().is_empty() => to.to_path_buf(),
                rest => to.join(rest),
            })) else { continue };
            tab.title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned().into();
            tab.file_path = Some(path.clone());
            if let Goal::File(goal, _) = &mut open.hover.goal {
                *goal = path;
            }
        }
    }

    fn show_preview(&mut self, id: usize, cx: &mut Context<Self>) {
        let open = &mut self.previews.open;
        let Some(new) = open.iter_mut().find(|open| open.id == id) else { return };
        new.stage = Stage::Shown;
        let parent = new.parent;
        let replaced: Vec<_> = open.iter().filter(|open| open.parent == parent && open.id != id && open.stage != Stage::Waiting && !open.editing).map(|open| open.id).collect();
        replaced.into_iter().for_each(|id| self.drop_preview(id));
        cx.notify();
    }

    /// Closes one and those opened from it.
    fn drop_preview(&mut self, id: usize) {
        self.save_preview(id);
        let Some(at) = self.previews.open.iter().position(|open| open.id == id) else { return };
        if self.previews.open.remove(at).body.is_some() {
            self.previews.unfolded = !self.knowledge.properties_folded.remove(&id);
        }
        let inside: Vec<_> = self.previews.open.iter().filter(|open| open.parent == Some(id)).map(|open| open.id).collect();
        inside.into_iter().for_each(|id| self.drop_preview(id));
    }

    /// The one on top at a point.
    fn preview_at(&self, position: Point<Pixels>) -> Option<usize> {
        let shown = |open: &&Preview| open.stage != Stage::Waiting && open.area.get().contains(&position);
        self.previews.open.iter().rev().find(shown).map(|open| open.id)
    }

    /// Keeps what the pointer is on and lets go of the rest.
    pub(super) fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.previews.tip.as_ref().is_some_and(|tip| !tip.at.contains(&position)) {
            self.hide_link_tip(cx);
        }
        if self.previews.open.is_empty() && self.previews.pending.is_none() {
            return;
        }
        let panel = self.preview_at(position);
        let on = |hover: &Hover, parent: Option<usize>, on_node: bool| {
            parent == panel && if hover.from == LinkFrom::Graph { on_node } else { hover.at.contains(&position) }
        };
        let previews = &mut self.previews;
        if let Some((hover, parent, moved)) = &mut previews.pending {
            *moved = Instant::now();
            if !on(hover, *parent, previews.on_node) {
                previews.pending = None;
            }
        }
        for open in &mut previews.open {
            open.over = panel == Some(open.id) || on(&open.hover, open.parent, previews.on_node);
        }
        self.settle_previews(cx);
    }

    fn settle_previews(&mut self, cx: &mut Context<Self>) {
        let on_node = self.previews.on_node;
        for open in &mut self.previews.open {
            if open.hover.from == LinkFrom::Graph && !on_node && open.stage == Stage::Waiting {
                open.over = false;
            }
        }
        let ids: Vec<_> = self.previews.open.iter().map(|open| open.id).collect();
        for id in ids {
            let stays = stays(&self.previews.open, id);
            let Some(open) = self.previews.open.iter_mut().find(|open| open.id == id) else { continue };
            match (open.stage, stays) {
                (Stage::Waiting, false) => self.drop_preview(id),
                (Stage::Leaving, true) => open.stage = Stage::Shown,
                (Stage::Shown, false) => {
                    open.stage = Stage::Leaving;
                    open.turn += 1;
                    let turn = open.turn;
                    cx.spawn(async move |shell, cx| {
                        cx.background_executor().timer(WAIT).await;
                        let _ = shell.update(cx, |shell, cx| {
                            if shell.previews.open.iter().any(|open| open.id == id && open.stage == Stage::Leaving && open.turn == turn) {
                                shell.drop_preview(id);
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                }
                _ => {}
            }
        }
    }

    /// What it shows, and the bytes of the note it is.
    fn preview_body(&self, id: usize, goal: &Goal) -> (Body, (Range<usize>, String)) {
        // Nothing to write to.
        let nowhere = (usize::MAX..usize::MAX, String::new());
        let index = &self.knowledge.index;
        if let Goal::Link(Some(source), target) = goal
            && let Some(name) = footnote_name(target)
        {
            let text = self.note_source(Some(source)).unwrap_or_default().replace("\r\n", "\n");
            let found = rustdian_core::knowledge::footnotes(&text).into_iter().find(|note| note.id == name.to_lowercase());
            return match found {
                Some(note) => {
                    let part = (note.body.clone(), text[note.body.clone()].to_owned());
                    (Body::Footnote(Box::new(TabItem::preview(id, source.clone(), &note.text)), note), part)
                }
                None => (Body::NoFootnote(name.to_owned()), nowhere),
            };
        }
        let (path, line, part) = match goal {
            Goal::File(path, line) => (path.clone(), *line, None),
            Goal::Link(source, target) => {
                let found = match source {
                    Some(source) => index.resolve_from(source, target),
                    None => index.resolve(target),
                };
                let Some(found) = found else { return (Body::Missing(target.clone()), nowhere) };
                (found.path.clone(), None, target.split_once('#').map(|(_, part)| part))
            }
        };
        let name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if is_image_file(&path) {
            return (Body::Image(path), nowhere);
        }
        if !is_markdown_file(&path) {
            return (Body::File(name(&path)), nowhere);
        }
        let whole = self.layout.tabs().into_iter().find(|tab| tab.file_path.as_deref() == Some(&path)).map(|tab| tab.editor.doc.text());
        let whole = whole.unwrap_or_else(|| index.note_text(&path).unwrap_or_default().replace("\r\n", "\n"));
        let mut title = None;
        let mut range = 0..whole.len();
        if let Some(part) = part {
            let Some(found) = super::knowledge_ui::part_of_note(&whole, part) else {
                let lost = format!("##### Imposible encontrar “{part}” en {}", path.file_stem().unwrap_or_default().to_string_lossy());
                return (Body::Note(Box::new(TabItem::preview(id, path, &lost)), None), nowhere);
            };
            range = found;
            if !part.starts_with('^') {
                let heading = whole[range.clone()].lines().next().unwrap_or_default();
                title = Some(Box::new(MarkdownEditorState::new(heading)));
                range.start = (range.start + heading.len() + 1).min(range.end);
            }
        }
        let tab = TabItem::preview(id, path, &whole[range.clone()]);
        if let Some(line) = line {
            tab.editor.seek_line_in_middle(line);
        }
        let written = whole[range.clone()].to_owned();
        (Body::Note(Box::new(tab), title), (range, written))
    }

    /// The preview that takes the keys.
    fn edited_preview(&mut self) -> Option<(usize, &mut TabItem)> {
        let open = self.previews.open.iter_mut().rev().find(|open| open.editing)?;
        Some((open.id, open.body.as_mut()?.tab_mut()?))
    }

    pub(super) fn preview_note(&self, id: usize) -> Option<&TabItem> {
        self.previews.open.iter().filter_map(|open| open.body.as_ref()?.tab()).find(|tab| tab.id == id)
    }

    pub(super) fn write_preview_header(&mut self, note: usize, header: &str, old: usize, cx: &mut Context<Self>) -> bool {
        let mut open = self.previews.open.iter_mut().filter_map(|open| Some((open.id, open.body.as_mut()?.tab_mut()?)));
        let Some((id, tab)) = open.find(|(_, tab)| tab.id == note) else { return false };
        tab.editor.doc.replace_bytes(0..old, header);
        self.preview_edited(id, cx);
        true
    }

    pub(super) fn editing_preview(&self) -> bool {
        !self.editing_property() && self.previews.open.iter().any(|open| open.editing)
    }

    fn edit_preview(&mut self, id: usize, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.previews.open.iter_mut().find(|open| open.id == id && !open.editing && open.part.end != usize::MAX) else { return };
        let Some(tab) = open.body.as_mut().and_then(Body::tab_mut) else { return };
        tab.view_mode = ViewMode::LivePreview;
        open.editing = true;
        window.focus(&self.focus_handle);
        self.leave_other_fields(cx);
        self.hide_link_tip(cx);
        // The caret goes where it was pressed once the text can be found.
        let (event, entity) = (event.clone(), cx.entity());
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |_, cx| {
                entity.update(cx, |shell, cx| {
                    shell.press_preview(id, &event, cx);
                    shell.drop_in_preview(event.position, event.modifiers, cx);
                });
            });
        });
        cx.notify();
    }

    fn press_preview(&mut self, id: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let click = self.preview_tab(id).and_then(|tab| tab.editor.handle_mouse_down(event));
        if let Some(click) = click {
            self.preview_clicked(id, click, LinkPlace::of(event.modifiers), cx);
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Whether the pointer was selecting text of a preview.
    pub(super) fn drag_in_preview(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let moved = self.edited_preview().is_some_and(|(_, tab)| tab.editor.handle_mouse_move(event));
        if moved {
            cx.notify();
        }
        moved
    }

    pub(super) fn drop_in_preview(&mut self, position: Point<Pixels>, keys: gpui::Modifiers, cx: &mut Context<Self>) {
        let click = self.edited_preview().and_then(|(id, tab)| Some((id, tab.editor.handle_mouse_up(position, keys.secondary())?)));
        if let Some((id, click)) = click {
            self.preview_clicked(id, click, LinkPlace::of(keys), cx);
        }
    }

    pub(super) fn handle_preview_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let command = self.editor_command(&event.keystroke);
        let global = event.keystroke.modifiers.secondary() || event.keystroke.modifiers.alt;
        if self.editing_property() {
            return false;
        }
        let Some((id, tab)) = self.edited_preview() else { return false };
        if event.keystroke.key == "escape" {
            self.drop_preview(id);
            cx.notify();
            return true;
        }
        let start = first_row(tab);
        let action = match command {
            Some(CommandId::Edit(command)) if tab.editor.run(command, start, true) => EditorKeyAction::TextChanged,
            Some(CommandId::Edit(_)) => EditorKeyAction::CursorMoved,
            Some(_) => return false,
            None => handle_editor_key_down(&mut tab.editor, event, cx, start, false, true),
        };
        match action {
            EditorKeyAction::TextChanged => self.preview_edited(id, cx),
            EditorKeyAction::Ignored => return !global,
            _ => {}
        }
        self.reset_caret_blink(cx);
        cx.notify();
        true
    }

    /// Takes what was written to the tab with the note, or to its file in a moment.
    fn preview_edited(&mut self, id: usize, cx: &mut Context<Self>) {
        let indent = self.note_indent();
        let Some(open) = self.previews.open.iter_mut().find(|open| open.id == id) else { return };
        let Some(tab) = open.body.as_mut().and_then(Body::tab_mut) else { return };
        tab.editor.ensure_syntax_up_to_date();
        let Some(path) = tab.file_path.clone() else { return };
        let Some(other) = self.layout.find_tab_by_path_mut(&path) else {
            open.unsaved = true;
            open.turn += 1;
            let turn = open.turn;
            cx.spawn(async move |shell, cx| {
                cx.background_executor().timer(Duration::from_millis(AUTOSAVE_DEBOUNCE_MS)).await;
                let _ = shell.update(cx, |shell, _| {
                    if shell.previews.open.iter().any(|open| open.id == id && open.turn == turn) {
                        shell.save_preview(id);
                    }
                });
            })
            .detach();
            return cx.notify();
        };
        let whole = other.editor.doc.text();
        let Some(range) = locate(&whole, &open.part, &open.written) else {
            self.explorer.status_notice = Some(CHANGED.into());
            return cx.notify();
        };
        let text = open.body.as_ref().map_or(String::new(), |body| body.written(&whole, &range, indent));
        other.editor.doc.replace_bytes(range.clone(), &text);
        (open.part, open.written) = (range.start..range.start + text.len(), text);
        let id = other.id;
        self.note_edited(id, cx);
    }

    fn save_preview(&mut self, id: usize) {
        let indent = self.note_indent();
        let Some(open) = self.previews.open.iter_mut().find(|open| open.id == id && open.unsaved) else { return };
        let Some(body) = &open.body else { return };
        let Some(path) = body.tab().and_then(|tab| tab.file_path.as_ref()) else { return };
        let written = std::fs::read_to_string(path).map(|whole| whole.replace("\r\n", "\n")).and_then(|whole| {
            let range = locate(&whole, &open.part, &open.written).ok_or_else(|| std::io::Error::other(CHANGED))?;
            let text = body.written(&whole, &range, indent);
            std::fs::write(path, format!("{}{text}{}", &whole[..range.start], &whole[range.end..]))?;
            Ok((range.start..range.start + text.len(), text))
        });
        match written {
            Ok((part, text)) => (open.part, open.written, open.unsaved) = (part, text, false),
            Err(error) => self.explorer.status_notice = Some(format!("No se pudo guardar {}: {error}", path.display())),
        }
    }

    fn preview_tab(&mut self, id: usize) -> Option<&mut TabItem> {
        self.previews.open.iter_mut().find(|open| open.id == id)?.body.as_mut()?.tab_mut()
    }

    fn preview_clicked(&mut self, id: usize, click: EditorClick, place: LinkPlace, cx: &mut Context<Self>) {
        let Some(tab) = self.preview_tab(id) else { return };
        match click {
            EditorClick::Link(target @ (LinkTarget::Footnote(_) | LinkTarget::FootnoteUse(..))) => tab.editor.seek_footnote(&target),
            EditorClick::Link(target) => {
                let source = tab.file_path.clone();
                self.close_previews();
                self.follow_to(source.as_deref(), &target, place, cx);
            }
            EditorClick::Fold(line) => tab.editor.toggle_fold(line),
            EditorClick::Copy(line) => {
                if let Some(code) = tab.editor.code_at(line) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
                }
            }
            EditorClick::Task(line) => {
                if tab.editor.doc.toggle_task_checkbox_on_line(line) {
                    self.preview_edited(id, cx);
                }
            }
            EditorClick::AddRow(line) | EditorClick::AddColumn(line) => {
                if tab.editor.grow_table(line, matches!(click, EditorClick::AddColumn(_))) {
                    self.preview_edited(id, cx);
                }
            }
            EditorClick::Changed => self.preview_edited(id, cx),
            // shortcut: the images of a preview do not open the viewer, its lines are not in any tab.
            EditorClick::Handle(_) | EditorClick::Image(..) => {}
        }
        cx.notify();
    }

    /// Writes the start of a footnote that is used and missing.
    fn create_footnote(&mut self, id: usize, name: &str, cx: &mut Context<Self>) {
        let open = self.previews.open.iter().find(|open| open.id == id);
        let source = open.and_then(|open| match &open.hover.goal {
            Goal::Link(source, _) => source.clone(),
            Goal::File(..) => None,
        });
        self.close_previews();
        let Some(tab) = source.and_then(|source| self.layout.find_tab_by_path_mut(&source)) else { return };
        let text = tab.editor.doc.text();
        let ends = text.len() - text.trim_end_matches('\n').len();
        let caret = tab.editor.doc.head();
        tab.editor.doc.single();
        tab.editor.doc.set_cursor_char(text.chars().count(), false);
        tab.editor.doc.insert_text(&format!("{}[^{name}]: \n", "\n".repeat(2 - ends.min(2))));
        tab.editor.doc.set_cursor_char(caret, false);
        let id = tab.id;
        self.note_edited(id, cx);
    }

    /// The button in the corner, or a press on a note that is not there.
    fn open_previewed(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(open) = self.previews.open.iter().find(|open| open.id == id) else { return };
        let goal = open.hover.goal.clone();
        self.close_previews();
        match goal {
            Goal::File(path, line) if is_markdown_file(&path) => self.open_knowledge_note(path, line, false, cx),
            Goal::File(path, _) => self.explorer_open_file(path, false, cx),
            Goal::Link(source, target) => self.follow_link(source.as_deref(), &LinkTarget::Note(target), cx),
        }
    }

    pub(super) fn render_previews(&self, window: &Window, theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = window.viewport_size();
        self.previews.open.iter().filter_map(|open| Some(self.render_preview(open, open.body.as_ref()?, view, theme, cx))).collect()
    }

    fn render_preview(&self, open: &Preview, body: &Body, view: Size<Pixels>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (id, colors) = (open.id, &theme.colors);
        let shown = open.stage != Stage::Waiting;
        let (origin, limit) = if shown { place(open.hover.at, open.natural.get(), view) } else { (open.hover.at.origin, None) };
        // The border is outside of these.
        let room = limit.map(|limit| limit - px(2.));
        let notice = || {
            div().w(WIDTH).flex().items_center().justify_center().text_center().rounded(px(7.)).bg(colors.code_background).text_color(colors.text_muted)
        };
        let content = match body {
            Body::Note(tab, title) => self.render_previewed_note(tab, title.as_deref(), (open.editing, open.new), &open.scroll, room, theme, cx),
            Body::Image(path) => {
                use gpui::StyledImage;
                let image = gpui::img(path.clone()).max_w(WIDTH).object_fit(gpui::ObjectFit::ScaleDown).rounded(px(7.));
                image.when_some(room, |image, room| image.max_h(room)).into_any_element()
            }
            Body::File(name) => notice()
                .gap(px(8.))
                .p(px(8.))
                .text_size(px(13.125))
                .line_height(px(17.0625))
                .child(obsidian_icon(ObsidianIcon::File, px(16.), colors.text_muted).flex_none())
                .child(name.clone())
                .into_any_element(),
            Body::Footnote(tab, _) => {
                let mut small = theme.clone();
                small.typography.text_size = super::knowledge_ui::footnotes_panel::FOOTNOTE_SIZE;
                let margin = px(16.);
                self.render_previewed_blocks(tab, open.editing, &small, cx)
                    .w(WIDTH)
                    .max_h(room.map_or(HEIGHT, |room| room.min(HEIGHT)))
                    .pl(margin)
                    .pr(if open.editing { margin } else { margin + px(12.) })
                    .pt(px(11.4))
                    .pb(px(12.6))
                    .scrollable(&open.scroll, theme)
                    .into_any_element()
            }
            Body::NoFootnote(name) => {
                let made = name.clone();
                notice()
                    .id(("preview-missing", id))
                    .py(px(12.))
                    .pl(px(16.))
                    .pr(px(28.))
                    .bg(colors.background_secondary_alt)
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .cursor_pointer()
                    .child(div().w_full().child(format!("La nota al pie [^{name}] no se encontró. Haga clic para crearla.")))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.create_footnote(id, &made, cx)))
                    .into_any_element()
            }
            Body::Missing(target) => notice()
                .id(("preview-missing", id))
                .p(px(20.))
                .text_size(px(16.))
                .line_height(px(20.8))
                .cursor_pointer()
                .child(div().w_full().child(format!("\"{target}\" no se ha creado todavía. Haga clic para crearla.")))
                .on_click(cx.listener(move |shell, _, _, cx| shell.open_previewed(id, cx)))
                .into_any_element(),
        };
        let (area, natural) = (open.area.clone(), open.natural.clone());
        let measure = canvas(
            move |bounds, window, _| {
                let bounds = bounds.dilate(px(1.));
                area.set(bounds);
                if limit.is_none() && natural.replace(bounds.size) != bounds.size {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        );
        let hover = colors.background_modifier_hover;
        let panel = div()
            .id(("page-preview", id))
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .border_1()
            .border_color(if open.editing && !open.new { colors.background_modifier_border_focus } else { colors.background_modifier_border })
            .rounded(theme.radius.m)
            .when(open.editing && !open.new, |el| el.child(ring(px(3.), theme.radius.m, colors.background_modifier_border_focus)))
            .when(open.editing, |el| {
                el.on_mouse_down_out(cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    if shell.preview_at(event.position).is_none() {
                        shell.close_previews();
                        cx.notify();
                    }
                }))
            })
            .bg(colors.background_primary)
            .shadow(theme.shadow_s())
            .child(measure.absolute().inset_0())
            .child(content)
            .when(matches!(body, Body::Note(..) | Body::Footnote(..) | Body::NoFootnote(_)), |el| {
                el.child(
                    div()
                        .id(("preview-open", id))
                        .absolute()
                        .top(px(4.))
                        .right(px(4.))
                        .p(px(4.))
                        .rounded(theme.radius.s)
                        .cursor_pointer()
                        .hover(move |el| el.bg(hover))
                        .child(obsidian_icon(ObsidianIcon::MaximizeTwo, px(16.), colors.text_muted))
                        .on_click(cx.listener(move |shell, _, _, cx| shell.open_previewed(id, cx))),
                )
            });
        if !shown {
            return deferred(panel.invisible()).with_priority(1).into_any_element();
        }
        let panel = panel
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                shell.edit_preview(id, event, window, cx);
            }))
            .on_mouse_move(cx.listener(move |shell, event: &MouseMoveEvent, _, cx| {
                if shell.drag_in_preview(event, cx) {
                    return;
                }
                if let Some(tab) = shell.preview_tab(id) {
                    let from = if tab.view_mode == ViewMode::Reading { LinkFrom::Reading } else { LinkFrom::Editor };
                    let (link, source) = (tab.editor.link_under(event.position), tab.file_path.clone());
                    let tip = tab.editor.link_tip(event.position).filter(|_| from == LinkFrom::Reading);
                    shell.tip_hovered(link.as_ref(), tip, from, event, cx);
                    shell.text_hovered(link, from, source, event, cx);
                }
                shell.pointer_moved(event.position, cx);
            }))
            // `--anim-motion-swing`
            .with_animation(("preview-fade", id), Animation::new(FADE).with_easing(|t| 1. - (1. - t).powi(3)), |el, t| el.opacity(t));
        deferred(panel).with_priority(1).into_any_element()
    }

    /// The text of a footnote, without the space under its last block.
    fn render_previewed_blocks(&self, tab: &TabItem, editing: bool, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let id = tab.id;
        let shell = cx.entity();
        let holder = shell.clone();
        let source = tab.file_path.as_deref();
        let note = NoteContext {
            theme,
            is_known: &|target| self.link_exists(source, target),
            embed: &|target| self.embed((&holder, id), source, target),
            on_click: Rc::new(move |click, window, cx| shell.update(cx, |shell, cx| shell.preview_clicked(id, click, LinkPlace::of(window.modifiers()), cx))),
        };
        let blocks = if editing {
            vec![self.preview_editor(tab, 0, &note, cx)]
        } else {
            let mut blocks = rustdian_editor::render_reading_content(&tab.editor, 0, &note);
            blocks.remove(blocks.len() - 2);
            blocks
        };
        div().id(("previewed-note", id)).font_family(theme.typography.font_text.clone()).children(blocks)
    }

    fn preview_editor(&self, tab: &TabItem, first_line: usize, note: &NoteContext, cx: &mut Context<Self>) -> AnyElement {
        let id = tab.id;
        let view = EditorView { focused: true, caret_visible: self.caret_visible, live: true, first_line, menu: false, top_fraction: px(0.), line_numbers: false, note };
        render_editor_lines(id, &tab.editor, &view, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            shell.press_preview(id, event, cx);
        }))
    }

    fn render_previewed_note(&self, tab: &TabItem, title: Option<&MarkdownEditorState>, (editing, new): (bool, bool), scroll: &ScrollHandle, room: Option<Pixels>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let id = tab.id;
        let shell = cx.entity();
        let holder = shell.clone();
        let source = tab.file_path.as_deref();
        let note = NoteContext {
            theme,
            is_known: &|target| self.link_exists(source, target),
            embed: &|target| self.embed((&holder, id), source, target),
            on_click: Rc::new(move |click, window, cx| shell.update(cx, |shell, cx| shell.preview_clicked(id, click, LinkPlace::of(window.modifiers()), cx))),
        };
        let first = first_row(tab);
        let blocks = if editing {
            vec![self.preview_editor(tab, first, &note, cx)]
        } else {
            rustdian_editor::render_reading_content(&tab.editor, first, &note)
        };
        // It has 8 px under it and not the 16 of a block.
        let title = title.map(|title| {
            let mut blocks = rustdian_editor::render_reading_content(title, 0, &note);
            blocks.remove(blocks.len() - 2);
            div().w_full().flex_shrink_0().mb(px(8.)).children(blocks)
        });
        tab.editor.find().scroll = Some(scroll.clone());
        let margin = theme.spacing.size_4_8;
        div()
            .id(("previewed-note", id))
            .flex()
            .flex_col()
            .w(WIDTH)
            .max_h(room.map_or(HEIGHT, |room| room.min(HEIGHT)))
            .p(margin)
            // The space under the last block is part of the note.
            .pb(margin - if editing { px(0.) } else { px(16.) })
            .font_family(theme.typography.font_text.clone())
            .when(new, |el| el.min_h(px(215.)).child(self.note_title(tab, theme, cx)))
            .children(self.render_properties(tab, false, WIDTH - margin * 2., theme, cx))
            .children(title)
            .child(div().w_full().flex_shrink_0().pt(px(0.1)).children(blocks))
            .scrollable(scroll, theme)
            .into_any_element()
    }
}

pub(super) const CHANGED: &str = "la nota cambió en otro lado mientras se escribía en la vista previa";

/// The first row after the properties.
pub(super) fn first_row(tab: &TabItem) -> usize {
    let head = tab.editor.frontmatter.as_ref().map(|frontmatter| frontmatter.span.end).or(tab.editor.bad_header.filter(|_| tab.view_mode == ViewMode::Reading)).unwrap_or(0);
    tab.editor.doc.text()[..head].matches('\n').count()
}

/// Where a part of a note is now: at its place, or at the only other one with its text.
pub(super) fn locate(whole: &str, part: &Range<usize>, written: &str) -> Option<Range<usize>> {
    if whole.get(part.clone()) == Some(written) {
        return Some(part.clone());
    }
    let mut found = whole.match_indices(written).map(|(at, _)| at..at + written.len());
    let first = found.next().filter(|_| !written.trim().is_empty())?;
    found.next().is_none().then_some(first)
}

/// What follows a part starts on a line of its own.
fn joined(mut text: String, after: &str) -> String {
    if !(after.is_empty() || after.starts_with('\n') || text.is_empty() || text.ends_with('\n')) {
        text.push('\n');
    }
    text
}

/// The name in a link to a footnote: `#[^name]`.
fn footnote_name(target: &str) -> Option<&str> {
    target.strip_prefix("#[^")?.strip_suffix(']')
}

/// Whether the pointer is on it or on something opened from it.
fn stays(open: &[Preview], id: usize) -> bool {
    open.iter().any(|one| one.id == id && one.over) || open.iter().any(|one| one.parent == Some(id) && stays(open, one.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_found_after_the_note_changes() {
        assert_eq!(locate("a\nb\nc", &(2..3), "b"), Some(2..3));
        assert_eq!(locate("x\na\nb\nc", &(2..3), "b"), Some(4..5));
        assert_eq!(locate("b\na\nb", &(2..3), "b"), None);
        assert_eq!(locate("a\nz\nc", &(2..3), "b"), None);
        assert_eq!(joined("x".into(), "# b"), "x\n");
        assert_eq!(joined("x".into(), "\nb"), "x");
    }

    /// Measured in the original with a window of 1360×860.
    #[test]
    fn a_preview_goes_where_it_fits() {
        let view = size(px(1360.), px(860.));
        let at = |x: f32, y: f32| Bounds { origin: point(px(x), px(y)), size: size(px(40.), px(20.)) };
        let tall = size(px(452.), px(402.));
        assert_eq!(place(at(450., 300.), tall, view), (point(px(450.), px(330.)), None));
        assert_eq!(place(at(450., 700.), tall, view), (point(px(450.), px(288.)), None));
        assert_eq!(place(at(450., 430.), tall, view), (point(px(450.), px(18.)), None));
        assert_eq!(place(at(1200., 300.), tall, view).0.x, px(898.));
        // Neither side has room in a low window.
        let low = size(px(1360.), px(500.));
        assert_eq!(place(at(450., 300.), tall, low), (point(px(450.), px(10.)), Some(px(280.))));
        assert_eq!(place(at(450., 100.), tall, low), (point(px(450.), px(130.)), Some(px(360.))));
    }
}
