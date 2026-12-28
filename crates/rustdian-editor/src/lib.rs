//! Motor de edición de `rustdian` (arquitectura Rope + Tree-sitter + GPUI inspirada en Zed).
//!
//! Consultar `docs/architecture/zed-editor-evaluation.md` y `docs/specs/fase-3-editor.md`.

mod comments;
mod code;
mod commands;
mod controls;
pub mod document;
pub mod editor_view;
mod images;
mod lines;
mod math;
mod options;
mod sideways;
pub mod reading;
pub mod syntax;
mod table_view;
mod tables;
mod words;
mod zoom;

use anyhow::Result;
use rustdian_core::DocumentId;

pub use commands::{EditCommand, Inline, TableCommand};
pub use document::{EditorDocument, LineCol};
pub use editor_view::cell_pick::{TableHandle, TableSpot};
pub use editor_view::{
    EditorKeyAction, EditorView, MarkdownEditorState, handle_editor_key_down, render_editor_lines,
};
pub use images::{ImageId, ImagePart, ImageView};
pub use lines::{EditorClick, Find, find_all, highlight_tint};
pub use options::{EditorOptions, options, set_options};
pub use sideways::sideways;
pub use reading::{Embed, NoteContext, render_reading_content};
pub use zoom::{px, with_zoom, zoomed};
pub use syntax::{
    Block, BlockKind, HighlightKind, HighlightSpan, LineBlockKind, LinkTarget, OutlineHeading, SyntaxAnalysis, analyze_markdown,
    highlight_code_block,
};

/// Backend de edición activo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorBackendKind {
    /// Motor modular Rope + Tree-sitter sobre GPUI (Ruta C1).
    ZedAlignedRopeTreeSitter,
}

/// Contrato de integración del motor de edición.
pub trait EditorEngine {
    fn backend_kind(&self) -> EditorBackendKind;
    fn open_document(&mut self, id: DocumentId, initial_content: &str) -> Result<()>;
    fn text(&self) -> String;
}

impl EditorEngine for MarkdownEditorState {
    fn backend_kind(&self) -> EditorBackendKind {
        EditorBackendKind::ZedAlignedRopeTreeSitter
    }

    fn open_document(&mut self, _id: DocumentId, initial_content: &str) -> Result<()> {
        *self = MarkdownEditorState::new(initial_content);
        Ok(())
    }

    fn text(&self) -> String {
        self.doc.text()
    }
}
