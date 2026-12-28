//! Escaneo recursivo del Vault, ordenamiento y operaciones CRUD en disco.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::{CoreError, SortOrder, TrashKind, VaultFileEntry};

const WELCOME_NOTE_CONTENT: &str = "\
# Bienvenido

Esta es su nueva *bóveda*.

Cree una nota de algo, [[cree un enlace]], o pruebe organizar sus ideas en carpetas.

Cuando esté listo, borre esta nota y aprópiese de la bóveda.
";

/// Nodo del árbol de archivos del Explorador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileTreeNode {
    Folder {
        name: String,
        path: PathBuf,
        relative_path: PathBuf,
        modified_ms: u64,
        created_ms: u64,
        children: Vec<FileTreeNode>,
    },
    File {
        /// Nombre completo en disco (ej. `Bienvenido.md`).
        name: String,
        /// Título visible sin extensión `.md` (ej. `Bienvenido`).
        display_name: String,
        path: PathBuf,
        relative_path: PathBuf,
        modified_ms: u64,
        created_ms: u64,
    },
}

impl FileTreeNode {
    pub fn path(&self) -> &Path {
        match self {
            Self::Folder { path, .. } | Self::File { path, .. } => path,
        }
    }

    pub fn relative_path(&self) -> &Path {
        match self {
            Self::Folder { relative_path, .. } | Self::File { relative_path, .. } => relative_path,
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            Self::Folder { name, .. } => name,
            Self::File { display_name, .. } => display_name,
        }
    }

    pub fn created_ms(&self) -> u64 {
        match self {
            Self::Folder { created_ms, .. } | Self::File { created_ms, .. } => *created_ms,
        }
    }

    pub fn modified_ms(&self) -> u64 {
        match self {
            Self::Folder { modified_ms, .. } | Self::File { modified_ms, .. } => *modified_ms,
        }
    }

    /// The files and folders inside, at any depth.
    pub fn count(nodes: &[FileTreeNode]) -> (usize, usize) {
        nodes.iter().fold((0, 0), |(files, folders), node| match node {
            Self::File { .. } => (files + 1, folders),
            Self::Folder { children, .. } => {
                let (inner_files, inner_folders) = Self::count(children);
                (files + inner_files, folders + 1 + inner_folders)
            }
        })
    }

    pub fn is_folder(&self) -> bool {
        matches!(self, Self::Folder { .. })
    }

    /// Recolecta recursivamente todas las rutas de carpetas del árbol.
    pub fn collect_folder_paths(nodes: &[FileTreeNode], out: &mut Vec<PathBuf>) {
        for node in nodes {
            if let Self::Folder { path, children, .. } = node {
                out.push(path.clone());
                Self::collect_folder_paths(children, out);
            }
        }
    }

    /// Devuelve la primera ruta de archivo `.md` encontrada en profundidad.
    pub fn first_markdown_file(nodes: &[FileTreeNode]) -> Option<PathBuf> {
        for node in nodes {
            if let Self::File { path, .. } = node
                && is_markdown_file(path)
            {
                return Some(path.clone());
            }
        }
        for node in nodes {
            if let Self::Folder { children, .. } = node {
                if let Some(found) = Self::first_markdown_file(children) {
                    return Some(found);
                }
            }
        }
        None
    }
}

/// Estadísticas rápidas de una nota Markdown leída desde disco.
#[derive(Debug, Clone, Default)]
pub struct NoteStats {
    pub word_count: usize,
    pub char_count: usize,
    pub preview_lines: Vec<String>,
}

/// Devuelve `true` para `.git` y cualquier archivo/carpeta oculto que empiece por `.`.
pub fn is_hidden_name(name: &str) -> bool {
    name.starts_with('.') || name == ".git"
}

/// Devuelve `true` si la ruta corresponde a un archivo Markdown (`.md`).
pub fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

/// The formats that Obsidian shows as an image.
pub fn is_image_file(path: &Path) -> bool {
    has_extension(path, &["bmp", "png", "jpg", "jpeg", "gif", "svg", "webp", "avif"])
}

/// Notes, canvases and bases: what is not an attachment.
pub fn is_document_file(path: &Path) -> bool {
    has_extension(path, &["md", "canvas", "base"])
}

pub fn is_audio_file(path: &Path) -> bool {
    has_extension(path, &["mp3", "wav", "m4a", "3gp", "flac", "ogg", "oga", "opus"])
}

/// The files that the explorer lists: Obsidian leaves out the ones that it cannot open.
pub fn is_listed_file(path: &Path) -> bool {
    let others = ["md", "mp4", "webm", "ogv", "mov", "mkv", "pdf", "canvas", "base"];
    has_extension(path, &others) || is_image_file(path) || is_audio_file(path)
}

fn has_extension(path: &Path, known: &[&str]) -> bool {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
    known.iter().any(|format| extension.eq_ignore_ascii_case(format))
}

/// Asegura que la carpeta del vault exista; opcionalmente crea `Bienvenido.md` si está vacía.
pub fn ensure_vault_directory(
    vault_root: &Path,
    create_welcome_if_empty: bool,
) -> Result<(), CoreError> {
    fs::create_dir_all(vault_root)?;
    if create_welcome_if_empty {
        let has_visible_entries = fs::read_dir(vault_root)?
            .filter_map(Result::ok)
            .any(|entry| {
                let name = entry.file_name();
                !is_hidden_name(&name.to_string_lossy())
            });
        if !has_visible_entries {
            let welcome_path = vault_root.join("Bienvenido.md");
            if !welcome_path.exists() {
                fs::write(&welcome_path, WELCOME_NOTE_CONTENT)?;
            }
        }
    }
    Ok(())
}

/// Escanea recursivamente el vault devolviendo carpetas y archivos `.md` ordenados.
/// Ignora `.git` y archivos/carpetas ocultos (prefijo `.`).
pub fn scan_vault(
    root: &Path,
    sort_order: SortOrder,
    folders_first: bool,
) -> Result<Vec<FileTreeNode>, CoreError> {
    if !root.is_dir() {
        return Err(CoreError::VaultNotFound(root.to_path_buf()));
    }
    scan_dir_recursive(&Scan { root, sort_order, folders_first, all_types: false }, root, 0, &mut None)
}

/// En el mismo recorrido obtiene el árbol Markdown y el inventario visible por fecha.
pub fn scan_vault_with_inventory(
    root: &Path,
    sort_order: SortOrder,
    folders_first: bool,
    all_types: bool,
) -> Result<(Vec<FileTreeNode>, Vec<VaultFileEntry>), CoreError> {
    if !fs::symlink_metadata(root).is_ok_and(|metadata| metadata.is_dir()) {
        return Err(CoreError::VaultNotFound(root.to_path_buf()));
    }
    let mut files = Vec::new();
    let how = Scan { root, sort_order, folders_first, all_types };
    let tree = scan_dir_recursive(&how, root, 0, &mut Some(&mut files))?;
    files.sort_by(|(a_time, a), (b_time, b)| {
        b_time.cmp(a_time).then_with(|| a.relative_path.cmp(&b.relative_path))
    });
    Ok((tree, files.into_iter().map(|(_, file)| file).collect()))
}

const MAX_SCAN_DEPTH: usize = 64;

struct Scan<'a> {
    root: &'a Path,
    sort_order: SortOrder,
    folders_first: bool,
    /// Also lists what cannot be opened here.
    all_types: bool,
}

fn scan_dir_recursive(
    how: &Scan,
    current: &Path,
    depth: usize,
    inventory: &mut Option<&mut Vec<(u64, VaultFileEntry)>>,
) -> Result<Vec<FileTreeNode>, CoreError> {
    if depth > MAX_SCAN_DEPTH {
        return Ok(Vec::new());
    }

    let mut nodes = Vec::new();
    let entries = match fs::read_dir(current) {
        Ok(rd) => rd,
        Err(err) if depth > 0 => {
            eprintln!(
                "Advertencia: no se pudo leer subcarpeta {}: {err}",
                current.display()
            );
            return Ok(Vec::new());
        }
        Err(err) => return Err(CoreError::Io(err)),
    };

    for entry in entries.filter_map(Result::ok) {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if is_hidden_name(&file_name) {
            continue;
        }

        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        // Evitar ciclos de symlinks en escaneo recursivo.
        if file_type.is_symlink() {
            continue;
        }

        let meta = entry.metadata().ok();
        let ms = |time: Option<std::time::SystemTime>| time?.duration_since(UNIX_EPOCH).ok().map(|since| since.as_millis() as u64);
        let modified_ms = ms(meta.as_ref().and_then(|meta| meta.modified().ok())).unwrap_or(0);
        // Some systems do not keep it.
        let created_ms = ms(meta.and_then(|meta| meta.created().ok())).unwrap_or(modified_ms);

        let relative_path = path.strip_prefix(how.root).unwrap_or(&path).to_path_buf();

        if file_type.is_dir() {
            let children = scan_dir_recursive(how, &path, depth + 1, inventory)?;
            nodes.push(FileTreeNode::Folder {
                name: file_name,
                path,
                relative_path,
                modified_ms,
                created_ms,
                children,
            });
        } else if file_type.is_file() {
            let markdown = is_markdown_file(&path);
            let listed = how.all_types || is_listed_file(&path);
            if !listed && inventory.is_none() {
                continue;
            }
            let display_name = if markdown {
                path.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file_name.clone())
            } else {
                file_name.clone()
            };
            if let Some(files) = inventory {
                files.push((modified_ms, VaultFileEntry::new(&path, &display_name, &relative_path)));
            }
            if listed {
                nodes.push(FileTreeNode::File {
                    name: file_name,
                    display_name,
                    path,
                    relative_path,
                    modified_ms,
                    created_ms,
                });
            }
        }
    }

    sort_nodes(&mut nodes, how.sort_order, how.folders_first);
    Ok(nodes)
}

fn sort_nodes(nodes: &mut [FileTreeNode], sort_order: SortOrder, folders_first: bool) {
    // Without the extension.
    let name = |node: &FileTreeNode| match node {
        FileTreeNode::Folder { name, .. } => name.clone(),
        FileTreeNode::File { path, .. } => path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
    };
    let keys = nodes.iter().map(|node| (node.path().to_path_buf(), crate::name_key(&name(node)))).collect::<std::collections::HashMap<_, _>>();
    nodes.sort_by(|a, b| {
        let name_cmp = keys[a.path()].cmp(&keys[b.path()]).then_with(|| a.display_name().cmp(b.display_name()));
        if folders_first {
            match (a.is_folder(), b.is_folder()) {
                (true, false) => return Ordering::Less,
                (false, true) => return Ordering::Greater,
                // Folders do not follow the chosen order.
                (true, true) => return name_cmp,
                (false, false) => {}
            }
        }

        match sort_order {
            SortOrder::NameAsc => name_cmp,
            SortOrder::NameDesc => name_cmp.reverse(),
            SortOrder::ModifiedDesc => b.modified_ms().cmp(&a.modified_ms()).then(name_cmp),
            SortOrder::ModifiedAsc => a.modified_ms().cmp(&b.modified_ms()).then(name_cmp),
            SortOrder::CreatedDesc => b.created_ms().cmp(&a.created_ms()).then(name_cmp),
            SortOrder::CreatedAsc => a.created_ms().cmp(&b.created_ms()).then(name_cmp),
        }
    });
}

/// Crea una nueva nota `.md` en `parent_dir` sin colisión de nombre.
pub fn create_note(parent_dir: &Path, base_name: Option<&str>) -> Result<PathBuf, CoreError> {
    create_note_with_policy(parent_dir, base_name, true)
}

/// Creación no explícita del selector: no agrega un sufijo si el nombre ya existe.
pub fn create_note_if_missing(parent_dir: &Path, stem: &str) -> Result<PathBuf, CoreError> {
    create_note_with_policy(parent_dir, Some(stem), false)
}

fn create_note_with_policy(
    parent_dir: &Path,
    base_name: Option<&str>,
    allow_suffix: bool,
) -> Result<PathBuf, CoreError> {
    if !parent_dir.is_dir() {
        return Err(CoreError::VaultNotFound(parent_dir.to_path_buf()));
    }
    let stem = base_name.unwrap_or("Sin título").trim();
    let stem = if stem.is_empty() { "Sin título" } else { stem };

    let mut candidate = parent_dir.join(format!("{stem}.md"));
    if !allow_suffix {
        fs::File::create_new(&candidate).map_err(|err| {
            if err.kind() == std::io::ErrorKind::AlreadyExists {
                CoreError::AlreadyExists(candidate.clone())
            } else {
                CoreError::Io(err)
            }
        })?;
        return Ok(candidate);
    }
    let mut index = 1usize;
    while candidate.exists() {
        candidate = parent_dir.join(format!("{stem} {index}.md"));
        index += 1;
    }

    fs::write(&candidate, "")?;
    Ok(candidate)
}

/// Crea una nueva carpeta en `parent_dir` sin colisión de nombre.
pub fn create_folder(parent_dir: &Path, base_name: Option<&str>) -> Result<PathBuf, CoreError> {
    if !parent_dir.is_dir() {
        return Err(CoreError::VaultNotFound(parent_dir.to_path_buf()));
    }
    let name = base_name.unwrap_or("Sin nombre").trim();
    let name = if name.is_empty() { "Sin nombre" } else { name };

    let mut candidate = parent_dir.join(name);
    let mut index = 1usize;
    while candidate.exists() {
        candidate = parent_dir.join(format!("{name} {index}"));
        index += 1;
    }

    fs::create_dir(&candidate)?;
    Ok(candidate)
}

/// Ruta que tendría una entrada con otro nombre. Un archivo conserva su extensión.
pub fn renamed_path(old_path: &Path, new_display_name: &str) -> Result<PathBuf, CoreError> {
    let name = new_display_name.trim();
    if matches!(name, "" | "." | "..") || name.contains(['/', '\\', '\0']) {
        return Err(CoreError::InvalidName(new_display_name.to_string()));
    }
    let parent = old_path
        .parent()
        .ok_or_else(|| CoreError::InvalidName("ruta sin directorio padre".into()))?;
    let typed = Path::new(name).extension();
    Ok(parent.join(match old_path.extension() {
        Some(extension) if !old_path.is_dir() && !typed.is_some_and(|typed| typed.eq_ignore_ascii_case(extension)) => {
            format!("{name}.{}", extension.to_string_lossy())
        }
        _ => name.to_owned(),
    }))
}

/// Renombra un archivo `.md` o una carpeta en disco.
/// Para archivos, agrega/conserva `.md` automáticamente si el usuario no lo escribió.
pub fn rename_entry(old_path: &Path, new_display_name: &str) -> Result<PathBuf, CoreError> {
    let new_path = renamed_path(old_path, new_display_name)?;
    if new_path == old_path {
        return Ok(new_path);
    }
    if new_path.exists() {
        return Err(CoreError::AlreadyExists(new_path));
    }

    fs::rename(old_path, &new_path)?;
    Ok(new_path)
}

/// Duplica un archivo o una carpeta entera como `<nombre> 1`, o el siguiente índice libre.
pub fn duplicate_entry(source: &Path) -> Result<PathBuf, CoreError> {
    if !source.exists() {
        return Err(CoreError::VaultNotFound(source.to_path_buf()));
    }
    let name = if source.is_dir() { source.file_name() } else { source.file_stem() };
    let (Some(name), Some(parent)) = (name, source.parent()) else {
        return Err(CoreError::InvalidName(source.display().to_string()));
    };
    let name = name.to_string_lossy();
    let extension = source.extension().filter(|_| !source.is_dir()).unwrap_or_default();
    let target = numbered_path(parent, &name, &extension.to_string_lossy());
    copy_entry(source, &target)?;
    Ok(target)
}

fn numbered_path(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let dot = if extension.is_empty() { "" } else { "." };
    let mut candidates = (1usize..).map(|index| folder.join(format!("{name} {index}{dot}{extension}")));
    candidates.find(|path| !path.exists()).unwrap_or_default()
}

/// `name.extension` in a folder, or `name 1.extension` and so on when it is taken.
pub fn free_path(folder: &Path, name: &str, extension: &str) -> PathBuf {
    let dot = if extension.is_empty() { "" } else { "." };
    let path = folder.join(format!("{name}{dot}{extension}"));
    if path.exists() { numbered_path(folder, name, extension) } else { path }
}

/// Where a file or folder goes inside of another, with a number if its name is taken.
fn free_place(path: &Path, folder: &Path) -> PathBuf {
    let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    match path.is_dir() {
        true => free_path(folder, &part(path.file_name()), ""),
        false => free_path(folder, &part(path.file_stem()), &part(path.extension())),
    }
}

/// Copies a file or a whole folder into another one.
pub fn copy_into_folder(path: &Path, folder: &Path) -> Result<PathBuf, CoreError> {
    let target = free_place(path, folder);
    copy_entry(path, &target)?;
    Ok(target)
}

fn copy_entry(source: &Path, target: &Path) -> std::io::Result<()> {
    if !source.is_dir() {
        return fs::copy(source, target).map(|_| ());
    }
    // Listed before creating the copy, which may be inside of it.
    let entries = fs::read_dir(source)?.collect::<Result<Vec<_>, _>>()?;
    fs::create_dir(target)?;
    for entry in entries {
        // A linked folder may contain itself.
        if entry.file_type()?.is_symlink() && entry.path().is_dir() {
            continue;
        }
        copy_entry(&entry.path(), &target.join(entry.file_name()))?;
    }
    Ok(())
}

/// Mueve un archivo o carpeta a la papelera del sistema. Si falla no se borra nada.
pub fn delete_entry(path: &Path, vault: &Path, kind: TrashKind) -> Result<(), CoreError> {
    if !path.exists() {
        return Err(CoreError::VaultNotFound(path.to_path_buf()));
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    match kind {
        TrashKind::System => trash::delete(path).map_err(|_| CoreError::Trash(name)),
        TrashKind::Vault => {
            // Everything goes side by side, whatever folder it was in; the second with a name gets a 2.
            let folder = vault.join(".trash");
            fs::create_dir_all(&folder)?;
            let (stem, extension) = name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).unwrap_or((&name, ""));
            let dot = if extension.is_empty() { "" } else { "." };
            let mut target = folder.join(&name);
            let mut number = 1;
            while fs::symlink_metadata(&target).is_ok() {
                number += 1;
                target = folder.join(format!("{stem} {number}{dot}{extension}"));
            }
            Ok(fs::rename(path, target)?)
        }
        TrashKind::Permanent if fs::symlink_metadata(path)?.is_dir() => Ok(fs::remove_dir_all(path)?),
        TrashKind::Permanent => Ok(fs::remove_file(path)?),
    }
}

/// Mueve un archivo o carpeta a `folder`, que se crea si hace falta. Si el nombre está en uso, toma otro.
pub fn move_entry(path: &Path, folder: &Path) -> Result<PathBuf, CoreError> {
    if path.parent() == Some(folder) {
        return Ok(path.to_path_buf());
    }
    fs::create_dir_all(folder)?;
    let target = free_place(path, folder);
    fs::rename(path, &target)?;
    Ok(target)
}

/// Lee estadísticas básicas (palabras, caracteres y primeras líneas) de un archivo `.md`.
pub fn read_note_stats(path: &Path) -> NoteStats {
    let Ok(content) = fs::read_to_string(path) else {
        return NoteStats::default();
    };
    let word_count = content.split_whitespace().count();
    let char_count = content.chars().count();
    let preview_lines = content.lines().take(24).map(String::from).collect();
    NoteStats {
        word_count,
        char_count,
        preview_lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_the_next_free_number() {
        let folder = tempfile::tempdir().unwrap();
        let name = |extension| free_path(folder.path(), "foto", extension).file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(name("png"), "foto.png");
        fs::write(folder.path().join("foto.png"), "").unwrap();
        fs::write(folder.path().join("foto 1.png"), "").unwrap();
        assert_eq!((name("png"), name("")), ("foto 2.png".into(), "foto".into()));
    }
    use std::thread;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn scan_ignores_hidden_and_git_and_non_markdown() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/config.md"), "hidden").unwrap();
        fs::create_dir_all(root.join(".obsidian")).unwrap();
        fs::write(root.join(".hidden.md"), "hidden").unwrap();
        fs::write(root.join("readme.txt"), "not markdown").unwrap();
        fs::create_dir_all(root.join("Zeta")).unwrap();
        fs::create_dir_all(root.join("Alfa")).unwrap();
        fs::write(root.join("Alfa/Nota A.md"), "hola mundo").unwrap();
        fs::write(root.join("Beta.md"), "dos").unwrap();

        let tree = scan_vault(root, SortOrder::NameAsc, true).unwrap();
        let names: Vec<&str> = tree.iter().map(FileTreeNode::display_name).collect();
        assert_eq!(names, vec!["Alfa", "Zeta", "Beta"]);

        let desc = scan_vault(root, SortOrder::NameDesc, true).unwrap();
        let desc_names: Vec<&str> = desc.iter().map(FileTreeNode::display_name).collect();
        assert_eq!(desc_names, vec!["Alfa", "Zeta", "Beta"]);

        let mixed = scan_vault(root, SortOrder::NameAsc, false).unwrap();
        let mixed_names: Vec<&str> = mixed.iter().map(FileTreeNode::display_name).collect();
        assert_eq!(mixed_names, vec!["Alfa", "Beta", "Zeta"]);
    }

    #[test]
    fn quick_switcher_inventory_includes_attachments_but_not_hidden_files_or_links() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("Media")).unwrap();
        fs::create_dir(root.join(".obsidian")).unwrap();
        fs::write(root.join("Nota.MD"), "nota").unwrap();
        fs::write(root.join("Media/foto.png"), [0xff]).unwrap();
        fs::write(root.join("README"), "archivo sin extensión").unwrap();
        fs::write(root.join(".oculta.md"), "oculta").unwrap();
        fs::write(root.join(".obsidian/datos.pdf"), "interno").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("Nota.MD"), root.join("enlace.md")).unwrap();
            std::os::unix::fs::symlink(root.join("Media"), root.join("Alias")).unwrap();
        }
        let (tree, files) = scan_vault_with_inventory(root, SortOrder::NameAsc, true, false).unwrap();
        let mut paths: Vec<_> = files.iter().map(|f| f.path.strip_prefix(root).unwrap()).collect();
        paths.sort();
        assert_eq!(paths, [Path::new("Media/foto.png"), Path::new("Nota.MD"), Path::new("README")]);
        assert_eq!(tree, scan_vault(root, SortOrder::NameAsc, true).unwrap());
        assert_eq!(FileTreeNode::count(&tree), (2, 1), "the explorer leaves out unknown formats");
        assert_eq!(FileTreeNode::first_markdown_file(&tree), Some(root.join("Nota.MD")));
    }

    #[test]
    fn quick_switcher_create_does_not_overwrite_or_suffix_an_existing_note() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let note = create_note_if_missing(root, "Nueva").unwrap();
        assert_eq!(note, root.join("Nueva.md"));
        assert_eq!(fs::read_to_string(&note).unwrap(), "");
        fs::write(&note, "contenido").unwrap();
        let err = create_note_if_missing(root, "Nueva").unwrap_err();
        assert!(matches!(err, CoreError::AlreadyExists(path) if path == note));
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
        assert_eq!(fs::read_to_string(&note).unwrap(), "contenido");
        assert_eq!(create_note(root, Some("Nueva")).unwrap(), root.join("Nueva 1.md"));
    }

    #[test]
    fn crud_create_rename_duplicate_and_delete() {
        let dir = tempdir().unwrap();
        let root = dir.path();

        let note1 = create_note(root, None).unwrap();
        assert_eq!(note1.file_name().unwrap(), "Sin título.md");
        let note2 = create_note(root, None).unwrap();
        assert_eq!(note2.file_name().unwrap(), "Sin título 1.md");

        let renamed = rename_entry(&note1, "Mi Primera Nota").unwrap();
        assert_eq!(renamed.file_name().unwrap(), "Mi Primera Nota.md");
        assert!(!note1.exists());
        assert!(renamed.exists());

        // Nombre con separador debe fallar
        assert!(rename_entry(&renamed, "sub/invalido").is_err());

        // Duplicar nota
        fs::write(&renamed, "Contenido de prueba").unwrap();
        let dup = duplicate_entry(&renamed).unwrap();
        assert_eq!(dup.file_name().unwrap(), "Mi Primera Nota 1.md");
        assert_eq!(fs::read_to_string(&dup).unwrap(), "Contenido de prueba");

        // Crear y renombrar carpeta
        let folder = create_folder(root, None).unwrap();
        assert!(folder.is_dir());
        let renamed_folder = rename_entry(&folder, "Proyectos").unwrap();
        assert!(renamed_folder.is_dir());

        // Un adjunto conserva su extensión y una carpeta se copia entera
        let pdf = root.join("Manual.pdf");
        fs::write(&pdf, "pdf").unwrap();
        let pdf = rename_entry(&pdf, "Guía").unwrap();
        assert_eq!(duplicate_entry(&pdf).unwrap(), root.join("Guía 1.pdf"));
        fs::create_dir(renamed_folder.join("sub")).unwrap();
        fs::write(renamed_folder.join("sub/a.md"), "a").unwrap();
        let copy = duplicate_entry(&renamed_folder).unwrap();
        assert_eq!(copy, root.join("Proyectos 1"));
        assert_eq!(fs::read_to_string(copy.join("sub/a.md")).unwrap(), "a");

        // Mover no pisa nada
        assert_eq!(move_entry(&dup, &renamed_folder.join("a/b")).unwrap(), renamed_folder.join("a/b/Mi Primera Nota 1.md"));
        fs::write(&dup, "otra").unwrap();
        assert_eq!(move_entry(&dup, &renamed_folder.join("a/b")).unwrap(), renamed_folder.join("a/b/Mi Primera Nota 1 1.md"));
        let copy = copy_into_folder(&renamed_folder.join("a/b/Mi Primera Nota 1.md"), root).unwrap();
        assert_eq!(copy, root.join("Mi Primera Nota 1.md"));

        // Sin papelera (puede pasar en tempdir) la carpeta queda donde estaba
        let deleted = delete_entry(&renamed_folder, root, TrashKind::System).is_ok();
        assert_eq!(renamed_folder.exists(), !deleted);
        // Que cada corrida no deje una carpeta en la papelera de quien la hace.
        #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
        if deleted {
            let ours = trash::os_limited::list().unwrap().into_iter().filter(|item| item.original_parent == root);
            trash::os_limited::purge_all(ours).unwrap();
        }

        // Estadísticas de nota
        let stats = read_note_stats(&renamed);
        assert_eq!(stats.word_count, 3);
        assert_eq!(stats.char_count, "Contenido de prueba".chars().count());
    }

    #[test]
    fn sort_by_modified_time_orders_newest_first() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let old = root.join("Antigua.md");
        fs::write(&old, "a").unwrap();
        thread::sleep(Duration::from_millis(25));
        let newer = root.join("Nueva.md");
        fs::write(&newer, "b").unwrap();

        let tree = scan_vault(root, SortOrder::ModifiedDesc, true).unwrap();
        let names: Vec<&str> = tree.iter().map(FileTreeNode::display_name).collect();
        assert_eq!(names, vec!["Nueva", "Antigua"]);
    }

    #[test]
    fn the_vault_has_its_own_trash() {
        let vault = std::env::temp_dir().join(format!("rustdian-trash-{}", std::process::id()));
        fs::create_dir_all(vault.join("Carpeta")).unwrap();
        for text in ["uno", "dos"] {
            fs::write(vault.join("Carpeta/Nota.md"), text).unwrap();
            delete_entry(&vault.join("Carpeta/Nota.md"), &vault, TrashKind::Vault).unwrap();
        }
        assert_eq!(fs::read_to_string(vault.join(".trash/Nota.md")).unwrap(), "uno");
        assert_eq!(fs::read_to_string(vault.join(".trash/Nota 2.md")).unwrap(), "dos");
        delete_entry(&vault.join("Carpeta"), &vault, TrashKind::Permanent).unwrap();
        assert!(!vault.join("Carpeta").exists());
        fs::remove_dir_all(&vault).unwrap();
    }
}
