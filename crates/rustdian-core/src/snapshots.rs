//! Old versions of the notes of a vault, kept outside of it (Fase 6 spec, "Recuperación de archivos").

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::CoreError;

const MINUTE: i64 = 60 * 1000;
const DAY: i64 = 24 * 60 * MINUTE;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Inside the vault, with `/`.
    pub path: String,
    /// Milliseconds since 1970.
    pub time: i64,
    pub text: String,
}

/// One snapshot per line, the newest at the end.
pub struct Snapshots {
    file: PathBuf,
    /// When each note was last kept.
    last: HashMap<String, i64>,
}

impl Snapshots {
    /// Opens the ones of a vault and forgets those older than `days`.
    pub fn open(folder: &Path, vault: &Path, now: i64, days: f64) -> Result<Self, CoreError> {
        let vault = vault.to_string_lossy();
        // FNV-1a: the name has to be the same in every version of the application.
        let hash = vault.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
        let mut snapshots = Self { file: folder.join(format!("{hash:016x}.jsonl")), last: HashMap::new() };
        snapshots.forget_old(now, days)?;
        Ok(snapshots)
    }

    fn read(&self, mut each: impl FnMut(Snapshot)) -> Result<(), CoreError> {
        let file = match fs::File::open(&self.file) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            file => file?,
        };
        for line in BufReader::new(file).split(b'\n') {
            // A line cut by a crash does not take the others with it.
            if let Ok(snapshot) = serde_json::from_slice(&line?) {
                each(snapshot);
            }
        }
        Ok(())
    }

    pub fn paths(&self) -> Vec<String> {
        self.last.keys().cloned().collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// The versions of a note, the newest first.
    pub fn versions(&self, path: &str) -> Result<Vec<Snapshot>, CoreError> {
        let mut versions = Vec::new();
        self.read(|snapshot| {
            if snapshot.path == path {
                versions.push(snapshot);
            }
        })?;
        versions.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.time));
        Ok(versions)
    }

    /// Whether a note was kept less than `minutes` ago.
    pub fn is_recent(&self, path: &str, now: i64, minutes: f64) -> bool {
        self.last.get(path).is_some_and(|last| ((now - last) as f64) < minutes * MINUTE as f64)
    }

    /// Keeps a text unless it is the last one kept.
    pub fn keep(&mut self, path: &str, text: &str, now: i64) -> Result<(), CoreError> {
        let same = self.last.contains_key(path) && self.versions(path)?.first().is_some_and(|last| last.text == text);
        if same { Ok(()) } else { self.add(path, text, now) }
    }

    pub fn add(&mut self, path: &str, text: &str, now: i64) -> Result<(), CoreError> {
        if let Some(folder) = self.file.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut line = serde_json::to_vec(&Snapshot { path: path.into(), time: now, text: text.into() })?;
        line.push(b'\n');
        let mut options = fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&self.file)?.write_all(&line)?;
        self.last.insert(path.into(), now);
        Ok(())
    }

    pub fn forget_old(&mut self, now: i64, days: f64) -> Result<(), CoreError> {
        let oldest = now - (days * DAY as f64) as i64;
        let (mut kept, mut old) = (Vec::new(), false);
        let mut last = HashMap::new();
        let mut failed = None;
        self.read(|snapshot| {
            if snapshot.time <= oldest {
                old = true;
                return;
            }
            match serde_json::to_writer(&mut kept, &snapshot) {
                Ok(()) => kept.push(b'\n'),
                Err(error) => failed = Some(error),
            }
            last.insert(snapshot.path, snapshot.time);
        })?;
        if let Some(error) = failed {
            return Err(error.into());
        }
        if old && let Some(folder) = self.file.parent() {
            let mut temporary = tempfile::NamedTempFile::new_in(folder)?;
            temporary.write_all(&kept)?;
            temporary.as_file().sync_all()?;
            temporary.persist(&self.file).map_err(|error| error.error)?;
        }
        self.last = last;
        Ok(())
    }

    pub fn clear(&mut self) -> Result<(), CoreError> {
        match fs::remove_file(&self.file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => self.last.clear(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_kept_once_per_interval_until_they_expire() {
        let folder = tempfile::tempdir().unwrap();
        let open = |now| Snapshots::open(&folder.path().join("snapshots"), Path::new("/vault"), now, 7.).unwrap();
        let texts = |snapshots: &Snapshots| snapshots.versions("a.md").unwrap().into_iter().map(|old| old.text).collect::<Vec<_>>();
        let mut snapshots = open(0);
        assert!(!snapshots.is_recent("a.md", MINUTE, 5.));
        snapshots.keep("a.md", "uno\ndos", MINUTE).unwrap();
        snapshots.add("b/c.md", "otra", MINUTE).unwrap();
        assert!(snapshots.is_recent("a.md", 5 * MINUTE, 5.));
        assert!(!snapshots.is_recent("a.md", 6 * MINUTE, 5.));
        snapshots.keep("a.md", "uno\ndos", 6 * MINUTE).unwrap();
        assert_eq!(texts(&snapshots).len(), 1);
        snapshots.keep("a.md", "tres", 7 * MINUTE).unwrap();
        // A line that was cut does not hide the others.
        fs::OpenOptions::new().append(true).open(&snapshots.file).unwrap().write_all(b"{\"path\n").unwrap();

        let mut snapshots = open(8 * MINUTE);
        assert_eq!(texts(&snapshots), ["tres", "uno\ndos"]);
        assert_eq!(snapshots.paths(), ["a.md", "b/c.md"]);
        snapshots.forget_old(MINUTE + 7 * DAY, 7.).unwrap();
        assert_eq!((texts(&snapshots), snapshots.paths()), (vec!["tres".to_owned()], vec!["a.md".to_owned()]));
        snapshots.clear().unwrap();
        assert!(texts(&snapshots).is_empty() && snapshots.paths().is_empty());
    }
}
