//! Editable text, mostly of one line, with a movable caret, a selection and the usual keys.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, DispatchPhase, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ShapedLine, SharedString, StyledText, Style, TextLayout, TextRun, Window, fill, point, px, size,
};

#[derive(Debug, Clone, Default)]
pub struct TextField {
    text: String,
    /// Byte offsets; the selection goes from one to the other.
    anchor: usize,
    caret: usize,
    /// Whether it may have several lines.
    pub lines: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKey {
    Changed,
    Moved,
    Ignored,
}

impl TextField {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self { anchor: text.len(), caret: text.len(), text, lines: false }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The same with a dot for each letter, for passwords.
    pub fn dotted(&self) -> Self {
        let at = |byte: usize| self.text[..byte].chars().count() * '•'.len_utf8();
        Self { text: "•".repeat(self.text.chars().count()), anchor: at(self.anchor), caret: at(self.caret), lines: false }
    }

    /// The place in the text of a place among the dots.
    pub fn undotted(&self, at: usize) -> usize {
        self.text.char_indices().nth(at / '•'.len_utf8()).map_or(self.text.len(), |(byte, _)| byte)
    }

    pub fn before_caret(&self) -> &str {
        &self.text[..self.caret]
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.text.len());
    }

    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// Replaces the selection.
    pub fn insert(&mut self, text: &str) {
        self.replace(self.selection(), text);
    }

    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control() || (self.lines && *c == '\n')).collect();
        self.text.replace_range(range.clone(), &text);
        self.caret = range.start + text.len();
        self.anchor = self.caret;
    }

    pub fn go(&mut self, to: usize, extend: bool) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
    }

    fn left(&self, word: bool) -> usize {
        let before = &self.text[..self.caret];
        if word {
            let end = before.trim_end().len();
            return before[..end].rfind(char::is_whitespace).map_or(0, |at| {
                at + before[at..].chars().next().map_or(1, char::len_utf8)
            });
        }
        before.char_indices().next_back().map_or(0, |(at, _)| at)
    }

    fn right(&self, word: bool) -> usize {
        let after = &self.text[self.caret..];
        if word {
            let start = after.len() - after.trim_start().len();
            return self.caret + after[start..].find(char::is_whitespace).map_or(after.len(), |at| start + at);
        }
        self.caret + after.chars().next().map_or(0, char::len_utf8)
    }

    pub fn key(&mut self, event: &KeyDownEvent, cx: &mut App) -> FieldKey {
        let mods = event.keystroke.modifiers;
        let (word, extend) = (mods.secondary(), mods.shift);
        let selected = self.selection();
        match event.keystroke.key.as_str() {
            "left" if !selected.is_empty() && !extend => self.go(selected.start, false),
            "right" if !selected.is_empty() && !extend => self.go(selected.end, false),
            "left" => self.go(self.left(word), extend),
            "right" => self.go(self.right(word), extend),
            "home" => self.go(0, extend),
            "end" => self.go(self.text.len(), extend),
            "a" if mods.secondary() => self.select_all(),
            "c" | "x" if mods.secondary() => {
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.text[selected].to_owned()));
                    if event.keystroke.key == "x" {
                        self.insert("");
                        return FieldKey::Changed;
                    }
                }
            }
            "v" if mods.secondary() => {
                let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                self.insert(&pasted.unwrap_or_default());
                return FieldKey::Changed;
            }
            "backspace" | "delete" => {
                let back = event.keystroke.key == "backspace";
                let range = match (selected.is_empty(), back) {
                    (false, _) => selected,
                    (true, true) => self.left(word)..self.caret,
                    (true, false) => self.caret..self.right(word),
                };
                self.replace(range, "");
                return FieldKey::Changed;
            }
            _ => {
                let typed = event.keystroke.key_char.as_deref().filter(|typed| {
                    !mods.control && !mods.platform && !mods.alt && !typed.chars().all(char::is_control)
                });
                let Some(typed) = typed else {
                    return FieldKey::Ignored;
                };
                self.insert(typed);
                return FieldKey::Changed;
            }
        }
        FieldKey::Moved
    }

    /// A press at `at`, or a drag to it. Two clicks take the word, three everything.
    pub fn press(&mut self, at: usize, extend: bool, clicks: usize) {
        self.go(at.min(self.text.len()), extend);
        match clicks {
            2 => {
                let word = |c: char| c.is_alphanumeric() || c == '_';
                let start = self.text[..self.caret].rfind(|c| !word(c));
                self.anchor = start.map_or(0, |at| at + self.text[at..].chars().next().map_or(1, char::len_utf8));
                self.caret += self.text[self.caret..].find(|c| !word(c)).unwrap_or(self.text.len() - self.caret);
            }
            3.. if self.lines => {
                self.anchor = self.text[..self.caret].rfind('\n').map_or(0, |at| at + 1);
                self.caret += self.text[self.caret..].find('\n').map_or(self.text.len() - self.caret, |at| at + 1);
            }
            3.. => self.select_all(),
            _ => {}
        }
    }
}

pub type OnPress = Rc<dyn Fn(usize, bool, usize, &mut Window, &mut App)>;

/// Byte of `layout` under the pointer.
pub fn text_index(layout: &TextLayout, position: Point<Pixels>, centered: bool) -> usize {
    let shift = if centered { row_shift(layout, position.y) } else { px(0.) };
    let at = point(position.x - shift, position.y);
    let text = layout.text();
    let before = layout.index_for_position(at).unwrap_or_else(|nearest| nearest).min(text.len());
    // That is the letter under the pointer; the caret goes to its nearer side.
    let after = before + text[before..].chars().next().map_or(0, char::len_utf8);
    match (layout.position_for_index(before), layout.position_for_index(after)) {
        (Some(left), Some(right)) if right.y == left.y && right.x - at.x < at.x - left.x => after,
        _ => before,
    }
}

/// How far the row at `y` was taken to be in the middle: a layout does not count it.
fn row_shift(layout: &TextLayout, y: Pixels) -> Pixels {
    let (bounds, height, text) = (layout.bounds(), layout.line_height(), layout.text());
    let row = |y: Pixels| ((y - bounds.top()) / height).floor();
    let wanted = row(y.clamp(bounds.top(), bounds.bottom() - px(1.)));
    let places = text.char_indices().map(|(at, _)| at).chain([text.len()]).filter_map(|at| layout.position_for_index(at));
    let end = places.filter(|at| row(at.y + px(1.)) == wanted).map(|at| at.x).fold(bounds.left(), Pixels::max);
    (bounds.right() - end) / 2.
}

/// Moves the caret by the lines that are seen. `false` for the keys that are not for that.
pub fn move_by_lines(field: &mut TextField, layout: &TextLayout, key: &str, extend: bool, whole: bool, centered: bool) -> bool {
    let caret = field.before_caret().len();
    let end = field.text().len();
    let (bounds, line) = (layout.bounds(), layout.line_height());
    let Some(from) = layout.position_for_index(caret) else { return false };
    let middle = from.y + line / 2.;
    let x = from.x + if centered { row_shift(layout, middle) } else { px(0.) };
    let to = match key {
        "home" if whole => return go_to(field, 0, extend),
        "end" if whole => return go_to(field, end, extend),
        "up" if middle - line < bounds.top() => return go_to(field, 0, extend),
        "down" if middle + line > bounds.bottom() => return go_to(field, end, extend),
        "up" => point(x, middle - line),
        "down" => point(x, middle + line),
        "home" => point(bounds.left(), middle),
        "end" => point(bounds.right(), middle),
        _ => return false,
    };
    go_to(field, text_index(layout, to, centered), extend)
}

fn go_to(field: &mut TextField, to: usize, extend: bool) -> bool {
    field.go(to, extend);
    true
}

/// Where a text of several lines was drawn, for the keys and the presses.
pub type TextPlace = Rc<std::cell::RefCell<Option<TextLayout>>>;

/// A `TextField` that wraps, with its caret and its selection.
pub struct LongText {
    pub field: TextField,
    pub place: TextPlace,
    pub centered: bool,
    pub caret_visible: bool,
    pub caret_color: Hsla,
    pub selection_color: Hsla,
    pub on_press: OnPress,
}

impl LongText {
    pub fn render(self) -> gpui::Div {
        use gpui::{InteractiveElement, ParentElement, Styled};
        let Self { field, place, centered, caret_visible, caret_color, selection_color, on_press } = self;
        let selected = field.selection();
        let caret = field.before_caret().len();
        let show_caret = caret_visible && selected.is_empty();
        let lit = gpui::HighlightStyle { background_color: Some(selection_color), ..Default::default() };
        let text = StyledText::new(field.text().to_owned()).with_highlights((!selected.is_empty()).then_some((selected, lit)));
        let layout = text.layout().clone();
        *place.borrow_mut() = Some(layout.clone());
        let shown = layout.clone();
        let draw = gpui::canvas(|_, _, _| {}, move |_, _, window, _| {
            if show_caret && let Some(at) = shown.position_for_index(caret) {
                let shift = if centered { row_shift(&shown, at.y + px(1.)) } else { px(0.) };
                let bar = Bounds::new(point((at.x + shift).round(), at.y + px(2.)), size(px(1.), shown.line_height() - px(4.)));
                window.paint_quad(fill(bar, caret_color));
            }
        });
        let (dragged, drag) = (layout.clone(), on_press.clone());
        gpui::div()
            .relative()
            .child(text)
            .child(draw.absolute().size_full().top_0().left_0())
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                on_press(text_index(&layout, event.position, centered), event.modifiers.shift, event.click_count, window, cx);
            })
            .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                if event.dragging() {
                    drag(text_index(&dragged, event.position, centered), true, 1, window, cx);
                }
            })
    }
}

/// Paints a `TextField` in the inherited font, scrolled so that the caret is always in view.
pub struct FieldText {
    pub id: ElementId,
    pub field: TextField,
    pub placeholder: SharedString,
    pub focused: bool,
    pub caret_visible: bool,
    pub placeholder_color: Hsla,
    pub caret_color: Hsla,
    pub selection_color: Hsla,
    /// Gets the byte offset, whether to extend the selection and the number of clicks.
    pub on_press: OnPress,
}

pub struct FieldLayout {
    line: ShapedLine,
    scroll: Pixels,
}

impl IntoElement for FieldText {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for FieldText {
    type RequestLayoutState = ();
    type PrepaintState = FieldLayout;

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
        let mut style = Style::default();
        style.size.width = gpui::relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> FieldLayout {
        let style = window.text_style();
        let empty = self.field.text.is_empty();
        let text = if empty { self.placeholder.clone() } else { self.field.text.clone().into() };
        let run = TextRun {
            len: text.len(),
            font: style.font(),
            color: if empty { self.placeholder_color } else { style.color },
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = style.font_size.to_pixels(window.rem_size());
        let line = window.text_system().shape_line(text, size, &[run], None);
        let caret = if empty { px(0.) } else { line.x_for_index(self.field.caret) };
        let (width, room) = (bounds.size.width, px(1.));
        let end = if empty { px(0.) } else { line.width };
        let scroll = id.map_or(px(0.), |id| {
            window.with_element_state(id, |last: Option<Pixels>, _| {
                let last = last.unwrap_or_default().min((end + room - width).max(px(0.)));
                let scroll = if self.focused { last.max(caret + room - width).min(caret) } else { px(0.) };
                (scroll, scroll)
            })
        });
        FieldLayout { line, scroll }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        layout: &mut FieldLayout,
        window: &mut Window,
        cx: &mut App,
    ) {
        let origin = point(bounds.left() - layout.scroll, bounds.top());
        let height = bounds.size.height;
        let empty = self.field.text.is_empty();
        let x = |at: usize| if empty { px(0.) } else { layout.line.x_for_index(at) };
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            let selected = self.field.selection();
            if self.focused && !selected.is_empty() {
                let (start, end) = (x(selected.start), x(selected.end));
                let area = Bounds::new(point(origin.x + start, origin.y), size(end - start, height));
                window.paint_quad(fill(area, self.selection_color));
            }
            let _ = layout.line.paint(origin, height, window, cx);
            if self.focused && self.caret_visible && self.field.selection().is_empty() {
                let caret = Bounds::new(point(origin.x + x(self.field.caret), origin.y), size(px(1.), height));
                window.paint_quad(fill(caret, self.caret_color));
            }
        });

        let line = layout.line.clone();
        let at = move |position: gpui::Point<Pixels>| {
            if empty { 0 } else { line.closest_index_for_x(position.x - origin.x) }
        };
        window.on_mouse_event({
            let (at, press) = (at.clone(), self.on_press.clone());
            move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left && bounds.contains(&event.position) {
                    press(at(event.position), event.modifiers.shift, event.click_count, window, cx);
                    cx.stop_propagation();
                }
            }
        });
        if self.focused {
            let press = self.on_press.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                // Only a drag that stays on the field; others belong to whatever they started on.
                if phase == DispatchPhase::Bubble && event.dragging() && bounds.contains(&event.position) {
                    press(at(event.position), true, 1, window, cx);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_moves_by_letters_and_words() {
        let mut field = TextField::new("uno dós tres");
        field.go(field.left(true), false);
        assert_eq!(field.before_caret(), "uno dós ");
        field.go(field.left(true), false);
        field.go(field.right(false), false);
        field.go(field.right(false), false);
        assert_eq!(field.before_caret(), "uno dó");
        field.go(field.right(true), false);
        assert_eq!(field.before_caret(), "uno dós");
        field.press(5, false, 2);
        assert_eq!(&field.text()[field.selection()], "dós");
        field.insert("2");
        assert_eq!((field.text(), field.before_caret()), ("uno 2 tres", "uno 2"));
        field.insert("\na");
        assert_eq!(field.text(), "uno 2a tres");
        field.lines = true;
        field.insert("\r\nb");
        assert_eq!(field.text(), "uno 2a\nb tres");
        field.press(2, false, 3);
        assert_eq!(&field.text()[field.selection()], "uno 2a\n");
    }
}
