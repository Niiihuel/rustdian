//! Native knowledge-graph canvas. See `docs/specs/fase-5-knowledge-graph.md`, §4.

use std::{
    cell::Cell,
    ops::{Add, Mul, Sub},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, CursorStyle, DispatchPhase, EventEmitter,
    FocusHandle, Focusable, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, PathBuilder, Pixels, Point, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, TextRun, Window, anchored, canvas, deferred, div, fill,
    point, prelude::FluentBuilder, px, size,
};

#[path = "graph_data.rs"]
mod graph_data;

use crate::text_field::TextField;
use graph_data::{ColorGroup, GROUP_COLORS, GraphData, GraphOptions, GroupColor, Node, NodeKey, NodeKind, Shown};
use rustdian_core::knowledge::KnowledgeIndex;

#[path = "graph_settings.rs"]
mod graph_settings;

#[path = "color_picker.rs"]
pub(crate) mod color_picker;
use color_picker::{ColorPicker, PicksColor};

#[path = "graph_controls.rs"]
mod graph_controls;
pub(crate) use graph_controls::toggle;

use graph_controls::GraphInput;
pub(crate) use graph_controls::{SMALL_TOGGLE, TOGGLE, slider_fraction, slider_track, toggle_sized};

/// Host-supplied CSS token equivalents from §4, including matching menu surface colors.
#[derive(Clone, Copy, PartialEq)]
pub struct GraphColors {
    pub background: Hsla,
    pub text: Hsla,
    pub node: Hsla,
    pub focused_node: Hsla,
    pub highlight: Hsla,
    pub edge: Hsla,
    pub tag: Hsla,
    pub attachment: Hsla,
    pub missing: Hsla,
    pub menu_background: Hsla,
    pub menu_border: Hsla,
}

pub enum GraphNoteRequested {
    Open(PathBuf, bool),
    Attachment(PathBuf),
    Menu(PathBuf, Point<Pixels>),
    /// The pointer came to a file or to a note that is not there, or left it.
    Hover(Option<(Result<PathBuf, String>, Point<Pixels>)>),
    Missing(String),
    Tag(String),
}

pub struct GraphView {
    colors: GraphColors,
    index: Arc<KnowledgeIndex>,
    data: GraphData,
    /// Everything the options let through. `nodes` and `edges` are what is drawn.
    whole: Shown,
    nodes: Vec<Node>,
    edges: Vec<(usize, usize)>,
    node_colors: Vec<Option<Hsla>>,
    local: Option<PathBuf>,
    layout: Layout,
    camera: Camera,
    forces: Forces,
    options: GraphOptions,
    /// Per-node hover state, eased every frame.
    fade: Vec<Fade>,
    toggled: Option<&'static str>,
    controls_open: bool,
    control_hover: Option<(&'static str, usize)>,
    sections: [bool; 4],
    focus: Option<FocusHandle>,
    /// The text field being edited, with its text.
    input: Option<GraphInput>,
    field: TextField,
    suggestion: Option<usize>,
    caret_visible: bool,
    blink: Option<Task<()>>,
    picker: Option<ColorPicker>,
    dragged_group: Option<usize>,
    pressed_at: Point<Pixels>,
    history: Option<History>,
    held: Held,
    /// Where the settings are kept, if this graph keeps them.
    file: Option<PathBuf>,
    saving: Option<Task<()>>,
    pointer: Option<Vec2>,
    press: Option<Press>,
    /// The center of the view in the window.
    middle: Vec2,
}

struct History {
    start: Instant,
    /// Steps per second.
    speed: f32,
    step: usize,
}

/// The keys that move the view: up, down, left, right, closer and farther.
#[derive(Default)]
struct Held {
    keys: [bool; 6],
    shift: bool,
    last: Option<Instant>,
}

impl Held {
    fn any(&self) -> bool {
        self.keys.contains(&true)
    }

    fn set(&mut self, key: &str, down: bool) -> bool {
        let at = match key {
            "up" => 0,
            "down" => 1,
            "left" => 2,
            "right" => 3,
            "=" | "+" | "plus" => 4,
            "-" | "_" | "minus" => 5,
            _ => return false,
        };
        self.keys[at] = down;
        true
    }
}

impl EventEmitter<GraphNoteRequested> for GraphView {}

impl Focusable for GraphView {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus.clone().expect("graph rendered")
    }
}

impl GraphView {
    pub fn new(colors: GraphColors, local: Option<PathBuf>) -> Self {
        Self {
            colors,
            index: Arc::default(),
            data: GraphData::default(),
            whole: Shown::default(),
            nodes: Vec::new(),
            edges: Vec::new(),
            node_colors: Vec::new(),
            local,
            layout: Layout::new(0, Vec::new()),
            camera: Camera::default(),
            forces: Forces::default(),
            options: GraphOptions::default(),
            fade: Vec::new(),
            toggled: None,
            controls_open: true,
            control_hover: None,
            sections: [false; 4],
            focus: None,
            input: None,
            field: TextField::default(),
            suggestion: None,
            caret_visible: false,
            blink: None,
            picker: None,
            dragged_group: None,
            pressed_at: Point::default(),
            history: None,
            held: Held::default(),
            file: None,
            saving: None,
            pointer: None,
            press: None,
            middle: Vec2::default(),
        }
    }

    pub fn set_index(&mut self, index: Arc<KnowledgeIndex>, cx: &mut Context<Self>) {
        self.data = GraphData::new(&index);
        self.index = index;
        self.refresh(cx);
    }

    /// Shows the local graph of another note.
    pub fn follow(&mut self, note: PathBuf, cx: &mut Context<Self>) {
        self.local = Some(note);
        self.refresh(cx);
    }

    fn apply_options(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
        self.save_soon(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.whole = self.data.visible(&self.index, &self.options, self.local.as_deref());
        self.show_step(cx);
    }

    // --- History

    pub fn start_history(&mut self, cx: &mut Context<Self>) {
        let steps = self.whole.steps(self.options.orphans) as f32;
        let speed = (0.5 * steps.sqrt()).clamp(5.0, 100.0);
        self.history = Some(History { start: Instant::now(), speed, step: 1 });
        self.show_step(cx);
    }

    fn advance_history(&mut self, cx: &mut Context<Self>) {
        if let Some(history) = &mut self.history {
            let step = 1 + (history.speed * history.start.elapsed().as_secs_f32()) as usize;
            if step != history.step {
                history.step = step;
                self.show_step(cx);
            }
        }
    }

    fn show_step(&mut self, cx: &mut Context<Self>) {
        let step = self.history.as_ref().and_then(|history| self.whole.at_step(history.step, self.options.orphans));
        if step.is_none() {
            self.history = None;
        }
        self.show(step.unwrap_or_else(|| self.whole.clone()));
        cx.notify();
    }

    fn show(&mut self, shown: Shown) {
        let Shown { nodes, edges, colors } = shown;
        self.node_colors = colors;
        if self.nodes == nodes && self.edges == edges {
            return;
        }
        let first_layout = self.nodes.is_empty();
        let before: std::collections::BTreeMap<_, _> =
            self.nodes.iter().zip(self.layout.positions.iter().zip(&self.fade)).map(|(node, old)| (&node.key, old)).collect();
        let mut layout = Layout::new(nodes.len(), edges.clone());
        let mut placed = vec![first_layout; nodes.len()];
        let mut fade = vec![Fade::default(); nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            if let Some((position, old)) = before.get(&node.key) {
                (layout.positions[i], fade[i], placed[i]) = (**position, **old, true);
            }
        }
        layout.place_new(placed);
        layout.alpha = if first_layout { 1.0 } else { REHEAT };
        (self.layout, self.fade, self.nodes, self.edges) = (layout, fade, nodes, edges);
        self.press = None;
    }

    // --- Keyboard

    /// Moves the view for as long as its keys stay down.
    fn drive(&mut self) {
        if !self.held.any() {
            self.held.last = None;
            return;
        }
        let now = Instant::now();
        let seconds = self.held.last.replace(now).map_or(1.0 / 60.0, |last| (now - last).as_secs_f32().min(0.1));
        let [up, down, left, right, closer, farther] = self.held.keys.map(|held| f32::from(u8::from(held)));
        if closer != farther {
            self.camera.zoom_toward(Vec2::default(), KEY_ZOOM.powf((closer - farther) * seconds * 60.0));
        }
        let distance = KEY_PAN * seconds * if self.held.shift { 3.0 } else { 1.0 };
        self.camera.pan = self.camera.pan + Vec2::new(left - right, up - down) * distance;
    }

    /// What the control channel tells about the graph; positions are relative to the window.
    pub fn report(&self) -> serde_json::Value {
        let at = |i: usize| {
            let at = self.camera.screen(self.layout.positions[i]) + self.middle;
            [at.x.round(), at.y.round()]
        };
        serde_json::json!({
            "nodes": self.nodes.iter().enumerate().map(|(i, node)| serde_json::json!({ "label": node.label, "at": at(i) })).collect::<Vec<_>>(),
            "links": self.edges.len(),
            "zoom": self.camera.zoom,
            "pan": [self.camera.pan.x, self.camera.pan.y],
            "settings": self.settings(),
        })
    }

    pub fn set_colors(&mut self, colors: GraphColors, cx: &mut Context<Self>) {
        if self.colors != colors {
            self.colors = colors;
            cx.notify();
        }
    }

    fn radius(&self, index: usize) -> f32 {
        node_size(self.layout.weights[index]) * self.options.node_size * self.camera.node_scale()
    }

    fn hit(&self, pointer: Vec2) -> Option<usize> {
        self.layout.hit_where(self.camera, pointer, |i| self.radius(i))
    }

    fn request_node(&mut self, index: usize, keep_graph: bool, cx: &mut Context<Self>) {
        let node = &self.nodes[index];
        let event = match &node.key {
            NodeKey::File(path) if node.kind == NodeKind::Attachment => {
                GraphNoteRequested::Attachment(path.clone())
            }
            NodeKey::File(path) => GraphNoteRequested::Open(path.clone(), keep_graph),
            NodeKey::Tag(_) => GraphNoteRequested::Tag(node.label.clone()),
            NodeKey::Missing(_) => GraphNoteRequested::Missing(node.label.clone()),
        };
        cx.emit(event);
        cx.notify();
    }

    fn show_node_menu(&mut self, position: Point<Pixels>, index: usize, cx: &mut Context<Self>) {
        let node = &self.nodes[index];
        match &node.key {
            NodeKey::File(path) => cx.emit(GraphNoteRequested::Menu(path.clone(), position)),
            NodeKey::Tag(_) => cx.emit(GraphNoteRequested::Tag(node.label.clone())),
            NodeKey::Missing(_) => {}
        }
    }

    fn reheat(&mut self) {
        self.layout.alpha = self.layout.alpha.max(REHEAT);
    }

    fn hovered(&self) -> Option<usize> {
        if let Some(press) = &self.press {
            if press.dragging {
                return press.node;
            }
        }
        self.pointer.and_then(|pointer| self.hit(pointer))
    }

    fn dragged_node(&self) -> Option<usize> {
        self.press.as_ref().filter(|press| press.dragging)?.node
    }

    fn can_simulate(&self) -> bool {
        !self.nodes.is_empty()
            && self.layout.alpha >= MIN_ALPHA
            && (self.press.is_none() || self.dragged_node().is_some())
    }

    fn move_pointer(&mut self, pointer: Vec2) {
        if let Some(press) = &mut self.press
            && press.move_graph(pointer, &mut self.camera, &mut self.layout)
        {
            self.reheat();
        }
        self.pointer = Some(pointer);
    }

    fn tell_hovered(&self, before: Option<usize>, position: Point<Pixels>, cx: &mut Context<Self>) {
        let now = self.hovered().filter(|_| self.press.is_none());
        if now != before {
            let node = now.and_then(|at| match &self.nodes[at].key {
                NodeKey::File(path) => Some(Ok(path.clone())),
                NodeKey::Missing(_) => Some(Err(self.nodes[at].label.clone())),
                NodeKey::Tag(_) => None,
            });
            cx.emit(GraphNoteRequested::Hover(node.map(|node| (node, position))));
        }
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut gpui::App) {
        window.paint_quad(fill(bounds, self.colors.background));
        let origin = center(bounds);
        let hovered = self.hovered();
        let screen = |i: usize| origin + self.camera.screen(self.layout.positions[i]);

        let zoom = self.camera.zoom;
        let node_scale = self.camera.node_scale();
        // Lines sharing an opacity go in one path; the easing is quantized to bound the count.
        let mut lines: std::collections::BTreeMap<(bool, u8), (PathBuilder, PathBuilder)> =
            Default::default();
        for &(a, b) in &self.edges {
            let incident = hovered.is_some_and(|i| a == i || b == i);
            let shade = if incident {
                1.0
            } else {
                self.fade[a].shade.min(self.fade[b].shade)
            };
            let (line, arrows) = lines
                .entry((incident, (shade * 20.0).round() as u8))
                .or_insert_with(|| {
                    (
                        PathBuilder::stroke(px(self.options.link_width)),
                        PathBuilder::fill(),
                    )
                });
            let delta = screen(b) - screen(a);
            let (from, to) = (self.radius(a), self.radius(b));
            if delta.length() <= from + to {
                continue;
            }
            let axis = delta * delta.length().recip();
            let tip = screen(b) - axis * to;
            line.move_to((screen(a) + axis * from).point());
            line.line_to(tip.point());
            if self.options.arrows {
                let side = Vec2::new(-axis.y, axis.x) * (ARROW_SIZE * 0.5);
                let tail = tip - axis * ARROW_SIZE;
                arrows.move_to(tip.point());
                arrows.line_to((tail + side).point());
                arrows.line_to((tip - axis * (ARROW_SIZE * 0.75)).point());
                arrows.line_to((tail - side).point());
                arrows.line_to(tip.point());
            }
        }
        for ((incident, shade), (line, arrows)) in lines {
            let shade = f32::from(shade) / 20.0;
            if let Ok(path) = line.build() {
                let color = if incident {
                    self.colors.highlight
                } else {
                    self.colors.edge
                };
                window.paint_path(path, color.opacity(shade));
            }
            if self.options.arrows
                && let Ok(path) = arrows.build()
            {
                window.paint_path(path, self.colors.text.opacity(arrow_alpha(zoom) * shade));
            }
        }

        let style = window.text_style();
        let text_alpha = label_alpha(zoom, self.options.text_fade);
        for (i, node) in self.nodes.iter().enumerate() {
            let label = &node.label;
            let radius = self.radius(i);
            let position = screen(i);
            if !bounds.contains(&position.point()) {
                continue;
            }
            let Fade { shade, highlight } = self.fade[i];
            let normal = self.node_colors[i].unwrap_or_else(|| match node.kind {
                NodeKind::Note => self.colors.node,
                NodeKind::Tag => self.colors.tag,
                NodeKind::Attachment => self.colors.attachment,
                NodeKind::Missing => self.colors.missing.opacity(0.5),
            });
            let color = mix(normal, self.colors.highlight, highlight).opacity(shade);
            let dot = Bounds {
                origin: (position - Vec2::new(radius, radius)).point(),
                size: size(px(radius * 2.0), px(radius * 2.0)),
            };
            let focused = hovered == Some(i);
            window.paint_quad(gpui::quad(
                dot,
                px(radius),
                color,
                px(if focused { 1.0 } else { 0.0 }),
                self.colors.focused_node,
                gpui::BorderStyle::Solid,
            ));
            // The pointed node keeps a readable label at any zoom.
            let (scale, alpha) = if focused {
                (node_scale.max(1.0), 1.0)
            } else {
                (node_scale, text_alpha * shade)
            };
            if !label.is_empty() && alpha > 0.0 {
                let font_size = 14.0 + node_size(self.layout.weights[i]) / 4.0;
                let run = TextRun {
                    len: label.len(),
                    font: style.font(),
                    color: self.colors.text.opacity(alpha),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(
                    label.clone().into(),
                    px(font_size * scale),
                    &[run],
                    None,
                );
                let text = point(
                    px(position.x) - line.width / 2.0,
                    px(position.y + radius + LABEL_GAP * scale + LABEL_DROP * highlight),
                );
                let _ = line.paint(text, px(font_size * 1.25 * scale), window, cx);
            }
        }
    }

    /// Eases hover states one frame; returns whether anything is still moving.
    fn ease_hover(&mut self) -> bool {
        let hovered = self.hovered();
        let mut moving = false;
        for (i, fade) in self.fade.iter_mut().enumerate() {
            let related = hovered.is_none_or(|h| h == i || self.layout.is_neighbor(h, i));
            let shade = if related { 1.0 } else { DIMMED };
            let highlight = f32::from(hovered == Some(i));
            moving |= ease(&mut fade.shade, shade) | ease(&mut fade.highlight, highlight);
        }
        moving
    }
}

#[derive(Clone, Copy)]
struct Fade {
    shade: f32,
    highlight: f32,
}

impl Default for Fade {
    fn default() -> Self {
        // A new node starts out invisible.
        Self {
            shade: 0.0,
            highlight: 0.0,
        }
    }
}

// Runtime measurements of Obsidian 1.15.1, spec §9.
const DIMMED: f32 = 0.2;
const LABEL_GAP: f32 = 5.0;
const LABEL_DROP: f32 = 15.0;
const ARROW_SIZE: f32 = 8.0;
const REHEAT: f32 = 0.3;
/// Zoom per frame at 60 Hz and pixels per second.
const KEY_ZOOM: f32 = 1.1;
const KEY_PAN: f32 = 1000.0;
const SPACING: f32 = 120.0;
const MIN_ALPHA: f32 = 0.001;

fn ease(value: &mut f32, target: f32) -> bool {
    if (target - *value).abs() < 0.005 {
        *value = target;
        return false;
    }
    *value = target + (*value - target) * 0.9;
    true
}

fn mix(from: Hsla, to: Hsla, amount: f32) -> Hsla {
    if amount <= 0.0 {
        return from;
    }
    let (from, to) = (gpui::Rgba::from(from), gpui::Rgba::from(to));
    let lerp = |a: f32, b: f32| a + (b - a) * amount;
    gpui::Rgba {
        r: lerp(from.r, to.r),
        g: lerp(from.g, to.g),
        b: lerp(from.b, to.b),
        a: lerp(from.a, to.a),
    }
    .into()
}

/// From 0 to 1; the standard library seeds its hashers at random.
fn random() -> f32 {
    use std::hash::{BuildHasher, Hasher};
    let bits = std::collections::hash_map::RandomState::new().build_hasher().finish();
    (bits >> 40) as f32 / (1u32 << 24) as f32
}

fn arrow_alpha(zoom: f32) -> f32 {
    (zoom - 0.3).clamp(0.0, 0.5)
}

fn label_alpha(zoom: f32, fade: f32) -> f32 {
    (1.0 + zoom.log2() - fade).clamp(0.0, 1.0)
}

fn node_size(weight: usize) -> f32 {
    (3.0 * (weight as f32 + 1.0).sqrt()).clamp(8.0, 30.0)
}

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.get_or_insert_with(|| cx.focus_handle()).clone();
        if !focus.is_focused(window) {
            self.held = Held::default();
            self.leave_input();
        }
        let viewport = Rc::new(Cell::new(Bounds::default()));
        let relative = {
            let viewport = viewport.clone();
            move |position| Vec2::from(position) - center(viewport.get())
        };
        let paint_entity = cx.entity();
        let animate = paint_entity.downgrade();
        let canvas = canvas(
            move |bounds, _, _| viewport.set(bounds),
            move |bounds, (), window, cx| {
                let (animate_view, tracking_press) = paint_entity.update(cx, |view, cx| {
                    view.middle = center(bounds);
                    view.paint(bounds, window, cx);
                    let moving = view.history.is_some() || view.held.any();
                    // Easing runs here so a still graph stops requesting frames.
                    let easing = view.ease_hover() | view.camera.ease_zoom();
                    (
                        view.can_simulate() || moving || easing,
                        view.press.is_some(),
                    )
                });
                if tracking_press {
                    let view = animate.clone();
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture
                            && event.pressed_button == Some(MouseButton::Left)
                        {
                            let _ = view.update(cx, |view, cx| {
                                if view.press.is_some() {
                                    view.move_pointer(Vec2::from(event.position) - center(bounds));
                                    cx.notify();
                                }
                            });
                        }
                    });
                }
                if animate_view {
                    window.on_next_frame(move |_, cx| {
                        let _ = animate.update(cx, |view, cx| {
                            if view.can_simulate() {
                                let fixed = view.dragged_node();
                                view.layout.step(view.forces, fixed);
                            }
                            view.advance_history(cx);
                            view.drive();
                            cx.notify();
                        });
                    });
                }
            },
        )
        .size_full();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(self.colors.background)
            .track_focus(&focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.handle_key(event, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _, _| {
                this.held.set(&event.keystroke.key, false);
            }))
            .on_modifiers_changed(cx.listener(|this, event: &gpui::ModifiersChangedEvent, _, _| {
                this.held.shift = event.modifiers.shift;
            }))
            .child(
                div()
                    .id("graph-canvas")
                    .size_full()
                    .cursor(if self.press.as_ref().is_some_and(|p| p.dragging) {
                        CursorStyle::ClosedHand
                    } else if self.hovered().is_some() {
                        CursorStyle::PointingHand
                    } else {
                        CursorStyle::Arrow
                    })
                    .on_hover(cx.listener(|this, hovered, _, cx| {
                        let before = this.hovered();
                        if !hovered && this.pointer.take().is_some() {
                            this.tell_hovered(before, Point::default(), cx);
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener({
                            let relative = relative.clone();
                            move |this, event: &gpui::MouseDownEvent, window, cx| {
                                window.focus(&this.focus_handle(cx));
                                this.leave_input();
                                let pointer = relative(event.position);
                                this.press = Some(Press::new(pointer, this.hit(pointer)));
                                this.pointer = Some(pointer);
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener({
                        let relative = relative.clone();
                        move |this, event: &gpui::MouseMoveEvent, _, cx| {
                            let before = this.hovered();
                            this.move_pointer(relative(event.position));
                            this.tell_hovered(before, event.position, cx);
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener({
                            let relative = relative.clone();
                            move |this, event: &gpui::MouseUpEvent, _, cx| {
                                let pointer = relative(event.position);
                                this.move_pointer(pointer);
                                if let Some(press) = this.press.take() {
                                    if let Some(index) = press.clicked(this.hit(pointer)) {
                                        this.request_node(index, event.modifiers.secondary(), cx);
                                    }
                                    cx.notify();
                                }
                            }
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Right,
                        cx.listener({
                            let relative = relative.clone();
                            move |this, event: &gpui::MouseUpEvent, window, cx| {
                                window.focus(&this.focus_handle(cx));
                                if let Some(node) = this.hit(relative(event.position)) {
                                    this.show_node_menu(event.position, node, cx);
                                }
                            }
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| {
                            if this.press.take().is_some() {
                                this.pointer = None;
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll_wheel(cx.listener(
                        move |this, event: &gpui::ScrollWheelEvent, _, cx| {
                            if this.press.is_none() {
                                let pointer = relative(event.position);
                                let dy = f32::from(event.delta.pixel_delta(px(WHEEL_LINE)).y);
                                this.camera
                                    .zoom_toward(pointer, 1.5_f32.powf(dy / WHEEL_STEP));
                                this.pointer = Some(pointer);
                                this.save_soon(cx);
                                cx.notify();
                            }
                            cx.stop_propagation();
                        },
                    ))
                    .child(canvas),
            )
            .child(self.controls(cx))
    }
}

fn center(bounds: Bounds<Pixels>) -> Vec2 {
    Vec2::from(bounds.origin)
        + Vec2::new(f32::from(bounds.size.width), f32::from(bounds.size.height)) * 0.5
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Vec2 {
    x: f32,
    y: f32,
}

impl Vec2 {
    fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    fn length(self) -> f32 {
        self.x.hypot(self.y)
    }
    fn point(self) -> Point<Pixels> {
        point(px(self.x), px(self.y))
    }
}

impl From<Point<Pixels>> for Vec2 {
    fn from(point: Point<Pixels>) -> Self {
        Self::new(point.x.into(), point.y.into())
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

const MIN_ZOOM: f32 = 1.0 / 128.0;
const MAX_ZOOM: f32 = 8.0;
/// Chromium reports 120 px per wheel notch; GPUI reports it as 3 lines.
const WHEEL_STEP: f32 = 120.0;
const WHEEL_LINE: f32 = 40.0;

#[derive(Clone, Copy)]
struct Camera {
    pan: Vec2,
    zoom: f32,
    target: f32,
    anchor: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            pan: Vec2::default(),
            zoom: 1.0,
            target: 1.0,
            anchor: Vec2::default(),
        }
    }
}

impl Camera {
    fn world(self, screen: Vec2) -> Vec2 {
        (screen - self.pan) * self.zoom.recip()
    }
    fn screen(self, world: Vec2) -> Vec2 {
        world * self.zoom + self.pan
    }
    /// Nodes and labels grow with the square root of the zoom.
    fn node_scale(self) -> f32 {
        self.zoom.sqrt()
    }
    fn zoom_toward(&mut self, pointer: Vec2, factor: f32) {
        self.target = (self.target * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.anchor = pointer;
    }
    /// Moves one frame toward the target zoom, keeping the anchor still.
    fn ease_zoom(&mut self) -> bool {
        if (self.target / self.zoom - 1.0).abs() < 0.01 {
            return false;
        }
        let world = self.world(self.anchor);
        self.zoom += (self.target - self.zoom) * 0.15;
        self.pan = self.anchor - world * self.zoom;
        true
    }
}

struct Press {
    origin: Vec2,
    previous: Vec2,
    node: Option<usize>,
    dragging: bool,
}

impl Press {
    fn new(point: Vec2, node: Option<usize>) -> Self {
        Self {
            origin: point,
            previous: point,
            node,
            dragging: false,
        }
    }

    fn motion(&mut self, point: Vec2) -> Option<Vec2> {
        self.dragging |= (point - self.origin).length() >= 4.0;
        if !self.dragging {
            return None;
        }
        let delta = point - self.previous;
        self.previous = point;
        Some(delta)
    }

    fn clicked(&self, release: Option<usize>) -> Option<usize> {
        self.node
            .filter(|&node| !self.dragging && release == Some(node))
    }

    fn move_graph(&mut self, point: Vec2, camera: &mut Camera, layout: &mut Layout) -> bool {
        let Some(delta) = self.motion(point).filter(|delta| *delta != Vec2::default()) else {
            return false;
        };
        if let Some(node) = self.node {
            layout.positions[node] = layout.positions[node] + delta * camera.zoom.recip();
            layout.velocities[node] = Vec2::default();
            return true;
        }
        camera.pan = camera.pan + delta;
        false
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Forces([f32; 4]);

impl Default for Forces {
    fn default() -> Self {
        Self([0.518_713_25, 10.0, 1.0, 250.0])
    }
}

impl Forces {
    /// Slider positions to simulation coefficients: center, repulsion, link, distance.
    fn coefficients(self) -> [f32; 4] {
        let Self([center, repel, link, distance]) = self;
        let curve = |value: f32| (100_f32.powf(value) - 1.0) / 99.0;
        [curve(center), repel.powi(3), curve(link), distance]
    }
}

#[derive(Clone, Copy)]
enum Force {
    Center,
    Repel,
    Link,
    Distance,
}

impl Force {
    const ALL: [Self; 4] = [Self::Center, Self::Repel, Self::Link, Self::Distance];

    /// Id, label and slider range.
    fn spec(self) -> (&'static str, &'static str, f32, f32) {
        match self {
            Self::Center => ("centerStrength", "Fuerza centrípeta", 0.0, 1.0),
            Self::Repel => ("repelStrength", "Fuerza de repelencia", 0.0, 20.0),
            Self::Link => ("linkStrength", "Fuerza de enlace", 0.0, 1.0),
            Self::Distance => ("linkDistance", "Distancia de enlace", 30.0, 500.0),
        }
    }
}

fn normalize_edges(count: usize, edges: &mut Vec<(usize, usize)>) {
    edges.retain(|&(a, b)| a < count && b < count && a != b);
    for (a, b) in edges.iter_mut() {
        if a > b {
            std::mem::swap(a, b);
        }
    }
    edges.sort_unstable();
    edges.dedup();
}

struct Layout {
    positions: Vec<Vec2>,
    velocities: Vec<Vec2>,
    neighbors: Vec<Vec<usize>>,
    /// Links in both directions, so mutual notes count twice.
    links: Vec<(usize, usize)>,
    weights: Vec<usize>,
    alpha: f32,
}

impl Layout {
    fn new(count: usize, mut edges: Vec<(usize, usize)>) -> Self {
        let mut links = edges.clone();
        links.retain(|&(a, b)| a < count && b < count && a != b);
        normalize_edges(count, &mut edges);
        let mut layout = Self::from_edges(count, edges);
        for &(a, b) in &links {
            layout.weights[a] += 1;
            layout.weights[b] += 1;
        }
        layout.links = links;
        layout
    }

    fn from_edges(count: usize, edges: Vec<(usize, usize)>) -> Self {
        let mut neighbors = vec![Vec::new(); count];
        for &(a, b) in &edges {
            neighbors[a].push(b);
            neighbors[b].push(a);
        }
        let mut layout = Self {
            positions: vec![Vec2::default(); count],
            velocities: vec![Vec2::default(); count],
            neighbors,
            links: Vec::new(),
            weights: vec![0; count],
            alpha: 1.0,
        };
        layout.reseed();
        layout
    }

    fn reseed(&mut self) {
        let single = self.positions.len() == 1;
        for (i, position) in self.positions.iter_mut().enumerate() {
            let angle = i as f32 * 2.399_963_1;
            let radius = if single {
                0.0
            } else {
                40.0 * (i as f32 + 1.0).sqrt()
            };
            *position = Vec2::new(angle.cos(), angle.sin()) * radius;
        }
        self.velocities.fill(Vec2::default());
    }

    /// Puts the nodes that are not `placed` beside their links, or around the others.
    fn place_new(&mut self, mut placed: Vec<bool>) {
        let new: Vec<_> = (0..placed.len()).filter(|&i| !placed[i]).collect();
        let room = new.len() as f32 * SPACING * SPACING / 4.0;
        let old = self.positions.iter().zip(&placed).filter(|(_, placed)| **placed);
        let radius = old.map(|(position, _)| position.length()).fold(0.0, f32::max);
        let ring = (room / std::f32::consts::PI + radius * radius).sqrt() - radius;
        for i in new {
            let near: Vec<_> = self.neighbors[i].iter().filter(|&&n| placed[n]).map(|&n| self.positions[n]).collect();
            self.positions[i] = if near.is_empty() {
                let angle = random() * std::f32::consts::TAU;
                Vec2::new(angle.cos(), angle.sin()) * (radius + random().sqrt() * ring)
            } else {
                let middle = near.iter().fold(Vec2::default(), |sum, at| sum + *at) * (near.len() as f32).recip();
                middle + Vec2::new(random() - 0.5, random() - 0.5) * room.sqrt()
            };
            placed[i] = true;
        }
    }

    fn is_neighbor(&self, a: usize, b: usize) -> bool {
        self.neighbors[a].binary_search(&b).is_ok()
    }

    #[cfg(test)]
    fn hit(&self, camera: Camera, pointer: Vec2) -> Option<usize> {
        self.hit_where(camera, pointer, |i| {
            node_size(self.weights[i]) * camera.node_scale()
        })
    }

    fn hit_where(
        &self,
        camera: Camera,
        pointer: Vec2,
        radius: impl Fn(usize) -> f32,
    ) -> Option<usize> {
        self.positions
            .iter()
            .enumerate()
            .filter_map(|(i, &p)| {
                let distance = (camera.screen(p) - pointer).length();
                (distance <= radius(i)).then_some((i, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(i, _)| i)
    }

    fn step(&mut self, forces: Forces, fixed: Option<usize>) {
        let [center, repel, spring, rest] = forces.coefficients();
        self.alpha -= self.alpha * 0.0228;
        let alpha = self.alpha;
        for (velocity, position) in self.velocities.iter_mut().zip(&self.positions) {
            *velocity = *velocity - *position * (center * alpha);
        }
        // Springs act on the predicted positions, weaker between busy nodes; the busier end of
        // a link moves less.
        for &(a, b) in &self.links {
            let delta = self.positions[b] + self.velocities[b]
                - self.positions[a]
                - self.velocities[a];
            let distance = delta.length().max(0.001);
            let strength = spring / self.weights[a].min(self.weights[b]) as f32;
            let impulse = delta * ((distance - rest) / distance * alpha * strength);
            let share = self.weights[a] as f32 / (self.weights[a] + self.weights[b]) as f32;
            self.velocities[b] = self.velocities[b] - impulse * share;
            self.velocities[a] = self.velocities[a] + impulse * (1.0 - share);
        }
        // Sample a rotating set of index offsets on large graphs to bound per-frame CPU
        // cost. Small graphs use every pair, and each impulse is equal and opposite.
        let count = self.positions.len();
        let max_offset = count.saturating_sub(1);
        let offsets = max_offset.min(128);
        let sampled = max_offset as f32 / offsets.max(1) as f32;
        for ordinal in 0..offsets {
            let offset = 1 + ordinal * max_offset / offsets;
            for a in 0..count - offset {
                let b = a + offset;
                let delta = self.positions[b] - self.positions[a];
                let distance = delta.length();
                let axis = if distance < 0.001 {
                    Vec2::new(1.0, 0.0)
                } else {
                    delta * distance.recip()
                };
                let impulse = axis * (repel * alpha * sampled / distance.max(1.0));
                self.velocities[a] = self.velocities[a] - impulse;
                self.velocities[b] = self.velocities[b] + impulse;
            }
        }
        self.separate();
        for (index, (position, velocity)) in self
            .positions
            .iter_mut()
            .zip(&mut self.velocities)
            .enumerate()
        {
            if fixed == Some(index) {
                *velocity = Vec2::default();
                continue;
            }
            *velocity = *velocity * 0.6;
            *position = *position + *velocity;
        }
    }

    /// Pushes apart nodes whose predicted positions are closer than `SPACING`.
    fn separate(&mut self) {
        let cell = |p: Vec2| ((p.x / SPACING).floor() as i32, (p.y / SPACING).floor() as i32);
        let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = Default::default();
        for (i, &position) in self.positions.iter().enumerate() {
            let next = position + self.velocities[i];
            let (x, y) = cell(next);
            for key in (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))) {
                for &j in grid.get(&key).into_iter().flatten() {
                    let delta = next - self.positions[j] - self.velocities[j];
                    let distance = delta.length();
                    if distance < SPACING && distance > 0.001 {
                        let push = delta * ((SPACING - distance) / distance * 0.25);
                        self.velocities[i] = self.velocities[i] + push;
                        self.velocities[j] = self.velocities[j] - push;
                    }
                }
            }
            grid.entry((x, y)).or_default().push(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_pointer_anchor_even_at_the_limits() {
        let mut camera = Camera::default();
        camera.pan = Vec2::new(37.0, -12.0);
        let cursor = Vec2::new(-190.0, 97.0);
        let world = camera.world(cursor);
        for (factor, expected) in [(2.0, 2.0), (100.0, MAX_ZOOM), (0.0001, MIN_ZOOM)] {
            camera.zoom_toward(cursor, factor);
            assert_eq!(camera.target, expected);
            while camera.ease_zoom() {}
            assert!((camera.zoom / expected - 1.0).abs() <= 0.0101);
            assert!((camera.screen(world) - cursor).length() < 0.05);
        }
    }

    #[test]
    fn sizes_and_force_curves_match_the_measured_runtime() {
        for (weight, expected) in [(0, 8.0), (6, 8.0), (8, 9.0), (24, 15.0), (99, 30.0), (400, 30.0)] {
            assert!((node_size(weight) - expected).abs() < 0.01);
        }
        for (zoom, expected) in [(1.0, 1.0), (0.6724, 0.427), (0.4484, 0.0)] {
            assert!((label_alpha(zoom, 0.0) - expected).abs() < 0.001);
        }
        let [center, repel, link, distance] = Forces::default().coefficients();
        assert!((center - 0.1).abs() < 0.0001 && (link - 1.0).abs() < 0.0001);
        assert_eq!((repel, distance), (1000.0, 250.0));
        let [center, repel, link, _] = Forces([0.25, 5.0, 0.5, 250.0]).coefficients();
        assert!((center - 0.021_841).abs() < 0.0001 && (link - 0.090_909).abs() < 0.0001);
        assert_eq!(repel, 125.0);
    }

    #[test]
    fn the_simulation_reproduces_obsidian() {
        // Beta, Delta, Gamma, Huerfana, Inicio, No existe: positions read from Obsidian 1.15.1.
        let settled = [
            (-91.61, -70.05),
            (136.64, -36.69),
            (-51.9, 174.42),
            (18.95, -178.23),
            (138.09, 83.3),
            (-115.18, 58.53),
        ]
        .map(|(x, y)| Vec2::new(x, y));
        let links = vec![(0, 4), (0, 2), (1, 0), (2, 1), (4, 0), (4, 2), (4, 5)];
        let mut layout = Layout::new(settled.len(), links);
        assert_eq!(layout.weights, [4, 2, 3, 0, 4, 1]);
        layout.positions = settled.to_vec();
        // One step at full heat, as reported by Obsidian's own simulation.
        let expected = [
            (-96.6397, -74.1254),
            (142.6424, -36.3829),
            (-54.847, 179.7687),
            (18.9005, -178.2864),
            (144.5046, 82.4656),
            (-123.6212, 57.899),
        ];
        layout.step(Forces::default(), None);
        let error = layout
            .positions
            .iter()
            .zip(expected)
            .map(|(now, (x, y))| (*now - Vec2::new(x, y)).length())
            .fold(0.0, f32::max);
        // Pair forces match exactly; the rest is Obsidian approximating distant groups.
        assert!(error < 2.0, "step differs by {error}");

        layout.positions = settled.to_vec();
        layout.velocities.fill(Vec2::default());
        layout.alpha = REHEAT;
        while layout.alpha >= MIN_ALPHA {
            layout.step(Forces::default(), None);
        }
        // The graph may turn freely, so compare its shape. Obsidian itself varies by up to
        // 10 px between runs from the same state.
        let mut drift = 0.0_f32;
        for a in 0..settled.len() {
            for b in 0..a {
                let now = (layout.positions[a] - layout.positions[b]).length();
                drift = drift.max((now - (settled[a] - settled[b]).length()).abs());
            }
        }
        assert!(drift < 6.0, "shape drifted {drift}");
    }

    #[test]
    fn layout_is_deterministic_and_a_link_changes_the_distance() {
        let mut a = Layout::new(2, vec![(0, 1)]);
        let mut b = Layout::new(2, vec![(0, 1)]);
        let mut unlinked = Layout::new(2, vec![]);
        for _ in 0..120 {
            a.step(Forces::default(), None);
            b.step(Forces::default(), None);
            unlinked.step(Forces::default(), None);
        }
        assert_eq!(a.positions, b.positions);
        let distance = |layout: &Layout| (layout.positions[0] - layout.positions[1]).length();
        assert!(distance(&a).is_finite());
        assert!((distance(&a) - 250.0).abs() < (distance(&unlinked) - 250.0).abs());
    }

    #[test]
    fn invalid_edges_are_ignored_and_incoming_and_outgoing_neighbors_are_visible() {
        let layout = Layout::new(4, vec![(0, 1), (1, 2), (3, 4), (1, 1)]);
        assert_eq!(layout.neighbors, [vec![1], vec![0, 2], vec![1], vec![]]);
        assert!(layout.is_neighbor(1, 0));
        assert!(layout.is_neighbor(1, 2));
        assert!(!layout.is_neighbor(1, 3));
    }

    #[test]
    fn only_a_click_on_the_same_node_navigates() {
        let mut press = Press::new(Vec2::default(), Some(1));
        assert_eq!(press.clicked(Some(1)), Some(1));
        assert_eq!(press.clicked(Some(2)), None);
        assert_eq!(press.clicked(None), None);
        assert_eq!(press.motion(Vec2::new(1.0, 1.0)), None);
        assert_eq!(
            press.motion(Vec2::new(10.0, 0.0)),
            Some(Vec2::new(10.0, 0.0))
        );
        assert_eq!(press.motion(Vec2::default()), Some(Vec2::new(-10.0, 0.0)));
        assert_eq!(press.clicked(Some(1)), None);
    }

    #[test]
    fn dragging_a_node_pins_its_world_position_and_keeps_the_camera_still() {
        let mut layout = Layout::new(2, vec![(0, 1)]);
        let mut camera = Camera {
            zoom: 2.0,
            pan: Vec2::new(30.0, -10.0),
            ..Camera::default()
        };
        let start = camera.screen(layout.positions[0]);
        let sibling = layout.positions[1];
        let destination = start + Vec2::new(48.0, 24.0);
        let mut press = Press::new(start, Some(0));

        assert!(press.move_graph(destination, &mut camera, &mut layout));
        assert_eq!(camera.pan, Vec2::new(30.0, -10.0));
        assert_eq!(camera.screen(layout.positions[0]), destination);
        assert_eq!(layout.positions[1], sibling);

        let dragged = layout.positions[0];
        layout.step(Forces::default(), Some(0));
        assert_eq!(layout.positions[0], dragged);
        assert_ne!(layout.positions[1], sibling);

        layout.step(Forces::default(), None);
        assert_ne!(layout.positions[0], dragged);
    }

    #[test]
    fn dragging_empty_canvas_changes_only_the_camera() {
        let mut layout = Layout::new(2, vec![(0, 1)]);
        let nodes = layout.positions.clone();
        let mut camera = Camera::default();
        let mut press = Press::new(Vec2::default(), None);
        let delta = Vec2::new(64.0, -25.0);

        assert!(!press.move_graph(delta, &mut camera, &mut layout));
        assert_eq!(camera.pan, delta);
        assert_eq!(layout.positions, nodes);
    }

    #[test]
    fn hit_testing_uses_the_transformed_node_radius() {
        let layout = Layout::new(1, vec![]);
        let camera = Camera {
            pan: Vec2::new(30.0, -20.0),
            zoom: 2.0,
            ..Camera::default()
        };
        let center = camera.screen(layout.positions[0]);
        assert_eq!(layout.hit(camera, center), Some(0));
        assert_eq!(layout.hit(camera, center + Vec2::new(30.0, 0.0)), None);
    }
}
