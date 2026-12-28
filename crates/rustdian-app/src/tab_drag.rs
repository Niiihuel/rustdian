//! Moving tabs between panes, and where they would land (Fase 1 spec, §12).

use std::cell::RefCell;

use gpui::{Animation, AnimationExt, AppContext, DragMoveEvent, ease_in_out};

use super::*;
use crate::file_drag::{DropPlace, FileDrag, ghost_box};
use crate::workspace_state::Side;

const SLIDE: Duration = Duration::from_millis(100);

/// The tab with this number is on the move.
pub(super) struct TabDrag(pub usize);

#[derive(Default)]
pub(super) struct TabDrop {
    /// The last one that was dragged.
    pub dragged: Option<usize>,
    /// How wide each pane was drawn.
    pub widths: Rc<RefCell<HashMap<usize, Pixels>>>,
    /// Where each tab was drawn.
    pub headers: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
    shown: Option<Landing>,
}

#[derive(Clone, Copy)]
struct Landing {
    group: usize,
    side: Side,
    area: Bounds<Pixels>,
    /// The one marked before, which slides to this one.
    before: Option<(usize, Side, Bounds<Pixels>)>,
    turn: usize,
}

struct Ghost {
    /// Where the pointer took the tab.
    offset: Point<Pixels>,
    label: SharedString,
    icon: ObsidianIcon,
}

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = obsidian_icon(self.icon, px(16.), gpui::white());
        let label = ghost_box(cx).left(self.offset.x).top(self.offset.y).line_height(px(19.5));
        div().child(label.flex().items_center().gap(px(6.)).child(icon).child(self.label.clone()))
    }
}

/// The edge of the pane that is split at a point, or `None` to join its tabs. The panes of a sidebar are only split above and below.
fn edge_at(at: Point<Pixels>, pane: Bounds<Pixels>, header: Pixels, stacked: bool, docked: bool) -> Option<Side> {
    const NEAR: f32 = 0.33;
    let from = |a: Pixels, b: Pixels, whole: Pixels| (a - b).abs() / whole;
    let in_header = at.y < pane.top() + header;
    let (mut best, mut edge) = (1., None);
    let top = from(at.y, pane.top(), pane.size.height);
    if top < NEAR && !(stacked && !in_header) {
        best = if in_header && !stacked { 0. } else { top };
        edge = (at.y - pane.top() <= header / 3.).then_some(Side::Top);
    }
    let sides = !docked && (!stacked || in_header);
    for (distance, side, allowed) in [
        (from(at.x, pane.left(), pane.size.width), Side::Left, sides),
        (from(at.x, pane.right(), pane.size.width), Side::Right, sides),
        (from(at.y, pane.bottom(), pane.size.height), Side::Bottom, true),
    ] {
        if allowed && distance < NEAR && distance < best {
            (best, edge) = (distance, Some(side));
        }
    }
    edge
}

/// The part of the pane that the new one takes.
fn zone(pane: Bounds<Pixels>, side: Side) -> Bounds<Pixels> {
    let part = |whole: Pixels| (whole / 3.).max(px(40.));
    let (wide, tall) = (part(pane.size.width), part(pane.size.height));
    match side {
        Side::Between(_) => pane,
        Side::Left => Bounds::new(pane.origin, gpui::size(wide, pane.size.height)),
        Side::Right => Bounds::new(gpui::point(pane.right() - wide, pane.top()), gpui::size(wide, pane.size.height)),
        Side::Top => Bounds::new(pane.origin, gpui::size(pane.size.width, tall)),
        Side::Bottom => Bounds::new(gpui::point(pane.left(), pane.bottom() - tall), gpui::size(pane.size.width, tall)),
    }
}

/// How much of the pane is left free at the left, right, top and bottom.
fn room(side: Side, area: Bounds<Pixels>) -> [Pixels; 4] {
    let (wide, tall, none) = (area.size.width, area.size.height, px(0.));
    match side {
        Side::Between(_) => [none; 4],
        Side::Left => [wide, none, none, none],
        Side::Right => [none, wide, none, none],
        Side::Top => [none, none, tall, none],
        Side::Bottom => [none, none, none, tall],
    }
}

/// The place among the tabs drawn at `tabs` (their positions in the pane), the mark for it, and the tab whose middle is under the pointer.
fn between(x: Pixels, tabs: &[(usize, Bounds<Pixels>)]) -> Option<(usize, Bounds<Pixels>, Option<usize>)> {
    let last = tabs.len().checked_sub(1)?;
    let (index, tab) = *tabs.iter().enumerate().find(|(at, (_, tab))| *at == last || x <= tab.right()).map(|(_, tab)| tab)?;
    let middle = tab.center().x;
    let after = x > middle;
    let edge = if after { tab.right() } else { tab.left() };
    let mark = Bounds::new(gpui::point(edge - px(5.), tab.top()), gpui::size(px(10.), tab.size.height));
    let over = (x - middle).abs() / tab.size.width < 0.25;
    Some((index + usize::from(after), mark, over.then_some(index)))
}

impl AppShell {
    fn drawn_tabs(&self, group: &PaneGroup) -> Vec<(usize, Bounds<Pixels>)> {
        let headers = self.tab_drop.headers.borrow();
        group.tabs.iter().enumerate().filter_map(|(at, tab)| Some((at, *headers.get(&tab.id)?))).collect()
    }

    /// The tab whose view is at `x`: a stack shows several.
    fn tab_at<'a>(&self, group: &'a PaneGroup, x: Pixels) -> Option<&'a crate::workspace_state::TabItem> {
        let spines = if group.stacked { self.drawn_tabs(group) } else { Vec::new() };
        let under = spines.iter().rfind(|(_, spine)| spine.left() <= x).and_then(|(at, _)| group.tabs.get(*at));
        under.or(group.active())
    }

    fn mark_landing(&mut self, landing: Option<(usize, Side, Bounds<Pixels>)>, cx: &mut Context<Self>) {
        let shown = self.tab_drop.shown;
        let now = shown.map(|shown| (shown.group, shown.side, shown.area));
        if now != landing {
            let turn = shown.map_or(0, |shown| shown.turn + 1);
            self.tab_drop.shown = landing.map(|(group, side, area)| Landing { group, side, area, before: now, turn });
            cx.notify();
        }
    }

    /// Lets a tab be dragged by its header.
    pub(super) fn draggable_tab(&self, header: gpui::Stateful<gpui::Div>, tab: &crate::workspace_state::TabItem, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let (id, label, icon, shell) = (tab.id, tab.title.clone(), tab.icon, cx.weak_entity());
        header.on_drag(TabDrag(id), move |_, offset, _, cx| {
            shell
                .update(cx, |shell, _| {
                    (shell.tab_drop.shown, shell.tab_drop.dragged) = (None, Some(id));
                    shell.explorer.drop_place = None;
                    shell.hovered_tab = None;
                })
                .ok();
            let label = label.clone();
            cx.new(|_| Ghost { offset, label, icon })
        })
    }

    /// The place of a pane, which makes room for what is dragged over it.
    pub(super) fn tab_landing(&self, group: &PaneGroup, header: Pixels, pane: AnyElement, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let id = group.id;
        let docked = self.layout.zone_of(id) != Some(crate::workspace_state::Zone::Center);
        let shown = self.tab_drop.shown.filter(|shown| shown.group == id && cx.has_active_drag());
        let (widths, shell) = (self.tab_drop.widths.clone(), cx.entity_id());
        let measure = canvas(
            move |bounds, window, _| {
                if widths.borrow_mut().insert(id, bounds.size.width) != Some(bounds.size.width) {
                    window.on_next_frame(move |_, cx| cx.notify(shell));
                }
            },
            |_, _, _, _| {},
        );
        let slot = div()
            .id(("pane-place", id))
            .relative()
            .size_full()
            .bg(if docked { theme.colors.background_secondary } else { theme.colors.background_primary })
            .child(measure.absolute().size_full())
            .on_drag_move(cx.listener(move |shell, event: &DragMoveEvent<TabDrag>, window, cx| {
                let (at, pane) = (event.event.position, event.bounds);
                let Some(group) = shell.layout.find_group(id).filter(|_| pane.contains(&at)) else { return };
                let landing = match edge_at(at, pane, header, group.stacked, docked) {
                    _ if group.tabs.is_empty() => {
                        let whole = gpui::size(pane.size.width, window.viewport_size().height);
                        Some((id, Side::Between(0), Bounds::new(pane.origin, whole)))
                    }
                    Some(side) => Some((id, side, zone(pane, side))),
                    None => between(at.x, &shell.drawn_tabs(group)).map(|(index, mark, _)| (id, Side::Between(index), mark)),
                };
                shell.mark_landing(landing, cx);
            }))
            .on_drop(cx.listener(|shell, drag: &TabDrag, _, cx| {
                let Some(shown) = shell.tab_drop.shown.take() else { return };
                shell.finish_property_edit(cx);
                shell.change_layout(cx, |layout| layout.move_tab(drag.0, shown.group, shown.side));
                shell.take_focus = true;
                cx.notify();
            }))
            .on_drag_move(cx.listener(move |shell, event: &DragMoveEvent<FileDrag>, _, cx| shell.file_over_pane(id, header, event, cx)))
            .on_drop(cx.listener(|shell, _: &FileDrag, window, cx| shell.drop_files(window, cx)));
        let Some(shown) = shown else { return slot.child(pane).into_any_element() };
        let padded = |el: gpui::Stateful<gpui::Div>, [left, right, top, bottom]: [Pixels; 4]| el.pl(left).pr(right).pt(top).pb(bottom);
        let to = room(shown.side, shown.area);
        // Only a pane that was already making room slides.
        let from = shown.before.filter(|(group, side, _)| *group == id && !matches!(side, Side::Between(_)));
        match from {
            Some((_, side, area)) if !matches!(shown.side, Side::Between(_)) => {
                let from = room(side, area);
                slot.child(pane)
                    .with_animation(("pane-room", shown.turn), Animation::new(SLIDE).with_easing(ease_in_out), move |el, t| {
                        padded(el, std::array::from_fn(|at| from[at] + (to[at] - from[at]) * t))
                    })
                    .into_any_element()
            }
            _ => padded(slot, to).child(pane).into_any_element(),
        }
    }

    /// Clears the mark once the pointer leaves every pane.
    pub(super) fn landing_limits<E: InteractiveElement>(&self, window: E, theme: &AppTheme, cx: &mut Context<Self>) -> E {
        let ribbon = if self.config.settings.show_ribbon { theme.shell.ribbon_width } else { px(0.) };
        window.on_drag_move(cx.listener(move |shell, event: &DragMoveEvent<TabDrag>, _, cx| {
            if !event.bounds.contains(&event.event.position) || event.event.position.x < ribbon {
                shell.mark_landing(None, cx);
            }
        }))
    }

    pub(super) fn render_landing(&self, theme: &AppTheme, cx: &Context<Self>) -> Option<AnyElement> {
        let shown = self.tab_drop.shown.filter(|_| cx.has_active_drag())?;
        let placed = |area: Bounds<Pixels>| {
            div().absolute().left(area.left()).top(area.top()).w(area.size.width).h(area.size.height).p(px(3.))
        };
        let paint = div().size_full().rounded(theme.radius.m).bg(theme.colors.interactive_accent.opacity(0.5));
        let to = shown.area;
        Some(match shown.before {
            None => placed(to).child(paint).into_any_element(),
            Some((_, _, from)) => div()
                .absolute()
                .p(px(3.))
                .child(paint)
                .with_animation(("landing", shown.turn), Animation::new(SLIDE).with_easing(ease_in_out), move |el, t| {
                    let step = |from: Pixels, to: Pixels| from + (to - from) * t;
                    el.left(step(from.left(), to.left()))
                        .top(step(from.top(), to.top()))
                        .w(step(from.size.width, to.size.width))
                        .h(step(from.size.height, to.size.height))
                })
                .into_any_element(),
        })
    }

    // --- Files of the explorer

    /// A file dragged over a pane: its tabs, or a view that is not being edited.
    fn file_over_pane(&mut self, id: usize, header: Pixels, event: &DragMoveEvent<FileDrag>, cx: &mut Context<Self>) {
        let (at, pane) = (event.event.position, event.bounds);
        let on_tabs = matches!(self.explorer.drop_place, Some(DropPlace::Tab(_) | DropPlace::Strip(..) | DropPlace::Board(_)));
        let files = match &self.knowledge.carried {
            Some(carried) => carried.tabs(),
            None => self.explorer.dragged.iter().filter(|path| path.is_file()).count(),
        };
        let one = files == 1;
        let on_board = |group: &&PaneGroup| at.y >= pane.top() + header && self.tab_at(group, at.x).is_some_and(|tab| self.boards.contains_key(&tab.id));
        let group = self.layout.find_group(id).filter(|group| (files > 0 || on_board(group)) && pane.contains(&at));
        let (place, mark) = match group {
            None if self.explorer.over_pane == Some(id) => (None, None),
            None => return,
            Some(group) if at.y < pane.top() + header => {
                let Some((index, mark, over)) = between(at.x, &self.drawn_tabs(group)) else { return };
                match over.and_then(|over| group.tabs.get(over)).filter(|tab| one && !tab.pinned && !matches!(tab.kind, TabKind::Panel(_))) {
                    Some(tab) => (Some(DropPlace::Tab(tab.id)), None),
                    None => (Some(DropPlace::Strip(id, index)), Some((id, Side::Between(index), mark))),
                }
            }
            Some(group) => match self.tab_at(group, at.x) {
                // The note takes the link by itself.
                Some(tab) if tab.kind == TabKind::MarkdownFile && tab.view_mode == ViewMode::LivePreview => (None, None),
                Some(tab) if matches!(tab.kind, TabKind::Panel(_)) => (None, None),
                Some(tab) if self.boards.contains_key(&tab.id) => (Some(DropPlace::Board(tab.id)), None),
                tab => (tab.filter(|_| if self.knowledge.carried.is_some() { one } else { self.explorer.dragged.len() == 1 }).map(|tab| DropPlace::Tab(tab.id)), None),
            },
        };
        self.explorer.over_pane = group.map(|group| group.id);
        self.mark_landing(mark, cx);
        if place.is_some() || on_tabs {
            self.dragged_over(place, at, cx);
        }
    }

    /// `open` shows one of the things dropped, in a new tab or not.
    pub(super) fn drop_on_tabs<T>(&mut self, dropped: Vec<T>, place: DropPlace, cx: &mut Context<Self>, open: fn(&mut Self, T, bool, &mut Context<Self>)) {
        self.tab_drop.shown = None;
        match place {
            DropPlace::Tab(tab) => {
                self.layout.select_tab_by_id(tab);
                dropped.into_iter().for_each(|one| open(self, one, false, cx));
            }
            DropPlace::Strip(group, index) => {
                self.layout.focus_group(group);
                for (at, one) in dropped.into_iter().enumerate() {
                    open(self, one, true, cx);
                    if let Some(opened) = self.layout.active_tab().map(|tab| tab.id) {
                        self.layout.move_tab(opened, group, Side::Between(index + at));
                    }
                }
            }
            DropPlace::Folder(_) | DropPlace::Note(_) | DropPlace::Board(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(width), px(height)))
    }

    #[test]
    fn the_nearest_edge_is_split() {
        let pane = area(100., 0., 600., 800.);
        let edge = |x: f32, y: f32| edge_at(gpui::point(px(x), px(y)), pane, px(40.), false, false);
        assert_eq!([edge(110., 10.), edge(110., 20.), edge(400., 60.), edge(400., 400.)], [Some(Side::Top), None, None, None]);
        assert_eq!([edge(110., 60.), edge(680., 400.), edge(400., 700.), edge(120., 790.)], [
            Some(Side::Left), Some(Side::Right), Some(Side::Bottom), Some(Side::Bottom),
        ]);
        let stacked = |x: f32, y: f32| edge_at(gpui::point(px(x), px(y)), pane, px(40.), true, false);
        assert_eq!([stacked(110., 400.), stacked(110., 60.), stacked(400., 790.)], [None, None, Some(Side::Bottom)]);
        let docked = |x: f32, y: f32| edge_at(gpui::point(px(x), px(y)), pane, px(40.), false, true);
        assert_eq!([docked(110., 400.), docked(110., 10.), docked(110., 790.)], [None, Some(Side::Top), Some(Side::Bottom)]);
        assert_eq!(zone(pane, Side::Right), area(500., 0., 200., 800.));
    }

    #[test]
    fn a_tab_lands_on_the_side_of_the_pointer() {
        let tabs = [(0, area(0., 6., 200., 34.)), (1, area(200., 6., 200., 34.))];
        let place = |x: f32| between(px(x), &tabs).map(|(index, _, over)| (index, over));
        assert_eq!([place(10.), place(90.), place(130.), place(260.)], [Some((0, None)), Some((0, Some(0))), Some((1, Some(0))), Some((1, Some(1)))]);
        assert_eq!([place(390.), place(900.)], [Some((2, None)); 2]);
        assert_eq!(between(px(10.), &tabs).unwrap().1, area(-5., 6., 10., 34.));
    }
}
