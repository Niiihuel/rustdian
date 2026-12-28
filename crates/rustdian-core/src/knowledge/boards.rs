//! What canvases say and where they lead (Fase 2 spec, "Lienzo").

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::canvas::Canvas;

use super::{KnowledgeIndex, LinkOccurrence, NoteNode, Wikilink, parse_internal_links};

/// A canvas as the index knows it.
#[derive(Debug)]
pub struct BoardNote {
    pub node: NoteNode,
    /// Of its cards, those with text first. What a card shows as a whole has an empty range.
    pub outgoing: Vec<LinkOccurrence>,
    pub canvas: Arc<Canvas>,
    /// The file as it is.
    pub(super) was: String,
    /// The cards with text, one after the other.
    pub(super) text: String,
    /// Where each of those cards starts.
    starts: Vec<(String, usize)>,
}

pub fn is_board(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("canvas"))
}

impl BoardNote {
    /// `None` if it cannot be read: a broken canvas has no links.
    pub(super) fn read(node: &NoteNode, index: &KnowledgeIndex, files: &HashMap<String, PathBuf>) -> Option<Self> {
        let was = fs::read_to_string(&node.path).ok()?;
        let canvas = Canvas::parse(&was).ok()?;
        let (mut text, mut starts, mut outgoing) = (String::new(), Vec::new(), Vec::new());
        for card in canvas.nodes.iter().filter(|card| card.kind == "text") {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            let start = text.len();
            let own = card.text.as_deref().unwrap_or_default();
            text.push_str(own);
            starts.push((card.id.clone(), start));
            outgoing.extend(parse_internal_links(own).into_iter().map(|link| LinkOccurrence {
                resolved_path: index.resolve_from(&node.path, &link.target).map(|node| node.path.clone()),
                link: Wikilink { range: link.range.start + start..link.range.end + start, ..link },
                line_number: 0,
                line_text: String::new(),
            }));
        }
        for file in canvas.nodes.iter().filter_map(|card| card.file.as_deref()) {
            let resolved_path = files.get(file).cloned();
            let target = if resolved_path.is_some() { file } else { file.strip_suffix(".md").unwrap_or(file) };
            outgoing.push(LinkOccurrence {
                link: Wikilink { range: 0..0, target: target.to_owned(), alias: None },
                resolved_path,
                line_number: 0,
                line_text: String::new(),
            });
        }
        Some(Self { node: node.clone(), outgoing, canvas: Arc::new(canvas), was, text, starts })
    }

    /// The card that holds this place of the text.
    pub fn card_at(&self, offset: usize) -> Option<&str> {
        let at = self.starts.partition_point(|(_, start)| *start <= offset);
        Some(self.starts.get(at.checked_sub(1)?)?.0.as_str())
    }
}
