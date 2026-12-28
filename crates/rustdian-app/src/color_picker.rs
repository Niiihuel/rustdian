//! The color picker of the graph's groups, laid out like Chromium's (Fase 5 spec, §9).

use super::*;
use crate::theme::AppTheme;
use gpui::{linear_color_stop, linear_gradient};
use rustdian_theme::{ObsidianIcon, ThemeMode, obsidian_icon, theme::shadows};
use crate::shell::ring;

pub(crate) struct ColorPicker {
    pub group: usize,
    original: u32,
    /// Hue in degrees, saturation and value from 0 to 1.
    hsv: [f32; 3],
    format: Format,
    /// The number being typed.
    pub editing: Option<(usize, TextField)>,
    dragging: Option<Area>,
    format_focused: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Format {
    Rgb,
    Hsl,
    Hex,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Area {
    Shade,
    Hue,
}

/// The picker that changes the picked cards of a board.
pub(crate) const CARDS: usize = usize::MAX;

const WIDTH: f32 = 234.0;
const HEIGHT: f32 = 252.0;
const SHADE: (f32, f32) = (232.0, 138.0);

impl ColorPicker {
    pub fn new(group: usize, color: u32) -> Self {
        Self {
            group,
            original: color,
            hsv: hsv(color),
            format: Format::Rgb,
            editing: None,
            dragging: None,
            format_focused: false,
        }
    }

    fn values(&self) -> Vec<String> {
        let color = rgb(self.hsv);
        match self.format {
            Format::Rgb => color.to_be_bytes()[1..].iter().map(u8::to_string).collect(),
            Format::Hsl => {
                let [h, s, l] = hsl(self.hsv);
                vec![format!("{h:.0}"), format!("{:.0}%", s * 100.0), format!("{:.0}%", l * 100.0)]
            }
            Format::Hex => vec![format!("#{color:06X}")],
        }
    }

    /// Takes the typed number, if it is one.
    fn typed(&mut self) {
        let Some((at, field)) = &self.editing else {
            return;
        };
        let text = field.text().trim().trim_end_matches('%');
        match self.format {
            Format::Hex => {
                if let Ok(color) = u32::from_str_radix(text.trim_start_matches('#'), 16)
                    && text.trim_start_matches('#').len() == 6
                {
                    self.hsv = hsv(color);
                }
            }
            Format::Rgb => {
                if let Ok(value) = text.parse::<u8>() {
                    let mut bytes = rgb(self.hsv).to_be_bytes();
                    bytes[at + 1] = value;
                    self.hsv = hsv(u32::from_be_bytes(bytes));
                }
            }
            Format::Hsl => {
                let limit = if *at == 0 { 360.0 } else { 100.0 };
                if let Ok(value) = text.parse::<f32>()
                    && (0.0..=limit).contains(&value)
                {
                    let mut parts = hsl(self.hsv);
                    parts[*at] = if *at == 0 { value } else { value / 100.0 };
                    let [h, s, l] = parts;
                    let v = l + s * l.min(1.0 - l);
                    self.hsv = [h, if v == 0.0 { 0.0 } else { 2.0 * (1.0 - l / v) }, v];
                }
            }
        }
    }

    fn point(&mut self, area: Area, at: Point<f32>) {
        let (x, y) = (at.x.clamp(0.0, 1.0), at.y.clamp(0.0, 1.0));
        match area {
            Area::Shade => (self.hsv[1], self.hsv[2]) = (x, 1.0 - y),
            Area::Hue => self.hsv[0] = 360.0 * (1.0 - x),
        }
    }
}

/// Hue in degrees, saturation and lightness.
fn hsl([h, s, v]: [f32; 3]) -> [f32; 3] {
    let l = v * (1.0 - s / 2.0);
    let edge = l.min(1.0 - l);
    [h, if edge <= 0.0 { 0.0 } else { (v - l) / edge }, l]
}

fn rgb(color: [f32; 3]) -> u32 {
    let [h, s, l] = hsl(color);
    let color = gpui::Rgba::from(gpui::hsla((h / 360.0).fract(), s, l, 1.0));
    let byte = |part: f32| (part * 255.0).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

fn hsv(color: u32) -> [f32; 3] {
    let [_, r, g, b] = color.to_be_bytes().map(|part| f32::from(part) / 255.0);
    let (v, low) = (r.max(g).max(b), r.min(g).min(b));
    let span = v - low;
    let h = match () {
        _ if span == 0.0 => 0.0,
        _ if v == r => ((g - b) / span).rem_euclid(6.0),
        _ if v == g => (b - r) / span + 2.0,
        _ => (r - g) / span + 4.0,
    };
    [h * 60.0, if v == 0.0 { 0.0 } else { span / v }, v]
}

/// A view with a color to choose.
pub(crate) trait PicksColor: Sized + 'static {
    fn picker(&mut self) -> &mut Option<ColorPicker>;
    fn caret_shown(&self) -> bool;
    fn caret_moved(&mut self, cx: &mut Context<Self>);
    /// Called on every change, also to go back to the first color.
    fn color_picked(&mut self, group: usize, color: u32, cx: &mut Context<Self>);

    fn change_picker(&mut self, change: impl FnOnce(&mut ColorPicker), cx: &mut Context<Self>) {
        let Some(picker) = self.picker() else {
            return;
        };
        change(picker);
        let (group, color) = (picker.group, rgb(picker.hsv));
        self.color_picked(group, color, cx);
        cx.notify();
    }

    fn picker_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                self.change_picker(|picker| picker.hsv = hsv(picker.original), cx);
                *self.picker() = None;
            }
            "enter" => *self.picker() = None,
            _ => {
                if let Some((_, field)) = self.picker().as_mut().and_then(|picker| picker.editing.as_mut()) {
                    field.key(event, cx);
                    self.change_picker(ColorPicker::typed, cx);
                }
            }
        }
        cx.notify();
    }

    /// Hangs from the top left corner of the element it is put in.
    fn color_picker(&self, picker: &ColorPicker, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let dark = theme.mode == ThemeMode::Dark;
        let (background, edge, line, text) =
            if dark { (0x3b3b3b, 0x858585, 0x858585, 0xffffff) } else { (0xffffff, 0xbfbfbf, 0xcecece, 0x000000) };
        let (edge, line, text): (Hsla, Hsla, Hsla) = (gpui::rgb(edge).into(), gpui::rgb(line).into(), gpui::rgb(text).into());
        let [hue, saturation, value] = picker.hsv;
        let pure = gpui::rgb(rgb([hue, 1.0, 1.0]));
        let color = gpui::rgb(rgb(picker.hsv));
        let knob = |x: f32, y: f32, color: gpui::Rgba| {
            let size = 12.0;
            div()
                .absolute()
                .left(px(x - size / 2.0))
                .top(px(y - size / 2.0))
                .size(px(size))
                .rounded_full()
                .border(px(2.))
                .border_color(gpui::white())
                .bg(color)
        };
        let plain = picker.editing.is_none() && !picker.format_focused;
        // The marker that has the keyboard wears a second ring.
        let marked = plain && picker.dragging != Some(Area::Hue);
        let values = picker.values();
        let columns: &[(f32, f32)] =
            if values.len() == 1 { &[(24.0, 171.0)] } else { &[(24.0, 53.0), (83.0, 53.0), (143.0, 52.0)] };
        let names: &[(&str, f32)] = match picker.format {
            Format::Rgb => &[("R", 52.7), ("G", 110.0), ("B", 167.0)],
            Format::Hsl => &[("H", 52.7), ("S", 110.0), ("L", 167.0)],
            Format::Hex => &[("HEX", 110.0)],
        };
        let fields = values.into_iter().zip(columns).enumerate().map(|(at, (value, &(x, width)))| {
            let typed = picker.editing.as_ref().filter(|(field, _)| *field == at).map(|(_, field)| field.clone());
            let focused = typed.is_some();
            let field = typed.unwrap_or_else(|| TextField::new(value.clone()));
            let view = cx.entity();
            let on_press = move |position: usize, extend: bool, clicks: usize, _: &mut Window, cx: &mut gpui::App| {
                view.update(cx, |view, cx| {
                    view.caret_moved(cx);
                    if let Some(picker) = view.picker() {
                        picker.format_focused = false;
                        if picker.editing.as_ref().is_none_or(|(field, _)| *field != at) {
                            picker.editing = Some((at, TextField::new(value.clone())));
                        }
                        if let Some((_, field)) = &mut picker.editing {
                            field.press(position, extend, clicks);
                        }
                    }
                })
            };
            let length = field.text().chars().count() as f32 * 8.0;
            div()
                .absolute()
                .left(px(x))
                .top(px(184.0))
                .w(px(width))
                .h(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(2.0))
                .border(px(if focused { 2.0 } else { 1.0 }))
                .border_color(if focused { text } else { line })
                .cursor_text()
                .child(div().w(px((length + 2.0).min(width - 8.0))).child(crate::text_field::FieldText {
                    id: ("graph-color-value", at).into(),
                    field,
                    placeholder: SharedString::default(),
                    focused,
                    caret_visible: self.caret_shown(),
                    placeholder_color: line,
                    caret_color: text,
                    selection_color: theme.colors.selection_background,
                    on_press: Rc::new(on_press),
                }))
        });
        let fields: Vec<_> = fields.collect();
        let next = match picker.format {
            Format::Rgb => Format::Hsl,
            Format::Hsl => Format::Hex,
            Format::Hex => Format::Rgb,
        };
        let labels = div()
            .id("graph-color-format")
            .absolute()
            .left(px(23.0))
            .top(px(220.0))
            .w(px(202.0))
            .h(px(25.0))
            .rounded(px(4.0))
            .border_2()
            .border_color(if picker.format_focused { text } else { gpui::transparent_black() })
            .when(picker.format_focused, |el| el.bg(text.opacity(0.13)))
            .cursor_pointer()
            .children(names.iter().map(|&(name, x)| {
                div().absolute().left(px(x - 45.0)).w(px(40.0)).top(px(2.0)).text_center().text_size(px(13.0)).child(name)
            }))
            .child(div().absolute().left(px(167.0)).top(px(6.0)).child(obsidian_icon(ObsidianIcon::ChevronsUpDown, px(10.0), text)))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.change_picker(
                    |picker| (picker.format, picker.editing, picker.format_focused) = (next, None, true),
                    cx,
                )
            }));
        let panel = div()
            .id("graph-color-picker")
            .occlude()
            .relative()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .bg(gpui::rgb(background))
            .border_1()
            .border_color(edge)
            .text_size(px(14.0))
            .line_height(px(18.0))
            .text_color(text)
            .cursor(CursorStyle::Arrow)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                *view.picker() = None;
                cx.notify();
            }))
            .child(
                div()
                    .absolute()
                    .overflow_hidden()
                    .size_full()
                    .child(self.picker_area(Area::Shade, picker, cx).left_0().top_0().w(px(SHADE.0)).h(px(SHADE.1)))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .w(px(SHADE.0))
                            .h(px(SHADE.1))
                            .overflow_hidden()
                            .child(knob(1.0 + saturation * (SHADE.0 - 4.0), (1.0 - value) * SHADE.1, color).when(marked, |el| el.child(ring(px(4.), px(6.), text).border(px(2.))))),
                    ),
            )
            // shortcut: picking a color from the screen needs the desktop portal, add it when something else uses it.
            .child(div().absolute().left(px(13.0)).top(px(153.0)).child(obsidian_icon(ObsidianIcon::PipetteFilled, px(16.0), text)))
            .child(div().absolute().left(px(41.0)).top(px(145.0)).size(px(32.0)).rounded_full().bg(color).when(!dark, |el| el.border_1().border_color(gpui::black().opacity(0.15))))
            .child(self.picker_area(Area::Hue, picker, cx).left(px(87.0)).top(px(154.0)).w(px(130.0)).h(px(12.0)))
            .child(knob(87.0 + (1.0 - hue / 360.0).fract() * 128.0, 160.0, pure).size(px(16.)).mt(px(-2.)).ml(px(-2.)).shadow(shadows(&[(0.25, 0., 4.)])))
            .children(fields.into_iter().map(|field| field.mt(px(-1.0)).ml(px(-1.0))))
            .child(labels.mt(px(-1.0)).ml(px(-1.0)));
        deferred(anchored().snap_to_window().child(panel)).with_priority(2).into_any_element()
    }

    /// The square of shades or the bar of hues, which follow the pointer until it is released.
    fn picker_area(&self, area: Area, picker: &ColorPicker, cx: &mut Context<Self>) -> gpui::Div {
        let hue = Hsla::from(gpui::rgb(rgb([picker.hsv[0], 1.0, 1.0])));
        let dragging = picker.dragging == Some(area);
        let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let place = |bounds: Bounds<Pixels>, at: Point<Pixels>| {
            point((at.x - bounds.left()) / bounds.size.width, (at.y - bounds.top()) / bounds.size.height)
        };
        let (captured, view) = (bounds.clone(), cx.entity().downgrade());
        let painted = canvas(
            move |area, _, _| captured.set(area),
            move |bounds, _, window, _| {
                match area {
                    Area::Shade => {
                        let across = |angle, from: Hsla, to: Hsla| {
                            linear_gradient(angle, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0))
                        };
                        window.paint_quad(fill(bounds, hue));
                        window.paint_quad(fill(bounds, across(90.0, gpui::white(), gpui::white().opacity(0.0))));
                        window.paint_quad(fill(bounds, across(180.0, gpui::black().opacity(0.0), gpui::black())));
                    }
                    Area::Hue => {
                        // Column by column: GPUI blends its gradients differently from Chromium.
                        for x in 0..f32::from(bounds.size.width) as u32 {
                            let from = point(bounds.left() + px(x as f32), bounds.top());
                            let hue = 360.0 * (1.0 - x as f32 / f32::from(bounds.size.width));
                            let column = Bounds::new(from, size(px(1.0), bounds.size.height));
                            // Two pixels of rounding at both ends.
                            let end = (x as f32).min(f32::from(bounds.size.width) - 1.0 - x as f32);
                            let trim = if end < 1.0 { px(1.0) } else { px(0.0) };
                            let column = Bounds::new(column.origin + point(px(0.0), trim), column.size - size(px(0.0), trim * 2.0));
                            window.paint_quad(fill(column, gpui::rgb(rgb([hue, 1.0, 1.0]))));
                        }
                    }
                }
                if dragging {
                    let moved = view.clone();
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = moved.update(cx, |view, cx| {
                                view.change_picker(|picker| picker.point(area, place(bounds, event.position)), cx)
                            });
                        }
                    });
                    window.on_mouse_event(move |_: &gpui::MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture {
                            let _ = view.update(cx, |view, cx| view.change_picker(|picker| picker.dragging = None, cx));
                        }
                    });
                }
            },
        );
        div().absolute().child(painted.size_full()).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let at = place(bounds.get(), event.position);
                view.change_picker(
                    |picker| {
                        (picker.editing, picker.format_focused, picker.dragging) = (None, false, Some(area));
                        picker.point(area, at);
                    },
                    cx,
                );
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_trip_and_read_like_the_original() {
        for color in GROUP_COLORS.into_iter().chain([0, 0xffffff, 0x808080, 0x010203, 0xfe00ff]) {
            assert_eq!(rgb(hsv(color)), color, "{color:06x}");
        }
        let mut picker = ColorPicker::new(0, 0xb1e052);
        assert_eq!(picker.values(), ["177", "224", "82"]);
        picker.format = Format::Hsl;
        assert_eq!(picker.values(), ["80", "70%", "60%"]);
        picker.editing = Some((0, TextField::new("0")));
        picker.typed();
        assert_eq!(rgb(picker.hsv), 0xe05252);
        picker.format = Format::Hex;
        assert_eq!(picker.values(), ["#E05252"]);
        for (typed, expected) in [("#52b1e0", 0x52b1e0), ("#52b", 0x52b1e0), ("ñ", 0x52b1e0)] {
            picker.editing = Some((0, TextField::new(typed)));
            picker.typed();
            assert_eq!(rgb(picker.hsv), expected);
        }
    }
}
