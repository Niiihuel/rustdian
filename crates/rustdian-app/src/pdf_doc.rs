//! What a PDF holds, without its look: pages, text with its places, links and the table of contents.
//! Points are 1/72 inch from the top left corner of a page, unless something says otherwise.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Number, Object, ObjectIdentifier, String as PdfString};
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf, page::Page};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask,
    TransformExt, interpret_page,
};
use hayro::kurbo::{Affine, BezPath, Point, Rect};

/// Of the size of the letters: how far the top of their box is above the line they stand on.
const ASCENT: f32 = 0.82;
/// The most pixels of a picture of a page; larger ones are stretched.
const MOST_PIXELS: f32 = (1 << 25) as f32;
const LONGEST_SIDE: f32 = 8192.;
/// The most entries of a table of contents, and how deep they go: a broken file may have a loop.
const MOST_ENTRIES: usize = 20_000;
const DEEPEST: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    /// It needs a password, or another one.
    Locked,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Zoom {
    /// The one in use.
    Same,
    Width,
    Height,
    Whole,
    To(f32),
}

/// A place that a link leads to, in the units of the page: `y` grows upwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Dest {
    pub page: usize,
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub zoom: Zoom,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Inside(Dest),
    Web(String),
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub title: String,
    pub target: Option<Target>,
    pub bold: bool,
    pub italic: bool,
    pub inside: Vec<Entry>,
}

#[derive(Debug, Clone)]
pub struct PageLink {
    pub area: Rect,
    pub target: Target,
    /// Width of its frame, and its color.
    pub frame: Option<(f32, u32)>,
    /// As other links call it: `19R`.
    pub name: Option<String>,
}

/// Letters that follow one another in a line, all of the same font.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextItem {
    pub text: Vec<char>,
    /// Where each letter ends, along the line.
    ends: Vec<f32>,
    /// Where the line starts, and its direction.
    at: (f32, f32),
    along: (f32, f32),
    size: f32,
    pub ends_line: bool,
}

impl TextItem {
    /// Letters without a place.
    pub fn plain(text: &str, ends_line: bool) -> Self {
        Self { text: text.chars().collect(), ends_line, ..Default::default() }
    }

    /// The box around some of its letters.
    pub fn area(&self, letters: Range<usize>) -> Rect {
        let edge = |letter: usize| if letter == 0 { 0. } else { self.ends.get(letter - 1).or(self.ends.last()).copied().unwrap_or(0.) };
        let (from, to) = (edge(letters.start), edge(letters.end));
        let corner = |along: f32, up: f32| {
            Point::new((self.at.0 + self.along.0 * along + self.along.1 * up).into(), (self.at.1 + self.along.1 * along - self.along.0 * up).into())
        };
        let (top, bottom) = (self.size * ASCENT, self.size * (ASCENT - 1.));
        Rect::from_points(corner(from, top), corner(to, bottom)).union(Rect::from_points(corner(from, bottom), corner(to, top)))
    }

    /// The letter whose left side is nearest to a point.
    pub fn letter_at(&self, point: Point) -> usize {
        let along = (point.x as f32 - self.at.0) * self.along.0 + (point.y as f32 - self.at.1) * self.along.1;
        let mut start = 0.;
        self.ends.iter().take_while(|end| {
            let middle = (start + **end) / 2.;
            start = **end;
            along >= middle
        }).count()
    }
}

pub struct PdfDoc {
    pdf: Pdf,
    /// Size of each page.
    pub pages: Vec<(f32, f32)>,
    pub entries: Vec<Entry>,
    /// The names of the pages, if they are not just their numbers.
    pub labels: Option<Vec<String>>,
}

impl PdfDoc {
    pub fn open(data: Vec<u8>, password: &str) -> Result<Self, OpenError> {
        // The library reads files of anyone: what it can't stand must not close the application.
        catch_unwind(AssertUnwindSafe(|| {
            let pdf = Pdf::new_with_password(data, password).map_err(|error| match error {
                LoadPdfError::Decryption(DecryptionError::PasswordProtected) => OpenError::Locked,
                _ => OpenError::Broken,
            })?;
            let pages: Vec<_> = pdf.pages().iter().map(|page| page.render_dimensions()).collect();
            if pages.is_empty() {
                return Err(OpenError::Broken);
            }
            let (entries, labels) = {
                let places = Places::of(&pdf);
                (places.entries(), places.labels(pages.len()))
            };
            Ok(Self { pdf, pages, entries, labels })
        }))
        .unwrap_or(Err(OpenError::Broken))
    }

    /// A page as pixels, blue first. `dark` is the color behind it when its own are turned over.
    pub fn picture(&self, page: usize, scale: f32, dark: Option<[u8; 3]>) -> Option<(u32, u32, Vec<u8>)> {
        catch_unwind(AssertUnwindSafe(|| {
            let page = self.pdf.pages().get(page)?;
            let (width, height) = page.render_dimensions();
            let most = (MOST_PIXELS / (width * height)).sqrt().min(LONGEST_SIDE / width.max(height));
            let scale = scale.min(most);
            let whole = |side: f32| (side * scale).floor().max(1.) / side;
            let size = hayro::PixmapSettings {
                // Half a thousandth more: the library cuts the decimals.
                x_scale: whole(width) + 0.0005 / width,
                y_scale: whole(height) + 0.0005 / height,
                bg_color: if dark.is_some() { hayro::vello_cpu::color::palette::css::TRANSPARENT } else { hayro::vello_cpu::color::palette::css::WHITE },
            };
            let look = hayro::RenderSettings { hinting: false, ..Default::default() };
            // shortcut: the fonts are read again for every page, share the cache if a file with large ones feels slow.
            let picture = hayro::render(page, &hayro::RenderCache::new(), &InterpreterSettings::default(), &look, &size);
            let (width, height) = (picture.width().into(), picture.height().into());
            let mut pixels = picture.data_as_u8_slice().to_vec();
            for pixel in pixels.chunks_exact_mut(4) {
                if let Some(behind) = dark {
                    turn_over(pixel, behind);
                }
                pixel.swap(0, 2);
            }
            Some((width, height, pixels))
        }))
        .ok()
        .flatten()
    }

    pub fn text(&self, page: usize) -> Vec<TextItem> {
        catch_unwind(AssertUnwindSafe(|| {
            let Some(page) = self.pdf.pages().get(page) else { return Vec::new() };
            let (width, height) = page.render_dimensions();
            let sheet = Rect::new(0., 0., width.into(), height.into());
            let cache = InterpreterCache::new();
            let mut context = Context::new(page.initial_transform(true).to_kurbo(), sheet, &cache, page.xref(), InterpreterSettings::default());
            let mut reader = Reader { sheet, ..Default::default() };
            interpret_page(page, &mut context, &mut reader);
            reader.close();
            reader.items
        }))
        .unwrap_or_default()
    }

    pub fn links(&self, page: usize) -> Vec<PageLink> {
        catch_unwind(AssertUnwindSafe(|| {
            let Some(page) = self.pdf.pages().get(page) else { return Vec::new() };
            let places = Places::of(&self.pdf);
            let turn = page.initial_transform(true).to_kurbo();
            let links = page.raw().get::<Array>("Annots").into_iter().flat_map(|all| all.filter_iter::<Dict>().collect::<Vec<_>>());
            links
                .filter(|link| link.get::<Name>("Subtype").is_some_and(|kind| kind.as_str() == "Link"))
                .filter_map(|link| {
                    let sides = numbers(&link.get::<Array>("Rect")?);
                    let [x, y, right, bottom] = sides[..] else { return None };
                    let area = Rect::from_points((f64::from(x), f64::from(y)), (f64::from(right), f64::from(bottom)));
                    Some(PageLink { area: turn.transform_rect_bbox(area), target: places.target(&link)?, frame: frame(&link), name: link.obj_id().map(name) })
                })
                .collect()
        }))
        .unwrap_or_default()
    }

    /// Where a destination is, from the top left corner of its page.
    pub fn point(&self, dest: &Dest) -> (f32, f32) {
        let Some(page) = self.pdf.pages().get(dest.page) else { return (0., 0.) };
        let Some(y) = dest.y else { return (0., 0.) };
        let at = page.initial_transform(true).to_kurbo() * Point::new(dest.x.unwrap_or(0.).into(), y.into());
        (at.x.max(0.) as f32, at.y.max(0.) as f32)
    }
}

/// Black for white: the lightness of the color the other way round, over what is behind.
fn turn_over(pixel: &mut [u8], behind: [u8; 3]) {
    let cover = u32::from(pixel[3]);
    // The colors come already multiplied by the cover.
    let most = u32::from(pixel[0].max(pixel[1]).max(pixel[2]));
    let least = u32::from(pixel[0].min(pixel[1]).min(pixel[2]));
    let shift = cover as i32 - (most + least) as i32;
    for (color, behind) in pixel.iter_mut().zip(behind) {
        *color = (i32::from(*color) + shift + (u32::from(behind) * (255 - cover) / 255) as i32).clamp(0, 255) as u8;
    }
    pixel[3] = 255;
}

fn numbers(array: &Array) -> Vec<f32> {
    array.iter::<Number>().map(|number| number.as_f32()).collect()
}

/// The frame of a link: `/BS` or the older `/Border`, black unless it has a color.
fn frame(link: &Dict) -> Option<(f32, u32)> {
    let width = match (link.get::<Dict>("BS"), link.get::<Array>("Border")) {
        (Some(style), _) => style.get::<Number>("W").map_or(1., |width| width.as_f32()),
        (None, Some(border)) => numbers(&border).get(2).copied().unwrap_or(0.),
        (None, None) => 0.,
    };
    let byte = |part: f32| (part.clamp(0., 1.) * 255.).round() as u32;
    let color = match link.get::<Array>("C").map(|color| numbers(&color)) {
        None => 0,
        Some(parts) => match parts[..] {
            [gray] => byte(gray) * 0x01_01_01,
            [red, green, blue] => byte(red) << 16 | byte(green) << 8 | byte(blue),
            _ => return None,
        },
    };
    (width > 0.).then_some((width, color))
}

fn name(of: ObjectIdentifier) -> String {
    match of.gen_number {
        0 => format!("{}R", of.obj_number),
        turn => format!("{}R{turn}", of.obj_number),
    }
}

/// The text strings of a PDF: UTF-16, UTF-8 or its own table, which is mostly Latin-1.
fn words(string: &PdfString) -> String {
    let bytes = string.as_bytes();
    let text: String = match bytes {
        [0xfe, 0xff, rest @ ..] => {
            let units = rest.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]]));
            char::decode_utf16(units).map(|letter| letter.unwrap_or('\u{fffd}')).collect()
        }
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => {
            const OWN: [char; 33] = [
                '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž',
                'ı', 'ł', 'œ', 'š', 'ž', '\u{fffd}', '€',
            ];
            bytes.iter().map(|byte| if (0x80..=0xa0).contains(byte) { OWN[usize::from(byte - 0x80)] } else { char::from(*byte) }).collect()
        }
    };
    text.replace('\0', "")
}

/// Finds the pages and the named places of a file.
struct Places<'a> {
    pdf: &'a Pdf,
    root: Dict<'a>,
    numbers: HashMap<ObjectIdentifier, usize>,
    names: RefCell<Option<HashMap<Vec<u8>, Dest>>>,
}

impl<'a> Places<'a> {
    fn of(pdf: &'a Pdf) -> Self {
        let numbers = pdf.pages().iter().enumerate().filter_map(|(at, page): (usize, &Page)| Some((page.raw().obj_id()?, at))).collect();
        Self { root: pdf.xref().get(pdf.xref().root_id()).unwrap_or_else(Dict::empty), pdf, numbers, names: RefCell::new(None) }
    }

    /// `/Dest` or `/A` of a link or of an entry of the table of contents.
    fn target(&self, of: &Dict<'a>) -> Option<Target> {
        if of.contains_key("Dest") {
            return self.dest(of, "Dest").map(Target::Inside);
        }
        let action = of.get::<Dict>("A")?;
        match action.get::<Name>("S")?.as_str() {
            "GoTo" => self.dest(&action, "D").map(Target::Inside),
            "URI" => Some(Target::Web(words(&action.get::<PdfString>("URI")?))),
            _ => None,
        }
    }

    fn dest(&self, of: &Dict<'a>, key: &str) -> Option<Dest> {
        if let Some(array) = of.get::<Array>(key) {
            return self.place(&array);
        }
        let name = match of.get::<PdfString>(key) {
            Some(name) => name.as_bytes().to_vec(),
            None => of.get::<Name>(key)?.as_str().as_bytes().to_vec(),
        };
        self.names.borrow_mut().get_or_insert_with(|| self.read_names()).get(&name).cloned()
    }

    fn place(&self, array: &Array<'a>) -> Option<Dest> {
        let page = match array.raw_iter().next()? {
            MaybeRef::Ref(page) => *self.numbers.get(&page.into())?,
            MaybeRef::NotRef(number) => usize::try_from(number.into_i32()?).ok().filter(|page| *page < self.pdf.pages().len())?,
        };
        let mut rest = array.flex_iter();
        rest.next::<Object>();
        let kind = rest.next::<Name>().map_or_else(String::new, |kind| kind.as_str().to_owned());
        // A missing number is `null`, and has its place.
        let sides: Vec<Option<f32>> = array
            .iter::<Object>()
            .skip(2)
            .map(|side| side.into_number().map(|side| side.as_f32()))
            .collect();
        let side = |at: usize| sides.get(at).copied().flatten();
        let (x, y, zoom) = match kind.as_str() {
            "XYZ" => (side(0), side(1), side(2).filter(|zoom| *zoom > 0.).map_or(Zoom::Same, Zoom::To)),
            "FitH" | "FitBH" => (None, side(0), Zoom::Width),
            "FitV" | "FitBV" => (side(0), None, Zoom::Height),
            // shortcut: goes to the corner without the zoom that would fit the rectangle.
            "FitR" => (side(0), side(3), Zoom::Same),
            _ => (None, None, Zoom::Whole),
        };
        Some(Dest { page, x, y, zoom })
    }

    /// The named places: `/Dests`, or the tree in `/Names`.
    fn read_names(&self) -> HashMap<Vec<u8>, Dest> {
        let mut known = HashMap::new();
        if let Some(dests) = self.root.get::<Dict>("Dests") {
            for name in dests.keys() {
                if let Some(dest) = self.named(&dests, name.as_str()) {
                    known.insert(name.as_str().as_bytes().to_vec(), dest);
                }
            }
        }
        let mut left: Vec<(Dict, usize)> = self.root.get::<Dict>("Names").and_then(|names| names.get::<Dict>("Dests")).map(|tree| (tree, 0)).into_iter().collect();
        let mut seen = 0;
        while let Some((node, depth)) = left.pop() {
            seen += 1;
            if seen > MOST_ENTRIES || depth > DEEPEST {
                break;
            }
            if let Some(kids) = node.get::<Array>("Kids") {
                left.extend(kids.filter_iter::<Dict>().map(|kid| (kid, depth + 1)));
            }
            let Some(names) = node.get::<Array>("Names") else { continue };
            let mut names = names.flex_iter();
            while let Some(name) = names.next::<PdfString>() {
                let dest = match names.next::<Array>() {
                    Some(array) => self.place(&array),
                    None => names.next::<Dict>().and_then(|dict| self.place(&dict.get::<Array>("D")?)),
                };
                if let Some(dest) = dest {
                    known.insert(name.as_bytes().to_vec(), dest);
                }
            }
        }
        known
    }

    fn named(&self, dests: &Dict<'a>, name: &str) -> Option<Dest> {
        let array = dests.get::<Array>(name).or_else(|| dests.get::<Dict>(name)?.get::<Array>("D"))?;
        self.place(&array)
    }

    fn entries(&self) -> Vec<Entry> {
        let mut left = MOST_ENTRIES;
        self.root.get::<Dict>("Outlines").map_or_else(Vec::new, |top| self.entries_in(&top, 0, &mut left))
    }

    fn entries_in(&self, above: &Dict<'a>, depth: usize, left: &mut usize) -> Vec<Entry> {
        let mut entries = Vec::new();
        let mut next = above.get::<Dict>("First").filter(|_| depth < DEEPEST);
        while let Some(entry) = next.filter(|_| *left > 0) {
            *left -= 1;
            let look = entry.get::<Number>("F").map_or(0, |look| look.as_i64());
            entries.push(Entry {
                title: entry.get::<PdfString>("Title").map(|title| words(&title)).unwrap_or_default(),
                target: self.target(&entry),
                bold: look & 2 != 0,
                italic: look & 1 != 0,
                inside: self.entries_in(&entry, depth + 1, left),
            });
            next = entry.get::<Dict>("Next");
        }
        entries
    }

    fn labels(&self, count: usize) -> Option<Vec<String>> {
        let mut marks: Vec<(usize, Dict)> = Vec::new();
        let mut left: Vec<(Dict, usize)> = self.root.get::<Dict>("PageLabels").map(|tree| (tree, 0)).into_iter().collect();
        while let Some((node, depth)) = left.pop() {
            if let Some(kids) = node.get::<Array>("Kids").filter(|_| depth < DEEPEST && marks.len() < count) {
                left.extend(kids.filter_iter::<Dict>().map(|kid| (kid, depth + 1)));
            }
            let Some(numbers) = node.get::<Array>("Nums") else { continue };
            let mut numbers = numbers.flex_iter();
            while let (Some(at), Some(mark)) = (numbers.next::<Number>(), numbers.next::<Dict>()) {
                marks.push((usize::try_from(at.as_i64()).ok()?, mark));
            }
        }
        marks.sort_by_key(|(at, _)| *at);
        let labels: Vec<String> = (0..count)
            .map(|page| {
                let Some((from, mark)) = marks.iter().rfind(|(at, _)| *at <= page) else { return (page + 1).to_string() };
                let first = mark.get::<Number>("St").map_or(1, |first| first.as_i64().max(1) as usize);
                let before = mark.get::<PdfString>("P").map(|text| words(&text)).unwrap_or_default();
                let style = mark.get::<Name>("S").map_or_else(String::new, |style| style.as_str().to_owned());
                format!("{before}{}", number_as(first + page - from, &style))
            })
            .collect();
        let plain = labels.iter().enumerate().all(|(at, label)| *label == (at + 1).to_string()) || labels.iter().all(String::is_empty);
        (!marks.is_empty() && !plain).then_some(labels)
    }
}

/// A page number in the style of a PDF: digits, roman numerals or letters (a, b… aa, bb).
fn number_as(number: usize, style: &str) -> String {
    match style {
        "D" => number.to_string(),
        "R" | "r" => {
            const PARTS: [(usize, &str); 13] = [
                (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"),
                (4, "IV"), (1, "I"),
            ];
            let mut left = number;
            let mut text = String::new();
            for (value, letters) in PARTS {
                // A broken file may start at any number.
                text.push_str(&letters.repeat((left / value).min(100)));
                left %= value;
            }
            if style == "r" { text.to_lowercase() } else { text }
        }
        "A" | "a" => {
            let first = if style == "A" { b'A' } else { b'a' };
            let letter = char::from(first + ((number - 1) % 26) as u8);
            std::iter::repeat_n(letter, ((number - 1) / 26 + 1).min(100)).collect()
        }
        _ => String::new(),
    }
}

/// Gathers the letters of a page into items, cut where the original cuts them: links to a selection count them.
#[derive(Default)]
struct Reader {
    sheet: Rect,
    items: Vec<TextItem>,
    now: TextItem,
    font: Option<u128>,
    /// Where the last letter ended, and its size.
    last: Option<((f32, f32), f32)>,
    /// A space was written after the last letter.
    space: bool,
}

impl Reader {
    fn close(&mut self) {
        if !self.now.text.is_empty() {
            self.items.push(std::mem::take(&mut self.now));
        }
        self.now = TextItem::default();
    }

    fn end_line(&mut self) {
        self.space = false;
        if self.now.text.is_empty() {
            self.items.push(TextItem { ends_line: true, ..self.at_last(0.) });
        } else {
            self.now.ends_line = true;
            self.close();
        }
    }

    /// An item without letters where the last one ended, as wide as told.
    fn at_last(&self, width: f32) -> TextItem {
        let ((x, y), size) = self.last.unwrap_or_default();
        let along = self.items.last().map_or((1., 0.), |item| item.along);
        TextItem { ends: vec![width], at: (x, y), along, size, ..Default::default() }
    }

    fn gap(&mut self, width: f32) {
        self.close();
        self.items.push(TextItem { text: vec![' '], ..self.at_last(width) });
        self.space = false;
    }

    /// Takes in how far a letter is from the last one.
    fn move_to(&mut self, at: (f32, f32), along: (f32, f32), size: f32) {
        let Some(((x, y), high)) = self.last else { return };
        let (right, down) = (at.0 - x, at.1 - y);
        let ahead = right * along.0 + down * along.1;
        let aside = (down * along.0 - right * along.1).abs();
        if ahead < -0.2 * size {
            if aside > 0.5 * high {
                self.end_line();
            } else {
                self.space = false;
                self.close();
            }
            return;
        }
        if aside > high {
            return self.end_line();
        }
        if ahead <= 0.03 * size {
            self.space = false;
        }
        if ahead <= 0.102 * size {
            if self.space {
                self.gap(ahead);
            }
        } else if ahead <= 0.6 * size && !self.now.text.is_empty() {
            let end = self.now.ends.last().copied().unwrap_or(0.) + ahead;
            self.now.text.push(' ');
            self.now.ends.push(end);
            self.space = false;
        } else {
            self.gap(ahead);
        }
        if aside > 0.25 * high {
            self.close();
        }
    }

    fn letter(&mut self, text: &str, font: u128, matrix: Affine, advance: f32) {
        let [a, b, c, d, x, y] = matrix.as_coeffs().map(|part| part as f32);
        let (wide, size) = (a.hypot(b) * 1000., c.hypot(d) * 1000.);
        if size <= 0. || wide <= 0. || !self.sheet.contains(Point::new(x.into(), y.into())) {
            return;
        }
        let (along, width) = ((a * 1000. / wide, b * 1000. / wide), advance / 1000. * wide);
        if self.font.is_some_and(|known| known != font) {
            self.close();
        }
        self.font = Some(font);
        if text.chars().all(char::is_whitespace) {
            self.space = true;
            return;
        }
        self.move_to((x, y), along, size);
        if self.now.text.is_empty() {
            self.now = TextItem { at: (x, y), along, size, ..Default::default() };
        }
        // Letters that are drawn as one share its width.
        let start = (x - self.now.at.0) * along.0 + (y - self.now.at.1) * along.1;
        let letters: Vec<char> = text.chars().flat_map(split_ligature).collect();
        for at in 1..=letters.len() {
            self.now.ends.push(start + width * at as f32 / letters.len() as f32);
        }
        self.now.text.extend(letters);
        self.last = Some(((x + along.0 * width, y + along.1 * width), size));
        self.space = false;
    }
}

fn split_ligature(letter: char) -> std::vec::IntoIter<char> {
    let parts = match letter {
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' => "ſt",
        'ﬆ' => "st",
        '\u{a0}' => " ",
        _ => return vec![letter].into_iter(),
    };
    parts.chars().collect::<Vec<_>>().into_iter()
}

impl<'a> Device<'a> for Reader {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let (advance, font) = match &**glyph {
                Glyph::Outline(glyph) => (glyph.advance_width().unwrap_or(0.), glyph.identifier().font_key()),
                Glyph::Type3(glyph) => (glyph.advance_width().unwrap_or(0.), 0),
            };
            let text = match glyph.as_unicode() {
                Some(BfString::Char(letter)) => letter.to_string(),
                Some(BfString::String(text)) => text,
                None => continue,
            };
            self.letter(&text, font, props.transform * glyph.transform(), advance);
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(reader: &mut Reader, text: &str, x: f64, y: f64, font: u128) {
        for (at, letter) in text.chars().enumerate() {
            // Letters of half their size.
            reader.letter(&letter.to_string(), font, Affine::new([0.01, 0., 0., -0.01, x + 5. * at as f64, y]), 500.);
        }
    }

    #[test]
    fn letters_are_gathered_as_links_count_them() {
        let mut reader = Reader { sheet: Rect::new(0., 0., 500., 500.), ..Default::default() };
        write(&mut reader, "Hola que tal ", 10., 20., 1);
        // Another font on another line leaves an empty item.
        write(&mut reader, "dos", 10., 40., 2);
        write(&mut reader, "tres", 10., 60., 2);
        write(&mut reader, "lejos", 100., 60., 2);
        reader.close();
        let texts: Vec<(String, bool)> = reader.items.iter().map(|item| (item.text.iter().collect(), item.ends_line)).collect();
        let wanted = [("Hola que tal", false), ("", true), ("dos", true), ("tres", false), (" ", false), ("lejos", false)];
        assert_eq!(texts, wanted.map(|(text, ends)| (text.to_owned(), ends)));
        let first = &reader.items[0];
        assert_eq!(first.area(5..8), Rect::new(35., f64::from(20. - 8.2f32), 50., f64::from(20. - 10. * (ASCENT - 1.))));
        assert_eq!([first.letter_at(Point::new(0., 20.)), first.letter_at(Point::new(13., 20.)), first.letter_at(Point::new(400., 20.))], [0, 1, 12]);
    }

    #[test]
    fn colors_turn_over_and_pages_have_names() {
        let turned = |mut pixel: [u8; 4]| {
            turn_over(&mut pixel, [28, 28, 28]);
            pixel
        };
        assert_eq!(turned([128, 77, 230, 255]), [76, 25, 178, 255]);
        assert_eq!(turned([0, 0, 0, 255]), [255; 4]);
        assert_eq!(turned([0, 0, 0, 0]), [28, 28, 28, 255]);
        assert_eq!([number_as(1994, "R"), number_as(4, "r"), number_as(28, "A"), number_as(7, "D")], ["MCMXCIV", "iv", "BB", "7"]);
    }

    #[test]
    fn a_file_tells_its_contents() {
        let page = "BT /F 10 Tf 20 170 Td (Hola mundo) Tj ET";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R /Outlines 5 0 R /Names << /Dests << /Names [(fin) [6 0 R /XYZ 10 150 null]] >> >> /PageLabels << /Nums [0 << /S /r >> 1 << /S /D /P (A-) >>] >> >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 /MediaBox [0 0 100 200] >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> /Annots [<< /Subtype /Link /Rect [20 100 60 120] /Dest (fin) /Border [0 0 1] >> << /Subtype /Link /Rect [20 60 60 80] /A << /S /URI /URI (https://example.org) >> >>] >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
            "<< /First 7 0 R /Last 7 0 R /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R >>".to_owned(),
            "<< /Title <FEFF00CD006E> /Parent 5 0 R /First 8 0 R /Last 8 0 R /Count -1 /Dest [3 0 R /Fit] /F 2 >>".to_owned(),
            "<< /Title (Dos) /Parent 7 0 R /A << /S /GoTo /D (fin) >> >>".to_owned(),
        ];
        let mut file = String::from("%PDF-1.7\n");
        let mut places = Vec::new();
        for (at, object) in objects.iter().enumerate() {
            places.push(file.len());
            file += &format!("{} 0 obj\n{object}\nendobj\n", at + 1);
        }
        let table = file.len();
        file += &format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        places.iter().for_each(|at| file += &format!("{at:010} 00000 n \n"));
        file += &format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF", objects.len() + 1);

        let doc = PdfDoc::open(file.into_bytes(), "").unwrap();
        assert_eq!(doc.pages, [(100., 200.); 2]);
        assert_eq!(doc.labels, Some(vec!["i".to_owned(), "A-1".to_owned()]));
        let end = Dest { page: 1, x: Some(10.), y: Some(150.), zoom: Zoom::Same };
        assert_eq!(doc.point(&end), (10., 50.));
        let chapter = &doc.entries[0];
        assert_eq!((chapter.title.as_str(), chapter.bold, &chapter.target), ("Ín", true, &Some(Target::Inside(Dest { page: 0, x: None, y: None, zoom: Zoom::Whole }))));
        assert_eq!((chapter.inside[0].title.as_str(), &chapter.inside[0].target), ("Dos", &Some(Target::Inside(end.clone()))));
        let links = doc.links(0);
        assert_eq!((links[0].area, &links[0].target, links[0].frame), (Rect::new(20., 80., 60., 100.), &Target::Inside(end), Some((1., 0))));
        assert_eq!((&links[1].target, links[1].frame), (&Target::Web("https://example.org".into()), None));
        let text = doc.text(0);
        assert_eq!(text[0].text.iter().collect::<String>(), "Hola mundo");
        let (width, height, pixels) = doc.picture(0, 1.5, None).unwrap();
        assert_eq!((width, height, pixels.len()), (150, 300, 150 * 300 * 4));
        assert_eq!(pixels[..4], [255; 4]);
        assert!(pixels.chunks(4).any(|pixel| pixel[0] < 90));
        assert!(doc.picture(9, 1., None).is_none());
    }

    #[test]
    fn a_file_that_is_not_a_pdf_is_told() {
        assert_eq!(PdfDoc::open(b"nada".to_vec(), "").err(), Some(OpenError::Broken));
    }
}
