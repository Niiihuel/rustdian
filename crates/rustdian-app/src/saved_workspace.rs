//! What was open in each vault: panes, tabs, sidebars, recent notes and searches (Fase 1 spec, §10).

use serde::{Deserialize, Serialize};

use super::*;
use rustdian_core::StartNote;

use crate::workspace_state::SavedNode;

const SAVE_DELAY: Duration = Duration::from_secs(1);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedWorkspace {
    root: SavedNode,
    /// Whether each sidebar is open, and its width.
    left: (bool, f32),
    right: (bool, f32),
    sides: [SavedNode; 2],
    /// Paths of the vault.
    expanded: Vec<String>,
    recent: Vec<String>,
    searches: Vec<String>,
    /// Boards that are not to be changed.
    #[serde(default)]
    readonly: Vec<String>,
    #[serde(default)]
    pdfs: Vec<crate::pdf_view::PdfPlace>,
    #[serde(default)]
    pdf_themed: bool,
    #[serde(default)]
    pdf_find: crate::pdf_view::FindOptions,
}

impl SavedWorkspace {
    /// One written by another version is as if there were none, unless only the sidebars changed.
    pub(super) fn read(saved: &serde_json::Value) -> Option<Self> {
        let mut saved = saved.clone();
        if saved.get("sides").is_none() {
            let list = |name: &str| Vec::<Panel>::deserialize(saved.get(name)?).ok();
            let shown = |name: &str| Panel::deserialize(saved.get(name)?.get(2)?).ok();
            let left = SavedNode::panels(&list("left_tabs").unwrap_or_else(|| Panel::LEFT.to_vec()), shown("left")?);
            let right = SavedNode::panels(&list("panels")?, shown("right")?);
            saved["sides"] = serde_json::to_value([left, right]).ok()?;
            for side in ["left", "right"] {
                saved[side].as_array_mut()?.truncate(2);
            }
        }
        Self::deserialize(saved).ok()
    }
}

impl AppShell {
    pub(super) fn workspace_now(&self) -> Option<(String, SavedWorkspace)> {
        let root = self.explorer.vault_root.as_ref().filter(|_| self.screen == AppScreen::Workspace)?;
        let layout = &self.layout;
        let mut expanded: Vec<_> = self.explorer.expanded_folders.iter().filter_map(|path| self.vault_path(path)).collect();
        expanded.sort();
        let [center, left, right] = layout.saved(root, &|tab| self.knowledge.viewed_note(tab));
        let saved = SavedWorkspace {
            root: center,
            left: (layout.left_sidebar_open, layout.left_sidebar_width),
            right: (layout.right_sidebar_open, layout.right_sidebar_width),
            sides: [left, right],
            expanded,
            recent: self.recent_notes.iter().filter_map(|path| self.vault_path(path)).collect(),
            searches: self.global_search.history.clone(),
            readonly: self.readonly_boards.iter().filter_map(|path| self.vault_path(path)).collect(),
            pdfs: self.pdf_places_now(),
            pdf_themed: self.pdf_themed,
            pdf_find: self.pdf_find,
        };
        Some((root.to_string_lossy().into_owned(), saved))
    }

    /// Writes what is open a moment after it changes.
    pub(super) fn keep_workspace(&mut self, cx: &mut Context<Self>) {
        let now = self.workspace_now().map(|(_, saved)| saved);
        if now.is_none() || now == self.saved_workspace {
            return;
        }
        self.saved_workspace = now;
        self.saved_workspace_gen = self.saved_workspace_gen.wrapping_add(1);
        let saving = self.saved_workspace_gen;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let _ = shell.update(cx, |shell, _| {
                if shell.saved_workspace_gen == saving {
                    shell.save_workspace();
                }
            });
        })
        .detach();
    }

    pub(super) fn save_workspace(&mut self) {
        let Some((vault, saved)) = self.workspace_now() else { return };
        let saved = match serde_json::to_value(&saved) {
            Ok(saved) => saved,
            Err(error) => return eprintln!("Advertencia: no se pudo guardar la disposición: {error}"),
        };
        if self.config.workspaces.get(&vault) == Some(&saved) {
            return;
        }
        self.config.workspaces.insert(vault, saved);
        if let Err(error) = self.config.save() {
            eprintln!("Advertencia: no se pudo guardar config.json: {error}");
        }
    }

    /// The panes, their tabs and the sidebars.
    pub(super) fn show_layout(&mut self, saved: SavedWorkspace, root: &Path) {
        let layout = &mut self.layout;
        (layout.left_sidebar_open, layout.left_sidebar_width) = saved.left;
        (layout.right_sidebar_open, layout.right_sidebar_width) = saved.right;
        let [left, right] = saved.sides;
        self.knowledge.set_viewed(layout.restore(&[saved.root, left, right], root));
    }

    /// Opens what the settings ask for when a vault opens.
    pub(super) fn restore_workspace(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.explorer.vault_root.clone() else { return };
        let saved = self.config.workspaces.get(root.to_string_lossy().as_ref());
        if let Some(saved) = saved.and_then(SavedWorkspace::read) {
            let place = |path: &String| inside(&root, path).filter(|path| path.exists());
            self.recent_notes = saved.recent.iter().filter_map(place).collect();
            self.readonly_boards = saved.readonly.iter().filter_map(place).collect();
            self.explorer.expanded_folders = saved.expanded.iter().filter_map(place).collect();
            self.global_search.history = saved.searches.clone();
            (self.pdf_places, self.pdf_themed, self.pdf_find) = (saved.pdfs.clone(), saved.pdf_themed, saved.pdf_find);
            self.show_layout(saved, &root);
        }
        let settings = &self.config.settings;
        match settings.start_note {
            StartNote::Last => {}
            StartNote::New => self.layout.new_tab_in(self.layout.active_group_id),
            StartNote::Chosen => {
                let path = inside(&root, &format!("{}.md", settings.start_path.display()));
                if let Some(path) = path.filter(|path| path.is_file()) {
                    self.layout.new_tab_in(self.layout.active_group_id);
                    self.explorer_open_file(path, false, cx);
                }
            }
            StartNote::Daily => {
                self.layout.new_tab_in(self.layout.active_group_id);
                self.execute_command(CommandId::OpenToday, cx);
            }
        }
        self.explorer.selected_path = self.layout.active_file_path().map(Path::to_path_buf);
        self.plugins_changed(cx);
    }
}

/// A path of the vault, unless it leaves it.
pub(crate) fn inside(root: &Path, relative: &str) -> Option<PathBuf> {
    let relative = Path::new(relative);
    relative.components().all(|part| matches!(part, std::path::Component::Normal(_))).then(|| root.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebars_of_an_older_version_are_kept() {
        let old = serde_json::json!({
            "root": { "Tabs": { "tabs": [], "active": 0, "stacked": false, "focused": true } },
            "left": [true, 280.0, "Search"], "right": [false, 310.0, "Tags"],
            "panels": ["Backlinks", "Tags"], "left_tabs": ["Search", "Files", "Bookmarks"],
            "expanded": [], "recent": [], "searches": [],
        });
        let read = SavedWorkspace::read(&old).unwrap();
        assert_eq!((read.left, read.right), ((true, 280.), (false, 310.)));
        assert!(read.sides == [
            SavedNode::panels(&[Panel::Search, Panel::Files, Panel::Bookmarks], Panel::Search),
            SavedNode::panels(&[Panel::Backlinks, Panel::Tags], Panel::Tags),
        ]);
        assert!(SavedWorkspace::read(&serde_json::to_value(&read).unwrap()).unwrap() == read);
        assert!(SavedWorkspace::read(&serde_json::json!({ "root": 3 })).is_none());
    }
}
