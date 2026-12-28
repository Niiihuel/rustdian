//! The PDF view: where its pages are, what is chosen and what is still to be drawn (Fase 2 spec, «PDF»).

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui::{Bounds, Pixels, Point, RenderImage, ScrollHandle, Size, point, px};
use hayro::kurbo;
use serde::{Deserialize, Serialize};

use crate::pdf_doc::{Dest, PageLink, PdfDoc, TextItem, Zoom};

/// Pixels of a point at the scale 1.
const POINT: f32 = 96. / 72.;
pub const BAR: f32 = 12.;
const SCALES: Range<f32> = 0.1..10.;
/// Around a page that fits, across and down.
const MARGINS: (f32, f32) = (40., 16.);
/// Between the pages without a frame, and above their first one.
const GAP: f32 = 14.;
/// How much the frames of two pages side by side share.
const SHARED: f32 = 7.;
/// Above what a search or a link shows.
const ABOVE_FOUND: f32 = 50.;
pub const SIDE_TURN: Duration = Duration::from_millis(275);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Spread {
    #[default]
    Single,
    Odd,
    Even,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Side {
    #[default]
    Closed,
    Pages,
    Contents,
}

/// How a file was being read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPlace {
    pub path: String,
    page: usize,
    /// From the corner of the page, in points.
    at: (f32, f32),
    zoom: Zoom,
    spread: Spread,
    side: Side,
    side_width: f32,
}

/// Where each page is drawn, frame included, for the size of the view that it was made for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheets {
    pub boxes: Vec<Bounds<f32>>,
    pub frame: f32,
    pub size: (f32, f32),
    pub scale: f32,
}

impl Sheets {
    fn new(pages: &[(f32, f32)], scale: f32, spread: Spread, framed: bool, wide: f32) -> Self {
        let unit = scale * POINT;
        let frame = if framed { (4. * unit).floor() } else { 0. };
        // Decimals that only come from the arithmetic must not take a pixel.
        let whole = |side: f32| (side * unit + 0.001).floor() + frame * 2.;
        let mut sheets = Self { boxes: Vec::with_capacity(pages.len()), frame, size: (0., 0.), scale };
        let shared = if framed { SHARED } else { -GAP };
        let mut top = 0.;
        let mut at = 0;
        while at < pages.len() {
            let many = match spread {
                Spread::Single => 1,
                Spread::Even if at == 0 => 1,
                _ => 2,
            };
            let row = &pages[at..(at + many).min(pages.len())];
            let across = row.iter().map(|page| whole(page.0) - shared).sum::<f32>() + shared;
            let high = row.iter().map(|page| whole(page.1)).fold(0., f32::max);
            let mut left = ((wide - across) / 2.).max(0.);
            for page in row {
                let (width, height) = (whole(page.0), whole(page.1));
                sheets.boxes.push(Bounds { origin: point(left, top + (high - height) / 2.), size: gpui::size(width, height) });
                left += width - shared;
            }
            sheets.size.0 = sheets.size.0.max(across);
            top += high + if framed { 0. } else { GAP };
            at += row.len();
        }
        sheets.size.1 = top;
        sheets
    }
}

/// The scale with which a page fits, or the one that was asked for.
fn scale_for(zoom: Zoom, now: f32, page: (f32, f32), spread: Spread, framed: bool, view: (f32, f32)) -> f32 {
    let margins = if framed { MARGINS } else { (0., 0.) };
    let across = (view.0 - margins.0) / (page.0 * POINT) / if spread == Spread::Single { 1. } else { 2. };
    let down = (view.1 - margins.1) / (page.1 * POINT);
    let scale = match zoom {
        Zoom::Same => now,
        Zoom::To(scale) => scale,
        Zoom::Width => across,
        Zoom::Height => down,
        Zoom::Whole => across.min(down),
    };
    scale.clamp(SCALES.start, SCALES.end)
}

/// The scale after some steps of the buttons.
pub fn stepped(mut scale: f32, steps: i32) -> f32 {
    for _ in 0..steps.abs() {
        // The small part keeps 0.9 × 1.1 from jumping over a step.
        scale = if steps > 0 { (scale * 11. - 0.0001).ceil() / 10. } else { (scale / 1.1 * 10. + 0.0001).floor() / 10. };
        scale = scale.clamp(SCALES.start, SCALES.end);
    }
    scale
}

/// A letter: its page, its item and its place there.
pub type Spot = (usize, usize, usize);

/// The ends of what a link to a selection marks: item and letter of each.
pub type Marked = [usize; 4];

/// Where to go once the pages have a place.
#[derive(Debug, Clone, PartialEq)]
pub enum Jump {
    To(Dest),
    Back(PdfPlace),
    /// Waits for the text of the page.
    Mark(usize, Lit),
}

/// What a link lights up.
#[derive(Debug, Clone, PartialEq)]
pub enum Lit {
    Text(Marked),
    /// A link of the page, by its name.
    Link(String),
}

/// Around a link that is lit.
pub const LIT_FRAME: f32 = 8.;

/// What follows the name of the file in a link: `#page=3&offset=72,780` or `#page=1&selection=8,7,10,46`.
pub fn jumps(part: &str) -> Vec<Jump> {
    let value = |name: &str| part.trim_start_matches('#').split('&').find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='));
    let Some(page) = value("page").map(|page| page.parse::<usize>().unwrap_or(1).max(1) - 1) else { return Vec::new() };
    let offset: Vec<Option<f32>> = value("offset").into_iter().flat_map(|all| all.split(',')).map(|side| side.trim().parse().ok()).collect();
    let side = |at: usize| offset.get(at).copied().flatten();
    let dest = match side(2) {
        None => Dest { page, x: None, y: side(1), zoom: Zoom::Width },
        Some(zoom) => Dest { page, x: side(0), y: side(1), zoom: if zoom > 0. { Zoom::To(zoom) } else { Zoom::Same } },
    };
    let marked: Vec<usize> = value("selection").into_iter().flat_map(|all| all.split(',')).filter_map(|side| side.parse().ok()).collect();
    let mut jumps = vec![Jump::To(dest)];
    jumps.extend(<Marked>::try_from(marked).ok().map(|marked| Jump::Mark(page, Lit::Text(marked))));
    jumps.extend(value("annotation").map(|name| Jump::Mark(page, Lit::Link(name.into()))));
    jumps
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FindOptions {
    pub all: bool,
    pub case: bool,
    pub accents: bool,
    pub words: bool,
}

/// The text of a page to search in, with the letter that each character comes from.
fn searchable(items: &[TextItem], options: FindOptions) -> (Vec<char>, Vec<(usize, usize)>) {
    let (mut text, mut places) = (Vec::new(), Vec::new());
    for (at, item) in items.iter().enumerate() {
        for (letter, char) in item.text.iter().enumerate() {
            let before = text.len();
            let char = if options.accents { *char } else { without_accent(*char) };
            if options.case { text.push(char) } else { text.extend(char.to_lowercase()) }
            places.resize(places.len() + text.len() - before, (at, letter));
        }
        if item.ends_line {
            text.push(' ');
            places.push((at, item.text.len()));
        }
    }
    (text, places)
}

/// The letter without what is over or under it.
/// shortcut: only the letters of European languages, take the tables of Unicode if others are missed.
fn without_accent(letter: char) -> char {
    const PLAIN: [(&str, char); 24] = [
        ("áàâäãåāăą", 'a'), ("éèêëēĕėęě", 'e'), ("íìîïĩīĭįı", 'i'), ("óòôöõøōŏő", 'o'), ("úùûüũūŭůűų", 'u'), ("ñńņň", 'n'), ("çćĉċč", 'c'),
        ("ýÿŷ", 'y'), ("śŝşšș", 's'), ("źżž", 'z'), ("ğĝġģ", 'g'), ("ťţț", 't'), ("ÁÀÂÄÃÅĀĂĄ", 'A'), ("ÉÈÊËĒĔĖĘĚ", 'E'), ("ÍÌÎÏĨĪĬĮİ", 'I'),
        ("ÓÒÔÖÕØŌŎŐ", 'O'), ("ÚÙÛÜŨŪŬŮŰŲ", 'U'), ("ÑŃŅŇ", 'N'), ("ÇĆĈĊČ", 'C'), ("ÝŸŶ", 'Y'), ("ŚŜŞŠȘ", 'S'), ("ŹŻŽ", 'Z'), ("ĞĜĠĢ", 'G'),
        ("ŤŢȚ", 'T'),
    ];
    if letter.is_ascii() {
        return letter;
    }
    PLAIN.iter().find(|(with, _)| with.contains(letter)).map_or(letter, |(_, plain)| *plain)
}

/// Where a text is in a page, by item and letter.
pub fn matches_in(items: &[TextItem], query: &str, options: FindOptions) -> Vec<Marked> {
    let wanted = searchable(&[TextItem::plain(query.trim(), false)], options).0;
    let (text, places) = searchable(items, options);
    if wanted.is_empty() || text.len() < wanted.len() {
        return Vec::new();
    }
    let letter = |at: Option<usize>| at.and_then(|at| text.get(at)).is_some_and(|letter| letter.is_alphanumeric());
    let mut found = Vec::new();
    let mut at = 0;
    while at + wanted.len() <= text.len() {
        let end = at + wanted.len();
        let alone = !options.words || !letter(at.checked_sub(1)) && !letter(Some(end));
        if alone && text[at..end] == wanted {
            let ((from, first), (to, last)) = (places[at], places[end - 1]);
            found.push([from, first, to, last + 1]);
            at = end;
        } else {
            at += 1;
        }
    }
    found
}

pub struct Find {
    /// What the matches are of.
    pub query: String,
    pub options: FindOptions,
    /// Page and place of each.
    pub found: Vec<(usize, Marked)>,
    pub current: usize,
    /// Still to be searched.
    pub pending: bool,
    /// Tells apart the waits after each letter.
    pub turn: usize,
    pub settings: bool,
    /// The setting that was just changed.
    pub switched: Option<&'static str>,
}

pub enum Stage {
    Reading,
    Broken,
    /// Whether a password was tried.
    Locked(bool),
    Ready(Arc<PdfDoc>),
}

pub struct Picture {
    /// `None` if it could not be drawn.
    pub image: Option<Arc<RenderImage>>,
    scale: f32,
    dark: bool,
}

impl Picture {
    /// Whether it was drawn for this scale, on a screen of any density.
    pub fn fresh(&self, unit: f32) -> bool {
        self.scale > 0. && ((self.scale / unit) * 4.).fract().abs() < 0.001
    }

    pub fn density(&self, unit: f32) -> f32 {
        self.scale / unit
    }
}

/// What is to be done next, away from the interface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Want {
    Text(usize),
    AllText,
    Picture(usize, f32),
    Thumb(usize, f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Over {
    #[default]
    Nothing,
    Text,
    Link(usize, usize),
}

pub struct PdfView {
    pub path: PathBuf,
    pub stamp: Option<SystemTime>,
    pub stage: Stage,
    /// In a note: without frames and without its place being kept. This is when it was last drawn.
    pub inside: Option<Instant>,
    /// The height that it has in the note and the width that it was for.
    pub tall: Option<(Pixels, f32)>,
    pub zoom: Zoom,
    pub spread: Spread,
    pub side: Side,
    pub side_width: f32,
    /// When the side bar started to come or go, and from which panel.
    pub side_turn: Option<(Instant, Side)>,
    pub side_drag: bool,
    /// The place of the view in the window, as it was drawn.
    /// Its top is under the bar.
    pub area: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub scroll: ScrollHandle,
    pub thumbs_scroll: ScrollHandle,
    pub sheets: Sheets,
    /// What the sheets were made for.
    fitted: Option<(Zoom, f32, Spread, (f32, f32))>,
    pub jumps: Vec<Jump>,
    pub page: usize,
    pub pictures: HashMap<usize, Picture>,
    pub thumbs: HashMap<usize, Picture>,
    pub text: HashMap<usize, Arc<Vec<TextItem>>>,
    pub links: HashMap<usize, Arc<Vec<PageLink>>>,
    pub busy: bool,
    pub picked: Option<(Spot, Spot)>,
    pub picking: bool,
    pub marked: Option<(usize, Lit)>,
    pub find: Option<Find>,
    /// The search goes on where it was when it opens again.
    pub closed_find: Option<Find>,
    pub over: Over,
    /// What was under the button when it went down.
    pub pressed: Over,
    /// The entry of the contents that is lit, by its number.
    pub entry: Option<usize>,
    /// The panel that the button of the side bar opens.
    pub last_side: Side,
    pub password: String,
    /// What the wheel turned without being enough for a step.
    pub turned: f32,
    /// The selection is to be copied once all the text is there.
    pub copying: bool,
}

impl PdfView {
    pub fn new(path: PathBuf, inside: Option<Instant>) -> Self {
        Self {
            path,
            stamp: None,
            stage: Stage::Reading,
            inside,
            tall: None,
            zoom: Zoom::Width,
            spread: Spread::Single,
            side: Side::Closed,
            side_width: 140.,
            side_turn: None,
            side_drag: false,
            area: Default::default(),
            scroll: ScrollHandle::new(),
            thumbs_scroll: ScrollHandle::new(),
            sheets: Sheets::default(),
            fitted: None,
            jumps: Vec::new(),
            page: 0,
            pictures: HashMap::new(),
            thumbs: HashMap::new(),
            text: HashMap::new(),
            links: HashMap::new(),
            busy: false,
            picked: None,
            picking: false,
            marked: None,
            find: None,
            closed_find: None,
            over: Over::Nothing,
            pressed: Over::Nothing,
            entry: None,
            last_side: Side::Pages,
            password: String::new(),
            turned: 0.,
            copying: false,
        }
    }

    pub fn doc(&self) -> Option<&Arc<PdfDoc>> {
        match &self.stage {
            Stage::Ready(doc) => Some(doc),
            _ => None,
        }
    }

    /// Shows another file, or the same one after it changed.
    pub fn show(&mut self, doc: PdfDoc) {
        self.text.clear();
        self.links.clear();
        self.busy = false;
        (self.picked, self.marked, self.entry, self.fitted) = (None, None, None, None);
        for picture in self.pictures.values_mut().chain(self.thumbs.values_mut()) {
            // They stay until the new ones are drawn.
            picture.scale = 0.;
        }
        self.closed_find = None;
        if let Some(find) = &mut self.find {
            find.pending = true;
        }
        self.page = self.page.min(doc.pages.len() - 1);
        self.stage = Stage::Ready(Arc::new(doc));
    }

    /// The number of a page, or the name that the file gives it.
    pub fn page_name(&self, page: usize) -> String {
        let Some(doc) = self.doc() else { return "0".into() };
        let named = doc.labels.as_ref().and_then(|labels| labels.get(page).cloned());
        named.unwrap_or_else(|| (page + 1).to_string())
    }

    /// From the corner of the pages to that of the view.
    pub fn at(&self) -> (f32, f32) {
        let offset = self.scroll.offset();
        (-f32::from(offset.x), -f32::from(offset.y))
    }

    pub fn go(&mut self, (x, y): (f32, f32)) {
        let seen = self.seen();
        let most = ((self.sheets.size.0 - seen.0).max(0.), (self.sheets.size.1 - seen.1).max(0.));
        self.scroll.set_offset(point(px(-x.clamp(0., most.0).round()), px(-y.clamp(0., most.1).round())));
    }

    /// The view without its scroll bars.
    pub fn seen(&self) -> (f32, f32) {
        self.fitted.map_or((0., 0.), |(.., view)| view)
    }

    /// Puts the pages in their place. `hold` stays where it is when the scale changes.
    pub fn settle(&mut self, view: Size<Pixels>, hold: Option<(f32, f32)>) {
        let Some(doc) = self.doc().cloned() else { return };
        let whole = (f32::from(view.width), f32::from(view.height));
        if whole.0 < 1. || whole.1 < 1. {
            return;
        }
        let made = |seen: (f32, f32)| {
            let scale = scale_for(self.zoom, self.sheets.scale, doc.pages[self.page.min(doc.pages.len() - 1)], self.spread, self.inside.is_none(), seen);
            if self.fitted.is_some_and(|(_, _, spread, view)| (spread, view, self.sheets.scale) == (self.spread, seen, scale)) {
                return self.sheets.clone();
            }
            Sheets::new(&doc.pages, scale, self.spread, self.inside.is_none(), seen.0)
        };
        // With both bars, then without the ones that are not needed.
        let mut seen = (whole.0 - BAR, whole.1);
        let mut sheets = made(seen);
        if sheets.size.0 > seen.0 {
            seen.1 = whole.1 - BAR;
            sheets = made(seen);
        }
        if sheets.size.1 <= seen.1 {
            let wider = (whole.0, seen.1);
            let without = made(wider);
            if without.size.1 <= wider.1 {
                (seen, sheets) = (wider, without);
            }
        }
        let fitted = Some((self.zoom, sheets.scale, self.spread, seen));
        if fitted != self.fitted {
            let before = std::mem::replace(&mut self.sheets, sheets);
            let known = self.fitted.is_some();
            self.fitted = fitted;
            if known && before != self.sheets {
                self.keep_place(&before, hold, &doc);
            }
        }
        self.jump(&doc);
        self.track_page();
    }

    /// Scrolls to what was at the corner of the view before the pages moved.
    fn keep_place(&mut self, before: &Sheets, hold: Option<(f32, f32)>, doc: &PdfDoc) {
        let (x, y) = self.at();
        let Some(page) = before.boxes.iter().position(|sheet| sheet.origin.y + sheet.size.height > y) else { return };
        let (old, new) = (before.boxes[page], self.sheets.boxes[page]);
        // In whole points from the bottom of the page and without the new frame, as in the original.
        let (was, unit, high) = (before.scale * POINT, self.unit(), doc.pages[page].1);
        let left = ((x - old.origin.x - before.frame) / was).round();
        let top = high - (high - (y - old.origin.y - before.frame) / was).round();
        self.go((new.origin.x + left * unit, new.origin.y + top * unit));
        if let Some(hold) = hold {
            let (more, (x, y)) = (self.sheets.scale / before.scale - 1., self.at());
            self.go((x + hold.0 * more, y + hold.1 * more));
        }
    }

    pub fn set_spread(&mut self, spread: Spread) {
        let page = self.page;
        self.spread = spread;
        self.settle(self.view_size(), None);
        self.go_to_page(page);
    }

    /// Changes the scale by some steps of the buttons.
    pub fn step_zoom(&mut self, steps: i32, hold: Option<(f32, f32)>) {
        if self.doc().is_none() {
            return;
        }
        self.zoom = Zoom::To(stepped(self.sheets.scale, steps));
        let view = self.view_size();
        self.settle(view, Some(hold.unwrap_or((f32::from(view.width) / 2., f32::from(view.height) / 2.))));
    }

    /// The room for the pages, once the side bar and the search are where they go.
    pub fn view_size(&self) -> Size<Pixels> {
        let area = self.area.get().size;
        let side = if self.side == Side::Closed || self.inside.is_some() { 0. } else { self.side_width };
        gpui::size(area.width - px(side), area.height - px(self.find_height()))
    }

    /// The line under the search is over the pages.
    pub fn find_height(&self) -> f32 {
        if self.find.is_some() { 42. } else { 0. }
    }

    fn jump(&mut self, doc: &PdfDoc) {
        while !self.jumps.is_empty() {
            match self.jumps[0].clone() {
                Jump::To(dest) if dest.page >= doc.pages.len() => {}
                Jump::To(dest) => {
                    if dest.zoom != Zoom::Same && dest.zoom != self.zoom {
                        self.zoom = dest.zoom;
                        self.page = dest.page;
                        return self.settle(self.view_size(), None);
                    }
                    let (sheet, unit) = (self.sheets.boxes[dest.page], self.sheets.scale * POINT);
                    let (x, y) = doc.point(&dest);
                    self.go((sheet.origin.x + x * unit, sheet.origin.y + y * unit));
                }
                Jump::Back(place) => {
                    let page = place.page.min(doc.pages.len() - 1);
                    let (sheet, unit) = (self.sheets.boxes[page], self.sheets.scale * POINT);
                    self.go((sheet.origin.x + place.at.0 * unit, sheet.origin.y + place.at.1 * unit));
                }
                Jump::Mark(page, lit) => {
                    let Some(items) = self.text.get(&page) else {
                        if page < doc.pages.len() {
                            return;
                        }
                        self.jumps.remove(0);
                        continue;
                    };
                    let links = self.links.get(&page).into_iter().flat_map(|links| links.iter());
                    let top = match &lit {
                        Lit::Text([item, letter, ..]) => items.get(*item).map(|item| item.area(*letter..letter + 1).y0 as f32),
                        Lit::Link(name) => links.filter(|link| link.name.as_ref() == Some(name)).map(|link| link.area.y0 as f32 - LIT_FRAME / self.units(page).1).next(),
                    };
                    if let Some(top) = top {
                        self.marked = Some((page, lit));
                        self.show_at(page, top);
                    }
                }
            }
            self.jumps.remove(0);
        }
    }

    /// Scrolls so that what is at this height of a page is near the top.
    fn show_at(&mut self, page: usize, top: f32) {
        let y = self.sheets.boxes[page].origin.y + top * self.units(page).1 - ABOVE_FOUND;
        self.go((self.at().0, y));
    }

    pub fn go_to_page(&mut self, page: usize) {
        if let Some(sheet) = self.sheets.boxes.get(page) {
            self.go((self.at().0, sheet.origin.y));
        }
    }

    /// The pages in view, with how much of each is seen.
    pub fn in_view(&self) -> Vec<(usize, f32)> {
        let (top, high) = (self.at().1, self.seen().1);
        let first = self.sheets.boxes.partition_point(|sheet| sheet.origin.y + sheet.size.height <= top);
        let seen = self.sheets.boxes[first..].iter().enumerate().take_while(|(_, sheet)| sheet.origin.y < top + high);
        seen.map(|(at, sheet)| {
            let part = (sheet.origin.y + sheet.size.height).min(top + high) - sheet.origin.y.max(top);
            (first + at, part / sheet.size.height)
        }).collect()
    }

    /// The page in use is the one that is seen the most; it stays while it is seen whole.
    fn track_page(&mut self) {
        let seen = self.in_view();
        if seen.iter().any(|(page, part)| *page == self.page && *part > 0.999) {
            return;
        }
        let most = seen.iter().copied().reduce(|best, page| if page.1 > best.1 + 0.001 { page } else { best });
        self.page = most.map_or(self.page, |(page, _)| page);
    }

    pub fn place(&self, path: String) -> Option<PdfPlace> {
        self.fitted?;
        let ((x, y), unit) = (self.at(), self.sheets.scale * POINT);
        let page = self.sheets.boxes.iter().position(|sheet| sheet.origin.y + sheet.size.height > y).unwrap_or(0);
        let sheet = self.sheets.boxes[page];
        let zoom = self.zoom;
        let at = ((x - sheet.origin.x) / unit, (y - sheet.origin.y) / unit);
        Some(PdfPlace { path, page, at, zoom, spread: self.spread, side: self.side, side_width: self.side_width })
    }

    /// Goes on as the file was left.
    pub fn recall(&mut self, place: PdfPlace) {
        (self.zoom, self.spread, self.side) = (place.zoom, place.spread, place.side);
        self.side_width = place.side_width.clamp(100., 1000.);
        self.page = place.page;
        self.jumps.push(Jump::Back(place));
    }

    /// The first thing that is missing of what is seen.
    pub fn want(&self, density: f32, dark: bool) -> Option<Want> {
        let doc = self.doc()?;
        if self.busy || self.fitted.is_none() {
            return None;
        }
        let waiting = self.jumps.iter().find_map(|jump| match jump {
            Jump::Mark(page, _) => Some(*page),
            _ => None,
        });
        let seen: Vec<usize> = self.in_view().into_iter().map(|(page, _)| page).collect();
        let (first, last) = (*seen.first()?, *seen.last()?);
        if let Some(page) = waiting.into_iter().chain(seen.iter().copied()).find(|page| *page < doc.pages.len() && !self.text.contains_key(page)) {
            return Some(Want::Text(page));
        }
        let scale = self.sheets.scale * POINT * density;
        let stale = |pictures: &HashMap<usize, Picture>, page: usize, scale: f32| {
            pictures.get(&page).is_none_or(|picture| picture.scale != scale || picture.dark != dark)
        };
        let near = first.checked_sub(1).into_iter().chain((last + 1 < doc.pages.len()).then_some(last + 1));
        let now = seen.iter().copied().find(|page| stale(&self.pictures, *page, scale));
        if let Some(page) = now {
            return Some(Want::Picture(page, scale));
        }
        if self.side == Side::Pages {
            let thumb = self.thumbs_in_view(doc).into_iter().find(|page| stale(&self.thumbs, *page, thumb_scale(doc, *page, density)));
            if let Some(page) = thumb {
                return Some(Want::Thumb(page, thumb_scale(doc, page, density)));
            }
        }
        if (self.copying || self.find.as_ref().is_some_and(|find| find.pending)) && !self.has_all_text() {
            return Some(Want::AllText);
        }
        near.into_iter().find(|page| stale(&self.pictures, *page, scale)).map(|page| Want::Picture(page, scale))
    }

    pub fn thumbs_in_view(&self, doc: &PdfDoc) -> Vec<usize> {
        let (top, high) = (-f32::from(self.thumbs_scroll.offset().y), f32::from(self.area.get().size.height));
        let columns = self.thumb_columns();
        let mut y = 12.;
        let mut seen = Vec::new();
        for (at, size) in doc.pages.iter().enumerate() {
            let height = thumb_height(*size) + 20.;
            if y + height > top && y < top + high {
                seen.push(at);
            }
            if (at + 1) % columns == 0 {
                y += height;
            }
        }
        seen
    }

    /// Brings the one of the page in use into view.
    pub fn reveal_thumb(&self) {
        let Some(doc) = self.doc().filter(|_| self.side == Side::Pages) else { return };
        let row = self.page / self.thumb_columns();
        let top: f32 = 12. + doc.pages.iter().step_by(self.thumb_columns()).take(row).map(|page| thumb_height(*page) + 20.).sum::<f32>();
        let bottom = top + thumb_height(doc.pages[self.page]) + 16.;
        let (view, now) = (f32::from(self.view_size().height) - BAR, -f32::from(self.thumbs_scroll.offset().y));
        let to = if top < now { top } else if bottom > now + view { bottom - view } else { return };
        self.thumbs_scroll.set_offset(point(px(0.), px(-to)));
    }

    fn thumb_columns(&self) -> usize {
        // With 4 between them and a padding of 12, beside the scroll bar.
        (((self.side_width - 1. - BAR - 24. + 4.) / (THUMB_BOX + 4.)).floor() as usize).max(1)
    }

    pub fn thumbs_height(&self, doc: &PdfDoc) -> f32 {
        20. + doc.pages.iter().step_by(self.thumb_columns()).map(|page| thumb_height(*page) + 20.).sum::<f32>()
    }

    pub fn keep_picture(&mut self, page: usize, scale: f32, dark: bool, image: Option<Arc<RenderImage>>, thumb: bool) -> Vec<Arc<RenderImage>> {
        let seen: Vec<usize> = self.in_view().into_iter().map(|(page, _)| page).collect();
        let pictures = if thumb { &mut self.thumbs } else { &mut self.pictures };
        let mut gone: Vec<_> = pictures.insert(page, Picture { image, scale, dark }).and_then(|old| old.image).into_iter().collect();
        if !thumb && let (Some(first), Some(last)) = (seen.first(), seen.last()) {
            let near = first.saturating_sub(2)..last + 3;
            gone.extend(self.pictures.extract_if(|page, _| !near.contains(page)).filter_map(|(_, picture)| picture.image));
        }
        gone
    }

    // --- Text

    /// Pixels of a point.
    pub fn unit(&self) -> f32 {
        self.sheets.scale * POINT
    }

    /// The same across and down a page, whose sides are whole pixels.
    fn units(&self, page: usize) -> (f32, f32) {
        let (Some(doc), sheet) = (self.doc(), self.sheets.boxes[page].size) else { return (self.unit(), self.unit()) };
        let ((width, height), frame) = (doc.pages[page], self.sheets.frame * 2.);
        ((sheet.width - frame) / width, (sheet.height - frame) / height)
    }

    /// Where a part of a page is drawn, from the corner of the page.
    pub fn area_of(&self, page: usize, area: kurbo::Rect) -> Bounds<Pixels> {
        let units = self.units(page);
        let place = |x: f64, y: f64| point(px(x as f32 * units.0), px(y as f32 * units.1));
        Bounds::from_corners(place(area.x0, area.y0), place(area.x1, area.y1))
    }

    pub fn has_all_text(&self) -> bool {
        self.doc().is_some_and(|doc| self.text.len() >= doc.pages.len())
    }

    pub fn pick_all(&mut self) {
        if let Some(doc) = self.doc() {
            self.picked = Some(((0, 0, 0), (doc.pages.len() - 1, usize::MAX, 0)));
        }
    }

    /// Where the text of a page ends.
    pub fn last_spot(&self, page: usize) -> (usize, usize) {
        let items = self.text.get(&page).map(|items| items.as_slice()).unwrap_or_default();
        (items.len().saturating_sub(1), items.last().map_or(0, |item| item.text.len()))
    }

    /// The page under a point of the window, and the point in it.
    pub fn page_at(&self, position: Point<Pixels>) -> Option<(usize, kurbo::Point)> {
        let place = position - self.scroll.bounds().origin;
        let (x, y) = (f32::from(place.x) + self.at().0, f32::from(place.y) + self.at().1);
        let nearest = |sheet: &Bounds<f32>| {
            let aside = (sheet.origin.x - x).max(x - sheet.origin.x - sheet.size.width).max(0.);
            let away = (sheet.origin.y - y).max(y - sheet.origin.y - sheet.size.height).max(0.);
            aside + away
        };
        let (page, sheet) = self.sheets.boxes.iter().enumerate().min_by(|a, b| nearest(a.1).total_cmp(&nearest(b.1)))?;
        let unit = self.sheets.scale * POINT;
        let inside = |at: f32, start: f32| f64::from((at - start - self.sheets.frame) / unit);
        Some((page, kurbo::Point::new(inside(x, sheet.origin.x), inside(y, sheet.origin.y))))
    }

    /// The nearest letter, and whether the point is over a text.
    pub fn spot_at(&self, position: Point<Pixels>) -> Option<(Spot, bool)> {
        let (page, at) = self.page_at(position)?;
        let items = self.text.get(&page)?;
        let away = |item: &TextItem| {
            let area = item.area(0..item.text.len());
            let (aside, off) = ((area.x0 - at.x).max(at.x - area.x1).max(0.), (area.y0 - at.y).max(at.y - area.y1).max(0.));
            // The line counts before the place in it.
            off * 1000. + aside
        };
        let (index, item) = items.iter().enumerate().filter(|(_, item)| !item.text.is_empty()).min_by(|a, b| away(a.1).total_cmp(&away(b.1)))?;
        Some(((page, index, item.letter_at(at)), away(item) == 0.))
    }

    pub fn over_at(&self, position: Point<Pixels>) -> Over {
        if !self.scroll.bounds().contains(&position) {
            return Over::Nothing;
        }
        let link = self.page_at(position).and_then(|(page, at)| {
            let links = self.links.get(&page)?;
            Some(Over::Link(page, links.iter().rposition(|link| link.area.contains(at))?))
        });
        link.unwrap_or_else(|| if self.spot_at(position).is_some_and(|(_, over)| over) { Over::Text } else { Over::Nothing })
    }

    /// Two clicks take the word, three the whole item.
    pub fn press(&mut self, spot: Spot, clicks: usize, extend: bool) {
        self.picking = true;
        let (page, index, letter) = spot;
        let Some(item) = self.text.get(&page).and_then(|items| items.get(index)) else { return };
        let end = item.text.len();
        self.picked = Some(match clicks {
            2 => {
                let word = |at: &usize| item.text[*at].is_alphanumeric();
                let from = (0..letter).rev().find(|at| !word(at)).map_or(0, |at| at + 1);
                let to = (letter..end).find(|at| !word(at)).unwrap_or(end);
                ((page, index, from), (page, index, to))
            }
            3.. => ((page, index, 0), (page, index, end)),
            _ if extend => (self.picked.map_or(spot, |(from, _)| from), spot),
            _ => (spot, spot),
        });
    }

    /// The ends of the selection, in order, if there is one.
    pub fn selection(&self) -> Option<(Spot, Spot)> {
        self.picked.filter(|(from, to)| from != to).map(|(from, to)| (from.min(to), from.max(to)))
    }

    pub fn selected_text(&self) -> String {
        let Some((from, to)) = self.selection() else { return String::new() };
        let mut text = String::new();
        for page in from.0..=to.0 {
            let Some(items) = self.text.get(&page) else { continue };
            for (at, item) in items.iter().enumerate() {
                let letters = part_of(item, (page, at), from, to);
                text.extend(&item.text[letters.clone()]);
                // The end of the line counts if the selection goes past it.
                if item.ends_line && (page, at) >= (from.0, from.1) && (page, at) < (to.0, to.1) {
                    text.push(' ');
                }
            }
        }
        text
    }

    /// The boxes of a stretch of text of a page, in pixels from the corner of the page.
    pub fn boxes_of(&self, page: usize, from: Spot, to: Spot) -> Vec<Bounds<Pixels>> {
        self.boxes(page, from, to, false)
    }

    /// The same with the ends of the lines, which are chosen as a space.
    pub fn selected_boxes(&self, page: usize, from: Spot, to: Spot) -> Vec<Bounds<Pixels>> {
        self.boxes(page, from, to, true)
    }

    fn boxes(&self, page: usize, from: Spot, to: Spot, ends: bool) -> Vec<Bounds<Pixels>> {
        let items = self.text.get(&page).map(|items| items.as_slice()).unwrap_or_default();
        items
            .iter()
            .enumerate()
            .filter_map(|(at, item)| {
                let letters = part_of(item, (page, at), from, to);
                let mut area = (!letters.is_empty()).then(|| item.area(letters))?;
                if ends {
                    // A line of text is taller than its letters.
                    let high = area.height();
                    area = area.inflate(0., high * 0.075);
                    if item.ends_line && (page, at) < (to.0, to.1) {
                        area.x1 += high * 0.25;
                    }
                }
                Some(self.area_of(page, area))
            })
            .collect()
    }

    // --- Search

    /// Searches again; the text of every page must be there.
    pub fn search(&mut self) {
        let from = self.page;
        let Some(find) = &mut self.find else { return };
        let mut pages: Vec<_> = self.text.iter().collect();
        pages.sort_by_key(|(page, _)| **page);
        find.found = pages
            .into_iter()
            .flat_map(|(page, items)| matches_in(items, &find.query, find.options).into_iter().map(|found| (*page, found)))
            .collect();
        find.pending = false;
        find.current = find.found.iter().position(|(page, _)| *page >= from).unwrap_or(0);
        self.show_found();
    }

    pub fn step_found(&mut self, back: bool) {
        let Some(find) = self.find.as_mut().filter(|find| !find.found.is_empty()) else { return };
        let many = find.found.len();
        find.current = (find.current + if back { many - 1 } else { 1 }) % many;
        self.show_found();
    }

    fn show_found(&mut self) {
        let Some((page, [item, letter, ..])) = self.find.as_ref().and_then(|find| find.found.get(find.current)).copied() else { return };
        let top = self.text.get(&page).and_then(|items| items.get(item)).map(|item| item.area(letter..letter + 1).y0);
        self.show_at(page, top.unwrap_or(0.) as f32);
    }
}

/// The same shape without parts that are twice in it, and whether there were any.
pub fn joined(boxes: &[Bounds<Pixels>]) -> (Vec<Bounds<Pixels>>, bool) {
    let twice = boxes.iter().enumerate().any(|(at, one)| boxes[at + 1..].iter().any(|other| one.intersects(other)));
    if !twice {
        return (boxes.to_vec(), false);
    }
    let mut sides: Vec<Pixels> = boxes.iter().flat_map(|area| [area.top(), area.bottom()]).collect();
    sides.sort_by(|a, b| a.partial_cmp(b).expect("they are numbers"));
    let mut parts: Vec<Bounds<Pixels>> = Vec::new();
    for pair in sides.windows(2).filter(|pair| pair[0] < pair[1]) {
        let mut row: Vec<_> = boxes.iter().filter(|area| area.top() <= pair[0] && area.bottom() >= pair[1]).map(|area| (area.left(), area.right())).collect();
        row.sort_by(|a, b| a.partial_cmp(b).expect("they are numbers"));
        let mut open: Option<(Pixels, Pixels)> = None;
        for (left, right) in row {
            open = match open {
                Some((from, to)) if left <= to => Some((from, to.max(right))),
                _ => {
                    parts.extend(open.map(|(from, to)| Bounds::from_corners(point(from, pair[0]), point(to, pair[1]))));
                    Some((left, right))
                }
            };
        }
        parts.extend(open.map(|(from, to)| Bounds::from_corners(point(from, pair[0]), point(to, pair[1]))));
    }
    (parts, true)
}

/// The letters of an item between two spots.
fn part_of(item: &TextItem, (page, at): (usize, usize), from: Spot, to: Spot) -> Range<usize> {
    let end = item.text.len();
    let start = if (page, at) < (from.0, from.1) { end } else if (page, at) == (from.0, from.1) { from.2.min(end) } else { 0 };
    let stop = if (page, at) > (to.0, to.1) { 0 } else if (page, at) == (to.0, to.1) { to.2.min(end) } else { end };
    start.min(stop)..stop
}

const THUMB_WIDTH: f32 = 98.;
/// With its frame.
pub const THUMB_BOX: f32 = THUMB_WIDTH + 16.;

/// Thumbs are all as wide.
pub fn thumb_height((width, height): (f32, f32)) -> f32 {
    (THUMB_WIDTH / width * height).floor()
}

fn thumb_scale(doc: &PdfDoc, page: usize, density: f32) -> f32 {
    THUMB_WIDTH / doc.pages[page].0 * density
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: (f32, f32) = (595., 842.);

    #[test]
    fn pages_are_placed_as_in_the_original() {
        let view = (704., 743.);
        let places = |scale: f32, spread: Spread| -> Vec<(f32, f32, f32, f32)> {
            let sheets = Sheets::new(&[A4; 3], scale, spread, true, view.0);
            sheets.boxes.iter().map(|sheet| (sheet.origin.x, sheet.origin.y, sheet.size.width, sheet.size.height)).collect()
        };
        let fit = |zoom, spread, view| scale_for(zoom, 1., A4, spread, true, view);
        assert_eq!(places(fit(Zoom::Width, Spread::Single, view), Spread::Single), [(16., 0., 672., 947.), (16., 947., 672., 947.), (16., 1894., 672., 947.)]);
        assert_eq!(places(fit(Zoom::Height, Spread::Single, view), Spread::Single)[1], (92.5, 733., 519., 733.));
        assert_eq!(places(fit(Zoom::Width, Spread::Odd, view), Spread::Odd), [(19.5, 0., 336., 473.), (348.5, 0., 336., 473.), (184., 473., 336., 473.)]);
        assert_eq!(places(fit(Zoom::Width, Spread::Even, view), Spread::Even)[1], (19.5, 473., 336., 473.));
        assert_eq!(places(0.6, Spread::Single)[0].2, 482.);
    }

    #[test]
    fn boxes_are_joined_without_painting_twice() {
        let area = |x: f32, y: f32, width: f32, height: f32| Bounds { origin: point(px(x), px(y)), size: gpui::size(px(width), px(height)) };
        let apart = [area(0., 0., 5., 5.), area(0., 9., 5., 5.)];
        assert_eq!(joined(&apart), (apart.to_vec(), false));
        let (parts, twice) = joined(&[area(5., 0., 5., 6.), area(0., 4., 7., 6.)]);
        assert!(twice);
        assert_eq!(parts, [area(5., 0., 5., 4.), area(0., 4., 10., 2.), area(0., 6., 7., 4.)]);
    }

    #[test]
    fn the_scale_goes_by_steps() {
        let mut scale = 0.6605;
        let mut up = Vec::new();
        for _ in 0..3 {
            scale = stepped(scale, 1);
            up.push(scale);
        }
        assert_eq!(up, [0.8, 0.9, 1.]);
        // The wheel makes four at once.
        assert_eq!([stepped(0.5, 4), stepped(0.9, 4), stepped(1.5, -4)], [0.9, 1.5, 0.9]);
        assert_eq!([stepped(10., 1), stepped(0.1, -1)], [10., 0.1]);
    }

    #[test]
    fn links_lead_to_a_part() {
        let to = |page, x, y, zoom| Jump::To(Dest { page, x, y, zoom });
        assert_eq!(jumps("#page=3"), [to(2, None, None, Zoom::Width)]);
        assert_eq!(jumps("page=3&offset=72,780"), [to(2, None, Some(780.), Zoom::Width)]);
        assert_eq!(jumps("page=1&offset=72,780,1.5"), [to(0, Some(72.), Some(780.), Zoom::To(1.5))]);
        assert_eq!(jumps("page=1&selection=8,7,10,46"), [to(0, None, None, Zoom::Width), Jump::Mark(0, Lit::Text([8, 7, 10, 46]))]);
        assert_eq!(jumps("page=1&annotation=19R")[1], Jump::Mark(0, Lit::Link("19R".into())));
        assert!(jumps("#Un título").is_empty());
    }

    #[test]
    fn text_is_found_across_items() {
        let page = [TextItem::plain("Una Canción", true), TextItem::plain("larga, cancionero", false)];
        let options = FindOptions::default();
        assert_eq!(matches_in(&page, "cancion", options), [[0, 4, 0, 11], [1, 7, 1, 14]]);
        assert_eq!(matches_in(&page, "canción larga", options), [[0, 4, 1, 5]]);
        assert_eq!(matches_in(&page, "cancion", FindOptions { words: true, ..options }), [[0, 4, 0, 11]]);
        assert!(matches_in(&page, "cancion", FindOptions { accents: true, case: true, ..options }).iter().eq([&[1, 7, 1, 14]]));
        assert!(matches_in(&page, " ", options).is_empty());
    }
}
