//! Obsidian's menu, for any part of the workspace (measured in the Fase 5 spec, §11).

use super::*;
use gpui::anchored;
use std::rc::Rc;

type Run = Rc<dyn Fn(&mut AppShell, &mut Window, &mut Context<AppShell>)>;

#[derive(Clone)]
pub(super) struct MenuItem {
    pub(super) label: SharedString,
    icon: Option<ObsidianIcon>,
    /// The circle of a highlight color, drawn as the icon.
    swatch: Option<char>,
    checked: bool,
    danger: bool,
    disabled: bool,
    run: Run,
    submenu: Vec<Option<MenuItem>>,
    /// Only there with this part of the application.
    plugin: Option<&'static str>,
    /// Names what the menu is about; it does nothing.
    title: bool,
}

impl MenuItem {
    pub fn title(label: impl Into<SharedString>) -> Self {
        Self { title: true, disabled: true, ..Self::new(label, None, |_, _, _| {}) }
    }

    pub fn new(
        label: impl Into<SharedString>,
        icon: Option<ObsidianIcon>,
        run: impl Fn(&mut AppShell, &mut Window, &mut Context<AppShell>) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon,
            swatch: None,
            checked: false,
            danger: false,
            disabled: false,
            run: Rc::new(run),
            submenu: Vec::new(),
            plugin: None,
            title: false,
        }
    }

    pub fn checked(self, checked: bool) -> Self {
        Self { checked, ..self }
    }

    pub fn swatch(self, circle: char) -> Self {
        Self { swatch: Some(circle), ..self }
    }

    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }

    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    pub fn of(self, plugin: &'static str) -> Self {
        Self { plugin: Some(plugin), ..self }
    }

    pub fn submenu(self, submenu: Vec<Option<MenuItem>>) -> Self {
        Self { submenu, ..self }
    }
}

/// `None` among the items is a separator.
pub(super) struct PopupMenu {
    position: Point<Pixels>,
    items: Vec<Option<MenuItem>>,
    /// The item chosen with the keys, in the last open menu.
    selected: Option<usize>,
    /// The item whose submenu is open, in each menu.
    open: Vec<usize>,
    /// The submenu under the pointer, from 1. They hang outside the menu.
    beside: usize,
    /// The button that it hangs from, and the tab it is about.
    button: Option<(usize, Bounds<Pixels>)>,
    /// The button of a bar over it, which stays lit.
    opener: Option<(&'static str, Bounds<Pixels>)>,
}

impl AppShell {
    /// Without what belongs to a part that is off, nor the separators left alone.
    fn shown_items(&self, items: Vec<Option<MenuItem>>) -> Vec<Option<MenuItem>> {
        let mut shown: Vec<Option<MenuItem>> = Vec::with_capacity(items.len());
        for item in items {
            match item {
                Some(item) if item.plugin.is_some_and(|id| !self.plugin_on(id)) => {}
                Some(item) => {
                    let submenu = self.shown_items(item.submenu);
                    shown.push(Some(MenuItem { submenu, ..item }));
                }
                None if shown.last().is_some_and(Option::is_some) => shown.push(None),
                None => {}
            }
        }
        shown.pop_if(|last| last.is_none());
        shown
    }

    pub(super) fn show_menu(&mut self, position: Point<Pixels>, items: Vec<Option<MenuItem>>, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.hovered_tooltip = None;
        let items = self.shown_items(items);
        self.popup_menu = Some(PopupMenu { position, items, selected: None, open: Vec::new(), beside: 0, button: None, opener: None });
        cx.notify();
    }

    /// Under a button, with their right sides aligned. A second click on the button closes it.
    pub(super) fn show_menu_under(&mut self, tab: usize, button: Bounds<Pixels>, items: Vec<Option<MenuItem>>, cx: &mut Context<Self>) {
        if self.menu_hangs_from(tab) {
            self.popup_menu = None;
            return cx.notify();
        }
        self.show_menu(button.bottom_right(), items, cx);
        self.popup_menu.as_mut().expect("just opened").button = Some((tab, button));
    }

    /// Under a button of a bar, with their left sides aligned. A second click on the button closes it.
    pub(super) fn show_menu_below(&mut self, key: &'static str, button: Bounds<Pixels>, items: Vec<Option<MenuItem>>, cx: &mut Context<Self>) {
        if self.menu_opened_by(key) {
            self.popup_menu = None;
            return cx.notify();
        }
        // Under the button itself, not beside the pointer.
        self.show_menu(button.bottom_left() - point(px(2.), px(0.)), items, cx);
        self.popup_menu.as_mut().expect("just opened").opener = Some((key, button));
    }

    pub(super) fn menu_opened_by(&self, key: &str) -> bool {
        self.popup_menu.as_ref().and_then(|menu| menu.opener).is_some_and(|(opener, _)| opener == key)
    }

    pub(super) fn menu_hangs_from(&self, tab: usize) -> bool {
        self.popup_menu.as_ref().and_then(|menu| menu.button).is_some_and(|(owner, _)| owner == tab)
    }

    pub(super) fn handle_menu_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = &mut self.popup_menu else {
            return false;
        };
        let items = last_open(&menu.items, &menu.open);
        let usable = |items: &[Option<MenuItem>]| -> Vec<usize> {
            (0..items.len()).filter(|at| items[*at].as_ref().is_some_and(|item| !item.disabled)).collect()
        };
        let choices = usable(items);
        let nested = menu.selected.and_then(|at| items[at].as_ref()).filter(|item| !item.submenu.is_empty() && !item.disabled);
        let first = nested.and_then(|item| usable(&item.submenu).first().copied());
        let place = choices.iter().position(|at| Some(*at) == menu.selected);
        match event.keystroke.key.as_str() {
            "escape" => {
                self.popup_menu = None;
                // As in the original, Escape takes the keyboard to the note; choosing something does not.
                self.note_takes_keys();
                self.leave_property_row(cx);
                // On a board it also leaves nothing picked.
                if let Some((_, board)) = self.active_board() {
                    board.pick_none();
                }
            }
            "down" => menu.selected = choices.get(place.map_or(0, |at| (at + 1) % choices.len())).copied(),
            "up" => menu.selected = choices.get(place.map_or(choices.len() - 1, |at| (at + choices.len() - 1) % choices.len())).copied(),
            "right" | "enter" if first.is_some() => {
                menu.open.extend(menu.selected);
                menu.selected = first;
            }
            "left" => menu.selected = menu.open.pop().or(menu.selected),
            "enter" => {
                if let Some(item) = menu.selected.and_then(|at| items[at].clone()) {
                    self.popup_menu = None;
                    (item.run)(self, window, cx);
                }
            }
            _ => {}
        }
        cx.notify();
        true
    }

    pub(super) fn render_popup_menu(&self, theme: &AppTheme, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let menu = self.popup_menu.as_ref()?;
        // Like the original, a menu that does not fit opens towards the left of the click.
        let width = menu_width(&menu.items);
        let fits = menu.button.is_none() && menu.position.x + width < window.viewport_size().width;
        let height = menu_height(&menu.items);
        let above = menu.position.y + px(height) > window.viewport_size().height && menu.position.y > px(height);
        let x = match (menu.button, fits) {
            (Some(_), _) => 0.,
            (None, true) => 2.,
            (None, false) => -2.,
        };
        let corner = match (above, fits) {
            (false, true) => gpui::Corner::TopLeft,
            (false, false) => gpui::Corner::TopRight,
            (true, true) => gpui::Corner::BottomLeft,
            (true, false) => gpui::Corner::BottomRight,
        };
        // Room for the menu and a submenu beside it.
        let window_height = f32::from(window.viewport_size().height);
        let y = f32::from(menu.position.y) + 2.;
        let place = PanelPlace {
            depth: 0,
            top: if above { y - 4. - height } else { y.min(window_height - height).max(0.) },
            window_height,
            to_the_right: menu.position.x + width + side_width(&menu.items) < window.viewport_size().width,
        };
        let panel = menu_panel(&menu.items, menu, place, theme, cx)
            .on_mouse_down_out(cx.listener(|shell, event: &MouseDownEvent, _, cx| {
                let on_button = |menu: &PopupMenu| {
                    menu.button.map(|(_, button)| button).or(menu.opener.map(|(_, button)| button)).is_some_and(|button| button.contains(&event.position))
                };
                if shell.popup_menu.as_ref().is_some_and(|menu| menu.beside == 0 && !on_button(menu)) {
                    shell.popup_menu = None;
                    shell.explorer_pressed_outside(event.position, cx);
                    cx.notify();
                }
            }));
        Some(
            deferred(
                anchored()
                    .anchor(corner)
                    .position(menu.position + point(px(x), px(2.)))
                    .snap_to_window()
                    .child(panel),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}

/// Close enough to know where a menu fits before it is laid out.
fn menu_width(items: &[Option<MenuItem>]) -> Pixels {
    let longest = items.iter().flatten().map(|item| item.label.chars().count()).max().unwrap_or(0);
    px(70. + 6.6 * longest as f32)
}

/// The widest that submenus can get beside a menu.
fn side_width(items: &[Option<MenuItem>]) -> Pixels {
    let nested = items.iter().flatten().filter(|item| !item.submenu.is_empty());
    nested.map(|item| menu_width(&item.submenu) + side_width(&item.submenu)).fold(px(0.), Pixels::max)
}

fn menu_height(items: &[Option<MenuItem>]) -> f32 {
    items.iter().map(|item| if item.is_some() { 24.9 } else { 13. }).sum::<f32>() + 14.
}

fn last_open<'a>(items: &'a [Option<MenuItem>], open: &[usize]) -> &'a [Option<MenuItem>] {
    open.iter().fold(items, |items, at| items[*at].as_ref().map_or(&[], |item| &item.submenu))
}

#[derive(Clone, Copy)]
struct PanelPlace {
    depth: usize,
    top: f32,
    window_height: f32,
    to_the_right: bool,
}

fn menu_panel(
    items: &[Option<MenuItem>],
    menu: &PopupMenu,
    place: PanelPlace,
    theme: &AppTheme,
    cx: &mut Context<AppShell>,
) -> gpui::Stateful<gpui::Div> {
    let colors = &theme.colors;
    let hover = colors.background_modifier_hover;
    let PanelPlace { depth, top, window_height, to_the_right } = place;
    let open = menu.open.get(depth).copied();
    let selected = menu.selected.filter(|_| menu.open.len() == depth);
    // Only the menus to choose an order have no room for icons.
    let bare = items.iter().flatten().any(|item| item.checked) && items.iter().flatten().all(|item| item.icon.is_none() && item.swatch.is_none());
    let rows = items.iter().enumerate().map(|(at, item)| {
        let Some(item) = item else {
            return div().h(px(1.)).mx(px(-6.)).my(px(6.)).bg(colors.background_modifier_border).into_any_element();
        };
        let (color, icon_color) = match (item.disabled, item.danger) {
            _ if item.title => (colors.text_muted, colors.text_muted),
            (true, _) => (colors.text_faint, colors.text_faint),
            (_, true) => (colors.background_modifier_error, colors.background_modifier_error),
            _ => (colors.text_normal, colors.text_muted),
        };
        let nested = !item.submenu.is_empty();
        let (run, disabled) = (item.run.clone(), item.disabled);
        let swatch = item.swatch.map(|circle| {
            let color = rustdian_editor::highlight_tint(circle, theme).unwrap_or(gpui::rgb(0xe0de71).into());
            div().flex_shrink_0().size(px(16.)).rounded_full().bg(color)
        });
        let icon = item.icon.filter(|_| swatch.is_none());
        div()
            .id(("popup-menu", depth * 1000 + at))
            .relative()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(if item.title { 23.6 } else { 24.9 }))
            .px(px(8.))
            .when(!bare && item.icon.is_none() && item.swatch.is_none(), |el| el.pl(px(16.)))
            .when(item.title, |el| el.pl(px(16.)).text_size(px(12.)))
            .rounded(px(4.))
            .whitespace_nowrap()
            .text_color(color)
            .when(selected == Some(at) || open == Some(at), |el| el.bg(hover))
            .when(!disabled, |el| el.cursor_pointer().hover(move |el| el.bg(hover)))
            .children(swatch)
            .children(icon.map(|icon| obsidian_icon(icon, px(16.), icon_color)))
            .child(div().flex_1().child(item.label.clone()))
            .when(item.checked, |el| el.child(obsidian_icon(ObsidianIcon::Check, px(16.), colors.text_muted)))
            .when(nested, |el| el.child(obsidian_icon(ObsidianIcon::ChevronRight, px(16.), colors.text_muted)))
            .when(open == Some(at) && nested, |el| {
                let level = depth + 1;
                // It starts beside its item, or higher when it would not fit.
                let beside = top + menu_height(&items[..at]) - 7. + 1.;
                let raised = (beside + menu_height(&item.submenu) - window_height).clamp(0., beside.max(0.));
                let place = PanelPlace { depth: level, top: beside - raised, ..place };
                let side = menu_panel(&item.submenu, menu, place, theme, cx).on_hover(cx.listener(move |shell, hovered, _, _| {
                    if let Some(menu) = &mut shell.popup_menu
                        && (*hovered || menu.beside == level)
                    {
                        menu.beside = if *hovered { level } else { 0 };
                    }
                }));
                el.child(
                    div()
                        .absolute()
                        .top(px(1. - raised))
                        .map(|el| if to_the_right { el.left_full().ml(px(3.)) } else { el.right_full().mr(px(3.)) })
                        .child(side),
                )
            })
            .on_hover(cx.listener(move |shell, hovered, _, cx| {
                if *hovered && let Some(menu) = &mut shell.popup_menu {
                    menu.selected = None;
                    menu.open.truncate(depth);
                    menu.open.extend((nested && !disabled).then_some(at));
                    menu.beside = depth;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |shell, _, window, cx| {
                cx.stop_propagation();
                if disabled || nested {
                    return;
                }
                shell.popup_menu = None;
                run(shell, window, cx);
                cx.notify();
            }))
            .into_any_element()
    });
    div()
        .id(("popup-panel", depth))
        .occlude()
        .p(px(6.))
        .rounded(theme.radius.m)
        .border_1()
        .border_color(colors.background_modifier_border_hover)
        .bg(colors.background_secondary)
        .shadow(theme.shadow_s())
        .text_size(theme.typography.ui_small)
        .line_height(px(16.9))
        .text_color(colors.text_normal)
        .children(rows)
}
