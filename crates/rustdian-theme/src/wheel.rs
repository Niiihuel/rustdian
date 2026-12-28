//! The wheel as Chromium turns it: 120 px a click, that glide instead of jumping.

use gpui::{DispatchPhase, Hitbox, ScrollDelta, ScrollHandle, ScrollWheelEvent, Pixels, Window, point, px};
use std::{cell::Cell, rc::Rc, time::Instant};

/// A click of the wheel is three lines of GPUI and 120 px of Chromium.
const LINE: f32 = 40.;

/// `cubic-bezier` of CSS.
pub fn bezier([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    if x >= 1. {
        return 1.;
    }
    let curve = |a: f32, b: f32, t: f32| 3. * a * t * (1. - t).powi(2) + 3. * b * t * t * (1. - t) + t.powi(3);
    let (mut low, mut high) = (0., 1.);
    for _ in 0..16 {
        let t = (low + high) / 2.;
        if curve(x1, x2, t) < x { low = t } else { high = t }
    }
    curve(y1, y2, low)
}

/// Chromium's `ScrollOffsetAnimationCurve`: `ease-in-out`, shorter the more there is to go, and a
/// click that comes during it keeps the speed. In pixels and seconds.
#[derive(Clone, Copy, Default)]
struct Glide {
    from: f32,
    to: f32,
    start: f32,
    length: f32,
    /// How steep the curve begins.
    slope: f32,
}

impl Glide {
    fn resting(at: f32) -> Self {
        Self { from: at, to: at, ..Self::default() }
    }

    fn at(&self, now: f32) -> f32 {
        if now >= self.start + self.length {
            return self.to;
        }
        let part = ((now - self.start) / self.length).max(0.);
        self.from + (self.to - self.from) * bezier([0.42, 0.42 * self.slope, 0.58, 1.], part)
    }

    fn go(&mut self, to: f32, now: f32) {
        const STEP: f32 = 0.004;
        let here = self.at(now);
        let speed = (self.at(now + STEP) - self.at(now - STEP)) / (2. * STEP);
        let far = to - here;
        // From 12 frames of 1/60 s at 120 px to 6 at 480 px.
        let mut length = (14. - far.abs() / 60.).clamp(6., 12.) / 60.;
        if speed * far > 0. {
            length = length.min(far / speed * 2.5);
        }
        let slope = if far.abs() < 0.5 { 0. } else { (speed * length / far).clamp(-1000., 1000.) };
        *self = Self { from: here, to, start: now, length, slope };
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Turning {
    glide: Glide,
    since: Instant,
    /// Where it was left, to see whether something else moved it.
    left: f32,
}

/// What scrolls, and how far along its direction.
#[derive(Clone)]
pub(crate) struct Scrolled {
    pub handle: ScrollHandle,
    pub across: bool,
}

impl Scrolled {
    fn place(&self) -> f32 {
        let offset = self.handle.offset();
        -f32::from(if self.across { offset.x } else { offset.y })
    }

    fn most(&self) -> f32 {
        let most = self.handle.max_offset();
        f32::from(if self.across { most.width } else { most.height })
    }

    fn put(&self, place: f32) {
        let offset = self.handle.offset();
        self.handle.set_offset(if self.across { point(px(-place), offset.y) } else { point(offset.x, px(-place)) });
    }
}

/// Makes the clicks of the wheel over `area` glide. A touchpad already comes smooth, and stays with GPUI.
pub(crate) fn listen(scrolled: Scrolled, area: Hitbox, state: Rc<Cell<Option<Turning>>>, window: &mut Window) {
    let view = window.current_view();
    window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
        let ScrollDelta::Lines(lines) = event.delta else { return };
        // Capturing, what is inside comes before what holds it.
        if phase != DispatchPhase::Capture || event.modifiers.secondary() || !area.should_handle_scroll(window) {
            return;
        }
        let by = -LINE * if scrolled.across { lines.x } else { lines.y };
        let going = state.get();
        let mut turning = going.unwrap_or_else(|| Turning { glide: Glide::resting(scrolled.place()), since: Instant::now(), left: scrolled.place() });
        let to = (turning.glide.to + by).clamp(0., scrolled.most());
        // At its end, it is for what holds it.
        if by == 0. || going.is_none() && (to - turning.glide.to).abs() < 0.5 {
            return;
        }
        turning.glide.go(to, turning.since.elapsed().as_secs_f32());
        state.set(Some(turning));
        if going.is_none() {
            step(scrolled.clone(), state.clone(), view, window);
        }
        cx.stop_propagation();
    });
}

/// Obsidian moves the tabs of a sidebar itself: at once, and with the wheel turned either way.
pub(crate) fn listen_strip(scrolled: Scrolled, area: Hitbox, window: &mut Window) {
    let view = window.current_view();
    window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || event.modifiers.secondary() || !area.should_handle_scroll(window) {
            return;
        }
        let delta = event.delta.pixel_delta(px(LINE));
        let by = if delta.x.abs() > delta.y.abs() { delta.x } else { delta.y };
        scrolled.put((scrolled.place() - f32::from(by)).clamp(0., scrolled.most()));
        cx.notify(view);
        cx.stop_propagation();
    });
}

fn step(scrolled: Scrolled, state: Rc<Cell<Option<Turning>>>, view: gpui::EntityId, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        let Some(mut turning) = state.get() else { return };
        let moved = scrolled.place() - turning.left;
        if moved.abs() > 0.5 {
            turning.glide.from += moved;
            turning.glide.to += moved;
        }
        let now = turning.since.elapsed().as_secs_f32();
        let done = now >= turning.glide.start + turning.glide.length;
        let place = turning.glide.at(now);
        turning.left = if done { place } else { place.round() }.clamp(0., scrolled.most());
        scrolled.put(turning.left);
        cx.notify(view);
        state.set((!done).then_some(turning));
        if !done {
            step(scrolled, state, view, window);
        }
    });
}

/// Scrolls sideways as `scrollTo({ behavior: "smooth" })`: longer the farther it goes, and until something else moves it.
pub fn scroll_across(handle: &ScrollHandle, to: Pixels, view: gpui::EntityId, window: &mut Window) {
    let scrolled = Scrolled { handle: handle.clone(), across: true };
    let from = scrolled.place();
    let length = ((f32::from(to) - from).abs().sqrt() / 60.).clamp(0.001, 1.);
    follow(scrolled, (from, f32::from(to)), (Instant::now(), length), from, view, window);
}

fn follow(scrolled: Scrolled, way: (f32, f32), time: (Instant, f32), left: f32, view: gpui::EntityId, window: &mut Window) {
    window.on_next_frame(move |window, cx| {
        if (scrolled.place() - left).abs() > 0.5 {
            return;
        }
        let part = time.0.elapsed().as_secs_f32() / time.1;
        let place = (way.0 + (way.1 - way.0) * bezier([0.4, 0., 0., 1.], part)).clamp(0., scrolled.most());
        scrolled.put(place);
        cx.notify(view);
        if part < 1. {
            follow(scrolled, way, time, place, view, window);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::Glide;

    /// Milliseconds since about the click, and pixels, as Obsidian moved a note on 2026-12-24.
    fn follows(clicks: &[f32], seen: &[(f32, f32)], near: f32) {
        let mut glide = Glide::default();
        let mut clicks = clicks.iter().peekable();
        for &(ms, px) in seen {
            while let Some(click) = clicks.next_if(|click| **click <= ms) {
                glide.go(glide.to + 120., click / 1000.);
            }
            let here = glide.at(ms / 1000.);
            assert!((here - px).abs() <= near, "{ms} ms: {here} and not {px}");
        }
    }

    #[test]
    fn one_click_moves_as_in_chromium() {
        let seen = [(19., 2.), (35., 7.), (52., 16.), (68., 29.), (85., 44.), (102., 61.), (119., 78.), (136., 94.), (152., 106.), (169., 114.), (186., 119.), (203., 120.)];
        follows(&[0.], &seen, 2.);
    }

    #[test]
    fn clicks_in_a_row_keep_the_speed() {
        let seen = [(16., 2.), (31., 7.), (43., 16.), (64., 32.), (75., 56.), (98., 88.), (114., 128.), (131., 176.), (148., 228.), (164., 277.), (181., 317.), (198., 344.), (214., 357.), (231., 360.)];
        follows(&[0., 40., 80.], &seen, 14.);
    }

    #[test]
    fn turning_back_ends_where_it_began() {
        let mut glide = Glide::default();
        glide.go(120., 0.);
        glide.go(0., 0.1);
        assert_eq!(glide.at(1.), 0.);
    }
}
