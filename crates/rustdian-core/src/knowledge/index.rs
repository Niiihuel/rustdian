use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use petgraph::Direction::Incoming;
use petgraph::graph::{DiGraph, NodeIndex};
use petgraph::visit::EdgeRef;

use crate::{Excluded, FileTreeNode, LinkPathFormat, VaultFileEntry, is_markdown_file};

use super::note::value_link;
use super::{BoardNote, Property, PropertyValue, Wikilink, is_board, parse_frontmatter, parse_internal_links};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteNode {
    /// Filesystem path from the scanned tree; also the index and snapshot identity.
    pub path: PathBuf,
    pub relative_path: PathBuf,
    pub label: String,
}

impl NoteNode {
    /// Its path in the vault, as links write it.
    fn place(&self) -> String {
        self.relative_path.to_string_lossy().replace('\\', "/")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkOccurrence {
    pub link: Wikilink,
    pub resolved_path: Option<PathBuf>,
    /// Zero-based line number in the original source.
    pub line_number: usize,
    pub line_text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Backlinks<'a> {
    pub source: &'a NoteNode,
    pub mentions: Vec<&'a LinkOccurrence>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct GraphEdge {
    pub source: PathBuf,
    pub target: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphSnapshot {
    pub nodes: Vec<NoteNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug)]
struct Note {
    node: NoteNode,
    outgoing: Vec<LinkOccurrence>,
    aliases: Vec<String>,
    /// Occurrences of each tag in the note.
    tags: BTreeMap<String, usize>,
    properties: Vec<Property>,
    text: String,
}

#[derive(Debug, Clone, Copy)]
enum Named {
    Note(NodeIndex),
    /// Its place in `attachments`.
    Attachment(usize),
}

#[derive(Debug, Default)]
pub struct KnowledgeIndex {
    // Each edge points to the occurrence's offset in its source node's outgoing list.
    graph: DiGraph<Note, usize>,
    paths: BTreeMap<PathBuf, NodeIndex>,
    /// The files with each name, in lower case and with its extension.
    names: BTreeMap<String, Vec<Named>>,
    attachments: Vec<NoteNode>,
    boards: Vec<BoardNote>,
    created: BTreeMap<PathBuf, SystemTime>,
    modified: BTreeMap<PathBuf, SystemTime>,
    excluded: Excluded,
}

impl KnowledgeIndex {
    /// Builds a replacement index from the supplied scan, without rescanning the vault.
    /// A read error identifies the failing file and no partial index is returned.
    pub fn rebuild(tree: &[FileTreeNode]) -> io::Result<Self> {
        Self::rebuild_with_inventory(tree, &[])
    }

    /// The same index, with these files out of searches and lists.
    pub fn without(mut self, excluded: Excluded) -> Self {
        self.excluded = excluded;
        self
    }

    /// Whether the settings keep this file out of searches and lists.
    pub fn hides(&self, file: &NoteNode) -> bool {
        self.excluded.contains(&file.relative_path.to_string_lossy().replace('\\', "/"))
    }

    /// The notes that are not excluded.
    pub fn shown_notes(&self) -> impl Iterator<Item = &NoteNode> {
        self.notes().filter(|note| !self.hides(note))
    }

    pub fn rebuild_with_inventory(
        tree: &[FileTreeNode],
        files: &[VaultFileEntry],
    ) -> io::Result<Self> {
        let mut notes = Vec::new();
        let mut attachments = Vec::new();
        collect_files(tree, &mut notes, &mut attachments);
        attachments.extend(
            files
                .iter()
                .filter(|file| !is_markdown_file(&file.path))
                .map(|file| NoteNode {
                    path: file.path.clone(),
                    relative_path: PathBuf::from(&file.relative_path),
                    label: file.display_name.clone(),
                }),
        );
        attachments.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
        attachments.dedup_by(|a, b| a.path == b.path);
        notes.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

        let mut index = Self {
            attachments,
            ..Self::default()
        };
        for (id, node) in index.attachments.iter().enumerate() {
            index.names.entry(file_name(&node.place().to_lowercase()).to_owned()).or_default().push(Named::Attachment(id));
        }
        for node in notes.iter().chain(&index.attachments) {
            if let Ok(metadata) = fs::symlink_metadata(&node.path)
                && metadata.is_file()
            {
                if let Ok(time) = metadata.created().or_else(|_| metadata.modified()) {
                    index.created.insert(node.path.clone(), time);
                }
                if let Ok(time) = metadata.modified() {
                    index.modified.insert(node.path.clone(), time);
                }
            }
        }
        for node in notes {
            let path = node.path.clone();
            let name = file_name(&node.place().to_lowercase()).to_owned();
            let id = index.graph.add_node(Note {
                node,
                outgoing: Vec::new(),
                aliases: Vec::new(),
                tags: BTreeMap::new(),
                properties: Vec::new(),
                text: String::new(),
            });
            index.paths.insert(path, id);
            index.names.entry(name).or_default().push(Named::Note(id));
        }

        for source in index.graph.node_indices().collect::<Vec<_>>() {
            let path = index.graph[source].node.path.clone();
            if !fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
                continue;
            }
            let markdown = match fs::read_to_string(&path) {
                Ok(markdown) => markdown,
                // An editor may replace the file between the scan and a read.
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::NotFound
                            | io::ErrorKind::InvalidData
                            | io::ErrorKind::PermissionDenied
                    ) =>
                {
                    continue;
                }
                Err(error) => return Err(error),
            };
            let mut lines = markdown.split_inclusive('\n').enumerate();
            let mut line_start = 0;
            let mut current = lines.next().unwrap_or_default();
            let mut outgoing = Vec::new();
            for link in parse_internal_links(&markdown) {
                while link.range.start >= line_start + current.1.len() {
                    line_start += current.1.len();
                    let Some(next) = lines.next() else { break };
                    current = next;
                }
                let resolved_path = index
                    .resolve_from(&path, &link.target)
                    .map(|node| node.path.clone());
                if let Some(target) = resolved_path
                    .as_ref()
                    .and_then(|path| index.paths.get(path))
                {
                    index.graph.add_edge(source, *target, outgoing.len());
                }
                outgoing.push(LinkOccurrence {
                    link,
                    resolved_path,
                    line_number: current.0,
                    line_text: current.1.trim_end_matches(['\r', '\n']).to_owned(),
                });
            }
            let note = &mut index.graph[source];
            note.outgoing = outgoing;
            if let Ok(Some(frontmatter)) = parse_frontmatter(&markdown) {
                for property in &frontmatter.properties {
                    let values = property
                        .value
                        .as_sequence()
                        .map_or_else(|| vec![&property.value], |values| values.iter().collect());
                    let values = values.into_iter().filter_map(|v| v.as_str());
                    match property.key.as_str() {
                        "aliases" => note.aliases.extend(values.map(str::to_owned)),
                        "tags" => {
                            for tag in values {
                                let tag = tag.trim_start_matches('#').to_owned();
                                *note.tags.entry(tag).or_default() += 1;
                            }
                        }
                        _ => {}
                    }
                }
                note.properties = frontmatter.properties;
            }
            for tag in super::note::inline_tags(&markdown) {
                *note.tags.entry(tag).or_default() += 1;
            }
            note.text = markdown;
        }
        if index.attachments.iter().any(|file| is_board(&file.path)) {
            let files: HashMap<_, _> = index
                .notes()
                .chain(&index.attachments)
                .map(|file| (file.relative_path.to_string_lossy().replace('\\', "/"), file.path.clone()))
                .collect();
            index.boards = index.attachments.iter().filter(|file| is_board(&file.path)).filter_map(|file| BoardNote::read(file, &index, &files)).collect();
        }
        Ok(index)
    }

    /// The file a link reaches from no note in particular.
    pub fn resolve(&self, target: &str) -> Option<&NoteNode> {
        self.candidates(None, target).into_iter().next()
    }

    /// The file a link of `source` reaches.
    pub fn resolve_from(&self, source: &Path, target: &str) -> Option<&NoteNode> {
        self.candidates(Some(source), target).into_iter().next()
    }

    /// Every file a link may mean, the one it reaches first (Fase 5 spec, §13.1).
    pub fn candidates(&self, source: Option<&Path>, target: &str) -> Vec<&NoteNode> {
        let file = target.split('#').next().unwrap_or_default().trim();
        let source = source.and_then(|source| {
            let note = self.paths.get(source).map(|id| &self.graph[*id].node);
            note.or_else(|| self.attachments.iter().find(|file| file.path == source))
        });
        if file.is_empty() {
            return source.filter(|_| target.starts_with('#')).into_iter().collect();
        }
        let mut wanted = file.to_lowercase();
        let exact = Some(file_name(&wanted)).filter(|name| name.contains('.')).and_then(|name| self.names.get(name));
        let found = exact.or_else(|| {
            wanted.push_str(".md");
            self.names.get(file_name(&wanted))
        });
        let Some(found) = found else { return Vec::new() };
        let mut found: Vec<_> = found
            .iter()
            .map(|named| match named {
                Named::Note(id) => &self.graph[*id].node,
                Named::Attachment(id) => &self.attachments[*id],
            })
            .collect();
        if found.len() == 1 && !wanted.contains('/') {
            return found;
        }
        let mut folder = source.map_or_else(String::new, |source| folder_of(&source.place().to_lowercase()).to_owned());
        if wanted.starts_with("./") || wanted.starts_with("../") {
            let mut rest = wanted.as_str();
            while let Some((step @ ("." | ".."), after)) = rest.split_once('/') {
                if step == ".." {
                    folder = folder_of(&folder).to_owned();
                }
                rest = after;
            }
            wanted = if folder.is_empty() { rest.to_owned() } else { format!("{folder}/{rest}") };
        }
        let rooted = wanted.starts_with('/');
        let wanted = wanted.trim_start_matches('/');
        if let Some(same) = found.iter().find(|note| note.place().to_lowercase() == wanted) {
            return vec![same];
        }
        found.retain(|note| !rooted && note.place().to_lowercase().ends_with(wanted));
        // Those next to the note or below it go first, and then the shortest paths.
        found.sort_by_key(|note| {
            let place = note.place();
            (!place.to_lowercase().starts_with(&folder), place.encode_utf16().count())
        });
        found
    }

    /// How the links of `source` write the path to a file, without the extension of notes.
    /// There is none for names that would break the link.
    pub fn format_link_target(&self, note: &NoteNode, source: Option<&Path>, format: LinkPathFormat) -> Option<String> {
        let mut path = note.place();
        if is_markdown_file(&note.path) {
            path.truncate(path.len() - ".md".len());
        }
        if path.contains(['[', ']', '|', '\r', '\n']) {
            return None;
        }
        match format {
            LinkPathFormat::Shortest => {
                let name = file_name(&path);
                // A file that was just made is not here yet.
                let alone = self.candidates(source, name).iter().all(|other| other.path == note.path);
                Some(if alone { name.to_owned() } else { path })
            }
            LinkPathFormat::Absolute => Some(path),
            LinkPathFormat::Relative => {
                let source = source.and_then(|source| self.notes().chain(&self.attachments).find(|note| note.path == source));
                let source = source.map(NoteNode::place).unwrap_or_default();
                let (mut folder, mut up) = (folder_of(&source), String::new());
                while !folder.is_empty() {
                    if let Some(rest) = path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')) {
                        return Some(up + rest);
                    }
                    up.push_str("../");
                    folder = folder_of(folder);
                }
                Some(up + &path)
            }
        }
    }

    pub fn created(&self, path: &Path) -> Option<SystemTime> {
        self.created.get(path).copied()
    }

    pub fn modified(&self, path: &Path) -> Option<SystemTime> {
        self.modified.get(path).copied()
    }

    pub fn notes(&self) -> impl Iterator<Item = &NoteNode> {
        self.graph.node_weights().map(|note| &note.node)
    }

    pub fn attachments(&self) -> &[NoteNode] {
        &self.attachments
    }

    pub fn boards(&self) -> &[BoardNote] {
        &self.boards
    }

    pub fn board(&self, path: &Path) -> Option<&BoardNote> {
        self.boards.iter().find(|board| board.node.path == path)
    }

    /// The text of a note, or what the cards of a canvas say.
    pub fn searchable_text(&self, path: &Path) -> Option<&str> {
        self.note_text(path).or_else(|| Some(self.board(path)?.text.as_str()))
    }

    pub fn note_text(&self, path: &Path) -> Option<&str> {
        self.paths.get(path).map(|id| self.graph[*id].text.as_str())
    }

    pub fn aliases(&self, path: &Path) -> &[String] {
        self.paths
            .get(path)
            .map_or(&[], |id| &self.graph[*id].aliases)
    }

    pub fn tags(&self, path: &Path) -> impl Iterator<Item = &str> {
        self.paths
            .get(path)
            .into_iter()
            .flat_map(|id| self.graph[*id].tags.keys().map(String::as_str))
    }

    /// Occurrences of every tag in the vault.
    pub fn tag_counts(&self) -> BTreeMap<&str, usize> {
        let mut counts = BTreeMap::new();
        for note in self.graph.node_weights().filter(|note| !self.hides(&note.node)) {
            for (tag, count) in &note.tags {
                *counts.entry(tag.as_str()).or_default() += count;
            }
        }
        counts
    }

    /// The file of a path, whatever it is.
    pub fn node(&self, path: &Path) -> Option<&NoteNode> {
        let others = || self.attachments.iter().chain(self.boards.iter().map(|board| &board.node)).find(|node| node.path == path);
        self.paths.get(path).map(|id| &self.graph[*id].node).or_else(others)
    }

    pub fn properties_of(&self, path: &Path) -> &[Property] {
        self.paths.get(path).map_or(&[], |id| &self.graph[*id].properties)
    }

    /// Every property in the vault, in note order.
    pub fn properties(&self) -> impl Iterator<Item = &Property> {
        self.graph.node_weights().filter(|note| !self.hides(&note.node)).flat_map(|note| &note.properties)
    }

    /// The properties of `source` that link to `target`, as text, and where the links are in it.
    pub fn linking_properties(&self, source: &Path, target: &Path) -> Vec<(String, Vec<Range<usize>>)> {
        fn texts<'a>(value: &'a PropertyValue, out: &mut Vec<&'a str>) {
            match value {
                PropertyValue::String(text) => out.push(text),
                PropertyValue::Sequence(values) => values.iter().for_each(|value| texts(value, out)),
                PropertyValue::Mapping(values) => values.values().for_each(|value| texts(value, out)),
                _ => {}
            }
        }
        let Some(&id) = self.paths.get(source) else { return Vec::new() };
        let rows = self.graph[id].properties.iter().map(|property| {
            let (mut values, mut marks) = (Vec::new(), Vec::new());
            texts(&property.value, &mut values);
            let mut row = format!("{}:", property.key);
            for value in values {
                row.push(' ');
                let start = row.len();
                row.push_str(value);
                let found = value_link(value).and_then(|link| self.resolve_from(source, &link.target));
                if found.is_some_and(|node| node.path == target) {
                    marks.push(start..row.len());
                }
            }
            (row, marks)
        });
        rows.filter(|(_, marks)| !marks.is_empty()).collect()
    }

    pub fn notes_with_property(&self, key: &str) -> Vec<PathBuf> {
        let key = key.to_lowercase();
        self.graph
            .node_weights()
            .filter(|note| note.properties.iter().any(|property| property.key.to_lowercase() == key))
            .map(|note| note.node.path.clone()).collect()
    }

    /// Case-insensitive filtering of insertable notes, with title prefixes first and
    /// ties in vault-relative path order. An empty query lists notes in path order.
    pub fn suggest(&self, query: &str, limit: usize) -> Vec<&NoteNode> {
        if limit == 0 {
            return Vec::new();
        }
        let query = query.trim().to_lowercase();
        let mut matches = self
            .graph
            .node_weights()
            .map(|note| &note.node)
            .chain(&self.attachments)
            .filter_map(|note| {
                let path = note.place().to_lowercase();
                let title = note.label.to_lowercase();
                let rank = if title.starts_with(&query) {
                    0
                } else if title.contains(&query) {
                    1
                } else if self
                    .aliases(&note.path)
                    .iter()
                    .any(|alias| alias.to_lowercase().contains(&query))
                    || path.contains(&query)
                {
                    2
                } else {
                    return None;
                };
                Some((rank, note))
            })
            .collect::<Vec<_>>();
        matches.sort_by_key(|(rank, _)| *rank);
        matches
            .into_iter()
            .take(limit)
            .map(|(_, node)| node)
            .collect()
    }

    /// Outgoing mentions in source order, including unresolved targets.
    pub fn outgoing(&self, source: &Path) -> &[LinkOccurrence] {
        self.paths
            .get(source)
            .map_or(&[], |id| self.graph[*id].outgoing.as_slice())
    }

    /// Resolved mentions grouped by source path, in source order within each group. Canvases go last.
    pub fn incoming(&self, target: &Path) -> Vec<Backlinks<'_>> {
        let boards = self.boards.iter().filter(|board| board.node.path != target).map(|board| Backlinks {
            source: &board.node,
            mentions: board.outgoing.iter().filter(|link| link.resolved_path.as_deref() == Some(target)).collect(),
        });
        let mut found = self.incoming_from_notes(target);
        found.extend(boards.filter(|found| !found.mentions.is_empty()));
        found
    }

    fn incoming_from_notes(&self, target: &Path) -> Vec<Backlinks<'_>> {
        let Some(&target) = self.paths.get(target) else {
            // Attachments are not in the graph.
            let to_file = |note: NodeIndex| Backlinks {
                source: &self.graph[note].node,
                mentions: self.graph[note].outgoing.iter().filter(|link| link.resolved_path.as_deref() == Some(target)).collect(),
            };
            return self.graph.node_indices().map(to_file).filter(|found| !found.mentions.is_empty()).collect();
        };
        let mut by_source = BTreeMap::<_, Vec<_>>::new();
        // A note that links to itself does not count.
        for edge in self.graph.edges_directed(target, Incoming).filter(|edge| edge.source() != target) {
            by_source
                .entry(edge.source())
                .or_default()
                .push(*edge.weight());
        }
        by_source
            .into_iter()
            .map(|(id, mut occurrences)| {
                let note = &self.graph[id];
                occurrences.sort_unstable();
                Backlinks {
                    source: &note.node,
                    mentions: occurrences.into_iter().map(|i| &note.outgoing[i]).collect(),
                }
            })
            .collect()
    }

    /// Owned graph projection: includes isolated notes and one edge per resolved
    /// directed pair, irrespective of how many mentions connect that pair.
    pub fn snapshot(&self) -> GraphSnapshot {
        let edges = self
            .graph
            .edge_references()
            .map(|edge| (edge.source(), edge.target()))
            .collect::<BTreeSet<_>>();
        GraphSnapshot {
            nodes: self
                .graph
                .node_weights()
                .map(|note| note.node.clone())
                .collect(),
            edges: edges
                .into_iter()
                .map(|(source, target)| GraphEdge {
                    source: self.graph[source].node.path.clone(),
                    target: self.graph[target].node.path.clone(),
                })
                .collect(),
        }
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn collect_files(
    tree: &[FileTreeNode],
    notes: &mut Vec<NoteNode>,
    attachments: &mut Vec<NoteNode>,
) {
    for entry in tree {
        match entry {
            FileTreeNode::Folder { children, .. } => collect_files(children, notes, attachments),
            FileTreeNode::File {
                path,
                relative_path,
                display_name,
                ..
            } => {
                let files = if is_markdown_file(path) {
                    &mut *notes
                } else {
                    &mut *attachments
                };
                files.push(NoteNode {
                    path: path.clone(),
                    relative_path: relative_path.clone(),
                    label: display_name.clone(),
                });
            }
        }
    }
}
