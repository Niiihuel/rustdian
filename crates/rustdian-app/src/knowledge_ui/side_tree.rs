//! What the trees of the sidebar share: several rows at once and the keyboard (Fase 4 spec, §6.1).

use gpui::{DragMoveEvent, Modifiers};
use rustdian_core::bookmarks::Bookmark;

use super::*;
use crate::file_drag::FileDrag;
use crate::shell::explorer_pick::next_row;

#[derive(Debug, Clone, Default)]
pub(in crate::shell) struct TreePicks {
    /// In the order they were picked.
    pub(super) rows: Vec<String>,
    pub(super) focus: Option<String>,
    /// The last row pressed: where a range starts.
    pub(super) anchor: Option<String>,
}

/// A row on screen.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TreeRow {
    pub(super) id: String,
    pub(super) depth: usize,
    /// What `toggled` calls it, if it can be folded.
    pub(super) fold: Option<String>,
}

/// The row that takes the focus once some are gone, with what they hold: the one above them, or else the one below.
fn row_after(rows: &[TreeRow], focus: Option<usize>, gone: &[String]) -> Option<String> {
    let mut under = None;
    let stays: Vec<bool> = rows
        .iter()
        .map(|row| {
            let inside = under.is_some_and(|depth| row.depth > depth);
            if !inside {
                under = gone.contains(&row.id).then_some(row.depth);
            }
            !inside && under.is_none()
        })
        .collect();
    let above = focus.and_then(|at| (0..=at).rev().find(|at| stays[*at]));
    let first = rows.iter().position(|row| gone.first() == Some(&row.id));
    above.or_else(|| (first?..rows.len()).find(|at| stays[*at])).map(|at| rows[at].id.clone())
}

impl AppShell {
    pub(super) fn picks(&self, panel: Panel) -> TreePicks {
        self.knowledge.trees.get(&panel).cloned().unwrap_or_default()
    }

    pub(super) fn picks_mut(&mut self, panel: Panel) -> &mut TreePicks {
        self.knowledge.trees.entry(panel).or_default()
    }

    /// Whether a row is picked, and whether it has the focus.
    pub(super) fn tree_look(&self, panel: Panel, id: &str) -> (bool, bool) {
        let Some(picks) = self.knowledge.trees.get(&panel) else { return (false, false) };
        let focused = picks.focus.as_deref() == Some(id) && self.tree_with_keys() == Some(panel) && self.popup_menu.is_none();
        (picks.rows.iter().any(|row| row == id), focused)
    }

    fn tree_rows(&self, panel: Panel) -> Vec<TreeRow> {
        match panel {
            Panel::Bookmarks => self.bookmark_tree_rows(),
            Panel::AllProperties => self.vault_properties().into_iter().map(|(id, ..)| TreeRow { id, ..TreeRow::default() }).collect(),
            Panel::Outline | Panel::Tags => self.node_rows(panel),
            _ => Vec::new(),
        }
    }

    // --- The keyboard

    pub(in crate::shell) fn tree_with_keys(&self) -> Option<Panel> {
        let (panel, shown) = self.knowledge.tree_keys.as_ref()?;
        let typing = self.bookmarks.renaming() || self.knowledge.property_rename.is_some();
        (!typing && self.list_has_keys(*panel, shown)).then_some(*panel)
    }

    pub(in crate::shell) fn tree_takes_keys(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.leave_other_fields(cx);
        self.tree_keeps_keys(panel);
        cx.notify();
    }

    /// What is open changed without leaving the panel.
    pub(super) fn tree_keeps_keys(&mut self, panel: Panel) {
        self.explorer.picks.keys = None;
        self.knowledge.tree_keys = Some((panel, self.shown()));
    }

    pub(in crate::shell) fn note_takes_keys(&mut self) {
        self.explorer.picks.keys = None;
        self.knowledge.tree_keys = None;
    }

    pub(super) fn tree_scroll(&self, panel: Panel, cx: &mut App) -> gpui::ScrollHandle {
        match panel {
            Panel::Outline => self.knowledge.outline_scroll.clone(),
            Panel::Bookmarks => scroll_handle("bookmarks", cx),
            _ => scroll_handle(("side-pane", panel as usize), cx),
        }
    }

    /// A press gives the keyboard to the panel under it, or takes it away.
    pub(in crate::shell) fn tree_pressed(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let under = [Panel::Bookmarks, Panel::FileProperties, Panel::Footnotes].iter().chain(Panel::RIGHT).copied().find(|panel| self.layout.shows(*panel) && self.tree_scroll(*panel, cx).bounds().contains(&at));
        match under {
            Some(panel) => self.tree_keeps_keys(panel),
            None => self.knowledge.tree_keys = None,
        }
    }

    pub(super) fn tree_empty_pressed(&mut self, panel: Panel, cx: &mut Context<Self>) {
        let picks = self.picks_mut(panel);
        (picks.rows, picks.focus) = (Vec::new(), None);
        self.tree_takes_keys(panel, cx);
    }

    fn tree_focus(&mut self, panel: Panel, id: String, cx: &mut Context<Self>) {
        if let Some(row) = self.tree_rows(panel).iter().position(|row| row.id == id) {
            let list = self.tree_scroll(panel, cx);
            let top = px(if panel == Panel::Tags { 12. } else { 4. } + 26.9 * row as f32);
            let (view, scrolled) = (list.bounds().size.height, -list.offset().y);
            if view > px(0.) {
                let next = if top < scrolled { top } else { scrolled.max(top + px(26.9) - view) };
                list.set_offset(point(px(0.), -next));
            }
        }
        self.picks_mut(panel).focus = Some(id);
        cx.notify();
    }

    pub(in crate::shell) fn handle_tree_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(panel) = self.tree_with_keys() else { return false };
        let mods = event.keystroke.modifiers;
        let (ctrl, shift) = (mods.secondary(), mods.shift);
        let rows = self.tree_rows(panel);
        let focus = self.picks(panel).focus;
        let at = rows.iter().position(|row| Some(&row.id) == focus.as_ref());
        let (picks, changes) = (matches!(panel, Panel::Bookmarks), matches!(panel, Panel::Bookmarks | Panel::AllProperties));
        match (event.keystroke.key.as_str(), at) {
            _ if mods.alt => return false,
            (key @ ("up" | "down"), _) if !(ctrl && shift) => self.tree_step(panel, &rows, key == "down", ctrl, shift, cx),
            ("left", Some(at)) if !shift => self.tree_close_at(panel, &rows, at, cx),
            ("right", Some(at)) if !shift => match &rows[at].fold {
                Some(fold) if !self.is_open(fold, true) => self.toggle_fold(fold.clone(), cx),
                Some(_) if rows.get(at + 1).is_some_and(|next| next.depth > rows[at].depth) => self.tree_focus(panel, rows[at + 1].id.clone(), cx),
                _ => {}
            },
            ("enter", Some(at)) if !shift => self.open_focused_row(panel, &rows[at], mods, cx),
            ("space", Some(at)) if !shift && !ctrl => self.open_focused_row(panel, &rows[at], mods, cx),
            ("escape", _) => {
                self.picks_mut(panel).rows.clear();
                cx.notify();
            }
            ("f2", Some(at)) if picks && !shift && !ctrl => self.rename_bookmark_row(&rows[at].id, cx),
            ("delete", _) if changes && !shift && !ctrl => self.tree_delete(panel, &rows, at, cx),
            ("c", _) if picks && ctrl && !shift => self.copy_bookmarks(false, cx),
            ("x", _) if picks && ctrl && !shift => self.copy_bookmarks(true, cx),
            ("v", _) if picks && ctrl && !shift => self.paste_bookmarks(cx),
            _ => return self.list_swallows(&event.keystroke),
        }
        true
    }

    fn tree_step(&mut self, panel: Panel, rows: &[TreeRow], down: bool, opens: bool, picks: bool, cx: &mut Context<Self>) {
        let state = self.picks(panel);
        let at = |id: &String| rows.iter().position(|row| row.id == *id);
        let from = [state.focus.as_ref(), state.anchor.as_ref(), state.rows.last()].into_iter().flatten().find_map(at);
        let Some(next) = next_row(from, rows.len(), down) else { return };
        if picks {
            for at in from.into_iter().chain([next]) {
                self.pick_row(panel, &rows[at].id);
            }
        }
        self.tree_focus(panel, rows[next].id.clone(), cx);
        if opens && rows[next].fold.is_none() {
            self.open_focused_row(panel, &rows[next], Modifiers::default(), cx);
        }
    }

    fn tree_close_at(&mut self, panel: Panel, rows: &[TreeRow], at: usize, cx: &mut Context<Self>) {
        let above = rows[..at].iter().rfind(|row| row.depth < rows[at].depth);
        match &rows[at].fold {
            Some(fold) if self.is_open(fold, true) => self.toggle_fold(fold.clone(), cx),
            fold => match above {
                Some(above) => {
                    if let (None, Some(fold)) = (fold, &above.fold) {
                        self.toggle_fold(fold.clone(), cx);
                    }
                    self.tree_focus(panel, above.id.clone(), cx);
                }
                None if fold.is_none() => {
                    self.knowledge.toggled.extend(rows.iter().filter_map(|row| row.fold.clone()));
                    cx.notify();
                }
                None => {}
            },
        }
    }

    // --- The rows

    pub(super) fn pick_row(&mut self, panel: Panel, id: &str) {
        let picks = self.picks_mut(panel);
        if !picks.rows.iter().any(|row| row == id) {
            picks.rows.push(id.to_owned());
        }
    }

    /// Picks rows as the keys held say. Answers whether the press ends there. `active` is what is open already.
    pub(super) fn tree_row_pressed(&mut self, panel: Panel, id: &str, active: bool, mods: Modifiers, cx: &mut Context<Self>) -> bool {
        let ctrl = mods.secondary();
        if !ctrl && mods.alt && !mods.shift {
            let picks = self.picks_mut(panel);
            if picks.rows.iter().any(|row| row == id) {
                picks.rows.retain(|row| row != id);
            } else {
                picks.rows.push(id.to_owned());
                (picks.focus, picks.anchor) = (Some(id.to_owned()), Some(id.to_owned()));
            }
        } else if !ctrl && mods.shift {
            let rows = self.tree_rows(panel);
            let at = |id: &str| rows.iter().position(|row| row.id == id);
            let from = self.picks(panel).anchor.as_deref().and_then(at);
            if let Some(to) = at(id) {
                let from = from.unwrap_or(to);
                rows[from.min(to)..=from.max(to)].iter().for_each(|row| self.pick_row(panel, &row.id));
            }
        } else if !ctrl && active {
            self.picks_mut(panel).focus = Some(id.to_owned());
        } else {
            *self.picks_mut(panel) = TreePicks { anchor: Some(id.to_owned()), ..TreePicks::default() };
            self.tree_takes_keys(panel, cx);
            return false;
        }
        self.tree_takes_keys(panel, cx);
        true
    }

    /// Enter on the row with the focus.
    /// The arrows go on from this row, also once it loses the focus.
    fn open_focused_row(&mut self, panel: Panel, row: &TreeRow, mods: Modifiers, cx: &mut Context<Self>) {
        self.picks_mut(panel).anchor = Some(row.id.clone());
        self.open_tree_row(panel, row, mods, cx);
    }

    fn open_tree_row(&mut self, panel: Panel, row: &TreeRow, mods: Modifiers, cx: &mut Context<Self>) {
        match panel {
            Panel::Bookmarks => self.open_bookmark_row(&row.id, mods, cx),
            Panel::Outline => {
                if let Some(line) = row.id.rsplit_once('#').and_then(|(_, line)| line.parse().ok()) {
                    self.jump_to_outline_line(line, cx);
                }
            }
            Panel::Tags => self.search_tag(&row.id, mods.secondary(), cx),
            _ => self.search_term(format!("[\"{}\"]", row.id), mods.secondary(), cx),
        }
    }

    pub(super) fn search_tag(&mut self, id: &str, add: bool, cx: &mut Context<Self>) {
        let tag = id.trim_start_matches("tag:").split('#').next().unwrap_or_default();
        // The rows ignore case, but the search is written like the tag.
        let index = self.knowledge.index.clone();
        let depth = tag.split('/').count();
        let spelled = index.tag_counts().into_keys().map(|name| name.split('/').take(depth).collect::<Vec<_>>().join("/")).find(|name| name.to_lowercase() == tag);
        self.search_term(format!("tag:#{}", spelled.as_deref().unwrap_or(tag)), add, cx);
    }

    /// Looks for something or, when `add`, puts it in the search there is or takes it out.
    pub(super) fn search_term(&mut self, term: String, add: bool, cx: &mut Context<Self>) {
        let now = self.global_search.field.text().to_owned();
        let query = match add && !now.is_empty() {
            false => term,
            true if now.contains(&term) => now.replacen(&term, "", 1).trim().to_owned(),
            true => format!("{} {term}", now.trim()),
        };
        self.open_global_search(cx);
        self.set_global_search_query(query, cx);
    }

    fn tree_delete(&mut self, panel: Panel, rows: &[TreeRow], focus: Option<usize>, cx: &mut Context<Self>) {
        let picks = self.picks(panel);
        let gone = if picks.rows.is_empty() { picks.focus.into_iter().collect() } else { picks.rows };
        if gone.is_empty() {
            return;
        }
        match panel {
            Panel::Bookmarks => self.remove_bookmarks(&gone, cx),
            _ => gone.iter().for_each(|name| self.delete_vault_property(name, cx)),
        }
        let picks = self.picks_mut(panel);
        (picks.rows, picks.focus) = (Vec::new(), None);
        if let Some(next) = row_after(rows, focus, &gone) {
            self.tree_focus(panel, next, cx);
        }
        self.tree_keeps_keys(panel);
    }
}

/// Where something dragged over a tree would go.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::shell) struct Spot {
    /// None is over the first row, or under the last one when `after`.
    pub(super) row: Option<usize>,
    pub(super) after: bool,
    /// The row that is lit up instead of showing the line.
    pub(super) over: Option<String>,
    /// Where the line goes, from the first row.
    pub(super) line: Option<(f32, f32)>,
}

/// What is dragged when it is not just files.
#[derive(Debug, Clone, Default)]
pub(in crate::shell) struct Carried {
    pub(super) items: Vec<Bookmark>,
    /// The rows it left, if they are bookmarks.
    pub(super) rows: Vec<String>,
    /// The row and the line of a heading of the outline.
    pub(super) heading: Option<(String, usize)>,
}

impl Carried {
    /// The bookmarks of files that are still there.
    pub(super) fn files(&self, root: Option<&Path>) -> impl Iterator<Item = (PathBuf, &Bookmark)> {
        let items = self.items.iter().filter(|item| item.kind == "file");
        items.filter_map(move |item| Some((root?.join(item.path.as_deref()?), item))).filter(|(path, _)| path.is_file())
    }

    /// What a tab can show.
    pub(in crate::shell) fn into_tabs(self) -> Vec<Bookmark> {
        let items = if self.heading.is_some() { Vec::new() } else { self.items };
        items.into_iter().filter(Bookmark::fits_a_tab).collect()
    }

    pub(in crate::shell) fn tabs(&self) -> usize {
        if self.heading.is_some() { 0 } else { self.items.iter().filter(|item| item.fits_a_tab()).count() }
    }
}

const STEP: f32 = 26.9;
const TALL: f32 = 24.9;

fn sibling(rows: &[TreeRow], at: usize, down: bool) -> Option<usize> {
    let near = |other: &usize| rows[*other].depth <= rows[at].depth;
    let found = if down { (at + 1..rows.len()).find(near) } else { (0..at).rev().find(near) };
    found.filter(|other| rows[*other].depth == rows[at].depth)
}

/// `y` counts from the first row. The rows picked, with what they hold, are not places to drop.
/// `nests`: any row can hold others, as headings do.
fn drop_spot(rows: &[TreeRow], picked: &[String], open: &dyn Fn(&str) -> bool, nests: bool, y: f32) -> Option<Spot> {
    let bottom = rows.len() as f32 * STEP - 2.;
    if y < 0. || rows.is_empty() {
        return Some(Spot { row: None, after: false, over: None, line: Some((0., -3.)) });
    }
    if y > bottom {
        return Some(Spot { row: None, after: true, over: None, line: Some((0., bottom - 1.)) });
    }
    let mut under = None;
    let places = (0..rows.len()).filter(|at| {
        let row = &rows[*at];
        if under.is_some_and(|depth| row.depth > depth) {
            return false;
        }
        under = picked.contains(&row.id).then_some(row.depth);
        under.is_none()
    });
    let at = places.take_while(|at| *at as f32 * STEP <= y).last()?;
    let (row, top) = (&rows[at], at as f32 * STEP);
    let from_middle = y - top - TALL / 2.;
    let over = row.fold.is_some() && from_middle.abs() < TALL / 2. * 0.9;
    let after = over || from_middle > 0.;
    // Next to the only row being dragged nothing would change.
    let same = matches!(picked, [only] if sibling(rows, at, after).is_some_and(|near| rows[near].id == *only));
    let depth = row.depth + usize::from(after && row.fold.as_deref().map_or(nests, open));
    let left = if depth == 0 { 0. } else { 7. + 17. * depth as f32 };
    let line = (!over && !same).then_some((left, if after { top + TALL - 1. } else { top - 3. }));
    Some(Spot { row: Some(at), after, over: over.then(|| row.id.clone()), line })
}

/// Moves the part of a note under a heading, with the headings inside it. `headings` are their levels and where they start.
fn move_section(text: &str, headings: &[(u8, usize)], from: usize, to: usize, after: bool) -> Option<String> {
    // As in the original, what is moved and what is before it end in an empty line.
    let closed = |part: &str| match part {
        part if part.ends_with("\n\n") => part.to_owned(),
        part if part.ends_with('\n') => format!("{part}\n"),
        part => format!("{part}\n\n"),
    };
    let to = to + usize::from(after);
    let (level, start) = *headings.get(from)?;
    let end = headings[from + 1..].iter().find(|(other, _)| *other <= level).map_or(text.len(), |(_, at)| *at);
    let goal = headings.get(to).map_or(text.len(), |(_, at)| *at);
    if (start..=end).contains(&goal) {
        return None;
    }
    let part = closed(&text[start..end]);
    Some(if goal < start {
        format!("{}{part}{}{}", closed(&text[..goal]), &text[goal..start], &text[end..])
    } else {
        format!("{}{}{part}{}", &text[..start], closed(&text[end..goal]), &text[goal..])
    })
}

impl AppShell {
    /// Something dragged over a panel with a tree, which starts `y` below its top.
    pub(super) fn dragged_over_tree(&mut self, panel: Panel, event: &DragMoveEvent<FileDrag>, cx: &mut Context<Self>) {
        let at = event.event.position;
        let list = self.tree_scroll(panel, cx);
        let y = f32::from(at.y - list.bounds().top() - list.offset().y) - 4.;
        let heading = self.knowledge.carried.as_ref().is_some_and(|carried| carried.heading.is_some());
        let taken = event.bounds.contains(&at) && (panel == Panel::Bookmarks || heading);
        let rows = self.tree_rows(panel);
        let spot = if taken { drop_spot(&rows, &self.picks(panel).rows, &|fold| self.is_open(fold, true), panel == Panel::Outline, y) } else { None };
        let drop = spot.map(|spot| (panel, spot));
        if drop == self.knowledge.tree_drop || drop.is_none() && self.knowledge.tree_drop.as_ref().is_some_and(|(other, _)| *other != panel) {
            return;
        }
        let over = drop.as_ref().and_then(|(_, spot)| spot.over.clone());
        self.knowledge.tree_drop = drop;
        cx.notify();
        let Some(over) = over else { return };
        // A closed one opens even if the pointer leaves, unless it goes over another one.
        let same = self.knowledge.tree_opening.replace(over.clone()).as_ref() == Some(&over);
        let fold = rows.into_iter().find(|row| row.id == over).and_then(|row| row.fold).filter(|fold| !self.is_open(fold, true));
        let Some(fold) = fold.filter(|_| !same) else { return };
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(crate::file_drag::OPENS_AFTER).await;
            let _ = shell.update(cx, |shell, cx| {
                if cx.has_active_drag() && shell.knowledge.tree_opening.as_ref() == Some(&over) && !shell.is_open(&fold, true) {
                    shell.toggle_fold(fold, cx);
                }
            });
        })
        .detach();
    }

    /// The line that shows where it goes, over the rows.
    pub(super) fn tree_drop_line(&self, panel: Panel, theme: &AppTheme, cx: &App) -> Option<gpui::Div> {
        let (_, spot) = self.knowledge.tree_drop.as_ref().filter(|(over, _)| *over == panel && cx.has_active_drag())?;
        let (left, top) = spot.line?;
        Some(div().absolute().left(px(left)).right(px(-12.)).top(px(top)).h(px(4.)).bg(theme.colors.interactive_accent))
    }

    /// Whether a row is being dragged, and whether what is dragged is over it.
    pub(super) fn tree_dragged(&self, panel: Panel, id: &str, cx: &App) -> (bool, bool) {
        if !cx.has_active_drag() {
            return (false, false);
        }
        let carried = self.knowledge.carried.as_ref().is_some_and(|carried| match panel {
            Panel::Bookmarks => carried.rows.iter().any(|row| row == id),
            _ => carried.heading.as_ref().is_some_and(|(row, _)| row == id),
        });
        let over = self.knowledge.tree_drop.as_ref().is_some_and(|(at, spot)| *at == panel && spot.over.as_deref() == Some(id));
        (carried, over)
    }

    pub(super) fn drop_on_tree(&mut self, panel: Panel, cx: &mut Context<Self>) {
        self.knowledge.tree_opening = None;
        let (paths, carried) = (std::mem::take(&mut self.explorer.dragged), self.knowledge.carried.take());
        let Some((_, spot)) = self.knowledge.tree_drop.take().filter(|(over, _)| *over == panel) else { return };
        match (panel, carried) {
            (Panel::Bookmarks, Some(carried)) => self.drop_on_bookmarks(spot, carried.items, carried.rows, cx),
            (Panel::Bookmarks, None) => self.drop_on_bookmarks(spot, self.file_bookmarks(&paths), Vec::new(), cx),
            (_, Some(Carried { heading: Some((_, line)), .. })) => self.drop_heading(line, spot, cx),
            _ => {}
        }
    }

    fn drop_heading(&mut self, line: usize, spot: Spot, cx: &mut Context<Self>) {
        let rows = self.tree_rows(Panel::Outline);
        let goal = spot.row.and_then(|row| rows.get(row)?.id.rsplit_once('#')?.1.parse::<usize>().ok());
        // As in the original, under the last row there is a line but nothing moves.
        let (Some(goal), Some(id)) = (goal, self.outline_note()) else { return };
        let Some(tab) = self.layout.find_tab_by_id_mut(id) else { return };
        let headings = &tab.editor.syntax.headings;
        let index = |line: usize| headings.iter().position(|heading| heading.line == line);
        let (Some(from), Some(to)) = (index(line), index(goal)) else { return };
        let text = tab.editor.doc.text();
        let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
        let headings: Vec<_> = headings.iter().filter_map(|heading| Some((heading.level, *starts.get(heading.line)?))).collect();
        if let Some(text) = move_section(&text, &headings, from, to, spot.after) {
            tab.editor.doc.adopt_text(&text);
            self.note_edited(id, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_goes_between_rows_or_inside_open_groups() {
        let rows: Vec<_> = [("a", 0, false), ("g", 0, true), ("g1", 1, false), ("c", 0, false), ("h", 0, true), ("d", 0, false)]
            .map(|(id, depth, group)| TreeRow { id: id.into(), depth, fold: group.then(|| id.to_owned()) })
            .into();
        let spot = |picked: &str, y| drop_spot(&rows, &[picked.to_owned()], &|fold| fold == "g", false, y).unwrap();
        let place = |spot: &Spot| (spot.row, spot.after, spot.over.is_some(), spot.line.map(|(left, _)| left));
        // Measured in the original, by the half of the row under the pointer.
        assert_eq!(place(&spot("d", 2.)), (Some(0), false, false, Some(0.)));
        assert_eq!(place(&spot("a", 27.)), (Some(1), false, false, None));
        assert_eq!(place(&spot("a", 40.)), (Some(1), true, true, None));
        assert_eq!(place(&spot("a", 51.5)), (Some(1), true, false, Some(24.)));
        assert_eq!(place(&spot("a", 74.)), (Some(2), true, false, Some(24.)));
        assert_eq!(place(&spot("g", 74.)), (Some(0), true, false, None));
        assert_eq!(place(&spot("d", 120.)), (Some(4), true, true, None));
        assert_eq!(place(&spot("a", 400.)), (None, true, false, Some(0.)));
        let nested = drop_spot(&rows, &[], &|_| true, true, 74.).unwrap();
        assert_eq!(nested.line.map(|(left, _)| left), Some(41.));
    }

    #[test]
    fn a_heading_moves_with_what_is_under_it() {
        let text = "# A\na\n## B\nb\n# C\nc";
        let headings = [(1, 0), (2, 6), (1, 13)];
        assert_eq!(move_section(text, &headings, 0, 2, true).as_deref(), Some("# C\nc\n\n# A\na\n## B\nb\n\n"));
        assert_eq!(move_section(text, &headings, 2, 1, false).as_deref(), Some("# A\na\n\n# C\nc\n\n## B\nb\n"));
        assert_eq!(move_section(text, &headings, 0, 1, true), None);
    }

    #[test]
    fn the_focus_goes_above_what_is_gone_or_else_below() {
        let rows: Vec<_> = [("a", 0), ("g", 0), ("g1", 1), ("g2", 1), ("z", 0)]
            .map(|(id, depth)| TreeRow { id: id.into(), depth, fold: None })
            .into();
        let after = |focus, gone: &[&str]| row_after(&rows, focus, &gone.iter().map(|id| id.to_string()).collect::<Vec<_>>());
        assert_eq!(after(Some(3), &["g2"]).as_deref(), Some("g1"));
        assert_eq!(after(Some(2), &["g"]).as_deref(), Some("a"));
        assert_eq!(after(Some(0), &["a", "g"]).as_deref(), Some("z"));
        assert_eq!(after(None, &["g"]).as_deref(), Some("z"));
        assert_eq!(after(Some(4), &["a", "g", "z"]), None);
    }
}
