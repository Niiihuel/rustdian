//! Daily notes, templates and the ribbon (Fase 1 spec, §6).

use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike};
use serde_json::Value;

use super::*;
use super::{popup_menu::MenuItem, prompt::PromptKind};

const MONTHS: [&str; 12] =
    ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const DAYS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
pub(super) const DAY_FORMAT: &str = "YYYY-MM-DD";

/// The parts of a date format, longest first where one starts like another.
const PARTS: [&str; 28] = [
    "YYYY", "YY", "gggg", "MMMM", "MMM", "MM", "M", "DDDD", "Do", "DD", "D", "dddd", "ddd", "d", "HH", "H", "hh", "h", "mm", "m", "ss", "s", "ww",
    "w", "E", "A", "a", "L",
];

/// A date written as the settings of the vault ask, `[text]` as it is.
pub(super) fn format_date(date: DateTime<Local>, format: &str) -> String {
    let short = |name: &str| format!("{}.", name.chars().take(3).collect::<String>());
    let (month, day) = (MONTHS[date.month0() as usize], DAYS[date.weekday().num_days_from_sunday() as usize]);
    let mut out = String::new();
    let mut rest = format;
    while let Some(next) = rest.chars().next() {
        if let Some((text, after)) = rest.strip_prefix('[').and_then(|text| text.split_once(']')) {
            out.push_str(text);
            rest = after;
            continue;
        }
        let Some(part) = PARTS.iter().find(|part| rest.starts_with(**part)) else {
            out.push(next);
            rest = &rest[next.len_utf8()..];
            continue;
        };
        rest = &rest[part.len()..];
        let number = |value: u32| if part.len() == 2 { format!("{value:02}") } else { value.to_string() };
        out.push_str(&match *part {
            "L" => format!("{:02}/{:02}/{:04}", date.day(), date.month(), date.year()),
            "YYYY" => format!("{:04}", date.year()),
            "YY" => format!("{:02}", date.year().rem_euclid(100)),
            "gggg" => date.iso_week().year().to_string(),
            "MMMM" => month.to_owned(),
            "MMM" => short(month),
            "MM" | "M" => number(date.month()),
            "DDDD" => format!("{:03}", date.ordinal()),
            "Do" => format!("{}º", date.day()),
            "DD" | "D" => number(date.day()),
            "dddd" => day.to_owned(),
            "ddd" => short(day),
            "d" => date.weekday().num_days_from_sunday().to_string(),
            "HH" | "H" => number(date.hour()),
            "hh" | "h" => number(date.hour12().1),
            "mm" | "m" => number(date.minute()),
            "ss" | "s" => number(date.second()),
            "ww" | "w" => number(date.iso_week().week()),
            "E" => date.weekday().number_from_monday().to_string(),
            "A" => if date.hour12().0 { "PM" } else { "AM" }.to_owned(),
            _ => if date.hour12().0 { "pm" } else { "am" }.to_owned(),
        });
    }
    out
}

/// A template with its `{{title}}`, `{{date}}` and `{{time}}` written out.
pub(super) fn fill_template(text: &str, title: &str, now: DateTime<Local>, day_format: &str, time_format: &str) -> String {
    fill_variables(text, now, day_format, time_format, |name| (name == "title").then(|| title.to_owned()))
}

/// Writes the variables of a template: the date, the time and those `named`, which gets them in lowercase.
fn fill_variables(text: &str, now: DateTime<Local>, day_format: &str, time_format: &str, named: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let Some(len) = rest[open..].find("}}") else {
            rest = &rest[open..];
            break;
        };
        let inner = &rest[open + 2..open + len];
        let (name, format) = inner.split_once(':').map_or((inner, None), |(name, format)| (name, Some(format)));
        let format = format.filter(|format| !format.is_empty());
        let name = name.to_lowercase();
        match name.as_str() {
            "date" => out.push_str(&format_date(now, format.unwrap_or(day_format))),
            "time" => out.push_str(&format_date(now, format.unwrap_or(time_format))),
            _ => match named(&inner.to_lowercase()) {
                Some(value) => out.push_str(&value),
                None => {
                    // Another one may start inside.
                    out.push('{');
                    rest = &rest[open + 1..];
                    continue;
                }
            },
        }
        rest = &rest[open + len + 2..];
    }
    out + rest
}

impl AppShell {
    /// A text among the settings that Obsidian keeps in the vault for one of its plugins.
    pub(super) fn plugin_text(&self, plugin: &str, key: &str) -> Option<String> {
        let file = self.explorer.vault_root.as_ref()?.join(".obsidian").join(plugin).with_extension("json");
        let options: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        match options.get(key)? {
            Value::Number(number) => Some(number.to_string()),
            Value::Bool(on) => Some(on.to_string()),
            value => value.as_str().map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned),
        }
    }

    /// Changes one of those settings and keeps the rest of the file.
    pub(super) fn write_plugin_text(&self, plugin: &str, key: &str, value: Value) -> std::io::Result<()> {
        let Some(root) = &self.explorer.vault_root else { return Ok(()) };
        let file = root.join(".obsidian").join(plugin).with_extension("json");
        let mut options = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
            Err(error) => return Err(error),
        };
        options.insert(key.into(), value);
        std::fs::create_dir_all(root.join(".obsidian"))?;
        std::fs::write(file, serde_json::to_string_pretty(&options)?)
    }

    /// A path written in those settings, unless it leaves the vault.
    pub(super) fn vault_place(&self, relative: &str) -> Option<PathBuf> {
        let relative = Path::new(relative.trim_matches('/'));
        let inside = relative.components().all(|part| matches!(part, std::path::Component::Normal(_)));
        self.explorer.vault_root.as_ref().filter(|_| inside).map(|root| root.join(relative))
    }

    /// Where daily notes go and how their names are written.
    fn daily_place(&self) -> Option<(PathBuf, String)> {
        let folder = match self.plugin_text("daily-notes", "folder") {
            Some(folder) => self.vault_place(&folder)?,
            None => self.new_note_directory()?,
        };
        Some((folder, self.plugin_text("daily-notes", "format").unwrap_or(DAY_FORMAT.into())))
    }

    fn today_path(&self) -> Option<PathBuf> {
        let (folder, format) = self.daily_place()?;
        let relative = folder.strip_prefix(self.explorer.vault_root.as_ref()?).ok()?.join(format_date(Local::now(), &format) + ".md");
        self.vault_place(relative.to_str()?)
    }

    fn filled(&self, template: &Path, title: &str) -> Option<String> {
        let text = std::fs::read_to_string(template).ok()?;
        let day = self.plugin_text("templates", "dateFormat").unwrap_or(DAY_FORMAT.into());
        let time = self.plugin_text("templates", "timeFormat").unwrap_or("HH:mm".into());
        Some(fill_template(&text, title, Local::now(), &day, &time))
    }

    pub(super) fn open_today(&mut self, cx: &mut Context<Self>) {
        if let Some(folder) = self.plugin_text("daily-notes", "folder")
            && !self.vault_place(&folder).is_some_and(|place| place.is_dir())
        {
            self.notice(format!("Error al crear nota diaria. La carpeta \"{folder}\" no existe."), cx);
            return;
        }
        let Some(path) = self.today_path() else {
            self.notice("La carpeta de las notas diarias no está disponible.", cx);
            return;
        };
        if !path.exists() {
            let title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let mut text = String::new();
            if let Some(template) = self.plugin_text("daily-notes", "template") {
                let template = format!("{}.md", template.trim_end_matches(".md"));
                match self.vault_place(&template).and_then(|file| self.filled(&file, &title)) {
                    Some(filled) => text = filled,
                    None => {
                        self.notice(format!("Error al crear nota diaria. El archivo de plantilla \"{template}\" no existe."), cx);
                        return;
                    }
                }
            }
            if !self.make_note(&path, &text, cx) {
                return;
            }
        }
        self.explorer_open_file(path, false, cx);
    }

    /// Writes a new note, never over another one.
    pub(super) fn make_note(&mut self, path: &Path, text: &str, cx: &mut Context<Self>) -> bool {
        let (forbidden, message) = super::name_edit::FORBIDDEN;
        if path.file_name().is_some_and(|name| name.to_string_lossy().contains(forbidden)) {
            self.notice(message, cx);
            return false;
        }
        let made = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
            std::io::Write::write_all(&mut file, text.as_bytes())
        });
        match &made {
            Ok(()) => self.refresh_explorer_tree(cx),
            Err(error) => self.notice(format!("No se pudo crear la nota: {error}"), cx),
        }
        made.is_ok()
    }

    /// The day of the open note, when it is a daily one.
    fn open_day(&self) -> Option<NaiveDate> {
        let open = self.layout.active_file_path()?;
        self.daily_notes().into_iter().find(|(_, path)| path == open).map(|(day, _)| day)
    }

    /// Every daily note, by day.
    fn daily_notes(&self) -> Vec<(NaiveDate, PathBuf)> {
        // The names of the days around today are written and compared, so any format works.
        // shortcut: only ten years back and one ahead; parse the names if someone goes further.
        let Some((folder, format)) = self.daily_place() else { return Vec::new() };
        let now = Local::now();
        let named = |days: i64| {
            let date = now.checked_add_signed(chrono::Duration::days(days))?;
            Some((date.date_naive(), folder.join(format_date(date, &format) + ".md")))
        };
        let files: HashSet<_> = self.switcher_files.iter().map(|file| file.path.as_path()).collect();
        (-3660..366).filter_map(named).filter(|(_, path)| files.contains(path.as_path())).collect()
    }

    pub(super) fn is_daily(&self) -> bool {
        self.open_day().is_some()
    }

    pub(super) fn step_daily(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(open) = self.open_day() else { return };
        let mut notes = self.daily_notes().into_iter();
        let next = if forward { notes.find(|(day, _)| *day > open) } else { notes.rfind(|(day, _)| *day < open) };
        match next {
            Some((_, path)) => self.explorer_open_file(path, false, cx),
            None if forward => self.notice("No hay nota diaria después de esta.", cx),
            None => self.notice("No hay nota diaria antes de esta.", cx),
        }
    }

    pub(super) fn template_folder(&self) -> Option<PathBuf> {
        self.vault_place(&self.plugin_text("templates", "folder")?)
    }

    pub(super) fn choose_template(&mut self, cx: &mut Context<Self>) {
        if self.template_folder().is_none() {
            self.notice("Error al listar plantillas. No se configuró una carpeta de plantillas.", cx);
            return;
        }
        self.open_prompt(PromptKind::Template, cx);
    }

    pub(super) fn insert_template(&mut self, template: &Path, cx: &mut Context<Self>) {
        let title = self.layout.active_tab().map(|tab| tab.title.to_string()).unwrap_or_default();
        let Some(text) = self.filled(template, &title) else {
            self.notice("No se pudo leer la plantilla.", cx);
            return;
        };
        let Some((id, note)) = self.layout.active_tab().map(|tab| (tab.id, tab.editor.doc.text())) else { return };
        // Its properties join those of the note. When either cannot be read, all of it goes in as text.
        match rustdian_core::knowledge::parse_frontmatter(&text) {
            Ok(Some(header)) if rustdian_core::knowledge::parse_frontmatter(&note).is_ok() => {
                self.insert_in_note(&text[header.span.end..], cx);
                if self.active_tab_is_editable() && !header.properties.is_empty() {
                    self.change_properties(id, cx, |properties| rustdian_core::knowledge::merge_properties(properties, header.properties));
                }
            }
            _ => self.insert_in_note(&text, cx),
        }
    }

    pub(super) fn insert_now(&mut self, time: bool, cx: &mut Context<Self>) {
        let (key, format) = if time { ("timeFormat", "HH:mm") } else { ("dateFormat", DAY_FORMAT) };
        let format = self.plugin_text("templates", key).unwrap_or(format.into());
        self.insert_in_note(&format_date(Local::now(), &format), cx);
    }

    /// The text that goes to another note, inside the template of the composer if there is one.
    pub(super) fn composed(&self, content: &str, from: &Path, into: &Path) -> Result<String, String> {
        let Some(template) = self.plugin_text("note-composer", "template") else { return Ok(content.to_owned()) };
        let file = self.vault_place(&format!("{}.md", template.trim_end_matches(".md")));
        let text = file.and_then(|file| std::fs::read_to_string(file).ok());
        let text = text.ok_or_else(|| format!("Error al recuperar la plantilla: \"{template}\" no encontrada."))?;
        let title = |path: &Path| path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let has_content = text.to_lowercase().contains("{{content}}");
        let text = fill_variables(&text, Local::now(), DAY_FORMAT, "HH:mm", |name| match name {
            "content" => Some(content.to_owned()),
            "fromtitle" => Some(title(from)),
            "newtitle" => Some(title(into)),
            _ => None,
        });
        Ok(if has_content { text } else { format!("{text}\n\n{content}") })
    }

    fn insert_in_note(&mut self, text: &str, cx: &mut Context<Self>) {
        if !self.active_tab_is_editable() {
            return;
        }
        if let Some(tab) = self.layout.active_tab_mut() {
            tab.editor.doc.insert_text(text);
            let id = tab.id;
            self.note_edited(id, cx);
        }
    }

    /// The buttons of the parts that are on, as they were arranged.
    pub(super) fn ribbon_items(&self) -> Vec<RibbonItem> {
        let order = &self.config.settings.ribbon_order;
        let mut items: Vec<_> = RIBBON.into_iter().filter(|(.., command)| command.plugin().is_none_or(|id| self.plugin_on(id))).collect();
        items.sort_by_key(|(label, ..)| order.iter().position(|name| name == label).unwrap_or(usize::MAX));
        items
    }

    /// `.workspace-ribbon.mod-left`
    pub(super) fn render_ribbon(&self, theme: &AppTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = &theme.colors;
        let hover = colors.background_modifier_hover;
        let open = self.layout.left_sidebar_open;
        let button = |id: &'static str| {
            div()
                .id(id)
                .group(ICON_GROUP)
                .flex()
                .items_center()
                .justify_center()
                .w(px(28.))
                .h(px(24.))
                .rounded(theme.shell.clickable_icon_radius)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
        };
        let toggle = if open { ObsidianIcon::SidebarToggleLeftOpen } else { ObsidianIcon::SidebarToggleLeftCollapsed };
        let hidden = &self.config.settings.hidden_ribbon;
        let actions = self.ribbon_items().into_iter().filter(|(label, ..)| !hidden.iter().any(|name| name == label)).map(|(label, icon, command)| {
            let action = button(label)
                .on_hover(cx.listener(move |shell, hovered, _, cx| shell.set_hovered_tooltip(label, *hovered, cx)))
                .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                    let note = matches!(command, CommandId::OpenToday | CommandId::OpenRandom | CommandId::NewUnique | CommandId::NewCanvas);
                    if note && event.modifiers().secondary() {
                        shell.layout.new_tab_beside(shell.layout.active_group_id);
                    }
                    shell.execute_command(command, cx);
                }))
                .child(obsidian_icon(icon, theme.shell.icon_s, colors.icon_color));
            self.with_tooltip(label, label, TooltipPlacement::Right, theme, action)
        });
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(theme.shell.ribbon_width)
            .h_full()
            .bg(if open { colors.background_secondary } else { colors.ribbon_background_collapsed })
            .border_r(theme.shell.divider_width)
            .border_color(colors.divider_color)
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .h(theme.shell.header_height)
                    .pl(px(8.))
                    .pt(px(8.))
                    .bg(colors.background_secondary)
                    .border_b(theme.shell.divider_width)
                    .border_color(colors.divider_color)
                    .child(
                        button("ribbon-toggle-left-sidebar")
                            .on_click(cx.listener(|shell, _, _, cx| shell.toggle_left_sidebar(cx)))
                            .child(obsidian_icon(toggle, theme.shell.icon_m, colors.icon_color)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .pt(px(8.))
                    .gap(px(6.))
                    .on_mouse_down(MouseButton::Right, cx.listener(|shell, event: &MouseDownEvent, _, cx| shell.show_ribbon_menu(event.position, cx)))
                    .children(actions),
            )
    }

    fn show_ribbon_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let hidden = &self.config.settings.hidden_ribbon;
        let mut items: Vec<_> = self
            .ribbon_items()
            .into_iter()
            .map(|(label, icon, _)| {
                let item = MenuItem::new(label, Some(icon), move |shell, _, cx| {
                    shell.change_settings(cx, |settings| {
                        let hidden = &mut settings.hidden_ribbon;
                        match hidden.iter().position(|name| name == label) {
                            Some(at) => drop(hidden.remove(at)),
                            None => hidden.push(label.into()),
                        }
                    });
                });
                Some(item.checked(!hidden.iter().any(|name| name == label)))
            })
            .collect();
        items.push(None);
        items.push(Some(MenuItem::new("Ocultar menú de cinta", Some(ObsidianIcon::PanelLeftClose), |shell, _, cx| shell.toggle_ribbon(cx))));
        self.show_menu(position, items, cx);
    }
}

// The original also has "Crear nueva base", which waits for that view.
pub(super) type RibbonItem = (&'static str, ObsidianIcon, CommandId);
pub(super) const RIBBON: [RibbonItem; 9] = [
    ("Abrir selector rápido", ObsidianIcon::FileSearch, CommandId::OpenQuickSwitcher),
    ("Abrir vista gráfica", ObsidianIcon::GitFork, CommandId::OpenGraphView),
    ("Crear nuevo lienzo", ObsidianIcon::LayoutDashboard, CommandId::NewCanvas),
    ("Abrir la nota de hoy", ObsidianIcon::Calendar, CommandId::OpenToday),
    ("Insertar plantilla", ObsidianIcon::Files, CommandId::InsertTemplate),
    ("Abrir paleta de comandos", ObsidianIcon::Terminal, CommandId::OpenCommandPalette),
    ("Abrir nota al azar", ObsidianIcon::Dice, CommandId::OpenRandom),
    ("Crear nueva nota única", ObsidianIcon::SheetsInBox, CommandId::NewUnique),
    ("Gestionar disposiciones de espacio de trabajo", ObsidianIcon::Layout, CommandId::ManageLayouts),
];

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn dates_and_templates_read_as_in_the_original() {
        let date = Local.with_ymd_and_hms(2026, 3, 5, 14, 7, 9).unwrap();
        for (format, text) in [
            ("dddd ddd MMM", "jueves jue. mar."),
            ("gggg-[W]ww", "2026-W10"),
            ("DDDD E H:mm A a", "064 4 14:07 PM pm"),
            ("YYYY/MM-MMMM", "2026/03-marzo"),
            ("Do hh:mm:ss", "5º 02:07:09"),
        ] {
            assert_eq!(format_date(date, format), text);
        }
        let filled = fill_template("# {{title}} {{ñ}}\n{{date}} {{time}} {{date:D [de] MMMM}} {{", "N", date, DAY_FORMAT, "HH:mm");
        assert_eq!(filled, "# N {{ñ}}\n2026-03-05 14:07 5 de marzo {{");
        let filled = fill_template("{{ title }} {{{Title}} {{x {{date:}}", "N", date, DAY_FORMAT, "HH:mm");
        assert_eq!(filled, "{{ title }} {N {{x 2026-03-05");
    }
}
