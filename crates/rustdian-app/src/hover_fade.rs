//! What changes little by little while the pointer is over it (Fase 0 spec, §5.4). `.hover()` of GPUI changes at once.

use std::time::Duration;

use gpui::{
    BorderStyle, BoxShadow, Canvas, DispatchPhase, Edges, ElementId, Hitbox, HitboxBehavior, Rgba, canvas, px, quad,
};
use rustdian_theme::fading;

use super::*;

/// `--button-transition`.
const BUTTON: Duration = Duration::from_millis(150);
/// `--input-radius`.
const RADIUS: Pixels = px(5.);

/// `paint` gets 0 at rest and 1 with the pointer over it, or always when `kept`. `id` is unique in its parent.
pub(crate) fn hover_fade(
    id: impl Into<ElementId>,
    time: Duration,
    kept: bool,
    paint: impl FnOnce(f32, Bounds<Pixels>, &mut Window) + 'static,
) -> Canvas<Hitbox> {
    let id = id.into();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            let hovered = hitbox.is_hovered(window) && !cx.has_active_drag();
            let over = kept || hovered;
            let amount = fading(id, f32::from(over), time, window);
            let view = window.current_view();
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture && hitbox.is_hovered(window) != hovered {
                    cx.notify(view);
                }
            });
            paint(amount, bounds, window);
        },
    )
}

/// As CSS does it, so that a transparent end does not darken the middle.
pub(crate) fn mix(from: Hsla, to: Hsla, amount: f32) -> Hsla {
    let (from, to) = (Rgba::from(from), Rgba::from(to));
    let between = |from: f32, to: f32| from + (to - from) * amount;
    let a = between(from.a, to.a);
    if a == 0. {
        return gpui::transparent_black();
    }
    let part = |one: f32, other: f32| between(one * from.a, other * to.a) / a;
    Rgba { r: part(from.r, to.r), g: part(from.g, to.g), b: part(from.b, to.b), a }.into()
}

/// The background of a button, with its shadow unless it has the focus. Goes before its text, in a `relative` box.
pub(crate) fn button_face(from: Hsla, to: Hsla, raised: bool, theme: &AppTheme) -> Canvas<Hitbox> {
    let shadows = theme.button_shadow(false).into_iter().zip(theme.button_shadow(true)).collect::<Vec<_>>();
    let edges = (theme.button_edge(false), theme.button_edge(true));
    hover_fade("face", BUTTON, false, move |amount, bounds, window| {
        let mut border = gpui::transparent_black();
        if raised {
            let between = |from: Pixels, to: Pixels| from + (to - from) * amount;
            let shadows = shadows.iter().map(|(from, to)| BoxShadow {
                color: mix(from.color, to.color, amount),
                offset: point(px(0.), between(from.offset.y, to.offset.y)),
                blur_radius: between(from.blur_radius, to.blur_radius),
                spread_radius: px(0.),
            });
            window.paint_shadows(bounds, RADIUS.into(), &shadows.collect::<Vec<_>>());
            border = mix(edges.0, edges.1, amount);
        }
        window.paint_quad(quad(bounds, RADIUS, mix(from, to, amount), Edges::all(px(1.)), border, BorderStyle::Solid));
    })
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_with_nothing_keeps_the_color() {
        let accent = gpui::hsla(0.7, 0.88, 0.66, 1.);
        let half = mix(gpui::transparent_black(), accent, 0.5);
        assert!((half.a - 0.5).abs() < 1e-4 && (half.l - accent.l).abs() < 1e-3);
    }
}
