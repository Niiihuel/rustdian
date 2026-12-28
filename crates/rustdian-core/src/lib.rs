//! Dominio puro de `rustdian` (vaults, árbol de archivos, CRUD, configuración JSON y file watcher).
//!
//! Este crate no depende de GPUI ni de librerías de UI.

pub mod bookmarks;
pub mod canvas;
pub mod changes;
pub mod config;
pub mod knowledge;
mod name_order;
pub mod query;
pub mod search;
pub mod snapshots;
pub mod vault;
pub mod watcher;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use config::{
    AppConfig, AttachmentLocation, CanvasDrag, CanvasLabels, CanvasSettings, ColorScheme, ExtractLeaves, LinkPathFormat, NewNoteLocation, OrphanAttachments, PropertiesMode, PreviewKeys, Settings, SortOrder, StartNote,
    TrashKind, default_config_path, default_quick_start_vault_dir,
};
/// For the formulas of a base.
pub use regex::Regex;
pub use query::{Explanation, Query, SearchFileResult};
pub use search::{
    Excluded, FuzzyMatch, VaultFileEntry, fuzzy_match,
};
pub use name_order::{NameKey, compare_names, name_key};
pub use vault::{
    FileTreeNode, NoteStats, copy_into_folder, create_folder, create_note, create_note_if_missing,
    delete_entry, duplicate_entry, ensure_vault_directory, free_path, is_hidden_name, is_audio_file, is_document_file, is_image_file, is_listed_file, is_markdown_file,
    move_entry, read_note_stats, rename_entry, renamed_path, scan_vault, scan_vault_with_inventory,
};
pub use watcher::VaultWatcher;

/// Identificador lógico de un documento Markdown dentro de un vault.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DocumentId(pub String);

/// Ruta relativa a la raíz del vault.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VaultRelativePath(pub PathBuf);

/// Errores de dominio de `rustdian-core`.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("vault no encontrado en la ruta: {0}")]
    VaultNotFound(PathBuf),

    #[error("nombre inválido: {0}")]
    InvalidName(String),

    #[error("ya existe un elemento con ese nombre: {0}")]
    AlreadyExists(PathBuf),

    #[error("no se pudo mover «{0}» a la papelera del sistema")]
    Trash(String),

    #[error("error de E/S en el sistema de archivos: {0}")]
    Io(#[from] std::io::Error),

    #[error("error de serialización JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("error al inicializar file watcher: {0}")]
    Watcher(String),

}
