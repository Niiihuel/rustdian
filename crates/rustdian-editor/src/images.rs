//! Images between the words of a note: how big they are, and what the keys and the pointer do with
//! them while it is edited (Fase 3 spec, §5.4.1).

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Hsla, ImgResourceLoader, KeyDownEvent, Pixels, Point, RenderImage, Resource, Size,
    TransformationMatrix, Window, fill, point, size,
};
use rustdian_theme::{AppTheme, ObsidianIcon};

use crate::zoom::{px, unzoomed};

use crate::controls::Control;
use crate::editor_view::{EditorKeyAction, MarkdownEditorState};
use crate::lines::{EditorClick, Line, PaintedLine, Shared};
use crate::reading::embed_at;

/// The least that dragging its corner leaves, and what a press of `+` or `-` adds or takes away.
const LEAST: f32 = 20.;
const STEP: f32 = 25.;
/// Under this width the buttons only show when it is selected.
const SMALL: f32 = 80.;
const FADE: Duration = Duration::from_millis(70);
/// When the moving ones started.
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The slot of its line, and which one of the line it is.
pub type ImageId = (usize, usize);

#[derive(Clone)]
pub(crate) struct InlineImage {
    /// Its source in the line.
    pub range: Range<usize>,
    pub path: Arc<Path>,
    /// What comes after `|`: the width, or both sizes.
    pub sizes: (Option<f32>, Option<f32>),
    pub selected: bool,
    pub resizing: bool,
    /// Written as `<img>`: drawn without corners nor buttons, on the baseline.
    pub html: bool,
    /// Its width as a part of that of the line.
    pub share: Option<f32>,
    /// A control of HTML instead of a picture.
    pub control: Option<Rc<Control>>,
}

/// Where a press on an image goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ImagePart {
    /// Opens the viewer.
    View,
    Edit,
    Corner,
    /// The image itself while editing.
    Body,
}

/// An image that was drawn, for the viewer.
pub struct ImageView {
    pub id: ImageId,
    pub path: PathBuf,
    pub name: String,
    pub bounds: Bounds<Pixels>,
}

/// The image with the attention of the editor.
#[derive(Clone, Copy)]
pub(crate) struct ImageFocus {
    /// Bytes of the note before it and after it.
    before: usize,
    after: usize,
    /// Its source is being edited; otherwise it is selected, until the note or the caret change.
    open: bool,
    revision: u64,
    head: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct ImageResize {
    start: usize,
    from: Point<Pixels>,
    ratio: f32,
    most: f32,
    width: Option<f32>,
}

/// `100` or `100x50`, as written after `|`.
pub(crate) fn sizes_of(text: &str) -> Option<(f32, Option<f32>)> {
    let number = |text: &str| Some(text.trim()).filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))?.parse::<f32>().ok();
    match text.split_once('x') {
        Some((width, height)) => Some((number(width)?, Some(number(height)?))),
        None => Some((number(text)?, None)),
    }
}

/// The source of an image with another width, or without one. Inside a table `|` is written `\|`.
fn sized(source: &str, width: Option<u32>, in_table: bool) -> Option<String> {
    let bar = if in_table { "\\|" } else { "|" };
    let width = width.map(|width| width.to_string());
    let resize = |text: &str| {
        let (kept, last) = text.rsplit_once('|').map_or((None, text), |(kept, last)| (Some(kept.trim_end_matches('\\')), last));
        let kept = if last.is_empty() || sizes_of(last).is_some() { kept } else { Some(text) };
        kept.into_iter().map(str::to_owned).chain(width.clone()).collect::<Vec<_>>().join(bar)
    };
    if let Some(inner) = source.strip_prefix("![[").and_then(|rest| rest.strip_suffix("]]")) {
        let (target, alias) = inner.split_once('|').unwrap_or((inner, ""));
        let alias = resize(alias);
        let alias = if alias.is_empty() { alias } else { format!("{bar}{alias}") };
        return Some(format!("![[{}{alias}]]", target.trim_end_matches('\\')));
    }
    let (alt, target) = source.strip_prefix("![")?.split_once("](")?;
    Some(format!("![{}]({target}", resize(alt)))
}

/// Where the address is in the source of an image, and what comes after `|` (or the text of `![text](address)`).
fn segments(source: &str) -> Option<(Range<usize>, Range<usize>)> {
    if source.starts_with("![[") {
        let end = source.len() - 2;
        let bar = source.find('|').unwrap_or(end);
        let target = 3..source[..bar].trim_end_matches('\\').len();
        return Some((target, (bar + 1).min(end)..end));
    }
    let middle = source.find("](")?;
    Some((middle + 2..source.len() - 1, 2..middle))
}

impl InlineImage {
    /// Its size in a line that leaves it `most` pixels; nothing until it is loaded.
    pub fn size(&self, natural: Option<Size<f32>>, most: Pixels) -> Size<Pixels> {
        let Some(natural) = natural.filter(|natural| natural.width > 0.) else { return Size::default() };
        let most = unzoomed(most).max(0.);
        let ratio = natural.width / natural.height.max(1.);
        // Only `<img>` can have the height alone.
        let written = self.share.map(|share| share * most).or(self.sizes.0).or(self.sizes.1.map(|height| height * ratio));
        let width = written.unwrap_or(natural.width).min(most);
        size(px(width), px(self.sizes.1.unwrap_or(width * natural.height / natural.width)))
    }
}

impl Shared {
    /// Asks for the images of some lines; the view is drawn again when they arrive.
    pub fn load_images<'a>(&self, lines: impl Iterator<Item = &'a Line>, window: &mut Window, cx: &mut App) {
        for image in lines.flat_map(|line| line.images.iter().chain(&line.below)).filter(|image| image.control.is_none()) {
            if let Some(Ok(loaded)) = window.use_asset::<ImgResourceLoader>(&Resource::Path(image.path.clone()), cx) {
                self.images.borrow_mut().insert(image.path.clone(), loaded);
            }
        }
    }

    pub fn natural_size(&self, image: &InlineImage) -> Option<Size<f32>> {
        let loaded = self.images.borrow().get(&image.path)?.size(0);
        // GPUI draws the vector ones at twice their size.
        let scale = if image.path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) { 0.5 } else { 1. };
        Some(size(i32::from(loaded.width) as f32 * scale, i32::from(loaded.height) as f32 * scale))
    }

    pub fn paint_image(&self, image: &InlineImage, bounds: Bounds<Pixels>, theme: &AppTheme, window: &mut Window) {
        let Some(loaded) = self.images.borrow().get(&image.path).cloned() else { return };
        let radius = px(if image.selected { 8. } else if image.html { 0. } else { 4. });
        let frame = frame_now(&loaded, window);
        let _ = window.paint_image(bounds, radius.into(), loaded, frame, false);
        if image.selected {
            for (inset, color) in [(px(0.), theme.colors.text_muted), (px(2.), theme.colors.background_primary)] {
                let ring = gpui::outline(bounds.dilate(-inset), color, gpui::BorderStyle::Solid);
                window.paint_quad(ring.corner_radii(radius - inset).border_widths(px(2.)));
            }
        }
    }

    /// The buttons over an image and the mark of its corner.
    pub fn paint_image_controls(&self, id: ImageId, image: &InlineImage, bounds: Bounds<Pixels>, theme: &AppTheme, window: &mut Window, cx: &mut App) {
        let parts = parts(bounds);
        let hot = self.hot.get();
        let over = parts.iter().any(|(_, part)| hot == Some(*part));
        let shown = image.selected || image.resizing || (over && bounds.size.width >= px(SMALL));
        let mut fades = self.fades.borrow_mut();
        if !shown && !fades.contains_key(&id) && !over {
            return;
        }
        let long_ago = || Instant::now().checked_sub(FADE).unwrap_or_else(Instant::now);
        let fade = fades.entry(id).or_insert_with(|| (false, long_ago()));
        if fade.0 != shown {
            *fade = (shown, Instant::now());
        }
        let past = (fade.1.elapsed().as_secs_f32() / FADE.as_secs_f32()).min(1.);
        // `ease-out`.
        let eased = 1. - (1. - past).powi(2);
        let opacity = if shown { eased } else { 1. - eased };
        if past < 1. {
            window.request_animation_frame();
        } else if !shown {
            fades.remove(&id);
        }
        drop(fades);
        let colors = &theme.colors;
        if over || image.resizing {
            paint_corner(bounds, if image.resizing { colors.text_accent } else { colors.text_muted }, window);
        }
        if opacity > 0. {
            let zoom = parts[0].1;
            let around = Bounds { origin: zoom.origin - point(px(2.), px(2.)), size: size(px(62.), px(28.)) };
            window.paint_quad(fill(around, colors.background_primary.opacity(0.8 * opacity)).corner_radii(theme.radius.s + px(2.)));
            for ((_, button), icon) in parts.iter().zip([ObsidianIcon::ZoomIn, ObsidianIcon::CodeTwo]) {
                if hot == Some(*button) {
                    let color = colors.background_modifier_hover;
                    window.paint_quad(fill(*button, color.opacity(opacity)).corner_radii(theme.radius.s));
                }
                let place = Bounds { origin: button.origin + point(px(6.), px(4.)), size: size(px(16.), px(16.)) };
                let _ = window.paint_svg(place, icon.path().into(), TransformationMatrix::unit(), colors.text_normal.opacity(opacity), cx);
            }
        }
    }
}

/// Two sides of 10 px and a small round corner, 6 px from the edges.
fn paint_corner(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let mark = Bounds { origin: bounds.bottom_right() - point(px(16.), px(16.)), size: size(px(10.), px(10.)) };
    let mut quad = gpui::outline(mark, color, gpui::BorderStyle::Solid);
    quad.border_widths = gpui::Edges { bottom: px(2.), right: px(2.), ..Default::default() };
    quad.corner_radii = gpui::Corners { bottom_right: px(4.), ..Default::default() };
    window.paint_quad(quad);
}

/// What can be pressed on an image that is being edited: what is first is on top.
fn parts(bounds: Bounds<Pixels>) -> [(ImagePart, Bounds<Pixels>); 4] {
    let button = |right: f32| Bounds { origin: point(bounds.right() - px(right), bounds.top() + px(10.)), size: size(px(28.), px(24.)) };
    let corner = Bounds { origin: bounds.bottom_right() - point(px(30.), px(30.)), size: size(px(30.), px(30.)) };
    [(ImagePart::View, button(68.)), (ImagePart::Edit, button(38.)), (ImagePart::Corner, corner), (ImagePart::Body, bounds)]
}

/// The frame of a moving image that goes now.
fn frame_now(image: &RenderImage, window: &mut Window) -> usize {
    let count = image.frame_count();
    if count < 2 {
        return 0;
    }
    window.request_animation_frame();
    let delays: Vec<Duration> = (0..count).map(|at| Duration::from(image.delay(at)).max(Duration::from_millis(20))).collect();
    let whole: Duration = delays.iter().sum();
    let mut left = STARTED.elapsed().as_millis() % whole.as_millis().max(1);
    delays.iter().position(|delay| {
        let here = left < delay.as_millis();
        left = left.saturating_sub(delay.as_millis());
        here
    }).unwrap_or(0)
}

impl PaintedLine {
    /// The images of the line, by their place in `Line::images`.
    pub fn image_boxes(&self) -> Vec<(usize, Bounds<Pixels>)> {
        self.laid.image_places().map(|(at, origin, size)| (at, Bounds { origin: (self.origin + origin).map(|at| at.round()), size })).collect()
    }

    /// Presses on its images.
    pub fn image_targets(&self) -> Vec<(Bounds<Pixels>, EditorClick)> {
        let mut out = Vec::new();
        for (at, bounds) in self.image_boxes() {
            let id = (self.line.slot, at);
            if self.line.images[at].control.is_some() || self.line.images[at].html && !self.line.reading {
                continue;
            }
            if self.line.reading {
                out.push((bounds, EditorClick::Image(ImagePart::View, id)));
                continue;
            }
            let image = &self.line.images[at];
            let buttons = image.selected || bounds.size.width >= px(SMALL);
            let parts = parts(bounds).into_iter().filter(|(part, _)| buttons || matches!(part, ImagePart::Corner | ImagePart::Body));
            out.extend(parts.map(|(part, place)| (place, EditorClick::Image(part, id))));
        }
        out
    }
}

impl MarkdownEditorState {
    /// The images that were drawn, in the order of the note.
    pub fn images(&self) -> Vec<ImageView> {
        let painted = self.shared.painted.borrow();
        let editing = painted.iter().any(|line| !line.line.reading);
        let lines = painted.iter().filter(|line| line.line.reading != editing);
        lines.flat_map(|line| line.image_boxes().into_iter().filter(move |(at, _)| line.line.images[*at].control.is_none() && (!editing || !line.line.images[*at].html)).map(move |(at, bounds)| {
            let image = &line.line.images[at];
            let file = image.path.file_name().unwrap_or_default().to_string_lossy();
            let source = &line.line.text[image.range.clone()];
            let alias = segments(source).map_or("", |(_, alias)| &source[alias]);
            let words = if sizes_of(alias).is_some() { "" } else { alias.rsplit_once('|').filter(|(_, last)| sizes_of(last).is_some()).map_or(alias, |(words, _)| words) };
            let name = if words.is_empty() { file.into_owned() } else { words.to_owned() };
            ImageView { id: (line.line.slot, at), path: image.path.to_path_buf(), name, bounds }
        })).collect()
    }

    /// Bytes of the note where an image is, if nothing changed since it was drawn.
    fn image_range(&self, id: ImageId) -> Option<Range<usize>> {
        self.shown_images().into_iter().find(|(known, _)| *known == id).map(|(_, range)| range)
    }

    fn shown_images(&self) -> Vec<(ImageId, Range<usize>)> {
        let painted = self.shared.painted.borrow();
        let lines = painted.iter().filter(|line| !line.line.reading);
        let ranges = lines.flat_map(|line| line.line.images.iter().enumerate().map(move |(at, image)| {
            ((line.line.slot, at), line.line.start + image.range.start..line.line.start + image.range.end)
        }));
        ranges.filter(|(_, range)| self.source(range).is_some_and(|source| embed_at(&source).is_some_and(|(.., len)| len == source.len()))).collect()
    }

    fn source(&self, range: &Range<usize>) -> Option<String> {
        (range.end <= self.doc.char_to_byte(self.doc.len_chars())).then(|| self.doc.slice(self.chars(range)))
    }

    fn chars(&self, range: &Range<usize>) -> Range<usize> {
        self.doc.byte_to_char(range.start)..self.doc.byte_to_char(range.end)
    }

    fn focused(&self, open: bool) -> Option<Range<usize>> {
        let focus = self.image.filter(|focus| focus.open == open && !self.doc.has_several())?;
        let range = focus.before..self.doc.char_to_byte(self.doc.len_chars()).checked_sub(focus.after)?;
        let (from, to) = self.doc.selection_range();
        let inside = self.doc.char_to_byte(from) >= range.start && self.doc.char_to_byte(to) <= range.end;
        let same = (focus.revision, focus.head) == (self.doc.revision(), self.doc.head()) && !self.doc.has_selection();
        (range.start < range.end && if open { inside } else { same }).then_some(range)
    }

    pub(crate) fn selected_image(&self) -> Option<Range<usize>> {
        self.focused(false)
    }

    /// The image whose source is being edited.
    pub(crate) fn open_image(&self) -> Option<Range<usize>> {
        self.focused(true)
    }

    fn focus_image(&mut self, range: &Range<usize>, open: bool) {
        let after = self.doc.char_to_byte(self.doc.len_chars()) - range.end;
        self.image = Some(ImageFocus { before: range.start, after, open, revision: self.doc.revision(), head: self.doc.head() });
    }

    fn select_image(&mut self, range: &Range<usize>) {
        self.doc.set_cursor_char(self.doc.byte_to_char(range.start), false);
        self.focus_image(range, false);
    }

    /// Shows the source with its address selected, or what comes after `|`.
    fn edit_image(&mut self, range: &Range<usize>, alias: bool) {
        let Some((url, text)) = self.source(range).and_then(|source| segments(&source)) else { return };
        let part = if alias { text } else { url };
        let part = self.chars(&(range.start + part.start..range.start + part.end));
        self.doc.set_cursor_char(part.start, false);
        self.doc.set_cursor_char(part.end, true);
        self.focus_image(range, true);
    }

    /// Writes the width after `|`. Returns whether that changed the note.
    fn size_image(&mut self, range: &Range<usize>, width: Option<f32>) -> bool {
        let in_table = self.syntax.blocks.iter().any(|block| block.kind == crate::BlockKind::Table && block.lines.contains(&self.doc.line_of_byte(range.start)));
        let Some(source) = self.source(range) else { return false };
        let Some(new) = sized(&source, width.map(|width| width.round() as u32), in_table).filter(|new| *new != source) else { return false };
        let selected = self.selected_image().as_ref() == Some(range);
        self.doc.replace_range(self.chars(range), &new);
        if selected {
            self.select_image(&(range.start..range.start + new.len()));
        }
        true
    }

    /// Changes the width by a step, to the next multiple of it.
    fn step_image(&mut self, range: &Range<usize>, grow: bool) -> bool {
        let Some((width, most)) = self.shown_width(range) else { return false };
        let next = if grow { (width / STEP).floor() + 1. } else { (width / STEP).ceil() - 1. } * STEP;
        self.size_image(range, Some(next.min(most).max(LEAST)))
    }

    fn shown_width(&self, range: &Range<usize>) -> Option<(f32, f32)> {
        let (slot, at) = self.shown_images().into_iter().find(|(_, known)| known == range)?.0;
        let painted = self.shared.painted.borrow();
        let line = painted.iter().find(|line| line.line.slot == slot)?;
        let bounds = line.image_boxes().into_iter().find(|(known, _)| *known == at)?.1;
        Some((unzoomed(bounds.size.width), painted.iter().filter(|line| !line.line.reading).map(|line| unzoomed(line.width)).fold(0., f32::max)))
    }

    /// Rings an image while its menu is open; the caret stays where it is.
    pub fn mark_image(&mut self, range: &Range<usize>) {
        self.marked = Some((range.clone(), self.doc.revision()));
    }

    /// The image with a ring: the selected one, or that of the open menu.
    pub(crate) fn ringed_image(&self, menu: bool) -> Option<Range<usize>> {
        let marked = self.marked.as_ref().filter(|(_, revision)| menu && *revision == self.doc.revision());
        marked.map(|(range, _)| range.clone()).or_else(|| self.selected_image())
    }

    /// The button of an image at a point, and what it does.
    pub fn image_button(&self, position: Point<Pixels>) -> Option<(Bounds<Pixels>, ImagePart)> {
        let painted = self.shared.painted.borrow();
        let targets = painted.iter().filter(|line| !line.line.reading).flat_map(PaintedLine::image_targets);
        let mut under = targets.filter(|(bounds, _)| bounds.contains(&position)).filter_map(|(bounds, click)| if let EditorClick::Image(part, _) = click { Some((bounds, part)) } else { None });
        under.next().filter(|(_, part)| matches!(part, ImagePart::View | ImagePart::Edit))
    }

    /// Takes a press on an image; what is left for the application is to open the viewer.
    pub(crate) fn press_image(&mut self, part: ImagePart, id: ImageId, clicks: usize) -> Option<EditorClick> {
        let range = self.image_range(id)?;
        match part {
            ImagePart::View => return Some(EditorClick::Image(part, id)),
            ImagePart::Edit => {
                self.select_image(&range);
                self.edit_image(&range, false);
            }
            ImagePart::Corner if clicks > 1 => {
                self.resizing = None;
                return self.size_image(&range, None).then_some(EditorClick::Changed);
            }
            ImagePart::Corner => {
                let bounds = self.images().into_iter().find(|image| image.id == id)?.bounds;
                let most = self.shown_width(&range)?.1;
                let ratio = bounds.size.width / bounds.size.height.max(px(1.));
                self.resizing = Some(ImageResize { start: range.start, from: bounds.origin, ratio, most, width: None });
            }
            ImagePart::Body if self.selected_image().as_ref() == Some(&range) => return Some(EditorClick::Image(ImagePart::View, id)),
            ImagePart::Body => self.select_image(&range),
        }
        None
    }

    /// Follows the pointer with the corner of an image; `false` if none is being resized.
    pub(crate) fn drag_corner(&mut self, position: Point<Pixels>) -> bool {
        let Some(resize) = &mut self.resizing else { return false };
        let away = position - resize.from;
        let width = unzoomed(away.x.abs()).max(unzoomed(away.y.abs()) * resize.ratio);
        resize.width = Some(width.min(resize.most).max(LEAST).round());
        true
    }

    /// Writes the size that dragging left. Returns whether the note changed.
    pub(crate) fn drop_corner(&mut self) -> bool {
        let Some(ImageResize { start, width: Some(width), .. }) = self.resizing.take() else { return false };
        let range = self.shown_images().into_iter().find(|(_, range)| range.start == start).map(|(_, range)| range);
        range.is_some_and(|range| self.size_image(&range, Some(width)))
    }

    /// The width that dragging gives now to the image that starts at a byte.
    pub(crate) fn dragged_width(&self, start: usize) -> Option<f32> {
        self.resizing.filter(|resize| resize.start == start)?.width
    }

    /// The image under a right click: its place in the note, its file and whether it has a size written.
    pub fn image_view_at(&self, position: Point<Pixels>) -> Option<ImageView> {
        self.images().into_iter().find(|image| image.bounds.contains(&position))
    }

    pub fn image_at(&self, position: Point<Pixels>) -> Option<(Range<usize>, PathBuf, bool)> {
        let view = self.image_view_at(position)?;
        let range = self.image_range(view.id)?;
        let sized = embed_at(&self.source(&range)?).is_some_and(|(_, sizes, _)| sizes.0.is_some());
        Some((range, view.path, sized))
    }

    pub fn reset_image(&mut self, range: &Range<usize>) -> bool {
        self.size_image(range, None)
    }

    pub fn remove_image(&mut self, range: &Range<usize>) {
        self.replace_image(range, "");
    }

    /// Puts another text where an image was.
    pub fn replace_image(&mut self, range: &Range<usize>, text: &str) {
        // The note may have changed since the image was pressed.
        if self.source(range).is_some_and(|source| embed_at(&source).is_some_and(|(.., len)| len == source.len())) {
            self.doc.replace_range(self.chars(range), text);
        }
    }

    /// What follows `|` in an image, with the bar.
    pub fn image_alias(&self, range: &Range<usize>) -> String {
        let source = self.source(range).unwrap_or_default();
        segments(&source).map(|(_, alias)| source[alias].to_owned()).unwrap_or_default()
    }

    /// Keys on an image or next to it; `None` leaves them to the editor.
    pub(crate) fn image_key(&mut self, event: &KeyDownEvent, cx: &mut App) -> Option<EditorKeyAction> {
        let (key, mods) = (event.keystroke.key.as_str(), &event.keystroke.modifiers);
        let accel = mods.control || mods.platform;
        let plain = !accel && !mods.alt && !mods.shift;
        let (moved, changed) = (Some(EditorKeyAction::CursorMoved), Some(EditorKeyAction::TextChanged));
        if let Some(range) = self.selected_image() {
            if accel && !mods.alt && !mods.shift && matches!(key, "c" | "x") {
                cx.write_to_clipboard(ClipboardItem::new_string(self.source(&range)?));
                if key == "c" {
                    return moved;
                }
                self.remove_image(&range);
                return changed;
            }
            if !accel && !mods.alt && let Some(sign @ ("+" | "=" | "-" | "0")) = event.keystroke.key_char.as_deref() {
                let done = if sign == "0" { self.size_image(&range, None) } else { self.step_image(&range, sign != "-") };
                return if done { changed } else { moved };
            }
            match key {
                "right" | "left" if plain => {
                    let at = if key == "right" { range.end } else { range.start };
                    self.doc.set_cursor_char(self.doc.byte_to_char(at), false);
                    self.image = None;
                }
                "enter" if plain => self.edit_image(&range, false),
                "tab" if plain => self.edit_image(&range, true),
                "space" if plain => {
                    let id = self.shown_images().into_iter().find(|(_, known)| *known == range)?.0;
                    return Some(EditorKeyAction::ViewImage(id));
                }
                "backspace" | "delete" => {
                    self.remove_image(&range);
                    return changed;
                }
                _ => return None,
            }
            return moved;
        }
        if let Some(range) = self.open_image() {
            let (from, to) = self.doc.selection_range();
            let at_edge = from == to && [range.start, range.end].contains(&self.doc.char_to_byte(from));
            if plain && (key == "escape" || (key == "enter" && !at_edge)) {
                self.select_image(&range);
                return moved;
            }
            return None;
        }
        if self.doc.has_selection() || self.doc.has_several() {
            return None;
        }
        let forward = matches!(key, "right" | "delete");
        if !(forward || matches!(key, "left" | "backspace")) || mods.shift {
            return None;
        }
        let head = self.doc.char_to_byte(self.doc.head());
        let (_, range) = self.shown_images().into_iter().find(|(_, range)| head == if forward { range.start } else { range.end })?;
        if matches!(key, "delete" | "backspace") {
            self.remove_image(&range);
            return changed;
        }
        if !plain {
            return None;
        }
        self.focus_image(&range, false);
        moved
    }

    /// The caret does not stay inside the source of an image that is drawn. `before`: where it came from.
    pub(crate) fn leave_images(&mut self, before: usize) {
        if self.doc.has_several() {
            return;
        }
        let head = self.doc.char_to_byte(self.doc.head());
        let open = self.open_image();
        let inside = self.shown_images().into_iter().find(|(_, range)| range.start < head && head < range.end && open.as_ref() != Some(range));
        if let Some((_, range)) = inside {
            let to = if self.doc.head() < before { range.start } else { range.end };
            self.doc.set_cursor_char(self.doc.byte_to_char(to), self.doc.has_selection());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_written_after_the_name() {
        let cases = [
            ("![[a.png]]", Some(120), "![[a.png|120]]"),
            ("![[a.png|300]]", Some(120), "![[a.png|120]]"),
            ("![[a.png|300x40]]", None, "![[a.png]]"),
            ("![[a.png|foto]]", Some(120), "![[a.png|foto|120]]"),
            ("![[a.png|foto|90]]", None, "![[a.png|foto]]"),
            ("![](a.png)", Some(50), "![50](a.png)"),
            ("![foto|10](a.png)", Some(50), "![foto|50](a.png)"),
            ("![10](a.png)", None, "![](a.png)"),
        ];
        for (source, width, expected) in cases {
            assert_eq!(sized(source, width, false).as_deref(), Some(expected), "{source}");
        }
        assert_eq!(sized("![[a.png\\|50]]", Some(75), true).as_deref(), Some("![[a.png\\|75]]"));
        assert_eq!(sized("![[a.png\\|50]]", None, true).as_deref(), Some("![[a.png]]"));
    }

    #[test]
    fn the_parts_that_can_be_edited() {
        let seen = |source: &str| segments(source).map(|(url, alias)| (source[url].to_owned(), source[alias].to_owned()));
        assert_eq!(seen("![[a.png|300]]"), Some(("a.png".into(), "300".into())));
        assert_eq!(seen("![[a.png]]"), Some(("a.png".into(), String::new())));
        assert_eq!(seen("![[a.png\\|50]]"), Some(("a.png".into(), "50".into())));
        assert_eq!(seen("![foto](b/a.png)"), Some(("b/a.png".into(), "foto".into())));
    }

    #[test]
    fn a_selected_image_is_forgotten_when_the_caret_moves() {
        let mut state = MarkdownEditorState::new("a ![[b.png|30]] c");
        let range = 2..15;
        state.select_image(&range);
        assert_eq!((state.selected_image(), state.doc.head()), (Some(range.clone()), 2));
        assert!(state.size_image(&range, Some(55.)));
        assert_eq!((state.doc.text().as_str(), state.selected_image()), ("a ![[b.png|55]] c", Some(range.clone())));
        state.edit_image(&range, true);
        assert_eq!((state.doc.selected_text().as_str(), state.selected_image()), ("55", None));
        state.doc.insert_text("120");
        assert_eq!(state.open_image(), Some(2..16));
        state.doc.set_cursor_char(17, false);
        assert_eq!(state.open_image(), None);
    }
}
