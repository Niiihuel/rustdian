//! What changes little by little, as a CSS transition.

use gpui::{ElementId, Window};
use std::time::{Duration, Instant};

use crate::bezier;

#[derive(Clone, Copy)]
struct Fade {
    from: f32,
    to: f32,
    at: Instant,
}

impl Fade {
    /// Where it is, and whether it got there.
    fn now(&self, time: Duration) -> (f32, bool) {
        let gone = self.at.elapsed().as_secs_f32() / time.as_secs_f32();
        (self.from + (self.to - self.from) * bezier([0.42, 0., 0.58, 1.], gone), gone >= 1. || self.from == self.to)
    }
}

/// `to`, but `ease-in-out` during `time` when it is not what it was. While painting; `id` is unique in its parent.
pub fn fading(id: impl Into<ElementId>, to: f32, time: Duration, window: &mut Window) -> f32 {
    let (now, done) = window.with_global_id(id.into(), |id, window| {
        window.with_element_state(id, |last: Option<Fade>, _| {
            let mut fade = last.unwrap_or(Fade { from: to, to, at: Instant::now() });
            if fade.to != to {
                fade = Fade { from: fade.now(time).0, to, at: Instant::now() };
            }
            (fade.now(time), fade)
        })
    });
    if !done {
        window.request_animation_frame();
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fade_starts_from_where_the_last_one_was() {
        let time = Duration::from_millis(100);
        let fade = |to, from, ago| Fade { to, from, at: Instant::now() - Duration::from_millis(ago) }.now(time);
        assert_eq!(fade(1., 0., 200), (1., true));
        assert_eq!(fade(0., 0., 0), (0., true));
        let (middle, done) = fade(0., 0.6, 50);
        assert!(!done && (0.25..0.35).contains(&middle), "{middle}");
    }
}
