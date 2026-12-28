//! Persistencia de configuración local en JSON (`AppConfig`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::{collections::BTreeMap, fs};

use serde::{Deserialize, Serialize};

use crate::CoreError;

const MAX_RECENT_VAULTS: usize = 10;

/// Ordenamiento soportado en el Explorador de archivos (extraído de Obsidian `app.js`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    #[default]
    NameAsc,
    NameDesc,
    ModifiedDesc,
    ModifiedAsc,
    CreatedDesc,
    CreatedAsc,
}

impl SortOrder {
    pub const ALL: &'static [Self] = &[
        Self::NameAsc,
        Self::NameDesc,
        Self::ModifiedDesc,
        Self::ModifiedAsc,
        Self::CreatedDesc,
        Self::CreatedAsc,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "Ordenar por nombre de archivo (A-Z)",
            Self::NameDesc => "Ordenar por nombre de archivo (Z-A)",
            Self::ModifiedDesc => "Ordenar por fecha de edición (más reciente)",
            Self::ModifiedAsc => "Ordenar por fecha de edición (más antiguo)",
            Self::CreatedDesc => "Creado (nuevo-antiguo)",
            Self::CreatedAsc => "Creado (antiguo-nuevo)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorScheme {
    #[default]
    Dark,
    Light,
    System,
}

/// What is open when the application starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartNote {
    #[default]
    Last,
    New,
    Chosen,
    Daily,
}

/// Where pasted and dropped files go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentLocation {
    #[default]
    Vault,
    CurrentFolder,
    Subfolder,
    ChosenFolder,
}

/// What deleting a file does with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrashKind {
    #[default]
    System,
    /// The `.trash` folder of the vault.
    Vault,
    Permanent,
}

/// What to do with the attachments that only the deleted note used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrphanAttachments {
    #[default]
    Ask,
    Delete,
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertiesMode {
    #[default]
    Visible,
    Hidden,
    Source,
}

/// What stays in the note in place of the text taken out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractLeaves {
    #[default]
    Link,
    Embed,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewNoteLocation {
    #[default]
    Vault,
    CurrentFolder,
    ChosenFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkPathFormat {
    #[default]
    Shortest,
    Relative,
    Absolute,
}

/// Where a link needs Ctrl to show what it leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewKeys {
    pub search: bool,
    pub reading: bool,
    pub editor: bool,
    pub tabs: bool,
    pub explorer: bool,
    pub properties: bool,
    pub bookmarks: bool,
    pub outline: bool,
    pub graph: bool,
}

impl Default for PreviewKeys {
    fn default() -> Self {
        Self { search: true, reading: false, editor: true, tabs: true, explorer: true, properties: true, bookmarks: true, outline: true, graph: true }
    }
}

/// What dragging with Ctrl over an empty part of a board makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasDrag {
    #[default]
    Menu,
    Card,
    Note,
    Media,
    Web,
    Group,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CanvasLabels {
    #[default]
    Always,
    Hover,
    Never,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasSettings {
    pub location: NewNoteLocation,
    pub folder: PathBuf,
    /// The wheel zooms and Ctrl with it moves, instead of the other way round.
    pub wheel_zooms: bool,
    pub drag: CanvasDrag,
    pub labels: CanvasLabels,
    pub snap_to_grid: bool,
    pub snap_to_objects: bool,
    /// How much farther than usual the text of the cards is still drawn, in hundredths of a zoom step.
    pub far: i16,
}

impl Default for CanvasSettings {
    fn default() -> Self {
        Self {
            location: NewNoteLocation::Vault,
            folder: PathBuf::new(),
            wheel_zooms: false,
            drag: CanvasDrag::Menu,
            labels: CanvasLabels::Always,
            snap_to_grid: true,
            snap_to_objects: true,
            far: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub color_scheme: ColorScheme,
    /// Color of the whole application, as 0xRRGGBB. `None` is that of the theme.
    pub accent: Option<u32>,
    /// Families in the order they are tried; the ones of the theme come after.
    pub interface_fonts: Vec<String>,
    pub text_fonts: Vec<String>,
    pub mono_fonts: Vec<String>,
    pub font_size: u8,
    /// Ctrl and the wheel change the size.
    pub wheel_font_size: bool,
    pub readable_line_length: bool,
    pub tab_size: u8,
    pub use_tabs: bool,
    pub line_numbers: bool,
    pub show_tab_header: bool,
    /// Settings open in a window of their own.
    pub settings_window: bool,
    pub open_in_source: bool,
    pub show_editor_status: bool,
    pub inline_title: bool,
    pub strict_line_breaks: bool,
    pub properties: PropertiesMode,
    pub fold_headings: bool,
    pub fold_lists: bool,
    pub indent_guides: bool,
    pub pair_brackets: bool,
    pub pair_markdown: bool,
    pub smart_lists: bool,
    pub start_note: StartNote,
    pub start_path: PathBuf,
    pub focus_new_tabs: bool,
    pub attachment_location: AttachmentLocation,
    pub attachment_folder: PathBuf,
    pub attachment_subfolder: PathBuf,
    pub show_all_types: bool,
    pub trash: TrashKind,
    pub orphan_attachments: OrphanAttachments,
    /// Paths of the vault, or `/patterns/`, kept out of searches and suggestions.
    pub excluded: Vec<String>,
    /// Parts of the application that are turned off, by name.
    pub disabled_plugins: Vec<String>,
    /// Those of `OPTIONAL_PLUGINS` that are turned on.
    pub enabled_plugins: Vec<String>,
    pub switcher_existing_only: bool,
    pub switcher_attachments: bool,
    pub switcher_all_types: bool,
    pub backlinks_in_note: bool,
    pub preview_keys: PreviewKeys,
    pub canvas: CanvasSettings,
    pub extract_leaves: ExtractLeaves,
    /// Commands shown first in the palette.
    pub pinned_commands: Vec<String>,
    pub new_note_location: NewNoteLocation,
    pub new_note_folder: PathBuf,
    pub link_path_format: LinkPathFormat,
    pub use_wikilinks: bool,
    /// Correct links without asking when a file moves.
    pub always_update_links: bool,
    pub confirm_delete: bool,
    pub confirm_merge: bool,
    pub show_ribbon: bool,
    /// The explorer opens the folders of the note being seen.
    pub auto_reveal: bool,
    /// Buttons of the ribbon that are not shown, by name.
    pub hidden_ribbon: Vec<String>,
    /// The names of its buttons, as they were arranged.
    pub ribbon_order: Vec<String>,
    /// Notes open for reading and not for editing.
    pub open_in_reading: bool,
    pub hotkeys: BTreeMap<String, Vec<String>>,
}

impl Settings {
    pub const FONT_RANGE: (u8, u8) = (10, 30);
    pub const TAB_RANGE: (u8, u8) = (2, 8);
    pub const FAR_RANGE: (i16, i16) = (-70, 240);

    /// Parts of the application that are off until someone asks for them.
    pub const OPTIONAL_PLUGINS: [&str; 5] = ["slash-command", "zk-prefixer", "random-note", "footnotes", "workspaces"];

    pub fn plugin_on(&self, id: &str) -> bool {
        if Self::OPTIONAL_PLUGINS.contains(&id) {
            self.enabled_plugins.iter().any(|on| on == id)
        } else {
            !self.disabled_plugins.iter().any(|off| off == id)
        }
    }

    pub fn toggle_plugin(&mut self, id: &str) {
        let list = if Self::OPTIONAL_PLUGINS.contains(&id) { &mut self.enabled_plugins } else { &mut self.disabled_plugins };
        match list.iter().position(|name| name == id) {
            Some(at) => drop(list.remove(at)),
            None => list.push(id.into()),
        }
    }

    fn normalize(&mut self) {
        self.font_size = self.font_size.clamp(Self::FONT_RANGE.0, Self::FONT_RANGE.1);
        self.tab_size = self.tab_size.clamp(Self::TAB_RANGE.0, Self::TAB_RANGE.1);
        self.canvas.far = self.canvas.far.clamp(Self::FAR_RANGE.0, Self::FAR_RANGE.1);
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            color_scheme: ColorScheme::Dark,
            accent: None,
            interface_fonts: Vec::new(),
            text_fonts: Vec::new(),
            mono_fonts: Vec::new(),
            font_size: 16,
            wheel_font_size: false,
            readable_line_length: true,
            tab_size: 4,
            use_tabs: true,
            line_numbers: false,
            show_tab_header: true,
            settings_window: true,
            open_in_source: false,
            show_editor_status: true,
            inline_title: true,
            strict_line_breaks: false,
            properties: PropertiesMode::Visible,
            fold_headings: true,
            fold_lists: true,
            indent_guides: true,
            pair_brackets: true,
            pair_markdown: true,
            smart_lists: true,
            start_note: StartNote::Last,
            start_path: PathBuf::new(),
            focus_new_tabs: true,
            attachment_location: AttachmentLocation::Vault,
            attachment_folder: PathBuf::new(),
            attachment_subfolder: PathBuf::new(),
            show_all_types: false,
            trash: TrashKind::System,
            orphan_attachments: OrphanAttachments::Ask,
            excluded: Vec::new(),
            disabled_plugins: Vec::new(),
            enabled_plugins: Vec::new(),
            switcher_existing_only: false,
            switcher_attachments: true,
            switcher_all_types: false,
            backlinks_in_note: false,
            preview_keys: PreviewKeys::default(),
            canvas: CanvasSettings::default(),
            extract_leaves: ExtractLeaves::Link,
            pinned_commands: Vec::new(),
            new_note_location: NewNoteLocation::Vault,
            new_note_folder: PathBuf::new(),
            link_path_format: LinkPathFormat::Shortest,
            use_wikilinks: true,
            always_update_links: false,
            confirm_delete: true,
            confirm_merge: true,
            show_ribbon: true,
            auto_reveal: false,
            hidden_ribbon: Vec::new(),
            ribbon_order: Vec::new(),
            open_in_reading: false,
            hotkeys: BTreeMap::new(),
        }
    }
}

/// Configuración persistida localmente en JSON (`config.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub last_vault: Option<PathBuf>,
    #[serde(default)]
    pub recent_vaults: Vec<PathBuf>,
    #[serde(default)]
    pub sort_order: SortOrder,
    #[serde(default)]
    pub settings: Settings,
    /// What was open in each vault, as the interface writes it.
    #[serde(default)]
    pub workspaces: BTreeMap<String, serde_json::Value>,
    /// The ones saved by name in each vault.
    #[serde(default)]
    pub layouts: BTreeMap<String, serde_json::Value>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            last_vault: None,
            workspaces: BTreeMap::new(),
            layouts: BTreeMap::new(),
            recent_vaults: Vec::new(),
            sort_order: SortOrder::NameAsc,
            settings: Settings::default(),
        }
    }
}

/// Ruta multiplataforma al archivo JSON de configuración (`~/.config/rustdian/config.json` en Linux,
/// `%APPDATA%\rustdian\config.json` en Windows, `~/Library/Application Support/rustdian/config.json` en macOS).
pub fn default_config_path() -> PathBuf {
    dirs::config_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rustdian")
        .join("config.json")
}

/// Carpeta por defecto para "Inicio rápido" o creación rápida de bóveda local.
pub fn default_quick_start_vault_dir() -> PathBuf {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Rustdian Vault")
}

impl AppConfig {
    /// Carga la configuración desde la ruta por defecto. Si no existe o es inválida, devuelve `Default`.
    pub fn load() -> Self {
        Self::load_or_keep(&default_config_path())
    }

    /// One that cannot be read is put aside, since the next save would replace it.
    fn load_or_keep(path: &Path) -> Self {
        Self::load_from(path).unwrap_or_else(|_| {
            let _ = fs::rename(path, path.with_extension("json.bak"));
            Self::default()
        })
    }

    pub fn load_from(path: &Path) -> Result<Self, CoreError> {
        let raw = match fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error.into()),
        };
        let mut config: Self = serde_json::from_str(&raw)?;
        config.settings.normalize();
        Ok(config)
    }

    /// Guarda la configuración en la ruta por defecto creando directorios padre si no existen.
    pub fn save(&self) -> Result<(), CoreError> {
        self.save_to(&default_config_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), CoreError> {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let json = serde_json::to_vec_pretty(self)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(&json)?;
        temporary.as_file().sync_all()?;
        temporary.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    /// Registra un vault recién abierto como `last_vault` y lo mueve al inicio de `recent_vaults`.
    pub fn record_opened_vault(&mut self, vault_path: PathBuf) {
        let normalized = fs::canonicalize(&vault_path).unwrap_or(vault_path);
        self.recent_vaults.retain(|p| p != &normalized);
        self.recent_vaults.insert(0, normalized.clone());
        self.recent_vaults.truncate(MAX_RECENT_VAULTS);
        self.last_vault = Some(normalized);
    }

    /// Elimina una entrada de la lista de vaults recientes.
    pub fn remove_recent_vault(&mut self, vault_path: &Path) {
        self.recent_vaults.retain(|p| p != vault_path);
        if self.last_vault.as_deref() == Some(vault_path) {
            self.last_vault = None;
        }
    }

    /// Follows a vault whose folder has a new place.
    pub fn vault_moved(&mut self, from: &Path, to: PathBuf) {
        if self.last_vault.as_deref() == Some(from) {
            self.last_vault = Some(to.clone());
        }
        for places in [&mut self.workspaces, &mut self.layouts] {
            if let Some(open) = places.remove(from.to_string_lossy().as_ref()) {
                places.insert(to.to_string_lossy().into_owned(), open);
            }
        }
        if let Some(vault) = self.recent_vaults.iter_mut().find(|vault| *vault == from) {
            *vault = to;
        }
    }

    /// Devuelve el `last_vault` únicamente si sigue existiendo como directorio en disco.
    pub fn valid_last_vault(&self) -> Option<PathBuf> {
        self.last_vault.clone().filter(|p| p.is_dir())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn a_broken_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        fs::write(&path, "{\"settings\": 3}").unwrap();
        AppConfig::load_or_keep(&path);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(dir.path().join("config.json.bak")).unwrap(), "{\"settings\": 3}");
    }

    #[test]
    fn config_round_trip_and_recent_vault_ordering() {
        let dir = tempdir().expect("tempdir");
        let cfg_path = dir.path().join("rustdian").join("config.json");
        let v1 = dir.path().join("vault-a");
        let v2 = dir.path().join("vault-b");
        fs::create_dir_all(&v1).unwrap();
        fs::create_dir_all(&v2).unwrap();

        let mut cfg = AppConfig::default();
        cfg.record_opened_vault(v1.clone());
        cfg.record_opened_vault(v2.clone());
        cfg.record_opened_vault(v1.clone());
        cfg.sort_order = SortOrder::ModifiedDesc;
        cfg.save_to(&cfg_path).expect("save config");

        let loaded = AppConfig::load_from(&cfg_path).expect("load config");
        assert_eq!(loaded.sort_order, SortOrder::ModifiedDesc);
        assert_eq!(loaded.recent_vaults.len(), 2);
        assert_eq!(loaded.last_vault, Some(fs::canonicalize(&v1).unwrap()));
        assert_eq!(loaded.recent_vaults[0], fs::canonicalize(&v1).unwrap());
        assert_eq!(loaded.recent_vaults[1], fs::canonicalize(&v2).unwrap());

        let (from, to) = (loaded.recent_vaults[0].clone(), dir.path().join("moved"));
        cfg.workspaces.insert(from.to_string_lossy().into_owned(), 1.into());
        cfg.layouts = cfg.workspaces.clone();
        cfg.vault_moved(&from, to.clone());
        assert_eq!(cfg.recent_vaults[0], to);
        assert_eq!(cfg.last_vault, Some(to.clone()));
        assert_eq!(cfg.layouts, cfg.workspaces);
        assert_eq!(cfg.workspaces.into_keys().collect::<Vec<_>>(), [to.to_string_lossy()]);
    }
}
