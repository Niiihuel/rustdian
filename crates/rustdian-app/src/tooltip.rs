//! Componente Tooltip fiel a Obsidian (`.tooltip` + `.tooltip-arrow` + `mod-top/left/right`).
//!
//! Se ancla al bounding box exacto del elemento objetivo (nunca al cursor) para que
//! la flecha apunte siempre al centro exacto del ícono, con animación `140ms` (`--anim-duration-fast`).

use gpui::{
    Animation, AnimationExt, Bounds, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Styled,
    canvas, deferred, div, point, px,
};
use rustdian_theme::AppTheme;

/// Dirección de anclaje del tooltip respecto al botón objetivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooltipPlacement {
    Bottom,
    /// For the icons inside a tab.
    BottomNear,
    /// Under a button of 24 px that is 22 px away from the right edge of the window.
    BottomEdge,
    Top,
    Left,
    Right,
}

fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn render_arrow(placement: TooltipPlacement, bg: Hsla) -> impl IntoElement {
    let (w, h) = match placement {
        TooltipPlacement::Bottom | TooltipPlacement::BottomNear | TooltipPlacement::BottomEdge | TooltipPlacement::Top => (px(10.0), px(5.0)),
        TooltipPlacement::Left | TooltipPlacement::Right => (px(5.0), px(10.0)),
    };

    canvas(
        |_bounds, _window, _cx| (),
        move |bounds: Bounds<Pixels>, _, window, _cx| {
            let x = f32::from(bounds.origin.x);
            let y = f32::from(bounds.origin.y);
            let bw = f32::from(bounds.size.width);
            let bh = f32::from(bounds.size.height);

            let mut path = PathBuilder::fill();
            match placement {
                // Flecha arriba apuntando hacia el botón (tooltip debajo)
                TooltipPlacement::Bottom | TooltipPlacement::BottomNear | TooltipPlacement::BottomEdge => {
                    path.move_to(point(px(x + bw * 0.5), px(y)));
                    path.line_to(point(px(x + bw), px(y + bh)));
                    path.line_to(point(px(x), px(y + bh)));
                }
                // Flecha abajo apuntando hacia el botón (tooltip arriba)
                TooltipPlacement::Top => {
                    path.move_to(point(px(x), px(y)));
                    path.line_to(point(px(x + bw), px(y)));
                    path.line_to(point(px(x + bw * 0.5), px(y + bh)));
                }
                // Flecha a la derecha apuntando hacia el botón (tooltip a la izquierda)
                TooltipPlacement::Left => {
                    path.move_to(point(px(x), px(y)));
                    path.line_to(point(px(x + bw), px(y + bh * 0.5)));
                    path.line_to(point(px(x), px(y + bh)));
                }
                // Flecha a la izquierda apuntando hacia el botón (tooltip a la derecha)
                TooltipPlacement::Right => {
                    path.move_to(point(px(x + bw), px(y)));
                    path.line_to(point(px(x + bw), px(y + bh)));
                    path.line_to(point(px(x), px(y + bh * 0.5)));
                }
            }
            path.close();
            if let Ok(built) = path.build() {
                window.paint_path(built, bg);
            }
        },
    )
    .w(w)
    .h(h)
}

/// Renderiza un tooltip flotante (`deferred`) anclado con precisión al elemento `.relative()` padre.
pub fn render_anchored_tooltip(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    placement: TooltipPlacement,
    theme: &AppTheme,
) -> impl IntoElement {
    let bg = theme.colors.tooltip_background;
    let fast = theme.animations.fast;

    let pill = div()
        .px(theme.spacing.size_4_3)
        .py(theme.spacing.size_4_2)
        .rounded(theme.radius.l)
        .bg(bg)
        .text_color(theme.colors.tooltip_text)
        .font_family(theme.typography.font_interface.clone())
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .whitespace_nowrap()
        .text_center()
        .shadow(theme.shadow_s())
        .child(label.into());

    let arrow = render_arrow(placement, bg);

    let bubble = match placement {
        TooltipPlacement::Bottom | TooltipPlacement::BottomNear => div()
            .flex()
            .flex_col()
            .items_center()
            .child(arrow)
            .child(pill),
        TooltipPlacement::BottomEdge => div()
            .flex()
            .flex_col()
            .items_end()
            .child(div().w(px(52.)).flex().justify_center().child(arrow))
            .child(pill),
        TooltipPlacement::Top => div()
            .flex()
            .flex_col()
            .items_center()
            .child(pill)
            .child(arrow),
        TooltipPlacement::Left => div()
            .flex()
            .flex_row()
            .items_center()
            .child(pill)
            .child(arrow),
        TooltipPlacement::Right => div()
            .flex()
            .flex_row()
            .items_center()
            .child(arrow)
            .child(pill),
    }
    .with_animation(
        id,
        Animation::new(fast).with_easing(ease_out_cubic),
        |el, delta| el.opacity(delta),
    );

    let positioned = match placement {
        TooltipPlacement::Bottom | TooltipPlacement::BottomNear => div()
            .absolute()
            .top_full()
            .left(px(-180.0))
            .right(px(-180.0))
            .pt(if placement == TooltipPlacement::BottomNear { px(3.) } else { px(5.) })
            .flex()
            .justify_center()
            .child(bubble),
        TooltipPlacement::BottomEdge => div()
            .absolute()
            .top_full()
            .right(px(-14.))
            .pt(px(5.))
            .child(bubble),
        TooltipPlacement::Top => div()
            .absolute()
            .bottom_full()
            .left(px(-180.0))
            .right(px(-180.0))
            .pb(px(5.0))
            .flex()
            .justify_center()
            .child(bubble),
        TooltipPlacement::Left => div()
            .absolute()
            .right_full()
            .top(px(-40.0))
            .bottom(px(-40.0))
            .pr(px(6.0))
            .flex()
            .items_center()
            .child(bubble),
        TooltipPlacement::Right => div()
            .absolute()
            .left_full()
            .top(px(-40.0))
            .bottom(px(-40.0))
            .pl(px(6.0))
            .flex()
            .items_center()
            .child(bubble),
    };

    deferred(positioned).with_priority(2)
}

/// An address in lines as the original cuts it: after a space, `-` or `?`, else anywhere.
fn break_lines(text: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let ends = || rest.char_indices().map(|(at, char)| at + char.len_utf8());
        let most = ends().take_while(|end| fits(rest[..*end].trim_end())).last().or_else(|| ends().next()).unwrap_or(rest.len());
        let nice = rest[..most].rfind([' ', '-', '?']).map(|at| at + 1);
        let cut = if most == rest.len() { most } else { nice.unwrap_or(most) };
        lines.push(rest[..cut].trim_end().to_owned());
        rest = &rest[cut..];
    }
    lines
}

#[cfg(test)]
#[test]
fn addresses_are_cut_after_a_question_mark_or_anywhere() {
    let cut = |text| break_lines(text, |part| part.len() <= 6);
    assert_eq!(cut("a/b?cdefghijk"), ["a/b?", "cdefgh", "ijk"]);
    assert_eq!(cut("uno dos"), ["uno", "dos"]);
}

/// A long text, as where a link leads, above what it is about (`mod-top`).
pub fn render_link_tooltip(text: &str, at: Bounds<Pixels>, window: &gpui::Window, theme: &AppTheme) -> impl IntoElement + use<> {
    let font = gpui::font(theme.typography.font_interface.clone());
    let width = |part: &str| {
        let run = gpui::TextRun { len: part.len(), font: font.clone(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        window.text_system().layout_line(part, theme.typography.ui_small, &[run], None).width
    };
    let lines = text.split('\n').flat_map(|text| if text.is_empty() { vec![String::new()] } else { break_lines(text, |part| width(part) <= px(275.5)) });
    let color = theme.colors.tooltip_background;
    let pill = div()
        .max_w(px(300.))
        .px(theme.spacing.size_4_3)
        .py(theme.spacing.size_4_2)
        .rounded(theme.radius.l)
        .bg(color)
        .shadow(theme.shadow_s())
        .text_center()
        .text_color(theme.colors.tooltip_text)
        .font_family(theme.typography.font_interface.clone())
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .whitespace_nowrap()
        .children(lines.map(|line| div().h(px(16.9)).child(line)));
    let bubble = div().flex().flex_col().items_center().child(pill).child(render_arrow(TooltipPlacement::Top, color));
    // As wide as the widest one, so it stays centered on the link.
    let place = div().absolute().bottom(window.viewport_size().height - at.top() + px(8.)).left(at.center().x - px(150.)).w(px(300.)).flex().justify_center().child(bubble);
    deferred(place).with_priority(2)
}

/// The message under a name that cannot be used, centered on its `.relative()` parent.
pub fn render_error_tooltip(label: &'static str, width: Pixels, theme: &AppTheme) -> impl IntoElement + use<> {
    let color = theme.colors.background_modifier_error;
    let pill = div()
        .w(width)
        .px(theme.spacing.size_4_3)
        .py(theme.spacing.size_4_2)
        .rounded(theme.radius.l)
        .bg(color)
        .shadow(theme.shadow_s())
        .text_center()
        .text_color(gpui::white())
        // The title it is under has a font of its own.
        .font_family(theme.typography.font_interface.clone())
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .font_weight(gpui::FontWeight::NORMAL)
        .child(label);
    let bubble = div().flex().flex_col().flex_shrink_0().items_center().child(render_arrow(TooltipPlacement::Bottom, color)).child(pill);
    let place = div().absolute().top_full().left_0().right_0().pt(px(3.)).flex().justify_center().child(bubble);
    deferred(place).with_priority(2)
}
