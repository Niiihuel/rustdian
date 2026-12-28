//! What the settings change in the editor.

use std::cell::Cell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorOptions {
    /// Reading joins the lines of a paragraph.
    pub strict_line_breaks: bool,
    pub fold_headings: bool,
    pub fold_lists: bool,
    pub indent_guides: bool,
    pub pair_brackets: bool,
    pub pair_markdown: bool,
    pub smart_lists: bool,
    pub use_tabs: bool,
    pub tab_size: usize,
}

impl EditorOptions {
    pub const DEFAULT: Self = Self {
        strict_line_breaks: false,
        fold_headings: true,
        fold_lists: true,
        indent_guides: true,
        pair_brackets: true,
        pair_markdown: true,
        smart_lists: true,
        use_tabs: true,
        tab_size: 4,
    };
}

thread_local! {
    static OPTIONS: Cell<EditorOptions> = const { Cell::new(EditorOptions::DEFAULT) };
}

/// For every note of this thread, the one of the interface.
pub fn set_options(options: EditorOptions) {
    OPTIONS.set(options);
}

pub fn options() -> EditorOptions {
    OPTIONS.get()
}
