//! How a board is drawn. See `docs/specs/fase-2-file-explorer.md`, "Lienzo".

use super::*;
use super::super::hover_fade::mix;
use super::super::ring;
use super::super::dialogs::{close_button, dialog_backdrop, dialog_card};
use crate::text_field::{FieldText, LongText};
use gpui::{HitboxBehavior, ScrollHandle, fill, size};
use rustdian_core::CanvasLabels;
use rustdian_core::canvas::Canvas;

const SWATCH: Pixels = px(24.);
/// The gap between the picked cards and their menu.
const MENU_GAP: f64 = 10.;

/// The six colors that have a number, or the one written.
fn color_of(color: Option<&str>, theme: &AppTheme) -> Option<Hsla> {
    let colors = &theme.colors;
    let color = color.filter(|color| !color.is_empty())?;
    if let Some(at) = color.parse::<usize>().ok().filter(|at| (1..=6).contains(at)) {
        return Some(palette(colors)[at - 1]);
    }
    let hex = color.strip_prefix('#').filter(|hex| hex.len() == 6)?;
    u32::from_str_radix(hex, 16).ok().map(|hex| gpui::rgb(hex).into())
}

/// Red, orange, yellow, green, cyan and purple.
fn palette(colors: &rustdian_theme::ColorTokens) -> [Hsla; 6] {
    [colors.syntax_operator, colors.syntax_important, colors.syntax_function, colors.syntax_string, colors.syntax_property, colors.syntax_value]
}

fn plain_color(theme: &AppTheme) -> Hsla {
    gpui::rgb(if theme.mode == ThemeMode::Dark { 0x7e7e7e } else { 0xc0c0c0 }).into()
}

/// Whether black reads better than white over it.
fn is_light(color: Hsla) -> bool {
    let color = gpui::Rgba::from(color);
    0.299 * color.r + 0.587 * color.g + 0.114 * color.b >= 150. / 255.
}

fn at_px(at: Spot) -> Point<Pixels> {
    point(px(at.x as f32), px(at.y as f32))
}

impl AppShell {
    pub(in crate::shell) fn render_board(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let Some(board) = self.boards.get(&id) else { return div().flex_1().into_any_element() };
        let colors = &theme.colors;
        if let Some(error) = &board.error {
            let text = format!("No se pudo leer el lienzo: {error}");
            return div().flex_1().p(px(32.)).text_center().text_size(px(13.)).text_color(colors.text_muted).child(text).into_any_element();
        }
        let area = board.area.clone();
        let shell = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                let fitted = shell.update(cx, |shell, cx| shell.fit_cards(id, window, cx));
                if area.replace(bounds) != bounds || fitted {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        );
        let root = div().id(("board", id)).relative().flex_1().min_h_0().w_full().overflow_hidden().bg(colors.background_primary).child(measure.absolute().inset_0());
        if board.area.get().size.width == px(0.) {
            return root.into_any_element();
        }
        // Over the rest, which would hide the pointer from it.
        let outside = div().id("board-outside").absolute().inset_0().on_drop(
            cx.listener(move |shell, files: &gpui::ExternalPaths, window, cx| shell.drop_outside_on_board(id, files.paths(), window.mouse_position(), cx)),
        );
        let editing = board.editing.as_ref().map(Editing::id);
        let view = board.in_view(board.canvas.nodes.iter().map(|node| Rect::of(node).grown(60.)).collect());
        let shown = |node: &&CanvasNode| view.contains(&Rect::of(node).grown(60.));
        let groups: Vec<_> = board.drawn().filter(|node| is_group(node)).filter(shown).map(|node| self.render_group(id, board, node, theme, cx)).collect();
        // The missing files go over the board, which takes the clicks.
        // shortcut: the buttons of one that is partly covered do not work until it is on top.
        let (mut cards, mut lost) = (Vec::new(), Vec::new());
        let mut used = None;
        for node in board.drawn().filter(|node| !is_group(node) && editing != Some(&node.id)).filter(shown) {
            let card = self.render_card(id, board, node, theme, cx);
            // What is in it answers to the pointer.
            if board.uses(node) { used = Some(card) } else { cards.push(card) }
            if let Some(choices) = self.render_lost_card(id, board, node, theme, cx) {
                if board.covered(node) { &mut cards } else { &mut lost }.push(choices);
            }
        }
        let edited = editing.and_then(|of| board.node(of)).filter(|node| !is_group(node)).map(|node| self.render_card(id, board, node, theme, cx));
        let labels: Vec<_> = board.canvas.edges.iter().filter_map(|edge| self.render_line_label(id, board, edge, theme, cx)).collect();
        root.child(grid(board, theme))
            .children(groups)
            .child(boxes(board, theme))
            .child(lines(board, theme))
            .children(labels)
            .children(cards)
            .children(board.blank.then(|| Self::render_first_steps(board, theme)))
            .child(self.board_overlay(id, board, cx))
            .children(used)
            .child(Self::board_marks(board, theme))
            .children(lost)
            .children(edited)
            .children(self.render_picked_menu(id, board, theme, cx))
            .child(self.render_board_controls(id, board, theme, cx))
            .child(self.render_new_cards(id, theme, cx))
            .child(outside)
            .into_any_element()
    }

    /// What to do with a new board, in its middle.
    fn render_first_steps(board: &Board, theme: &AppTheme) -> impl IntoElement + use<> {
        let scale = board.camera.scale() as f32;
        let at = at_px(board.camera.out(Spot::default())) + point(board.area.get().size.width / 2., board.area.get().size.height / 2.);
        let accent = theme.colors.color_accent;
        let wide = px(2000. * scale);
        let steps = ["Arrastrar desde abajo o con doble clic", "Espacio + Arrastrar para panear", "Ctrl + Girar la rueda hacer zoom"];
        // A box around that point that centers the message.
        div().absolute().left(at.x - wide / 2.).top(at.y - wide / 2.).size(wide).flex().items_center().justify_center().child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .whitespace_nowrap()
                .px(px(24. * scale))
                .py(px(16. * scale))
                .rounded(theme.radius.m * scale)
                .bg(accent.opacity(0.1))
                .text_color(accent)
                .text_size(px(20. * scale))
                .line_height(px(30. * scale))
                .children(steps),
        )
    }

    /// The place of a rectangle of the board in its tab.
    fn placed(board: &Board, rect: Rect) -> Bounds<Pixels> {
        let half = board.area.get().size / 2.;
        let middle = point(half.width, half.height);
        let (from, to) = (at_px(board.camera.out(rect.from)) + middle, at_px(board.camera.out(rect.to)) + middle);
        Bounds::from_corners(from, to)
    }

    fn at_board(board: &Board, rect: Rect) -> gpui::Div {
        let place = Self::placed(board, rect);
        div().absolute().left(place.origin.x).top(place.origin.y).w(place.size.width).h(place.size.height)
    }

    /// A press in the label that is being written.
    fn label_press(id: usize, cx: &mut Context<Self>) -> crate::text_field::OnPress {
        let view = cx.entity();
        Rc::new(move |at, extend, clicks, _, cx| {
            view.update(cx, |shell, cx| {
                if let Some(Editing::Label(_, field, _)) = shell.boards.get_mut(&id).and_then(|board| board.editing.as_mut()) {
                    field.press(at, extend, clicks);
                }
                shell.reset_caret_blink(cx);
                cx.notify();
            })
        })
    }

    fn label_field(&self, id: usize, field: &TextField, theme: &AppTheme, cx: &mut Context<Self>) -> FieldText {
        FieldText {
            id: ("board-label", id).into(),
            field: field.clone(),
            placeholder: Default::default(),
            focused: true,
            caret_visible: self.caret_visible,
            placeholder_color: theme.colors.text_faint,
            caret_color: theme.colors.caret_color,
            selection_color: theme.colors.selection_background,
            on_press: Self::label_press(id, cx),
        }
    }

    /// Remembers where a title is, for the pointer.
    fn title_mark(board: &Board, id: &str) -> impl IntoElement + use<> {
        let (titles, id) = (board.titles.clone(), id.to_owned());
        canvas(move |bounds, _, _| _ = titles.borrow_mut().insert(id, bounds), |_, _, _, _| {}).absolute().inset_0()
    }

    fn render_group(&self, id: usize, board: &Board, node: &CanvasNode, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let scale = board.camera.scale() as f32;
        let soft = scale * board.camera.relief() as f32;
        let own = color_of(node.color.as_deref(), theme);
        let color = own.unwrap_or(plain_color(theme));
        let radius = theme.radius.m * scale;
        let label = match &board.editing {
            Some(Editing::Label(of, field, _)) if *of == node.id => Some(
                div()
                    .bg(colors.background_primary)
                    .text_color(colors.text_normal)
                    .child(ring(px(2. * soft), theme.radius.s * soft, color))
                    // The text gives the size of the box.
                    .child(div().invisible().pr(px(1.)).child(format!("{}\u{200b}", field.text())))
                    .child(div().absolute().inset_0().px(px(8. * soft)).py(px(4. * soft)).child(self.label_field(id, field, theme, cx))),
            ),
            _ => node.label.clone().filter(|label| !label.is_empty()).map(|label| {
                let text = match own {
                    Some(own) if is_light(own) => gpui::black(),
                    Some(_) => gpui::white(),
                    None => colors.text_muted,
                };
                div().truncate().bg(own.unwrap_or(color.opacity(0.1))).text_color(text).child(label)
            }),
        };
        let gap = px(4. * soft);
        Self::at_board(board, Rect::of(node))
            .child(div().absolute().inset_0().rounded(radius).bg(color.opacity(0.07)))
            .children(self.card_path(node).filter(|path| rustdian_core::is_image_file(path)).map(|path| {
                let picture = backdrop(path, node.background_style.as_deref() == Some("repeat"), scale).size_full();
                let corners = corners(radius - px(scale), colors.background_primary).absolute().inset_0();
                div().absolute().inset(px(scale)).overflow_hidden().child(picture).child(corners)
            }))
            .child(frame(board, node, own, radius, scale, theme))
            .children(label.map(|label| {
                div().absolute().left_0().bottom_full().mb(gap).max_w_full().flex().child(
                    label
                        .relative()
                        .px(px(8. * soft))
                        .py(px(4. * soft))
                        .rounded(theme.radius.s * soft)
                        .text_size(px(22.5 * soft))
                        .line_height(px(22.5 * soft))
                        .child(Self::title_mark(board, &node.id)),
                )
            }))
            .into_any_element()
    }

    fn render_card(&self, id: usize, board: &Board, node: &CanvasNode, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let scale = board.camera.scale() as f32;
        let soft = scale * board.camera.relief() as f32;
        let radius = theme.radius.m * scale;
        let own = color_of(node.color.as_deref(), theme);
        let far = board.camera.zoom <= board.far;
        let path = self.card_path(node);
        let title = match node.kind.as_str() {
            "file" => path.as_deref().map(|path| {
                let name = if is_markdown_file(path) && path.is_file() { path.file_stem() } else { path.file_name() };
                let part = node.subpath.as_deref().map(|part| format!(" \u{203a} {}", part.strip_prefix('#').unwrap_or(part))).unwrap_or_default();
                format!("{}{part}", name.unwrap_or_default().to_string_lossy())
            }),
            "link" => node.url.clone(),
            _ => None,
        };
        let labels = match self.config.settings.canvas.labels {
            CanvasLabels::Always => true,
            CanvasLabels::Hover => board.hover.as_ref() == Some(&node.id),
            CanvasLabels::Never => false,
        };
        let lost = path.as_deref().is_some_and(|path| !path.is_file());
        let label = title.clone().filter(|_| !far && labels).map(|title| {
            let picked = board.picked.contains(&node.id);
            div()
                .absolute()
                .left_0()
                .bottom_full()
                .mb(px(4. * soft))
                .max_w_full()
                .truncate()
                .text_size(px(15. * soft))
                .line_height(px(19.5 * soft))
                .text_color(if picked { colors.text_muted } else { colors.text_faint })
                .child(Self::title_mark(board, &node.id))
                .when(lost, |el| {
                    let icon = obsidian_icon(ObsidianIcon::AlertTriangle, px(15. * soft), if picked { colors.text_muted } else { colors.text_faint });
                    el.flex().items_center().gap(px(4. * soft)).child(icon.flex_shrink_0())
                })
                .child(title)
        });
        let editing = matches!(&board.editing, Some(Editing::Card(of, _)) if *of == node.id);
        let place = Self::placed(board, Rect::of(node));
        let content = self.card_content(id, board, node, path.as_deref(), title, (scale, place.size - size(px(2. * scale), px(2. * scale)), far && !editing), theme, cx);
        let shade = own.map(|own| own.opacity(0.07));
        let carried = matches!(board.drag, Some(Drag::Move { .. })) && board.picked.contains(&node.id);
        let shadow = match carried {
            true => theme.modal_shadow().into_iter().map(|one| gpui::BoxShadow { offset: one.offset * scale, blur_radius: one.blur_radius * scale, ..one }).collect(),
            false => rustdian_theme::shadows(&[(0.1, 0.5 * scale, scale)]),
        };
        let body = frame(board, node, own, radius, scale, theme).bg(colors.background_primary).shadow(shadow);
        let inside = div()
            .absolute()
            .inset(px(scale))
            .rounded(radius - px(scale))
            .overflow_hidden()
            .when_some(shade, |el, shade| el.bg(shade))
            .child(content);
        Self::at_board(board, Rect::of(node))
            .children(label)
            .child(body)
            .child(inside)
            .when(editing, |el| {
                el.occlude()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        shell.press_card(id, event, cx);
                    }))
                    .on_mouse_move(cx.listener(|shell, event: &MouseMoveEvent, _, cx| {
                        shell.drag_in_card(event, cx);
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|shell, event: &MouseUpEvent, _, cx| {
                        shell.drop_in_card(event.position, event.modifiers, cx);
                    }))
            })
            .into_any_element()
    }

    /// What a card whose file is gone offers.
    fn render_lost_card(&self, id: usize, board: &Board, node: &CanvasNode, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let path = self.card_path(node).filter(|path| !path.is_file())?;
        let colors = &theme.colors;
        let scale = board.camera.scale() as f32;
        if board.camera.zoom <= board.far {
            return None;
        }
        type Run = Box<dyn Fn(&mut AppShell, &mut Context<AppShell>)>;
        let (made, swapped, gone) = (path.clone(), node.id.clone(), node.id.clone());
        let notes = is_markdown_file(&path) || is_board(&path);
        let mut choices: Vec<(&'static str, ObsidianIcon, Hsla, Run)> = Vec::new();
        if is_markdown_file(&path) && !board.readonly {
            choices.push(("Nueva nota", ObsidianIcon::Edit, colors.text_normal, Box::new(move |shell, cx| shell.make_lost_note(&made, cx))));
        }
        if !board.readonly {
            choices.push(("Intercambiar archivo...", ObsidianIcon::Repeat, colors.text_normal, Box::new(move |shell, cx| shell.ask_card_file(id, notes, Placing::Swap(swapped.clone()), cx))));
            choices.push(("Eliminar", ObsidianIcon::Trash2, colors.background_modifier_error, Box::new(move |shell, cx| {
                shell.pick_card(id, &gone);
                shell.delete_cards(id, cx);
            })));
        }
        let hover = colors.background_modifier_hover;
        let choices: Vec<_> = choices.into_iter().map(|(label, icon, color, run)| {
            div()
                .id(SharedString::from(format!("lost-{}-{label}", node.id)))
                .occlude()
                .flex()
                .items_center()
                .gap(px(8. * scale))
                .px(px(12. * scale))
                .py(px(8. * scale))
                .border(px(scale))
                .border_color(colors.background_modifier_border)
                .rounded_full()
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .text_color(color)
                .child(obsidian_icon(icon, px(16. * scale), color).flex_shrink_0())
                .child(div().min_w_0().truncate().child(label))
                .on_click(cx.listener(move |shell, _, _, cx| run(shell, cx)))
        }).collect();
        let text = format!("No se encontró \"{}\".", node.file.as_deref().unwrap_or_default());
        Some(
            Self::at_board(board, Rect::of(node))
                .overflow_hidden()
                .p(px(12. * scale))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .text_size(px(15. * scale))
                .line_height(px(19.5 * scale))
                .child(div().flex_shrink_0().text_center().child(text))
                .child(div().flex_shrink_0().max_w_full().flex().flex_col().mt(px(20. * scale)).gap(px(8. * scale)).text_size(px(13. * scale)).line_height(px(16.9 * scale)).children(choices))
                .into_any_element(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn card_content(&self, id: usize, board: &Board, node: &CanvasNode, path: Option<&Path>, title: Option<String>, (scale, room, far): (f32, gpui::Size<Pixels>, bool), theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let color = color_of(node.color.as_deref(), theme).unwrap_or(plain_color(theme));
        let notice = |text: String| {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_center()
                .p(px(24. * scale))
                .text_size(px(15. * scale))
                .line_height(px(19.5 * scale))
                .text_color(colors.text_muted)
                .child(div().w_full().child(text))
                .into_any_element()
        };
        let text = match node.kind.as_str() {
            "text" if far => {
                let side = room.width.min(room.height) * 0.4;
                let icon = obsidian_icon(ObsidianIcon::AlignLeft, side, color.opacity(0.3));
                return div().size_full().flex().items_center().justify_center().bg(color.opacity(0.1)).child(icon).into_any_element();
            }
            "text" => node.text.clone().unwrap_or_default(),
            "file" => {
                let Some(path) = path.filter(|path| path.is_file()) else {
                    // Its text and buttons go over the overlay.
                    return div().into_any_element();
                };
                if rustdian_core::is_image_file(path) {
                    use gpui::StyledImage;
                    return gpui::img(path.to_path_buf()).size_full().rounded(theme.radius.m * scale - px(scale)).object_fit(gpui::ObjectFit::Contain).into_any_element();
                }
                if is_board(path) {
                    let board = self.knowledge.index.board(path).map(|board| board.canvas.clone());
                    return board.map_or_else(|| div().into_any_element(), |board| small_board(board, scale, theme));
                }
                if super::media_ui::is_media(path) {
                    return super::media_ui::MediaInside::new((&cx.entity(), id), path.to_path_buf()).filling().into_any_element();
                }
                if !is_markdown_file(path) {
                    return notice(title.unwrap_or_default());
                }
                if far {
                    return div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_center()
                        .p(px(24. * scale))
                        .bg(color.opacity(0.1))
                        .text_size(px(32. * scale))
                        .line_height(px(41.6 * scale))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(div().w_full().child(title.unwrap_or_default()))
                        .into_any_element();
                }
                let whole = self.note_source(Some(path)).unwrap_or_default().replace("\r\n", "\n");
                match part_shown(node, &whole) {
                    Some(part) => whole[part].to_owned(),
                    None => {
                        let part = node.subpath.as_deref().unwrap_or_default().trim_start_matches('#');
                        format!("##### Imposible encontrar “{part}” en {}", path.file_stem().unwrap_or_default().to_string_lossy())
                    }
                }
            }
            // shortcut: web pages are not drawn, that needs a browser inside the window.
            "link" => return notice(node.url.clone().unwrap_or_default()),
            other => return notice(format!("Tarjeta «{other}» que esta versión no conoce.")),
        };
        let scroll = {
            let mut scrolls = board.scrolls.borrow_mut();
            let (scroll, drawn) = scrolls.entry(node.id.clone()).or_insert_with(|| (ScrollHandle::new(), scale));
            // The same row stays at the top.
            scroll.set_offset(scroll.offset() * (scale / *drawn));
            *drawn = scale;
            scroll.clone()
        };
        if let Some(Editing::Card(_, tab)) = board.editing.as_ref().filter(|editing| editing.id() == node.id) {
            return self.card_text(id, node, tab, true, true, &scroll, (scale, room), theme, cx);
        }
        let source = path.unwrap_or(&board.path).to_path_buf();
        let known = board.shown.borrow().get(&node.id).filter(|shown| shown.0 == text && shown.1.file_path.as_deref() == Some(&source)).cloned();
        let shown = known.unwrap_or_else(|| {
            // Every card needs its own number.
            let number = FIRST_ID + (1 << 20) + (u64::from_str_radix(&node.id, 16).unwrap_or(node.id.len() as u64) as usize & 0xf_ffff);
            let tab = crate::workspace_state::TabItem::preview(number, source, &text);
            let made = Rc::new((text, tab));
            board.shown.borrow_mut().insert(node.id.clone(), made.clone());
            made
        });
        let used = board.uses(node);
        self.card_text(id, node, &shown.1, false, used, &scroll, (scale, room), theme, cx)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn card_text(&self, id: usize, node: &CanvasNode, tab: &crate::workspace_state::TabItem, editing: bool, used: bool, scroll: &ScrollHandle, (scale, room): (f32, gpui::Size<Pixels>), theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let theme = &theme.scaled(scale);
        let shell = cx.entity();
        let holder = shell.clone();
        let source = tab.file_path.as_deref();
        let note = NoteContext {
            theme,
            is_known: &|target| self.link_exists(source, target),
            embed: &|target| self.embed((&holder, tab.id), source, target),
            on_click: Rc::new(move |click, window, cx| {
                let place = LinkPlace::of(window.modifiers());
                shell.update(cx, |shell, cx| if editing { shell.card_clicked(id, click, place, cx) } else { shell.used_card_clicked(id, click, place, cx) });
            }),
        };
        let first = page_preview::first_row(tab);
        let press = cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            shell.press_card(id, event, cx);
        });
        let caret_visible = self.caret_visible;
        let path_of_note = source.filter(|_| node.kind == "file");
        rustdian_editor::zoomed(scale, room, || {
            let mut blocks = if editing {
                let view = EditorView { focused: true, caret_visible, live: true, first_line: first, menu: false, top_fraction: px(0.), line_numbers: false, note: &note };
                vec![render_editor_lines(tab.id, &tab.editor, &view, press)]
            } else {
                rustdian_editor::render_reading_content(&tab.editor, first, &note)
            };
            if !editing && blocks.len() > 1 {
                // The space under the last block is part of the card.
                blocks.remove(blocks.len() - 2);
            }
            let least = least_margin(f64::from(f32::from(room.height) / scale + 2.)) as f32 * scale;
            let margin = || {
                let mut margin = div().min_h(px(least)).max_h(px(16. * scale));
                // The text only gets what the margins leave.
                margin.style().flex_grow = Some(1000.);
                margin
            };
            // Hidden, it still leaves its margin.
            let title = path_of_note.map(|_| match node.subpath.is_none() && self.config.settings.inline_title {
                true => self.note_title(tab, theme, cx),
                false => div().w_full().flex_shrink_0().h(px(12.944 * scale)).into_any_element(),
            });
            let properties = path_of_note.filter(|_| node.subpath.is_none()).and_then(|_| self.render_properties(tab, false, room.width - px(44. * scale), theme, cx));
            let area = div()
                .id(("card-text", tab.id))
                .size_full()
                .flex()
                .flex_col()
                .pl(px(16. * scale))
                .pr(px(28. * scale)) // the bar always has its place
                .font_family(theme.typography.font_text.clone())
                .text_size(theme.typography.text_size)
                .child(margin().flex_shrink_0())
                .children(title)
                .children(properties.map(|properties| div().w_full().flex_shrink_0().child(properties)))
                .child(div().w_full().flex_grow().flex_shrink_0().children(blocks))
                .child(margin().flex_shrink_0());
            tab.editor.find().scroll = Some(scroll.clone());
            if used { area.scrollable_with_room(scroll, theme).into_any_element() } else { area.overflow_hidden().track_scroll(scroll).into_any_element() }
        })
        .into_any_element()
    }

    fn render_line_label(&self, id: usize, board: &Board, edge: &CanvasEdge, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let colors = &theme.colors;
        let field = match &board.editing {
            Some(Editing::Label(of, field, place)) if *of == edge.id => Some((field, place)),
            _ => None,
        };
        let label = edge.label.clone().filter(|label| !label.is_empty());
        if field.is_none() && label.is_none() {
            return None;
        }
        let soft = (board.camera.scale() * board.camera.relief()) as f32;
        let middle = at_px(board.camera.out(board.curve(edge)?.at(0.5)));
        let half = board.area.get().size / 2.;
        let color = color_of(edge.color.as_deref(), theme).unwrap_or(plain_color(theme));
        let content = match field {
            Some((field, place)) => {
                let text = LongText {
                    field: field.clone(),
                    place: place.clone(),
                    centered: true,
                    caret_visible: self.caret_visible,
                    caret_color: colors.caret_color,
                    selection_color: colors.selection_background,
                    on_press: Self::label_press(id, cx),
                };
                div()
                    .relative()
                    .child(ring(px(3. * soft), theme.radius.s * soft, color))
                    .when(field.text().is_empty(), |el| el.child(div().text_color(colors.text_faint).child("Añadir texto...")))
                    .child(text.render().when(field.text().is_empty(), |el| el.absolute().inset_0().p(px(6. * soft))))
            }
            None => div().children(label),
        };
        // A box without size in the middle of the curve, with the text around it.
        Some(
            div()
                .absolute()
                .left(middle.x + half.width - px(1000.))
                .top(middle.y + half.height - px(1000.))
                .size(px(2000.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    content
                        .max_w(px(340. * soft))
                        .p(px(6. * soft))
                        .rounded(theme.radius.s * soft)
                        .bg(colors.background_primary)
                        .text_center()
                        .text_size(px(20. * soft))
                        .relative()
                        .line_height(px(26. * soft))
                        .child(Self::title_mark(board, &edge.id)),
                )
                .into_any_element(),
        )
    }

    /// Takes the pointer and draws what goes over the cards.
    /// What is drawn over the cards.
    fn board_marks(board: &Board, theme: &AppTheme) -> impl IntoElement + use<> {
        let accent = theme.colors.color_accent;
        let new_card = match &board.drag {
            Some(Drag::New { kind, at }) => Some(Self::placed(board, around(*at, kind.size()))),
            _ => None,
        };
        let scale = board.camera.scale() as f32;
        let half = board.area.get().size / 2.;
        let out = |at: Spot| at_px(board.camera.out(at)) + point(half.width, half.height);
        // Any place of an edge shows the point in its middle.
        let shown_side = board.hover_side.or(match board.hover_edges {
            (0, -1) => Some(CanvasSide::Top),
            (0, 1) => Some(CanvasSide::Bottom),
            (-1, 0) => Some(CanvasSide::Left),
            (1, 0) => Some(CanvasSide::Right),
            _ => None,
        });
        let shown_side = shown_side.filter(|_| matches!(board.drag, None | Some(Drag::Press { .. })) && board.loose.is_none());
        let point_at = shown_side.zip(board.hover.as_deref().and_then(|id| board.node(id))).map(|(side, node)| out(Rect::of(node).grown(-1.).side(side)));
        let reach = px((10. * board.camera.scale() * board.camera.relief()) as f32);
        let guides: Vec<Vec<Point<Pixels>>> = board.guides.iter().map(|guide| guide.iter().map(|at| out(*at)).collect()).collect();
        let border = theme.colors.background_modifier_border;
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if let Some(place) = new_card {
                    let place = Bounds { origin: place.origin + bounds.origin, size: place.size };
                    window.paint_quad(gpui::quad(place, px(8. * scale), accent.opacity(0.2), px(4. * scale), accent, gpui::BorderStyle::Solid));
                }
                for guide in guides {
                    let color = accent.opacity(0.6);
                    let points: Vec<_> = guide.iter().map(|at| *at + bounds.origin).collect();
                    let along = |of: fn(&Point<Pixels>) -> Pixels| points.iter().map(of).fold((px(f32::MAX), px(f32::MIN)), |(low, high), at| (low.min(at), high.max(at)));
                    let (x, y) = (along(|at| at.x), along(|at| at.y));
                    window.paint_quad(fill(Bounds::from_corners(point(x.0 - px(0.5), y.0 - px(0.5)), point(x.1 + px(0.5), y.1 + px(0.5))), color));
                    for at in points {
                        window.paint_quad(fill(Bounds::centered_at(at, size(px(8.), px(8.))), color).corner_radii(px(4.)));
                    }
                }
                if let Some(at) = point_at {
                    let place = Bounds::centered_at(at + bounds.origin, size(reach * 2., reach * 2.));
                    window.paint_quad(gpui::quad(place, reach, accent, px(3.), border, gpui::BorderStyle::Solid));
                }
            },
        )
        .absolute()
        .inset_0()
    }

    /// What takes the pointer of the board.
    fn board_overlay(&self, id: usize, board: &Board, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shell = cx.entity();
        let dragging = !matches!(board.drag, None | Some(Drag::Press { .. }));
        let cursor = match &board.drag {
            Some(Drag::Press { .. } | Drag::Pan { .. } | Drag::Move { .. }) => CursorStyle::ClosedHand,
            _ if board.hover_side.is_some() => CursorStyle::PointingHand,
            _ => match board.hover_edges {
                (0, 0) if board.space || board.hover.is_some() || board.hover_edge.is_some() => CursorStyle::OpenHand,
                (0, 0) => CursorStyle::Arrow,
                (0, _) => CursorStyle::ResizeUpDown,
                (_, 0) => CursorStyle::ResizeLeftRight,
                (x, y) if x == y => CursorStyle::ResizeUpLeftDownRight,
                _ => CursorStyle::ResizeUpRightDownLeft,
            },
        };
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::BlockMouse),
            move |_, hitbox, window, cx| {
                window.set_cursor_style(cursor, &hitbox);
                window.on_mouse_event({
                    let (shell, hitbox) = (shell.clone(), hitbox.clone());
                    move |event: &MouseDownEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Bubble && hitbox.is_hovered(window) {
                            shell.update(cx, |shell, cx| shell.board_press(id, event, window, cx));
                        }
                    }
                });
                window.on_mouse_event({
                    let (shell, hitbox) = (shell.clone(), hitbox.clone());
                    move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Capture && !cx.has_active_drag() {
                            let over = hitbox.is_hovered(window);
                            shell.update(cx, |shell, cx| {
                                // The bar covers the board, so its buttons lost the pointer.
                                if over && shell.hovered_card_button.take().is_some() {
                                    cx.notify();
                                }
                                shell.board_moved(id, event, over, cx);
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let (shell, hitbox) = (shell.clone(), hitbox.clone());
                    move |event: &MouseUpEvent, phase, window, cx| {
                        if phase == gpui::DispatchPhase::Capture {
                            let over = hitbox.is_hovered(window);
                            shell.update(cx, |shell, cx| {
                                shell.board_released(id, event, window, cx);
                                // What is under the pointer may be something else now.
                                let still = MouseMoveEvent { position: event.position, pressed_button: None, modifiers: event.modifiers };
                                shell.board_moved(id, &still, over, cx);
                            });
                        }
                    }
                });
                window.on_mouse_event({
                    let shell = shell.clone();
                    move |event: &gpui::ScrollWheelEvent, phase, window, cx| {
                        // Before the card in use, which would also move by itself.
                        if phase == gpui::DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                            if shell.update(cx, |shell, cx| shell.board_wheel(id, event, cx)) {
                                cx.stop_propagation();
                            }
                        }
                    }
                });
                shell.update(cx, |shell, cx| shell.fit_new_pictures(id, window, cx));
                let moving = shell.update(cx, |shell, _| shell.step_board(id));
                if moving || dragging {
                    window.on_next_frame(move |_, cx| {
                        shell.update(cx, |shell, cx| {
                            let elapsed = shell.boards.get(&id).and_then(|board| board.last_step).map_or(16., |last| last.elapsed().as_secs_f64() * 1000.);
                            shell.push_board(id, elapsed.min(50.), cx);
                            if moving {
                                cx.notify();
                            }
                        });
                    });
                }
            },
        )
        .absolute()
        .inset_0()
    }

    /// One frame of what is moving. Returns whether there are more.
    fn step_board(&mut self, id: usize) -> bool {
        let Some(board) = self.boards.get_mut(&id) else { return false };
        board.blank &= board.canvas.nodes.is_empty();
        if std::mem::take(&mut board.fit)
            && let Some(rect) = Rect::around(board.canvas.nodes.iter().map(Rect::of))
        {
            let size = board.area.get().size;
            board.camera.show(rect, (f64::from(f32::from(size.width)), f64::from(f32::from(size.height))));
            board.camera.arrive();
            return true;
        }
        let now = Instant::now();
        let elapsed = board.last_step.replace(now).map_or(16., |last| (now - last).as_secs_f64() * 1000.).min(100.);
        let moving = board.camera.step(elapsed) | board.step_lines(elapsed);
        if !moving {
            board.last_step = None;
        }
        moving
    }

    fn board_button(&self, name: &'static str, tip: &'static str, icon: ObsidianIcon, off: bool, last: bool, theme: &AppTheme, cx: &mut Context<Self>, run: impl Fn(&mut Self, &MouseDownEvent, &mut Context<Self>) + 'static) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.interactive_hover;
        let button = div()
            .id(name)
            .group(ICON_GROUP)
            .flex()
            .items_center()
            .justify_center()
            .w(px(32.))
            .h(px(if last { 32. } else { 33. }))
            .when(!last, |el| el.border_b_1().border_color(colors.background_modifier_border))
            .bg(colors.background_primary)
            .hover(move |el| el.bg(hover))
            .child(obsidian_icon(icon, px(16.), if off { colors.text_faint } else { colors.text_muted }))
            .on_hover(cx.listener(move |shell, inside, _, cx| shell.set_hovered_tooltip(name, *inside, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                shell.set_hovered_tooltip(name, false, cx);
                run(shell, event, cx);
            }));
        self.with_tooltip(name, tip, TooltipPlacement::Left, theme, button).into_any_element()
    }

    fn render_board_controls(&self, id: usize, board: &Board, theme: &AppTheme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = &theme.colors;
        let group = |buttons: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .rounded(theme.radius.s)
                .border_1()
                .border_color(colors.background_modifier_border)
                .shadow(theme.button_shadow(false))
                .children(buttons)
        };
        let zoom = |by: f64| move |shell: &mut Self, _: &MouseDownEvent, cx: &mut Context<Self>| {
            if let Some(board) = shell.boards.get_mut(&id) {
                let by = if by == 0. { -board.camera.to_zoom } else { by };
                board.camera.zoom_by(by, None);
            }
            cx.notify();
        };
        let (tip, icon) = if board.readonly { ("Desactivar solo lectura", ObsidianIcon::Lock) } else { ("Ajustes de lienzo", ObsidianIcon::Settings) };
        let locked = board.readonly;
        let settings = self.board_button("board-settings", tip, icon, false, true, theme, cx, move |shell, event, cx| {
            if locked {
                return shell.set_readonly(id, false, cx);
            }
            let mut items = Vec::from(shell.snap_items());
            items.push(shell.readonly_item(id));
            shell.show_menu(event.position, items, cx);
        });
        let zooms = vec![
            self.board_button("board-zoom-in", "Acercar", ObsidianIcon::Plus, false, false, theme, cx, zoom(0.5)),
            self.board_button("board-zoom-reset", "Reiniciar zoom", ObsidianIcon::RotateCw, false, false, theme, cx, zoom(0.)),
            self.board_button("board-zoom-fit", "Acercar para ajustar\n(Shift + 1)", ObsidianIcon::Maximize, false, false, theme, cx, move |shell, _, cx| shell.show_cards(id, false, cx)),
            self.board_button("board-zoom-out", "Alejar", ObsidianIcon::Minus, false, true, theme, cx, zoom(-0.5)),
        ];
        let steps = vec![
            self.board_button("board-undo", "Deshacer", ObsidianIcon::Undo2, !board.can_undo(), false, theme, cx, move |shell, _, cx| shell.travel_board(id, true, cx)),
            self.board_button("board-redo", "Rehacer", ObsidianIcon::RedoTwo, !board.can_redo(), true, theme, cx, move |shell, _, cx| shell.travel_board(id, false, cx)),
        ];
        let help = self.board_button("board-help", "Ayuda de lienzo", ObsidianIcon::HelpCircle, false, true, theme, cx, |shell, _, cx| {
            shell.board_help = true;
            cx.notify();
        });
        div()
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .occlude()
            .child(group(vec![settings]))
            .child(group(zooms))
            .child(group(steps))
            .child(group(vec![help]))
    }

    /// The three buttons at the bottom.
    fn render_new_cards(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = &theme.colors;
        let kinds = [
            ("board-new-text", "Arrastrar para añadir tarjeta", ObsidianIcon::StickyNoteThin, NewCard::Text),
            ("board-new-note", "Arrastrar para agregar nota desde la bóveda", ObsidianIcon::FileTextThin, NewCard::Note),
            ("board-new-media", "Arrastrar para agregar medios desde la bóveda", ObsidianIcon::FileImageThin, NewCard::Media),
        ];
        let accent = colors.color_accent;
        let buttons = kinds.map(|(name, tip, icon, kind)| {
            // What covers the board takes the pointer away.
            let over = self.hovered_card_button == Some(name) && self.prompt.is_none() && self.dialog.is_none();
            let shown = obsidian_icon(icon, px(32.), if over { accent } else { colors.text_muted });
            let button = div()
                .id(name)
                .relative()
                .size(px(48.))
                .cursor(CursorStyle::OpenHand)
                .on_hover(cx.listener(move |shell, inside: &bool, _, cx| {
                    shell.hovered_card_button = inside.then_some(name).or(shell.hovered_card_button.filter(|other| *other != name));
                    shell.set_hovered_tooltip(name, *inside, cx);
                }))
                .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                    shell.set_hovered_tooltip(name, false, cx);
                    shell.press_new_card(id, kind, event.position, cx);
                }))
                .child(div().absolute().left(px(8.)).top(px(8.)).child(shown).map(|el| match over {
                    true => el.with_animation((name, 1usize), Animation::new(Duration::from_millis(90)).with_easing(ease_out_cubic), |el, t| el.top(px(8. - 6. * t))).into_any_element(),
                    false => el.with_animation((name, 0usize), Animation::new(Duration::from_millis(90)).with_easing(ease_out_cubic), |el, t| el.top(px(2. + 6. * t))).into_any_element(),
                }));
            self.with_tooltip(name, tip, TooltipPlacement::Top, theme, button).into_any_element()
        });
        div().absolute().bottom(px(16.)).left_0().right_0().flex().justify_center().child(
            div()
                .relative()
                .flex()
                .rounded(theme.radius.s)
                .bg(if theme.mode == ThemeMode::Dark { colors.background_secondary } else { colors.background_primary })
                .shadow(theme.button_shadow(false))
                .occlude()
                .children(buttons)
                .child(div().absolute().inset_0().rounded(theme.radius.s).border_1().border_color(theme.button_edge(false))),
        )
    }

    /// The menu of a button of the selection.
    fn show_board_menu_under(&mut self, id: usize, button: &'static str, items: Vec<Option<MenuItem>>, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get_mut(&id) else { return };
        board.menu_of = button;
        let place = board.titles.borrow().get(button).copied().unwrap_or_default();
        self.show_menu(place.bottom_left() - point(px(2.), px(0.)), items, cx);
    }

    /// The buttons over what is picked.
    fn render_picked_menu(&self, id: usize, board: &Board, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if board.picked.is_empty() || !matches!(board.drag, None | Some(Drag::Press { .. })) {
            return None;
        }
        let colors = &theme.colors;
        let half = board.area.get().size / 2.;
        let picked = board.picked_rect()?;
        let place = Self::placed(board, picked);
        let soft = board.camera.scale() * board.camera.relief();
        let nodes: Vec<_> = board.picked_nodes().collect();
        let edges: Vec<_> = board.canvas.edges.iter().filter(|edge| board.picked.contains(&edge.id)).collect();
        let above = match (nodes.as_slice(), edges.as_slice()) {
            (nodes, _) if nodes.iter().any(|node| is_group(node)) => 35. * soft,
            // The menu of a line leaves room for its label, which is in its middle.
            ([], [edge]) => {
                let middle = board.curve(edge)?.at(0.5).y - picked.from.y;
                let label = if edge.label.is_some() { 19. * soft } else { 10. * board.camera.scale() };
                MENU_GAP.max(20. + label - middle * board.camera.scale())
            }
            // Room for the title of the one on top.
            _ if board.drawn().filter(|node| board.picked.contains(&node.id)).last().is_some_and(|node| node.kind == "file") => 30. * soft,
            _ => MENU_GAP,
        };
        let hover = colors.background_modifier_hover;
        let button = |name: &'static str, tip: &'static str, icon: ObsidianIcon, active: bool, cx: &mut Context<Self>, run: Box<dyn Fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<Self>)>| {
            let open = self.popup_menu.is_some() && board.menu_of == name;
            let button = div()
                .id(name)
                .group(ICON_GROUP)
                .relative()
                .child(Self::title_mark(board, name))
                .px(px(8.))
                .py(px(6.))
                .rounded(theme.radius.s)
                .when(open, |el| el.bg(hover))
                .when(active, |el| el.bg(colors.interactive_accent.opacity(0.1)))
                .when(!active, |el| el.hover(move |el| el.bg(hover)))
                .child(obsidian_icon(icon, px(16.), if active { colors.text_accent } else { colors.icon_color }))
                .on_hover(cx.listener(move |shell, inside, _, cx| shell.set_hovered_tooltip(name, *inside, cx)))
                .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                    shell.set_hovered_tooltip(name, false, cx);
                    run(shell, event, window, cx);
                }));
            self.with_tooltip(name, tip, TooltipPlacement::Top, theme, button).into_any_element()
        };
        let mut buttons = Vec::new();
        if !board.readonly {
            buttons.push(button("board-delete", "Eliminar", ObsidianIcon::Trash2, false, cx, Box::new(move |shell, _, _, cx| shell.delete_cards(id, cx))));
            buttons.push(button("board-color", "Definir color", ObsidianIcon::Palette, board.colors_open, cx, Box::new(move |shell, _, _, cx| {
                if let Some(board) = shell.boards.get_mut(&id) {
                    board.colors_open = !board.colors_open;
                }
                cx.notify();
            })));
        }
        buttons.push(button("board-zoom-picked", "Acercar a la selección\n(Shift + 2)", ObsidianIcon::ZoomToSelection, false, cx, Box::new(move |shell, _, _, cx| shell.show_cards(id, true, cx))));
        if !board.readonly {
            if nodes.len() > 1 {
                buttons.push(button("board-group", "Crear grupo", ObsidianIcon::CreateGroup, false, cx, Box::new(move |shell, _, _, cx| shell.group_picked(id, cx))));
            }
            if nodes.len() > 1 || nodes.first().is_some_and(|node| is_group(node)) {
                buttons.push(button("board-align", "Alinear", ObsidianIcon::AlignStartVertical, false, cx, Box::new(move |shell, _, _, cx| {
                    shell.show_board_menu_under(id, "board-align", align_menu(id), cx);
                })));
            }
            if nodes.is_empty() && !edges.is_empty() {
                let icon = direction(edges[0]).1;
                buttons.push(button("board-direction", "Dirección de línea", icon, false, cx, Box::new(move |shell, _, _, cx| {
                    let items = shell.direction_menu(id);
                    shell.show_board_menu_under(id, "board-direction", items, cx);
                })));
            }
            if let ([], [edge]) = (nodes.as_slice(), edges.as_slice()) {
                let of = edge.id.clone();
                if edge.label.is_some() {
                    let of = of.clone();
                    buttons.push(button("board-unlabel", "Eliminar etiqueta", ObsidianIcon::XSquare, false, cx, Box::new(move |shell, _, _, cx| {
                        if let Some(board) = shell.boards.get_mut(&id) {
                            board.remember(board.canvas.clone());
                            if let Some(edge) = board.edge_mut(&of) {
                                edge.label = None;
                            }
                        }
                        shell.board_changed(id, cx);
                    })));
                }
                buttons.push(button("board-label-line", "Editar etiqueta", ObsidianIcon::Edit, false, cx, Box::new(move |shell, _, _, cx| shell.edit_label(id, &of, cx))));
            }
            if let ([node], []) = (nodes.as_slice(), edges.as_slice()) {
                let editable = matches!(node.kind.as_str(), "text" | "group") || self.card_path(node).is_some_and(|path| is_markdown_file(&path));
                if editable {
                    let of = node.id.clone();
                    let tip = if is_group(node) { "Editar etiqueta" } else { "Editar" };
                    buttons.push(button("board-edit", tip, ObsidianIcon::Edit, false, cx, Box::new(move |shell, _, window, cx| shell.edit_card(id, &of, None, window, cx))));
                }
                if is_group(node) {
                    let (group, tip) = ((*node).clone(), if node.background.is_some() { "Editar fondo" } else { "Definir fondo" });
                    buttons.push(button("board-background", tip, ObsidianIcon::Image, false, cx, Box::new(move |shell, _, _, cx| match group.background {
                        Some(_) => {
                            let items = shell.background_menu(id, &group);
                            shell.show_board_menu_under(id, "board-background", items, cx);
                        }
                        None => shell.ask_card_file(id, false, Placing::Background(group.id.clone()), cx),
                    })));
                }
            }
        }
        let bar = |el: gpui::Div| {
            el.flex()
                .rounded(theme.radius.s)
                .border_1()
                .border_color(colors.background_modifier_border)
                .bg(colors.background_primary)
                .shadow(rustdian_theme::shadows(&[(0.07, 2., 10.)]))
                .gap(px(1.))
                .occlude()
        };
        let swatches = board.colors_open.then(|| {
            let current = nodes.first().map(|node| node.color.clone()).or(edges.first().map(|edge| edge.color.clone())).flatten();
            let choices = std::iter::once((None, plain_color(theme))).chain(palette(colors).into_iter().enumerate().map(|(at, color)| (Some((at + 1).to_string()), color)));
            let row: Vec<_> = choices.enumerate().map(|(at, (value, color))| {
                let active = current == value;
                let face = div().size_full().rounded_full().bg(color).into_any_element();
                swatch(at, face, color, active).on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| shell.color_picked_cards(id, value.clone(), cx)))
            }).collect();
            let custom = current.as_deref().is_some_and(|color| color.starts_with('#'));
            let own = color_of(current.as_deref(), theme).filter(|_| custom);
            let ring_color = own.unwrap_or(colors.background_modifier_border_hover);
            let start = own.map_or(0, |own| u32::from(gpui::Rgba::from(own)) >> 8);
            let picker = self.settings_ui.card_picker().map(|picker| self.color_picker(picker, theme, cx));
            let face = match own {
                Some(own) => div().size_full().rounded_full().bg(own).into_any_element(),
                None => color_wheel(palette(colors)).into_any_element(),
            };
            let custom = swatch(7, face, ring_color, custom)
                .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| shell.open_card_colors(id, start, cx)))
                .children(picker.map(|picker| div().absolute().left(px(-2.)).top(px(21.)).child(picker)));
            let row = row.into_iter().chain([custom]);
            div().absolute().top(px(39.)).left(px(-200.)).right(px(-200.)).flex().justify_center().child(bar(div()).p(px(8.)).children(row))
        });
        let middle = place.center().x;
        let _ = half;
        Some(
            div()
                .absolute()
                .left(middle - px(400.))
                .w(px(800.))
                .top(place.origin.y - px(above as f32 + 34.))
                .flex()
                .justify_center()
                .child(div().relative().child(bar(div()).p(px(2.)).children(buttons)).children(swatches))
                .into_any_element(),
        )
    }

    fn direction_menu(&self, id: usize) -> Vec<Option<MenuItem>> {
        let current = self.boards.get(&id).and_then(|board| board.canvas.edges.iter().find(|edge| board.picked.contains(&edge.id))).map(|edge| direction(edge).0);
        [("No direccional", ObsidianIcon::LineHorizontal, (false, false)), ("Unidireccional", ObsidianIcon::ArrowRight, (false, true)), ("Bidireccional", ObsidianIcon::MoveHorizontal, (true, true))]
            .into_iter()
            .map(|(label, icon, ends)| {
                Some(MenuItem::new(label, Some(icon), move |shell, _, cx| {
                    let Some(board) = shell.boards.get_mut(&id) else { return };
                    board.remember(board.canvas.clone());
                    let picked = board.picked.clone();
                    for edge in board.canvas.edges.iter_mut().filter(|edge| picked.contains(&edge.id)) {
                        // An arrow at the end and nothing at the start is what a line has when it does not say.
                        edge.from_end = ends.0.then(|| "arrow".into());
                        edge.to_end = (!ends.1).then(|| "none".into());
                    }
                    shell.board_changed(id, cx);
                }).checked(current == Some(ends)))
            })
            .collect()
    }

    pub(in crate::shell) fn render_board_help(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.board_help {
            return None;
        }
        let colors = &theme.colors;
        let rows: [(&str, &[&str]); 14] = [
            ("Panear", &["Space + Drag", "Scroll"]),
            ("Panear horizontalmente", &["Shift + Scroll"]),
            ("Ampliar", &["Ctrl + Scroll", "Space + Scroll"]),
            ("Acercar para ajustar", &["Shift + 1"]),
            ("Acercar a la selección", &["Shift + 2"]),
            ("Seleccionar todo", &["Ctrl + A"]),
            ("Agregar/Eliminar de la selección", &["Shift + Click", "Shift + Drag to select"]),
            ("Crear una tarjeta de un tamaño específico", &["Ctrl + Drag to select"]),
            ("Clonar tarjeta", &["Ctrl + Drag"]),
            ("Limitar el movimiento de la tarjeta al eje", &["Shift + Drag"]),
            ("Deshabilitar el ajuste al arrastrar", &["Alt"]),
            ("Eliminar tarjeta", &["Backspace", "Delete"]),
            ("Deshacer", &["Ctrl + Z"]),
            ("Rehacer", &["Ctrl + Y", "Ctrl + Shift + Z"]),
        ];
        let rows = rows.map(|(label, keys)| {
            let keys = keys.iter().map(|keys| {
                div().h(px(20.)).p(px(4.)).rounded_full().bg(colors.background_modifier_hover).text_size(px(12.)).line_height(px(12.)).child((*keys).to_owned())
            });
            div().flex().justify_between().h(px(20.)).child(label).child(div().flex().gap(px(4.)).children(keys))
        });
        let close = |shell: &mut Self, cx: &mut Context<Self>| {
            shell.board_help = false;
            cx.notify();
        };
        let card = dialog_card("board-help-card", theme)
            .child(div().mb(px(11.25)).font_weight(FontWeight::SEMIBOLD).child("Ayuda de lienzo"))
            .child(div().flex().flex_col().gap(px(12.)).children(rows))
            .child(close_button("board-help-close", theme).on_click(cx.listener(move |shell, _, _, cx| close(shell, cx))));
        Some(dialog_backdrop("board-help-back", card, theme).on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| close(shell, cx))).into_any_element())
    }
}

/// `.canvas-color-picker-item`
fn swatch(at: usize, face: AnyElement, color: Hsla, active: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(("board-swatch", at))
        .group("board-swatch")
        .relative()
        .size(SWATCH)
        .m(px(2.))
        .p(px(2.))
        .child(face)
        .child(ring(px(2.), px(12.), color).when(!active, |el| el.invisible().group_hover("board-swatch", |el| el.visible())))
}

/// All the colors around a circle, starting at the top.
fn color_wheel([red, _, yellow, green, _, purple]: [Hsla; 6]) -> impl IntoElement {
    const STEPS: usize = 60;
    let stops = [red, yellow, green, gpui::rgb(0x027aff).into(), purple, red];
    canvas(|_, _, _| {}, move |bounds, (), window, _| {
        let radius = f32::from(bounds.size.width) / 2.;
        let edge = |step: usize| {
            let angle = step as f32 / STEPS as f32 * std::f32::consts::TAU;
            bounds.center() + point(px(radius * angle.sin()), px(-radius * angle.cos()))
        };
        for step in 0..STEPS {
            let at = (step as f32 + 0.5) / STEPS as f32 * (stops.len() - 1) as f32;
            let from = at as usize;
            let mut path = PathBuilder::fill();
            path.move_to(bounds.center());
            path.line_to(edge(step));
            path.line_to(edge(step + 1));
            path.line_to(bounds.center());
            if let Ok(path) = path.build() {
                window.paint_path(path, mix(stops[from], stops[from + 1], at.fract()));
            }
        }
    })
    .size_full()
}

/// Whether each end has an arrow, and its icon.
fn direction(edge: &CanvasEdge) -> ((bool, bool), ObsidianIcon) {
    let ends = (edge.from_end.as_deref() == Some("arrow"), edge.to_end.as_deref() != Some("none"));
    let icon = match ends {
        (true, _) => ObsidianIcon::MoveHorizontal,
        (_, false) => ObsidianIcon::LineHorizontal,
        _ => ObsidianIcon::ArrowRight,
    };
    (ends, icon)
}

fn align_menu(id: usize) -> Vec<Option<MenuItem>> {
    let item = |label, icon, how| Some(MenuItem::new(label, Some(icon), move |shell, _, cx| shell.arrange_cards(id, how, cx)));
    vec![
        item("Alinear a la izquierda", ObsidianIcon::AlignStartVertical, Arrange::Left),
        item("Alinear al centro", ObsidianIcon::AlignCenterVertical, Arrange::Center),
        item("Alinear a la derecha", ObsidianIcon::AlignEndVertical, Arrange::Right),
        None,
        item("Alinear arriba", ObsidianIcon::AlignStartHorizontal, Arrange::Top),
        item("Alinear al medio", ObsidianIcon::AlignCenterHorizontal, Arrange::Middle),
        item("Alinear abajo", ObsidianIcon::AlignEndHorizontal, Arrange::Bottom),
        None,
        item("Ordenar en una fila", ObsidianIcon::StackHorizontal, Arrange::Row),
        item("Ordenar en una columna", ObsidianIcon::StackVertical, Arrange::Column),
        item("Ordenar en una grilla", ObsidianIcon::LayoutGrid, Arrange::Grid),
        None,
        item("Distribuir horizontalmente", ObsidianIcon::DistributeSpaceHorizontal, Arrange::SpreadAcross),
        item("Distribuir verticalmente", ObsidianIcon::DistributeSpaceVertical, Arrange::SpreadDown),
        None,
        item("Justificar horizontalmente", ObsidianIcon::StretchHorizontal, Arrange::JustifyAcross),
        item("Justificar verticalmente", ObsidianIcon::StretchVertical, Arrange::JustifyDown),
    ]
}

/// The border of a card or group, with the ring of what is picked.
/// A board seen whole, in all the room there is.
pub(in crate::shell) fn small_board(board: Arc<Canvas>, scale: f32, theme: &AppTheme) -> AnyElement {
    let Some(all) = Rect::around(board.nodes.iter().map(Rect::of)) else { return div().into_any_element() };
    let theme = theme.clone();
    let pad = all.width().max(all.height()) * 0.05;
    let seen = all.grown(pad);
    canvas(|_, _, _| {}, move |bounds, (), window, _| {
        let room = bounds.size - size(px(8. * scale), px(8. * scale));
        let by = (f64::from(f32::from(room.width)) / seen.width()).min(f64::from(f32::from(room.height)) / seen.height());
        let middle = seen.middle();
        let place = |at: Spot| at_px(spot((at.x - middle.x) * by, (at.y - middle.y) * by)) + bounds.center();
        let long = |length: f64| px((length * by) as f32);
        let card = |node: &CanvasNode, window: &mut Window| {
            let rect = Rect::of(node).grown(2.5);
            let own = color_of(node.color.as_deref(), &theme);
            let color = own.unwrap_or(theme.colors.background_modifier_border);
            let fill = color.opacity(if own.is_some() { 0.5 } else { 0.65 });
            window.paint_quad(gpui::quad(Bounds::from_corners(place(rect.from), place(rect.to)), long(22.5), fill, long(5.), color, gpui::BorderStyle::Solid));
        };
        for node in board.nodes.iter().filter(|node| is_group(node)) {
            card(node, window);
        }
        let node = |id: &str| board.nodes.iter().find(|node| node.id == id);
        for edge in &board.edges {
            let Some((from, to)) = node(&edge.from_node).zip(node(&edge.to_node)) else { continue };
            let (from, to) = (Rect::of(from), Rect::of(to));
            let (from_side, to_side) = (edge.from_side.unwrap_or(from.nearest_side(to.middle())), edge.to_side.unwrap_or(to.nearest_side(from.middle())));
            let [start, a, b, end] = Curve::joining((from.side(from_side), from_side), (to.side(to_side), to_side)).0.map(place);
            let mut path = PathBuilder::stroke(long((pad * 2.).sqrt()));
            path.move_to(start);
            path.cubic_bezier_to(end, a, b);
            if let Ok(path) = path.build() {
                window.paint_path(path, color_of(edge.color.as_deref(), &theme).unwrap_or(gpui::rgb(0xc0c0c0).into()));
            }
        }
        for node in board.nodes.iter().filter(|node| !is_group(node)) {
            card(node, window);
        }
    })
    .size_full()
    .into_any_element()
}

fn frame(board: &Board, node: &CanvasNode, own: Option<Hsla>, radius: Pixels, scale: f32, theme: &AppTheme) -> gpui::Div {
    let picked = board.picked.contains(&node.id);
    let accent = theme.colors.color_accent;
    let (width, color) = match (own, picked) {
        (Some(own), true) => (2., own),
        (Some(own), false) => (2., mix(gpui::transparent_black(), own, 0.7)),
        (None, true) => (1., accent),
        (None, false) => (1., plain_color(theme)),
    };
    div()
        .absolute()
        .inset_0()
        .rounded(radius)
        // A border thinner than a pixel is not drawn on every side: it gets fainter instead.
        .border(px((width * scale).max(1.)))
        .border_color(color.opacity((width * scale).min(1.)))
        .when(picked, |el| el.child(ring(px(2. * scale), radius, own.unwrap_or(accent)).top(px(-(2. + width) * scale)).bottom(px(-(2. + width) * scale)).left(px(-(2. + width) * scale)).right(px(-(2. + width) * scale))))
}

/// Covers what a box with round corners would cut, which GPUI does not do.
pub(in crate::shell) fn corners(radius: Pixels, color: Hsla) -> gpui::Canvas<()> {
    canvas(|_, _, _| {}, move |bounds, (), window, _| {
        // How far the control points of a quarter of a circle are from its corner.
        let near = radius * 0.4477;
        for (corner, x, y) in [
            (bounds.origin, 1., 1.),
            (bounds.top_right(), -1., 1.),
            (bounds.bottom_left(), 1., -1.),
            (bounds.bottom_right(), -1., -1.),
        ] {
            let at = |along: Pixels, down: Pixels| corner + point(along * x, down * y);
            let mut path = PathBuilder::fill();
            path.move_to(corner);
            path.line_to(at(radius, px(0.)));
            path.cubic_bezier_to(at(px(0.), radius), at(near, px(0.)), at(px(0.), near));
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    })
}

/// The picture of a group.
fn backdrop(path: PathBuf, repeat: bool, scale: f32) -> gpui::Canvas<()> {
    canvas(|_, _, _| {}, move |bounds, (), window, cx| {
        let Some(Ok(image)) = window.use_asset::<gpui::ImgResourceLoader>(&gpui::Resource::Path(path.into()), cx) else { return };
        let natural = image.size(0).map(|side| side.0.max(1) as f32);
        let mut draw = |origin: Point<Pixels>, size: gpui::Size<Pixels>| _ = window.paint_image(Bounds { origin, size }, px(0.).into(), image.clone(), 0, false);
        if !repeat {
            let by = (f32::from(bounds.size.width) / natural.width).max(f32::from(bounds.size.height) / natural.height);
            let size = natural.map(|side| px(side * by));
            return draw(bounds.center() - point(size.width / 2., size.height / 2.), size);
        }
        // shortcut: a tiny picture repeats at most 100 times each way, tile it in one texture if somebody notices.
        let size = natural.map(|side| px(side * scale));
        let times = |room: Pixels, side: Pixels| (room / side).ceil().min(100.) as usize;
        for row in 0..times(bounds.size.height, size.height) {
            for column in 0..times(bounds.size.width, size.width) {
                draw(bounds.origin + point(size.width * column as f32, size.height * row as f32), size);
            }
        }
    })
}

/// What goes under the lines and the cards: the selection and the card where a line would end.
fn boxes(board: &Board, theme: &AppTheme) -> impl IntoElement + use<> {
    let accent = theme.colors.color_accent;
    let scale = board.camera.scale() as f32;
    let mut boxes = Vec::new();
    let picking = match &board.drag {
        Some(Drag::Pick { from, to, .. }) => Some(Rect::new(*from, *to)),
        _ => board.held,
    };
    boxes.extend(picking.map(|rect| (rect.grown(AROUND), 2., px(0.), accent.opacity(0.1), accent)));
    boxes.extend(board.picked_box().map(|rect| (rect, 3., px(3. * scale), accent.opacity(0.03), accent.opacity(0.3))));
    if let Some(Drag::Connect { over: Some((node, _)), .. }) = &board.drag
        && let Some(node) = board.node(node)
    {
        boxes.push((Rect::of(node).grown(AROUND), 2., theme.radius.m * scale, accent.opacity(0.1), accent));
    }
    let boxes: Vec<_> = boxes.into_iter().map(|(rect, width, radius, back, color)| (AppShell::placed(board, rect), px(width * scale), radius, back, color)).collect();
    canvas(|_, _, _| {}, move |bounds, (), window, _| {
        for (place, width, radius, back, color) in boxes {
            let place = Bounds { origin: place.origin + bounds.origin, size: place.size };
            window.paint_quad(gpui::quad(place, radius, back, width, color, gpui::BorderStyle::Solid));
        }
    })
    .absolute()
    .inset_0()
}

fn grid(board: &Board, theme: &AppTheme) -> impl IntoElement + use<> {
    let step = px((board.camera.grid() * board.camera.scale()) as f32);
    let from = at_px(board.camera.out(Spot::default()));
    let color = theme.colors.background_modifier_border;
    canvas(|_, _, _| {}, move |bounds, (), window, _| {
        let start = bounds.center() + from;
        let first = |at: Pixels, edge: Pixels| edge + (at - edge) - ((at - edge) / step).floor() * step;
        let mut y = first(start.y, bounds.top());
        while y < bounds.bottom() {
            let mut x = first(start.x, bounds.left());
            while x < bounds.right() {
                window.paint_quad(fill(Bounds::new(point(x, y), size(px(1.4), px(1.4))), color).corner_radii(px(0.7)));
                x += step;
            }
            y += step;
        }
    })
    .absolute()
    .inset_0()
}

fn lines(board: &Board, theme: &AppTheme) -> impl IntoElement + use<> {
    let soft = (board.camera.scale() * board.camera.relief()) as f32;
    let out = |at: Spot| at_px(board.camera.out(at));
    let mut drawn = Vec::new();
    let mut add = |curve: Curve, ends: (bool, bool), color: Hsla, width: f32| {
        let [start, a, b, end] = curve.0;
        // The stub that an arrow would cover.
        let stub = |at: Spot, toward: Spot| {
            let length = at.far_from(toward).max(1e-6);
            at + spot((at.x - toward.x) / length * STUB, (at.y - toward.y) / length * STUB)
        };
        let (tail, tip) = (stub(start, a), stub(end, b));
        drawn.push(([start, a, b, end].map(out), out(tail), out(tip), ends, color, width));
    };
    let moved = match &board.drag {
        Some(Drag::Connect { from, at, over, edge, .. }) => Some((from, at, over, edge)),
        _ => None,
    };
    for edge in &board.canvas.edges {
        if moved.is_some_and(|(_, _, _, own)| own.as_ref().is_some_and(|(id, _)| *id == edge.id)) {
            continue;
        }
        let color = color_of(edge.color.as_deref(), theme).unwrap_or(plain_color(theme));
        if let Some(curve) = board.curve(edge) {
            add(curve, direction(edge).0, color, board.line_width(&edge.id));
        }
    }
    let loose = match (moved, &board.loose) {
        (Some((from, at, over, edge)), _) => Some((from, *at, over.clone(), edge.as_ref())),
        (None, Some((from, at))) => Some((from, *at, None, None)),
        _ => None,
    };
    if let Some((from, at, over, edge)) = loose
        && let Some(start) = board.node(&from.0)
    {
        let start = (Rect::of(start).side(from.1), from.1);
        let end = over.and_then(|(node, side)| Some((Rect::of(board.node(&node)?).side(side), side))).unwrap_or((at, opposite(from.1)));
        let kept = edge.and_then(|(id, _)| board.edge(id));
        let color = kept.and_then(|edge| color_of(edge.color.as_deref(), theme)).unwrap_or(plain_color(theme));
        let ends = kept.map_or((false, true), |edge| direction(edge).0);
        let (curve, ends) = if edge.is_none_or(|(_, moves_end)| *moves_end) { (Curve::between(start, end), ends) } else { (Curve::between(end, start), ends) };
        add(curve, ends, color, if moved.is_some() { 2. } else { 5.5 });
    }
    canvas(|_, _, _| {}, move |bounds, (), window, _| {
        let middle = bounds.center();
        for ([start, a, b, end], tail, tip, ends, color, width) in drawn {
            let mut line = |width: f32, color: Hsla| {
                let mut path = PathBuilder::stroke(px(width * soft));
                path.move_to(if ends.0 { start } else { tail } + middle);
                if !ends.0 {
                    path.line_to(start + middle);
                }
                path.cubic_bezier_to(end + middle, a + middle, b + middle);
                if !ends.1 {
                    path.line_to(tip + middle);
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            // The halo comes in as the line gets thicker.
            let over = ((width - 2.) / 3.5).clamp(0., 1.);
            if over > 0. {
                line(24., color.opacity(0.1 * over));
            }
            line(width, color);
            for (shown, tip, from) in [(ends.1, tip, end), (ends.0, tail, start)] {
                let away = from - tip;
                let length = f32::from(away.x).hypot(f32::from(away.y));
                if !shown || length == 0. {
                    continue;
                }
                let along = point(away.x / length, away.y / length);
                let base = tip + middle + point(along.x * 10.4 * soft, along.y * 10.4 * soft);
                let across = point(-along.y * 6.5 * soft, along.x * 6.5 * soft);
                // The original strokes it with 1 px and round corners.
                for (mut path, close) in [(PathBuilder::fill(), false), (PathBuilder::stroke(px(soft)), true)] {
                    path.move_to(tip + middle);
                    path.line_to(base + across);
                    path.line_to(base - across);
                    path.line_to(tip + middle);
                    let _ = close;
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            }
        }
    })
    .absolute()
    .inset_0()
}
