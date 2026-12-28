//! Projects the vault's indexed relationships into the graph's visible nodes.

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Path, PathBuf},
    time::SystemTime,
};

use gpui::Hsla;
use rustdian_core::{Query, knowledge::KnowledgeIndex};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum NodeKey {
    File(PathBuf),
    Tag(String),
    Missing(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub key: NodeKey,
    pub label: String,
    pub path: String,
    pub kind: NodeKind,
    /// When the file appeared, for the timeline.
    pub since: Option<SystemTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKind {
    Note,
    Tag,
    Attachment,
    Missing,
}

#[derive(Default)]
pub(super) struct GraphData {
    nodes: BTreeMap<NodeKey, Node>,
    /// Each link with its place among those of its note.
    edges: BTreeMap<(NodeKey, NodeKey), usize>,
}

/// The nodes on screen; `edges` point into `nodes`.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Shown {
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize)>,
    pub colors: Vec<Option<Hsla>>,
}

#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct ColorGroup {
    pub query: String,
    pub color: GroupColor,
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct GroupColor {
    pub a: f32,
    pub rgb: u32,
}

/// Named as in Obsidian's own `graph.json`.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct GraphOptions {
    #[serde(rename = "search")]
    pub query: String,
    #[serde(rename = "showTags")]
    pub tags: bool,
    #[serde(rename = "showAttachments")]
    pub attachments: bool,
    #[serde(rename = "hideUnresolved")]
    pub existing_only: bool,
    #[serde(rename = "showOrphans")]
    pub orphans: bool,
    #[serde(rename = "colorGroups")]
    pub groups: Vec<ColorGroup>,
    #[serde(rename = "showArrow")]
    pub arrows: bool,
    #[serde(rename = "textFadeMultiplier")]
    pub text_fade: f32,
    #[serde(rename = "nodeSizeMultiplier")]
    pub node_size: f32,
    #[serde(rename = "lineSizeMultiplier")]
    pub link_width: f32,
    #[serde(rename = "localJumps")]
    pub depth: usize,
    #[serde(rename = "localBacklinks")]
    pub incoming: bool,
    #[serde(rename = "localForelinks")]
    pub outgoing: bool,
    #[serde(rename = "localInterlinks")]
    pub neighbors: bool,
}

impl Default for GraphOptions {
    fn default() -> Self {
        Self {
            query: String::new(),
            tags: false,
            attachments: false,
            existing_only: false,
            orphans: true,
            arrows: false,
            text_fade: 0.0,
            node_size: 1.0,
            link_width: 1.0,
            depth: 1,
            incoming: true,
            outgoing: true,
            neighbors: false,
            groups: Vec::new(),
        }
    }
}

/// Colors of new groups, in turn.
pub(super) const GROUP_COLORS: [u32; 9] =
    [0xe05252, 0xe0b152, 0xb1e052, 0x52e052, 0x52e0b1, 0x52b1e0, 0x5252e0, 0xb152e0, 0xe052b1];

impl GraphData {
    pub fn new(index: &KnowledgeIndex) -> Self {
        let mut data = Self::default();
        for (node, kind) in index.notes().map(|node| (node, NodeKind::Note)).chain(
            index
                .attachments()
                .iter()
                .map(|node| (node, NodeKind::Attachment)),
        ) {
            let key = NodeKey::File(node.path.clone());
            let path = node.relative_path.to_string_lossy().replace('\\', "/");
            let since = [index.created(&node.path), index.modified(&node.path)].into_iter().flatten().min();
            data.insert(Node {
                key,
                label: node.label.clone(),
                path,
                kind,
                since,
            });
        }
        let notes = index.shown_notes().map(|note| (note, index.outgoing(&note.path)));
        let boards = index.boards().iter().map(|board| (&board.node, board.outgoing.as_slice()));
        for (note, outgoing) in notes.chain(boards.filter(|(board, _)| !index.hides(board))) {
            let source = NodeKey::File(note.path.clone());
            // Files come first, then missing notes, then tags.
            let (found, missing): (Vec<_>, Vec<_>) = outgoing.iter().partition(|link| link.resolved_path.is_some());
            for link in found.into_iter().chain(missing) {
                let target = if let Some(path) = &link.resolved_path {
                    NodeKey::File(path.clone())
                } else {
                    let label = link
                        .link
                        .target
                        .split('#')
                        .next()
                        .unwrap_or_default()
                        .trim_start_matches('/');
                    if label.is_empty() {
                        continue;
                    }
                    let normalized = label.to_lowercase();
                    let key = NodeKey::Missing(normalized);
                    data.insert(Node {
                        key: key.clone(),
                        label: label.to_owned(),
                        path: label.to_owned(),
                        kind: NodeKind::Missing,
                        since: None,
                    });
                    key
                };
                if source != target {
                    let order = data.edges.len();
                    data.edges.entry((source.clone(), target)).or_insert(order);
                }
            }
            for tag in index.tags(&note.path) {
                let label = format!("#{tag}");
                let key = NodeKey::Tag(label.to_lowercase());
                data.insert(Node {
                    key: key.clone(),
                    label: label.clone(),
                    path: label,
                    kind: NodeKind::Tag,
                    since: None,
                });
                let order = data.edges.len();
                data.edges.entry((source.clone(), key)).or_insert(order);
            }
        }
        // An excluded file is only there if a note links to it.
        let linked: BTreeSet<_> = data.edges.keys().map(|(_, target)| target.clone()).collect();
        for file in index.notes().chain(index.attachments()).filter(|file| index.hides(file)) {
            let key = NodeKey::File(file.path.clone());
            if !linked.contains(&key) {
                data.nodes.remove(&key);
            }
        }
        data
    }

    fn insert(&mut self, node: Node) {
        self.nodes.entry(node.key.clone()).or_insert(node);
    }

    pub fn visible(
        &self,
        index: &KnowledgeIndex,
        options: &GraphOptions,
        local: Option<&Path>,
    ) -> Shown {
        let filter = Query::parse(&options.query, false);
        let root = local.map(|path| NodeKey::File(path.to_path_buf()));
        let mut allowed = self
            .nodes
            .iter()
            .filter(|(key, node)| {
                let show = match node.kind {
                    NodeKind::Tag => options.tags,
                    NodeKind::Attachment => options.attachments,
                    NodeKind::Missing => !options.existing_only,
                    NodeKind::Note => true,
                };
                show && (root.as_ref() == Some(key) || node.matches(&filter, index))
            })
            .map(|(key, _)| key.clone())
            .collect::<BTreeSet<_>>();
        // Tags and missing notes only exist through a note that shows.
        let linked: BTreeSet<_> =
            self.edges.keys().filter(|(source, _)| allowed.contains(source)).map(|(_, target)| target.clone()).collect();
        allowed.retain(|key| matches!(key, NodeKey::File(_)) || linked.contains(key));

        let mut edges: Vec<_> = self
            .edges
            .iter()
            .filter(|((a, b), _)| allowed.contains(a) && allowed.contains(b))
            .map(|(edge, order)| (*order, edge))
            .collect();
        edges.sort_unstable_by_key(|(order, _)| *order);
        let mut edges: Vec<_> = edges.into_iter().map(|(_, edge)| edge).collect();
        if let Some(root) = root.as_ref() {
            let mut neighbors: BTreeMap<&NodeKey, Vec<&NodeKey>> = BTreeMap::new();
            for (a, b) in &edges {
                if options.outgoing {
                    neighbors.entry(a).or_default().push(b);
                }
                if options.incoming {
                    neighbors.entry(b).or_default().push(a);
                }
            }
            let mut seen = BTreeSet::from([root]);
            let mut queue = VecDeque::from([(root, 0)]);
            let mut traversed = BTreeSet::new();
            while let Some((key, depth)) = queue.pop_front() {
                if depth == options.depth {
                    continue;
                }
                for &next in neighbors.get(key).into_iter().flatten() {
                    if seen.insert(next) {
                        traversed.insert((key, next));
                        traversed.insert((next, key));
                        queue.push_back((next, depth + 1));
                    }
                }
            }
            allowed.retain(|key| seen.contains(key));
            edges.retain(|(a, b)| {
                allowed.contains(a)
                    && allowed.contains(b)
                    && (options.neighbors
                        || if a == root {
                            options.outgoing
                        } else if b == root {
                            options.incoming
                        } else {
                            traversed.contains(&(a, b))
                        })
            });
        } else if !options.orphans {
            let connected: BTreeSet<_> = edges.iter().flat_map(|(a, b)| [a, b]).collect();
            allowed.retain(|key| connected.contains(key));
        }
        let by_key: BTreeMap<_, _> = allowed
            .iter()
            .enumerate()
            .map(|(i, key)| (key, i))
            .collect();
        let edges = edges
            .into_iter()
            .filter_map(|(a, b)| Some((*by_key.get(a)?, *by_key.get(b)?)))
            .collect();
        let nodes: Vec<_> = allowed
            .iter()
            .filter_map(|key| self.nodes.get(key).cloned())
            .collect();
        let groups: Vec<_> = options
            .groups
            .iter()
            .map(|group| (Query::parse(&group.query, false), gpui::rgb(group.color.rgb).into()))
            .filter(|(query, _): &(_, Hsla)| !query.is_empty())
            .collect();
        // Groups only color notes.
        let color = |node: &Node| groups.iter().find(|(query, _)| node.matches(query, index)).map(|(_, color)| *color);
        let colors = nodes.iter().map(|node| color(node).filter(|_| node.kind == NodeKind::Note)).collect();
        Shown { nodes, edges, colors }
    }
}

impl Node {
    fn matches(&self, query: &Query, index: &KnowledgeIndex) -> bool {
        match (&self.key, self.kind) {
            (NodeKey::File(path), NodeKind::Note) => {
                query.matches_note(&self.path, index.searchable_text(path).unwrap_or_default())
            }
            (_, NodeKind::Attachment) => query.matches_path(&self.path),
            (_, NodeKind::Tag) => query.matches_tag(&self.path),
            _ => true,
        }
    }
}

impl Shown {
    /// The graph after `step` steps of its history, oldest file first: every file and every link
    /// takes one. `None` once it is whole.
    pub fn at_step(&self, step: usize, orphans: bool) -> Option<Self> {
        let mut files: Vec<_> = (0..self.nodes.len()).filter(|&i| matches!(self.nodes[i].key, NodeKey::File(_))).collect();
        files.sort_by_key(|&i| (self.nodes[i].since.is_none(), self.nodes[i].since));
        let mut links = vec![Vec::new(); self.nodes.len()];
        for &(a, b) in &self.edges {
            links[a].push(b);
        }
        let mut seen = vec![false; self.nodes.len()];
        let mut edges = Vec::new();
        let mut unit = 0;
        for &file in &files {
            if unit > step {
                break;
            }
            seen[file] = true;
            unit += usize::from(orphans);
            for &target in &links[file] {
                if unit < step {
                    edges.push((file, target));
                    seen[target] |= !matches!(self.nodes[target].key, NodeKey::File(_));
                }
                unit += 1;
            }
        }
        if unit <= step {
            return None;
        }
        edges.retain(|&(_, target)| seen[target]);
        if !orphans {
            seen.fill(false);
            for &(a, b) in &edges {
                (seen[a], seen[b]) = (true, true);
            }
        }
        let mut place = vec![0; self.nodes.len()];
        let kept: Vec<_> = (0..self.nodes.len()).filter(|&i| seen[i]).collect();
        for (at, &i) in kept.iter().enumerate() {
            place[i] = at;
        }
        Some(Self {
            nodes: kept.iter().map(|&i| self.nodes[i].clone()).collect(),
            edges: edges.into_iter().map(|(a, b)| (place[a], place[b])).collect(),
            colors: kept.iter().map(|&i| self.colors[i]).collect(),
        })
    }

    /// Steps of the whole history.
    pub fn steps(&self, orphans: bool) -> usize {
        let files = self.nodes.iter().filter(|node| matches!(node.key, NodeKey::File(_))).count();
        self.edges.len() + if orphans { files } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustdian_core::{SortOrder, scan_vault_with_inventory};

    #[test]
    fn global_filters_and_local_depth_preserve_directed_edges() {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "rustdian-graph-test-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        let _fixture = Fixture(root.clone());
        for (name, contents) in [
            ("A.md", "[[B]] #projects\n[[missing]] [[asset.png]]"),
            ("B.md", "[[C]]"),
            ("C.md", "# Target"),
            ("Lonely.md", "# Lonely"),
            ("asset.png", ""),
        ] {
            std::fs::write(root.join(name), contents).unwrap();
        }
        let (tree, files) = scan_vault_with_inventory(&root, SortOrder::NameAsc, true, false).unwrap();
        let index = KnowledgeIndex::rebuild_with_inventory(&tree, &files).unwrap();
        let data = GraphData::new(&index);
        let mut options = GraphOptions {
            tags: true,
            attachments: true,
            existing_only: true,
            orphans: false,
            ..GraphOptions::default()
        };
        let Shown { nodes, edges, .. } = data.visible(&index, &options, None);
        assert!(nodes.iter().any(|node| node.kind == NodeKind::Tag));
        assert!(nodes.iter().any(|node| node.kind == NodeKind::Attachment));
        assert!(
            nodes
                .iter()
                .all(|node| node.label != "Lonely" && node.kind != NodeKind::Missing)
        );
        assert!(
            edges
                .iter()
                .any(|&(a, b)| nodes[a].label == "B" && nodes[b].label == "C")
        );

        options.tags = false;
        options.attachments = false;
        let Shown { nodes, .. } = data.visible(&index, &options, Some(&root.join("A.md")));
        assert_eq!(
            nodes
                .iter()
                .map(|node| node.label.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"]
        );
        options.depth = 2;
        let Shown { nodes, .. } = data.visible(&index, &options, Some(&root.join("A.md")));
        assert_eq!(
            nodes
                .iter()
                .map(|node| node.label.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "C"]
        );
    }

    /// The notes of the measured vault and what its animation showed at each step.
    #[test]
    fn history_adds_files_and_links_one_by_one() {
        let node = |name: &str, missing: bool, at: u64| Node {
            key: if missing { NodeKey::Missing(name.into()) } else { NodeKey::File(name.into()) },
            label: name.into(),
            path: name.into(),
            kind: if missing { NodeKind::Missing } else { NodeKind::Note },
            since: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(at)),
        };
        let names = ["Beta", "Delta", "Gamma", "Huerfana", "Inicio", "Prop", "Prop2", "Prueba"];
        let ages = [0, 0, 0, 0, 5, 6, 7, 1];
        let mut nodes: Vec<_> = names.iter().zip(ages).map(|(name, at)| node(name, false, at)).collect();
        nodes.push(node("No existe", true, 0));
        let graph = Shown {
            colors: vec![None; nodes.len()],
            nodes,
            edges: vec![(0, 4), (0, 2), (1, 0), (2, 1), (4, 0), (4, 2), (4, 8)],
        };
        let at = |step| graph.at_step(step, true).map(|shown| (shown.nodes.len(), shown.edges.len()));
        assert_eq!(
            [1, 2, 3, 5, 7, 8, 9, 13].map(at),
            [(1, 0), (1, 0), (2, 0), (3, 2), (4, 3), (5, 3), (6, 4), (8, 7)].map(Some)
        );
        assert_eq!((at(graph.steps(true) + 1), graph.steps(true)), (None, 15));
        let linked = graph.at_step(1, false).unwrap();
        assert!(linked.nodes.iter().all(|node| node.label != "Huerfana"));
    }

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}
