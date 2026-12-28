//! The settings, in a window of their own or over the workspace (Fase 6 spec).

use std::cell::Cell;

use gpui::{
    AnyWindowHandle, AppContext, Entity, Keystroke, ScrollHandle, Subscription, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, size,
};
use rustdian_core::{
    fuzzy_match,
    AttachmentLocation, ColorScheme, ExtractLeaves, LinkPathFormat, NewNoteLocation, OrphanAttachments, Settings, StartNote, TrashKind,
};

use super::dialogs::{ButtonKind, dialog_backdrop, dialog_button, dialog_card, close_button};
use super::knowledge_ui::bold_matches;
use super::*;
use crate::command_modal::{ALL_COMMANDS, CommandDescriptor, format_hotkey};
use crate::graph_view::color_picker::{ColorPicker, PicksColor};
use crate::graph_view::{SMALL_TOGGLE, TOGGLE, slider_track, toggle_sized};
use crate::text_field::{FieldKey, FieldText, TextField};

#[path = "settings_ui/controls.rs"]
mod controls;
#[path = "settings_ui/hotkeys.rs"]
mod hotkeys;
#[path = "settings_ui/lists.rs"]
mod lists;
#[path = "settings_ui/pages.rs"]
mod pages;

use hotkeys::Assigned;
pub(super) use pages::{Field, Page};
use pages::{Control, Offer, PLUGINS, Row, Slider, Sub};

const WIDTH: Pixels = px(900.);
const HEIGHT: Pixels = px(700.);

#[derive(Default)]
pub(super) struct SettingsUi {
    window: Option<AnyWindowHandle>,
    page: Page,
    sub: Option<Sub>,
    /// What was written in the fields that are not settings.
    texts: HashMap<Field, String>,
    /// The field with the keyboard.
    pub(super) input: Option<(Field, TextField)>,
    /// The list under it: closed, or with this row selected.
    offer: Option<usize>,
    offer_scroll: ScrollHandle,
    /// The select whose options are open, and the one under the pointer.
    /// How wide each list to choose from is, for what opens under it.
    select_widths: Rc<std::cell::RefCell<HashMap<&'static str, Pixels>>>,
    pub(super) menu: Option<(&'static str, usize)>,
    /// The switch that was just pressed, which slides.
    switched: Option<&'static str>,
    picker: Option<ColorPicker>,
    adding_exclusion: bool,
    assigned: Assigned,
    capture: Option<CommandId>,
    /// The next keys pressed go to the filter.
    capture_filter: bool,
    /// The groups of results that show all of theirs.
    all_results: HashSet<Page>,
    /// The row to bring into view.
    sought: Rc<Cell<Option<&'static str>>>,
    /// The row that flashes, already in view.
    found: Option<&'static str>,
    slider: Option<Slider>,
    save_revision: usize,
    fonts: Vec<String>,
    /// The fonts of the theme, before the chosen ones.
    own_fonts: Option<[SharedString; 3]>,
}

/// The window. All it shows belongs to the shell.
struct SettingsWindow {
    shell: Entity<AppShell>,
    focus: FocusHandle,
    _shell_changes: Subscription,
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        self.shell.update(cx, |shell, cx| shell.render_settings_window(&focus, window, cx))
    }
}

impl SettingsUi {
    pub(super) fn open_picker(&mut self, group: usize, color: u32) {
        self.picker = Some(ColorPicker::new(group, color));
    }

    pub(super) fn close_picker(&mut self) {
        self.picker = None;
    }

    pub(super) fn picks_cards(&self) -> bool {
        self.card_picker().is_some()
    }

    pub(super) fn card_picker(&self) -> Option<&ColorPicker> {
        self.picker.as_ref().filter(|picker| picker.group == crate::graph_view::color_picker::CARDS)
    }
}

impl AppShell {
    pub(crate) fn update_default_monospace_font(&mut self, mono: SharedString, cx: &mut App) {
        if let Some(own) = self.settings_ui.own_fonts.as_mut() {
            own[2] = mono.clone();
        }
        if self.config.settings.mono_fonts.is_empty() {
            let theme = cx.global_mut::<AppTheme>();
            if theme.typography.font_monospace != mono {
                theme.typography.font_monospace = mono;
                cx.refresh_windows();
            }
        }
    }

    pub(super) fn apply_settings_theme(&mut self, cx: &mut App) {
        let settings = &self.config.settings;
        self.layout.opening_mode = if settings.open_in_reading { ViewMode::Reading } else { ViewMode::LivePreview };
        self.layout.opening_source = settings.open_in_source;
        self.layout.focus_new_tabs = settings.focus_new_tabs;
        self.knowledge.properties = settings.properties;
        let mode = match settings.color_scheme {
            ColorScheme::Dark => ThemeMode::Dark,
            ColorScheme::Light => ThemeMode::Light,
            ColorScheme::System => match cx.window_appearance() {
                gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark => ThemeMode::Dark,
                _ => ThemeMode::Light,
            },
        };
        let mut installed: Option<Vec<String>> = None;
        let chosen = [&settings.interface_fonts, &settings.text_fonts, &settings.mono_fonts].map(|names| {
            // The first one that is installed.
            if names.is_empty() {
                return None;
            }
            let list = installed.get_or_insert_with(|| cx.text_system().all_font_names());
            names.iter().find(|name| list.contains(name)).map(|name| SharedString::from(name.clone()))
        });
        let theme = cx.global_mut::<AppTheme>();
        let fonts = &mut theme.typography;
        let own = self.settings_ui.own_fonts.get_or_insert_with(|| {
            [fonts.font_interface.clone(), fonts.font_text.clone(), fonts.font_monospace.clone()]
        });
        let [interface, text, mono] = std::array::from_fn(|at| chosen[at].clone().unwrap_or(own[at].clone()));
        // The text follows the interface until it has a font of its own.
        fonts.font_text = if chosen[1].is_none() && chosen[0].is_some() { interface.clone() } else { text };
        (fonts.font_interface, fonts.font_monospace) = (interface, mono);
        fonts.text_size = px(f32::from(settings.font_size));
        theme.set_mode(mode, settings.accent);
        rustdian_editor::set_options(rustdian_editor::EditorOptions {
            strict_line_breaks: settings.strict_line_breaks,
            fold_headings: settings.fold_headings,
            fold_lists: settings.fold_lists,
            indent_guides: settings.indent_guides,
            pair_brackets: settings.pair_brackets,
            pair_markdown: settings.pair_markdown,
            smart_lists: settings.smart_lists,
            use_tabs: settings.use_tabs,
            tab_size: settings.tab_size.into(),
        });
    }

    pub(super) fn change_settings(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        let previous = self.config.settings.clone();
        change(&mut self.config.settings);
        let settings = &self.config.settings;
        if previous == *settings {
            return;
        }
        if previous.hotkeys != settings.hotkeys && self.settings_ui.capture.is_none() {
            bind_keys(cx, settings);
        }
        let rescan = previous.show_all_types != settings.show_all_types;
        let reindex = previous.excluded != settings.excluded;
        self.apply_settings_theme(cx);
        if rescan {
            self.refresh_explorer_tree(cx);
        } else if reindex {
            self.rebuild_knowledge_async(cx);
        }
        self.persist_settings(cx);
        cx.notify();
    }

    fn persist_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings_ui.slider.is_none() && self.settings_ui.picker.is_none() {
            self.save_settings_now(cx);
            return;
        }
        // Dragging changes the value many times.
        self.settings_ui.save_revision = self.settings_ui.save_revision.wrapping_add(1);
        let revision = self.settings_ui.save_revision;
        let delay = cx.global::<AppTheme>().animations.fast;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(delay).await;
            let _ = shell.update(cx, |shell, cx| {
                if shell.settings_ui.save_revision == revision {
                    shell.save_settings_now(cx);
                }
            });
        })
        .detach();
    }

    fn save_settings_now(&mut self, cx: &mut Context<Self>) {
        self.settings_ui.save_revision = self.settings_ui.save_revision.wrapping_add(1);
        if let Err(error) = self.config.save() {
            self.notice(format!("No se pudo guardar la configuración: {error}"), cx);
        }
    }

    /// The window of the settings, if it is open.
    pub(super) fn settings_window(&self) -> Option<AnyWindowHandle> {
        self.settings_ui.window
    }

    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.settings_ui.texts.clear();
        self.focus_setting(Field::Search, cx);
        if !self.config.settings.settings_window {
            self.active_modal = Some(ShellModal::Settings);
            cx.notify();
            return;
        }
        let shell = cx.entity();
        // The new window draws the shell, which is busy until this ends.
        cx.defer(move |cx| {
            let open = shell.read(cx).settings_ui.window;
            if open.is_some_and(|window| window.update(cx, |_, window, _| window.activate_window()).is_ok()) {
                return;
            }
            let vault = shell.read(cx).explorer.vault_root.as_ref().and_then(|root| root.file_name());
            let title = format!("Preferencias - {}", vault.unwrap_or_default().to_string_lossy());
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(WIDTH, HEIGHT), cx))),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(TitlebarOptions { title: Some(title.into()), appears_transparent: true, ..Default::default() }),
                app_id: Some("rustdian".into()),
                ..Default::default()
            };
            let view = shell.clone();
            let opened = cx.open_window(options, |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus);
                    let _shell_changes = cx.observe(&view, |_, _, cx| cx.notify());
                    let shell = view.downgrade();
                    window.on_window_should_close(cx, move |_, cx| {
                        let left = shell.update(cx, |shell, cx| {
                            shell.settings_ui.window = None;
                            shell.leave_settings(cx);
                            cx.notify();
                        });
                        drop(left);
                        true
                    });
                    SettingsWindow { shell: view.clone(), focus, _shell_changes }
                })
            });
            shell.update(cx, |shell, cx| match opened {
                Ok(window) => shell.settings_ui.window = Some(window.into()),
                Err(error) => shell.notice(format!("No se pudo abrir la ventana de ajustes: {error:#}"), cx),
            });
        });
    }

    pub(super) fn close_settings(&mut self, cx: &mut Context<Self>) {
        self.leave_settings(cx);
        if let Some(window) = self.settings_ui.window.take() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
        }
        if self.active_modal == Some(ShellModal::Settings) {
            self.active_modal = None;
        }
        cx.notify();
    }

    /// Leaves nothing half done.
    pub(super) fn leave_settings(&mut self, cx: &mut Context<Self>) {
        let ui = &mut self.settings_ui;
        ui.input = None;
        ui.menu = None;
        ui.picker = None;
        ui.adding_exclusion = false;
        ui.capture_filter = false;
        if ui.capture.take().is_some() {
            bind_keys(cx, &self.config.settings);
        }
        if self.prompt.as_ref().is_some_and(|prompt| prompt.kind == PromptKind::Pin) {
            self.prompt = None;
        }
        if self.settings_ui.slider.take().is_some() {
            self.save_settings_now(cx);
        }
        self.dialog.take_if(|dialog| dialog.in_settings);
        if self.recovery_open(true) {
            self.close_recovery(cx);
        }
    }

    pub(super) fn open_settings_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.open_settings(cx);
        self.go_to_settings(page, None, cx);
    }

    fn go_to_settings(&mut self, page: Page, sub: Option<Sub>, cx: &mut Context<Self>) {
        self.leave_settings(cx);
        (self.settings_ui.page, self.settings_ui.sub, self.settings_ui.found) = (page, sub, None);
        for field in [Field::Hotkeys, Field::Plugins, Field::Preview, Field::Font] {
            self.settings_ui.texts.remove(&field);
        }
        if sub.is_some() && self.settings_ui.fonts.is_empty() {
            let mut fonts = cx.text_system().all_font_names();
            fonts.sort_by_cached_key(|name| rustdian_core::name_key(name));
            fonts.dedup();
            self.settings_ui.fonts = fonts;
        }
        cx.notify();
    }

    pub(super) fn new_note_directory(&self) -> Option<PathBuf> {
        let settings = &self.config.settings;
        self.placed_folder(match settings.new_note_location {
            NewNoteLocation::Vault => None,
            NewNoteLocation::CurrentFolder => Some(self.open_folder()?),
            NewNoteLocation::ChosenFolder => Some(settings.new_note_folder.clone()),
        })
    }

    /// Where new boards go.
    pub(super) fn new_board_directory(&self) -> Option<PathBuf> {
        let settings = &self.config.settings.canvas;
        self.placed_folder(match settings.location {
            NewNoteLocation::Vault => None,
            NewNoteLocation::CurrentFolder => Some(self.open_folder()?),
            NewNoteLocation::ChosenFolder => Some(settings.folder.clone()),
        })
    }

    /// Where pasted and dropped files go.
    pub(super) fn attachment_directory(&self) -> Option<PathBuf> {
        let settings = &self.config.settings;
        self.placed_folder(match settings.attachment_location {
            AttachmentLocation::Vault => None,
            AttachmentLocation::CurrentFolder => Some(self.open_folder()?),
            AttachmentLocation::Subfolder => Some(self.open_folder()?.join(&settings.attachment_subfolder)),
            AttachmentLocation::ChosenFolder => Some(settings.attachment_folder.clone()),
        })
    }

    /// The folder of the open note, inside the vault.
    fn open_folder(&self) -> Option<PathBuf> {
        let root = self.explorer.vault_root.as_ref()?;
        let folder = self.layout.active_file_path().and_then(Path::parent).unwrap_or(root);
        folder.strip_prefix(root).ok().map(Path::to_path_buf)
    }

    /// A folder of the vault, made if it is missing. `None` is the vault itself.
    fn placed_folder(&self, folder: Option<PathBuf>) -> Option<PathBuf> {
        let root = self.explorer.vault_root.as_ref()?;
        let folder = folder.unwrap_or_default();
        if !folder.components().all(|part| matches!(part, std::path::Component::Normal(_))) {
            return None;
        }
        let folder = root.join(folder);
        std::fs::create_dir_all(&folder).ok()?;
        // A link may lead out of the vault.
        let folder = std::fs::canonicalize(folder).ok()?;
        folder.starts_with(root).then_some(folder)
    }

    /// Whether a part of the application is on, by its id.
    pub(super) fn plugin_on(&self, id: &str) -> bool {
        self.config.settings.plugin_on(id)
    }

    /// Leaves the parts that were just turned off.
    pub(super) fn plugins_changed(&mut self, cx: &mut Context<Self>) {
        for side in [Zone::Left, Zone::Right] {
            let hidden = |group: &&PaneGroup| group.active().is_some_and(|tab| !self.tab_on(tab));
            let next = |group: &PaneGroup| Some((group.id, group.tabs.iter().position(|tab| self.tab_on(tab))?));
            let next: Vec<_> = self.layout.groups(side).into_iter().filter(hidden).filter_map(next).collect();
            for (group, tab) in next {
                self.layout.select_tab(group, tab);
            }
        }
        let off = |id| !self.plugin_on(id);
        let gone = |tab: &&&crate::workspace_state::TabItem| match tab.kind {
            TabKind::GraphView | TabKind::LocalGraph => off("graph"),
            TabKind::Linked(panel) => off(panel.plugin()),
            TabKind::Panel(panel) => off(panel.plugin()) && self.layout.center_tabs().iter().any(|other| other.id == tab.id),
            _ => false,
        };
        let ids = self.layout.tabs().iter().filter(gone).map(|tab| tab.id).collect();
        self.close_tabs(ids, cx);
    }

    fn focus_setting(&mut self, field: Field, cx: &mut Context<Self>) {
        if self.settings_ui.input.as_ref().is_some_and(|(open, _)| *open == field) {
            return;
        }
        // The list of files filters from nothing.
        let text = if field.offer() == Offer::Files { String::new() } else { self.setting_text(field) };
        self.settings_ui.input = Some((field, TextField::new(text)));
        self.settings_ui.offer = (field.offer() != Offer::Nothing).then_some(0);
        self.settings_ui.offer_scroll = ScrollHandle::new();
        self.settings_ui.menu = None;
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn setting_written(&mut self, cx: &mut Context<Self>) {
        let Some((field, text)) = &self.settings_ui.input else { return };
        let (field, text) = (*field, text.text().to_owned());
        if field.offer() != Offer::Nothing {
            self.settings_ui.offer = Some(0);
            self.settings_ui.offer_scroll.scroll_to_item(0);
        }
        // A file is only kept when it is chosen.
        if field.offer() != Offer::Files {
            self.write_setting(field, &text, cx);
        }
        cx.notify();
    }

    /// The rows of the list under a field and the letters that were found.
    fn setting_offers(&self, field: Field, query: &str) -> Vec<(String, Vec<usize>)> {
        let query = query.trim();
        let Some(root) = self.explorer.vault_root.as_deref() else { return Vec::new() };
        let all = match field.offer() {
            Offer::Nothing => return Vec::new(),
            Offer::Folders => {
                let mut folders = Vec::new();
                rustdian_core::FileTreeNode::collect_folder_paths(&self.explorer.tree, &mut folders);
                let mut names: Vec<_> = folders.iter().filter_map(|folder| self.vault_path(folder)).collect();
                if field != Field::Exclusion {
                    names.insert(0, "/".into());
                }
                names
            }
            Offer::Files => {
                let notes = self.switcher_files.iter().filter(|file| is_markdown_file(&file.path));
                // The last written go first.
                let mut notes: Vec<_> = notes.map(|file| (std::fs::metadata(&file.path).and_then(|meta| meta.modified()).ok(), file)).collect();
                notes.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
                notes.iter().filter_map(|(_, file)| file.path.strip_prefix(root).ok()).map(|path| path.with_extension("").display().to_string()).collect()
            }
        };
        if field.offer() == Offer::Files {
            let mut found: Vec<_> = all.into_iter().filter_map(|name| fuzzy_match(&name, query).map(|hit| (name, hit))).collect();
            found.sort_by_key(|(_, hit)| std::cmp::Reverse(hit.score));
            return found.into_iter().take(100).map(|(name, hit)| (name, hit.matched_char_indices)).collect();
        }
        let needle = query.to_lowercase();
        let found = all.into_iter().filter_map(|name| {
            let at = find_text(&name, &needle)?;
            Some((name, (at..at + needle.chars().count()).collect()))
        });
        let mut found: Vec<_> = found.take(100).collect();
        // An exclusion may be a pattern too.
        if field == Field::Exclusion && !query.is_empty() {
            found.push((format!("+ {query}"), Vec::new()));
        }
        found
    }

    fn accept_offer(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some((field, text)) = &mut self.settings_ui.input else { return };
        let field = *field;
        let name = if field == Field::Exclusion { name.strip_prefix("+ ").unwrap_or(name) } else { name };
        if field.offer() == Offer::Files {
            self.settings_ui.input = None;
            self.write_setting(field, name, cx);
        } else {
            *text = TextField::new(name);
            self.write_setting(field, name, cx);
        }
        self.settings_ui.offer = None;
        cx.notify();
    }

    pub(super) fn handle_settings_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.capture_hotkey(&event.keystroke, cx) {
            return;
        }
        if self.dialog.as_ref().is_some_and(|dialog| dialog.in_settings) {
            return self.handle_dialog_key(event, cx);
        }
        if self.recovery_open(true) {
            return self.handle_recovery_key(event, cx);
        }
        if self.prompt.is_some() {
            return self.handle_prompt_key(event, window, cx);
        }
        if self.settings_ui.picker.is_some() {
            return self.picker_key(event, cx);
        }
        if let Some((id, at)) = self.settings_ui.menu {
            return self.settings_menu_key(id, at, key, cx);
        }
        let (typed, offers) = match (&self.settings_ui.input, self.settings_ui.offer) {
            (Some((field, text)), Some(at)) => (Some(*field), Some((self.setting_offers(*field, text.text()), at))),
            (input, _) => (input.as_ref().map(|(field, _)| *field), None),
        };
        match (key, offers) {
            ("escape", offers) => {
                let ui = &mut self.settings_ui;
                if offers.is_some_and(|(rows, _)| !rows.is_empty()) {
                    ui.offer = None;
                    ui.input.take_if(|(field, _)| field.offer() == Offer::Files);
                } else if ui.adding_exclusion {
                    (ui.adding_exclusion, ui.input) = (false, None);
                } else if typed.is_some_and(|field| !self.setting_text(field).is_empty() && matches!(field, Field::Search | Field::Hotkeys | Field::Plugins | Field::Preview | Field::Font)) {
                    self.settings_ui.input.as_mut().unwrap().1 = TextField::default();
                    self.setting_written(cx);
                } else {
                    return self.close_settings(cx);
                }
            }
            ("up" | "down", Some((rows, at))) if !rows.is_empty() => {
                let step = if key == "down" { 1 } else { rows.len() - 1 };
                let at = (at + step) % rows.len();
                self.settings_ui.offer = Some(at);
                self.settings_ui.offer_scroll.scroll_to_item(at);
            }
            ("enter" | "tab", Some((rows, at))) if !rows.is_empty() => self.accept_offer(&rows[at.min(rows.len() - 1)].0, cx),
            ("enter", _) if typed == Some(Field::Font) => self.add_font(None, cx),
            ("enter", _) if typed == Some(Field::Exclusion) => self.add_exclusion(cx),
            ("enter", _) => {}
            _ => self.type_in_setting(event, cx),
        }
        cx.notify();
    }

    pub(super) fn type_in_setting(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some((_, text)) = &mut self.settings_ui.input else { return };
        if text.key(event, cx) == FieldKey::Changed {
            self.setting_written(cx);
        }
        self.reset_caret_blink(cx);
    }

    fn render_settings_window(&mut self, focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<AppTheme>().clone();
        let vault = self.explorer.vault_root.as_ref().and_then(|root| root.file_name()).unwrap_or_default().to_string_lossy();
        let title = format!("Preferencias - {vault} - rustdian {}", env!("CARGO_PKG_VERSION"));
        div()
            .id("settings-window")
            .track_focus(focus)
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.colors.background_primary)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                shell.handle_settings_key(event, window, cx);
                cx.stop_propagation();
            }))
            .child(titlebar(Some(title), window, &theme, cx.listener(|shell, _, _, cx| shell.close_settings(cx))))
            .child(self.render_settings_body(window.viewport_size().width, window, &theme, cx))
            .children(self.render_prompt(window.viewport_size(), &theme, cx).filter(|_| self.pinning()))
            .children(self.render_exclusion_dialog(&theme, cx))
            .children(self.render_recovery(true, window.viewport_size(), &theme, cx))
            .children(self.render_dialog(true, &theme, cx))
            .into_any_element()
    }

    /// Whether the open prompt belongs to the settings.
    pub(super) fn pinning(&self) -> bool {
        self.prompt.as_ref().is_some_and(|prompt| prompt.kind == PromptKind::Pin)
    }

    pub(super) fn render_settings_modal(&mut self, window: &mut Window, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let viewport = window.viewport_size();
        let (width, height) = ((viewport.width * 0.9).min(px(1100.)), (viewport.height * 0.85).min(px(1000.)));
        let card = dialog_card("settings-modal", theme)
            .w(width)
            .h(height)
            .p(px(0.))
            .overflow_hidden()
            .child(self.render_settings_body(width - px(2.), window, theme, cx))
            .child(close_button("settings-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.close_settings(cx))));
        let backdrop = dialog_backdrop("settings-backdrop", card, theme)
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| shell.close_settings(cx)))
            .children(self.render_exclusion_dialog(theme, cx))
            .children(self.render_recovery(true, viewport, theme, cx))
            .children(self.render_dialog(true, theme, cx));
        // Not deferred: the lists of its fields are, and GPUI does not nest them.
        backdrop.into_any_element()
    }

    fn render_settings_body(&mut self, width: Pixels, window: &mut Window, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &theme.colors;
        let query = self.setting_text(Field::Search);
        let nav = if query.trim().is_empty() {
            let plugins = Page::PLUGINS.into_iter().filter(|page| page.plugin().is_none_or(|id| self.plugin_on(id)));
            let first = self.render_nav_group("Opciones", Page::OPTIONS.into_iter(), theme, cx);
            let second = self.render_nav_group("Complementos principales", plugins, theme, cx);
            div().child(first).child(second)
        } else {
            self.render_settings_results(query.trim(), theme, cx)
        };
        let nav_width = (width * 0.25).round().clamp(px(200.), px(250.));
        let side = ((width - nav_width - px(700.)) / 2.).max(px(32.));
        let search = self.setting_box(Field::Search, "Buscar ajustes...", true, theme, cx);
        let nav_scroll = scroll_handle("settings-nav", cx);
        let (page, sub) = (self.settings_ui.page, self.settings_ui.sub);
        let scroll = scroll_handle(SharedString::from(format!("settings-{page:?}-{sub:?}")), cx);
        let content = match sub {
            Some(sub) => self.render_settings_sub(sub, theme, cx),
            None => self.render_settings_page(page, &scroll, window, theme, cx),
        };
        div()
            .flex()
            .flex_1()
            .min_h_0()
            .size_full()
            .font_family(theme.typography.font_interface.clone())
            .text_size(px(13.))
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| {
                // Fields stop the press that is theirs.
                let ui = &mut shell.settings_ui;
                if ui.input.take_if(|(field, _)| *field != Field::Exclusion).is_some() | ui.menu.take().is_some() {
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(nav_width)
                    .h_full()
                    .border_r_1()
                    .border_color(colors.divider_color)
                    .child(div().flex_none().w(nav_width - px(1.)).p(px(12.)).pb(px(0.)).child(search))
                    .child(
                        div()
                            .id("settings-nav")
                            .flex_1()
                            .min_h_0()
                            .w(nav_width - px(1.))
                            .px(px(12.))
                            .child(nav)
                            .scrollable(&nav_scroll, theme),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(sub.map(|sub| self.render_sub_title(sub, if side > px(32.) { side } else { px(12.) }, theme, cx)))
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-content-{page:?}-{sub:?}")))
                            .flex_1()
                            .min_h_0()
                            .pt(if sub.is_some() { px(12.) } else { px(48.) })
                            .px(side)
                            .pb(px(64.))
                            .child(content)
                            .scrollable(&scroll, theme),
                    ),
            )
    }

    fn render_nav_group(&self, title: &'static str, pages: impl Iterator<Item = Page>, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let hover = theme.colors.background_modifier_hover;
        let items: Vec<_> = pages
            .map(|page| {
                nav_item(page, theme)
                    .when(page == self.settings_ui.page, |el| el.bg(hover))
                    .hover(move |el| el.bg(hover))
                    .child(div().flex_1().min_w_0().h(px(16.9)).child(fit_text(page.title().into())))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.go_to_settings(page, None, cx)))
            })
            .collect();
        div()
            .py(px(12.))
            .child(
                div()
                    .p(px(8.))
                    .text_size(px(12.))
                    .line_height(px(15.6))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.text_faint)
                    .child(title),
            )
            .child(div().flex().flex_col().gap(px(2.)).children(items))
    }

    /// The sections with something that matches, each with its rows.
    fn render_settings_results(&self, query: &str, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        const SHOWN: usize = 3;
        let hover = theme.colors.background_modifier_hover;
        let needle = query.to_lowercase();
        let place = |text: &str| find_text(text, &needle);
        let marked = |text: &'static str| {
            let byte = |at: usize| text.char_indices().nth(at).map_or(text.len(), |(byte, _)| byte);
            let bold = place(text).map_or(0..0, |at| byte(at)..byte(at + needle.chars().count()));
            div().flex_1().min_w_0().h(px(16.9)).child(fit_bold_text(text.into(), bold))
        };
        let mut found: Vec<(usize, Page, Vec<&'static str>)> = Page::OPTIONS
            .into_iter()
            .chain(Page::PLUGINS)
            .filter(|page| *page != Page::Hotkeys && page.plugin().is_none_or(|id| self.plugin_on(id)))
            .filter_map(|page| {
                let mut best = place(page.title());
                let mut names = Vec::new();
                // The sooner it shows up the better, and in the name before the description.
                let mut check = |name: &'static str, description: &str| {
                    let hit = place(name);
                    best = [best, hit].into_iter().flatten().min();
                    if let Some(at) = hit {
                        names.push((false, at, name.len(), name));
                    } else if let Some(at) = place(description) {
                        names.push((true, at, description.len(), name));
                    }
                };
                PLUGINS.iter().filter(|_| page == Page::Plugins).for_each(|plugin| check(plugin.name, plugin.description));
                self.settings_groups(page).iter().flat_map(|group| &group.rows).for_each(|row| check(row.name, &row.description()));
                names.sort();
                let names: Vec<_> = names.into_iter().map(|(.., name)| name).collect();
                (best.is_some() || !names.is_empty()).then(|| (best.unwrap_or(usize::MAX), page, names))
            })
            .collect();
        found.sort_by_key(|(best, ..)| *best);
        let mut list = div().pt(px(12.)).flex().flex_col();
        for (_, page, names) in found {
            let all = self.settings_ui.all_results.contains(&page);
            let shown = if all || names.len() <= SHOWN { names.len() } else { SHOWN };
            let more = names.len() - shown;
            let line = |id: SharedString| {
                div().id(id).flex().h(px(24.89)).py(px(4.)).pl(px(32.)).pr(px(8.)).rounded(px(8.)).cursor_pointer().hover(move |el| el.bg(hover))
            };
            list = list.child(
                div()
                    .mb(px(4.))
                    .child(nav_item(page, theme).hover(move |el| el.bg(hover)).child(marked(page.title())).on_click(cx.listener(
                        move |shell, _, _, cx| shell.find_setting(page, None, cx),
                    )))
                    .children(names.into_iter().take(shown).map(|name| {
                        line(format!("result-{page:?}-{name}").into())
                            .child(marked(name))
                            .on_click(cx.listener(move |shell, _, _, cx| shell.find_setting(page, Some(name), cx)))
                    }))
                    .when(more > 0, |el| {
                        el.child(line(format!("more-{page:?}").into()).child(format!("{more} más")).on_click(cx.listener(move |shell, _, _, cx| {
                            shell.settings_ui.all_results.insert(page);
                            cx.notify();
                        })))
                    }),
            );
        }
        list
    }

    /// Opens a section from the results, which stay.
    fn find_setting(&mut self, page: Page, row: Option<&'static str>, cx: &mut Context<Self>) {
        self.go_to_settings(page, None, cx);
        self.settings_ui.sought.set(row);
    }

    fn render_sub_title(&self, sub: Sub, side: Pixels, theme: &AppTheme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let hover = theme.colors.background_modifier_hover;
        let page = self.settings_ui.page;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .h(px(36.))
            .pt(px(12.))
            .px(side)
            .child(
                icon_button("settings-back", ObsidianIcon::ChevronLeft, theme)
                    .w(px(28.))
                    .hover(move |el| el.bg(hover))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.go_to_settings(page, None, cx))),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child(sub.title()))
    }

    fn render_settings_page(&mut self, page: Page, scroll: &ScrollHandle, window: &mut Window, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        match page {
            Page::Hotkeys => return self.render_hotkeys(theme, cx),
            Page::Plugins => return self.render_plugins(theme, cx),
            Page::Palette => return self.render_pinned(theme, cx),
            Page::Preview => return self.render_preview_keys(theme, cx),
            _ => {}
        }
        let groups = self.settings_groups(page);
        let groups: Vec<_> = groups
            .into_iter()
            .enumerate()
            .map(|(at, group)| {
                let rows: Vec<_> = group
                    .rows
                    .into_iter()
                    .enumerate()
                    .map(|(at, row)| self.render_setting_row(at == 0, row, scroll, window, theme, cx))
                    .collect();
                div()
                    .when(at > 0, |el| el.mt(px(24.)))
                    .when(!group.title.is_empty(), |el| el.child(group_title(group.title)))
                    .child(card(theme).children(rows))
            })
            .collect();
        div().children(groups).into_any_element()
    }
}

/// Where a text has another, in characters and without minding case.
fn find_text(text: &str, needle: &str) -> Option<usize> {
    let text = text.to_lowercase();
    text.find(needle).map(|at| text[..at].chars().count())
}

fn nav_item(page: Page, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(("settings-page", page as usize))
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(24.89))
        .py(px(4.))
        .px(px(8.))
        .rounded(px(8.))
        .cursor_pointer()
        .child(obsidian_icon(page.icon(), px(16.), theme.colors.text_muted).flex_none())
}

fn group_title(title: &'static str) -> gpui::Div {
    div().px(px(16.)).pb(px(16.)).text_size(px(15.)).line_height(px(19.5)).font_weight(FontWeight::SEMIBOLD).child(title)
}

/// The background under a group of rows.
fn card(theme: &AppTheme) -> gpui::Div {
    div().flex().flex_col().rounded(px(12.)).bg(theme.colors.background_primary_alt)
}

fn icon_button(id: impl Into<gpui::ElementId>, icon: ObsidianIcon, theme: &AppTheme) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .group(ICON_GROUP)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(24.))
        .rounded(px(4.))
        .cursor_pointer()
        .child(obsidian_icon(icon, px(16.), theme.colors.icon_color))
}

/// The bar of a small window. Without a title only its buttons have a background.
pub(super) fn titlebar(
    title: Option<String>,
    window: &Window,
    theme: &AppTheme,
    close: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let colors = &theme.colors;
    let (hover, red) = (colors.background_modifier_hover, colors.background_modifier_error);
    let maximized = window.is_maximized();
    let bare = title.is_none();
    let button = |id: &'static str, area, icon, hover: Hsla| {
        div()
            .id(id)
            .window_control_area(area)
            .flex()
            .items_center()
            .justify_center()
            .w(px(44.))
            .h_full()
            .hover(move |el| el.bg(hover))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(obsidian_icon(icon, theme.shell.window_control_icon, colors.icon_color_focused))
    };
    div()
        .id("settings-titlebar")
        .window_control_area(WindowControlArea::Drag)
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(30.))
        .when(title.is_some(), |el| el.bg(colors.background_secondary).border_b_1().border_color(colors.divider_color))
        .font_family(theme.typography.font_interface.clone())
        .font_weight(FontWeight::BOLD)
        .text_size(px(13.))
        .text_color(colors.text_muted)
        .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| match event.click_count {
            2 => window.zoom_window(),
            _ => window.start_window_move(),
        })
        .children(title)
        .child(
            div()
                .absolute()
                .top_0()
                .right_0()
                .flex()
                .h(px(if bare { 30. } else { 29. }))
                .when(bare, |el| el.bg(colors.background_secondary))
                .child(button("settings-minimize", WindowControlArea::Min, ObsidianIcon::WindowMinimize, hover).on_click(|_, window, _| window.minimize_window()))
                .child(
                    button("settings-maximize", WindowControlArea::Max, if maximized { ObsidianIcon::WindowRestore } else { ObsidianIcon::WindowMaximize }, hover)
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(button("settings-close-window", WindowControlArea::Close, ObsidianIcon::WindowClose, red).on_click(close)),
        )
}
