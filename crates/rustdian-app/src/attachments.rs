//! Files that come from outside into a note (Fase 3 spec, §6.8).

use gpui::{ClipboardEntry, ImageFormat};
use rustdian_core::{copy_into_folder, free_path};

use super::*;

impl AppShell {
    /// Pastes the image of the clipboard as a new file; `false` when there is none.
    pub(super) fn paste_image(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(written) = self.keep_clipboard_image(cx) else { return false };
        self.embed_files(vec![written], cx);
        true
    }

    /// The image of the clipboard, already in the vault.
    pub(super) fn clipboard_image(&mut self, cx: &mut Context<Self>) -> Option<PathBuf> {
        match self.keep_clipboard_image(cx)? {
            Ok(path) => {
                self.refresh_explorer_tree(cx);
                Some(path)
            }
            Err(error) => {
                self.notice(format!("No se pudo adjuntar el archivo: {error}"), cx);
                None
            }
        }
    }

    fn keep_clipboard_image(&self, cx: &Context<Self>) -> Option<std::io::Result<PathBuf>> {
        let item = cx.read_from_clipboard()?;
        let mut images = item.entries().iter().filter_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(image),
            ClipboardEntry::String(_) => None,
        });
        let (Some(image), None) = (images.next(), item.text().filter(|text| !text.is_empty())) else { return None };
        let extension = match image.format {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
            ImageFormat::Webp => "webp",
            ImageFormat::Gif => "gif",
            ImageFormat::Svg => "svg",
            ImageFormat::Bmp => "bmp",
            ImageFormat::Tiff => "tiff",
        };
        let folder = self.attachment_directory()?;
        let name = chrono::Local::now().format("Pasted image %Y%m%d%H%M%S").to_string();
        let path = free_path(&folder, &name, extension);
        Some(std::fs::write(&path, &image.bytes).map(|()| path))
    }

    /// Copies files into the vault and embeds them at the caret.
    pub(super) fn attach_files(&mut self, files: &[PathBuf], cx: &mut Context<Self>) {
        let Some(folder) = self.attachment_directory() else { return };
        let files = files.iter().filter(|file| file.is_file()).cloned().collect::<Vec<_>>();
        let copies = self.import_files(&files, &folder, cx);
        self.embed_files(copies.into_iter().map(Ok).collect(), cx);
    }

    /// Copies files and folders from outside into a folder of the vault. A file that is already in the vault stays where it is.
    pub fn import_files(&mut self, files: &[PathBuf], folder: &Path, cx: &mut Context<Self>) -> Vec<PathBuf> {
        let mut imported = Vec::new();
        for file in files {
            if file.is_file() && self.vault_path(file).is_some() {
                imported.push(file.clone());
                continue;
            }
            match copy_into_folder(file, folder) {
                Ok(copy) => imported.push(copy),
                Err(error) => self.notice(format!("No se pudo copiar el archivo: {error}"), cx),
            }
        }
        self.refresh_explorer_tree(cx);
        imported
    }

    /// Files and folders from outside become cards: the files go with the attachments and the folders in the vault itself.
    pub(super) fn drop_outside_on_board(&mut self, id: usize, dropped: &[PathBuf], at: Point<Pixels>, cx: &mut Context<Self>) {
        let (Some(root), Some(folder)) = (self.explorer.vault_root.clone(), self.attachment_directory()) else { return };
        let mut cards = Vec::new();
        for path in dropped {
            let into = if path.is_dir() { &root } else { &folder };
            for copy in self.import_files(std::slice::from_ref(path), into, cx) {
                if copy.is_dir() {
                    cards.extend(self.switcher_files.iter().map(|file| file.path.clone()).filter(|file| file.starts_with(&copy)));
                } else {
                    cards.push(copy);
                }
            }
        }
        self.add_file_cards(id, cards, self.board_spot(id, at), true, cx);
    }

    fn embed_files(&mut self, files: Vec<std::io::Result<PathBuf>>, cx: &mut Context<Self>) {
        let source = self.layout.active_file_path();
        let (mut links, mut failed) = (Vec::new(), Vec::new());
        for file in files {
            match file {
                Ok(path) => links.extend(self.link_to(&path, source).map(|link| format!("!{link}"))),
                Err(error) => failed.push(error),
            }
        }
        for error in failed {
            self.notice(format!("No se pudo adjuntar el archivo: {error}"), cx);
        }
        if links.is_empty() {
            return;
        }
        if let Some(tab) = self.layout.active_tab_mut() {
            tab.editor.doc.insert_text(&links.join("\n\n"));
            let id = tab.id;
            self.note_edited(id, cx);
        }
        self.refresh_explorer_tree(cx);
    }

    pub(super) fn drop_outside_files(&mut self, tab_id: usize, files: &[PathBuf], position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(group) = self.layout.group_of_tab(tab_id) {
            self.layout.focus_group(group);
        }
        if !self.active_tab_is_editable() {
            return;
        }
        if let Some(tab) = self.layout.active_tab_mut()
            && let Some((line, byte)) = tab.editor.hit_test(position)
        {
            tab.editor.doc.set_cursor_line_byte(line, byte, false);
        }
        self.attach_files(files, cx);
    }

    pub(super) fn pick_attachments(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(files))) = chosen.await {
                let _ = shell.update(cx, |shell, cx| shell.attach_files(&files, cx));
            }
        })
        .detach();
    }
}
