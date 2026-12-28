//! Obsidian's scrollbars: a 7 px thumb in a 12 px gutter that is only there while content overflows.

use gpui::{
    App, Bounds, DispatchPhase, Div, Element, ElementId, Global, GlobalElementId, HitboxBehavior,
    InspectorElementId, InteractiveElement, IntoElement, LayoutId, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Position, ScrollHandle, Stateful,
    StatefulInteractiveElement, Style, Styled, Window, fill, point, px, size,
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

use crate::{AppTheme, wheel};

const GUTTER: Pixels = px(12.);
const MIN_THUMB: Pixels = px(45.);

pub trait Scrollable: Sized {
    /// Scrolls vertically with a visible bar. Call it after setting padding and adding children.
    fn scrollable(self, handle: &ScrollHandle, theme: &AppTheme) -> Self;

    /// The same, for an area whose padding always leaves room for the bar.
    fn scrollable_with_room(self, handle: &ScrollHandle, theme: &AppTheme) -> Self;

    /// Scrolls one way without showing a bar. Sideways it is a strip of tabs, that jumps with the wheel.
    fn scrollable_without_bar(self, handle: &ScrollHandle, across: bool, theme: &AppTheme) -> Self;
}

impl Scrollable for Stateful<Div> {
    fn scrollable(mut self, handle: &ScrollHandle, theme: &AppTheme) -> Self {
        if hidden(handle, false) > px(0.) {
            let right = &mut self.style().padding.right;
            let own = match right {
                Some(gpui::DefiniteLength::Absolute(gpui::AbsoluteLength::Pixels(own))) => *own,
                _ => px(0.),
            };
            *right = Some((own + GUTTER).into());
        }
        self.scrollable_with_room(handle, theme)
    }

    fn scrollable_with_room(mut self, handle: &ScrollHandle, theme: &AppTheme) -> Self {
        let id = self.interactivity().element_id.clone();
        // A touchpad moved sideways is not for it.
        self.style().restrict_scroll_to_axis = Some(true);
        self.overflow_y_scroll().track_scroll(handle).child(Scrollbar::new(id, handle, false, theme))
    }

    fn scrollable_without_bar(mut self, handle: &ScrollHandle, across: bool, theme: &AppTheme) -> Self {
        let id = self.interactivity().element_id.clone();
        let area = if across { self.overflow_x_scroll() } else { self.overflow_y_scroll() };
        area.track_scroll(handle).child(Scrollbar { bare: true, ..Scrollbar::new(id, handle, across, theme) })
    }
}

/// How much does not fit; less than a pixel is rounding, not something to scroll to.
fn hidden(handle: &ScrollHandle, across: bool) -> Pixels {
    let most = handle.max_offset();
    let hidden = if across { most.width } else { most.height };
    if hidden < px(1.) { px(0.) } else { hidden }
}

#[derive(Default)]
struct Handles(HashMap<ElementId, ScrollHandle>);

impl Global for Handles {}

/// The scroll position of an area that keeps it while hidden.
pub fn scroll_handle(area: impl Into<ElementId>, cx: &mut App) -> ScrollHandle {
    cx.default_global::<Handles>().0.entry(area.into()).or_default().clone()
}

pub struct Scrollbar {
    id: ElementId,
    handle: ScrollHandle,
    gutter: bool,
    /// At the bottom, to move sideways.
    across: bool,
    /// Next to what scrolls and not over it.
    beside: bool,
    /// Only for the wheel.
    bare: bool,
    colors: (gpui::Hsla, gpui::Hsla),
}

/// The bars at the right and at the bottom of what scrolls both ways, for the element that holds it.
/// That element leaves them their room.
pub fn bars_beside(id: impl Into<ElementId>, handle: &ScrollHandle, theme: &AppTheme) -> [Scrollbar; 2] {
    let id = id.into();
    [false, true].map(|across| Scrollbar { beside: true, ..Scrollbar::new(Some(id.clone()), handle, across, theme) })
}

impl Scrollbar {
    fn new(area: Option<ElementId>, handle: &ScrollHandle, across: bool, theme: &AppTheme) -> Self {
        Self {
            id: ElementId::NamedChild(Box::new(area.unwrap_or("scroll".into())), if across { "bar-across" } else { "bar" }.into()),
            handle: handle.clone(),
            gutter: hidden(handle, across) > px(0.),
            across,
            beside: false,
            bare: false,
            colors: (theme.colors.scrollbar_thumb, theme.colors.scrollbar_thumb_active),
        }
    }
}

/// Top and height of the thumb inside a track as tall as the view.
fn thumb(view: Pixels, hidden: Pixels, scrolled: Pixels) -> (Pixels, Pixels) {
    let height = (view * (view / (view + hidden))).max(MIN_THUMB).min(view);
    ((view - height) * (scrolled / hidden).clamp(0., 1.), height)
}

impl IntoElement for Scrollbar {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Scrollbar {
    type RequestLayoutState = ();
    /// Its track and where it is, and all that scrolls.
    type PrepaintState = Option<(gpui::Hitbox, Bounds<Pixels>, gpui::Hitbox)>;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
        // Without insets it stays inside the padding; at the corner it would count as content.
        let style = Style { position: Position::Absolute, ..Style::default() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        let hidden = hidden(&self.handle, self.across);
        if (hidden > px(0.)) != self.gutter {
            // The gutter was laid out for the previous content.
            window.on_next_frame(|window, _| window.refresh());
        }
        if hidden <= px(0.) {
            return None;
        }
        let view = self.handle.bounds();
        let inside = if self.beside { px(0.) } else { GUTTER };
        let track = if self.across {
            Bounds::new(point(view.left(), view.bottom() - inside), size(view.size.width, GUTTER))
        } else {
            Bounds::new(point(view.right() - inside, view.top()), size(GUTTER, view.size.height))
        };
        Some((window.insert_hitbox(track, HitboxBehavior::Normal), track, window.insert_hitbox(view, HitboxBehavior::Normal)))
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _: &mut App,
    ) {
        let (Some((hitbox, track, area)), Some(id)) = (prepaint.take(), id) else {
            return;
        };
        let turning = window.with_element_state(id, |state: Option<Rc<Cell<Option<wheel::Turning>>>>, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let scrolled = wheel::Scrolled { handle: self.handle.clone(), across: self.across };
        if self.bare && self.across {
            return wheel::listen_strip(scrolled, area, window);
        }
        wheel::listen(scrolled, area, turning, window);
        if self.bare {
            return;
        }
        // Where the thumb is held, while dragging, and whether it was painted as active.
        let state = window.with_element_state(id, |state: Option<Rc<Cell<(Option<Pixels>, bool)>>>, _| {
            let state = state.unwrap_or_default();
            (state.clone(), state)
        });
        let handle = self.handle.clone();
        let across = self.across;
        // The part of a place that goes along the bar.
        let along = move |at: Point<Pixels>| if across { at.x } else { at.y };
        let scroll_to = {
            let handle = handle.clone();
            move |to: Pixels| handle.set_offset(if across { point(to, handle.offset().y) } else { point(handle.offset().x, to) })
        };
        let view = if across { track.size.width } else { track.size.height };
        let hidden = hidden(&handle, across);
        let (start, length) = thumb(view, hidden, -along(handle.offset()));
        let area = if across {
            Bounds::new(point(track.left() + start, track.top()), size(length, GUTTER))
        } else {
            Bounds::new(point(track.left(), track.top() + start), size(GUTTER, length))
        };
        let covered = {
            let hitbox = hitbox.clone();
            move |window: &Window| !hitbox.is_hovered(window)
        };
        let over = move |position, window: &Window| hitbox.is_hovered(window) && area.contains(&position);
        let active = state.get().0.is_some() || over(window.mouse_position(), window);
        state.set((state.get().0, active));
        let shape = if across {
            Bounds::new(area.origin + point(px(3.), px(2.)), size(length - px(6.), px(7.)))
        } else {
            Bounds::new(area.origin + point(px(2.), px(3.)), size(px(7.), length - px(6.)))
        };
        let color = if active { self.colors.1 } else { self.colors.0 };
        window.paint_quad(fill(shape, color).corner_radii(px(3.5)));

        window.on_mouse_event({
            let (state, over, scroll_to) = (state.clone(), over.clone(), scroll_to.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !track.contains(&event.position) || covered(window) {
                    return;
                }
                if over(event.position, window) {
                    state.set((Some(along(event.position) - along(area.origin)), true));
                } else if window.mouse_position() == event.position {
                    // Beside the thumb: one page towards the pointer.
                    let page = if along(event.position) < along(area.origin) { view } else { -view };
                    scroll_to((along(handle.offset()) + page * 0.875).clamp(-hidden, px(0.)));
                }
                window.refresh();
                cx.stop_propagation();
            }
        });
        window.on_mouse_event({
            let state = state.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let (held, active) = state.get();
                if let Some(held) = held {
                    let free = (view - length).max(px(1.));
                    let part = (along(event.position) - held - along(track.origin)) / free;
                    scroll_to(-hidden * part.clamp(0., 1.));
                    window.refresh();
                    cx.stop_propagation();
                } else if over(event.position, window) != active {
                    window.refresh();
                }
            }
        });
        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, _| {
            if phase == DispatchPhase::Capture && state.get().0.is_some() {
                state.set((None, true));
                window.refresh();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_spans_the_visible_part() {
        assert_eq!(thumb(px(200.), px(200.), px(0.)), (px(0.), px(100.)));
        assert_eq!(thumb(px(200.), px(200.), px(200.)), (px(100.), px(100.)));
        assert_eq!(thumb(px(200.), px(9800.), px(9800.)), (px(155.), px(45.)));
    }
}
