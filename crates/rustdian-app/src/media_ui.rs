//! Sound and video, in a tab, in a note or in a card. The controls are our own, with the parts of
//! the application: Obsidian shows those of the browser (Fase 2 spec, «Audio y video»).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Entity, KeyDownEvent, MouseMoveEvent, MouseUpEvent, RenderImage};

use super::popup_menu::MenuItem;
use super::*;
use crate::graph_view::{slider_fraction, slider_track};
use crate::player::{Now, Order, Player, clock};

/// One that is paused and scrolled out of the view stays for a while.
const OUT_OF_VIEW: Duration = Duration::from_secs(10);
/// The bar of a video that plays goes away this long after the pointer moved.
const IDLE: Duration = Duration::from_millis(2500);
const FADE: f32 = 0.15;
const BAR: f32 = 42.;
const SPEEDS: [f64; 8] = [0.25, 0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.];
/// What the arrows move it, in seconds and in parts of the volume.
const STEP: f64 = 5.;
const LOUDER: f64 = 0.1;

pub(super) fn is_media(path: &Path) -> bool {
    is_video(path) || rustdian_core::is_audio_file(path)
}

fn is_video(path: &Path) -> bool {
    path.extension().is_some_and(|known| ["mp4", "webm", "ogv", "mov", "mkv"].iter().any(|ext| known.eq_ignore_ascii_case(ext)))
}

/// Who shows one that is not in its own tab, and what file it had open.
#[derive(Clone, PartialEq)]
struct Holder {
    id: usize,
    file: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Place(f32),
    Volume,
}

pub(super) struct MediaView {
    path: PathBuf,
    holder: Option<Holder>,
    player: Player,
    picture: Option<Arc<RenderImage>>,
    place: Rc<Cell<Bounds<Pixels>>>,
    volume: Rc<Cell<Bounds<Pixels>>>,
    menu: Rc<Cell<Bounds<Pixels>>>,
    held: Option<Held>,
    /// The pointer is on the button of the volume or on its bar.
    louder: bool,
    /// When the pointer last moved over it.
    moved: Option<Instant>,
    seen: Instant,
    ticking: bool,
}

impl MediaView {
    fn new(path: PathBuf, holder: Option<Holder>) -> Self {
        let (player, seen) = (Player::new(&path), Instant::now());
        Self { path, holder, player, picture: None, place: Rc::default(), volume: Rc::default(), menu: Rc::default(), held: None, louder: false, moved: None, seen, ticking: false }
    }
}

/// One in a note or a card.
#[derive(Clone, IntoElement)]
pub(super) struct MediaInside {
    shell: Entity<AppShell>,
    id: usize,
    holder: usize,
    path: PathBuf,
    button: bool,
    /// Fills the room it has, as in a card.
    fills: bool,
}

impl MediaInside {
    // shortcut: the same file twice in a note is the same player; telling them apart needs their place in the text.
    pub fn new((shell, holder): (&Entity<AppShell>, usize), path: PathBuf) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        (holder, &path).hash(&mut hasher);
        // Never the number of a tab.
        let id = hasher.finish() as usize | 1 << (usize::BITS - 1);
        Self { shell: shell.clone(), id, holder, path, button: false, fills: false }
    }

    pub fn with_room(self, button: bool) -> Self {
        Self { button, ..self }
    }

    pub fn filling(self) -> Self {
        Self { fills: true, ..self }
    }
}

impl gpui::RenderOnce for MediaInside {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.shell.clone().update(cx, |shell, cx| {
            let holder = Some(Holder { id: self.holder, file: shell.file_in(self.holder) });
            let media = shell.media.entry(self.id).or_insert_with(|| MediaView::new(self.path.clone(), holder));
            media.seen = Instant::now();
            let theme = cx.global::<AppTheme>().clone();
            let room = if self.button && !is_video(&self.path) { 34. } else { 0. };
            let player = shell.render_media(self.id, self.fills, &theme, window, cx);
            div()
                .w_full()
                .when(self.fills, |el| el.h_full().flex().items_center())
                .pr(px(room))
                // As a line of text, with the room under its baseline.
                .when(!self.fills, |el| el.pb(px(6.)))
                .cursor_default()
                .child(player)
                // The note under it has nothing to do with these.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        })
    }
}

impl AppShell {
    /// The file of a tab or of a preview.
    fn file_in(&self, holder: usize) -> Option<PathBuf> {
        let tab = self.layout.tabs().into_iter().find(|tab| tab.id == holder).or_else(|| self.preview_note(holder))?;
        tab.file_path.clone()
    }

    fn holds(&self, id: usize) -> bool {
        self.layout.tabs().into_iter().any(|tab| tab.id == id) || self.preview_note(id).is_some()
    }

    /// Opens the players of the tabs, and ends those that nobody shows. One that plays goes on
    /// while its note is open, though it is not in sight.
    pub(super) fn sync_media(&mut self, cx: &mut Context<Self>) {
        let tabs = self.layout.tabs().into_iter().filter(|tab| tab.kind == TabKind::Attachment);
        let open: HashMap<usize, PathBuf> = tabs.filter_map(|tab| Some((tab.id, tab.file_path.clone().filter(|path| is_media(path))?))).collect();
        let gone: Vec<usize> = self.media.iter().filter(|(id, media)| match &media.holder {
            None => open.get(id) != Some(&media.path),
            Some(holder) => {
                // Those of the cards are drawn again each time, and are held by a card, not by a tab.
                let left = self.holds(holder.id) && self.file_in(holder.id) != holder.file;
                left || media.seen.elapsed() > OUT_OF_VIEW && (media.player.now().paused || !self.holds(holder.id))
            }
        }).map(|(id, _)| *id).collect();
        for id in gone {
            let picture = self.media.remove(&id).and_then(|media| media.picture);
            if self.media_full == Some(id) {
                self.media_full = None;
            }
            drop_picture(picture, cx);
        }
        for (id, path) in open {
            self.media.entry(id).or_insert_with(|| MediaView::new(path, None));
        }
    }

    fn order_media(&mut self, id: usize, order: Order, cx: &mut Context<Self>) {
        if let Some(media) = self.media.get_mut(&id) {
            media.player.order(order);
            media.moved = Some(Instant::now());
            cx.notify();
        }
    }

    fn toggle_media(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(paused) = self.media.get(&id).map(|media| media.player.now().paused) else { return };
        self.order_media(id, Order::Pause(!paused), cx);
    }

    fn fill_screen_with(&mut self, id: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if self.media_full.is_some() != id.is_some() && window.is_fullscreen() != id.is_some() {
            window.toggle_fullscreen();
        }
        self.media_full = id;
        cx.notify();
    }

    /// The one that takes the keys: the one in the whole screen, the last that was pressed, or that of the tab.
    fn media_with_keys(&self) -> Option<usize> {
        let tab = self.layout.active_tab().map(|tab| tab.id)?;
        let used = self.media_used.filter(|(owner, _)| *owner == tab).map(|(_, id)| id);
        self.media_full.or(used).or(Some(tab)).filter(|id| self.media.contains_key(id))
    }

    pub(super) fn handle_media_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mods = event.keystroke.modifiers;
        let Some(id) = self.media_with_keys() else { return false };
        if mods.modified() || self.popup_menu.is_some() || self.knowledge.filter_focused.is_some() || self.editing_property() {
            return false;
        }
        let now = self.media[&id].player.now();
        let order = match event.keystroke.key.as_str() {
            "space" | "k" => Order::Pause(!now.paused),
            "left" => Order::Seek((now.at - STEP).max(0.)),
            "right" => Order::Seek((now.at + STEP).min(now.length)),
            "home" => Order::Seek(0.),
            "end" => Order::Seek(now.length),
            "up" => Order::Volume((now.volume + LOUDER).min(1.)),
            "down" => Order::Volume((now.volume - LOUDER).max(0.)),
            "m" => Order::Mute(!now.muted),
            "f" if now.shape.is_some() => {
                self.fill_screen_with(self.media_full.is_none().then_some(id), window, cx);
                return true;
            }
            "escape" if self.media_full.is_some() => {
                self.fill_screen_with(None, window, cx);
                return true;
            }
            _ => return false,
        };
        self.order_media(id, order, cx);
        true
    }

    /// Follows the pointer that holds one of the bars.
    fn slide_media(&mut self, id: usize, held: Held, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(media) = self.media.get_mut(&id) else { return };
        let order = match held {
            Held::Place(_) => {
                let part = slider_fraction(media.place.get(), position);
                media.held = Some(Held::Place(part));
                Order::Seek(f64::from(part) * media.player.now().length)
            }
            Held::Volume => {
                media.held = Some(held);
                let part = f64::from(slider_fraction(media.volume.get(), position));
                if media.player.now().muted {
                    media.player.order(Order::Mute(false));
                }
                Order::Volume(part)
            }
        };
        self.order_media(id, order, cx);
    }

    /// In its own tab.
    pub(super) fn render_media_tab(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let shell = cx.entity();
        div()
            .id(("media-tab", id))
            .flex_1()
            .min_h_0()
            .w_full()
            .px(px(12.))
            .pt(px(12.))
            .pb(px(32.))
            .child(MediaTab { shell, id })
            .scrollable(&scroll_handle(("media-tab", id), cx), theme)
            .into_any_element()
    }

    /// Over everything, in the whole screen.
    pub(super) fn render_full_media(&mut self, theme: &AppTheme, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.media_full?;
        if !window.is_fullscreen() && self.media.get(&id).is_some_and(|media| media.moved.is_none_or(|moved| moved.elapsed() > IDLE)) {
            // The window left it by itself.
            self.media_full = None;
            return None;
        }
        let player = self.render_media(id, true, theme, window, cx);
        Some(div().absolute().inset_0().occlude().bg(gpui::black()).flex().items_center().child(player).into_any_element())
    }

    fn render_media(&mut self, id: usize, fills: bool, theme: &AppTheme, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(media) = self.media.get_mut(&id) else { return div().into_any_element() };
        let now = media.player.now();
        if media.player.is_busy() {
            if now.shape.is_some() || !now.loaded || now.seeking {
                window.request_animation_frame();
            } else if !media.ticking {
                media.ticking = true;
                cx.spawn(async move |shell, cx| {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(media) = shell.media.get_mut(&id) {
                            media.ticking = false;
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        if let Some(error) = &now.failed {
            let text = format!("No se pudo reproducir «{}»: {error}.", media.path.file_name().unwrap_or_default().to_string_lossy());
            return div().w_full().text_center().text_size(theme.typography.ui_small).text_color(theme.colors.text_muted).child(text).into_any_element();
        }
        let video = if now.loaded { now.shape.is_some() } else { is_video(&media.path) };
        let press = cx.listener(move |shell: &mut Self, _: &MouseDownEvent, _, _| shell.media_used = shell.layout.active_tab().map(|tab| (tab.id, id)));
        if !video {
            let bar = self.render_media_bar(id, &now, false, theme, cx);
            return div().id(("media", id)).w_full().capture_any_mouse_down(press).child(bar).into_any_element();
        }
        if let Some(fresh) = media.player.picture() {
            let (width, height) = fresh.size;
            let image = image::RgbaImage::from_raw(width.into(), height.into(), fresh.pixels);
            let image = image.map(|image| Arc::new(RenderImage::new(vec![image::Frame::new(image)])));
            let old = std::mem::replace(&mut media.picture, image);
            drop_picture(old, cx);
        }
        let media = &self.media[&id];
        let shape = now.shape.unwrap_or((640., 360.));
        let idle = media.moved.is_none_or(|moved| moved.elapsed() > IDLE);
        let shown = now.paused || media.held.is_some() || !idle || self.menu_opened_by("media-more");
        let room = {
            let shared = cx.entity();
            // What is drawn has the pixels it takes, and never more than the video.
            canvas(
                move |bounds, window, cx| {
                    let scale = f64::from(window.scale_factor());
                    let (wide, tall) = (f64::from(f32::from(bounds.size.width)) * scale, f64::from(f32::from(bounds.size.height)) * scale);
                    let fit = (wide / shape.0).min(tall / shape.1).min(1.);
                    let side = |length: f64| ((length * fit).round().clamp(2., 8192.)) as u16;
                    if wide >= 1. && tall >= 1. && let Some(media) = shared.read(cx).media.get(&id) {
                        media.player.draw_in(side(shape.0), side(shape.1));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };
        let picture = self.media[&id].picture.clone().map(|picture| {
            use gpui::StyledImage;
            gpui::img(gpui::ImageSource::Render(picture)).size_full().object_fit(gpui::ObjectFit::Contain)
        });
        let bar = self.render_media_bar(id, &now, true, theme, cx);
        let bar = div().absolute().left(px(8.)).right(px(8.)).bottom(px(8.)).child(bar);
        let bar = if shown {
            bar.into_any_element()
        } else {
            let animation = gpui::Animation::new(Duration::from_secs_f32(FADE));
            bar.with_animation(("media-fade", id), animation, |bar, past| bar.opacity(1. - past)).into_any_element()
        };
        let ratio = (shape.0 / shape.1) as f32;
        let frame = div()
            .id(("media", id))
            .relative()
            .bg(gpui::black())
            .overflow_hidden()
            .map(|mut el| {
                if fills {
                    return el.size_full();
                }
                el.style().aspect_ratio = Some(ratio);
                el.w_full().max_w(px(shape.0 as f32)).mx_auto()
            })
            .capture_any_mouse_down(press)
            .on_mouse_move(cx.listener(move |shell, _: &MouseMoveEvent, _, cx| {
                if let Some(media) = shell.media.get_mut(&id) {
                    media.moved = Some(Instant::now());
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(move |shell, over: &bool, _, cx| {
                if let Some(media) = shell.media.get_mut(&id).filter(|_| !*over) {
                    media.moved = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, window, cx| {
                if event.click_count() == 2 {
                    shell.fill_screen_with(shell.media_full.is_none().then_some(id), window, cx);
                }
                // The second press of two takes back what the first did.
                shell.toggle_media(id, cx);
            }))
            .child(room)
            .children(picture)
            .child(bar);
        frame.into_any_element()
    }

    /// The bar with the buttons, 42 px tall as the one of a sound in Obsidian.
    fn render_media_bar(&self, id: usize, now: &Now, video: bool, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let media = &self.media[&id];
        let hover = colors.background_modifier_hover;
        let button = |key: &'static str, icon: ObsidianIcon, on: bool| {
            let color = if on { colors.icon_color } else { colors.text_faint };
            div()
                .id((key, id))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded(theme.radius.s)
                .when(on, |el| el.cursor_pointer().hover(move |el| el.bg(hover)))
                .child(obsidian_icon(icon, px(16.), color))
        };
        let slide = |key: &'static str, held: Held, fraction: f32, drawn: Rc<Cell<Bounds<Pixels>>>, cx: &mut Context<Self>| {
            let (shell, holds) = (cx.entity(), media.held.is_some_and(|now| std::mem::discriminant(&now) == std::mem::discriminant(&held)));
            // The pointer goes on moving it out of the bar.
            let follow = canvas(|_, _, _| {}, move |_, _, window, _| {
                if !holds {
                    return;
                }
                let moved = shell.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture && event.dragging() {
                        moved.update(cx, |shell, cx| shell.slide_media(id, held, event.position, cx));
                    }
                });
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        shell.update(cx, |shell, cx| {
                            if let Some(media) = shell.media.get_mut(&id) {
                                media.held = None;
                                cx.notify();
                            }
                        });
                    }
                });
            });
            div()
                .id((key, id))
                .relative()
                .h(px(26.))
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.slide_media(id, held, event.position, cx);
                }))
                .child(slider_track(fraction, drawn, theme))
                .child(follow.absolute().size_0())
        };
        let part = match media.held {
            Some(Held::Place(part)) => part,
            _ if now.length > 0. => (now.at / now.length).clamp(0., 1.) as f32,
            _ => 0.,
        };
        let at = if let Some(Held::Place(part)) = media.held { f64::from(part) * now.length } else { now.at };
        let volume = if now.muted { 0. } else { now.volume as f32 };
        let play = button("media-play", if now.paused { ObsidianIcon::Play } else { ObsidianIcon::Pause }, true)
            .on_click(cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                shell.toggle_media(id, cx);
            }));
        let muted = now.muted;
        let mute = button("media-mute", if volume == 0. || !now.sound { ObsidianIcon::VolumeX } else { ObsidianIcon::VolumeTwo }, now.sound)
            .when(now.sound, |el| el.on_click(cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                shell.order_media(id, Order::Mute(!muted), cx);
            })));
        let loud = (now.sound && (media.louder || media.held == Some(Held::Volume))).then(|| slide("media-volume", Held::Volume, volume, media.volume.clone(), cx).w(px(70.)));
        let sound = div().id(("media-sound", id)).flex().flex_none().items_center().gap(px(6.)).children(loud).child(mute).on_hover(cx.listener(move |shell, over: &bool, _, cx| {
            if let Some(media) = shell.media.get_mut(&id) {
                media.louder = *over;
                cx.notify();
            }
        }));
        let full = video.then(|| {
            let icon = if self.media_full.is_some() { ObsidianIcon::Minimize2 } else { ObsidianIcon::Maximize };
            button("media-full", icon, true).on_click(cx.listener(move |shell, _, window, cx| {
                cx.stop_propagation();
                shell.fill_screen_with(shell.media_full.is_none().then_some(id), window, cx);
            }))
        });
        let (drawn, speed) = (media.menu.clone(), now.speed);
        let measured = drawn.clone();
        let more = button("media-more", ObsidianIcon::Gauge, true)
            .child(canvas(move |bounds, _, _| measured.set(bounds), |_, _, _, _| {}).absolute().size_full())
            .relative()
            .on_click(cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                let speeds = SPEEDS.map(|known| {
                    let name = if known == 1. { "Normal".to_owned() } else { format!("{known}×").replace('.', ",") };
                    Some(MenuItem::new(name, None, move |shell, _, cx| shell.order_media(id, Order::Speed(known), cx)).checked(known == speed))
                });
                let title = Some(MenuItem::title("Velocidad de reproducción"));
                shell.show_menu_below("media-more", drawn.get(), [title].into_iter().chain(speeds).collect(), cx);
            }));
        let mut times = div().flex_none().whitespace_nowrap().child(format!("{} / {}", clock(at), clock(now.length)));
        // With digits of one width the bar does not move with each second.
        times.text_style().get_or_insert_default().font_features = Some(gpui::FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
        div()
            .id(("media-bar", id))
            .w_full()
            .h(px(BAR))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border)
            .bg(if video { colors.background_secondary } else { colors.background_primary_alt })
            .text_size(theme.typography.ui_small)
            .line_height(px(16.9))
            .text_color(colors.text_muted)
            .cursor_default()
            // A press on the bar is not one on the video.
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(play)
            .child(times)
            .child(slide("media-place", Held::Place(part), part, media.place.clone(), cx).flex_1().min_w_0())
            .child(sound)
            .children(full)
            .child(more)
            .into_any_element()
    }
}

/// That of a tab, which is drawn with the window at hand.
#[derive(IntoElement)]
struct MediaTab {
    shell: Entity<AppShell>,
    id: usize,
}

impl gpui::RenderOnce for MediaTab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        self.shell.update(cx, |shell, cx| shell.render_media(self.id, false, &theme, window, cx))
    }
}

/// Frees it once the window is not in use.
fn drop_picture(picture: Option<Arc<RenderImage>>, cx: &mut Context<AppShell>) {
    if let Some(picture) = picture {
        cx.defer(move |cx| cx.drop_image(picture, None));
    }
}
