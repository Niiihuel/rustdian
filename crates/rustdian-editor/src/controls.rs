//! The controls of HTML (`<button>`, `<input>`, `<progress>`…) between the words of a note (Fase 3 spec, §6.12.1).
//! shortcut: they are only drawn. What is typed in one is never saved, so nothing is lost; make them
//! elements of GPUI if they ever have to work.

use gpui::{Bounds, Hsla, Pixels, Point, Size, Window, fill, point, rgb, size};
use rustdian_theme::{AppTheme, ObsidianIcon, ThemeMode};

use crate::syntax::{attribute, tag_name, tags_in};
use crate::zoom::px;

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Button,
    Select,
    /// Whether what it shows is only a hint.
    Field(bool),
    Area(f32),
    Date,
    Check(bool),
    Radio(bool),
    Progress(Option<f32>),
    Meter(f32),
    Range(f32),
    Color(Option<u32>),
    /// Without a look of the application: that of the browser.
    BareField,
    BareButton,
    File,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Control {
    kind: Kind,
    text: String,
    /// For a list, the longest of its texts.
    longest: String,
    disabled: bool,
}

const NAMES: [&str; 6] = ["button", "input", "select", "textarea", "progress", "meter"];
/// Size of its letters, and of those that the browser draws.
const LETTER: f32 = 13.;
const BARE: f32 = 13.333;
const NO_FILE: &str = "Sin archivos seleccionados";
const PICK_FILE: &str = "Seleccionar archivo";

pub(crate) fn is_control(name: &str) -> bool {
    NAMES.contains(&name)
}

/// Whether a tag has a word without a value, such as `checked`.
fn has(tag: &str, name: &str) -> bool {
    tag.trim_end_matches(['>', '/']).split_whitespace().skip(1).any(|word| word.split('=').next().is_some_and(|word| word.eq_ignore_ascii_case(name)))
}

/// Text without its tags, as a line.
fn plain(source: &str) -> String {
    let mut text = source.to_owned();
    tags_in(source).into_iter().rev().for_each(|tag| text.replace_range(tag, ""));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The control whose tag starts a text, and where it ends.
pub(crate) fn control_at(source: &str) -> Option<(Control, usize)> {
    let end = source.find('>')? + 1;
    let tag = &source[..end];
    let name = tag_name(tag).to_ascii_lowercase();
    if !tag.starts_with('<') || tag.starts_with("</") || !is_control(&name) {
        return None;
    }
    let number = |name: &str| attribute(tag, name).and_then(|value| value.trim().parse::<f32>().ok());
    let (inside, whole) = match name.as_str() {
        "input" => ("", end),
        _ => {
            let close = source[end..].to_ascii_lowercase().find(&format!("</{name}>"))? + end;
            (&source[end..close], close + name.len() + 3)
        }
    };
    let value = || attribute(tag, "value").unwrap_or_default().to_owned();
    let part = |least: f32, most: f32, value: f32| if most > least { ((value - least) / (most - least)).clamp(0., 1.) } else { 0. };
    let mut longest = String::new();
    let (kind, text) = match name.as_str() {
        "button" => (Kind::Button, plain(inside)),
        "select" => {
            let options: Vec<(bool, String)> = inside.split("<option").skip(1).filter_map(|option| {
                let (tag, text) = option.split_once('>')?;
                Some((has(&format!("<option{tag}>"), "selected"), plain(text)))
            }).collect();
            longest = options.iter().map(|(_, text)| text).max_by_key(|text| text.chars().count()).cloned().unwrap_or_default();
            let shown = options.iter().find(|(chosen, _)| *chosen).or(options.first());
            (Kind::Select, shown.map(|(_, text)| text.clone()).unwrap_or_default())
        }
        "textarea" => (Kind::Area(number("rows").filter(|rows| *rows >= 1.).unwrap_or(2.)), inside.trim_end().to_owned()),
        "progress" => (Kind::Progress(number("value").map(|value| part(0., number("max").unwrap_or(1.), value))), String::new()),
        "meter" => (Kind::Meter(part(number("min").unwrap_or(0.), number("max").unwrap_or(1.), number("value").unwrap_or(0.))), String::new()),
        _ => match attribute(tag, "type").unwrap_or_default().to_ascii_lowercase().as_str() {
            "hidden" => return None,
            "checkbox" => (Kind::Check(has(tag, "checked")), String::new()),
            "radio" => (Kind::Radio(has(tag, "checked")), String::new()),
            "range" => {
                let (least, most) = (number("min").unwrap_or(0.), number("max").unwrap_or(100.));
                (Kind::Range(part(least, most, number("value").unwrap_or((least + most) / 2.))), String::new())
            }
            "color" => (Kind::Color(crate::math::color(&value())), String::new()),
            "date" => (Kind::Date, value()),
            "file" => (Kind::File, String::new()),
            "button" => (Kind::BareButton, value()),
            kind @ ("submit" | "reset") => {
                let own = if kind == "submit" { "Enviar" } else { "Restablecer" };
                (Kind::BareButton, attribute(tag, "value").unwrap_or(own).to_owned())
            }
            kind => {
                let hint = value().is_empty();
                let text = if hint { attribute(tag, "placeholder").unwrap_or_default().to_owned() } else { value() };
                let text = if kind == "password" && !hint { "•".repeat(text.chars().count()) } else { text };
                (if kind.is_empty() { Kind::BareField } else { Kind::Field(hint) }, text)
            }
        },
    };
    Some((Control { kind, text, longest, disabled: has(tag, "disabled") }, whole))
}

/// What is written in a control.
pub(crate) struct Label {
    pub text: String,
    pub at: Point<Pixels>,
    pub size: f32,
    pub color: Hsla,
}

impl Control {
    /// Its room in the line, and how much of it goes under the baseline.
    pub fn room(&self, measure: impl Fn(&str, f32) -> Pixels) -> (Size<Pixels>, Pixels) {
        let (width, height, drop) = match &self.kind {
            Kind::Button => (measure(&self.text, LETTER) + px(24.), 30., 10.),
            Kind::Select => (measure(&self.longest, LETTER) + px(41.6), 30., 10.),
            Kind::Field(_) => (px(220.), 30., 10.),
            Kind::Area(rows) => (px(200.), 10. + 16.89 * rows, 0.),
            Kind::Date => (px(140.), 28., 9.),
            Kind::Check(_) | Kind::Radio(_) => (px(22.), 16., 0.),
            Kind::Progress(_) => (px(160.), 6., -0.8),
            Kind::Meter(_) => (px(80.), 16., 3.2),
            Kind::Range(_) => (px(104.), 8., 0.),
            Kind::Color(_) => (px(26.), 22., 0.),
            Kind::BareField => (px(185.), 21., 6.),
            Kind::BareButton => (measure(&self.text, BARE) + px(16.), 21., 6.),
            Kind::File => (measure(PICK_FILE, BARE) + measure(NO_FILE, BARE) + px(20.), 21., 6.),
        };
        (size(width, px(height)), px(drop))
    }

    /// Paints it, and says what has to be written on it.
    pub fn paint(&self, bounds: Bounds<Pixels>, theme: &AppTheme, measure: impl Fn(&str, f32) -> Pixels, window: &mut Window) -> Vec<Label> {
        let colors = &theme.colors;
        let dark = theme.mode == ThemeMode::Dark;
        let dim = match self.kind {
            _ if !self.disabled => 1.,
            Kind::Button => 0.7,
            _ => 0.5,
        };
        let (origin, whole) = (bounds.origin, bounds.size);
        let area = |x: f32, y: f32, width: Pixels, height: f32| Bounds { origin: origin + point(px(x), px(y)), size: size(width, px(height)) };
        let mut boxed = |area: Bounds<Pixels>, color: Hsla, edge: Hsla, radius: f32, line: f32| {
            window.paint_quad(fill(area, color.opacity(dim)).corner_radii(px(radius)).border_widths(px(line)).border_color(edge.opacity(dim)));
        };
        let label = |text: &str, x: Pixels, y: f32, size: f32, color: Hsla| Label { text: text.to_owned(), at: origin + point(x, px(y)), size, color: color.opacity(dim) };
        // The colors of a browser.
        let (track, frame, bare_button) = if dark { (rgb(0x3b3b3b), rgb(0x858585), rgb(0x6b6b6b)) } else { (rgb(0xffffff), rgb(0x767676), rgb(0xefefef)) };
        let bare_text = if dark { gpui::white() } else { gpui::black() };
        let clear = gpui::transparent_black();
        match &self.kind {
            Kind::Button | Kind::Select => {
                window.paint_shadows(bounds, px(5.).into(), &theme.button_shadow(false).into_iter().map(|mut shadow| {
                    shadow.color.a *= dim;
                    shadow
                }).collect::<Vec<_>>());
                window.paint_quad(fill(bounds, colors.interactive_normal.opacity(dim)).corner_radii(px(5.)).border_widths(px(1.)).border_color(theme.button_edge(false).opacity(dim)));
                vec![label(&self.text, px(if self.kind == Kind::Button { 12. } else { 10.4 }), 20., LETTER, colors.text_normal)]
            }
            Kind::Field(hint) => {
                boxed(bounds, colors.background_modifier_form_field, colors.background_modifier_border, 5., 1.);
                vec![label(&self.text, px(9.), 20., LETTER, if *hint { colors.text_faint } else { colors.text_normal })]
            }
            Kind::Area(rows) => {
                boxed(bounds, colors.background_modifier_form_field, colors.background_modifier_border, 5., 1.);
                let corner = bounds.bottom_right();
                for reach in [7., 3.] {
                    let mut line = gpui::PathBuilder::stroke(px(1.));
                    line.move_to(corner - point(px(reach + 2.), px(2.)));
                    line.line_to(corner - point(px(2.), px(reach + 2.)));
                    if let Ok(line) = line.build() {
                        window.paint_path(line, colors.text_muted);
                    }
                }
                self.text.lines().take(*rows as usize).enumerate().map(|(row, text)| label(text, px(9.), 18.5 + 16.89 * row as f32, LETTER, colors.text_normal)).collect()
            }
            Kind::Date => {
                boxed(bounds, colors.background_modifier_form_field, colors.background_modifier_border, 5., 1.);
                let mut parts: Vec<&str> = self.text.split('-').rev().collect();
                if parts.len() != 3 {
                    parts = vec!["dd", "mm", "aaaa"];
                }
                let (mut x, mut out) = (px(26.), Vec::new());
                for (at, part) in parts.into_iter().enumerate() {
                    if at > 0 {
                        out.push(label("/", x + px(1.), 19., LETTER, colors.text_faint));
                        x += measure("/", LETTER) + px(2.);
                    }
                    out.push(label(part, x, 19., LETTER, colors.text_normal));
                    x += measure(part, LETTER);
                }
                out
            }
            Kind::Check(on) | Kind::Radio(on) => {
                let radius = if matches!(self.kind, Kind::Check(_)) { 4. } else { 8. };
                let place = area(0., 0., px(16.), 16.);
                match on {
                    true => boxed(place, colors.interactive_accent, colors.interactive_accent, radius, 1.),
                    false => boxed(place, clear, colors.text_faint, radius, 1.),
                }
                if *on && radius == 8. {
                    boxed(area(4., 4., px(8.), 8.), colors.background_primary, clear, 4., 0.);
                }
                Vec::new()
            }
            Kind::Progress(None) => {
                boxed(bounds, rgb(0x808080).into(), clear, 0., 0.);
                Vec::new()
            }
            Kind::Progress(Some(part)) => {
                boxed(bounds, colors.background_secondary, colors.background_modifier_border, 3., 1.);
                let done = Bounds { origin, size: size(whole.width * *part, whole.height) };
                let end = px(if *part < 1. { 0. } else { 3. });
                window.paint_quad(fill(done, colors.interactive_accent).corner_radii(gpui::Corners { top_left: px(3.), bottom_left: px(3.), top_right: end, bottom_right: end }));
                Vec::new()
            }
            Kind::Meter(part) => {
                boxed(area(0., 4., whole.width, 8.), track.into(), frame.into(), 4., 1.);
                let done = Bounds { origin: origin + point(px(1.), px(5.)), size: size((whole.width - px(2.)) * *part, px(6.)) };
                window.paint_quad(fill(done, rgb(0x74b374)).corner_radii(gpui::Corners { top_left: px(3.), bottom_left: px(3.), ..Default::default() }));
                Vec::new()
            }
            Kind::Range(part) => {
                boxed(area(2., 4., px(100.), 4.), colors.background_modifier_border_hover, clear, 2., 0.);
                let knob = area(2. + 82. * part, -3., px(18.), 18.);
                window.paint_shadows(knob, px(9.).into(), &theme.thumb_shadow());
                window.paint_quad(fill(knob, gpui::white()).corner_radii(px(9.)));
                Vec::new()
            }
            Kind::Color(color) => {
                boxed(area(2., 0., px(22.), 22.), rgb(color.unwrap_or(0)).into(), colors.background_modifier_border, 11., 1.);
                Vec::new()
            }
            Kind::BareField => {
                boxed(bounds, track.into(), frame.into(), 0., 1.);
                vec![label(&self.text, px(4.), 15., BARE, bare_text)]
            }
            Kind::BareButton => {
                boxed(bounds, bare_button.into(), clear, 0., 0.);
                vec![label(&self.text, px(8.), 15., BARE, bare_text)]
            }
            Kind::File => {
                let button = measure(PICK_FILE, BARE) + px(16.);
                boxed(area(0., 0., button, 21.), bare_button.into(), clear, 0., 0.);
                vec![label(PICK_FILE, px(8.), 15., BARE, bare_text), label(NO_FILE, button + px(4.), 15., BARE, colors.text_normal)]
            }
        }
    }

    /// The drawing that goes over it.
    pub fn icon(&self) -> Option<(ObsidianIcon, Bounds<f32>)> {
        let place = |x: f32, y: f32, side: f32| Bounds { origin: point(x, y), size: size(side, side) };
        match self.kind {
            Kind::Check(true) => Some((ObsidianIcon::CheckboxMark, place(2., 2., 12.))),
            Kind::Date => Some((ObsidianIcon::Calendar, place(8., 8., 12.))),
            _ => None,
        }
    }

    pub fn is_check(&self) -> bool {
        matches!(self.kind, Kind::Check(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_is_read_with_its_text_and_its_end() {
        let read = |source: &str| control_at(source).map(|(control, end)| (control.kind, control.text, control.disabled, end));
        assert_eq!(read("<button disabled>To<b>car</b></button> x"), Some((Kind::Button, "Tocar".into(), true, 38)));
        assert_eq!(read("<select><option>Uno</option><option selected>Dos</option></select>").unwrap().1, "Dos");
        assert_eq!(read("<progress value=\"30\" max=\"120\"></progress>").unwrap().0, Kind::Progress(Some(0.25)));
        assert_eq!(read("<input type=\"range\" min=\"10\" max=\"20\">").unwrap().0, Kind::Range(0.5));
        assert_eq!(read("<input type=\"text\" placeholder=\"di\">").unwrap().0, Kind::Field(true));
        assert_eq!(read("<input type=\"hidden\">"), None);
        assert_eq!(read("<button>sin final"), None);
        assert_eq!(read("<b>no</b>"), None);
    }
}
