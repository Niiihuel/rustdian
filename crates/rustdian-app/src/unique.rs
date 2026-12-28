//! Notes named after the moment they are made, and a note picked at random (Fase 6 spec).

use chrono::{DateTime, Duration, Local, Months};
use std::hash::{BuildHasher, Hasher};

use super::daily::{fill_template, format_date};
use super::name_edit::NamePlace;
use super::*;

pub(super) const UNIQUE_FORMAT: &str = "YYYYMMDDHHmm";

/// The moment written with `format`, or the next one that is free. `None` if time does not change it.
fn unique_name(now: DateTime<Local>, format: &str, text: &str, taken: impl Fn(&str) -> bool) -> Option<String> {
    let name = format_date(now, format);
    let whole = if text.is_empty() { name.clone() } else { format!("{name} {text}") };
    if !taken(&whole) {
        return Some(whole);
    }
    let later = |unit: usize, times: u32| match unit {
        0 => now.checked_add_signed(Duration::minutes(times.into())),
        1 => now.checked_add_signed(Duration::hours(times.into())),
        2 => now.checked_add_signed(Duration::days(times.into())),
        3 => now.checked_add_signed(Duration::weeks(times.into())),
        4 => now.checked_add_months(Months::new(times)),
        _ => now.checked_add_months(Months::new(times.checked_mul(12)?)),
    };
    let unit = (0..6).find(|unit| later(*unit, 1).is_some_and(|date| format_date(date, format) != whole))?;
    // A format such as `HH` comes back to where it was: it stops after a lap.
    (1..100_000).map_while(|times| later(unit, times)).map(|date| format_date(date, format)).find(|name| !taken(name))
}

impl AppShell {
    fn next_unique_name(&mut self, text: &str, cx: &mut Context<Self>) -> Option<String> {
        let format = self.plugin_text("zk-prefixer", "format").unwrap_or(UNIQUE_FORMAT.into());
        let files = &self.switcher_files;
        let taken = |name: &str| files.iter().any(|file| file.path.file_name().is_some_and(|file| file.to_string_lossy().starts_with(name)));
        let name = unique_name(Local::now(), &format, text, taken);
        if name.is_none() {
            self.notice(format!("Error al generar una nueva única con el formato \"{format}"), cx);
        }
        name
    }

    pub(super) fn create_unique_note(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.next_unique_name("", cx) else { return };
        let folder = match self.plugin_text("zk-prefixer", "folder") {
            Some(folder) => match self.vault_place(&folder).filter(|place| place.is_dir()) {
                Some(place) => Some(place),
                None => return self.notice(format!("Error al crear nota única. No se encontró la carpeta \"{folder}\"."), cx),
            },
            None => self.new_note_directory(),
        };
        let path = folder.as_deref().and_then(|folder| {
            let inside = folder.strip_prefix(self.explorer.vault_root.as_ref()?).ok()?;
            self.vault_place(inside.join(format!("{name}.md")).to_str()?)
        });
        let Some(path) = path else {
            return self.notice("No se pudo crear la nota: la carpeta no está disponible.", cx);
        };
        let mut text = String::new();
        if let Some(template) = self.plugin_text("zk-prefixer", "template") {
            let template = format!("{}.md", template.trim_end_matches(".md"));
            let now = Local::now();
            let file = self.vault_place(&template).and_then(|file| std::fs::read_to_string(file).ok());
            match file {
                Some(file) => text = fill_template(&file, &name, now, super::daily::DAY_FORMAT, "HH:mm"),
                None => return self.notice_with_settings(format!("Error al crear nota única. No se encontró la plantilla \"{template}\"."), settings_ui::Page::Unique, cx),
            }
        }
        if !self.make_note(&path, &text, cx) {
            return;
        }
        self.explorer_open_file(path.clone(), false, cx);
        if let Some(tab) = self.layout.active_tab_mut().filter(|tab| tab.file_path.as_deref() == Some(&path)) {
            tab.view_mode = ViewMode::LivePreview;
            let end = tab.title.chars().count();
            let id = tab.id;
            self.start_name_edit(NamePlace::Title(id), path, Some(end), cx);
        }
    }

    /// A link to a note that does not exist yet, named after what is selected.
    pub(super) fn insert_unique_link(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.layout.active_tab_mut() else { return };
        // shortcut: with several cursors only the main one gets it; give each its own if someone asks.
        tab.editor.doc.single();
        let selected = tab.editor.doc.selected_text();
        let Some(name) = self.next_unique_name(&selected, cx) else { return };
        let Some(tab) = self.layout.active_tab_mut() else { return };
        let doc = &mut tab.editor.doc;
        let start = doc.selection_range().0 + 2;
        doc.insert_text(&format!("[[{name}]]"));
        let end = start + name.chars().count();
        doc.set_cursor_char(if selected.is_empty() { end } else { start }, false);
        doc.set_cursor_char(end, true);
        let id = tab.id;
        self.note_edited(id, cx);
        self.reset_link_suggestion();
    }

    pub(super) fn open_random_note(&mut self, cx: &mut Context<Self>) {
        let notes: Vec<_> = self.switcher_files.iter().map(|file| &file.path).filter(|path| is_markdown_file(path)).collect();
        if notes.is_empty() {
            return;
        }
        let random = std::hash::RandomState::new().build_hasher().finish();
        let path = notes[(random % notes.len() as u64) as usize].clone();
        self.explorer_open_file(path, false, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn a_taken_moment_gives_the_next_one() {
        let now = Local.with_ymd_and_hms(2026, 12, 31, 23, 59, 0).unwrap();
        let name = |format: &str, text: &str, taken: &[&str]| unique_name(now, format, text, |name| taken.iter().any(|file| file.starts_with(name)));
        assert_eq!(name("YYYYMMDDHHmm", "", &[]).unwrap(), "202612312359");
        assert_eq!(name("YYYYMMDDHHmm", "", &["202612312359.md", "202701010000 algo.md"]).unwrap(), "202701010001");
        assert_eq!(name("YYYYMMDD", "", &["20261231.md"]).unwrap(), "20270101");
        assert_eq!(name("YYYY-MM", "", &["2026-12.md"]).unwrap(), "2027-01");
        assert_eq!(name("YYYYMMDD", "idea", &["20261231.md"]).unwrap(), "20261231 idea");
        assert_eq!(name("[fija]", "", &["fija.md"]), None);
        let minutes: Vec<_> = (0..60).map(|minute| format!("{minute:02}")).collect();
        assert_eq!(name("mm", "", &minutes.iter().map(String::as_str).collect::<Vec<_>>()), None);
    }
}
