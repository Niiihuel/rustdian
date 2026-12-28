//! The footnotes of a note in the sidebar, edited where they are listed (Fase 5 spec, §15).

use gpui::CursorStyle;
use rustdian_core::knowledge::{Footnote, footnotes};
use rustdian_editor::{EditorClick, EditorKeyAction, EditorView, NoteContext, handle_editor_key_down, render_editor_lines, render_reading_content};

use super::*;

/// `--footnote-size` in the interface.
pub(in crate::shell) const FOOTNOTE_SIZE: Pixels = px(13.125);

struct Row {
    note: Footnote,
    state: MarkdownEditorState,
}

struct Editing {
    id: String,
    /// The button that goes to the note marks the row without taking the keys.
    focused: bool,
}

#[derive(Default)]
pub(in crate::shell) struct Footnotes {
    /// The tab and the revision of its text that the rows are of.
    seen: Option<(usize, u64)>,
    rows: Vec<Row>,
    editing: Option<Editing>,
}

impl Footnotes {
    fn update(&mut self, tab: &TabItem, indent: &str) {
        let now = (tab.id, tab.editor.doc.revision());
        if self.seen == Some(now) {
            return;
        }
        if self.seen.is_some_and(|(id, _)| id != tab.id) {
            *self = Self::default();
        }
        self.seen = Some(now);
        let text = tab.editor.doc.text();
        let mut old = std::mem::take(&mut self.rows);
        let editing = self.editing.as_ref().map(|editing| editing.id.as_str());
        self.rows = footnotes(&text)
            .into_iter()
            .map(|mut note| {
                let kept = old.iter().position(|row| row.note.id == note.id).map(|at| old.swap_remove(at));
                let Some(row) = kept else {
                    let state = MarkdownEditorState::new(&note.text);
                    return Row { note, state };
                };
                let inside = row.state.doc.text();
                // Spaces and empty lines at its ends are part of it only while it is written.
                let (start, written) = (row.note.body.start, note.written(&inside, indent));
                if editing == Some(&note.id) && text.get(start..).is_some_and(|text| text.starts_with(&written)) {
                    note.body = start..start + written.len();
                    return Row { note, state: row.state };
                }
                let state = if inside == note.text { row.state } else { MarkdownEditorState::new(&note.text) };
                Row { note, state }
            })
            .collect();
        let rows = &self.rows;
        self.editing.take_if(|editing| !rows.iter().any(|row| row.note.id == editing.id));
    }

    fn edited(&mut self) -> Option<&mut Row> {
        let editing = self.editing.as_ref().filter(|editing| editing.focused)?;
        self.rows.iter_mut().find(|row| row.note.id == editing.id)
    }
}

impl AppShell {
    pub(in crate::shell) fn note_indent(&self) -> &'static str {
        if self.config.settings.use_tabs { "\t" } else { "    " }
    }

    pub(in crate::shell) fn editing_footnote(&self) -> bool {
        self.knowledge.footnotes.borrow().editing.as_ref().is_some_and(|editing| editing.focused)
    }

    /// Before a small editor takes the keys.
    pub(in crate::shell) fn leave_other_fields(&mut self, cx: &mut Context<Self>) {
        self.finish_property_edit(cx);
        self.finish_name_edit(cx);
        self.close_all_popups();
        self.editing_search = false;
        self.knowledge.filter_focused = None;
        self.knowledge.suggestions = None;
    }

    fn edit_footnote(&mut self, id: &str, focused: bool, cx: &mut Context<Self>) {
        self.leave_other_fields(cx);
        self.knowledge.footnotes.borrow_mut().editing = Some(Editing { id: id.to_owned(), focused });
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub(in crate::shell) fn leave_footnote(&mut self, cx: &mut Context<Self>) {
        if self.knowledge.footnotes.borrow_mut().editing.take().is_some() {
            cx.notify();
        }
    }

    fn press_footnote(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if let Some(row) = self.knowledge.footnotes.borrow_mut().edited() {
            row.state.handle_mouse_down(event);
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    /// Whether the pointer was selecting text of a footnote.
    pub(in crate::shell) fn drag_footnote(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let moved = self.knowledge.footnotes.borrow_mut().edited().is_some_and(|row| row.state.handle_mouse_move(event));
        if moved {
            cx.notify();
        }
        moved
    }

    pub(in crate::shell) fn drop_footnote(&mut self, position: Point<Pixels>, keys: gpui::Modifiers, cx: &mut Context<Self>) {
        let click = self.knowledge.footnotes.borrow_mut().edited().and_then(|row| row.state.handle_mouse_up(position, keys.secondary()));
        match click {
            Some(EditorClick::Link(target)) => {
                let source = self.panel_path(Panel::Footnotes);
                self.follow_to(source.as_deref(), &target, LinkPlace::of(keys), cx);
            }
            Some(EditorClick::Fold(line)) => {
                if let Some(row) = self.knowledge.footnotes.borrow_mut().edited() {
                    row.state.toggle_fold(line);
                }
            }
            _ => {}
        }
    }

    pub(in crate::shell) fn handle_footnote_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if !self.editing_footnote() {
            return false;
        }
        if event.keystroke.key == "escape" {
            self.leave_footnote(cx);
            return true;
        }
        let command = self.editor_command(&event.keystroke);
        let global = event.keystroke.modifiers.secondary() || event.keystroke.modifiers.alt;
        let action = {
            let mut footnotes = self.knowledge.footnotes.borrow_mut();
            let Some(row) = footnotes.edited() else { return false };
            match command {
                Some(CommandId::Edit(command)) if row.state.run(command, 0, true) => EditorKeyAction::TextChanged,
                Some(CommandId::Edit(_)) => EditorKeyAction::CursorMoved,
                Some(_) => return false,
                None => handle_editor_key_down(&mut row.state, event, cx, 0, false, true),
            }
        };
        match action {
            EditorKeyAction::TextChanged => self.write_footnote(cx),
            EditorKeyAction::Ignored => return !global,
            _ => {}
        }
        self.reset_caret_blink(cx);
        cx.notify();
        true
    }

    /// Takes what was edited to the note.
    fn write_footnote(&mut self, cx: &mut Context<Self>) {
        let indent = self.note_indent();
        let (tab, body, text) = {
            let mut footnotes = self.knowledge.footnotes.borrow_mut();
            let Some((tab, _)) = footnotes.seen else { return };
            let (Some(row), Some(open)) = (footnotes.edited(), self.layout.find_tab_by_id(tab)) else { return };
            row.state.ensure_syntax_up_to_date();
            let (body, mut text) = (row.note.body.clone(), row.note.written(&row.state.doc.text(), indent));
            // `[^1]:` needs a space before what is written.
            if open.editor.doc.text()[..body.start].ends_with(':') {
                row.note.body.start += 1;
                text.insert(0, ' ');
            }
            (tab, body, text)
        };
        let Some(tab) = self.layout.find_tab_by_id_mut(tab) else { return };
        tab.editor.doc.replace_bytes(body, &text);
        let id = tab.id;
        self.note_edited(id, cx);
        self.knowledge.suggestions = None;
    }

    pub(super) fn render_footnotes(&self, note: Option<&TabItem>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let mut footnotes = self.knowledge.footnotes.borrow_mut();
        if let Some(tab) = note {
            footnotes.update(tab, self.note_indent());
        }
        let Some(tab) = note.filter(|_| !footnotes.rows.is_empty()) else {
            return side_panels::empty_panel("No se encontraron notas al pie.", theme).into_any_element();
        };
        let mut small = theme.clone();
        small.typography.text_size = FOOTNOTE_SIZE;
        let path = tab.file_path.clone();
        let shell = cx.entity();
        let holder = shell.clone();
        let context = NoteContext {
            theme: &small,
            is_known: &|target| self.link_exists(path.as_deref(), target),
            embed: &|target| self.embed((&holder, tab.id), path.as_deref(), target),
            on_click: Rc::new({
                let path = path.clone();
                move |click, window, cx| {
                    if let EditorClick::Link(target) = click {
                        let place = LinkPlace::of(window.modifiers());
                        shell.update(cx, |shell, cx| shell.follow_to(path.as_deref(), &target, place, cx));
                    }
                }
            }),
        };
        let last = footnotes.rows.len() - 1;
        let rows = footnotes.rows.iter().enumerate().map(|(at, row)| {
            let editing = footnotes.editing.as_ref().filter(|editing| editing.id == row.note.id);
            let focused = editing.is_some_and(|editing| editing.focused);
            let id = row.note.id.clone();
            let contents = if focused {
                let view = EditorView {
                    focused: true,
                    caret_visible: self.caret_visible,
                    live: true,
                    first_line: 0,
                    menu: false,
                    top_fraction: px(0.),
                    line_numbers: false,
                    note: &context,
                };
                render_editor_lines(at, &row.state, &view, cx.listener(|shell, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    shell.press_footnote(event, cx);
                }))
            } else {
                let mut blocks = render_reading_content(&row.state, 0, &context);
                // The space under the last block.
                blocks.remove(blocks.len() - 2);
                div().w_full().children(blocks).into_any_element()
            };
            let go = id.clone();
            let (source, linked) = (path.clone(), path.clone());
            let hover = colors.background_modifier_hover;
            const TIP: [&str; 2] = ["footnote-open", "footnote-open-on"];
            let button = div()
                .id(("footnote-open", at))
                .p(px(4.))
                .rounded(theme.radius.s)
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .on_hover(cx.listener(move |shell, hovered: &bool, _, cx| {
                    shell.knowledge.footnote_hovered = hovered.then_some(at);
                    shell.set_hovered_tooltip(TIP[1], *hovered, cx);
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |shell, _, _, cx| {
                    shell.edit_footnote(&go, false, cx);
                    shell.follow_link(source.as_deref(), &LinkTarget::Note(format!("#[^{go}]")), cx);
                }))
                .child(obsidian_icon(ObsidianIcon::MaximizeTwo, px(16.), colors.text_muted));
            let tip = TIP[usize::from(self.knowledge.footnote_hovered == Some(at))];
            let button = self.with_tooltip(tip, "Abrir enlace", TooltipPlacement::BottomEdge, theme, button);
            div()
                .w_full()
                .when(at < last, |el| el.border_b_1().border_color(if editing.is_some() { gpui::transparent_black() } else { colors.background_modifier_border }))
                .child(
                    div()
                        .id(("footnote", at))
                        .relative()
                        .flex()
                        .gap(px(4.))
                        .p(px(6.))
                        .rounded(theme.radius.s)
                        .when(editing.is_some(), |el| el.bg(hover).child(ring(px(2.), theme.radius.s, colors.background_modifier_border_focus)))
                        .child(
                            tabular(div())
                                .flex_none()
                                .text_size(FOOTNOTE_SIZE)
                                .line_height(px(19.6875))
                                .text_color(if row.note.used { colors.text_muted } else { colors.text_faint })
                                .child(format!("{}.", at + 1)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                // GPUI rounds these up where the original rounds them down.
                                .ml(px(-0.6))
                                .mt(px(-0.6))
                                .mb(px(0.6))
                                .pr(px(11.4))
                                .cursor(CursorStyle::IBeam)
                                .font_family(theme.typography.font_text.clone())
                                .on_mouse_move(cx.listener(move |shell, event: &MouseMoveEvent, _, cx| {
                                    let under = shell.knowledge.footnotes.borrow().rows.get(at).map(|row| (row.state.link_under(event.position), row.state.link_tip(event.position)));
                                    if let Some(under) = under {
                                        shell.footnote_link_hovered(under, focused, linked.clone(), event, cx);
                                    }
                                }))
                                .child(contents),
                        )
                        .child(div().absolute().top(px(10.)).right(px(10.)).child(button))
                        .when(!focused, |el| {
                            el.on_mouse_down(MouseButton::Left, cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                                window.focus(&shell.focus_handle);
                                shell.edit_footnote(&id, true, cx);
                                // The caret goes where it was pressed once the text can be found.
                                let (event, entity) = (event.clone(), cx.entity());
                                window.on_next_frame(move |window, _| {
                                    window.on_next_frame(move |_, cx| {
                                        entity.update(cx, |shell, cx| {
                                            shell.press_footnote(&event, cx);
                                            shell.drop_footnote(event.position, event.modifiers, cx);
                                        });
                                    });
                                });
                            }))
                        })
                        .when(editing.is_some(), |el| el.on_mouse_down_out(cx.listener(|shell, _, _, cx| shell.leave_footnote(cx)))),
                )
        });
        div().w_full().children(rows).into_any_element()
    }
}
