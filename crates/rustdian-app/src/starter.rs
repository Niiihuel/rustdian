//! The window with the vaults (Fase 1 spec, §4): the only one while no vault is open.

use crate::text_field::TextField;
use gpui::{AnyWindowHandle, HighlightStyle, AppContext as _, Entity, Subscription, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, size};

use super::dialogs::{ButtonKind, dialog_button};
use super::help::brand;
use super::popup_menu::MenuItem;
use super::settings_ui::{Field, titlebar};
use super::*;

pub const STARTER_SIZE: (f32, f32) = (800., 650.);
const VAULTS_WIDTH: f32 = 280.;
/// One page pushes the other.
const SLIDE: Duration = Duration::from_millis(150);

#[derive(Default)]
pub(super) struct StarterUi {
    /// The form for a new vault, over the first page.
    creating: bool,
    /// Counts the changes of page; the last one is still moving if `sliding`.
    slides: usize,
    sliding: bool,
    /// Where the new vault goes.
    location: Option<PathBuf>,
    renaming: Option<PathBuf>,
    /// The open menu belongs to this window.
    pub(super) menu: bool,
    hover: Option<(&'static str, usize)>,
    window: Option<AnyWindowHandle>,
}

struct StarterWindow {
    shell: Entity<AppShell>,
    focus: FocusHandle,
    _shell_changes: Subscription,
}

impl Render for StarterWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        self.shell.update(cx, |shell, cx| shell.render_starter(&focus, window, cx))
    }
}

impl AppShell {
    pub fn starter_window(&self, cx: &App) -> Option<AnyWindowHandle> {
        self.starter.window.filter(|window| cx.windows().contains(window))
    }

    pub fn open_starter(&mut self, cx: &mut Context<Self>) {
        self.close_all_popups();
        self.hovered_tooltip = None;
        cx.notify();
        if let Some(window) = self.starter_window(cx) {
            return cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.activate_window());
            });
        }
        self.starter = StarterUi::default();
        let shell = cx.entity();
        // The new window draws with the shell, which is busy until this ends.
        cx.defer(move |cx| {
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(STARTER_SIZE.0), px(STARTER_SIZE.1)), cx))),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(TitlebarOptions { title: Some("Bóvedas - rustdian".into()), appears_transparent: true, ..Default::default() }),
                app_id: Some("rustdian".into()),
                ..Default::default()
            };
            let view = shell.clone();
            let opened = cx.open_window(options, |window, cx| {
                let focus = cx.focus_handle();
                window.focus(&focus);
                cx.new(|cx| StarterWindow { _shell_changes: cx.observe(&view, |_, _, cx| cx.notify()), focus, shell: view.clone() })
            });
            shell.update(cx, |shell, cx| match opened {
                Ok(window) => shell.starter.window = Some(window.into()),
                Err(error) => shell.notice(format!("No se pudo abrir la ventana de bóvedas: {error:#}"), cx),
            });
        });
    }

    /// Says it where the vaults are being chosen.
    pub(super) fn vault_notice(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notice(text, cx);
        if self.screen == AppScreen::Starter || self.starter_window(cx).is_some() {
            self.notices.last_mut().expect("just added").starter = true;
        }
    }

    fn open_vault_from_starter(&mut self, path: PathBuf, new: bool, cx: &mut Context<Self>) {
        if !self.open_vault_path(path, new, cx) {
            return;
        }
        if let Some(window) = self.starter.window.take() {
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            });
        }
    }

    pub(super) fn ask_for_folder(&mut self, prompt: &'static str, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, PathBuf, &mut Context<Self>) + 'static) {
        let receiver = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(prompt.into()) });
        cx.spawn(async move |shell, cx| {
            let Ok(answer) = receiver.await else { return };
            let _ = shell.update(cx, |shell, cx| match answer {
                Ok(paths) => {
                    if let Some(folder) = paths.and_then(|paths| paths.into_iter().next()) {
                        then(shell, folder, cx);
                    }
                }
                Err(error) => shell.vault_notice(format!("No se pudo abrir el selector de carpetas: {error}"), cx),
            });
        })
        .detach();
    }

    fn turn_starter_page(&mut self, creating: bool, cx: &mut Context<Self>) {
        self.settings_ui.input = None;
        self.settings_ui.menu = None;
        let starter = &mut self.starter;
        starter.creating = creating;
        starter.sliding = true;
        starter.slides += 1;
        let slide = starter.slides;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SLIDE).await;
            let _ = shell.update(cx, |shell, cx| {
                if shell.starter.slides == slide {
                    shell.starter.sliding = false;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn create_vault(&mut self, cx: &mut Context<Self>) {
        let name = self.setting_text(Field::VaultName).trim().to_owned();
        if name.is_empty() {
            return self.vault_notice("El nombre de la bóveda no puede estar vacío.", cx);
        }
        if cfg!(windows) && name.ends_with('.') {
            return self.vault_notice("El nombre de la bóveda no puede terminar con un punto.", cx);
        }
        let Some(location) = self.starter.location.clone() else {
            return self.vault_notice("Por favor, seleccione un directorio válido.", cx);
        };
        if !is_plain_name(&name) {
            return self.vault_notice("No se pudo crear la bóveda en la ubicación indicada. Por favor, verifique la ubicación y permisos.", cx);
        }
        let folder = location.join(name);
        if folder.exists() {
            return self.vault_notice("Error al crear la bóveda. Ya existe una carpeta con ese nombre.", cx);
        }
        self.open_vault_from_starter(folder, true, cx);
    }

    fn start_vault_rename(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let mut text = TextField::new(vault_name(&path));
        text.select_all();
        self.settings_ui.input = Some((Field::VaultRename, text));
        self.starter.renaming = Some(path);
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn finish_vault_rename(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.starter.renaming.take() else { return };
        let name = self.settings_ui.input.take().map(|(_, text)| text.text().to_owned()).unwrap_or_default();
        cx.notify();
        match path.parent() {
            Some(parent) if is_plain_name(&name) => self.move_vault(&path, parent.join(name), true, cx),
            _ => self.vault_notice("Error al renombrar la bóveda.", cx),
        }
    }

    /// Moves the folder of a vault that is not open.
    fn move_vault(&mut self, from: &Path, to: PathBuf, rename: bool, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        let open = self.screen == AppScreen::Workspace && self.explorer.vault_root.as_deref() == Some(from);
        let text = if to.exists() {
            if rename { "Ya existe una bóveda con este nombre." } else { "Ya hay una bóveda en la carpeta de destino." }.into()
        } else if to.starts_with(from) {
            "No es posible mover la bóveda a uno de sus subdirectorios.".into()
        } else if open {
            if rename { "No se puede renombrar una bóveda abierta actualmente." } else { "No se puede mover una bóveda abierta." }.into()
        } else if let Err(error) = std::fs::rename(from, &to) {
            format!("{} {error}", if rename { "Error al renombrar la bóveda." } else { "Error al mover la bóveda." })
        } else {
            self.config.vault_moved(from, to);
            if let Err(error) = self.config.save() {
                eprintln!("Advertencia: no se pudo guardar config.json: {error}");
            }
            if rename { "Bóveda renombrada con éxito." } else { "La bóveda se movió con éxito." }.into()
        };
        self.vault_notice(text, cx);
    }

    fn forget_vault(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.screen == AppScreen::Workspace && self.explorer.vault_root.as_deref() == Some(path) {
            return self.vault_notice("No se puede eliminar una bóveda abierta actualmente.", cx);
        }
        self.config.remove_recent_vault(path);
        if let Err(error) = self.config.save() {
            self.vault_notice(format!("No se pudo guardar la configuración: {error}"), cx);
        }
        cx.notify();
    }

    fn show_vault_menu(&mut self, path: &Path, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.finish_vault_rename(cx);
        let [rename, from, shown, gone] = std::array::from_fn(|_| path.to_path_buf());
        let items = vec![
            Some(MenuItem::new("Renombrar la bóveda...", Some(ObsidianIcon::EditThree), move |shell, _, cx| shell.start_vault_rename(rename.clone(), cx))),
            Some(MenuItem::new("Mover la bóveda...", Some(ObsidianIcon::FolderTree), move |shell, _, cx| {
                let from = from.clone();
                shell.ask_for_folder("Seleccione la carpeta de destino", cx, move |shell, folder, cx| {
                    let to = folder.join(vault_name(&from));
                    shell.move_vault(&from, to, false, cx);
                });
            })),
            None,
            Some(MenuItem::new(
                if cfg!(target_os = "macos") { "Mostrar la bóveda en el Buscador" } else { "Mostrar la bóveda en el explorador del sistema" },
                Some(ObsidianIcon::FolderOpen),
                move |_, _, cx| cx.reveal_path(&shown),
            )),
            None,
            Some(MenuItem::new("Eliminar de la lista", Some(ObsidianIcon::X), move |shell, _, cx| shell.forget_vault(&gone, cx)).danger()),
        ];
        self.show_menu(position, items, cx);
        self.starter.menu = true;
    }

    fn starter_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.starter.menu && self.handle_menu_key(event, window, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.settings_ui.menu.is_some() {
            if matches!(key, "enter" | "space" | "escape") {
                self.settings_ui.menu = None;
            }
        } else if self.starter.renaming.is_some() && key == "enter" {
            self.finish_vault_rename(cx);
        } else if self.starter.renaming.is_some() && key == "escape" {
            self.starter.renaming = None;
            self.settings_ui.input = None;
        } else {
            self.type_in_setting(event, cx);
        }
        cx.notify();
    }

    pub(super) fn render_starter(&mut self, focus: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.global::<AppTheme>().clone();
        let colors = &theme.colors;
        let vaults = (!self.config.recent_vaults.is_empty()).then(|| self.render_vaults(&theme, cx));
        let width = match vaults {
            Some(_) => window.viewport_size().width - px(VAULTS_WIDTH),
            None => window.viewport_size().width,
        };
        let left = (width - px(540.)).max(px(0.)) / 2.;
        let pages = div().absolute().top(px(240.4)).bottom_0().left(left).w(width.min(px(540.))).overflow_hidden().children(self.render_starter_pages(width.min(px(540.)), &theme, cx));
        let menu = self.starter.menu.then(|| self.render_popup_menu(&theme, window, cx)).flatten();
        div()
            .id("starter")
            .track_focus(focus)
            .relative()
            .flex()
            .size_full()
            .bg(colors.background_primary)
            .font_family(theme.typography.font_interface.clone())
            .text_size(px(13.))
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, window, cx| {
                shell.starter_key(event, window, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| {
                shell.finish_vault_rename(cx);
                shell.settings_ui.input = None;
                cx.notify();
            }))
            .children(vaults)
            .child(div().relative().flex_1().min_w_0().child(brand(&theme).pt(px(56.))).child(pages))
            .child(titlebar(None, window, &theme, |_, window, _| window.remove_window()).absolute().top_0().left_0().w_full())
            .children(menu)
            .children(self.render_notices(true, &theme, cx))
            .into_any_element()
    }

    fn render_vaults(&self, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let rows = self.config.recent_vaults.iter().enumerate().map(|(at, path)| {
            let (hover, faint, bright) = (colors.background_modifier_hover, colors.text_faint, colors.text_normal);
            let white = colors.text_on_accent;
            let group = SharedString::from(format!("vault-{at}"));
            let renaming = self.starter.renaming.as_ref() == Some(path);
            let name = div().rounded(px(2.)).border_1();
            let name = if renaming {
                name.h(px(21.5))
                    .px(px(4.))
                    .bg(hover)
                    .border_color(colors.interactive_accent)
                    .text_size(px(13.5))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.setting_field_text(Field::VaultRename, "", theme, cx))
            } else {
                name.border_color(gpui::transparent_black()).text_size(px(15.)).line_height(px(19.5)).group_hover(group.clone(), move |el| el.text_color(white)).child(vault_name(path))
            };
            let [open, for_menu, for_button] = std::array::from_fn(|_| path.clone());
            let menu_open = self.starter.menu && self.popup_menu.is_some();
            let tip = ("starter-vault", at);
            let shows_path = self.starter.hover == Some(tip) && !menu_open;
            div()
                .id(tip)
                .group(group)
                .relative()
                .mb(px(4.))
                .py(px(8.))
                .pl(px(12.))
                .pr(px(24.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(move |el| el.bg(hover))
                .on_hover(cx.listener(move |shell, hovered, _, cx| shell.hover_in_starter(tip, *hovered, cx)))
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if shell.starter.renaming.is_none() {
                        shell.starter.hover = None;
                        shell.open_vault_from_starter(open.clone(), false, cx);
                    }
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| shell.show_vault_menu(&for_menu, event.position, cx)))
                .child(name)
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(colors.text_muted)
                        .child(path.parent().unwrap_or(path).display().to_string()),
                )
                .child(
                    div()
                        .id(("vault-more", at))
                        .absolute()
                        .top(px(12.))
                        .right(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(30.))
                        .group(ICON_GROUP)
                        .child(obsidian_icon(ObsidianIcon::MoreVertical, px(16.), faint).group_hover(ICON_GROUP, move |icon| icon.text_color(bright)))
                        .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            shell.show_vault_menu(&for_button, event.position(), cx);
                        })),
                )
                .when(shows_path, |el| el.child(render_anchored_tooltip("starter-path", path.display().to_string(), TooltipPlacement::Right, theme)))
        });
        div()
            .id("starter-vaults")
            .flex_none()
            .w(px(VAULTS_WIDTH))
            .h_full()
            .pt(px(32.))
            .bg(colors.background_secondary)
            .border_r_1()
            .border_color(colors.background_modifier_border)
            .child(div().id("starter-vault-list").size_full().p(px(8.)).children(rows).scrollable(&scroll_handle("starter-vaults", cx), theme))
            .into_any_element()
    }

    fn hover_in_starter(&mut self, tip: (&'static str, usize), hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            self.starter.hover = Some(tip);
        } else if self.starter.hover == Some(tip) {
            self.starter.hover = None;
        }
        cx.notify();
    }

    fn render_starter_pages(&self, width: Pixels, theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let creating = self.starter.creating;
        let page = |content: gpui::Div| div().absolute().top_0().left_0().w(width).h_full().px(px(36.)).pt(px(12.)).bg(theme.colors.background_primary).child(content);
        if !self.starter.sliding {
            let content = if creating { self.render_new_vault(theme, cx) } else { self.render_starter_options(theme, cx) };
            return vec![page(content).into_any_element()];
        }
        // The first page moves a fifth of the way, under the form, which crosses it all.
        let slides = self.starter.slides;
        let under = page(self.render_starter_options(theme, cx)).with_animation(
            ("starter-under", slides),
            Animation::new(SLIDE).with_easing(|t| t * (2. - t)),
            move |el, t| el.left(width * -0.2 * if creating { t } else { 1. - t }),
        );
        let over = page(self.render_new_vault(theme, cx)).with_animation(
            ("starter-over", slides),
            Animation::new(SLIDE).with_easing(ease_out_cubic),
            move |el, t| el.left(width * if creating { 1. - t } else { t }),
        );
        vec![under.into_any_element(), over.into_any_element()]
    }

    fn render_starter_options(&self, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &theme.colors;
        let button = |id: &'static str, label, kind| dialog_button(id, label, kind, false, theme).w(px(100.)).justify_center();
        let quick = self.config.recent_vaults.is_empty().then(|| {
            div().flex().justify_center().mb(px(10.)).child(
                dialog_button("starter-quick", "Inicio rápido", ButtonKind::Accent, false, theme)
                    .px(px(60.))
                    .text_size(px(15.))
                    .on_click(cx.listener(|shell, _, _, cx| shell.open_vault_from_starter(rustdian_core::default_quick_start_vault_dir(), true, cx))),
            )
        });
        let create = button("starter-create", "Crear", ButtonKind::Accent).on_click(cx.listener(|shell, _, _, cx| {
            shell.starter.location = None;
            shell.write_setting(Field::VaultName, "", cx);
            shell.turn_starter_page(true, cx);
        }));
        let open = button("starter-open", "Abrir", ButtonKind::Normal).on_click(cx.listener(|shell, _, _, cx| {
            shell.ask_for_folder("Abrir una carpeta como bóveda", cx, |shell, folder, cx| shell.open_vault_from_starter(folder, false, cx));
        }));
        let help = div()
            .id("starter-help")
            .relative()
            .flex_none()
            .mt(px(3.))
            .mr(px(16.))
            .cursor_pointer()
            .on_hover(cx.listener(|shell, hovered, _, cx| shell.hover_in_starter(("starter-help", 0), *hovered, cx)))
            .on_click(cx.listener(|shell, _, _, cx| shell.open_help(cx)))
            .child(obsidian_icon(ObsidianIcon::HelpCircle, px(16.), colors.text_faint))
            .when(self.starter.hover == Some(("starter-help", 0)), |el| {
                el.child(render_anchored_tooltip("starter-help-tip", "Obtener ayuda", TooltipPlacement::Bottom, theme))
            });
        let language = div().flex_1().child(self.render_select("starter-language", vec!["Español".into()], 0, |_, _, _| {}, theme, cx).w_full());
        div().children(quick).child(
            starter_card(theme)
                .child(starter_row(true, "Crear una bóveda nueva", "Crear una nueva bóveda de rustdian en un directorio.".into_any_element(), create, theme))
                .child(starter_row(false, "Abrir una carpeta como bóveda", "Seleccionar un directorio existente de archivos Markdown.".into_any_element(), open, theme))
                .child(div().relative().flex().items_start().py(px(20.)).child(line_above(theme)).child(help).child(language)),
        )
    }

    fn render_new_vault(&self, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &theme.colors;
        let bright = colors.text_normal;
        let back = div()
            .id("starter-back")
            .group(ICON_GROUP)
            .flex()
            .items_center()
            .h(px(24.9))
            .px(px(12.))
            .pb(px(8.))
            .text_color(colors.text_muted)
            .cursor_pointer()
            .hover(move |el| el.text_color(bright))
            .child(obsidian_icon(ObsidianIcon::ArrowLeft, px(16.), colors.text_muted).group_hover(ICON_GROUP, move |icon| icon.text_color(bright)))
            .child("Volver")
            .on_click(cx.listener(|shell, _, _, cx| shell.turn_starter_page(false, cx)));
        let name = self.setting_box(Field::VaultName, "Nombre de la bóveda", false, theme, cx).w(px(150.));
        let place = match &self.starter.location {
            Some(folder) => {
                const BEFORE: &str = "Su nueva bóveda será ubicada en: ";
                let text = format!("{BEFORE}{}", folder.display());
                let shown = HighlightStyle { color: Some(colors.text_accent), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
                let end = text.len();
                gpui::StyledText::new(text).with_highlights([(BEFORE.len()..end, shown)]).into_any_element()
            }
            None => "Elija un lugar para ubicar su nueva bóveda.".into_any_element(),
        };
        let browse = dialog_button("starter-browse", "Explorar", ButtonKind::Normal, false, theme).w(px(100.)).justify_center().on_click(cx.listener(|shell, _, _, cx| {
            shell.ask_for_folder("Ubicación", cx, |shell, folder, cx| {
                shell.starter.location = Some(folder);
                cx.notify();
            });
        }));
        div()
            .child(back)
            .child(div().px(px(16.)).mb(px(16.)).text_size(px(15.)).line_height(px(19.5)).font_weight(FontWeight::SEMIBOLD).child("Crear bóveda local"))
            .child(
                starter_card(theme)
                    .child(starter_row(true, "Nombre de la bóveda", "Elija un nombre para su increíble bóveda.".into_any_element(), name, theme))
                    .child(starter_row(false, "Ubicación", place, browse, theme)),
            )
            .child(
                div()
                    .flex()
                    .justify_center()
                    .mt(px(12.))
                    .child(dialog_button("starter-create-vault", "Crear", ButtonKind::Accent, false, theme).on_click(cx.listener(|shell, _, _, cx| shell.create_vault(cx)))),
            )
    }
}

fn starter_card(theme: &AppTheme) -> gpui::Div {
    div().px(px(20.)).rounded(px(12.)).bg(theme.colors.background_primary_alt)
}

fn line_above(theme: &AppTheme) -> gpui::Div {
    div().absolute().top(px(-1.)).left_0().right_0().h(px(1.)).bg(theme.colors.background_modifier_border)
}

fn starter_row(first: bool, name: &'static str, text: AnyElement, control: impl IntoElement, theme: &AppTheme) -> gpui::Div {
    div()
        .relative()
        .flex()
        .items_start()
        .py(px(20.))
        .when(!first, |el| el.child(line_above(theme)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .mr(px(16.))
                .child(name)
                .child(div().pt(px(4.)).text_size(px(12.)).line_height(px(15.6)).text_color(theme.colors.text_muted).line_clamp(3).child(text)),
        )
        .child(control)
}

fn vault_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// One name of a folder: not a path, nor a way out of one.
fn is_plain_name(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(std::path::Component::Normal(part)), None) if part == name)
}

#[cfg(test)]
mod tests {
    use super::is_plain_name;

    #[test]
    fn a_vault_is_named_with_one_folder() {
        for name in ["Notas", "Mi bóveda", "a.b", ".oculta"] {
            assert!(is_plain_name(name), "{name}");
        }
        for name in ["", ".", "..", "a/b", "/tmp", "a/", "../x"] {
            assert!(!is_plain_name(name), "{name}");
        }
    }
}
