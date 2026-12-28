//! Which attachments of a deleted note go with it (Fase 6 spec, "Adjuntos sin uso").

use std::collections::BTreeMap;

use gpui::{ObjectFit, StyledImage, img, linear_color_stop, linear_gradient, relative};
use rustdian_core::is_image_file;

use super::*;
use dialogs::{ButtonKind, Question, check_box, close_button, dialog_button, dialog_card};

/// Inside its border and margins.
const WIDTH: Pixels = px(526.);
const LEVEL: Pixels = px(17.);
const TREE: &str = "Árbol de archivos";
const GALLERY: &str = "Galería";

pub(super) struct Orphans {
    /// The chosen ones go too.
    pub files: Vec<(PathBuf, bool)>,
    gallery: bool,
}

impl Orphans {
    pub fn new(files: Vec<PathBuf>) -> Self {
        Self { files: files.into_iter().map(|file| (file, true)).collect(), gallery: false }
    }

    pub fn chosen(self) -> Vec<PathBuf> {
        self.files.into_iter().filter(|(_, chosen)| *chosen).map(|(file, _)| file).collect()
    }

    fn all_in(&self, path: &Path) -> bool {
        self.files.iter().filter(|(file, _)| file.starts_with(path)).all(|(_, chosen)| *chosen)
    }

    /// A folder takes everything inside with it, also when only a part was chosen.
    fn toggle(&mut self, path: &Path) {
        let chosen = !self.all_in(path);
        self.files.iter_mut().filter(|(file, _)| file.starts_with(path)).for_each(|(_, mark)| *mark = chosen);
    }

    /// What is right inside a folder, with folders first and by name.
    fn inside(&self, folder: &Path) -> Vec<(PathBuf, bool)> {
        let mut found = BTreeMap::new();
        for (file, _) in &self.files {
            let Some(name) = file.strip_prefix(folder).ok().and_then(|rest| rest.iter().next()) else { continue };
            let path = folder.join(name);
            found.insert((path == *file, name.to_string_lossy().to_lowercase(), path), ());
        }
        found.into_keys().map(|(is_file, _, path)| (path, is_file)).collect()
    }
}

impl AppShell {
    fn change_orphans(&mut self, change: impl FnOnce(&mut Orphans), cx: &mut Context<Self>) {
        if let Some(Question::Orphans(orphans)) = self.dialog.as_mut().map(|dialog| &mut dialog.question) {
            change(orphans);
        }
        cx.notify();
    }

    pub(super) fn render_orphans(&self, orphans: &Orphans, title: SharedString, text: String, focused: usize, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let ways = [(TREE, ObsidianIcon::List, false), (GALLERY, ObsidianIcon::Image, true)].map(|(label, icon, gallery)| {
            let (active, hover) = (orphans.gallery == gallery, colors.background_modifier_hover);
            let button = div()
                .id(label)
                .group(ICON_GROUP)
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(24.))
                .rounded(theme.radius.s)
                .cursor_pointer()
                .map(|el| if active { el.bg(colors.background_modifier_active_hover) } else { el.hover(move |el| el.bg(hover)) })
                .child(obsidian_icon(icon, px(16.), if active { colors.icon_color_active } else { colors.icon_color }))
                .on_click(cx.listener(move |shell, _, _, cx| shell.change_orphans(|orphans| orphans.gallery = gallery, cx)));
            let button = button.on_hover(cx.listener(move |shell, over: &bool, _, cx| {
                shell.set_hovered_tooltip(label, *over, cx);
                cx.notify();
            }));
            self.with_tooltip(label, label, TooltipPlacement::Bottom, theme, button)
        });
        let view = match orphans.gallery {
            true => self.orphan_gallery(orphans, theme, cx).into_any_element(),
            false => {
                let root = self.explorer.vault_root.clone().unwrap_or_default();
                div().children(self.orphan_rows(orphans, &root, WIDTH, theme, cx)).into_any_element()
            }
        };
        let scroll = scroll_handle("orphans", cx);
        let buttons = [("Cancelar", ButtonKind::Normal), ("Eliminar", ButtonKind::Danger)].into_iter().enumerate().map(|(at, (label, kind))| {
            dialog_button(("dialog-button", at), label, kind, focused == at, theme).on_click(cx.listener(move |shell, _, _, cx| shell.answer(at, cx)))
        });
        dialog_card("dialog", theme)
            .p_0()
            .max_h(relative(0.85))
            .font_family(theme.typography.font_interface.clone())
            // A press outside does not close this one.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(close_button("dialog-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.answer(usize::MAX, cx))))
            .child(div().flex_none().p(px(16.)).pb(px(26.75)).font_weight(FontWeight::SEMIBOLD).child(title))
            .child(div().flex_none().px(px(16.)).mb(px(15.)).child(text))
            .child(div().flex().flex_none().justify_center().gap(px(4.)).mb(px(8.)).children(ways))
            .child(div().id("orphans").flex_1().min_h(px(200.)).px(px(16.)).mb(px(16.)).text_size(px(13.)).line_height(px(16.9)).child(view).scrollable(&scroll, theme))
            .child(div().flex().flex_none().justify_end().gap(px(8.)).p(px(16.)).border_t_1().border_color(colors.background_modifier_border).children(buttons))
    }

    fn orphan_rows(&self, orphans: &Orphans, folder: &Path, width: Pixels, theme: &AppTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let colors = &theme.colors;
        let row = |(path, is_file): (PathBuf, bool)| {
            let chosen = orphans.all_in(&path);
            let key = format!("orphan:{}", path.display());
            let (toggled, fold) = (path.clone(), key.clone());
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let hover = colors.background_modifier_hover;
            let line = div()
                .id(SharedString::from(key.clone()))
                .group("orphan-row")
                .relative()
                .flex()
                .items_center()
                .h(px(29.33))
                .mb(px(2.))
                .pl(px(24.))
                .pr(px(8.))
                .rounded(theme.radius.m)
                .cursor_pointer()
                .text_color(if chosen { colors.text_normal } else { colors.text_muted })
                .map(|el| if chosen { el.bg(colors.interactive_accent.opacity(0.15)) } else { el.hover(move |el| el.bg(hover)) })
                .when(!is_file, |el| {
                    el.child(
                        div()
                            .id("fold")
                            .absolute()
                            .left(px(4.))
                            .top(px(4.45))
                            .size(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(self.chevron(&key, true, theme))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                cx.stop_propagation();
                                shell.toggle_fold(fold.clone(), cx);
                            })),
                    )
                })
                .child(check_box(chosen, px(15.), theme))
                .child(div().ml(px(6.)).mr(px(4.)).child(obsidian_icon(if is_file { ObsidianIcon::File } else { ObsidianIcon::Folder }, px(16.), colors.text_muted)))
                .child(div().flex_1().min_w_0().child(hover_text("orphan-row", colors.text_normal, || div().child(name.clone()))))
                .on_click(cx.listener(move |shell, _, _, cx| shell.change_orphans(|orphans| orphans.toggle(&toggled), cx)));
            let children = (!is_file).then(|| {
                let rows = self.orphan_rows(orphans, &path, width - LEVEL, theme, cx);
                self.fold(&key, true, Some(width), || {
                    div().flex().flex_col().ml(px(12.)).pl(px(4.)).border_l_1().border_color(colors.indentation_guide_color).children(rows).into_any_element()
                })
            });
            div().child(line).children(children.flatten()).into_any_element()
        };
        orphans.inside(folder).into_iter().map(row).collect()
    }

    fn orphan_gallery(&self, orphans: &Orphans, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Div {
        let colors = &theme.colors;
        let strong = if theme.mode == ThemeMode::Dark { gpui::white() } else { gpui::black() };
        let size = (WIDTH - px(12.)) / 4.;
        div().flex().flex_wrap().gap(px(4.)).children(orphans.files.iter().enumerate().map(|(at, (path, chosen))| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let path = path.clone();
            let inside = match is_image_file(&path) {
                true => img(path.clone()).size_full().object_fit(ObjectFit::Cover).rounded(theme.radius.s).into_any_element(),
                false => div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .size_full()
                    .px(px(8.))
                    .text_color(colors.text_muted)
                    .child(obsidian_icon(ObsidianIcon::File, px(16.), colors.text_muted))
                    .child(div().min_w_0().child(name))
                    .into_any_element(),
            };
            let shade = linear_gradient(0., linear_color_stop(gpui::black().opacity(0.1), 0.), linear_color_stop(gpui::black().opacity(0.), 0.5));
            div()
                .id(("orphan-picture", at))
                .group("orphan-picture")
                .relative()
                .size(size)
                .rounded(theme.radius.s)
                .overflow_hidden()
                .cursor_pointer()
                .bg(colors.background_secondary)
                .child(inside)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(theme.radius.s)
                        .bg(shade)
                        .border_1()
                        .border_color(strong.opacity(0.1))
                        .group_hover("orphan-picture", move |el| el.border_color(strong.opacity(0.15))),
                )
                .child(div().absolute().right(px(8.)).bottom(px(8.)).child(check_box(*chosen, px(18.4), theme).when(!chosen, |el| el.bg(colors.background_primary))))
                .on_click(cx.listener(move |shell, _, _, cx| shell.change_orphans(|orphans| orphans.toggle(&path), cx)))
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_chooses_what_it_holds() {
        let mut orphans = Orphans::new(["/v/b.png", "/v/A/c.png", "/v/A/D/e.png", "/v/a.png"].map(PathBuf::from).into());
        let names = |rows: Vec<(PathBuf, bool)>| rows.into_iter().map(|(path, _)| path.display().to_string()).collect::<Vec<_>>();
        assert_eq!(names(orphans.inside(Path::new("/v"))), ["/v/A", "/v/a.png", "/v/b.png"]);
        assert_eq!(names(orphans.inside(Path::new("/v/A"))), ["/v/A/D", "/v/A/c.png"]);
        orphans.toggle(Path::new("/v/A/c.png"));
        assert!(!orphans.all_in(Path::new("/v/A")) && orphans.all_in(Path::new("/v/A/D")));
        orphans.toggle(Path::new("/v/A"));
        assert!(orphans.all_in(Path::new("/v/A")));
        orphans.toggle(Path::new("/v/A"));
        assert_eq!(names(orphans.chosen().into_iter().map(|path| (path, true)).collect()), ["/v/b.png", "/v/a.png"]);
    }
}
