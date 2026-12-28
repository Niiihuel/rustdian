//! Boards in a tab: how they answer to the pointer and the keys. See `docs/specs/fase-2-file-explorer.md`, "Lienzo".

use super::*;
use super::popup_menu::MenuItem;
use super::dialogs::Renamed;
use super::prompt::{CardFiles, PromptKind};
use crate::canvas_board::*;
use crate::text_field::{FieldKey, TextField, TextPlace, move_by_lines, text_index};
use crate::workspace_state::TabItem;
use crate::graph_view::color_picker::{CARDS, PicksColor};
use rustdian_editor::LinkTarget;
use rustdian_core::CanvasDrag;
use rustdian_core::canvas::{CanvasEdge, CanvasNode, CanvasSide};

#[path = "canvas_view.rs"]
pub(super) mod canvas_view;
pub(super) use canvas_view::small_board;

/// How far the pointer goes before a press is a drag.
const DRAG_FROM: f64 = 5.;
/// Tabs of cards must not repeat those of the panes, nor of the previews.
const FIRST_ID: usize = 1 << 40;
const SAVE_AFTER: Duration = Duration::from_millis(AUTOSAVE_DEBOUNCE_MS);

use rustdian_core::knowledge::{NoteBlock, heading_target, note_blocks};
pub(super) use rustdian_core::knowledge::is_board;

impl AppShell {
    /// Reads the boards that were opened and lets go of the closed ones.
    pub(super) fn sync_boards(&mut self, cx: &mut Context<Self>) {
        if self.popup_menu.is_none() && self.prompt.is_none() && self.dialog.is_none() {
            for board in self.boards.values_mut() {
                (board.loose, board.held, board.placing) = (None, None, None);
            }
        }
        let open: HashMap<usize, PathBuf> = self
            .layout
            .tabs()
            .into_iter()
            .filter(|tab| tab.kind == TabKind::Attachment)
            .filter_map(|tab| Some((tab.id, tab.file_path.clone().filter(|path| is_board(path))?)))
            .collect();
        let gone: Vec<usize> = self.boards.iter().filter(|(id, board)| open.get(id) != Some(&board.path)).map(|(id, _)| *id).collect();
        for id in gone {
            // A board whose file was renamed goes on with its view.
            let renamed = open.get(&id).filter(|path| !self.boards[&id].path.exists() && path.exists());
            if let Some(path) = renamed {
                let path = path.clone();
                self.boards.get_mut(&id).expect("it is open").path = path;
            } else {
                self.save_board(id, cx);
                self.boards.remove(&id);
            }
        }
        let far = FAR - f64::from(self.config.settings.canvas.far) / 100.;
        for (id, path) in open {
            let readonly = self.readonly_boards.contains(&path);
            let board = self.boards.entry(id).or_insert_with(|| match std::fs::read_to_string(&path) {
                Ok(text) => Board::read(path, text),
                Err(error) => {
                    let mut board = Board::read(path, String::new());
                    board.error = Some(error.to_string());
                    board
                }
            });
            (board.far, board.readonly) = (far, readonly);
        }
        self.follow_card();
    }

    /// The file of the only picked card is the one in use.
    fn follow_card(&mut self) {
        let Some(id) = self.layout.view_tab().map(|tab| tab.id) else { return };
        let Some(board) = self.boards.get(&id) else { return };
        let path = match board.picked_nodes().collect::<Vec<_>>()[..] {
            [card] if !is_group(card) => self.card_path(card).filter(|path| path.is_file()),
            _ => None,
        };
        let text = path.as_deref().filter(|path| is_markdown_file(path)).and_then(|path| self.knowledge.index.note_text(path)).unwrap_or_default();
        let known = self.layout.view_tab().and_then(|tab| tab.card.as_deref());
        if known.map(|card| card.file_path.as_deref()) == Some(path.as_deref()) && known.is_none_or(|card| card.editor.doc.text() == text) {
            return;
        }
        let card = path.map(|path| {
            let kind = crate::workspace_state::TabKind::of_file(&path).0;
            // With the number of the tab where the note is open, if there is one, its panels can write in it.
            let number = self.layout.find_tab_by_path(&path).map_or(FIRST_ID - 1, |tab| tab.id);
            Box::new(TabItem { kind, ..TabItem::preview(number, path, text) })
        });
        if let Some(tab) = self.layout.find_tab_by_id_mut(id) {
            tab.card = card;
        }
    }

    /// Another program changed the files.
    pub(super) fn reload_boards(&mut self, cx: &mut Context<Self>) {
        for board in self.boards.values_mut().filter(|board| !board.unsaved) {
            if let Ok(text) = std::fs::read_to_string(&board.path)
                && text != board.written
            {
                board.reread(text);
            }
            board.shown.borrow_mut().clear();
        }
        cx.notify();
    }

    pub(super) fn active_board(&mut self) -> Option<(usize, &mut Board)> {
        let id = self.layout.active_tab()?.id;
        Some((id, self.boards.get_mut(&id)?))
    }

    /// Writes the board in a moment.
    pub(super) fn board_changed(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.unsaved = true;
        board.turn += 1;
        let turn = board.turn;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = shell.update(cx, |shell, cx| {
                if shell.boards.get(&id).is_some_and(|board| board.turn == turn) {
                    shell.save_board(id, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn save_board(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id).filter(|board| board.unsaved && board.error.is_none()) else { return };
        let written = board.to_text().map_err(std::io::Error::other).and_then(|text| std::fs::write(&board.path, &text).map(|()| text));
        match written {
            Ok(text) => {
                (board.unsaved, board.written) = (false, text.clone());
                let path = board.path.clone();
                for (_, other) in self.boards.iter_mut().filter(|(other, board)| **other != id && board.path == path && !board.unsaved) {
                    other.reread(text.clone());
                }
            }
            Err(error) => {
                let text = format!("No se pudo guardar {}: {error}", board.path.display());
                self.notice(text, cx);
            }
        }
    }

    /// Whether every board is on disk.
    pub(super) fn save_boards(&mut self, cx: &mut Context<Self>) -> bool {
        for id in self.boards.keys().copied().collect::<Vec<_>>() {
            self.save_board(id, cx);
        }
        self.boards.values().all(|board| !board.unsaved || board.error.is_some())
    }

    fn snapping(&self, alt: bool) -> Option<(bool, bool)> {
        let settings = &self.config.settings;
        (!alt).then_some((settings.canvas.snap_to_grid, settings.canvas.snap_to_objects))
    }

    fn is_picture(&self, node: &CanvasNode) -> bool {
        keeps_ratio(node) || !is_group(node) && self.card_path(node).is_some_and(|path| rustdian_core::is_image_file(&path))
    }

    pub(super) fn card_path(&self, node: &CanvasNode) -> Option<PathBuf> {
        let file = Path::new(node.file.as_deref().or(node.background.as_deref())?);
        // A board can come from anyone: it only reaches files of the vault.
        let inside = file.components().all(|part| matches!(part, std::path::Component::Normal(_)));
        inside.then(|| self.explorer.vault_root.as_deref().map(|root| root.join(file)))?
    }

    // --- Pointer ---

    /// What is under the pointer, before pressing.
    fn board_target(&self, board: &Board, position: Point<Pixels>) -> Press {
        let at = board.to_world(position);
        let relief = board.camera.relief();
        let reach = 10. * relief;
        if !board.readonly
            && let Some(node) = board.hover.as_deref().and_then(|id| board.node(id))
        {
            let rect = Rect::of(node);
            if let Some(side) = SIDES.into_iter().find(|side| rect.side(*side).far_from(at) <= reach) {
                return Press::Side(node.id.clone(), side);
            }
            let edges = edges_at(rect, at, reach);
            if edges != (0, 0) {
                return Press::Edges(edges);
            }
        }
        let titles = board.titles.borrow();
        let titled = |id: &String| titles.get(id).is_some_and(|bounds| bounds.contains(&position));
        // From the top down: cards, labels of lines, titles and groups.
        let node = board.node_at(at, 0.);
        if let Some(node) = node.filter(|node| !is_group(node)) {
            return Press::Node(node.id.clone());
        }
        if let Some(edge) = board.canvas.edges.iter().rev().find(|edge| edge.label.is_some() && titled(&edge.id)) {
            return Press::EdgeLabel(edge.id.clone());
        }
        if let Some(node) = board.canvas.nodes.iter().rev().find(|node| titled(&node.id)) {
            return Press::Title(node.id.clone());
        }
        if let Some(node) = node {
            return Press::Node(node.id.clone());
        }
        if let Some(rect) = board.picked_box() {
            let edges = edges_at(rect, at, reach);
            if edges != (0, 0) && !board.readonly {
                return Press::Edges(edges);
            }
            if rect.holds(Rect { from: at, to: at }) {
                return Press::Selection;
            }
        }
        match board.edge_at(at) {
            Some(edge) => Press::Edge(edge.id.clone()),
            None => Press::Empty { shift: false, secondary: false },
        }
    }

    pub(super) fn board_press(&mut self, id: usize, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.finish_card(id, cx);
        self.finish_property_edit(cx);
        self.hovered_tooltip = None;
        // As in every system but Windows, the menu opens with the press and the right button does not pan.
        if event.button == MouseButton::Right && !cfg!(windows) {
            return self.show_board_menu(id, event.position, cx);
        }
        let Some(board) = self.boards.get(&id) else { return };
        let target = self.board_target(board, event.position);
        let on = match event.button {
            MouseButton::Left if !board.space => match target {
                Press::Empty { .. } => Press::Empty { shift: event.modifiers.shift, secondary: event.modifiers.secondary() },
                target => target,
            },
            MouseButton::Left | MouseButton::Middle | MouseButton::Right => Press::Pan,
            MouseButton::Navigate(_) => return,
        };
        let at = board.to_world(event.position);
        let board = self.boards.get_mut(&id).expect("it was just there");
        board.clicks += 1;
        if event.button == MouseButton::Left && event.click_count == 2 && (!board.readonly || matches!(&on, Press::Title(node) if !board.node(node).is_some_and(is_group))) {
            match &on {
                Press::Empty { .. } => return self.add_text_card(id, around(at, TEXT_CARD), cx),
                Press::Node(node) => {
                    let node = node.clone();
                    return self.edit_card(id, &node, Some(event.clone()), window, cx);
                }
                Press::Title(node) => {
                    let node = node.clone();
                    if board.node(&node).is_some_and(is_group) {
                        return self.edit_label(id, &node, cx);
                    }
                    return self.open_title(id, &node, false, cx);
                }
                Press::Edges(edges @ ((1, 0) | (0, 1))) => {
                    let nodes = match &board.hover {
                        Some(node) => vec![node.clone()],
                        None => board.picked_nodes().map(|node| node.id.clone()).collect(),
                    };
                    board.to_fit = Some((nodes, edges.0 == 1));
                    return cx.notify();
                }
                _ => {}
            }
        }
        if let Press::Empty { shift: false, .. } = on {
            board.pick_none();
        }
        board.drag = Some(Drag::Press { on, from: event.position });
        cx.notify();
    }

    /// The buttons at the bottom, which can be dragged into the board.
    pub(super) fn press_new_card(&mut self, id: usize, kind: NewCard, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.finish_card(id, cx);
        if let Some(board) = self.boards.get_mut(&id) {
            board.drag = Some(Drag::Press { on: Press::New(kind), from: position });
        }
        cx.notify();
    }

    pub(super) fn board_moved(&mut self, id: usize, event: &MouseMoveEvent, over: bool, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        if board.drag.is_none() {
            let before = (board.hover.clone(), board.hover_side, board.hover_edge.clone());
            let at = board.to_world(event.position);
            let reach = 8. / board.camera.scale();
            board.hover = board.node_at(at, reach).filter(|node| over && (board.picked.len() < 2 || !board.picked.contains(&node.id))).map(|node| node.id.clone());
            let board = &self.boards[&id];
            let target = self.board_target(board, event.position);
            let board = self.boards.get_mut(&id).expect("it was just there");
            board.hover_side = if let Press::Side(_, side) = target { Some(side) } else { None };
            let edges = if let Press::Edges(edges) = target { edges } else { (0, 0) };
            let turned = std::mem::replace(&mut board.hover_edges, edges) != edges;
            board.hover_edge = if let Press::Edge(edge) | Press::EdgeLabel(edge) = target { Some(edge).filter(|_| over) } else { None };
            if turned || before != (board.hover.clone(), board.hover_side, board.hover_edge.clone()) {
                cx.notify();
            }
            return;
        }
        if let Some(Drag::Press { on, from }) = &board.drag {
            // Nothing moves, but it is still a click.
            if board.readonly && !matches!(on, Press::Pan | Press::Empty { .. } | Press::New(_)) {
                return;
            }
            let away = event.position - *from;
            if f64::from(f32::from(away.x)).hypot(f64::from(f32::from(away.y))) < DRAG_FROM {
                return;
            }
            let (on, from) = (on.clone(), *from);
            let drag = self.begin_drag(id, on, from);
            if let Some(board) = self.boards.get_mut(&id) {
                board.drag = drag;
            }
        }
        self.follow_pointer(id, event.position, event.modifiers, cx);
        cx.notify();
    }

    fn begin_drag(&mut self, id: usize, on: Press, from: Point<Pixels>) -> Option<Drag> {
        let board = self.boards.get_mut(&id)?;
        let at = board.to_world(from);
        let before = board.canvas.clone();
        Some(match on {
            Press::Pan => Drag::Pan { from: at },
            Press::Empty { shift, secondary } => {
                Drag::Pick { from: at, to: at, before: if shift { board.picked.clone() } else { HashSet::new() }, card: secondary && !board.readonly }
            }
            Press::New(kind) => Drag::New { kind, at },
            Press::EdgeLabel(_) => return None,
            Press::Node(node) | Press::Title(node) => {
                if !board.picked.contains(&node) {
                    board.pick_only(&node);
                }
                Drag::Move { from: at, start: board.lifted(), before, copy: false, moved: false }
            }
            Press::Selection => Drag::Move { from: at, start: board.lifted(), before, copy: false, moved: false },
            Press::Edges(edges) => {
                if let Some(node) = board.hover.clone() {
                    board.pick_only(&node);
                }
                Drag::Resize { edges, start: board.picked_nodes().cloned().collect(), before }
            }
            Press::Side(node, side) => {
                board.pick_none();
                Drag::Connect { from: (node, side), at, over: None, edge: None, before }
            }
            Press::Edge(edge) => {
                let curve = board.edge(&edge).and_then(|edge| board.curve(edge))?;
                // The end that is nearer follows the pointer.
                let moves_end = curve.0[3].far_from(at) <= curve.0[0].far_from(at);
                let kept = board.edge(&edge)?;
                let (node, side) = if moves_end { (&kept.from_node, kept.from_side) } else { (&kept.to_node, kept.to_side) };
                let from = (node.clone(), side.unwrap_or(CanvasSide::Right));
                board.pick_none();
                Drag::Connect { from, at, over: None, edge: Some((edge, moves_end)), before }
            }
        })
    }

    /// Takes a drag to where the pointer is.
    fn follow_pointer(&mut self, id: usize, position: Point<Pixels>, mods: gpui::Modifiers, cx: &mut Context<Self>) {
        let snapping = self.snapping(mods.alt);
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.pointer = Some((position, mods));
        let at = board.to_world(position);
        let Some(mut drag) = board.drag.take() else { return };
        match &mut drag {
            Drag::Press { .. } => {}
            Drag::Pan { from } => board.camera.slide(*from - at),
            Drag::Pick { from, to, before, card } => {
                *to = at;
                if !*card {
                    let rect = Rect::new(*from, at);
                    let inside = |node: &&CanvasNode| if is_group(node) { rect.holds(Rect::of(node)) } else { rect.touches(Rect::of(node)) };
                    let mut picked = before.clone();
                    for node in board.canvas.nodes.iter().filter(inside) {
                        if !picked.remove(&node.id) {
                            picked.insert(node.id.clone());
                        }
                    }
                    board.picked = picked;
                }
            }
            Drag::Move { from, start, before, copy, moved } => {
                *moved = true;
                if *copy != mods.secondary() {
                    *copy = mods.secondary();
                    board.canvas = before.clone();
                    if *copy {
                        // The copies move and the cards stay.
                        let copies = board.copied();
                        for (card, copy) in start.iter_mut().zip(&copies.nodes) {
                            card.id = copy.id.clone();
                        }
                        board.picked = copies.nodes.iter().map(|node| node.id.clone()).collect();
                        board.canvas.nodes.extend(copies.nodes);
                        board.canvas.edges.extend(copies.edges);
                    } else {
                        let old = |card: &CanvasNode| before.nodes.iter().find(|node| (node.x, node.y, &node.kind, node.width) == (card.x, card.y, &card.kind, card.width));
                        for card in start.iter_mut() {
                            card.id = old(card).map_or(card.id.clone(), |node| node.id.clone());
                        }
                        board.picked = start.iter().map(|node| node.id.clone()).collect();
                    }
                }
                board.drag_cards(at - *from, start, mods.shift, snapping);
            }
            Drag::Resize { edges, start, .. } => {
                let (edges, start) = (*edges, start.clone());
                // Pictures keep their shape. With several cards Shift does the opposite.
                let keep = start.iter().any(|node| self.is_picture(node)) != (mods.shift && start.len() > 1);
                if let Some(board) = self.boards.get_mut(&id) {
                    board.resize_cards(at, edges, &start, keep, snapping);
                }
            }
            Drag::Connect { from, at: end, over, edge, .. } => {
                *end = at;
                *over = board.end_at(at, &from.0, edge.is_some());
            }
            Drag::New { kind, at: middle } => {
                let still = board.canvas.nodes.iter().filter(|node| !is_group(node)).map(Rect::of).collect();
                let still = board.in_view(still);
                let snap = snapping.map_or(Snap::default(), |kinds| snap(&[around(at, kind.size())], &still, &board.camera, kinds, (true, true)));
                *middle = at + snap.by;
                board.guides = snap.guides;
            }
        }
        if let Some(board) = self.boards.get_mut(&id) {
            board.drag = Some(drag);
        }
        cx.notify();
    }

    pub(super) fn board_released(&mut self, id: usize, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let Some(drag) = board.drag.take() else { return };
        board.moved = !matches!(drag, Drag::Press { .. });
        board.guides.clear();
        board.pointer = None;
        let at = board.to_world(event.position);
        match drag {
            Drag::Press { on, .. } => self.board_clicked(id, on, event, window, cx),
            Drag::Pan { .. } => {}
            Drag::Pick { from, card, .. } => {
                if card {
                    self.make_in(id, Rect::new(from, at), event.position, cx);
                }
            }
            Drag::Move { before, moved, .. } => {
                if moved && board.canvas != before {
                    board.remember(before);
                    self.board_changed(id, cx);
                }
            }
            Drag::Resize { before, .. } => {
                if board.canvas != before {
                    board.remember(before);
                    self.board_changed(id, cx);
                }
            }
            Drag::Connect { from, over, edge, before, .. } => match (over, edge) {
                (Some((node, side)), Some((edge, moves_end))) => {
                    if let Some(edge) = board.edge_mut(&edge) {
                        let (end, end_side) = if moves_end { (&mut edge.to_node, &mut edge.to_side) } else { (&mut edge.from_node, &mut edge.from_side) };
                        (*end, *end_side) = (node, Some(side));
                    }
                    board.remember(before);
                    self.board_changed(id, cx);
                }
                (Some((node, side)), None) => {
                    board.remember(before);
                    board.canvas.edges.push(edge_between(from, (node, side)));
                    self.board_changed(id, cx);
                }
                (None, Some((edge, _))) => {
                    board.canvas.edges.retain(|other| other.id != edge);
                    board.remember(before);
                    self.board_changed(id, cx);
                }
                (None, None) => self.offer_end(id, from, at, event.position, cx),
            },
            Drag::New { kind, at } => {
                let area = board.area.get();
                if area.contains(&event.position) {
                    self.add_card(id, kind, around(at, kind.size()), cx);
                }
            }
        }
        cx.notify();
    }

    /// Going past the edge of the board takes it along, up to 40 px at a time.
    pub(super) fn push_board(&mut self, id: usize, elapsed: f64, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let Some((position, mods)) = board.pointer.filter(|_| !matches!(board.drag, None | Some(Drag::Press { .. } | Drag::Pan { .. }))) else { return };
        let by = push(board.area.get(), position);
        if by != Spot::default() {
            let speed = elapsed / 16. / board.camera.scale() * 0.5;
            board.camera.slide(spot(by.x * speed, by.y * speed));
            self.follow_pointer(id, position, mods, cx);
        }
    }

    /// Whether the board used it. If not, it is for the card that is in use.
    pub(super) fn board_wheel(&mut self, id: usize, event: &gpui::ScrollWheelEvent, cx: &mut Context<Self>) -> bool {
        let zooms = self.config.settings.canvas.wheel_zooms;
        let Some(board) = self.boards.get_mut(&id).filter(|board| board.drag.is_none()) else { return true };
        let delta = event.delta.pixel_delta(px(40.));
        let (x, y) = (-f64::from(f32::from(delta.x)), -f64::from(f32::from(delta.y)));
        let asked = event.modifiers.secondary();
        if (asked || board.space) != zooms {
            let hold = board.from_middle(event.position);
            board.camera.zoom_by(-y / 300., (y < 0.).then_some(hold));
            cx.notify();
            return true;
        }
        // The card in use takes the wheel while it has more to show.
        let card = board.node_at(board.to_world(event.position), 0.).filter(|node| board.picked.contains(&node.id));
        if let Some((scroll, _)) = card.and_then(|node| board.scrolls.borrow().get(&node.id).cloned()) {
            let (most, before) = (scroll.max_offset().height, scroll.offset());
            if most > px(0.5) {
                if matches!(event.delta, gpui::ScrollDelta::Lines(_)) {
                    return false; // Its bar makes it glide.
                }
                scroll.set_offset(point(before.x, (before.y + delta.y).clamp(-most, px(0.))));
                cx.notify();
                return true;
            }
        }
        let by = if event.modifiers.shift && x == 0. { spot(y, 0.) } else { spot(x, y) };
        let step = 0.93 / board.camera.scale();
        board.camera.hold = None;
        board.camera.to = board.camera.to + spot(by.x * step, by.y * step);
        cx.notify();
        true
    }

    fn board_clicked(&mut self, id: usize, on: Press, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button == MouseButton::Right {
            return self.show_board_menu(id, event.position, cx);
        }
        if event.button == MouseButton::Middle {
            return self.follow_in_used_card(id, event.position, cx);
        }
        let Some(board) = self.boards.get_mut(&id) else { return };
        let node = match on {
            Press::Title(node) if event.modifiers.secondary() && !board.node(&node).is_some_and(is_group) => return self.open_title(id, &node, true, cx),
            Press::Node(node) if !event.modifiers.shift && board.node(&node).is_some_and(|node| board.uses(node)) => {
                return self.edit_soon(id, node, event, window, cx);
            }
            Press::Node(node) | Press::Side(node, _) | Press::Title(node) => node,
            Press::Edges(_) => match board.hover.clone() {
                Some(node) => node,
                None => return,
            },
            Press::Edge(_) | Press::EdgeLabel(_) if board.readonly => return,
            // Another click on the line in use writes its label.
            Press::Edge(edge) if !event.modifiers.shift && board.picked.len() == 1 && board.picked.contains(&edge) => {
                return self.edit_label(id, &edge, cx);
            }
            Press::EdgeLabel(edge) if !event.modifiers.shift && board.picked.len() == 1 && board.picked.contains(&edge) => {
                self.edit_label(id, &edge, cx);
                // The caret goes where it was pressed once it is known where the text is.
                let (entity, at) = (cx.entity(), event.position);
                return window.on_next_frame(move |window, _| window.on_next_frame(move |_, cx| entity.update(cx, |shell, cx| {
                    let editing = shell.boards.get_mut(&id).and_then(|board| board.editing.as_mut());
                    if let Some(Editing::Label(_, field, place)) = editing && let Some(layout) = place.borrow().as_ref() {
                        field.go(text_index(layout, at, true), false);
                        cx.notify();
                    }
                })));
            }
            Press::Edge(edge) | Press::EdgeLabel(edge) => edge,
            Press::New(kind) => {
                let middle = around(board.camera.at, kind.size());
                return self.add_card(id, kind, middle, cx);
            }
            Press::Empty { .. } | Press::Selection | Press::Pan => return,
        };
        if event.modifiers.shift {
            return board.toggle_pick(&node);
        }
        board.pick_only(&node);
    }

    /// Another click on the card in use writes in it, unless it was for something of the card or there is a second one.
    fn edit_soon(&mut self, id: usize, node: String, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(&id) else { return };
        let clicks = board.clicks;
        let on_text = board.shown.borrow().get(&node).is_some_and(|card| rustdian_editor::with_zoom(board.camera.scale() as f32, || card.1.editor.over_text(event.position)));
        let wait = Duration::from_millis(if on_text { 150 } else { 10 });
        let press = MouseDownEvent { button: MouseButton::Left, position: event.position, modifiers: event.modifiers, click_count: 1, first_mouse: false };
        cx.spawn_in(window, async move |shell, cx| {
            cx.background_executor().timer(wait).await;
            let _ = shell.update_in(cx, |shell, window, cx| {
                if shell.boards.get(&id).is_some_and(|board| board.clicks == clicks && board.node(&node).is_some_and(|node| board.uses(node))) {
                    shell.edit_card(id, &node, Some(press), window, cx);
                }
            });
        })
        .detach();
    }

    /// The middle button opens a link of the card in use in another tab.
    fn follow_in_used_card(&mut self, id: usize, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(&id) else { return };
        let Some(card) = board.canvas.nodes.iter().find(|node| board.uses(node)).and_then(|node| board.shown.borrow().get(&node.id).cloned()) else { return };
        let link = rustdian_editor::with_zoom(board.camera.scale() as f32, || card.1.editor.link_under(at));
        if let Some((_, target)) = link {
            self.follow_to(card.1.file_path.as_deref(), &target, LinkPlace::NewTab, cx);
        }
    }

    /// A click on something of the card in use, which is being read.
    pub(super) fn used_card_clicked(&mut self, id: usize, click: EditorClick, place: LinkPlace, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id).filter(|board| !board.moved) else { return };
        board.clicks += 1;
        let Some(node) = board.canvas.nodes.iter().find(|node| board.uses(node)).map(|node| node.id.clone()) else { return };
        cx.notify();
        if let EditorClick::Task(line) = click {
            // As if it was written.
            if self.start_card(id, &node, cx) {
                self.card_clicked(id, click, place, cx);
                self.finish_card(id, cx);
            }
            // What is unfolded stays so.
            if let Some(shown) = self.boards.get_mut(&id).and_then(|board| Rc::get_mut(board.shown.get_mut().get_mut(&node)?)) {
                shown.1.editor.doc.toggle_task_checkbox_on_line(line);
                shown.1.editor.ensure_syntax_up_to_date();
                shown.0 = shown.1.editor.doc.text();
            }
            return;
        }
        let Some((_, tab)) = board.shown.get_mut().get_mut(&node).and_then(Rc::get_mut) else { return };
        match click {
            EditorClick::Link(target @ (LinkTarget::Footnote(_) | LinkTarget::FootnoteUse(..))) => tab.editor.seek_footnote(&target),
            EditorClick::Link(target) => {
                let source = tab.file_path.clone();
                self.follow_to(source.as_deref(), &target, place, cx);
            }
            EditorClick::Fold(line) => tab.editor.toggle_fold(line),
            EditorClick::Copy(line) => {
                if let Some(code) = tab.editor.code_at(line) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
                }
            }
            _ => {}
        }
    }

    /// What dragging with Ctrl makes in the place it went over.
    fn make_in(&mut self, id: usize, rect: Rect, position: Point<Pixels>, cx: &mut Context<Self>) {
        match self.config.settings.canvas.drag {
            CanvasDrag::Menu => {
                if let Some(board) = self.boards.get_mut(&id) {
                    board.held = Some(rect);
                }
                let items = Self::new_items(id, Rc::new(move |_| rect));
                self.show_menu(position, items, cx);
            }
            CanvasDrag::Card => self.add_text_card(id, rect, cx),
            CanvasDrag::Note => self.add_card(id, NewCard::Note, rect, cx),
            CanvasDrag::Media => self.add_card(id, NewCard::Media, rect, cx),
            CanvasDrag::Web => self.ask_name(Renamed::NewPage(id, rect), cx),
            CanvasDrag::Group => self.add_group(id, rect, cx),
        }
    }

    // --- Changes ---

    /// Asks what goes at the end of a line that was dropped on nothing.
    fn offer_end(&mut self, id: usize, from: (String, CanvasSide), at: Spot, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.loose = Some((from.clone(), at));
        let note = from.clone();
        self.show_menu(position, vec![
            Some(MenuItem::new("Agregar tarjeta", None, move |shell, _, cx| {
                shell.add_text_card_at(id, at, from.clone(), cx);
            })),
            Some(MenuItem::new("Agregar nota desde la bóveda", None, move |shell, _, cx| {
                shell.ask_card_file(id, true, Placing::Linked(at, note.clone()), cx);
            })),
        ], cx);
    }

    fn add_text_card_at(&mut self, id: usize, at: Spot, from: (String, CanvasSide), cx: &mut Context<Self>) {
        let rect = hanging(at, opposite(from.1), TEXT_CARD);
        self.add_text_card(id, rect, cx);
        self.link_new_card(id, from);
    }

    /// Joins the card that was just added, which is the picked one. It goes in the same step back.
    fn link_new_card(&mut self, id: usize, from: (String, CanvasSide)) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let Some(node) = board.picked.iter().next().cloned() else { return };
        let side = opposite(from.1);
        board.canvas.edges.push(edge_between(from, (node, side)));
    }

    pub(super) fn add_card(&mut self, id: usize, kind: NewCard, rect: Rect, cx: &mut Context<Self>) {
        match kind {
            NewCard::Text => self.add_text_card(id, rect, cx),
            NewCard::Note => self.ask_card_file(id, true, Placing::Card(rect), cx),
            NewCard::Media => self.ask_card_file(id, false, Placing::Card(rect), cx),
        }
    }

    fn add_text_card(&mut self, id: usize, rect: Rect, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let node = board.add_node("text", rect);
        if let Some(card) = board.node_mut(&node) {
            card.text = Some(String::new());
        }
        self.board_changed(id, cx);
        self.start_card(id, &node, cx);
    }

    pub(super) fn add_group(&mut self, id: usize, rect: Rect, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let node = board.add_node("group", rect);
        if let Some(group) = board.node_mut(&node) {
            group.label = Some("Grupo sin título".into());
        }
        // Groups go under the rest in the file too.
        let group = board.canvas.nodes.pop().expect("it was just added");
        board.canvas.nodes.insert(0, group);
        self.board_changed(id, cx);
        self.edit_label(id, &node, cx);
    }

    /// Asks for the file of a card.
    pub(super) fn ask_card_file(&mut self, id: usize, notes: bool, placing: Placing, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let what = match (&placing, notes) {
            (Placing::Background(_), _) => CardFiles::Pictures,
            (_, true) => CardFiles::Notes,
            (_, false) => CardFiles::Media,
        };
        board.placing = Some(placing);
        self.open_prompt(PromptKind::Card { tab: id, what }, cx);
    }

    pub(super) fn place_card_file(&mut self, id: usize, path: &Path, cx: &mut Context<Self>) {
        let Some(file) = self.vault_path(path) else { return };
        let Some(board) = self.boards.get_mut(&id) else { return };
        let Some(placing) = board.placing.take() else { return };
        let (rect, from) = match placing {
            Placing::Card(rect) => (rect, None),
            Placing::Linked(at, from) => (hanging(at, opposite(from.1), FILE_CARD), Some(from)),
            Placing::Swap(node) => {
                board.remember(board.canvas.clone());
                if let Some(card) = board.node_mut(&node) {
                    (card.file, card.subpath) = (Some(file), None);
                }
                board.new_pictures.push(node);
                return self.board_changed(id, cx);
            }
            Placing::Background(group) => return self.change_group(id, &group, |group| group.background = Some(file), cx),
        };
        let node = board.add_node("file", rect);
        if let Some(card) = board.node_mut(&node) {
            card.file = Some(file);
        }
        board.new_pictures.push(node);
        if let Some(from) = from {
            self.link_new_card(id, from);
        }
        self.board_changed(id, cx);
    }

    /// Each file becomes a card, in rows of ten from the pointer. Those of a folder are not picked.
    pub(super) fn drop_on_board(&mut self, id: usize, paths: Vec<PathBuf>, at: Point<Pixels>, cx: &mut Context<Self>) {
        let one = matches!(&paths[..], [path] if path.is_file());
        let folder = paths.len() == 1 && !one;
        let inside = |file: &PathBuf| paths.iter().any(|path| file.starts_with(path));
        let mut files = self.switcher_files.iter().map(|file| file.path.clone()).filter(inside).collect::<Vec<_>>();
        files.sort_by_cached_key(|file| rustdian_core::name_key(&file.file_stem().unwrap_or_default().to_string_lossy()));
        self.add_file_cards(id, files, self.board_spot(id, at), folder, cx);
    }

    /// The point of a board that is seen at `at`.
    pub(super) fn board_spot(&self, id: usize, at: Point<Pixels>) -> Spot {
        self.boards.get(&id).map(|board| board.to_world(at)).unwrap_or_default()
    }

    /// Puts a card for each file in rows of ten from `at`.
    pub(super) fn add_file_cards(&mut self, id: usize, files: Vec<PathBuf>, at: Spot, unpicked: bool, cx: &mut Context<Self>) {
        const APART: f64 = 45.;
        let files = files.iter().filter_map(|file| self.vault_path(file)).collect::<Vec<_>>();
        let Some(board) = self.boards.get_mut(&id).filter(|_| !files.is_empty()) else { return };
        let (before, was_picked) = (board.canvas.clone(), board.picked.clone());
        let mut made = Vec::new();
        for (count, file) in files.into_iter().enumerate() {
            let step = |cells: usize, size: f64| cells as f64 * (size + APART);
            let from = at + spot(step(count % 10, FILE_CARD.0), step(count / 10, FILE_CARD.1));
            let node = board.place_node("file", Rect { from, to: from + spot(FILE_CARD.0, FILE_CARD.1) });
            if let Some(card) = board.node_mut(&node) {
                card.file = Some(file);
            }
            made.push(node);
        }
        board.remember(before);
        board.new_pictures.extend(made.iter().cloned());
        board.picked = if unpicked { was_picked } else { made.into_iter().collect() };
        self.board_changed(id, cx);
    }

    /// Changes what is behind a group, which may then take the shape of its picture.
    fn change_group(&mut self, id: usize, group: &str, change: impl FnOnce(&mut CanvasNode), cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.remember(board.canvas.clone());
        if let Some(node) = board.node_mut(group) {
            change(node);
            if keeps_ratio(node) {
                board.new_pictures.push(group.to_owned());
            }
        }
        self.board_changed(id, cx);
    }

    pub(super) fn background_menu(&self, id: usize, group: &CanvasNode) -> Vec<Option<MenuItem>> {
        let style = group.background_style.as_deref().unwrap_or("cover");
        let of = |name: &'static str, label: &'static str, icon: ObsidianIcon| {
            let group = group.id.clone();
            Some(MenuItem::new(label, Some(icon), move |shell, _, cx| {
                shell.change_group(id, &group, |group| group.background_style = Some(name.to_owned()).filter(|name| name != "cover"), cx);
            }).checked(style == name))
        };
        let (other, gone) = (group.id.clone(), group.id.clone());
        vec![
            Some(MenuItem::new("Reemplazar fondo", Some(ObsidianIcon::Repeat), move |shell, _, cx| shell.ask_card_file(id, false, Placing::Background(other.clone()), cx))),
            Some(MenuItem::new("Eliminar fondo", Some(ObsidianIcon::ImageOff), move |shell, _, cx| {
                shell.change_group(id, &gone, |group| (group.background, group.background_style) = (None, None), cx);
            })),
            None,
            of("cover", "Portada", ObsidianIcon::Scaling),
            of("ratio", "Mantener relación de aspecto", ObsidianIcon::AspectRatio),
            of("repeat", "Repetir", ObsidianIcon::LayoutGrid),
        ]
    }

    /// A picture takes the largest size with its shape inside its card, once it is loaded.
    fn fit_new_pictures(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(&id).filter(|board| !board.new_pictures.is_empty()) else { return };
        let mut waiting = Vec::new();
        let mut fitted = Vec::new();
        for node in &board.new_pictures {
            let Some(card) = board.node(node) else { continue };
            let Some(path) = self.card_path(card).filter(|path| rustdian_core::is_image_file(path)) else { continue };
            match window.use_asset::<gpui::ImgResourceLoader>(&gpui::Resource::Path(path.into()), cx) {
                Some(Ok(image)) => {
                    let size = image.size(0);
                    let ratio = f64::from(size.width.0) / f64::from(size.height.0.max(1));
                    fitted.push((node.clone(), card.width.min(card.height * ratio).round(), card.height.min(card.width / ratio.max(0.001)).round()));
                }
                Some(Err(_)) => {}
                None => waiting.push(node.clone()),
            }
        }
        let board = self.boards.get_mut(&id).expect("it was just there");
        board.new_pictures = waiting;
        for (node, width, height) in &fitted {
            if let Some(card) = board.node_mut(node) {
                (card.width, card.height) = (*width, *height);
            }
        }
        if !fitted.is_empty() {
            self.board_changed(id, cx);
        }
    }

    /// How tall is what a card holds with that width, without its margins. Only while the window is being laid out.
    fn card_height(&self, id: usize, node: &CanvasNode, width: f64, window: &mut Window, cx: &mut Context<Self>) -> Option<f64> {
        let board = self.boards.get(&id)?;
        let shown = board.shown.borrow().get(&node.id).cloned()?;
        let scale = board.camera.scale() as f32;
        let room = gpui::size(px((width - 2.) as f32 * scale), px(scale));
        let (scroll, theme) = (gpui::ScrollHandle::new(), cx.global::<AppTheme>().clone());
        let mut text = self.card_text(id, node, &shown.1, false, false, &scroll, (scale, room), &theme, cx);
        text.layout_as_root(room.map(gpui::AvailableSpace::Definite), window, cx);
        text.prepaint_at(point(px(20_000.), px(20_000.)), window, cx);
        Some(f64::from(f32::from(scroll.max_offset().height + room.height) / scale))
    }

    /// The cards of a double click on an edge get as tall as what they hold, or as narrow as they can without getting taller.
    fn fit_cards(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(board) = self.boards.get_mut(&id) else { return false };
        let Some((nodes, narrow)) = board.to_fit.take() else { return false };
        let mut canvas = board.canvas.clone();
        for card in canvas.nodes.iter_mut().filter(|node| nodes.contains(&node.id)) {
            let Some(height) = self.card_height(id, card, card.width, window, cx) else { continue };
            if !narrow {
                card.height = fitted_height(height, card.height);
                continue;
            }
            let (mut low, mut high) = (0., card.width);
            while high - low >= 1. {
                let width = f64::round((low + high) / 2.);
                if width == high {
                    break;
                }
                let taller = width < LEAST || self.card_height(id, card, width, window, cx).is_none_or(|now| now > height + 0.5);
                if taller { low = width } else { high = width }
            }
            card.width = high;
        }
        let Some(board) = self.boards.get_mut(&id).filter(|board| board.canvas != canvas) else { return false };
        let before = std::mem::replace(&mut board.canvas, canvas);
        board.remember(before);
        self.board_changed(id, cx);
        true
    }

    pub(super) fn color_picked_cards(&mut self, id: usize, color: Option<String>, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.remember(board.canvas.clone());
        board.paint_picked(color);
        board.colors_open = false;
        self.board_changed(id, cx);
    }

    pub(super) fn open_card_colors(&mut self, id: usize, color: u32, cx: &mut Context<Self>) {
        if let Some(board) = self.boards.get_mut(&id) {
            board.tinting = true;
        }
        self.settings_ui.open_picker(CARDS, color);
        cx.notify();
    }

    /// Takes a color from the picker, which gives many while it is dragged: all are one step back.
    pub(super) fn tint_cards(&mut self, color: u32, cx: &mut Context<Self>) {
        let Some((id, board)) = self.active_board() else { return };
        let first = std::mem::take(&mut board.tinting);
        if first {
            board.remember(board.canvas.clone());
        }
        board.paint_picked(Some(format!("#{color:06x}")));
        self.board_changed(id, cx);
    }

    pub(super) fn delete_cards(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.boards.get_mut(&id).is_some_and(|board| !board.readonly && board.delete_picked()) {
            self.board_changed(id, cx);
        }
    }

    pub(super) fn travel_board(&mut self, id: usize, back: bool, cx: &mut Context<Self>) {
        if self.boards.get_mut(&id).is_some_and(|board| board.travel(back)) {
            self.board_changed(id, cx);
        }
    }

    pub(super) fn arrange_cards(&mut self, id: usize, how: Arrange, cx: &mut Context<Self>) {
        if let Some(board) = self.boards.get_mut(&id) {
            board.arrange(how);
            self.board_changed(id, cx);
        }
    }

    pub(super) fn show_cards(&mut self, id: usize, picked: bool, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let rect = match picked {
            true => board.picked_rect(),
            false => Rect::around(board.canvas.nodes.iter().map(Rect::of)),
        };
        if let Some(rect) = rect {
            self.show_rect(id, rect, cx);
        }
    }

    fn show_rect(&mut self, id: usize, rect: Rect, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let size = board.area.get().size;
        board.camera.show(rect, (f64::from(f32::from(size.width)), f64::from(f32::from(size.height))));
        cx.notify();
    }

    // --- Writing in a card ---

    pub(super) fn edit_card(&mut self, id: usize, node: &str, event: Option<MouseDownEvent>, window: &mut Window, cx: &mut Context<Self>) {
        let group = self.boards.get(&id).and_then(|board| board.node(node)).is_some_and(is_group);
        if group {
            return self.edit_label(id, node, cx);
        }
        if !self.start_card(id, node, cx) {
            return;
        }
        let Some(event) = event else { return };
        // The caret goes where it was pressed once the text can be found.
        let entity = cx.entity();
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |_, cx| {
                entity.update(cx, |shell, cx| {
                    let single = MouseDownEvent { click_count: 1, ..event };
                    shell.press_card(id, &single, cx);
                    shell.drop_in_card(single.position, single.modifiers, cx);
                });
            });
        });
    }

    /// Whether there is something to write in.
    fn start_card(&mut self, id: usize, node: &str, cx: &mut Context<Self>) -> bool {
        let Some(card) = self.boards.get(&id).filter(|board| !board.readonly).and_then(|board| board.node(node)).cloned() else { return false };
        let (path, text, part) = match card.kind.as_str() {
            "text" => (self.boards[&id].path.clone(), card.text.clone().unwrap_or_default(), 0..0),
            "file" => {
                let Some(path) = self.card_path(&card).filter(|path| is_markdown_file(path) && path.is_file()) else { return false };
                let Some(whole) = self.note_source(Some(&path)) else { return false };
                let whole = whole.replace("\r\n", "\n");
                let Some(part) = part_shown(&card, &whole) else { return false };
                (path, whole[part.clone()].to_owned(), part)
            }
            _ => return false,
        };
        let mut tab = TabItem::preview(FIRST_ID + id, path, &text);
        tab.view_mode = ViewMode::LivePreview;
        // Text goes on from its end, a note from its start.
        let caret = match card.kind.as_str() {
            "text" => tab.editor.doc.len_chars(),
            _ => tab.editor.doc.byte_to_char(tab.editor.doc.line_start_byte(page_preview::first_row(&tab))),
        };
        tab.editor.doc.set_cursor_char(caret, false);
        self.leave_other_fields(cx);
        let board = self.boards.get_mut(&id).expect("it was just there");
        board.pick_only(node);
        board.before_edit = Some(board.canvas.clone());
        board.part = (part, text);
        board.editing = Some(Editing::Card(node.to_owned(), Box::new(tab)));
        if board.camera.to_zoom < board.far {
            self.show_cards(id, true, cx);
        }
        self.reset_caret_blink(cx);
        cx.notify();
        true
    }

    /// Opens what a title is of.
    fn open_title(&mut self, id: usize, node: &str, new_tab: bool, cx: &mut Context<Self>) {
        let Some(card) = self.boards.get(&id).and_then(|board| board.node(node)).cloned() else { return };
        if let Some(url) = card.url {
            return self.follow_link(None, &LinkTarget::Url(url), cx);
        }
        let Some(path) = self.card_path(&card) else { return };
        if new_tab && path.is_file() {
            return self.explorer_open_file(path, true, cx);
        }
        let target = card.file.unwrap_or_default() + card.subpath.as_deref().unwrap_or_default();
        self.follow_link(None, &LinkTarget::Note(target), cx);
    }

    pub(super) fn edit_label(&mut self, id: usize, of: &str, cx: &mut Context<Self>) {
        self.leave_other_fields(cx);
        let Some(board) = self.boards.get_mut(&id).filter(|board| !board.readonly) else { return };
        let label = board.node(of).and_then(|node| node.label.clone()).or_else(|| board.edge(of).and_then(|edge| edge.label.clone()));
        let mut field = TextField::new(label.unwrap_or_default());
        field.lines = board.edge(of).is_some();
        field.select_all();
        board.pick_only(of);
        board.before_edit = Some(board.canvas.clone());
        board.editing = Some(Editing::Label(of.to_owned(), field, TextPlace::default()));
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Stops writing. What was written is one step back.
    pub(super) fn finish_card(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let Some(editing) = board.editing.take() else { return };
        if let Editing::Label(of, field, _) = editing {
            board.set_label(&of, field.text());
        }
        if let Some(before) = board.before_edit.take().filter(|before| *before != board.canvas) {
            board.remember(before);
            self.board_changed(id, cx);
        }
        cx.notify();
    }

    /// The card that takes the keys, in the tab in use.
    fn edited_card(&mut self) -> Option<(usize, f32, &mut TabItem)> {
        let (id, board) = self.active_board()?;
        let zoom = board.camera.scale() as f32;
        match board.editing.as_mut()? {
            Editing::Card(_, tab) => Some((id, zoom, tab)),
            Editing::Label(..) => None,
        }
    }

    pub(super) fn press_card(&mut self, id: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let click = self.edited_card().and_then(|(_, zoom, tab)| rustdian_editor::with_zoom(zoom, || tab.editor.handle_mouse_down(event)));
        if let Some(click) = click {
            self.card_clicked(id, click, LinkPlace::of(event.modifiers), cx);
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub(super) fn drag_in_card(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let moved = self.edited_card().is_some_and(|(_, zoom, tab)| rustdian_editor::with_zoom(zoom, || tab.editor.handle_mouse_move(event)));
        if moved {
            cx.notify();
        }
        moved
    }

    pub(super) fn drop_in_card(&mut self, position: Point<Pixels>, keys: gpui::Modifiers, cx: &mut Context<Self>) {
        let click = self.edited_card().and_then(|(id, zoom, tab)| Some((id, rustdian_editor::with_zoom(zoom, || tab.editor.handle_mouse_up(position, keys.secondary()))?)));
        if let Some((id, click)) = click {
            self.card_clicked(id, click, LinkPlace::of(keys), cx);
        }
    }

    pub(super) fn card_clicked(&mut self, id: usize, click: EditorClick, place: LinkPlace, cx: &mut Context<Self>) {
        let Some((_, _, tab)) = self.edited_card() else { return };
        let changed = match click {
            EditorClick::Link(target @ (LinkTarget::Footnote(_) | LinkTarget::FootnoteUse(..))) => {
                tab.editor.seek_footnote(&target);
                false
            }
            EditorClick::Link(target) => {
                let source = tab.file_path.clone();
                self.finish_card(id, cx);
                return self.follow_to(source.as_deref(), &target, place, cx);
            }
            EditorClick::Fold(line) => {
                tab.editor.toggle_fold(line);
                false
            }
            EditorClick::Copy(line) => {
                if let Some(code) = tab.editor.code_at(line) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
                }
                false
            }
            EditorClick::Task(line) => tab.editor.doc.toggle_task_checkbox_on_line(line),
            EditorClick::AddRow(line) => tab.editor.grow_table(line, false),
            EditorClick::AddColumn(line) => tab.editor.grow_table(line, true),
            EditorClick::Changed => true,
            // shortcut: the images of a card do not open the viewer, as in the previews.
            EditorClick::Handle(_) | EditorClick::Image(..) => false,
        };
        if changed {
            self.card_edited(id, cx);
        }
        cx.notify();
    }

    /// Reads something of the note with a number, which may be in a tab or in a card.
    pub(super) fn with_note<T>(&self, id: usize, read: impl FnOnce(&TabItem) -> T) -> Option<T> {
        let written = || self.boards.values().find_map(|board| match &board.editing {
            Some(Editing::Card(_, tab)) if tab.id == id => Some(&**tab),
            _ => None,
        });
        if let Some(tab) = self.layout.find_tab_by_id(id).or_else(written).or_else(|| self.preview_note(id)).or_else(|| self.cell_note(id)) {
            return Some(read(tab));
        }
        let card = self.boards.values().find_map(|board| board.shown.borrow().values().find(|card| card.1.id == id).cloned())?;
        Some(read(&card.1))
    }

    /// Puts another header in the note of a card or of a preview, in place of its first `old` bytes.
    pub(super) fn write_header(&mut self, id: usize, header: &str, old: usize, cx: &mut Context<Self>) -> bool {
        let written = self.boards.iter_mut().find_map(|(board, open)| match &mut open.editing {
            Some(Editing::Card(_, tab)) if tab.id == id => Some((*board, tab)),
            _ => None,
        });
        if let Some((board, tab)) = written {
            tab.editor.doc.replace_bytes(0..old, header);
            self.card_edited(board, cx);
            return true;
        }
        if self.write_preview_header(id, header, old, cx) {
            return true;
        }
        if let Some(done) = self.write_cell_header(id, header, old, cx) {
            return done;
        }
        let card = self.boards.values_mut().filter(|board| !board.readonly).find_map(|board| board.shown.get_mut().values_mut().find(|card| card.1.id == id));
        let Some((text, tab)) = card.and_then(Rc::get_mut) else { return false };
        let Some(path) = tab.file_path.clone() else { return false };
        let before = std::mem::take(text);
        tab.editor.doc.replace_bytes(0..old, header);
        tab.editor.ensure_syntax_up_to_date();
        *text = tab.editor.doc.text();
        let fresh = text.clone();
        self.write_note_header(&path, (&before, fresh), header, old, cx)
    }

    /// Puts another header in a note, in its tab or in its file, unless it changed since it was read.
    pub(super) fn write_note_header(&mut self, path: &Path, (before, fresh): (&str, String), header: &str, old: usize, cx: &mut Context<Self>) -> bool {
        if let Some(tab) = self.layout.find_tab_by_path_mut(path) {
            if tab.editor.doc.text().replace("\r\n", "\n") != before {
                return false;
            }
            tab.editor.doc.replace_bytes(0..old, header);
            let tab = tab.id;
            self.note_edited(tab, cx);
            return true;
        }
        let saved = std::fs::read_to_string(path).and_then(|source| {
            if source.replace("\r\n", "\n") != before {
                return Err(std::io::Error::other(page_preview::CHANGED));
            }
            std::fs::write(path, if source.contains("\r\n") { fresh.replace('\n', "\r\n") } else { fresh })
        });
        if let Err(error) = &saved {
            self.notice(format!("No se pudo guardar {}: {error}", path.display()), cx);
        }
        saved.is_ok()
    }

    /// Takes what was written to the board or to the note of the card.
    fn card_edited(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let Some(Editing::Card(node, tab)) = &mut board.editing else { return };
        tab.editor.ensure_syntax_up_to_date();
        let (node, text, path) = (node.clone(), tab.editor.doc.text(), tab.file_path.clone());
        let card = board.canvas.nodes.iter_mut().find(|other| other.id == node);
        if let Some(card) = card.filter(|card| card.kind == "text") {
            card.text = Some(text);
            return self.board_changed(id, cx);
        }
        let Some(path) = path else { return };
        let (part, written) = board.part.clone();
        let open = self.layout.find_tab_by_path_mut(&path).map(|tab| (tab.id, tab.editor.doc.text()));
        // shortcut: a note without a tab is written on every key, debounce it if notes get very long.
        let source = match &open {
            Some((_, whole)) => Ok(whole.clone()),
            None => std::fs::read_to_string(&path),
        };
        let place = source.and_then(|source| {
            let whole = source.replace("\r\n", "\n");
            let range = page_preview::locate(&whole, &part, &written).ok_or_else(|| std::io::Error::other(page_preview::CHANGED))?;
            if open.is_none() {
                let fresh = format!("{}{text}{}", &whole[..range.start], &whole[range.end..]);
                std::fs::write(&path, if source.contains("\r\n") { fresh.replace('\n', "\r\n") } else { fresh })?;
            }
            Ok(range)
        });
        match place {
            Ok(range) => {
                if let Some(tab) = open.and_then(|(open, _)| self.layout.find_tab_by_id_mut(open)) {
                    tab.editor.doc.replace_bytes(range.clone(), &text);
                    let tab = tab.id;
                    self.note_edited(tab, cx);
                }
                if let Some(board) = self.boards.get_mut(&id) {
                    board.part = (range.start..range.start + text.len(), text);
                }
            }
            Err(error) => self.notice(format!("No se pudo guardar {}: {error}", path.display()), cx),
        }
    }

    // --- Keys ---

    pub(super) fn handle_board_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let command = self.editor_command(&event.keystroke);
        if self.boards.is_empty() || self.editing_property() {
            return false;
        }
        if self.settings_ui.picks_cards() {
            self.picker_key(event, cx);
            return true;
        }
        let Some((id, board)) = self.active_board() else { return false };
        let (key, mods) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        match &mut board.editing {
            Some(Editing::Label(_, field, place)) => {
                let lines = field.lines;
                match key {
                    "escape" => {}
                    "enter" if field.lines => field.insert("\n"),
                    "enter" => self.finish_card(id, cx),
                    "up" | "down" | "home" | "end" if field.lines && place.borrow().as_ref().is_some_and(|layout| move_by_lines(field, layout, key, mods.shift, mods.secondary(), true)) => {}
                    _ if field.key(event, cx) == FieldKey::Ignored => return !(mods.secondary() || mods.alt),
                    _ => {}
                }
                // What is written on a line is kept as it goes.
                if let Some(Editing::Label(of, field, _)) = self.boards.get(&id).and_then(|board| board.editing.as_ref()).filter(|_| lines) {
                    let (of, text) = (of.clone(), field.text().to_owned());
                    if self.boards.get_mut(&id).is_some_and(|board| board.set_label(&of, &text)) {
                        self.board_changed(id, cx);
                    }
                }
                self.reset_caret_blink(cx);
                cx.notify();
                return true;
            }
            Some(Editing::Card(_, tab)) => {
                if key == "escape" {
                    self.finish_card(id, cx);
                    return true;
                }
                let zoom = board.camera.scale() as f32;
                let start = page_preview::first_row(tab);
                let action = rustdian_editor::with_zoom(zoom, || match command {
                    Some(CommandId::Edit(command)) if tab.editor.run(command, start, true) => Some(EditorKeyAction::TextChanged),
                    Some(CommandId::Edit(_)) => Some(EditorKeyAction::CursorMoved),
                    Some(_) => None,
                    None => Some(handle_editor_key_down(&mut tab.editor, event, cx, start, false, true)),
                });
                match action {
                    None => return false,
                    Some(EditorKeyAction::TextChanged) => self.card_edited(id, cx),
                    Some(EditorKeyAction::Ignored) => return !(mods.secondary() || mods.alt),
                    _ => {}
                }
                self.reset_caret_blink(cx);
                cx.notify();
                return true;
            }
            None => {}
        }
        let secondary = mods.secondary() && !mods.alt;
        match key {
            "space" if !mods.modified() => board.space = true,
            "escape" => {
                board.drag = None;
                board.pick_none();
            }
            "backspace" | "delete" if !mods.modified() => self.delete_cards(id, cx),
            "z" if secondary => self.travel_board(id, !mods.shift, cx),
            "y" if secondary => self.travel_board(id, false, cx),
            "a" if secondary => {
                board.picked = board.canvas.nodes.iter().map(|node| node.id.clone()).collect();
            }
            "c" | "x" if secondary => {
                self.copy_cards(id, cx);
                if key == "x" {
                    self.delete_cards(id, cx);
                }
            }
            "v" if secondary => self.paste_cards(id, cx),
            // GPUI takes Shift away when it makes another character.
            "1" | "!" if !secondary && !mods.alt && (mods.shift || key == "!") => self.show_cards(id, false, cx),
            "2" | "\"" | "@" if !secondary && !mods.alt && (mods.shift || key != "2") => self.show_cards(id, true, cx),
            "up" | "down" | "left" | "right" if !secondary && !mods.alt => {
                let step = board.camera.grid() * if mods.shift { 5. } else { 1. };
                let by = match key {
                    "up" => spot(0., -step),
                    "down" => spot(0., step),
                    "left" => spot(-step, 0.),
                    _ => spot(step, 0.),
                };
                self.nudge_cards(id, by, cx);
            }
            "enter" => {
                let picked = board.picked_nodes().map(|node| node.id.clone()).collect::<Vec<_>>();
                let [node] = picked.as_slice() else { return false };
                self.edit_card(id, node, None, window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn nudge_cards(&mut self, id: usize, mut by: Spot, cx: &mut Context<Self>) {
        let on_grid = self.config.settings.canvas.snap_to_grid;
        let Some(board) = self.boards.get_mut(&id).filter(|board| !board.readonly) else { return };
        let start = board.picked_nodes().cloned().collect::<Vec<_>>();
        let Some(rect) = Rect::around(start.iter().map(Rect::of)) else { return };
        if on_grid {
            // The first step only goes to the next line of the grid. As in the original, not before its start.
            let grid = board.camera.grid();
            let along = |at: f64, by: f64| match ((at % grid).round(), by) {
                (off, by) if off <= 0. || by == 0. => by,
                (off, by) if by < 0. => -off,
                (off, _) => grid - off,
            };
            by = spot(along(rect.from.x, by.x), along(rect.from.y, by.y));
        }
        board.remember(board.canvas.clone());
        board.drag_cards(by, &start, false, None);
        self.board_changed(id, cx);
    }

    fn copy_cards(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(copied) = self.boards.get(&id).map(Board::copied).filter(|copied| !copied.nodes.is_empty()) else { return };
        let words = copied.nodes.iter().filter_map(|node| node.text.as_deref().or(node.file.as_deref()).or(node.url.as_deref())).collect::<Vec<_>>().join("\n\n");
        self.board_clip = Some((words.clone(), copied));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(words));
    }

    fn paste_cards(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(at) = self.boards.get(&id).filter(|board| !board.readonly).map(|board| board.camera.at) else { return };
        let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let cards = self.board_clip.clone().filter(|(words, _)| *words == text).map(|(_, copied)| copied);
        if cards.is_none()
            && let Some(path) = self.clipboard_image(cx)
        {
            return self.add_file_cards(id, vec![path], at, true, cx);
        }
        let board = self.boards.get_mut(&id).expect("it was just there");
        if let Some(cards) = cards {
            board.paste(cards, at);
        } else if text.trim().is_empty() {
            return;
        } else if ["https://", "http://"].iter().any(|scheme| text.trim().starts_with(scheme)) && !text.trim().contains(char::is_whitespace) {
            return self.add_web_card(id, text.trim(), around(at, web_size(text.trim()).unwrap_or(FILE_CARD)), cx);
        } else {
            let node = board.add_node("text", around(at, TEXT_CARD));
            if let Some(card) = board.node_mut(&node) {
                card.text = Some(text);
            }
        }
        self.board_changed(id, cx);
    }

    pub(super) fn add_web_card(&mut self, id: usize, url: &str, rect: Rect, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        let node = board.add_node("link", web_size(url).map_or(rect, |size| hung(rect.from, size)));
        if let Some(card) = board.node_mut(&node) {
            card.url = Some(url.to_owned());
        }
        self.board_changed(id, cx);
    }

    // --- Menus ---

    fn show_board_menu(&mut self, id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(&id) else { return };
        let (at, readonly) = (board.to_world(position), board.readonly);
        let (node, edge) = match self.board_target(board, position) {
            // As in the original, neither the label of a line nor the edges of a card have a menu.
            Press::EdgeLabel(_) | Press::Side(..) | Press::Edges(_) => return,
            Press::Title(node) => (Some(node), None),
            _ => (board.node_at(at, 0.).map(|node| node.id.clone()), board.edge_at(at).map(|edge| edge.id.clone())),
        };
        let many = board.picked.len() > 1 && node.as_ref().is_none_or(|node| board.picked.contains(node));
        let items = match (node, edge) {
            _ if many => self.picked_menu(id),
            (Some(node), _) => {
                self.pick_card(id, &node);
                self.card_menu(id, &node)
            }
            (None, Some(edge)) => {
                if !readonly {
                    self.pick_card(id, &edge);
                }
                self.line_menu(id, &edge, at)
            }
            (None, None) if readonly => return,
            (None, None) => {
                self.pick_card(id, "");
                self.empty_menu(id, at)
            }
        };
        self.show_menu(position, items, cx);
    }

    fn pick_card(&mut self, id: usize, node: &str) {
        if let Some(board) = self.boards.get_mut(&id) {
            if node.is_empty() { board.pick_none() } else { board.pick_only(node) }
        }
    }

    pub(super) fn readonly_item(&self, id: usize) -> Option<MenuItem> {
        let on = self.boards.get(&id).is_some_and(|board| board.readonly);
        Some(MenuItem::new("Solo lectura", Some(ObsidianIcon::Lock), move |shell, _, cx| {
            shell.finish_card(id, cx);
            shell.set_readonly(id, !on, cx);
        }).checked(on))
    }

    /// It is remembered for the file.
    pub(super) fn set_readonly(&mut self, id: usize, on: bool, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.readonly = on;
        let path = board.path.clone();
        self.readonly_boards.retain(|other| *other != path);
        if on {
            self.readonly_boards.push(path);
        }
        cx.notify();
    }

    pub(super) fn snap_items(&self) -> [Option<MenuItem>; 2] {
        let settings = &self.config.settings;
        [
            Some(MenuItem::new("Ajustar a la cuadrícula", Some(ObsidianIcon::Grid), |shell, _, cx| {
                shell.change_settings(cx, |settings| settings.canvas.snap_to_grid = !settings.canvas.snap_to_grid);
            }).checked(settings.canvas.snap_to_grid)),
            Some(MenuItem::new("Ajustar a objetos", Some(ObsidianIcon::SnapToObject), |shell, _, cx| {
                shell.change_settings(cx, |settings| settings.canvas.snap_to_objects = !settings.canvas.snap_to_objects);
            }).checked(settings.canvas.snap_to_objects)),
        ]
    }

    /// What can be added, in the place that `place` gives to each size.
    fn new_items(id: usize, place: Rc<dyn Fn((f64, f64)) -> Rect>) -> Vec<Option<MenuItem>> {
        let add = |label, icon, kind: NewCard| {
            let rect = place(kind.size());
            Some(MenuItem::new(label, Some(icon), move |shell, _, cx| shell.add_card(id, kind, rect, cx)))
        };
        let large = place(FILE_CARD);
        vec![
            add("Agregar tarjeta", ObsidianIcon::StickyNote, NewCard::Text),
            add("Agregar nota desde la bóveda", ObsidianIcon::FileText, NewCard::Note),
            add("Agregar medio desde la bóveda", ObsidianIcon::FileImage, NewCard::Media),
            Some(MenuItem::new("Agregar página web", Some(ObsidianIcon::ExternalLink), move |shell, _, cx| shell.ask_name(Renamed::NewPage(id, large), cx))),
            Some(MenuItem::new("Crear grupo", Some(ObsidianIcon::CreateGroup), move |shell, _, cx| shell.add_group(id, large, cx))),
        ]
    }

    fn empty_menu(&self, id: usize, at: Spot) -> Vec<Option<MenuItem>> {
        let board = &self.boards[&id];
        let mut items = Self::new_items(id, Rc::new(move |size| hung(at, size)));
        items.push(None);
        if board.can_undo() {
            items.push(Some(MenuItem::new("Deshacer", Some(ObsidianIcon::Undo2), move |shell, _, cx| shell.travel_board(id, true, cx))));
        }
        if board.can_redo() {
            items.push(Some(MenuItem::new("Rehacer", Some(ObsidianIcon::RedoTwo), move |shell, _, cx| shell.travel_board(id, false, cx))));
        }
        items.extend([None, Some(MenuItem::new("Pegar", Some(ObsidianIcon::ClipboardCheck), move |shell, _, cx| shell.paste_cards(id, cx))), None]);
        items.extend(self.snap_items());
        items.push(self.readonly_item(id));
        items
    }

    fn zoom_item(id: usize) -> Option<MenuItem> {
        Some(MenuItem::new("Acercar a la selección", Some(ObsidianIcon::ZoomToSelection), move |shell, _, cx| shell.show_cards(id, true, cx)))
    }

    fn delete_item(id: usize) -> Option<MenuItem> {
        Some(MenuItem::new("Eliminar", Some(ObsidianIcon::Trash2), move |shell, _, cx| shell.delete_cards(id, cx)).danger())
    }

    fn card_menu(&self, id: usize, node: &str) -> Vec<Option<MenuItem>> {
        let board = &self.boards[&id];
        let Some(card) = board.node(node) else { return Vec::new() };
        let mut items = vec![Self::zoom_item(id)];
        let own = node.to_owned();
        let edit = |label| Some(MenuItem::new(label, Some(ObsidianIcon::Edit), {
            let own = own.clone();
            move |shell, window, cx| shell.edit_card(id, &own, None, window, cx)
        }));
        let path = self.card_path(card);
        match card.kind.as_str() {
            kind if board.readonly && kind != "link" => {}
            "group" => items.push(edit("Editar etiqueta")),
            "text" => {
                items.push(edit("Editar"));
                let own = own.clone();
                items.push(Some(MenuItem::new("Convertir a archivo...", Some(ObsidianIcon::FileInput), move |shell, _, cx| shell.ask_name(Renamed::CardFile(id, own.clone()), cx))));
            }
            "file" => {
                let notes = card.file.as_deref().is_none_or(|file| is_markdown_file(Path::new(file)) || is_board(Path::new(file)));
                let swapped = own.clone();
                let icon = if path.as_deref().is_some_and(Path::is_file) { ObsidianIcon::ArrowLeftRight } else { ObsidianIcon::Repeat };
                items.push(Some(MenuItem::new("Intercambiar archivo...", Some(icon), move |shell, _, cx| {
                    shell.ask_card_file(id, notes, Placing::Swap(swapped.clone()), cx);
                })));
                if path.as_deref().is_some_and(is_markdown_file) {
                    items.push(edit("Editar"));
                    for (label, blocks) in [("Acotar al encabezado...", false), ("Acotar al bloque...", true)] {
                        let card = own.clone();
                        items.push(Some(MenuItem::new(label, Some(ObsidianIcon::Minimize2), move |shell, _, cx| {
                            shell.open_prompt(PromptKind::Narrow { tab: id, card: card.clone(), blocks }, cx);
                        })));
                    }
                }
            }
            "link" => {
                let changed = own.clone();
                if !board.readonly {
                    items.push(Some(MenuItem::new("Cambiar la URL...", Some(ObsidianIcon::Link), move |shell, _, cx| shell.ask_name(Renamed::Page(id, changed.clone()), cx))));
                }
                let (open, copied) = (card.url.clone().unwrap_or_default(), card.url.clone().unwrap_or_default());
                items.push(Some(MenuItem::new("Abrir en explorador", Some(ObsidianIcon::Globe), move |shell, _, cx| shell.follow_link(None, &LinkTarget::Url(open.clone()), cx))));
                items.push(Some(MenuItem::new("Copiar dirección URL", Some(ObsidianIcon::Copy), move |shell, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(copied.clone()));
                    shell.notice("URL copiado al portapapeles", cx);
                })));
            }
            _ => {}
        }
        let [mut open, mut outside, mut copy] = path.filter(|path| path.is_file()).map(|path| self.file_card_items(&path)).unwrap_or_default();
        if card.subpath.is_some() {
            // Nothing for the whole file when only a part of it is shown.
            open.truncate(1);
            outside.clear();
            copy.clear();
        }
        items.push(None);
        items.extend(open);
        items.push(None);
        items.extend(outside);
        if !board.readonly {
            items.extend([None, Self::delete_item(id)]);
        }
        items.push(None);
        items.extend(copy);
        items
    }

    /// The file of a card and the parts of it that the card can show.
    pub(super) fn card_parts(&self, id: usize, card: &str, blocks: bool) -> (String, Vec<NoteBlock>) {
        let path = self.boards.get(&id).and_then(|board| board.node(card)).and_then(|card| self.card_path(card));
        let text = self.note_source(path.as_deref()).unwrap_or_default();
        let mut parts = note_blocks(&text);
        parts.retain(|part| blocks || part.heading.is_some());
        (path.and_then(|path| self.vault_path(&path)).unwrap_or_default(), parts)
    }

    pub(super) fn narrow_card(&mut self, id: usize, card: &str, part: Option<NoteBlock>, blocks: bool, cx: &mut Context<Self>) {
        let path = self.boards.get(&id).and_then(|board| board.node(card)).and_then(|card| self.card_path(card));
        let part = match part {
            None => None,
            Some(part) if !blocks => Some(format!("#{}", heading_target(part.text.trim_start_matches('#')))),
            Some(NoteBlock { id: Some(name), .. }) => Some(format!("#^{name}")),
            Some(part) => {
                // It needs a name to be found.
                let name = super::knowledge_ui::suggest::new_block_id();
                if !self.name_block(path.as_deref(), &part, &name, cx) {
                    return;
                }
                Some(format!("#^{name}"))
            }
        };
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.remember(board.canvas.clone());
        if let Some(card) = board.node_mut(card) {
            card.subpath = part;
        }
        self.board_changed(id, cx);
    }

    pub(super) fn board_groups(&self, id: usize) -> Vec<(String, String)> {
        let nodes = self.boards.get(&id).into_iter().flat_map(|board| &board.canvas.nodes);
        nodes.filter(|node| is_group(node)).map(|group| (group.id.clone(), group.label.clone().filter(|label| !label.is_empty()).unwrap_or("Grupo sin título".into()))).collect()
    }

    pub(super) fn jump_to_group(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.active_board() {
            self.open_prompt(PromptKind::Group(id), cx);
        }
    }

    /// Picks a card of the board that was just opened and moves until it is seen whole.
    pub(super) fn show_card(&mut self, card: &str, cx: &mut Context<Self>) {
        self.sync_boards(cx);
        let Some((id, board)) = self.active_board() else { return };
        let Some(rect) = board.node(card).map(Rect::of) else { return };
        board.pick_only(card);
        if board.fit || board.area.get().size.width == px(0.) {
            return; // It shows everything at first.
        }
        let (seen, rect) = (board.seen(), rect.grown(board.camera.grid()));
        if rect.width() > seen.width() || rect.height() > seen.height() {
            return self.show_rect(id, rect, cx);
        }
        let by = |from: f64, to: f64, seen_from: f64, seen_to: f64| if to > seen_to { to - seen_to } else { (from - seen_from).min(0.) };
        let to = board.camera.at + spot(by(rect.from.x, rect.to.x, seen.from.x, seen.to.x), by(rect.from.y, rect.to.y, seen.from.y, seen.to.y));
        (board.camera.to, board.camera.hold) = (to, None);
        cx.notify();
    }

    pub(super) fn show_group(&mut self, id: usize, group: &str, cx: &mut Context<Self>) {
        if let Some(rect) = self.boards.get(&id).and_then(|board| board.node(group)).map(Rect::of) {
            self.show_rect(id, rect, cx);
        }
    }

    /// The only picked thing, if it is a card with its own text.
    pub(super) fn picked_text_card(&self) -> Option<(usize, String)> {
        let id = self.layout.active_tab()?.id;
        let board = self.boards.get(&id).filter(|board| board.picked.len() == 1 && !board.readonly)?;
        let card = board.picked_nodes().next().filter(|node| node.kind == "text")?;
        Some((id, card.id.clone()))
    }

    pub(super) fn convert_picked_card(&mut self, cx: &mut Context<Self>) {
        if let Some((id, card)) = self.picked_text_card() {
            self.ask_name(Renamed::CardFile(id, card), cx);
        }
    }

    pub(super) fn card_url(&self, id: usize, card: &str) -> String {
        self.boards.get(&id).and_then(|board| board.node(card)).and_then(|card| card.url.clone()).unwrap_or_default()
    }

    /// What was written in the window that asks for an address or a name.
    pub(super) fn name_card(&mut self, what: Renamed, text: &str, cx: &mut Context<Self>) {
        match what {
            Renamed::NewPage(id, rect) => self.add_web_card(id, text, rect, cx),
            Renamed::Page(id, card) => self.set_card_url(id, &card, text, cx),
            Renamed::CardFile(id, card) => self.card_to_file(id, &card, text, cx),
            Renamed::Heading(_) | Renamed::File(_) => {}
        }
    }

    pub(super) fn release_board_space(&mut self, cx: &mut Context<Self>) {
        for board in self.boards.values_mut().filter(|board| board.space) {
            board.space = false;
            cx.notify();
        }
    }

    fn line_menu(&self, id: usize, edge: &str, at: Spot) -> Vec<Option<MenuItem>> {
        let board = &self.boards[&id];
        let own = edge.to_owned();
        let other = board.edge(edge).and_then(|edge| {
            let curve = board.curve(edge)?;
            // The end that is farther from the pointer.
            let to = curve.0[0].far_from(at) <= curve.0[3].far_from(at);
            Some(if to { edge.to_node.clone() } else { edge.from_node.clone() })
        });
        let mut items = Vec::new();
        if !board.readonly {
            items.push(Some(MenuItem::new("Editar etiqueta", Some(ObsidianIcon::Edit), move |shell, _, cx| shell.edit_label(id, &own, cx))));
        }
        items.push(Some(MenuItem::new("Seguir conexión", Some(ObsidianIcon::CornerDownRight), move |shell, _, cx| {
            if let Some(other) = &other {
                shell.pick_card(id, other);
                shell.show_cards(id, true, cx);
            }
        })));
        if !board.readonly {
            items.extend([None, Self::delete_item(id)]);
        }
        items
    }

    fn picked_menu(&self, id: usize) -> Vec<Option<MenuItem>> {
        let board = &self.boards[&id];
        let mut items = vec![Self::zoom_item(id)];
        if !board.readonly {
            items.push(Some(MenuItem::new("Crear grupo", Some(ObsidianIcon::CreateGroup), move |shell, _, cx| shell.group_picked(id, cx))));
            items.extend([
                None,
                Some(MenuItem::new("Cortar", Some(ObsidianIcon::Scissors), move |shell, _, cx| {
                    shell.copy_cards(id, cx);
                    shell.delete_cards(id, cx);
                })),
                Some(MenuItem::new("Copiar", Some(ObsidianIcon::Copy), move |shell, _, cx| shell.copy_cards(id, cx))),
                Some(MenuItem::new("Pegar", Some(ObsidianIcon::ClipboardCheck), move |shell, _, cx| shell.paste_cards(id, cx))),
            ]);
        }
        let mut files = Vec::new();
        for file in board.picked_nodes().filter(|node| node.kind == "file").filter_map(|node| self.card_path(node)).filter(|path| path.is_file()) {
            if !files.contains(&file) {
                files.push(file);
            }
        }
        if files.len() > 1 {
            items.extend(Self::several_files_items(files));
        }
        if !board.readonly {
            items.extend([None, Some(MenuItem::new("Borrar", Some(ObsidianIcon::Trash2), move |shell, _, cx| shell.delete_cards(id, cx)))]);
        }
        items
    }

    pub(super) fn group_picked(&mut self, id: usize, cx: &mut Context<Self>) {
        let rect = self.boards.get(&id).and_then(|board| Rect::around(board.picked_nodes().map(Rect::of)));
        if let Some(rect) = rect {
            self.add_group(id, rect.grown(20.), cx);
        }
    }

    /// Makes a note with the text of a card and shows it in its place.
    pub(super) fn card_to_file(&mut self, id: usize, node: &str, name: &str, cx: &mut Context<Self>) {
        let text = self.boards.get(&id).and_then(|board| board.node(node)).and_then(|card| card.text.clone()).unwrap_or_default();
        let Some(folder) = self.new_note_directory() else { return };
        let written = rustdian_core::create_note(&folder, Some(name)).map_err(|error| error.to_string()).and_then(|path| std::fs::write(&path, text).map(|()| path).map_err(|error| error.to_string()));
        match written {
            Ok(path) => {
                let file = self.vault_path(&path);
                if let Some(board) = self.boards.get_mut(&id) {
                    board.remember(board.canvas.clone());
                    if let Some(card) = board.node_mut(node) {
                        (card.kind, card.text, card.file, card.color) = ("file".into(), None, file, None);
                    }
                }
                self.refresh_explorer_tree(cx);
                self.board_changed(id, cx);
            }
            Err(error) => self.notice(format!("No se pudo crear el archivo: {error}"), cx),
        }
    }

    fn make_lost_note(&mut self, path: &Path, cx: &mut Context<Self>) {
        let (folder, name) = (path.parent().unwrap_or(path), path.file_stem().unwrap_or_default().to_string_lossy());
        let made = std::fs::create_dir_all(folder).map_err(rustdian_core::CoreError::from).and_then(|()| rustdian_core::create_note_if_missing(folder, &name));
        match made {
            Ok(_) => self.refresh_explorer_tree(cx),
            Err(error) => self.notice(format!("No se pudo crear la nota: {error}"), cx),
        }
        cx.notify();
    }

    pub(super) fn set_card_url(&mut self, id: usize, node: &str, url: &str, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.remember(board.canvas.clone());
        if let Some(card) = board.node_mut(node) {
            card.url = Some(url.to_owned());
        }
        self.board_changed(id, cx);
    }

    /// A new board, open and ready.
    pub(super) fn create_board(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(folder) = folder.or_else(|| self.new_board_directory()) else { return };
        let path = rustdian_core::free_path(&folder, "Sin título", "canvas");
        // An empty file is an empty board, as in the original.
        match std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&path, "")) {
            Ok(()) => {
                self.refresh_explorer_tree(cx);
                self.explorer_open_file(path.clone(), false, cx);
                self.edit_active_title(&path, cx);
            }
            Err(error) => self.notice(format!("No se pudo crear el lienzo: {error}"), cx),
        }
    }

    /// The boards that show a file that moved follow it.
    pub(super) fn boards_follow(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        let (Some(old), Some(new)) = (self.vault_path(from), self.vault_path(to)) else { return };
        self.save_boards(cx);
        let folder = format!("{old}/");
        let moved = |file: &str| match file.strip_prefix(&folder) {
            Some(rest) => Some(format!("{new}/{rest}")),
            None => (file == old).then(|| new.clone()),
        };
        let (_, count) = self.change_boards(|node| {
            let shown = if is_group(node) { &mut node.background } else { &mut node.file };
            let follows = shown.as_deref().and_then(moved);
            follows.map(|file| *shown = Some(file)).is_some()
        });
        if count > 0 {
            self.reload_boards(cx);
            let text = if count == 1 { "Canvas actualizó 1 tarjeta incrustada".to_owned() } else { format!("Canvas actualizó {count} tarjetas incrustadas") };
            self.good_news(text, cx);
        }
    }

    /// The cards that show a heading go on with its new name.
    pub(super) fn boards_follow_heading(&mut self, note: &Path, old: &str, new: &str, cx: &mut Context<Self>) {
        let (Some(note), old) = (self.vault_path(note), old.to_lowercase()) else { return };
        let (files, _) = self.change_boards(|node| {
            let shown = node.subpath.as_deref().is_some_and(|part| heading_target(part).to_lowercase() == old);
            let follows = shown && node.file.as_ref() == Some(&note);
            if follows {
                node.subpath = Some(format!("#{new}"));
            }
            follows
        });
        if files > 0 {
            self.reload_boards(cx);
            // The original does not translate it either.
            self.notice(format!("Canvas detected file renames affecting {files} canvas files, updating..."), cx);
        }
    }

    /// Changes the cards of every board. Gives how many files and cards it changed.
    fn change_boards(&self, mut change: impl FnMut(&mut CanvasNode) -> bool) -> (usize, usize) {
        let (mut files, mut count) = (0, 0);
        for board in self.switcher_files.iter().map(|file| &file.path).filter(|path| is_board(path) && path.exists()) {
            let Ok(Ok(mut canvas)) = std::fs::read_to_string(board).map(|text| rustdian_core::canvas::Canvas::parse(&text)) else { continue };
            let changed = canvas.nodes.iter_mut().filter_map(|node| change(node).then_some(())).count();
            if changed == 0 {
                continue;
            }
            let written = canvas.to_text().map_err(|error| error.to_string()).and_then(|text| std::fs::write(board, text).map_err(|error| error.to_string()));
            match written {
                Ok(()) => (files, count) = (files + 1, count + changed),
                Err(error) => eprintln!("Advertencia: no se pudo actualizar {}: {error}", board.display()),
            }
        }
        (files, count)
    }
}

/// The edges of a rectangle that are this close.
fn edges_at(rect: Rect, at: Spot, reach: f64) -> (i8, i8) {
    let near = |from: f64, to: f64, at: f64| if (at - from).abs() <= reach { -1 } else if (at - to).abs() <= reach { 1 } else { 0 };
    let close = rect.grown(reach).holds(Rect { from: at, to: at });
    if close { (near(rect.from.x, rect.to.x, at.x), near(rect.from.y, rect.to.y, at.y)) } else { (0, 0) }
}

/// The height of a card for a content, whose margins also depend on it.
fn fitted_height(content: f64, now: f64) -> f64 {
    let mut height = now;
    for _ in 0..10 {
        height = (content + 2. * least_margin(height)).round() + 2.;
    }
    height
}

/// Between a tenth of the card and 16.
fn least_margin(height: f64) -> f64 {
    (height * 0.1 - 3.).clamp(0., 16.)
}

/// Whether it says how to reach it: `https:`, `file:`...
pub(super) fn is_address(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, rest)| {
        !rest.trim_matches('/').is_empty() && scheme.starts_with(|ch: char| ch.is_ascii_alphabetic()) && scheme.chars().all(|ch| ch.is_ascii_alphanumeric() || "+-.".contains(ch))
    })
}

/// Where the part of its note that a card shows is: all of it, unless it has a heading or a block.
fn part_shown(card: &CanvasNode, whole: &str) -> Option<std::ops::Range<usize>> {
    match card.subpath.as_deref().map(|part| part.trim_start_matches('#')).filter(|part| !part.is_empty()) {
        Some(part) => super::knowledge_ui::part_of_note(whole, part),
        None => Some(0..whole.len()),
    }
}

fn edge_between((from_node, from_side): (String, CanvasSide), (to_node, to_side): (String, CanvasSide)) -> CanvasEdge {
    CanvasEdge { id: new_id(), from_node, from_side: Some(from_side), to_node, to_side: Some(to_side), ..CanvasEdge::default() }
}

/// A card with its middle at a point.
pub(super) fn around(at: Spot, (width, height): (f64, f64)) -> Rect {
    let half = spot(width / 2., height / 2.);
    Rect { from: at - half, to: at + half }
}

/// The card of a video has its own size.
fn web_size(url: &str) -> Option<(f64, f64)> {
    let host = url.trim_start_matches("https://").trim_start_matches("http://");
    let host = host.strip_prefix("www.").or(host.strip_prefix("m.")).unwrap_or(host);
    let video = host.strip_prefix("youtube.com/").or(host.strip_prefix("youtu.be/"))?;
    video.starts_with(|c: char| c.is_ascii_alphanumeric() || "_-".contains(c)).then_some((640., 360.))
}

/// A card with its corner at a point.
fn hung(at: Spot, (width, height): (f64, f64)) -> Rect {
    Rect { from: at, to: at + spot(width, height) }
}

/// A card with the middle of a side at a point.
fn hanging(at: Spot, side: CanvasSide, size: (f64, f64)) -> Rect {
    let rect = around(at, size);
    rect.moved(at - rect.side(side))
}

/// How far the pointer is past the edge, counting the last 30 px.
fn push(area: Bounds<Pixels>, position: Point<Pixels>) -> Spot {
    let along = |at: Pixels, from: Pixels, to: Pixels| {
        let (at, from, to) = (f64::from(f32::from(at)), f64::from(f32::from(from)) + 30., f64::from(f32::from(to)) - 30.);
        (if at < from { at - from } else if at > to { at - to } else { 0. }).clamp(-40., 40.)
    };
    spot(along(position.x, area.left(), area.right()), along(position.y, area.top(), area.bottom()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_hangs_from_the_side_that_was_joined() {
        let rect = hanging(spot(100., 50.), CanvasSide::Left, (250., 60.));
        assert_eq!((rect.from, rect.to), (spot(100., 20.), spot(350., 80.)));
        assert!(is_address("https://example.org") && !is_address("example.org") && !is_address("https://"));
        assert!(["https://youtu.be/a-1", "http://www.youtube.com/watch?v=x"].iter().all(|url| web_size(url).is_some()));
        assert!(["https://youtube.com/", "https://example.org/youtu.be/a"].iter().all(|url| web_size(url).is_none()));
    }
}
