//! Keeps links pointing at the same notes after a file is renamed, moved or merged (Fase 5 spec, §13).

use std::path::{Path, PathBuf};

use crate::{LinkPathFormat, is_markdown_file};

use super::{
    BoardNote, KnowledgeIndex, LinkOccurrence, NoteNode, Property, PropertyValue, Wikilink, escape_link, format_frontmatter, parse_frontmatter, parse_internal_links,
};

/// Files or folders that now live somewhere else, each from where to where. A merged note became part of another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub paths: Vec<(PathBuf, PathBuf)>,
    pub merged: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelinkedNote {
    pub path: PathBuf,
    /// The text the links were found in.
    pub was: String,
    pub text: String,
    pub links: usize,
}

impl Moved {
    fn now(&self, path: &Path) -> PathBuf {
        rebase(path, self.paths.iter().map(|(from, to)| (from, to)))
    }

    fn before(&self, path: &Path) -> PathBuf {
        rebase(path, self.paths.iter().map(|(from, to)| (to, from)))
    }
}

fn rebase<'a>(path: &Path, mut moves: impl Iterator<Item = (&'a PathBuf, &'a PathBuf)>) -> PathBuf {
    let moved = moves.find_map(|(from, to)| {
        let rest = path.strip_prefix(from).ok()?;
        Some(if rest.as_os_str().is_empty() { to.clone() } else { to.join(rest) })
    });
    moved.unwrap_or_else(|| path.to_path_buf())
}

/// The notes whose links stopped reaching what they reached in `before`, already corrected.
pub fn relink(before: &KnowledgeIndex, after: &KnowledgeIndex, moved: &Moved, format: LinkPathFormat) -> Vec<RelinkedNote> {
    let mut changed = Vec::new();
    let relink_text = |note: &NoteNode, text: &str| -> Option<(String, usize)> {
        let source = if moved.merged { note.path.clone() } else { moved.before(&note.path) };
        let mut result = String::with_capacity(text.len());
        let (mut copied, mut count) = (0, 0);
        for link in parse_internal_links(text) {
            // Links to a heading of their own note have no file to correct.
            let file = link.target.split('#').next().unwrap_or_default();
            if file.is_empty() || link.range.start < copied {
                continue;
            }
            // As in the original, a link is written again as soon as the files it may mean are others.
            let was = before.candidates(Some(&source), &link.target);
            let Some(target) = was.first().map(|target| moved.now(&target.path)) else { continue };
            let now = after.candidates(Some(&note.path), &link.target);
            if now.iter().map(|note| &note.path).eq(was.iter().map(|note| &note.path)) {
                continue;
            }
            let Some(node) = after.notes().chain(after.attachments()).find(|node| node.path == target) else { continue };
            let Some(mut name) = after.format_link_target(node, Some(&note.path), format) else { continue };
            let written = &text[link.range.clone()];
            if !written.contains("[[") && is_markdown_file(&node.path) {
                name.push_str(".md");
            }
            if name == file {
                continue;
            }
            let Some(fixed) = rewritten(written, &link, &name, None) else { continue };
            result.push_str(&text[copied..link.range.start]);
            result.push_str(&fixed);
            copied = link.range.end;
            count += 1;
        }
        result.push_str(&text[copied..]);
        (count > 0).then_some((result, count))
    };
    for note in after.notes() {
        let Some(was) = after.note_text(&note.path) else { continue };
        if let Some((text, links)) = relink_text(note, was) {
            changed.push(RelinkedNote { path: note.path.clone(), was: was.to_owned(), text, links });
        }
    }
    for board in after.boards() {
        // The cards that show the file already follow it.
        let followed = |link: &&LinkOccurrence| link.link.range.is_empty() && link.resolved_path.as_ref().is_some_and(|path| moved.paths.iter().any(|(from, _)| path.starts_with(from)));
        let was = before.board(&moved.before(&board.node.path)).filter(|_| !moved.merged);
        let shown = was.map_or(0, |board| board.outgoing.iter().filter(followed).count());
        changed.extend(relink_board(board, shown, |text| relink_text(&board.node, text)));
    }
    changed
}

/// `links` are those that need no change.
fn relink_board(board: &BoardNote, mut links: usize, fix: impl Fn(&str) -> Option<(String, usize)>) -> Option<RelinkedNote> {
    let mut canvas = (*board.canvas).clone();
    let mut text = board.was.clone();
    let already = links;
    for own in canvas.nodes.iter_mut().filter(|card| card.kind == "text").filter_map(|card| card.text.as_mut()) {
        if let Some((fixed, count)) = fix(own) {
            *own = fixed;
            links += count;
        }
    }
    if links > already {
        text = canvas.to_text().ok()?;
    }
    (links > 0).then(|| RelinkedNote { path: board.node.path.clone(), was: board.was.clone(), text, links })
}

/// A heading as links write it.
pub fn heading_target(text: &str) -> String {
    let text = text.replace(['#', '|', '^', ':', '[', ']', '\\'], " ").replace("%%", " ");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Headings of a note that changed their name or went to another note.
pub struct MovedHeadings<'a> {
    pub note: &'a Path,
    /// How links write each of them, before and after.
    pub names: &'a [(String, String)],
    /// The file part of the links to the note where they are now, if it is another one.
    pub into: Option<&'a str>,
}

impl MovedHeadings<'_> {
    /// The text of the note at `source` with its links corrected, and how many there were.
    pub fn relink(&self, index: &KnowledgeIndex, source: &Path, text: &str) -> Option<(String, usize)> {
        let (mut result, mut copied, mut count) = (String::with_capacity(text.len()), 0, 0);
        for link in parse_internal_links(text) {
            let Some((file, heading)) = link.target.split_once('#') else { continue };
            let old = heading.rsplit('#').next().unwrap_or_default().to_lowercase();
            let Some((_, new)) = self.names.iter().find(|(name, _)| name.to_lowercase() == old) else { continue };
            let same = if file.is_empty() {
                source == self.note
            } else {
                index.resolve_from(source, file).is_some_and(|node| node.path == self.note)
            };
            if !same || link.range.start < copied {
                continue;
            }
            let written = &text[link.range.clone()];
            let Some(fixed) = rewritten(written, &link, self.into.unwrap_or(file), Some(new)) else { continue };
            result.push_str(&text[copied..link.range.start]);
            result.push_str(&fixed);
            copied = link.range.end;
            count += 1;
        }
        result.push_str(&text[copied..]);
        (count > 0).then_some((result, count))
    }

    /// The other notes that change.
    pub fn relink_others(&self, index: &KnowledgeIndex) -> Vec<RelinkedNote> {
        let others = index.notes().filter(|note| note.path != self.note);
        others
            .filter_map(|note| {
                let was = index.note_text(&note.path)?;
                let (text, links) = self.relink(index, &note.path, was)?;
                Some(RelinkedNote { path: note.path.clone(), was: was.to_owned(), text, links })
            })
            .chain(index.boards().iter().filter_map(|board| relink_board(board, 0, |text| self.relink(index, &board.node.path, text))))
            .collect()
    }
}

/// The last part of a path, without the extension of notes.
fn shown_name(path: &str) -> &str {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(".md").unwrap_or(name)
}

/// The same link to `name`, with its syntax untouched, and its heading too unless there is another.
/// The shown text changes only when it was the name of the file or its path.
fn rewritten(source: &str, link: &Wikilink, name: &str, heading: Option<&str>) -> Option<String> {
    let part = heading.map_or_else(
        || link.target.find('#').map_or("", |at| &link.target[at..]).to_owned(),
        |heading| format!("#{heading}"),
    );
    if let Some(inner) = source.strip_prefix("[[") {
        let shown = inner.find('|').map_or("]]", |at| &inner[at..]);
        let bar = if link.alias.is_some() && inner[..inner.len() - shown.len()].ends_with('\\') { "\\" } else { "" };
        if link.target.contains('/') && link.alias.as_deref() == Some(shown_name(&link.target)) {
            return Some(format!("[[{name}{part}{bar}|{}]]", shown_name(name)));
        }
        return Some(format!("[[{name}{part}{bar}{shown}"));
    }
    // `[text](url "title")`: only the url changes, so its fragment is taken as it was written.
    let open = source.rfind("](")? + 2;
    let rest = &source[open..];
    let end = match rest.strip_prefix('<') {
        Some(inside) => inside.find('>')? + 2,
        None => rest.find([' ', ')'])?,
    };
    let url = rest[..end].trim_matches(['<', '>']);
    let fragment = url.find('#').map_or("", |at| &url[at..]);
    // A url in angle brackets holds spaces as they are.
    let escaped = |text: &str| if rest.starts_with('<') { text.to_owned() } else { escape_link(text) };
    let path = escaped(name);
    let fragment = heading.map_or_else(|| fragment.to_owned(), |heading| format!("#{}", escaped(heading)));
    let was_note = !Path::new(name).extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        && url.split('#').next()?.to_lowercase().ends_with(".md");
    let extension = if was_note { ".md" } else { "" };
    let before = &source[..open];
    let text = &before[before.find('[')? + 1..open - 2];
    let old = link.target.split('#').next().unwrap_or_default();
    let new = match text.trim() {
        text if text == shown_name(old) => Some(shown_name(name)),
        text if text.contains('/') && text == old.strip_suffix(".md").unwrap_or(old) => Some(name.strip_suffix(".md").unwrap_or(name)),
        _ => None,
    };
    let before = new.map_or_else(|| before.to_owned(), |new| format!("{}{new}](", &before[..=before.find('[').unwrap_or(0)]));
    let (left, right) = if rest.starts_with('<') { ("<", ">") } else { ("", "") };
    Some(format!("{before}{left}{path}{extension}{fragment}{right}{}", &rest[end..]))
}

/// Joins two properties with the same name: lists and maps are united, otherwise the new value wins unless it is null.
pub fn merge_property(value: &mut PropertyValue, added: PropertyValue) {
    match (value, added) {
        (_, PropertyValue::Null) => {}
        (PropertyValue::Sequence(items), PropertyValue::Sequence(more)) => {
            for item in more {
                // As in the original, two maps are never the same item.
                if item.is_mapping() || !items.contains(&item) {
                    items.push(item);
                }
            }
        }
        (PropertyValue::Mapping(values), PropertyValue::Mapping(more)) => {
            for (key, added) in more {
                merge_property(values.entry(key).or_insert(PropertyValue::Null), added);
            }
        }
        (value, added) => *value = added,
    }
}

/// Adds the properties of a note or a template to those of another.
pub fn merge_properties(properties: &mut Vec<Property>, added: Vec<Property>) {
    for Property { key, value } in added {
        match properties.iter_mut().find(|property| property.key == key) {
            Some(property) => merge_property(&mut property.value, value),
            None => properties.push(Property { key, value }),
        }
    }
}

/// `target` with `source` below its text, or above it, and the properties of both.
pub fn merge_notes(target: &str, source: &str, above: bool) -> Result<String, super::FrontmatterError> {
    let (target_header, source_header) = (parse_frontmatter(target)?, parse_frontmatter(source)?);
    let body = |text: &str, end: Option<usize>| text[end.unwrap_or(0)..].to_owned();
    let target_end = target_header.as_ref().map(|header| header.span.end);
    let (mut first, mut second) =
        (body(target, target_end), body(source, source_header.as_ref().map(|header| header.span.end)));
    if above {
        std::mem::swap(&mut first, &mut second);
    }
    while !first.is_empty() && !first.ends_with("\n\n") {
        first.push('\n');
    }
    let added = source_header.map_or_else(Vec::new, |header| header.properties);
    // The header of the target is rewritten only when there is something to add to it.
    let header = if added.is_empty() {
        target[..target_end.unwrap_or(0)].to_owned()
    } else {
        let mut properties = target_header.map_or_else(Vec::new, |header| header.properties);
        merge_properties(&mut properties, added);
        format_frontmatter(&properties, target.contains("\r\n"), target.starts_with('\u{feff}'))?
    };
    Ok(header + &first + &second)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{scan_vault_with_inventory, SortOrder};
    use std::fs;

    fn index(root: &Path) -> KnowledgeIndex {
        let (tree, files) = scan_vault_with_inventory(root, SortOrder::NameAsc, true, false).unwrap();
        KnowledgeIndex::rebuild_with_inventory(&tree, &files).unwrap()
    }

    /// Measured in the original: renaming a heading and taking it to another note.
    #[test]
    fn headings_take_their_links_with_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (note, other) = (root.join("Ex.md"), root.join("Ex2.md"));
        fs::write(&note, "## Uno dos\nfin [[#Uno dos]] y [[Ex#Uno dos|x]]\n").unwrap();
        fs::write(&other, "ver [[Ex#Uno dos]] y ![[Ex#Uno dos]] y [a](Ex.md#Uno%20dos) y [[Ex#Tres]]\n").unwrap();
        let index = index(&root);
        let names = [("Uno dos".to_owned(), "Nuevo".to_owned())];
        let renamed = MovedHeadings { note: &note, names: &names, into: None };
        let others = renamed.relink_others(&index);
        assert_eq!(others[0].text, "ver [[Ex#Nuevo]] y ![[Ex#Nuevo]] y [a](Ex.md#Nuevo) y [[Ex#Tres]]\n");
        let own = renamed.relink(&index, &note, "fin [[#Uno dos]] y [[Ex#Uno dos|x]]");
        assert_eq!(own, Some(("fin [[#Nuevo]] y [[Ex#Nuevo|x]]".into(), 2)));
        let taken = MovedHeadings { into: Some("Nuevo"), ..renamed };
        let own = taken.relink(&index, &note, "fin [[#Uno dos]] y [[Ex#Uno dos|x]]");
        assert_eq!(own, Some(("fin [[Nuevo#Nuevo]] y [[Nuevo#Nuevo|x]]".into(), 2)));
    }

    /// The expected text is what the original wrote for the same vault.
    #[test]
    fn renaming_corrects_every_kind_of_link_and_moving_a_unique_name_none() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("zzF")).unwrap();
        fs::write(root.join("zzD.md"), "# D\n[[#D]]").unwrap();
        fs::write(
            root.join("zzE.md"),
            "---\nrel: \"[[zzD]]\"\n---\n[[zzD]] y [x](zzD.md) y [[zzD.md]] y ![](zzD.md#D) [[zzD|al]] ![[zzD#D|al]] [[ZZd]] `[[zzD]]`",
        )
        .unwrap();
        let before = index(&root);
        fs::rename(root.join("zzD.md"), root.join("zz Q.md")).unwrap();
        let moved = Moved { paths: vec![(root.join("zzD.md"), root.join("zz Q.md"))], merged: false };
        let after = index(&root);
        let fixed = relink(&before, &after, &moved, LinkPathFormat::Shortest);
        assert_eq!(fixed.len(), 1);
        assert_eq!(fixed[0].links, 8);
        assert_eq!(
            fixed[0].text,
            "---\nrel: \"[[zz Q]]\"\n---\n[[zz Q]] y [x](zz%20Q.md) y [[zz Q]] y ![](zz%20Q.md#D) [[zz Q|al]] ![[zz Q#D|al]] [[zz Q]] `[[zzD]]`"
        );
        fs::write(&fixed[0].path, &fixed[0].text).unwrap();
        let before = index(&root);
        fs::rename(root.join("zz Q.md"), root.join("zzF/zz Q.md")).unwrap();
        let moved = Moved { paths: vec![(root.join("zz Q.md"), root.join("zzF/zz Q.md"))], merged: false };
        assert_eq!(relink(&before, &index(&root), &moved, LinkPathFormat::Shortest), []);
    }

    /// Rules read in the original: `Ibe` compares the files a link may mean, and `zd` writes it again.
    #[test]
    fn shown_names_follow_and_repeated_names_get_their_path() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::create_dir(root.join("a")).unwrap();
        fs::create_dir(root.join("b")).unwrap();
        for file in ["a/N.md", "b/N.md"] {
            fs::write(root.join(file), "").unwrap();
        }
        fs::write(root.join("E.md"), "[[a/N|N]] [[a/N|otro]] [N](a/N.md) [a/N](a/N.md)\n\n| x |\n| - |\n| [[a/N\\|n]] |\n").unwrap();
        let before = index(&root);
        fs::rename(root.join("a/N.md"), root.join("b/M.md")).unwrap();
        let moved = Moved { paths: vec![(root.join("a/N.md"), root.join("b/M.md"))], merged: false };
        let fixed = relink(&before, &index(&root), &moved, LinkPathFormat::Shortest);
        assert_eq!(fixed[0].text, "[[M|M]] [[M|otro]] [M](M.md) [M](M.md)\n\n| x |\n| - |\n| [[M\\|n]] |\n");
        fs::rename(root.join("b/M.md"), root.join("a/N.md")).unwrap();
        fs::write(root.join("E.md"), "[[N]]").unwrap();
        let before = index(&root);
        fs::rename(root.join("b/N.md"), root.join("N 2.md")).unwrap();
        let moved = Moved { paths: vec![(root.join("b/N.md"), root.join("N 2.md"))], merged: false };
        assert_eq!(relink(&before, &index(&root), &moved, LinkPathFormat::Shortest), []);
        fs::rename(root.join("N 2.md"), root.join("b/N.md")).unwrap();
        let before = index(&root);
        fs::create_dir(root.join("cc")).unwrap();
        fs::rename(root.join("b/N.md"), root.join("cc/N.md")).unwrap();
        let moved = Moved { paths: vec![(root.join("b/N.md"), root.join("cc/N.md"))], merged: false };
        assert_eq!(relink(&before, &index(&root), &moved, LinkPathFormat::Shortest)[0].text, "[[a/N]]");
    }

    #[test]
    fn links_to_a_merged_note_reach_the_note_that_absorbed_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for (name, text) in [("A.md", "a"), ("B.md", "b"), ("C.md", "[[A]] y [[B]]")] {
            fs::write(root.join(name), text).unwrap();
        }
        let before = index(&root);
        fs::remove_file(root.join("A.md")).unwrap();
        let moved = Moved { paths: vec![(root.join("A.md"), root.join("B.md"))], merged: true };
        let fixed = relink(&before, &index(&root), &moved, LinkPathFormat::Shortest);
        assert_eq!(fixed[0].text, "[[B]] y [[B]]");
    }

    #[test]
    fn merging_joins_properties_and_leaves_a_blank_line_between_texts() {
        let (target, source) =
            ("---\ntags: [dos]\nk: 2\nm: x\n---\n# B\ntexto b\n", "---\ntags: [uno]\nk: 1\n---\n# A\ntexto a\n");
        let header = "---\ntags:\n  - dos\n  - uno\nk: 1\nm: x\n---\n";
        assert_eq!(merge_notes(target, source, false).unwrap(), format!("{header}# B\ntexto b\n\n# A\ntexto a\n"));
        assert_eq!(merge_notes(target, source, true).unwrap(), format!("{header}# A\ntexto a\n\n# B\ntexto b\n"));
        assert_eq!(merge_notes("# B\ntexto b\n\n\n", "# A\ntexto a", false).unwrap(), "# B\ntexto b\n\n\n# A\ntexto a");
        assert_eq!(merge_notes("b", "a", false).unwrap(), "b\n\na");
        // Measured in the original.
        let target = "---\nAa: 1\nb: 2\nd: 5\nn: t\nm: {x: 1, l: [1]}\nz: [A, 1]\n---\n";
        let source = "---\naa: 2\nb: \"\"\nd: []\nn:\nm: {y: 2, x: 3, l: [2]}\nz: [a, \"1\"]\n---\n";
        let merged = "---\nAa: 1\nb: \"\"\nd: []\nn: t\nm:\n  x: 3\n  l:\n    - 1\n    - 2\n  y: 2\nz:\n  - A\n  - 1\n  - a\n  - \"1\"\naa: 2\n---\n";
        assert_eq!(merge_notes(target, source, false).unwrap(), merged);
    }
}
