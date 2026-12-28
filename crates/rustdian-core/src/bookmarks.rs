//! The bookmarks of a vault, in the file the original uses (Fase 4 spec, §6).

use std::io::{Error, ErrorKind, Result, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bookmark {
    /// `file`, `folder`, `search`, `graph`, `url`, `group` or one of a newer version.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub ctime: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<Bookmark>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Bookmark {
    fn new(kind: &str) -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self { kind: kind.into(), ctime: now.as_millis() as u64, ..Self::default() }
    }

    pub fn file(path: String) -> Self {
        Self { path: Some(path), ..Self::new("file") }
    }

    pub fn folder(path: String) -> Self {
        Self { path: Some(path), ..Self::new("folder") }
    }

    pub fn search(query: String) -> Self {
        Self { query: Some(query), ..Self::new("search") }
    }

    pub fn graph(options: Value) -> Self {
        Self { options: Some(options), title: Some("Gráfico sin título".into()), ..Self::new("graph") }
    }

    pub fn group(title: String, items: Vec<Bookmark>) -> Self {
        Self { title: Some(title), items: Some(items), ..Self::new("group") }
    }

    /// The contents of a group, or itself.
    pub fn inside(&self) -> &[Bookmark] {
        match &self.items {
            Some(items) if self.is_group() => items,
            _ => std::slice::from_ref(self),
        }
    }

    /// A copy to add now.
    pub fn made_now(self) -> Self {
        Self { ctime: Self::new("").ctime, ..self }
    }

    pub fn is_group(&self) -> bool {
        self.kind == "group"
    }

    pub fn fits_a_tab(&self) -> bool {
        matches!(self.kind.as_str(), "file" | "graph")
    }

    /// Both lead to the same place, whatever they are called.
    pub fn same_target(&self, other: &Self) -> bool {
        matches!(self.kind.as_str(), "file" | "folder" | "search" | "url")
            && (&self.kind, &self.path, &self.subpath, &self.query, &self.url)
                == (&other.kind, &other.path, &other.subpath, &other.query, &other.url)
    }

    pub fn label(&self) -> String {
        match &self.title {
            Some(title) if !title.is_empty() => title.clone(),
            _ => self.default_label(),
        }
    }

    pub fn default_label(&self) -> String {
        match self.kind.as_str() {
            "group" => "Grupo sin título".into(),
            "graph" => "Gráfico sin título".into(),
            "search" => self.query.clone().unwrap_or_default(),
            "url" => self.url.clone().unwrap_or_default(),
            _ => {
                let place = self.place();
                place.rsplit_once('/').map_or(place.clone(), |(_, name)| name.to_owned())
            }
        }
    }

    /// What the bookmark points to, as its window shows it.
    pub fn place(&self) -> String {
        match (&self.query, &self.url, &self.path) {
            (Some(text), ..) | (_, Some(text), _) => text.clone(),
            (.., path) => {
                let path = path.as_deref().unwrap_or_default();
                format!("{}{}", path.strip_suffix(".md").unwrap_or(path), self.subpath.as_deref().unwrap_or_default())
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Bookmarks {
    #[serde(default)]
    pub items: Vec<Bookmark>,
    #[serde(flatten)]
    other: Map<String, Value>,
}

const FILE: &str = ".obsidian/bookmarks.json";

/// A bookmark is named by its position in each group on the way to it.
impl Bookmarks {
    pub fn load(root: &Path) -> Result<Self> {
        match std::fs::read(root.join(FILE)) {
            Ok(json) => serde_json::from_slice(&json).map_err(|error| Error::new(ErrorKind::InvalidData, error)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error),
        }
    }

    pub fn save(&self, root: &Path) -> Result<()> {
        let path = root.join(FILE);
        let folder = path.parent().unwrap_or(root);
        std::fs::create_dir_all(folder)?;
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn get(&self, place: &[usize]) -> Option<&Bookmark> {
        let (&last, groups) = place.split_last()?;
        let mut items = &self.items;
        for &at in groups {
            items = items.get(at)?.items.as_ref()?;
        }
        items.get(last)
    }

    pub fn get_mut(&mut self, place: &[usize]) -> Option<&mut Bookmark> {
        let (&last, group) = place.split_last()?;
        self.list_mut(group)?.get_mut(last)
    }

    /// The contents of a group; `[]` is the top level.
    fn list_mut(&mut self, group: &[usize]) -> Option<&mut Vec<Bookmark>> {
        let mut items = &mut self.items;
        for &at in group {
            let group = items.get_mut(at).filter(|item| item.is_group())?;
            items = group.items.get_or_insert_default();
        }
        Some(items)
    }

    pub fn remove(&mut self, place: &[usize]) -> Option<Bookmark> {
        let (&last, group) = place.split_last()?;
        let list = self.list_mut(group)?;
        (last < list.len()).then(|| list.remove(last))
    }

    /// Adds at the end of a group, and says where it went.
    pub fn push(&mut self, group: &[usize], item: Bookmark) -> Option<Vec<usize>> {
        let list = self.list_mut(group)?;
        list.push(item);
        Some([group, &[list.len() - 1]].concat())
    }

    /// Moves a bookmark to `at` in a group, both as they are before the move.
    pub fn move_to(&mut self, from: &[usize], group: &[usize], at: usize) -> bool {
        let Some((&last, parent)) = from.split_last() else { return false };
        if group.starts_with(from) || self.get(from).is_none() || self.list_mut(group).is_none() {
            return false;
        }
        let (mut group, mut at) = (group.to_vec(), at);
        if group == parent {
            at -= usize::from(at > last);
        } else if group.starts_with(parent) && group[parent.len()] > last {
            group[parent.len()] -= 1;
        }
        let Some(item) = self.remove(from) else { return false };
        if let Some(list) = self.list_mut(&group) {
            list.insert(at.min(list.len()), item);
        }
        true
    }

    pub fn find(&self, test: impl Fn(&Bookmark) -> bool) -> Option<Vec<usize>> {
        fn inside(items: &[Bookmark], test: &dyn Fn(&Bookmark) -> bool) -> Option<Vec<usize>> {
            items.iter().enumerate().find_map(|(at, item)| {
                if test(item) {
                    return Some(vec![at]);
                }
                let rest = inside(item.items.as_deref()?, test)?;
                Some([vec![at], rest].concat())
            })
        }
        inside(&self.items, &test)
    }

    /// Follows a file or folder that moved. The paths are relative to the vault, with `/`.
    pub fn follow(&mut self, from: &str, to: &str) -> bool {
        fn inside(items: &mut [Bookmark], from: &str, to: &str) -> bool {
            let mut changed = false;
            for item in items {
                if let Some(path) = &mut item.path
                    && let Some(rest) = path.strip_prefix(from)
                    && (rest.is_empty() || rest.starts_with('/'))
                {
                    *path = format!("{to}{rest}");
                    changed = true;
                }
                changed |= inside(item.items.as_deref_mut().unwrap_or_default(), from, to);
            }
            changed
        }
        inside(&mut self.items, from, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Bookmarks {
        serde_json::from_str(
            r##"{"items":[{"type":"file","ctime":1,"path":"A.md"},
            {"type":"group","ctime":2,"title":"G","items":[{"type":"file","ctime":3,"path":"Dir/B.md","subpath":"#H"},{"type":"group","ctime":4,"items":[]}]},
            {"type":"nuevo","ctime":5,"cosa":[1]}],"mas":true}"##,
        )
        .unwrap()
    }

    #[test]
    fn saving_keeps_what_it_does_not_know_and_a_broken_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Bookmarks::load(dir.path()).unwrap(), Bookmarks::default());
        let all = sample();
        all.save(dir.path()).unwrap();
        assert_eq!(Bookmarks::load(dir.path()).unwrap(), all);
        let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(text.contains("cosa") && text.contains("mas") && !text.contains("null"));
        std::fs::write(dir.path().join(FILE), "{").unwrap();
        assert!(Bookmarks::load(dir.path()).is_err());
    }

    #[test]
    fn moving_counts_positions_before_the_move() {
        let labels = |all: &Bookmarks, group: &[usize]| -> Vec<u64> {
            let items = if group.is_empty() { &all.items } else { all.get(group).unwrap().items.as_ref().unwrap() };
            items.iter().map(|item| item.ctime).collect()
        };
        let mut all = sample();
        assert!(all.move_to(&[0], &[], 3));
        assert_eq!(labels(&all, &[]), [2, 5, 1]);
        let mut all = sample();
        assert!(all.move_to(&[0], &[1, 1], 0));
        assert_eq!((labels(&all, &[]), labels(&all, &[0, 1])), (vec![2, 5], vec![1]));
        let mut all = sample();
        assert!(!all.move_to(&[1], &[1, 1], 0), "a group does not go into itself");
        assert!(!all.move_to(&[0], &[2], 0), "only groups hold bookmarks");
        assert_eq!(all, sample());
        assert!(all.move_to(&[1, 0], &[], 0));
        assert_eq!((labels(&all, &[]), labels(&all, &[2])), (vec![3, 1, 2, 5], vec![4]));
    }

    #[test]
    fn labels_and_moved_files() {
        let mut all = sample();
        assert_eq!((all.items[0].label(), all.get(&[1, 0]).unwrap().label()), ("A".into(), "B#H".into()));
        assert_eq!(all.get(&[1, 0]).unwrap().place(), "Dir/B#H");
        assert!(all.follow("Dir", "Otra/Dir") && !all.follow("Otra/D", "X"));
        assert_eq!(all.get(&[1, 0]).unwrap().path.as_deref(), Some("Otra/Dir/B.md"));
        assert_eq!(all.find(|item| item.subpath.is_some()), Some(vec![1, 0]));
    }
}
