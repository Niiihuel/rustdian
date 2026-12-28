//! Text turned a quarter to the right, as the names of stacked tabs. GPUI only draws it straight, so it is made of outlines.

use std::{fmt::Write as _, sync::OnceLock};

use gpui::{Canvas, Hsla, Pixels, SharedString, TextRun, TransformationMatrix, canvas, point, px, size};
use rustdian_theme::{DRAWN_SVG, INTERFACE_FONT};

/// A path of SVG, turned and moved along the text.
struct Turned<'a> {
    path: &'a mut String,
    scale: f32,
    base: f32,
    pen: f32,
}

impl Turned<'_> {
    fn add(&mut self, letter: char, points: &[(f32, f32)]) {
        self.path.push(letter);
        for (x, y) in points {
            _ = write!(self.path, "{:.2} {:.2} ", self.base + y * self.scale, self.pen + x * self.scale);
        }
    }
}

impl ttf_parser::OutlineBuilder for Turned<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add('M', &[(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add('L', &[(x, y)]);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.add('Q', &[(x1, y1), (x, y)]);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.add('C', &[(x1, y1), (x2, y2), (x, y)]);
    }

    fn close(&mut self) {
        self.path.push('Z');
    }
}

/// Fills its box from the top, with the letters in the middle of its width. In the font of the interface that comes
/// with the application; what it does not have, as Chinese, stands straight, as in the original.
pub fn sideways(text: SharedString, font_size: Pixels, color: Hsla) -> Canvas<()> {
    static FACE: OnceLock<Option<ttf_parser::Face<'static>>> = OnceLock::new();
    let face = FACE.get_or_init(|| ttf_parser::Face::parse(INTERFACE_FONT, 0).ok()).as_ref();
    let paint = move |bounds: gpui::Bounds<Pixels>, (), window: &mut gpui::Window, cx: &mut gpui::App| {
        let Some(face) = face else { return };
        let run = TextRun { len: text.len(), font: gpui::font("Inter Variable"), color, background_color: None, underline: None, strikethrough: None };
        let line = window.text_system().layout_line(&text, font_size, &[run], None);
        let (wide, long) = (f32::from(bounds.size.width).ceil(), f32::from(line.width).ceil().max(1.) + 2.);
        let base = ((wide - f32::from(line.ascent - line.descent)) / 2.).round();
        let mut path = String::new();
        for run in &line.runs {
            for glyph in &run.glyphs {
                let known = text[glyph.index..].chars().next().and_then(|char| face.glyph_index(char));
                let pen = glyph.position.x;
                if let Some(id) = known {
                    let mut turned = Turned { path: &mut path, scale: f32::from(font_size) / f32::from(face.units_per_em()), base, pen: pen.into() };
                    face.outline_glyph(id, &mut turned);
                } else {
                    let place = bounds.origin + point((px(wide) - font_size) / 2., pen + font_size * 0.88);
                    let painted = if glyph.is_emoji {
                        window.paint_emoji(place, run.font_id, glyph.id, font_size)
                    } else {
                        window.paint_glyph(place, run.font_id, glyph.id, font_size, color)
                    };
                    painted.ok();
                }
            }
        }
        let svg = format!(r#"{DRAWN_SVG}<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="{long}"><path d="{path}"/></svg>"#);
        let area = gpui::Bounds::new(bounds.origin, size(px(wide), px(long)));
        window.paint_svg(area, svg.into(), TransformationMatrix::default(), color, cx).ok();
    };
    canvas(|_, _, _| {}, paint)
}
