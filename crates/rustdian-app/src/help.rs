//! The help window, the practice vault and the debug information (Fase 6 spec, §8).

use std::fmt::Write as _;

use gpui::{AnyWindowHandle, AppContext as _, ClipboardItem, Entity, Subscription, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, deferred, img, size};
use rustdian_theme::RUSTDIAN_LOGO_PATH;

use super::dialogs::{ButtonKind, close_button, dialog_backdrop, dialog_button, dialog_card};
use super::knowledge_ui::ring;
use super::settings_ui::titlebar;
use super::*;

struct HelpWindow {
    shell: Entity<AppShell>,
    _shell_changes: Subscription,
}

impl Render for HelpWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppTheme>().clone();
        let colors = &theme.colors;
        let link = |url: &'static str| move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(url);
        let shell = self.shell.clone();
        let rows = [
            (
                ObsidianIcon::HelpDocs,
                "Sitio de ayuda oficial",
                "Lea la documentación oficial de Obsidian, disponible en múltiples idiomas.",
                dialog_button("help-docs", "Visitar", ButtonKind::Accent, false, &theme).on_click(link("https://obsidian.md/es/help")),
            ),
            (
                ObsidianIcon::HelpDiscord,
                "Chat en Discord",
                "Discord es el mejor lugar para chatear con otros usuarios experimentados de Obsidian de alrededor del mundo.",
                dialog_button("help-discord", "Unirse", ButtonKind::Normal, false, &theme).on_click(link("https://discord.gg/veuWUTm")),
            ),
            (
                ObsidianIcon::HelpForum,
                "Foro oficial",
                "Ayuda, peticiones de características, reporte de bugs y discusiones en profundidad sobre gestión del conocimiento.",
                dialog_button("help-forum", "Visitar", ButtonKind::Normal, false, &theme).on_click(link("https://forum.obsidian.md")),
            ),
            (
                ObsidianIcon::HelpLab,
                "Bóveda de prueba",
                "Juegue y experimente con varias características. Por favor, tenga en cuenta que sus cambios no serán guardados.",
                dialog_button("help-sandbox", "Abrir", ButtonKind::Normal, false, &theme)
                    .on_click(move |_, _, cx| shell.update(cx, |shell, cx| shell.open_sandbox(cx))),
            ),
        ];
        let card = div()
            .flex_none()
            .w(px(492.))
            .px(px(20.))
            .rounded(px(12.))
            .bg(colors.background_primary_alt)
            .children(rows.into_iter().enumerate().map(|(at, (icon, title, text, button))| {
                div()
                    .relative()
                    .flex()
                    .items_start()
                    .py(px(20.))
                    .when(at > 0, |el| el.pt(px(19.)).border_t_1().border_color(colors.background_modifier_border))
                    .child(div().flex_none().mr(px(16.)).child(obsidian_icon(icon, px(48.), colors.text_faint)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            // The original leaves 12, but GPUI measures these lines a little wider.
                            .pr(px(6.))
                            .child(title)
                            .child(div().pt(px(4.)).text_size(px(12.)).line_height(px(15.6)).text_color(colors.text_muted).child(text)),
                    )
                    .child(button)
            }));
        div()
            .id("help-window")
            .relative()
            .size_full()
            .bg(colors.background_primary)
            .font_family(theme.typography.font_interface.clone())
            .text_size(px(13.))
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .child(
                div()
                    .id("help-page")
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pt(px(36.))
                    .child(brand(&theme).pt(px(20.)).pb(px(44.)))
                    .child(card)
                    .scrollable(&scroll_handle("help-page", cx), &theme),
            )
            .child(titlebar(None, window, &theme, |_, window, _| window.remove_window()).absolute().top_0().left_0().w_full())
    }
}

/// The logo, the name and the version.
pub(super) fn brand(theme: &AppTheme) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .child(img(RUSTDIAN_LOGO_PATH).size(px(90.)).mb(px(4.5)))
        .child(
            div()
                .mt(px(20.))
                .h(px(25.))
                .flex()
                .items_center()
                .text_size(px(28.))
                .line_height(px(25.))
                .font_weight(FontWeight::BOLD)
                .text_color(match theme.mode {
                    ThemeMode::Dark => gpui::white(),
                    ThemeMode::Light => gpui::black(),
                })
                .child("rustdian"),
        )
        .child(
            div()
                .mt(px(8.))
                .text_size(px(13.))
                .line_height(px(16.9))
                .text_color(theme.colors.text_muted)
                .child(concat!("Versión ", env!("CARGO_PKG_VERSION"))),
        )
}

impl AppShell {
    pub fn help_window(&self) -> Option<AnyWindowHandle> {
        self.help_window
    }

    pub fn open_help(&mut self, cx: &mut Context<Self>) {
        let shell = cx.entity();
        // The new window draws with the shell, which is busy until this ends.
        cx.defer(move |cx| {
            let open: Option<AnyWindowHandle> = shell.read(cx).help_window;
            if open.is_some_and(|window| window.update(cx, |_, window, _| window.activate_window()).is_ok()) {
                return;
            }
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(600.), px(680.)), cx))),
                window_decorations: Some(WindowDecorations::Client),
                titlebar: Some(TitlebarOptions { title: Some("Ayuda - rustdian".into()), appears_transparent: true, ..Default::default() }),
                app_id: Some("rustdian".into()),
                ..Default::default()
            };
            let view = shell.clone();
            let opened = cx.open_window(options, |_, cx| {
                cx.new(|cx| HelpWindow { _shell_changes: cx.observe(&view, |_, _, cx| cx.notify()), shell: view.clone() })
            });
            shell.update(cx, |shell, cx| match opened {
                Ok(window) => shell.help_window = Some(window.into()),
                Err(error) => shell.notice(format!("No se pudo abrir la ventana de ayuda: {error:#}"), cx),
            });
        });
    }

    /// A vault to try things in, new each time.
    pub(super) fn open_sandbox(&mut self, cx: &mut Context<Self>) {
        const NOTES: [(&str, &str); 3] = [
            ("Empezá acá.md", include_str!("../sandbox/start.md")),
            ("Formato.md", include_str!("../sandbox/format.md")),
            ("Vínculos.md", include_str!("../sandbox/links.md")),
        ];
        let written = private_folder("rustdian-sandbox").and_then(|root| {
            NOTES.iter().try_for_each(|(name, text)| std::fs::write(root.join(name), text))?;
            Ok(root)
        });
        match written {
            Ok(root) => {
                self.open_vault_path(root, false, cx);
            }
            Err(error) => self.notice(format!("No se pudo crear la bóveda de prueba: {error}"), cx),
        }
    }

    pub(super) fn show_debug_info(&mut self, cx: &mut Context<Self>) {
        self.close_all_popups();
        let settings = &self.config.settings;
        let mut text = String::from("SYSTEM INFO:\n");
        let system = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        let mode = match cx.global::<AppTheme>().mode {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        };
        for (name, value) in [
            ("rustdian version", env!("CARGO_PKG_VERSION").to_owned()),
            ("Operating system", format!("{} {} {}", std::env::consts::OS, std::env::consts::ARCH, system.trim())),
            ("Language", "es".to_owned()),
            ("Live preview", if settings.open_in_source { "off" } else { "on" }.to_owned()),
            ("Base theme", mode.to_owned()),
        ] {
            let _ = writeln!(text, "\t{name}: {value}");
        }
        text.push_str("\nRECOMMENDATIONS:\n\tnone\n");
        self.debug_info = Some(text);
        cx.notify();
    }

    pub(super) fn render_debug_info(&self, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = self.debug_info.clone()?;
        let colors = &theme.colors;
        let copied = text.clone();
        let close = |shell: &mut Self, cx: &mut Context<Self>| {
            shell.debug_info = None;
            cx.notify();
        };
        let card = dialog_card("debug-info", theme)
            .child(close_button("debug-close", theme).on_click(cx.listener(move |shell, _, _, cx| close(shell, cx))))
            .child(div().mb(px(11.25)).font_weight(FontWeight::SEMIBOLD).child("Información de depuración"))
            .child(
                // shortcut: the text can only be copied whole, make it a field if parts are wanted.
                div()
                    .relative()
                    .h(px(430.))
                    .mb(px(4.5))
                    .rounded(px(5.))
                    .bg(colors.background_modifier_form_field)
                    .child(ring(px(2.), px(5.), colors.background_modifier_border_focus))
                    .child(
                        div()
                            .id("debug-text")
                            .font_family(theme.typography.font_monospace.clone())
                            .size_full()
                            .px(px(8.))
                            .py(px(4.))
                            .text_size(px(13.))
                            .line_height(px(16.9))
                            .child(text.replace('\t', "    "))
                            .scrollable(&scroll_handle("debug-text", cx), theme),
                    ),
            )
            .child(
                div()
                    .mt(px(22.5))
                    .flex()
                    .gap(px(8.))
                    .child(dialog_button("debug-copy", "Copiar al portapapeles", ButtonKind::Normal, false, theme).on_click(cx.listener(
                        move |shell, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                            shell.notice("Copiado al portapapeles.", cx);
                        },
                    )))
                    .child(div().flex_1())
                    .child(dialog_button("debug-sandbox", "Bóveda de prueba", ButtonKind::Normal, false, theme).on_click(cx.listener(
                        move |shell, _, _, cx| {
                            close(shell, cx);
                            shell.open_sandbox(cx);
                        },
                    )))
                    .child(
                        dialog_button("debug-done", "Listo", ButtonKind::Normal, false, theme)
                            .on_click(cx.listener(move |shell, _, _, cx| close(shell, cx))),
                    ),
            );
        let backdrop = dialog_backdrop("debug-backdrop", card, theme)
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| close(shell, cx)));
        Some(deferred(backdrop).with_priority(3).into_any_element())
    }
}

/// An empty folder that only this user can write to, without following a link left in its place.
fn private_folder(name: &str) -> std::io::Result<PathBuf> {
    let root = rustdian_core::default_config_path().parent().map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir).join(name);
    match std::fs::symlink_metadata(&root) {
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(&root)?,
        Ok(_) => std::fs::remove_file(&root)?,
        Err(_) => {}
    }
    std::fs::create_dir_all(&root)?;
    Ok(root)
}
