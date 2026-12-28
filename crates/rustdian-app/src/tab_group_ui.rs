//! The tabs of a pane: what their headers do, their menu, and the stack (Fase 1 spec, §12.2).

use std::cell::{Cell, RefCell};

use rustdian_theme::{bars_beside, scroll_across};

use crate::workspace_state::TabItem;
use super::*;
use super::popup_menu::MenuItem;

/// `--tab-stacked-header-width` and `--tab-stacked-pane-width`.
const SPINE: f32 = 40.;
const LEAF: f32 = 700.;

#[derive(Default)]
pub(super) struct TabGroupUi {
    /// The view under the pointer in a stack, and the one being made: the tips of the others stay hidden.
    leaf_over: Option<usize>,
    leaf_drawn: Cell<Option<usize>>,
    /// The tab each stack was last scrolled to.
    in_view: Rc<RefCell<HashMap<usize, usize>>>,
}

impl TabGroupUi {
    pub(super) fn tips_here(&self) -> bool {
        self.leaf_drawn.get().is_none_or(|leaf| self.leaf_over == Some(leaf))
    }
}

/// How wide each view of a stack is.
fn leaf_width(pane: f32, tabs: usize) -> f32 {
    LEAF.min((pane - SPINE * tabs as f32).max(300.))
}

/// Where the header and the view of a tab start, scrolled by `by`. The headers wait at both sides.
fn places(at: usize, tabs: usize, pane: f32, by: f32) -> (f32, f32) {
    let start = at as f32 * (SPINE + leaf_width(pane, tabs)) - by;
    let (first, last) = (at as f32 * SPINE, pane - (tabs - at) as f32 * SPINE);
    (start.min(last).max(first), (start + SPINE).max(first + SPINE))
}

/// How far to scroll so that a view is whole, from `by`.
fn into_view(at: usize, tabs: usize, pane: f32, by: f32) -> Option<f32> {
    let wide = leaf_width(pane, tabs);
    let most = at as f32 * wide;
    let least = (at + 1) as f32 * (SPINE + wide) - pane + (tabs - at - 1) as f32 * SPINE;
    if by < least { Some(least) } else { (by > most).then_some(most) }
}

impl AppShell {
    /// The menu of the arrow at the end of the tabs.
    pub(super) fn show_tab_list(&mut self, group_id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(group) = self.layout.find_group(group_id) else { return };
        let stack = if group.stacked { "Desapilar pestañas" } else { "Apilar pestañas" };
        let mut items = vec![Some(MenuItem::new(stack, Some(ObsidianIcon::Layers), move |shell, _, _| {
            shell.layout.toggle_tab_stack(group_id);
            shell.layout.focus_group(group_id);
        }))];
        let count = self.bookmarkable_tabs(group, cx);
        if count > 0 {
            let label = format!("Marcar {count} pestaña{}...", if count == 1 { "" } else { "s" });
            items.push(Some(MenuItem::new(label, Some(ObsidianIcon::Bookmark), move |shell, _, cx| shell.bookmark_tabs(Some(group_id), cx))));
        }
        items.push(None);
        items.push(Some(MenuItem::new("Cerrar todas las pestañas", Some(ObsidianIcon::X), move |shell, _, cx| shell.close_all_in(group_id, cx))));
        items.push(None);
        items.extend(group.tabs.iter().enumerate().map(|(at, tab)| {
            let select = move |shell: &mut AppShell, _: &mut Window, _: &mut Context<AppShell>| shell.layout.select_tab(group_id, at);
            Some(MenuItem::new(tab.title.clone(), Some(tab.icon), select).checked(at == group.active_tab))
        }));
        self.show_menu(position, items, cx);
    }

    pub(super) fn close_all_in(&mut self, group_id: usize, cx: &mut Context<Self>) {
        let Some(group) = self.layout.find_group(group_id) else { return };
        let ids: Vec<_> = group.tabs.iter().filter(|tab| !tab.pinned).map(|tab| tab.id).collect();
        if ids.into_iter().all(|id| self.flush_tab_before_close(id)) {
            self.layout.close_unpinned_tabs(group_id);
            self.finish_name_edit(cx);
        }
        cx.notify();
    }

    /// The header of a tab, with what the pointer does to it.
    pub(super) fn tab_header(&self, group_id: usize, at: usize, tab: &TabItem, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let tab_id = tab.id;
        let headers = self.tab_drop.headers.clone();
        self.draggable_tab(div().id(("tab-header", tab_id)), tab, cx)
            .relative()
            .child(canvas(move |bounds, _, _| _ = headers.borrow_mut().insert(tab_id, bounds), |_, _, _, _| {}).absolute().inset_0())
            .children(tab.file_path.clone().map(|path| preview_spot(LinkFrom::Tabs, Goal::File(path, None), cx)))
            .cursor_pointer()
            .on_hover(cx.listener(move |shell, inside: &bool, _, cx| {
                if *inside {
                    shell.hovered_tab = Some(tab_id);
                } else if shell.hovered_tab == Some(tab_id) {
                    shell.hovered_tab = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.layout.select_tab(group_id, at);
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                shell.show_note_tab_menu(tab_id, event.position, cx);
            }))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                shell.close_tabs(vec![tab_id], cx);
            }))
    }

    /// Its link, its pin and its cross. `tips` is whether they say what they do.
    pub(super) fn tab_buttons(&self, tab: &TabItem, closes: bool, tips: bool, theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (tab_id, link) = (tab.id, tab.link);
        let button = |name: &'static str, back: Hsla| {
            div()
                .id((name, tab_id))
                .flex_shrink_0()
                .p(px(2.))
                .rounded(theme.radius.m)
                .hover(move |el| el.bg(back))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let status = |name, icon| button(name, theme.colors.background_modifier_active_hover).child(obsidian_icon(icon, theme.shell.icon_s, theme.colors.text_accent));
        let with_tip = |tips: bool, name, label, icon: gpui::Stateful<gpui::Div>| match tips {
            true => self.with_tooltip(name, label, TooltipPlacement::BottomNear, theme, icon).into_any_element(),
            false => icon.into_any_element(),
        };
        let mut buttons = Vec::new();
        if self.layout.is_linked(tab) {
            let over = self.hovered_tab == Some(tab_id) && self.knowledge.lit_link.is_some();
            let icon = status("tab-unlink", if over { ObsidianIcon::Unlink } else { ObsidianIcon::Link })
                .on_hover(cx.listener(move |shell, over: &bool, _, cx| {
                    shell.knowledge.lit_link = link.filter(|_| *over);
                    shell.set_hovered_tooltip("tab-unlink", *over, cx);
                    cx.notify();
                }))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    cx.stop_propagation();
                    shell.unlink_tab(tab_id, cx);
                }));
            buttons.push(with_tip(over && tips, "tab-unlink", "Desvincular pestaña", icon));
        }
        if tab.pinned {
            let icon = status("tab-unpin", ObsidianIcon::Pin)
                .on_hover(cx.listener(|shell, over: &bool, _, cx| {
                    shell.set_hovered_tooltip("tab-unpin", *over, cx);
                    cx.notify();
                }))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    cx.stop_propagation();
                    shell.layout.toggle_pin(tab_id);
                    cx.notify();
                }));
            buttons.push(with_tip(tips, "tab-unpin", "Desfijar", icon));
        } else if closes {
            let bright = theme.colors.text_normal;
            let icon = button("tab-close", theme.colors.background_modifier_hover)
                .group("tab-close")
                .on_hover(cx.listener(|shell, over: &bool, _, cx| {
                    shell.set_hovered_tooltip("tab-close", *over, cx);
                    cx.notify();
                }))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    cx.stop_propagation();
                    shell.close_tabs(vec![tab_id], cx);
                }))
                .child(obsidian_icon(ObsidianIcon::X, theme.shell.icon_s, theme.colors.text_muted).group_hover("tab-close", move |icon| icon.text_color(bright)));
            buttons.push(with_tip(tips, "tab-close", "Cerrar", icon));
        }
        buttons
    }

    /// What goes over a view while tabs are linked, from `top` down.
    pub(super) fn tab_overlays(&self, tab: Option<&TabItem>, top: Pixels, theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let lit = tab.filter(|tab| tab.link.is_some() && tab.link == self.knowledge.lit_link);
        let light = theme.colors.interactive_accent.opacity(0.25);
        let lit = lit.map(|_| div().absolute().top(top).bottom_0().left_0().right_0().bg(light).into_any_element());
        self.link_overlay(tab, top, theme, cx).into_iter().chain(lit).collect()
    }

    /// `.workspace-tabs.mod-stacked`: every view in a row that slides under the headers.
    pub(super) fn render_tab_stack(&self, group: &PaneGroup, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (id, tabs, active) = (group.id, group.tabs.len(), group.active_tab);
        let pane = self.tab_drop.widths.borrow().get(&id).map_or(LEAF, |width| f32::from(*width));
        let wide = leaf_width(pane, tabs);
        let row = tabs as f32 * (SPINE + wide);
        let handle = scroll_handle(("tab-stack", id), cx);
        let by = -f32::from(handle.offset().x);
        let mut parts = Vec::new();
        for (at, tab) in group.tabs.iter().enumerate() {
            let (header, leaf) = places(at, tabs, pane, by);
            parts.push(self.render_spine(id, at, tab, theme, cx).left(px(header)).into_any_element());
            let end = if at + 1 < tabs { places(at + 1, tabs, pane, by).0 } else { pane };
            // Only the part that the next one leaves free, so that the pointer does not reach the rest.
            let free = (leaf + wide).min(end) - leaf;
            if free <= 0. {
                continue;
            }
            let tab_id = tab.id;
            self.tab_ui.leaf_drawn.set(Some(tab_id));
            let view = self.render_view(id, Some(tab), theme, cx);
            self.tab_ui.leaf_drawn.set(None);
            let view = div().relative().flex().flex_col().w(px(wide)).h_full().children(view).children(self.tab_overlays(Some(tab), px(0.), theme, cx));
            let leaf = div()
                .id(("leaf", tab_id))
                .absolute()
                .top_0()
                .left(px(leaf))
                .w(px(free))
                .h_full()
                .overflow_hidden()
                .on_hover(cx.listener(move |shell, over: &bool, _, cx| {
                    if *over || shell.tab_ui.leaf_over == Some(tab_id) {
                        shell.tab_ui.leaf_over = over.then_some(tab_id);
                        cx.notify();
                    }
                }))
                // Before what is inside, which works on the tab in use.
                .capture_any_mouse_down(cx.listener(move |shell, _, _, cx| {
                    shell.layout.select_tab(id, at);
                    cx.notify();
                }))
                .child(view);
            parts.push(leaf.into_any_element());
        }
        let shown = group.tabs.get(active).map(|tab| tab.id);
        let (in_view, view, to) = (self.tab_ui.in_view.clone(), cx.entity_id(), handle.clone());
        let follow = canvas(
            move |bounds, window, _| {
                if shown.is_none_or(|shown| in_view.borrow_mut().insert(id, shown) == Some(shown)) {
                    return;
                }
                let by = -f32::from(to.offset().x);
                if let Some(place) = into_view(active, tabs, bounds.size.width.into(), by) {
                    scroll_across(&to, px(place), view, window);
                }
            },
            |_, _, _, _| {},
        );
        let [_, bar] = bars_beside(("tab-stack", id), &handle, theme);
        let mut row = div().id(("tab-stack", id)).absolute().inset_0().overflow_x_scroll().track_scroll(&handle).child(div().w(px(row)).h_full());
        // A touchpad moved down is for the notes.
        row.style().restrict_scroll_to_axis = Some(true);
        let gutter = if handle.max_offset().width >= px(1.) { 12. } else { 0. };
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .pb(px(gutter))
            .child(div().relative().size_full().child(div().absolute().inset_0().overflow_hidden().children(parts)).child(row).child(bar).child(follow.absolute().inset_0()))
            .into_any_element()
    }

    /// The header of a tab in a stack.
    fn render_spine(&self, group_id: usize, at: usize, tab: &TabItem, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let (hover, muted) = (colors.background_modifier_hover, colors.icon_color);
        let takes_file = cx.has_active_drag() && self.explorer.drop_place == Some(DropPlace::Tab(tab.id));
        let text = if takes_file { colors.text_accent } else { colors.text_normal };
        let shadow = gpui::BoxShadow { color: gpui::black().opacity(0.05), offset: point(px(-8.), px(0.)), blur_radius: px(8.), spread_radius: px(0.) };
        let icon = div().flex_none().p(px(4.)).rounded(theme.shell.clickable_icon_radius).hover(move |el| el.bg(hover)).child(obsidian_icon(tab.icon, px(14.), muted));
        self.tab_header(group_id, at, tab, cx)
            .group(ICON_GROUP)
            .absolute()
            .top_0()
            .w(px(SPINE))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.))
            .pt(px(8.))
            .pb(px(16.))
            .bg(colors.background_primary)
            .shadow(vec![shadow])
            .child(div().absolute().top_0().bottom_0().left(px(-1.)).w(px(1.)).bg(colors.divider_color))
            .children(self.tab_buttons(tab, true, false, theme, cx))
            .child(icon)
            .child(div().flex_1().min_h_0().w(px(16.)).py(px(4.)).overflow_hidden().child(rustdian_editor::sideways(tab.title.clone(), theme.typography.ui_small, text).size_full()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four tabs in 716 px, as Obsidian placed them on 2026-12-24.
    #[test]
    fn headers_wait_at_both_sides_of_a_stack() {
        let at = |by| [0, 1, 2, 3].map(|tab| places(tab, 4, 716., by));
        assert_eq!(leaf_width(716., 4), 556.);
        assert_eq!(at(500.), [(0., 40.), (96., 136.), (636., 732.), (676., 1328.)]);
        assert_eq!(at(596.)[..2], [(0., 40.), (40., 80.)]);
        assert_eq!(leaf_width(400., 4), 300.);
        assert_eq!(leaf_width(1800., 2), 700.);
    }

    #[test]
    fn a_view_out_of_sight_is_scrolled_to() {
        assert_eq!(into_view(3, 4, 716., 0.), Some(1668.));
        assert_eq!(into_view(2, 4, 716., 1668.), Some(1112.));
        assert_eq!(into_view(0, 4, 716., 1112.), Some(0.));
        assert_eq!(into_view(1, 4, 716., 556.), None);
    }
}
