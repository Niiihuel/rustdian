//! Parsers and in-memory link queries for a scanned Markdown vault.

mod boards;
mod footnotes;
mod index;
mod mentions;
mod note;
mod relink;

pub use boards::{BoardNote, is_board};
pub use footnotes::{Footnote, footnotes};
pub use index::{Backlinks, GraphEdge, GraphSnapshot, KnowledgeIndex, LinkOccurrence, NoteNode};
pub use mentions::{NoteBlock, insert_block_id, mention_snippet, note_blocks, unlinked_mentions};
pub(crate) use note::inline_tags;
pub use note::value_link;
pub use note::{
    Frontmatter, FrontmatterError, Property, PropertyMap, PropertyValue, Wikilink, bad_frontmatter, format_frontmatter, format_yaml,
    escape_link, parse_frontmatter, parse_property_value, markdown_link_target, parse_internal_links, parse_wikilinks,
};

pub use relink::{Moved, MovedHeadings, RelinkedNote, heading_target, merge_notes, merge_properties, merge_property, relink};

#[cfg(test)]
mod tests;
