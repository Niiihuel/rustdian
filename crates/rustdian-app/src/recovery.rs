//! Old versions of the notes and the window to go back to them (Fase 6 spec, "Recuperación de archivos").

use std::sync::MutexGuard;

use chrono::{DateTime, Local};
use gpui::{ClipboardItem, ScrollHandle, anchored, deferred};
use rustdian_core::changes::{ChangedLine, changed_lines};
use rustdian_core::snapshots::{Snapshot, Snapshots};

use super::daily::format_date;
use super::dialogs::{ButtonKind, close_button, dialog_backdrop, dialog_button, dialog_card};
use super::*;
use crate::graph_view::toggle;
use crate::text_field::{FieldKey, FieldText, TextField};

const PLUGIN: &str = "file-recovery";
const RETRY: Duration = Duration::from_secs(60);
const RETRIES_PER_HOUR: usize = 60;
const MOST_NAMES: usize = 100;

#[derive(Default)]
pub(super) struct Recovery {
    kept: Option<Arc<Mutex<Snapshots>>>,
    /// Notes that changed again too soon.
    waiting: HashSet<PathBuf>,
    window: Option<RecoveryWindow>,
}

struct RecoveryWindow {
    in_settings: bool,
    paths: Vec<String>,
    search: TextField,
    /// The list under the search box, with this row selected.
    offer: Option<usize>,
    offer_scroll: ScrollHandle,
    path: Option<String>,
    versions: Vec<Snapshot>,
    selected: usize,
    focus: Focus,
    list_scroll: ScrollHandle,
    text_scroll: ScrollHandle,
    changes: bool,
    switched: bool,
    /// The comparison on screen.
    lines: Vec<ChangedLine>,
}

#[derive(Clone, Copy, PartialEq)]
enum Focus {
    Search,
    /// A version, and whether the keys took the focus there.
    Version(usize, bool),
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn locked(kept: &Mutex<Snapshots>) -> MutexGuard<'_, Snapshots> {
    kept.lock().unwrap_or_else(|error| error.into_inner())
}

fn without_extension(path: &str) -> &str {
    path.strip_suffix(".md").unwrap_or(path)
}

/// The comparison has tabs of eight, twice those of the text.
fn wide_tabs(text: &str) -> String {
    text.replace('\t', "        ")
}

fn size_text(text: &str) -> String {
    let size = text.encode_utf16().count();
    match size {
        0..1024 => format!("{size} B"),
        1024..1_048_576 => format!("{:.2} KB", size as f64 / 1024.),
        _ => format!("{:.2} MB", size as f64 / 1_048_576.),
    }
}

/// How long ago something was, as Obsidian says it.
pub(super) fn time_ago(milliseconds: i64) -> String {
    format!("hace {}", how_long(milliseconds.max(0)))
}

/// A length of time in words.
pub(super) fn how_long(milliseconds: i64) -> String {
    let rounded = |unit: f64| (milliseconds.abs() as f64 / 1000. / unit).round() as i64;
    let (seconds, minutes, hours, days) = (rounded(1.), rounded(60.), rounded(3600.), rounded(86400.));
    let (months, years) = (rounded(2_629_746.), rounded(31_556_952.));
    match () {
        _ if seconds < 45 => "unos segundos".into(),
        _ if minutes <= 1 => "un minuto".into(),
        _ if minutes < 45 => format!("{minutes} minutos"),
        _ if hours <= 1 => "una hora".into(),
        _ if hours < 22 => format!("{hours} horas"),
        _ if days <= 1 => "un día".into(),
        _ if days < 26 => format!("{days} días"),
        _ if months <= 1 => "un mes".into(),
        _ if months < 11 => format!("{months} meses"),
        _ if years <= 1 => "un año".into(),
        _ => format!("{years} años"),
    }
}

impl RecoveryWindow {
    fn names(&self) -> Vec<&String> {
        let typed = self.search.text().to_lowercase();
        self.paths.iter().filter(|path| path.to_lowercase().contains(&typed)).take(MOST_NAMES).collect()
    }

    fn select(&mut self, at: usize) {
        self.selected = at;
        self.text_scroll = ScrollHandle::new();
        self.compare();
    }

    fn compare(&mut self) {
        self.lines = match self.versions.get(self.selected).filter(|_| self.changes) {
            Some(version) => changed_lines(self.versions.get(self.selected + 1).map_or("", |older| &older.text), &version.text),
            None => Vec::new(),
        };
    }
}

impl AppShell {
    /// Minutes between two snapshots of a note and days they last.
    fn recovery_limits(&self) -> (f64, f64) {
        let number = |key, least: f64, default| {
            self.plugin_text(PLUGIN, key).and_then(|text| text.parse::<f64>().ok()).filter(|number| *number >= least).unwrap_or(default)
        };
        (number("intervalMinutes", 0., 5.), number("keepDays", 1., 7.))
    }

    /// Starts with the vault that was just opened.
    pub(super) fn start_recovery(&mut self, cx: &mut Context<Self>) {
        self.recovery = Recovery::default();
        let Some(vault) = self.explorer.vault_root.clone() else { return };
        let folder = rustdian_core::default_config_path().with_file_name("snapshots");
        let (_, days) = self.recovery_limits();
        let generation = self.watcher_gen;
        cx.spawn(async move |shell, cx| {
            let opened = cx.background_executor().spawn(async move { Snapshots::open(&folder, &vault, now(), days) }).await;
            let started = shell.update(cx, |shell, cx| match opened {
                _ if shell.watcher_gen != generation => false,
                Ok(kept) => {
                    shell.recovery.kept = Some(Arc::new(Mutex::new(kept)));
                    for path in std::mem::take(&mut shell.recovery.waiting) {
                        shell.note_changed(path, cx);
                    }
                    true
                }
                Err(error) => {
                    shell.notice(format!("No se pudieron abrir las capturas: {error}"), cx);
                    false
                }
            });
            if !started.unwrap_or(false) {
                return;
            }
            for round in 1.. {
                cx.background_executor().timer(RETRY).await;
                let going = shell.update(cx, |shell, cx| {
                    if shell.watcher_gen != generation {
                        return false;
                    }
                    for path in std::mem::take(&mut shell.recovery.waiting) {
                        shell.note_changed(path, cx);
                    }
                    if round % RETRIES_PER_HOUR == 0 && let Some(kept) = shell.recovery.kept.clone() {
                        let (_, days) = shell.recovery_limits();
                        cx.background_executor().spawn(async move {
                            if let Err(error) = locked(&kept).forget_old(now(), days) {
                                eprintln!("Advertencia: no se pudieron borrar las capturas vencidas: {error}");
                            }
                        }).detach();
                    }
                    true
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Keeps the text a note has on disk, or waits if the last one is recent.
    pub(super) fn note_changed(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !self.plugin_on(PLUGIN) || !is_markdown_file(&path) {
            return;
        }
        let Some(name) = self.vault_path(&path) else { return };
        let Some(kept) = self.recovery.kept.clone() else {
            self.recovery.waiting.insert(path);
            return;
        };
        let (minutes, _) = self.recovery_limits();
        cx.spawn(async move |shell, cx| {
            let file = path.clone();
            let kept = cx.background_executor().spawn(async move {
                let mut kept = locked(&kept);
                if kept.is_recent(&name, now(), minutes) {
                    return Ok(false);
                }
                // It may have been moved or deleted meanwhile.
                let Ok(text) = std::fs::read_to_string(&file) else { return Ok(true) };
                kept.keep(&name, &text, now()).map(|_| true)
            });
            let kept = kept.await;
            let _ = shell.update(cx, |shell, _| match kept {
                Ok(true) => {}
                Ok(false) => {
                    shell.recovery.waiting.insert(path);
                }
                Err(error) => eprintln!("Advertencia: no se pudo guardar la captura: {error}"),
            });
        })
        .detach();
    }

    pub(super) fn open_recovery(&mut self, in_settings: bool, cx: &mut Context<Self>) {
        let Some(kept) = &self.recovery.kept else { return };
        let paths = locked(kept).paths();
        self.close_all_popups();
        self.recovery.window = Some(RecoveryWindow {
            in_settings,
            paths,
            search: TextField::default(),
            offer: None,
            offer_scroll: ScrollHandle::new(),
            path: None,
            versions: Vec::new(),
            selected: 0,
            focus: Focus::Search,
            list_scroll: ScrollHandle::new(),
            text_scroll: ScrollHandle::new(),
            changes: false,
            switched: false,
            lines: Vec::new(),
        });
        let note = self.layout.active_file_path().filter(|path| !in_settings && is_markdown_file(path));
        match note.and_then(|path| self.vault_path(path)) {
            Some(note) => self.show_versions(note, cx),
            None => self.focus_recovery_search(cx),
        }
        self.take_focus = !in_settings;
        self.reset_caret_blink(cx);
        cx.notify();
    }

    pub(super) fn recovery_open(&self, in_settings: bool) -> bool {
        self.recovery.window.as_ref().is_some_and(|window| window.in_settings == in_settings)
    }

    pub(super) fn close_recovery(&mut self, cx: &mut Context<Self>) {
        self.recovery.window = None;
        cx.notify();
    }

    fn focus_recovery_search(&mut self, cx: &mut Context<Self>) {
        let Some(window) = &mut self.recovery.window else { return };
        if window.focus != Focus::Search || window.offer.is_none() {
            window.focus = Focus::Search;
            window.offer = Some(0);
            window.offer_scroll = ScrollHandle::new();
        }
        self.reset_caret_blink(cx);
        cx.notify();
    }

    fn show_versions(&mut self, path: String, cx: &mut Context<Self>) {
        let (Some(kept), Some(window)) = (&self.recovery.kept, &mut self.recovery.window) else { return };
        let versions = locked(kept).versions(&path);
        window.search = TextField::new(without_extension(&path));
        window.offer = None;
        window.path = Some(path);
        window.focus = Focus::Version(0, false);
        window.list_scroll = ScrollHandle::new();
        window.versions = Vec::new();
        match versions {
            Ok(versions) => window.versions = versions,
            Err(error) => self.notice(format!("No se pudieron leer las capturas: {error}"), cx),
        }
        if let Some(window) = &mut self.recovery.window {
            window.select(0);
        }
        cx.notify();
    }

    fn restore_version(&mut self, cx: &mut Context<Self>) {
        let Some(window) = &self.recovery.window else { return };
        let (Some(version), Some(root)) = (window.versions.get(window.selected).cloned(), self.explorer.vault_root.clone()) else { return };
        let Some(file) = inside(&root, &version.path) else { return };
        // What is being written in another note is not this one's to lose.
        if !self.save_open_notes(cx) {
            return;
        }
        let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&file, &version.text));
        if let Err(error) = written {
            return self.notice(format!("No se pudo restaurar la versión: {error}"), cx);
        }
        self.layout.reload_file(&file, &version.text);
        let now = now();
        if let Some(kept) = &self.recovery.kept
            && let Err(error) = locked(kept).add(&version.path, &version.text, now)
        {
            eprintln!("Advertencia: no se pudo guardar la captura: {error}");
        }
        self.notice(format!("Se ha restaurado exitosamente la versión del {}", time_ago(now - version.time)), cx);
        self.refresh_explorer_tree(cx);
        self.show_versions(version.path, cx);
    }

    pub(super) fn clear_snapshots(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = &self.recovery.kept else { return };
        let cleared = locked(kept).clear();
        match cleared {
            Ok(()) => self.notice("Capturas limpiadas.", cx),
            Err(error) => self.notice(format!("No se pudieron limpiar las capturas: {error}"), cx),
        }
    }

    pub(super) fn handle_recovery_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(window) = &mut self.recovery.window else { return };
        let key = event.keystroke.key.as_str();
        let count = window.names().len();
        cx.notify();
        match (window.focus, key) {
            (_, "escape") if window.offer.is_some() && count > 0 => window.offer = None,
            (_, "escape") => self.close_recovery(cx),
            (Focus::Search, "up" | "down") if window.offer.is_some() && count > 0 => {
                let step = if key == "down" { 1 } else { count - 1 };
                let at = (window.offer.unwrap_or(0) + step) % count;
                window.offer = Some(at);
                window.offer_scroll.scroll_to_item(at);
            }
            (Focus::Search, "enter") => {
                let chosen = window.offer.and_then(|at| window.names().get(at).map(|name| name.to_string()));
                if let Some(chosen) = chosen {
                    self.show_versions(chosen, cx);
                }
            }
            (Focus::Search, "down") if !window.versions.is_empty() => window.focus = Focus::Version(0, true),
            (Focus::Search, _) => {
                if window.search.key(event, cx) == FieldKey::Changed {
                    window.offer = Some(0);
                    window.offer_scroll.scroll_to_item(0);
                }
                self.reset_caret_blink(cx);
            }
            (Focus::Version(0, _), "up") => self.focus_recovery_search(cx),
            (Focus::Version(at, _), "up" | "down") => {
                let at = if key == "up" { at - 1 } else { at + 1 };
                if at < window.versions.len() {
                    window.focus = Focus::Version(at, true);
                    window.list_scroll.scroll_to_item(at);
                }
            }
            (Focus::Version(at, _), "enter") if at < window.versions.len() => window.select(at),
            _ => {}
        }
    }

    pub(super) fn render_recovery(&self, in_settings: bool, viewport: gpui::Size<Pixels>, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let window = self.recovery.window.as_ref().filter(|window| window.in_settings == in_settings)?;
        let colors = &theme.colors;
        let version = window.versions.get(window.selected);
        let empty = if window.paths.is_empty() { "No se encontraron capturas." } else { "Por favor seleccione un archivo a la izquierda para ver sus capturas." };
        let content = match version {
            Some(version) => self.render_version(window, version, theme, cx),
            None => div().flex_1().min_w_0().pt(px(15.)).child(div().p(px(24.)).text_center().child(empty)).into_any_element(),
        };
        let card = dialog_card("recovery", theme)
            .font_family(theme.typography.font_interface.clone())
            .flex_row()
            .w((viewport.width * 0.9).min(px(1100.)))
            .h((viewport.height * 0.85).min(px(1000.)))
            .p(px(0.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(px(250.))
                    .h_full()
                    .rounded_l(theme.radius.l - px(1.))
                    .border_r_1()
                    .border_color(colors.background_modifier_border)
                    .bg(colors.background_secondary)
                    .child(self.render_recovery_search(window, theme, cx))
                    .child(self.render_versions(window, theme, cx)),
            )
            .child(content)
            .child(close_button("recovery-close", theme).on_click(cx.listener(|shell, _, _, cx| shell.close_recovery(cx))));
        let backdrop = dialog_backdrop("recovery-backdrop", card, theme).on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| {
            cx.stop_propagation();
            shell.close_recovery(cx);
        }));
        // Not deferred: the list of names is, and GPUI does not nest them.
        Some(backdrop.into_any_element())
    }

    fn render_recovery_search(&self, window: &RecoveryWindow, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let focused = window.focus == Focus::Search;
        let hover = colors.background_modifier_border_hover;
        let shell = cx.entity();
        let text = FieldText {
            id: "recovery-search-text".into(),
            field: window.search.clone(),
            placeholder: "Elegir un archivo...".into(),
            focused,
            caret_visible: self.caret_visible,
            placeholder_color: colors.text_faint,
            caret_color: colors.caret_color,
            selection_color: colors.selection_background,
            on_press: Rc::new(move |at, extend, clicks, _, cx| {
                shell.update(cx, |shell, cx| {
                    shell.focus_recovery_search(cx);
                    if let Some(window) = &mut shell.recovery.window {
                        window.search.press(at, extend, clicks);
                    }
                })
            }),
        };
        div()
            .id("recovery-search")
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(30.))
            .mt(px(8.))
            .mx(px(8.))
            .pl(px(29.))
            .pr(px(27.))
            .rounded(px(5.))
            .bg(colors.background_modifier_form_field)
            .border_1()
            .border_color(if focused { colors.background_modifier_border_focus } else { colors.background_modifier_border })
            .when(!focused, |el| el.hover(move |el| el.border_color(hover)))
            .cursor_text()
            .text_size(px(13.))
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| {
                cx.stop_propagation();
                shell.focus_recovery_search(cx);
            }))
            .when(focused, |el| el.child(ring(px(3.), px(5.), colors.background_modifier_border_focus).border(px(2.))))
            .child(div().absolute().left(px(7.)).child(obsidian_icon(ObsidianIcon::Search, px(16.), colors.text_muted)))
            .child(text)
            .when(!window.search.text().is_empty(), |el| {
                el.child(clear_button("recovery-clear", theme).on_click(cx.listener(|shell, _, _, cx| {
                    if let Some(window) = &mut shell.recovery.window {
                        window.search = TextField::default();
                    }
                    shell.focus_recovery_search(cx);
                })))
            })
            .children(self.render_recovery_names(window, theme, cx).filter(|_| focused))
            .into_any_element()
    }

    /// The notes to choose from, under the search box.
    fn render_recovery_names(&self, window: &RecoveryWindow, theme: &AppTheme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selected = window.offer?;
        let names = window.names();
        if names.is_empty() {
            return None;
        }
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let rows = names.into_iter().enumerate().map(|(at, name)| {
            let path = name.clone();
            div()
                .id(("recovery-name", at))
                .flex_none()
                .mb(px(1.))
                .py(px(6.))
                .px(px(12.))
                .rounded(theme.radius.s)
                .when(at == selected, |el| el.bg(hover))
                .child(SharedString::from(without_extension(name).to_owned()))
                .on_mouse_move(cx.listener(move |shell, _, _, cx| {
                    if let Some(offer) = shell.recovery.window.as_mut().and_then(|window| window.offer.as_mut()).filter(|offer| **offer != at) {
                        *offer = at;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |shell, _, _, cx| shell.show_versions(path.clone(), cx)))
        });
        let list = div()
            .id("recovery-names")
            .occlude()
            .flex()
            .flex_col()
            .max_w(px(500.))
            .max_h(px(300.))
            .p(px(6.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .shadow(theme.shadow_s())
            .text_size(px(15.))
            .line_height(px(19.5))
            .cursor_default()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|shell, _, _, cx| {
                if let Some(window) = &mut shell.recovery.window {
                    window.offer = None;
                    cx.notify();
                }
            }))
            .children(rows)
            .scrollable(&window.offer_scroll, theme);
        let list = deferred(anchored().snap_to_window().child(list)).with_priority(4);
        Some(div().absolute().left(px(-1.)).top(px(34.)).child(list).into_any_element())
    }

    fn render_versions(&self, window: &RecoveryWindow, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let last = window.versions.len().saturating_sub(1);
        let rows = window.versions.iter().enumerate().map(|(at, version)| {
            let active = at == window.selected;
            let date: DateTime<Local> = DateTime::from_timestamp_millis(version.time).unwrap_or_default().into();
            div()
                .id(("recovery-version", at))
                .relative()
                .flex_none()
                .p(px(8.))
                .when(at != last, |el| el.mb(px(4.)))
                .rounded(theme.radius.s)
                .text_size(px(13.))
                .line_height(px(16.9))
                .map(|el| if active { el.bg(colors.interactive_accent).text_color(colors.text_on_accent) } else { el.hover(move |el| el.bg(hover)) })
                .when(window.focus == Focus::Version(at, true), |el| el.child(ring(px(2.), theme.radius.s, colors.background_modifier_border_focus)))
                .child(format_date(date, "ddd, D [de] MMM [de] YYYY H:mm"))
                .child(
                    div()
                        .text_size(px(10.4))
                        .line_height(px(13.52))
                        .text_color(if active { colors.text_on_accent.opacity(0.8) } else { colors.text_muted })
                        .child(size_text(&version.text)),
                )
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if let Some(window) = &mut shell.recovery.window {
                        window.select(at);
                        window.focus = Focus::Version(at, false);
                        cx.notify();
                    }
                }))
        });
        div()
            .id("recovery-versions")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p(px(8.))
            .children(rows)
            .scrollable(&window.list_scroll, theme)
            .into_any_element()
    }

    fn render_version(&self, window: &RecoveryWindow, version: &Snapshot, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let name = SharedString::from(without_extension(&version.path).to_owned());
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(47.))
            .pl(px(16.))
            .pr(px(40.))
            .border_b_1()
            .border_color(colors.background_modifier_border)
            .child(div().flex_1().min_w_0().h(px(19.5)).child(fit_text(name)))
            .child(
                div()
                    .id("recovery-changes")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .ml(px(12.))
                    .mr(px(16.))
                    .child("Mostrar cambios")
                    .child(toggle("recovery-changes-toggle", window.changes, window.switched, theme))
                    .on_click(cx.listener(|shell, _, _, cx| {
                        if let Some(window) = &mut shell.recovery.window {
                            (window.changes, window.switched) = (!window.changes, true);
                            window.text_scroll = ScrollHandle::new();
                            window.compare();
                            cx.notify();
                        }
                    })),
            )
            .child(dialog_button("recovery-copy", "Copiar", ButtonKind::Normal, false, theme).mr(px(4.)).on_click(cx.listener(|shell, _, _, cx| {
                let version = shell.recovery.window.as_ref().and_then(|window| window.versions.get(window.selected));
                if let Some(version) = version {
                    cx.write_to_clipboard(ClipboardItem::new_string(version.text.clone()));
                    shell.notice("Copiado a su portapapeles", cx);
                }
            })))
            .child(dialog_button("recovery-restore", "Restaurar esta versión", ButtonKind::Normal, false, theme).on_click(cx.listener(|shell, _, _, cx| shell.restore_version(cx))));
        let text = div().id("recovery-text").flex_1().min_h_0().p(px(24.)).rounded_br(theme.radius.l - px(1.));
        let text = if window.changes {
            // One background for each run of lines: at half pixels, one per line would leave seams.
            let color = |line: &ChangedLine| match line {
                ChangedLine::Old(_) => Some(colors.background_modifier_error),
                ChangedLine::New(_) => Some(colors.background_modifier_success),
                _ => None,
            };
            let mut at = 0;
            let runs = window.lines.chunk_by(|line, next| color(line) == color(next)).map(|run| {
                let start = at;
                at += run.len();
                let lines = run.iter().zip(start..).map(|(line, at)| self.render_changed_line(at, line, theme, cx)).collect::<Vec<_>>();
                div().flex_none().children(lines).when_some(color(&run[0]), |el, color| el.bg(color.opacity(0.2)))
            });
            let runs = runs.collect::<Vec<_>>();
            text.text_size(px(15.)).line_height(px(19.5)).children(runs)
        } else {
            // shortcut: the text cannot be selected with the mouse, "Copiar" takes all of it; draw it with an editor if a part is needed.
            text.bg(colors.background_modifier_form_field)
                .font_family(theme.typography.font_text.clone())
                .text_size(theme.typography.text_size)
                .line_height(theme.typography.text_size * 1.3)
                .child(SharedString::from(version.text.clone()))
        };
        div().flex().flex_col().flex_1().min_w_0().child(bar).child(text.scrollable(&window.text_scroll, theme)).into_any_element()
    }

    fn render_changed_line(&self, at: usize, line: &ChangedLine, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let row = || div().w_full().min_h(px(19.5)).px(px(8.));
        let (parts, color) = match line {
            ChangedLine::Same(text) => return row().child(SharedString::from(wide_tabs(text))).into_any_element(),
            ChangedLine::Folded(lines) => {
                let accent = colors.text_accent;
                return div()
                    .id(("recovery-folded", at))
                    .my(px(8.))
                    .text_center()
                    .text_size(px(13.))
                    .line_height(px(16.9))
                    .text_color(colors.text_muted)
                    .cursor_pointer()
                    .hover(move |el| el.text_color(accent))
                    .child(format!("{} lines folded", lines.len()))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        let Some(window) = &mut shell.recovery.window else { return };
                        if let Some(ChangedLine::Folded(lines)) = window.lines.get_mut(at) {
                            let lines = std::mem::take(lines);
                            window.lines.splice(at..=at, lines.into_iter().map(ChangedLine::Same));
                            cx.notify();
                        }
                    }))
                    .into_any_element();
            }
            ChangedLine::Old(parts) => (parts, colors.background_modifier_error),
            ChangedLine::New(parts) => (parts, colors.background_modifier_success),
        };
        let mark = gpui::HighlightStyle { background_color: Some(color.opacity(0.4)), ..Default::default() };
        let mut text = String::new();
        let mut marks = Vec::new();
        for (changed, part) in parts {
            let start = text.len();
            text += &wide_tabs(part);
            if *changed {
                marks.push((start..text.len(), mark));
            }
        }
        row().child(gpui::StyledText::new(text).with_highlights(marks)).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_ages_read_as_in_the_original() {
        assert_eq!((size_text("año"), size_text(&"a".repeat(1536))), ("3 B".into(), "1.50 KB".into()));
        let ago = |seconds: i64| time_ago(seconds * 1000);
        assert_eq!([ago(44), ago(45), ago(150), ago(3000), ago(7300), ago(90_000), ago(260_000), ago(40 * 86400), ago(100 * 86400), ago(400 * 86400), ago(800 * 86400)], [
            "hace unos segundos", "hace un minuto", "hace 3 minutos", "hace una hora", "hace 2 horas", "hace un día", "hace 3 días",
            "hace un mes", "hace 3 meses", "hace un año", "hace 2 años",
        ]);
    }
}
