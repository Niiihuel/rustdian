//! The state of a board: what it holds, where it is looked at from and what the pointer is doing. See `docs/specs/fase-2-file-explorer.md`, "Lienzo".

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::{Add, Sub};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use gpui::{Bounds, Pixels, Point};
use rustdian_core::canvas::{Canvas, CanvasEdge, CanvasNode, CanvasSide, whole};

use crate::text_field::{TextField, TextPlace};
use crate::workspace_state::TabItem;

const HISTORY: usize = 100;
/// The gap between a card and the curve of its lines.
pub const STUB: f64 = 7.;
pub const LEAST: f64 = 50.;
pub const TEXT_CARD: (f64, f64) = (250., 60.);
pub const FILE_CARD: (f64, f64) = (400., 400.);
/// Below this zoom the text of the cards is not drawn, unless the settings say another.
pub const FAR: f64 = -1.7;
const SNAP: f64 = 15.;
/// How far from the cards their frame is.
pub const AROUND: f64 = 10.;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

pub fn spot(x: f64, y: f64) -> Spot {
    Spot { x, y }
}

impl Add for Spot {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        spot(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Spot {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        spot(self.x - other.x, self.y - other.y)
    }
}

impl Spot {
    pub fn far_from(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub from: Spot,
    pub to: Spot,
}

impl Rect {
    pub fn new(a: Spot, b: Spot) -> Self {
        Self { from: spot(a.x.min(b.x), a.y.min(b.y)), to: spot(a.x.max(b.x), a.y.max(b.y)) }
    }

    pub fn of(node: &CanvasNode) -> Self {
        Self { from: spot(node.x, node.y), to: spot(node.x + node.width, node.y + node.height) }
    }

    pub fn around(rects: impl IntoIterator<Item = Self>) -> Option<Self> {
        rects.into_iter().reduce(|a, b| Self {
            from: spot(a.from.x.min(b.from.x), a.from.y.min(b.from.y)),
            to: spot(a.to.x.max(b.to.x), a.to.y.max(b.to.y)),
        })
    }

    pub fn width(self) -> f64 {
        self.to.x - self.from.x
    }

    pub fn height(self) -> f64 {
        self.to.y - self.from.y
    }

    pub fn middle(self) -> Spot {
        spot((self.from.x + self.to.x) / 2., (self.from.y + self.to.y) / 2.)
    }

    pub fn grown(self, by: f64) -> Self {
        Self { from: self.from - spot(by, by), to: self.to + spot(by, by) }
    }

    pub fn moved(self, by: Spot) -> Self {
        Self { from: self.from + by, to: self.to + by }
    }

    pub fn holds(self, other: Self) -> bool {
        self.from.x <= other.from.x && self.from.y <= other.from.y && self.to.x >= other.to.x && self.to.y >= other.to.y
    }

    pub fn touches(self, other: Self) -> bool {
        self.from.x <= other.to.x && self.to.x >= other.from.x && self.from.y <= other.to.y && self.to.y >= other.from.y
    }

    pub fn side(self, side: CanvasSide) -> Spot {
        let middle = self.middle();
        match side {
            CanvasSide::Top => spot(middle.x, self.from.y),
            CanvasSide::Right => spot(self.to.x, middle.y),
            CanvasSide::Bottom => spot(middle.x, self.to.y),
            CanvasSide::Left => spot(self.from.x, middle.y),
        }
    }

    /// The side whose middle is the nearest.
    pub fn nearest_side(self, at: Spot) -> CanvasSide {
        let far = |side: &CanvasSide| self.side(*side).far_from(at);
        SIDES.into_iter().min_by(|a, b| far(a).total_cmp(&far(b))).expect("there are four")
    }

    /// What lines up with other cards.
    fn marks(self) -> [Spot; 5] {
        [self.from, spot(self.to.x, self.from.y), spot(self.from.x, self.to.y), self.to, self.middle()]
    }
}

pub const SIDES: [CanvasSide; 4] = [CanvasSide::Top, CanvasSide::Right, CanvasSide::Bottom, CanvasSide::Left];

/// Moves a point away from a side.
pub fn away(at: Spot, side: CanvasSide, by: f64) -> Spot {
    at + match side {
        CanvasSide::Top => spot(0., -by),
        CanvasSide::Right => spot(by, 0.),
        CanvasSide::Bottom => spot(0., by),
        CanvasSide::Left => spot(-by, 0.),
    }
}

pub fn opposite(side: CanvasSide) -> CanvasSide {
    match side {
        CanvasSide::Top => CanvasSide::Bottom,
        CanvasSide::Right => CanvasSide::Left,
        CanvasSide::Bottom => CanvasSide::Top,
        CanvasSide::Left => CanvasSide::Right,
    }
}

/// A cubic curve: its ends and, in the middle, its two controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curve(pub [Spot; 4]);

impl Curve {
    pub fn between(from: (Spot, CanvasSide), to: (Spot, CanvasSide)) -> Self {
        Self::joining((away(from.0, from.1, STUB), from.1), (away(to.0, to.1, STUB), to.1))
    }

    pub fn joining(from: (Spot, CanvasSide), to: (Spot, CanvasSide)) -> Self {
        let (start, end) = (from.0, to.0);
        let reach = (start.far_from(end) / 2.).clamp(70., 150.);
        Self([start, away(start, from.1, reach), away(end, to.1, reach), end])
    }

    pub fn at(self, t: f64) -> Spot {
        let Self([a, b, c, d]) = self;
        let mix = |a: f64, b: f64, c: f64, d: f64| {
            let u = 1. - t;
            u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d
        };
        spot(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y))
    }

    pub fn distance(self, at: Spot) -> f64 {
        const STEPS: u32 = 32;
        let points = (0..=STEPS).map(|step| self.at(f64::from(step) / f64::from(STEPS))).collect::<Vec<_>>();
        points.windows(2).map(|pair| {
            let (along, out) = (pair[1] - pair[0], at - pair[0]);
            let length = along.x * along.x + along.y * along.y;
            let t = if length == 0. { 0. } else { ((out.x * along.x + out.y * along.y) / length).clamp(0., 1.) };
            at.far_from(pair[0] + spot(along.x * t, along.y * t))
        }).fold(f64::INFINITY, f64::min)
    }
}

/// Where the board is looked at from, and where that is going.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Camera {
    pub at: Spot,
    pub zoom: f64,
    pub to: Spot,
    pub to_zoom: f64,
    /// What stays under the pointer while the zoom changes, from the middle of the view.
    pub hold: Option<Spot>,
}

impl Camera {
    pub fn scale(&self) -> f64 {
        self.zoom.exp2()
    }

    /// How much larger is what does not shrink as much as the board.
    pub fn relief(&self) -> f64 {
        (-self.zoom / 2.).exp2()
    }

    pub fn grid(&self) -> f64 {
        match self.zoom {
            zoom if zoom < -3.3 => 160.,
            zoom if zoom < -2.16 => 80.,
            zoom if zoom < -0.91 => 40.,
            _ => 20.,
        }
    }

    pub fn world(&self, out: Spot) -> Spot {
        let scale = self.scale();
        self.at + spot(out.x / scale, out.y / scale)
    }

    pub fn out(&self, world: Spot) -> Spot {
        let (scale, from) = (self.scale(), world - self.at);
        spot(from.x * scale, from.y * scale)
    }

    pub fn zoom_by(&mut self, by: f64, hold: Option<Spot>) {
        self.to_zoom = (self.to_zoom + by).clamp(-4., 1.);
        self.hold = Some(hold.unwrap_or_default());
    }

    pub fn show(&mut self, rect: Rect, room: (f64, f64)) {
        if room.0 <= 0. || room.1 <= 0. {
            return;
        }
        let fit = (room.0 / (rect.width() * 1.1)).min(room.1 / (rect.height() * 1.1));
        self.to = rect.middle();
        self.hold = None;
        self.to_zoom = fit.log2().clamp(-4., 0.);
    }

    pub fn slide(&mut self, by: Spot) {
        self.at = self.at + by;
        self.to = self.at;
    }

    pub fn arrive(&mut self) {
        (self.at, self.zoom) = (self.to, self.to_zoom);
    }

    /// Goes on for so many milliseconds. Returns whether it is still moving.
    pub fn step(&mut self, elapsed: f64) -> bool {
        let part = 1. - 0.984_f64.powf(elapsed);
        let zoom = self.to_zoom - self.zoom;
        let part_of_zoom = if zoom.abs() < 0.01 { 1. } else { part };
        let before = self.scale();
        self.zoom = if part_of_zoom == 1. { self.to_zoom } else { self.zoom + zoom * part_of_zoom };
        let now = self.scale();
        if let Some(hold) = self.hold.filter(|_| zoom != 0.) {
            self.at = self.at + spot(hold.x / before - hold.x / now, hold.y / before - hold.y / now);
            self.to = self.at;
        } else {
            let left = self.to - self.at;
            let close = left.x.hypot(left.y) * now < 0.5;
            self.at = if close { self.to } else { self.at + spot(left.x * part, left.y * part) };
        }
        self.zoom != self.to_zoom || self.at != self.to
    }
}

/// How much to move a card for it to line up, and the lines that show with what.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snap {
    pub by: Spot,
    pub guides: Vec<Vec<Spot>>,
}

/// `free` says in which directions it may move.
pub fn snap(moving: &[Rect], still: &[Rect], camera: &Camera, (grid, objects): (bool, bool), free: (bool, bool)) -> Snap {
    let marks = |rects: &[Rect]| rects.iter().flat_map(|rect| rect.marks()).collect::<Vec<_>>();
    let (from, to) = (marks(moving), marks(still));
    let reach = (SNAP / camera.scale()).ceil();
    let step = camera.grid();
    let corner = Rect::around(moving.iter().copied()).map_or(Spot::default(), |rect| rect.from);
    let along = |of: fn(Spot) -> f64, free: bool| -> (f64, Vec<(Spot, Vec<Spot>)>) {
        if !free {
            return (0., Vec::new());
        }
        let nearest = from.iter().flat_map(|a| to.iter().map(|b| of(*b) - of(*a))).filter(|_| objects).filter(|by| by.abs() < reach).min_by(|a, b| a.abs().total_cmp(&b.abs()));
        match nearest {
            Some(by) => {
                let pairs = from.iter().map(|a| (*a, to.iter().copied().filter(|b| of(*b) - of(*a) == by).collect::<Vec<_>>()));
                (by, pairs.filter(|(_, same)| !same.is_empty()).collect())
            }
            None if grid => (whole(of(corner) / step) * step - of(corner), Vec::new()),
            None => (0., Vec::new()),
        }
    };
    let (x, lines_x) = along(|at| at.x, free.0);
    let (y, lines_y) = along(|at| at.y, free.1);
    let by = spot(x, y);
    let mut guides: Vec<Vec<Spot>> = Vec::new();
    for (own, mut others) in lines_x.into_iter().chain(lines_y) {
        others.push(own + by);
        guides.push(others);
    }
    Snap { by, guides }
}

/// The place of a card inside a box that went from one size to another.
fn stretched(rect: Rect, from: Rect, to: Rect) -> Rect {
    let along = |at: f64, from: (f64, f64), to: (f64, f64)| to.0 + (at - from.0) * (to.1 - to.0) / (from.1 - from.0).max(1.);
    let place = |at: Spot| spot(along(at.x, (from.from.x, from.to.x), (to.from.x, to.to.x)), along(at.y, (from.from.y, from.to.y), (to.from.y, to.to.y)));
    Rect { from: place(rect.from), to: place(rect.to) }
}

/// Whether the group has the shape of its picture.
pub fn keeps_ratio(node: &CanvasNode) -> bool {
    node.background.is_some() && node.background_style.as_deref() == Some("ratio")
}

/// Groups go under everything, the largest first.
fn below(node: &CanvasNode) -> f64 {
    if is_group(node) { -node.width * node.height } else { 1. }
}

/// A card whose file is still to be chosen.
#[derive(Debug, Clone, PartialEq)]
pub enum Placing {
    Card(Rect),
    /// At the end of a line that starts on a side of a card.
    Linked(Spot, (String, CanvasSide)),
    /// Takes the place of the file of a card.
    Swap(String),
    /// Goes behind a group.
    Background(String),
}

pub enum Drag {
    /// Not far enough yet to be a drag.
    Press { on: Press, from: Point<Pixels> },
    Pan { from: Spot },
    Pick { from: Spot, to: Spot, before: HashSet<String>, card: bool },
    Move { from: Spot, start: Vec<CanvasNode>, before: Canvas, copy: bool, moved: bool },
    Resize { edges: (i8, i8), start: Vec<CanvasNode>, before: Canvas },
    Connect { from: (String, CanvasSide), at: Spot, over: Option<(String, CanvasSide)>, edge: Option<(String, bool)>, before: Canvas },
    New { kind: NewCard, at: Spot },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Press {
    Empty { shift: bool, secondary: bool },
    Pan,
    Node(String),
    Selection,
    Edge(String),
    /// The label of a line.
    EdgeLabel(String),
    /// What is over a card, or the label of a group.
    Title(String),
    Edges((i8, i8)),
    Side(String, CanvasSide),
    New(NewCard),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewCard {
    Text,
    Note,
    Media,
}

impl NewCard {
    pub fn size(self) -> (f64, f64) {
        if self == Self::Text { TEXT_CARD } else { FILE_CARD }
    }
}

pub enum Editing {
    /// A card: its text in the board or the note of its file.
    Card(String, Box<TabItem>),
    /// The label of a group or of a line.
    Label(String, TextField, TextPlace),
}

impl Editing {
    pub fn id(&self) -> &str {
        match self {
            Self::Card(id, _) | Self::Label(id, ..) => id,
        }
    }
}

pub struct Board {
    pub path: PathBuf,
    pub canvas: Canvas,
    pub error: Option<String>,
    /// The file as last read or written.
    pub written: String,
    undo: Vec<Canvas>,
    redo: Vec<Canvas>,
    pub camera: Camera,
    pub picked: HashSet<String>,
    /// The card under the pointer, and the side whose point it is over.
    pub hover: Option<String>,
    pub hover_side: Option<CanvasSide>,
    pub hover_edge: Option<String>,
    /// The edges of the card that are under the pointer.
    pub hover_edges: (i8, i8),
    pub drag: Option<Drag>,
    /// The last press moved something, so it is not a click.
    pub moved: bool,
    /// Counts the clicks, to know if there was another one.
    pub clicks: usize,
    pub guides: Vec<Vec<Spot>>,
    /// Where the pointer was last seen while dragging.
    pub pointer: Option<(Point<Pixels>, gpui::Modifiers)>,
    pub editing: Option<Editing>,
    /// How it was before writing in a card.
    pub before_edit: Option<Canvas>,
    /// What is being written of the note of a card: where it is and how it was last seen there.
    pub part: (std::ops::Range<usize>, String),
    /// The start of a line that was dropped on nothing, until it is known what goes at its end.
    pub loose: Option<((String, CanvasSide), Spot)>,
    /// The place of a card, until it is known what it is.
    pub held: Option<Rect>,
    pub placing: Option<Placing>,
    /// Cards that take the shape of their picture when it loads.
    pub new_pictures: Vec<String>,
    /// Cards to fit to what they hold, and whether that changes the width.
    pub to_fit: Option<(Vec<String>, bool)>,
    /// Nothing was ever put in it.
    pub blank: bool,
    /// The next color of the picker is its first.
    pub tinting: bool,
    /// The button of the selection whose menu was last opened.
    pub menu_of: &'static str,
    /// Where the titles of the cards, the labels of groups and lines and the buttons of the selection are.
    pub titles: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// Not on disk yet.
    pub unsaved: bool,
    pub turn: usize,
    /// The lines that are thicker than usual, from 0 to 1.
    thick: HashMap<String, f64>,
    /// What each card shows, with the text it was made from.
    pub shown: RefCell<HashMap<String, Rc<(String, TabItem)>>>,
    pub area: Rc<Cell<Bounds<Pixels>>>,
    pub colors_open: bool,
    pub readonly: bool,
    pub space: bool,
    pub last_step: Option<Instant>,
    /// Shows everything once its size is known.
    pub fit: bool,
    pub far: f64,
    /// With the zoom they were drawn at.
    pub scrolls: RefCell<HashMap<String, (gpui::ScrollHandle, f32)>>,
}

impl Board {
    pub fn read(path: PathBuf, text: String) -> Self {
        let (canvas, error) = match Canvas::parse(&text) {
            Ok(canvas) => (canvas, None),
            Err(error) => (Canvas::default(), Some(error.to_string())),
        };
        Self {
            path,
            canvas,
            error,
            blank: matches!(text.trim(), "" | "{}"),
            written: text,
            undo: Vec::new(),
            redo: Vec::new(),
            camera: Camera::default(),
            picked: HashSet::new(),
            hover: None,
            hover_side: None,
            hover_edge: None,
            hover_edges: (0, 0),
            drag: None,
            guides: Vec::new(),
            pointer: None,
            editing: None,
            before_edit: None,
            part: Default::default(),
            loose: None,
            held: None,
            placing: None,
            new_pictures: Vec::new(),
            moved: false,
            clicks: 0,
            to_fit: None,
            tinting: false,
            menu_of: "",
            titles: Rc::default(),
            unsaved: false,
            turn: 0,
            thick: HashMap::new(),
            shown: RefCell::default(),
            area: Rc::default(),
            colors_open: false,
            readonly: false,
            space: false,
            last_step: None,
            fit: true,
            far: FAR,
            scrolls: RefCell::default(),
        }
    }

    /// Takes what another program or tab wrote, keeping the view.
    pub fn reread(&mut self, text: String) {
        let fresh = Self::read(self.path.clone(), text);
        self.remember(self.canvas.clone());
        (self.canvas, self.error, self.written) = (fresh.canvas, fresh.error, fresh.written);
        (self.editing, self.before_edit) = (None, None);
        self.forget_missing();
    }

    pub fn node(&self, id: &str) -> Option<&CanvasNode> {
        self.canvas.nodes.iter().find(|node| node.id == id)
    }

    /// Returns whether it changed.
    pub fn set_label(&mut self, of: &str, text: &str) -> bool {
        let label = Some(text.to_owned()).filter(|label| !label.is_empty());
        let old = if let Some(node) = self.node_mut(of) {
            &mut node.label
        } else if let Some(edge) = self.edge_mut(of) {
            &mut edge.label
        } else {
            return false;
        };
        *old != label && { *old = label; true }
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut CanvasNode> {
        self.canvas.nodes.iter_mut().find(|node| node.id == id)
    }

    pub fn edge(&self, id: &str) -> Option<&CanvasEdge> {
        self.canvas.edges.iter().find(|edge| edge.id == id)
    }

    pub fn edge_mut(&mut self, id: &str) -> Option<&mut CanvasEdge> {
        self.canvas.edges.iter_mut().find(|edge| edge.id == id)
    }

    /// The only picked card is the one in use.
    pub fn uses(&self, node: &CanvasNode) -> bool {
        self.picked.len() == 1 && self.picked.contains(&node.id) && !is_group(node)
    }

    /// Whether another card is drawn over some of this one.
    pub fn covered(&self, node: &CanvasNode) -> bool {
        let place = Rect::of(node);
        self.drawn().skip_while(|other| other.id != node.id).skip(1).any(|other| !is_group(other) && Rect::of(other).touches(place))
    }

    /// From the bottom up. The only picked card shows over the others.
    pub fn drawn(&self) -> impl Iterator<Item = &CanvasNode> {
        let mut nodes: Vec<_> = self.canvas.nodes.iter().collect();
        nodes.sort_by(|a, b| below(a).total_cmp(&below(b)));
        if let Some(at) = nodes.iter().position(|node| self.uses(node)) {
            let node = nodes.remove(at);
            nodes.push(node);
        }
        nodes.into_iter()
    }

    /// The order of the file is what is over what.
    pub fn to_text(&self) -> Result<String, serde_json::Error> {
        let mut canvas = self.canvas.clone();
        canvas.nodes.sort_by(|a, b| below(a).total_cmp(&below(b)));
        canvas.to_text()
    }

    pub fn picked_nodes(&self) -> impl Iterator<Item = &CanvasNode> {
        self.canvas.nodes.iter().filter(|node| self.picked.contains(&node.id))
    }

    pub fn curve(&self, edge: &CanvasEdge) -> Option<Curve> {
        let [from, to] = self.ends(edge)?;
        Some(Curve::between(from, to))
    }

    fn ends(&self, edge: &CanvasEdge) -> Option<[(Spot, CanvasSide); 2]> {
        let (from, to) = (Rect::of(self.node(&edge.from_node)?), Rect::of(self.node(&edge.to_node)?));
        let from_side = edge.from_side.unwrap_or_else(|| from.nearest_side(to.middle()));
        let to_side = edge.to_side.unwrap_or_else(|| to.nearest_side(from.middle()));
        Some([(from.side(from_side), from_side), (to.side(to_side), to_side)])
    }

    pub fn to_world(&self, position: Point<Pixels>) -> Spot {
        self.camera.world(self.from_middle(position))
    }

    pub fn from_middle(&self, position: Point<Pixels>) -> Spot {
        // Taken apart as `f64`: a drag of 40 px has to be exactly that.
        let (center, exact) = (self.area.get().center(), |at: Pixels| f64::from(f32::from(at)));
        spot(exact(position.x) - exact(center.x), exact(position.y) - exact(center.y))
    }

    /// The card under a point, the last drawn first. A group only answers by its edge, or everywhere when picked.
    pub fn node_at(&self, at: Spot, margin: f64) -> Option<&CanvasNode> {
        let drawn = self.drawn().collect::<Vec<_>>();
        let point = Rect { from: at, to: at };
        drawn.into_iter().rev().find(|node| {
            let rect = Rect::of(node);
            let inside = rect.grown(margin).holds(point);
            inside && (!is_group(node) || self.picked.contains(&node.id) || !rect.grown(-margin).holds(point))
        })
    }

    /// The frame of several picked cards.
    pub fn picked_box(&self) -> Option<Rect> {
        if self.picked_nodes().nth(1).is_none() {
            return None;
        }
        Some(Rect::around(self.picked_nodes().map(Rect::of))?.grown(AROUND))
    }

    /// The card and the side where a line that starts at `from` would end. A new line does not
    /// join a group with something inside it.
    pub fn end_at(&self, at: Spot, from: &str, moving: bool) -> Option<(String, CanvasSide)> {
        let start = self.node(from)?;
        let within = |group: &CanvasNode, node: &CanvasNode| !moving && is_group(group) && Rect::of(group).holds(Rect::of(node));
        let point = Rect { from: at, to: at };
        let mut nearest: Option<(f64, &CanvasNode, CanvasSide)> = None;
        for node in &self.canvas.nodes {
            let rect = Rect::of(node);
            if node.id == from || !rect.grown(SNAP).holds(point) || within(node, start) || within(start, node) {
                continue;
            }
            let side = rect.nearest_side(at);
            let away = rect.side(side).far_from(at);
            if nearest.is_none_or(|(least, ..)| away < least) {
                nearest = Some((away, node, side));
            }
            if away <= SNAP {
                break;
            }
        }
        nearest.map(|(_, node, side)| (node.id.clone(), side))
    }

    pub fn edge_at(&self, at: Spot) -> Option<&CanvasEdge> {
        let reach = 12. * self.camera.relief();
        self.canvas.edges.iter().rev().find(|edge| self.curve(edge).is_some_and(|curve| curve.distance(at) <= reach))
    }

    /// The box of what is picked; that of a line goes from an end to the other.
    pub fn picked_rect(&self) -> Option<Rect> {
        let lines = self.canvas.edges.iter().filter(|edge| self.picked.contains(&edge.id)).filter_map(|edge| {
            let [from, to] = self.ends(edge)?;
            Some(Rect::new(from.0, to.0))
        });
        Rect::around(self.picked_nodes().map(Rect::of).chain(lines))
    }

    pub fn line_width(&self, id: &str) -> f32 {
        2. + 3.5 * self.thick.get(id).copied().unwrap_or_default() as f32
    }

    /// Goes on for so many milliseconds. Returns whether some line is still changing.
    pub fn step_lines(&mut self, elapsed: f64) -> bool {
        const TIME: f64 = 100.;
        let used = |id: &String| self.picked.contains(id) || self.hover_edge.as_ref() == Some(id);
        for edge in self.canvas.edges.iter().filter(|edge| used(&edge.id)) {
            self.thick.entry(edge.id.clone()).or_insert(0.);
        }
        let mut moving = false;
        for (id, thick) in &mut self.thick {
            let to = if used(id) { 1. } else { 0. };
            let by = (elapsed / TIME).min((to - *thick).abs());
            *thick += by.copysign(to - *thick);
            moving |= *thick != to;
        }
        self.thick.retain(|_, thick| *thick > 0.);
        moving
    }

    /// The picked cards and what is inside of the picked groups.
    pub fn carried(&self) -> Vec<CanvasNode> {
        let groups = self.picked_nodes().filter(|node| is_group(node)).map(Rect::of).collect::<Vec<_>>();
        let carried = |node: &&CanvasNode| self.picked.contains(&node.id) || groups.iter().any(|group| group.holds(Rect::of(node)));
        self.canvas.nodes.iter().filter(carried).cloned().collect()
    }

    pub fn pick_only(&mut self, id: &str) {
        self.picked = HashSet::from([id.to_owned()]);
        self.colors_open = false;
    }

    pub fn toggle_pick(&mut self, id: &str) {
        self.colors_open = false;
        if !self.picked.remove(id) {
            self.picked.insert(id.to_owned());
        }
    }

    pub fn pick_none(&mut self) {
        self.picked.clear();
        self.colors_open = false;
    }

    /// The cards that move with the picked ones, already over the others.
    pub fn lifted(&mut self) -> Vec<CanvasNode> {
        let nodes = self.carried();
        nodes.iter().for_each(|node| self.raise(&node.id));
        nodes
    }

    fn raise(&mut self, id: &str) {
        if let Some(at) = self.canvas.nodes.iter().position(|node| node.id == id) {
            let node = self.canvas.nodes.remove(at);
            self.canvas.nodes.push(node);
        }
    }

    /// Keeps how it was before a change.
    pub fn remember(&mut self, before: Canvas) {
        self.undo.push(before);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn travel(&mut self, back: bool) -> bool {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(canvas) = from.pop() else { return false };
        to.push(std::mem::replace(&mut self.canvas, canvas));
        self.forget_missing();
        true
    }

    fn forget_missing(&mut self) {
        let Canvas { nodes, edges, .. } = &self.canvas;
        let known = |id: &str| nodes.iter().any(|node| node.id == id) || edges.iter().any(|edge| edge.id == id);
        self.picked.retain(|id| known(id));
        self.hover = self.hover.take().filter(|id| known(id));
        self.hover_edge = self.hover_edge.take().filter(|id| known(id));
        self.editing = self.editing.take().filter(|editing| known(editing.id()));
    }

    pub fn paint_picked(&mut self, color: Option<String>) {
        let nodes = self.canvas.nodes.iter_mut().filter(|node| self.picked.contains(&node.id)).map(|node| &mut node.color);
        let edges = self.canvas.edges.iter_mut().filter(|edge| self.picked.contains(&edge.id)).map(|edge| &mut edge.color);
        nodes.chain(edges).for_each(|own| *own = color.clone());
    }

    pub fn delete_picked(&mut self) -> bool {
        if self.picked.is_empty() {
            return false;
        }
        self.remember(self.canvas.clone());
        let gone = std::mem::take(&mut self.picked);
        self.canvas.nodes.retain(|node| !gone.contains(&node.id));
        self.canvas.edges.retain(|edge| ![&edge.id, &edge.from_node, &edge.to_node].iter().any(|id| gone.contains(*id)));
        self.colors_open = false;
        self.forget_missing();
        true
    }

    pub fn add_node(&mut self, kind: &str, rect: Rect) -> String {
        self.remember(self.canvas.clone());
        let id = self.place_node(kind, rect);
        self.pick_only(&id);
        id
    }

    pub fn place_node(&mut self, kind: &str, rect: Rect) -> String {
        let id = new_id();
        self.canvas.nodes.push(CanvasNode {
            id: id.clone(),
            kind: kind.into(),
            x: whole(rect.from.x),
            y: whole(rect.from.y),
            width: whole(rect.width()),
            height: whole(rect.height()),
            ..CanvasNode::default()
        });
        id
    }

    /// Moves what is dragged to where the pointer is.
    pub fn drag_cards(&mut self, by: Spot, start: &[CanvasNode], axis: bool, snapping: Option<(bool, bool)>) {
        let by = match axis {
            true if by.x.abs() > by.y.abs() => spot(by.x, 0.),
            true => spot(0., by.y),
            false => by,
        };
        let carried = start.iter().map(|node| node.id.as_str()).collect::<HashSet<_>>();
        let has_group = start.iter().any(is_group);
        // Groups line up with groups, cards with cards.
        let moving = start.iter().filter(|node| !has_group || is_group(node)).map(|node| Rect::of(node).moved(by)).collect::<Vec<_>>();
        let still = self.canvas.nodes.iter().filter(|node| !carried.contains(node.id.as_str()) && is_group(node) == has_group).map(Rect::of).collect::<Vec<_>>();
        let snap = snapping.map_or(Snap::default(), |kinds| snap(&moving, &self.in_view(still), &self.camera, kinds, (by.x != 0., by.y != 0.)));
        self.guides = snap.guides;
        let by = by + snap.by;
        for node in start {
            if let Some(shown) = self.node_mut(&node.id) {
                (shown.x, shown.y) = (whole(node.x + by.x), whole(node.y + by.y));
            }
        }
    }

    pub fn seen(&self) -> Rect {
        let area = self.area.get().size;
        let half = spot(f64::from(f32::from(area.width)) / 2., f64::from(f32::from(area.height)) / 2.);
        Rect { from: self.camera.world(Spot::default() - half), to: self.camera.world(half) }
    }

    pub fn in_view(&self, rects: Vec<Rect>) -> Vec<Rect> {
        let view = self.seen();
        rects.into_iter().filter(|rect| rect.touches(view)).collect()
    }

    /// Follows the pointer with some edges of the picked cards. `ratios` are the cards that keep their shape.
    pub fn resize_cards(&mut self, pointer: Spot, (horizontal, vertical): (i8, i8), start: &[CanvasNode], keep: bool, snapping: Option<(bool, bool)>) {
        let Some(all) = Rect::around(start.iter().map(Rect::of)) else { return };
        let mut to = all;
        let still = self.canvas.nodes.iter().filter(|node| start.iter().all(|other| other.id != node.id)).map(Rect::of).collect::<Vec<_>>();
        let point = Rect { from: pointer, to: pointer };
        let snap = snapping.map_or(Snap::default(), |kinds| snap(&[point], &self.in_view(still), &self.camera, kinds, (horizontal != 0, vertical != 0)));
        self.guides = snap.guides;
        let pointer = pointer + snap.by;
        let least = |of: fn(&CanvasNode) -> f64| LEAST / start.iter().map(of).fold(f64::INFINITY, f64::min).max(1.);
        let (least_x, least_y) = (all.width() * least(|node| node.width), all.height() * least(|node| node.height));
        match horizontal {
            -1 => to.from.x = pointer.x.min(to.to.x - least_x),
            1 => to.to.x = pointer.x.max(to.from.x + least_x),
            _ => {}
        }
        match vertical {
            -1 => to.from.y = pointer.y.min(to.to.y - least_y),
            1 => to.to.y = pointer.y.max(to.from.y + least_y),
            _ => {}
        }
        if keep && all.height() > 0. {
            let ratio = all.width() / all.height();
            let (width, height) = match (horizontal != 0, vertical != 0) {
                (true, true) => (to.width().max(to.height() * ratio), to.height().max(to.width() / ratio)),
                (true, false) => (to.width(), to.width() / ratio),
                _ => (to.height() * ratio, to.height()),
            };
            if horizontal < 0 { to.from.x = to.to.x - width } else { to.to.x = to.from.x + width }
            if vertical < 0 { to.from.y = to.to.y - height } else { to.to.y = to.from.y + height }
        }
        for node in start {
            let rect = stretched(Rect::of(node), all, to);
            if let Some(shown) = self.node_mut(&node.id) {
                (shown.x, shown.y, shown.width, shown.height) = (whole(rect.from.x), whole(rect.from.y), whole(rect.width()), whole(rect.height()));
            }
        }
    }

    /// The cards that "Alinear" moves and the box they line up in.
    pub fn arranged(&self) -> Option<(Vec<CanvasNode>, Rect)> {
        let picked = self.picked_nodes().cloned().collect::<Vec<_>>();
        if let [group] = picked.as_slice() {
            let rect = Rect::of(group);
            let inside = self.canvas.nodes.iter().filter(|node| node.id != group.id && rect.holds(Rect::of(node))).cloned().collect();
            return is_group(group).then_some((inside, rect.grown(-20.)));
        }
        let rect = Rect::around(picked.iter().map(Rect::of))?;
        Some((picked, rect))
    }

    pub fn arrange(&mut self, how: Arrange) {
        let Some((mut nodes, rect)) = self.arranged().filter(|(nodes, _)| !nodes.is_empty()) else { return };
        let gap = self.camera.grid();
        match how {
            Arrange::Left => nodes.iter_mut().for_each(|node| node.x = rect.from.x),
            Arrange::Center => nodes.iter_mut().for_each(|node| node.x = rect.middle().x - node.width / 2.),
            Arrange::Right => nodes.iter_mut().for_each(|node| node.x = rect.to.x - node.width),
            Arrange::Top => nodes.iter_mut().for_each(|node| node.y = rect.from.y),
            Arrange::Middle => nodes.iter_mut().for_each(|node| node.y = rect.middle().y - node.height / 2.),
            Arrange::Bottom => nodes.iter_mut().for_each(|node| node.y = rect.to.y - node.height),
            _ if nodes.len() < 2 => return,
            Arrange::JustifyAcross => nodes.iter_mut().for_each(|node| (node.x, node.width) = (rect.from.x, rect.width())),
            Arrange::JustifyDown => nodes.iter_mut().for_each(|node| (node.y, node.height) = (rect.from.y, rect.height())),
            Arrange::SpreadAcross => {
                nodes.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
                let gap = (rect.width() - nodes.iter().map(|node| node.width).sum::<f64>()) / (nodes.len() - 1) as f64;
                for at in 1..nodes.len() - 1 {
                    nodes[at].x = nodes[at - 1].x + nodes[at - 1].width + gap;
                }
            }
            Arrange::SpreadDown => {
                nodes.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
                let gap = (rect.height() - nodes.iter().map(|node| node.height).sum::<f64>()) / (nodes.len() - 1) as f64;
                for at in 1..nodes.len() - 1 {
                    nodes[at].y = nodes[at - 1].y + nodes[at - 1].height + gap;
                }
            }
            Arrange::Row | Arrange::Column | Arrange::Grid => {
                let mut rows = rows_of(nodes);
                if how == Arrange::Grid {
                    let mut top = rect.from.y;
                    for row in &mut rows {
                        let (mut left, mut tallest) = (rect.from.x, 0_f64);
                        for node in row {
                            (node.x, node.y) = (left, top);
                            left += node.width + gap;
                            tallest = tallest.max(node.height);
                        }
                        top += tallest + gap;
                    }
                }
                nodes = rows.into_iter().flatten().collect();
                if how != Arrange::Grid {
                    for at in 1..nodes.len() {
                        let before = nodes[at - 1].clone();
                        (nodes[at].x, nodes[at].y) = if how == Arrange::Row { (before.x + before.width + gap, before.y) } else { (before.x, before.y + before.height + gap) };
                    }
                }
            }
        }
        self.remember(self.canvas.clone());
        for node in nodes {
            if let Some(shown) = self.node_mut(&node.id) {
                (shown.x, shown.y, shown.width, shown.height) = (whole(node.x), whole(node.y), whole(node.width), whole(node.height));
            }
        }
    }

    /// The picked cards and the lines between them, with new names.
    pub fn copied(&self) -> Canvas {
        let nodes = self.carried();
        let inside = |id: &str| nodes.iter().any(|node| node.id == id);
        let edges = self.canvas.edges.iter().filter(|edge| inside(&edge.from_node) && inside(&edge.to_node)).cloned().collect();
        renamed(Canvas { nodes, edges, ..Canvas::default() })
    }

    /// Adds copies with their middle at a point and picks them.
    pub fn paste(&mut self, copied: Canvas, at: Spot) {
        let Some(rect) = Rect::around(copied.nodes.iter().map(Rect::of)) else { return };
        let by = at - rect.middle();
        self.remember(self.canvas.clone());
        let mut copied = renamed(copied);
        for node in &mut copied.nodes {
            (node.x, node.y) = (whole(node.x + by.x), whole(node.y + by.y));
        }
        self.pick_none();
        self.picked = copied.nodes.iter().map(|node| node.id.clone()).collect();
        self.canvas.nodes.extend(copied.nodes);
        self.canvas.edges.extend(copied.edges);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrange {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    Row,
    Column,
    Grid,
    SpreadAcross,
    SpreadDown,
    JustifyAcross,
    JustifyDown,
}

/// The cards that overlap in height go in the same row.
fn rows_of(mut nodes: Vec<CanvasNode>) -> Vec<Vec<CanvasNode>> {
    nodes.sort_by(|a, b| a.y.total_cmp(&b.y));
    let (mut rows, mut end) = (Vec::<Vec<CanvasNode>>::new(), f64::NEG_INFINITY);
    for node in nodes {
        let bottom = node.y + node.height;
        match rows.last_mut().filter(|_| node.y < end) {
            Some(row) => {
                end = end.min(bottom);
                row.push(node);
            }
            None => {
                end = bottom;
                rows.push(vec![node]);
            }
        }
    }
    rows.iter_mut().for_each(|row| row.sort_by(|a, b| a.x.total_cmp(&b.x)));
    rows
}

fn renamed(mut canvas: Canvas) -> Canvas {
    let names = canvas.nodes.iter().map(|node| (node.id.clone(), new_id())).collect::<HashMap<_, _>>();
    canvas.nodes.iter_mut().for_each(|node| node.id = names[&node.id].clone());
    canvas.edges.retain(|edge| names.contains_key(&edge.from_node) && names.contains_key(&edge.to_node));
    for edge in &mut canvas.edges {
        (edge.id, edge.from_node, edge.to_node) = (new_id(), names[&edge.from_node].clone(), names[&edge.to_node].clone());
    }
    canvas
}

pub fn is_group(node: &CanvasNode) -> bool {
    node.kind == "group"
}

/// 16 hexadecimal digits, as the original names them.
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Every `RandomState` starts from a different key.
    format!("{:016x}", std::hash::RandomState::new().build_hasher().finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(nodes: &[(&str, &str, [f64; 4])]) -> Board {
        let mut board = Board::read("a.canvas".into(), String::new());
        board.canvas.nodes = nodes.iter().map(|(id, kind, [x, y, width, height])| CanvasNode {
            id: (*id).into(), kind: (*kind).into(), x: *x, y: *y, width: *width, height: *height, ..CanvasNode::default()
        }).collect();
        board
    }

    #[test]
    fn curves_match_the_measured_ones() {
        let from = (spot(-40., -80.), CanvasSide::Right);
        let curve = |x: f64, y: f64, side| Curve::between(from, (spot(x, y), side)).0;
        assert_eq!(curve(60., -50., CanvasSide::Left), [spot(-33., -80.), spot(37., -80.), spot(-17., -50.), spot(53., -50.)]);
        assert_eq!(curve(400., -50., CanvasSide::Left)[1..3], [spot(117., -80.), spot(243., -50.)]);
        assert!((curve(60., 150., CanvasSide::Left)[1].x - 89.776).abs() < 0.001);
        assert_eq!(Curve::between(from, (spot(60., -50.), CanvasSide::Left)).at(0.5), spot(10., -65.));
    }

    #[test]
    fn the_zoom_keeps_what_is_under_the_pointer() {
        let mut camera = Camera::default();
        let hold = spot(100., -40.);
        let under = camera.world(hold);
        camera.zoom_by(0.5, Some(hold));
        while camera.step(16.) {}
        assert_eq!(camera.zoom, 0.5);
        assert!(camera.world(hold).far_from(under) < 1e-9);
    }

    #[test]
    fn a_card_lines_up_with_another_before_the_grid() {
        let rect = |x: f64, y: f64| Rect { from: spot(x, y), to: spot(x + 100., y + 50.) };
        let camera = Camera::default();
        let near = snap(&[rect(8., 333.)], &[rect(3., 0.)], &camera, (true, true), (true, true));
        assert_eq!(near.by, spot(-5., 7.));
        assert_eq!(snap(&[rect(8., 333.)], &[rect(3., 0.)], &camera, (false, false), (true, true)), Snap::default());
    }

    #[test]
    fn a_group_carries_what_is_inside_and_deleting_takes_the_lines() {
        let mut board = board(&[("g", "group", [0., 0., 300., 300.]), ("a", "text", [10., 10., 50., 50.]), ("b", "text", [500., 0., 50., 50.])]);
        board.canvas.edges.push(CanvasEdge { id: "e".into(), from_node: "a".into(), to_node: "b".into(), ..CanvasEdge::default() });
        board.pick_only("g");
        let mut carried = board.carried().into_iter().map(|node| node.id).collect::<Vec<_>>();
        carried.sort();
        assert_eq!(carried, ["a", "g"]);
        board.pick_only("a");
        assert!(board.delete_picked());
        assert!(board.canvas.edges.is_empty() && board.node("b").is_some());
        assert!(board.travel(true) && board.edge("e").is_some());
        assert!(board.travel(false) && board.edge("e").is_none());
    }

    #[test]
    fn a_new_line_does_not_join_the_group_it_starts_in() {
        let board = board(&[("g", "group", [0., 0., 400., 400.]), ("a", "text", [20., 20., 100., 50.]), ("b", "text", [200., 200., 100., 50.])]);
        assert_eq!(board.end_at(spot(180., 100.), "a", false), None);
        assert_eq!(board.end_at(spot(180., 100.), "a", true).unwrap().0, "g");
        assert_eq!(board.end_at(spot(190., 225.), "a", false), Some(("b".into(), CanvasSide::Left)));
    }

    #[test]
    fn cards_stay_above_the_least_size_and_copies_get_other_names() {
        let mut board = board(&[("a", "text", [0., 0., 200., 100.])]);
        let start = board.canvas.nodes.clone();
        board.resize_cards(spot(5., 5.), (1, 1), &start, false, None);
        assert_eq!((board.canvas.nodes[0].width, board.canvas.nodes[0].height), (50., 50.));
        board.resize_cards(spot(100., 40.), (-1, 0), &start, true, None);
        assert_eq!(Rect::of(&board.canvas.nodes[0]), Rect { from: spot(100., 0.), to: spot(200., 50.) });
        board.pick_only("a");
        let copied = board.copied();
        board.paste(copied, spot(500., 500.));
        assert_eq!(board.canvas.nodes.len(), 2);
        assert_ne!(board.canvas.nodes[0].id, board.canvas.nodes[1].id);
    }
}
