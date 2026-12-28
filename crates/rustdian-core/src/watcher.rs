//! File watcher en tiempo real basado en `notify` con debounce en hilo de fondo.
//!
//! Nunca bloquea el hilo de UI: observa el vault en un hilo dedicado y publica
//! las rutas que cambiaron por un canal `std::sync::mpsc::Receiver`.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::{CoreError, is_hidden_name};

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(120);

/// Observador activo de un directorio Vault.
/// Al hacer `drop`, detiene el watcher y libera el hilo de fondo limpiamente.
pub struct VaultWatcher {
    root: PathBuf,
    stop_flag: Arc<AtomicBool>,
    _watcher: RecommendedWatcher,
    _debounce_thread: Option<JoinHandle<()>>,
}

impl VaultWatcher {
    /// Inicia un `RecommendedWatcher` recursivo sobre `vault_root` y devuelve el watcher
    /// junto al receptor de cambios ya filtrados y con debounce.
    pub fn start(vault_root: PathBuf) -> Result<(Self, Receiver<Vec<PathBuf>>), CoreError> {
        if !vault_root.is_dir() {
            return Err(CoreError::VaultNotFound(vault_root));
        }

        let (raw_tx, raw_rx) = mpsc::channel::<notify::Result<Event>>();
        let (debounced_tx, debounced_rx) = mpsc::channel::<Vec<PathBuf>>();

        let mut watcher = RecommendedWatcher::new(
            move |res| {
                let _ = raw_tx.send(res);
            },
            Config::default(),
        )
        .map_err(|err| CoreError::Watcher(err.to_string()))?;

        watcher
            .watch(&vault_root, RecursiveMode::Recursive)
            .map_err(|err| CoreError::Watcher(err.to_string()))?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let root_for_thread = vault_root.clone();

        let handle = thread::Builder::new()
            .name("rustdian-vault-watcher".into())
            .spawn(move || {
                let mut dirty_since: Option<Instant> = None;
                let mut changed: Vec<PathBuf> = Vec::new();
                loop {
                    if stop_clone.load(Ordering::Relaxed) {
                        break;
                    }

                    let received = match dirty_since {
                        Some(since) => {
                            let timeout = DEBOUNCE_WINDOW.saturating_sub(since.elapsed());
                            raw_rx.recv_timeout(timeout)
                        }
                        None => raw_rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };

                    match received {
                        Ok(Ok(event)) => {
                            if is_relevant_event(&root_for_thread, &event) {
                                dirty_since = Some(Instant::now());
                                for path in event.paths {
                                    if !changed.contains(&path) {
                                        changed.push(path);
                                    }
                                }
                            }
                        }
                        Ok(Err(_)) => {}
                        Err(RecvTimeoutError::Timeout) => {
                            if let Some(since) = dirty_since {
                                if since.elapsed() >= DEBOUNCE_WINDOW {
                                    dirty_since = None;
                                    if debounced_tx.send(std::mem::take(&mut changed)).is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })
            .map_err(|err| CoreError::Watcher(err.to_string()))?;

        Ok((
            Self {
                root: vault_root,
                stop_flag,
                _watcher: watcher,
                _debounce_thread: Some(handle),
            },
            debounced_rx,
        ))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Drop for VaultWatcher {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn is_relevant_event(root: &Path, event: &Event) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    if event.paths.is_empty() {
        return true;
    }
    event.paths.iter().any(|path| !path_has_hidden_segment(root, path))
}

fn path_has_hidden_segment(root: &Path, path: &Path) -> bool {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components().any(|comp| match comp {
        Component::Normal(seg) => is_hidden_name(&seg.to_string_lossy()),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn watcher_detects_external_markdown_creation() {
        let dir = tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let (_watcher, rx) = VaultWatcher::start(root.clone()).expect("start watcher");

        fs::write(root.join("externa.md"), "hola desde disco").unwrap();

        let received = rx.recv_timeout(Duration::from_secs(3));
        assert!(received.is_ok(), "el watcher debe detectar cambios externos");
    }
}
