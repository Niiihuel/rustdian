//! The images of a note one by one over the whole window (Fase 3 spec, §5.4.1), and what the menu of
//! an image does.

use std::sync::Arc;

use gpui::{Bounds, ImgResourceLoader, Resource, ScrollWheelEvent, Size, canvas, linear_color_stop, linear_gradient};
use rustdian_editor::{ImageId, MarkdownEditorState};

use super::*;
use crate::tooltip::{TooltipPlacement, render_anchored_tooltip};

const OPEN: Duration = Duration::from_millis(200);
const JUMP: Duration = Duration::from_millis(250);
const DARK: f32 = 0.9;
const PAD: f32 = 8.;
const MOST: f32 = 10.;
/// A tick of the wheel is three lines of GPUI and 120 px of Chromium.
const WHEEL_LINE: f32 = 40.;

/// Zoom and how far it is from the middle.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    zoom: f32,
    x: f32,
    y: f32,
}

const FITTED: Place = Place { zoom: 1., x: 0., y: 0. };

pub(super) struct Viewer {
    images: Vec<(Arc<Path>, String)>,
    at: usize,
    /// The one it was opened from, and where it is in the note.
    first: usize,
    from: Bounds<Pixels>,
    place: Place,
    /// Where it was before a double click, which moves it slowly.
    before: Option<(Place, Instant)>,
    since: Instant,
    closing: bool,
    /// The pointer that drags it, when it was there and how fast it goes, in pixels by millisecond.
    grab: Option<(Point<Pixels>, Instant)>,
    speed: (f32, f32),
    slid: Instant,
    /// How big it is without zoom, and the window; known once it is drawn.
    fitted: (f32, f32),
    window: (f32, f32),
}

/// `cubic-bezier(0.4, 0, 0.22, 1)`.
fn ease(t: f32) -> f32 {
    let curve = |a: f32, b: f32, s: f32| 3. * (1. - s).powi(2) * s * a + 3. * (1. - s) * s * s * b + s.powi(3);
    let (mut low, mut high) = (0., 1.);
    for _ in 0..16 {
        let middle = (low + high) / 2.;
        if curve(0.4, 0.22, middle) < t { low = middle } else { high = middle }
    }
    curve(0., 1., (low + high) / 2.)
}

/// A step of the keyboard: a fifth more or less, in tenths.
fn step(zoom: f32, closer: bool) -> f32 {
    let next = if closer { zoom * 1.2 } else { zoom / 1.2 };
    let tenths = (next * 100.).round() / 10.;
    (if closer { tenths.ceil() } else { tenths.floor() } / 10.).clamp(1., MOST)
}

impl Viewer {
    fn held(&self, place: Place) -> Place {
        let room = |size: f32, window: f32| ((size + PAD * 2.) * place.zoom - window).max(0.) / 2.;
        let (x, y) = (room(self.fitted.0, self.window.0), room(self.fitted.1, self.window.1));
        Place { zoom: place.zoom, x: place.x.clamp(-x, x), y: place.y.clamp(-y, y) }
    }

    fn put(&mut self, place: Place) {
        self.before = None;
        self.place = self.held(if place.zoom <= 1. { FITTED } else { place });
    }

    /// Changes the zoom and leaves the same point of the image under the pointer.
    fn zoomed_at(&self, zoom: f32, at: Point<Pixels>) -> Place {
        let away = (f32::from(at.x) - self.window.0 / 2., f32::from(at.y) - self.window.1 / 2.);
        let ratio = zoom / self.place.zoom;
        Place { zoom, x: (self.place.x - away.0) * ratio + away.0, y: (self.place.y - away.1) * ratio + away.1 }
    }

    fn shown_place(&self) -> Place {
        let Some((from, since)) = self.before else { return self.place };
        let t = ease((since.elapsed().as_secs_f32() / JUMP.as_secs_f32()).min(1.));
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Place { zoom: mix(from.zoom, self.place.zoom), x: mix(from.x, self.place.x), y: mix(from.y, self.place.y) }
    }

    /// Goes on after the button is up, slower and slower.
    fn slide(&mut self) -> bool {
        let past = self.slid.elapsed().as_secs_f32() * 1000.;
        self.slid = Instant::now();
        if self.grab.is_some() || self.speed == (0., 0.) {
            return false;
        }
        let slower = 0.5_f32.powf(past / 200.);
        let place = Place { x: self.place.x + self.speed.0 * past, y: self.place.y + self.speed.1 * past, ..self.place };
        self.place = self.held(place);
        self.speed = (self.speed.0 * slower, self.speed.1 * slower);
        if self.speed.0.hypot(self.speed.1) < 0.1 / 16. {
            self.speed = (0., 0.);
        }
        true
    }
}

impl AppShell {
    pub(super) fn open_viewer(&mut self, tab: usize, id: ImageId, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.find_tab_by_id(tab) else { return };
        let images = tab.editor.images();
        let Some(at) = images.iter().position(|image| image.id == id) else { return };
        let from = images[at].bounds;
        self.close_all_popups();
        self.hide_link_tip(cx);
        self.image_tip = None;
        self.viewer = Some(Viewer {
            images: images.into_iter().map(|image| (image.path.into(), image.name)).collect(),
            at,
            first: at,
            from,
            place: FITTED,
            before: None,
            since: Instant::now(),
            closing: false,
            grab: None,
            speed: (0., 0.),
            slid: Instant::now(),
            fitted: (0., 0.),
            window: (0., 0.),
        });
        cx.notify();
    }

    /// The image goes back to its place in the note, unless it is another one or it is closer.
    fn close_viewer(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(viewer) = self.viewer.as_mut().filter(|viewer| !viewer.closing) else { return };
        if viewer.at != viewer.first || viewer.place.zoom != 1. {
            self.viewer = None;
            return;
        }
        viewer.closing = true;
        viewer.since = Instant::now();
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(OPEN).await;
            shell
                .update(cx, |shell, cx| {
                    shell.viewer.take_if(|viewer| viewer.closing);
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }

    pub(super) fn handle_viewer_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(viewer) = &mut self.viewer else { return };
        match (event.keystroke.key.as_str(), event.keystroke.key_char.as_deref()) {
            // The space that opened it may still be down.
            ("escape", _) | ("space", _) if !event.is_held => return self.close_viewer(cx),
            ("left" | "right", _) => {
                let count = viewer.images.len();
                viewer.at = (viewer.at + if event.keystroke.key == "right" { 1 } else { count - 1 }) % count;
                viewer.speed = (0., 0.);
                viewer.put(FITTED);
            }
            (_, Some(sign @ ("=" | "-"))) => {
                let zoom = step(viewer.place.zoom, sign == "=");
                viewer.put(Place { zoom, ..viewer.place });
            }
            _ => return,
        }
        cx.notify();
    }

    fn viewer_pressed(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(viewer) = self.viewer.as_mut().filter(|viewer| !viewer.closing) else { return };
        let place = viewer.place;
        let half = |size: f32| (size / 2. + PAD) * place.zoom;
        let inside = (f32::from(event.position.x) - viewer.window.0 / 2. - place.x).abs() <= half(viewer.fitted.0)
            && (f32::from(event.position.y) - viewer.window.1 / 2. - place.y).abs() <= half(viewer.fitted.1);
        if !inside {
            return self.close_viewer(cx);
        }
        viewer.speed = (0., 0.);
        if event.click_count == 2 && viewer.since.elapsed() >= Duration::from_millis(300) {
            let shown = viewer.shown_place();
            let to = if place.zoom > 1. { FITTED } else { viewer.zoomed_at(2.5, event.position) };
            viewer.put(to);
            viewer.before = Some((shown, Instant::now()));
        } else if place.zoom > 1. {
            viewer.grab = Some((event.position, Instant::now()));
        }
        cx.notify();
    }

    fn viewer_moved(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(viewer) = &mut self.viewer else { return };
        let Some((last, when)) = viewer.grab else { return };
        let (x, y) = (f32::from(event.position.x - last.x), f32::from(event.position.y - last.y));
        let past = when.elapsed().as_secs_f32() * 1000.;
        if past > 0. {
            viewer.speed = ((x / past + viewer.speed.0) / 2., (y / past + viewer.speed.1) / 2.);
        }
        viewer.grab = Some((event.position, Instant::now()));
        viewer.put(Place { x: viewer.place.x + x, y: viewer.place.y + y, ..viewer.place });
        cx.notify();
    }

    fn viewer_scrolled(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(viewer) = &mut self.viewer else { return };
        let turned = event.delta.pixel_delta(px(WHEEL_LINE));
        if event.modifiers.secondary() {
            let zoom = (viewer.place.zoom + f32::from(turned.y) / 150.).clamp(1., MOST);
            viewer.put(viewer.zoomed_at(zoom, event.position));
        } else if viewer.place.zoom > 1. {
            let place = viewer.place;
            viewer.put(Place { x: place.x + f32::from(turned.x) * 1.5, y: place.y + f32::from(turned.y) * 1.5, ..place });
        }
        cx.notify();
    }

    pub(super) fn render_viewer(&mut self, window: &mut Window, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (path, name) = self.viewer.as_ref().map(|viewer| viewer.images[viewer.at].clone())?;
        let loaded = window.use_asset::<ImgResourceLoader>(&Resource::Path(path.clone()), cx).and_then(Result::ok);
        let viewer = self.viewer.as_mut()?;
        let viewport = window.viewport_size();
        viewer.window = (viewport.width.into(), viewport.height.into());
        let natural = loaded.as_ref().map_or((0., 0.), |image| {
            let size = image.size(0);
            let scale = if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) { 0.5 } else { 1. };
            (i32::from(size.width) as f32 * scale, i32::from(size.height) as f32 * scale)
        });
        let least = |room: f32, size: f32| (room - PAD * 2.) / size.max(1.);
        let fit = least(viewer.window.0, natural.0).min(least(viewer.window.1, natural.1)).clamp(0., 1.);
        viewer.fitted = (natural.0 * fit, natural.1 * fit);
        let sliding = viewer.slide();

        let past = (viewer.since.elapsed().as_secs_f32() / OPEN.as_secs_f32()).min(1.);
        // From 0, in its place in the note, to 1.
        let open = if viewer.closing { 1. - ease(past) } else { ease(past) };
        if past < 1. || sliding || viewer.before.is_some_and(|(_, since)| since.elapsed() < JUMP) {
            window.request_animation_frame();
        }
        let place = viewer.shown_place();
        let (width, height) = viewer.fitted;
        let away = (f32::from(viewer.from.center().x) - viewer.window.0 / 2., f32::from(viewer.from.center().y) - viewer.window.1 / 2.);
        let ratios = (f32::from(viewer.from.size.width) / width.max(1.), f32::from(viewer.from.size.height) / height.max(1.));
        let small = if viewer.closing { ratios.0.min(ratios.1) } else { ratios.0.max(ratios.1) };
        let scale = (small + (1. - small) * open) * place.zoom;
        let center = point(
            px(viewer.window.0 / 2. + away.0 * (1. - open) + place.x),
            px(viewer.window.1 / 2. + away.1 * (1. - open) + place.y),
        );
        let title = if place.zoom > 1. { 0. } else { open };
        let image = canvas(|_, _, _| {}, move |_, _, window, _| {
            let Some(loaded) = &loaded else { return };
            let size: Size<Pixels> = gpui::size(px(width * scale), px(height * scale));
            let bounds = Bounds { origin: center - point(size.width / 2., size.height / 2.), size };
            let _ = window.paint_image(bounds, px(0.).into(), loaded.clone(), 0, false);
        });
        let white = gpui::white();
        let hover = theme.colors.background_modifier_hover;
        let shade = linear_gradient(180., linear_color_stop(gpui::black().opacity(0.4 * title), 0.), linear_color_stop(gpui::black().opacity(0.), 1.));
        Some(
            div()
                .id("image-viewer")
                .occlude()
                .absolute()
                .inset_0()
                .bg(gpui::black().opacity(DARK * open))
                .when(place.zoom > 1., |el| if viewer.grab.is_some() { el.cursor_grabbing() } else { el.cursor_grab() })
                .on_mouse_down(MouseButton::Left, cx.listener(|shell, event, _, cx| shell.viewer_pressed(event, cx)))
                .on_mouse_move(cx.listener(|shell, event, _, cx| shell.viewer_moved(event, cx)))
                .on_mouse_up(MouseButton::Left, cx.listener(|shell, _, _, cx| {
                    if let Some(viewer) = &mut shell.viewer && let Some((_, when)) = viewer.grab.take() {
                        // One that was still when it was let go stays there.
                        if viewer.speed.0.hypot(viewer.speed.1) < 0.03 || when.elapsed() > Duration::from_millis(100) {
                            viewer.speed = (0., 0.);
                        }
                        viewer.slid = Instant::now();
                        cx.notify();
                    }
                }))
                .on_scroll_wheel(cx.listener(|shell, event, _, cx| shell.viewer_scrolled(event, cx)))
                .child(image.absolute().inset_0().size_full())
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(30.))
                        .pt(px(6.))
                        .px(px(96.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .bg(shade)
                        .font_family(theme.typography.font_interface.clone())
                        .text_size(theme.typography.ui_small)
                        .line_height(px(19.5))
                        .text_color(white.opacity(title))
                        .child(div().truncate().child(SharedString::from(name))),
                )
                .child(
                    div()
                        .id("image-viewer-close")
                        .absolute()
                        .top(px(6.))
                        .right(px(12.))
                        .size(px(24.))
                        .p(px(4.))
                        .rounded(theme.radius.s)
                        .cursor_default()
                        .hover(move |el| el.bg(hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|shell, _, _, cx| shell.close_viewer(cx)))
                        .child(obsidian_icon(ObsidianIcon::X, px(16.), white)),
                )
                .into_any_element(),
        )
    }

    /// The name of the button of an image under the pointer.
    pub(super) fn image_hovered(&mut self, tip: Option<(Bounds<Pixels>, &'static str)>, cx: &mut Context<Self>) {
        if self.image_tip != tip {
            self.image_tip = tip;
            cx.notify();
        }
    }

    pub(super) fn render_image_tip(&self, theme: &AppTheme) -> Option<impl IntoElement + use<>> {
        let (at, text) = self.image_tip.filter(|_| self.viewer.is_none() && self.popup_menu.is_none())?;
        let tip = render_anchored_tooltip("image-button", text, TooltipPlacement::Bottom, theme);
        Some(div().absolute().left(at.left()).top(at.top()).w(at.size.width).h(at.size.height).child(tip))
    }

    /// Changes an image of the note being edited.
    pub(super) fn change_image(&mut self, tab: usize, change: impl FnOnce(&mut MarkdownEditorState), cx: &mut Context<Self>) {
        let Some(found) = self.layout.find_tab_by_id_mut(tab) else { return };
        let before = found.editor.doc.revision();
        change(&mut found.editor);
        if found.editor.doc.revision() != before {
            self.note_edited(tab, cx);
        }
    }

    pub(super) fn copy_image(&mut self, path: &Path, cx: &mut Context<Self>) {
        let format = match path.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
            "jpg" | "jpeg" => gpui::ImageFormat::Jpeg,
            "webp" => gpui::ImageFormat::Webp,
            "gif" => gpui::ImageFormat::Gif,
            "svg" => gpui::ImageFormat::Svg,
            "bmp" => gpui::ImageFormat::Bmp,
            _ => gpui::ImageFormat::Png,
        };
        match std::fs::read(path) {
            Ok(bytes) => cx.write_to_clipboard(gpui::ClipboardItem::new_image(&gpui::Image::from_bytes(format, bytes))),
            Err(_) => self.notice("Imposible copiar al portapeles", cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_closer_in_tenths_and_ends_where_it_should() {
        assert_eq!([1., 1.2, 1.5].map(|zoom| step(zoom, true)), [1.2, 1.5, 1.8]);
        assert_eq!([1.8, 1.5, 1.].map(|zoom| step(zoom, false)), [1.5, 1.2, 1.]);
        assert_eq!(step(9.5, true), MOST);
        assert!(ease(0.) < 0.001 && ease(1.) > 0.999 && ease(0.5) > 0.7);
    }
}
