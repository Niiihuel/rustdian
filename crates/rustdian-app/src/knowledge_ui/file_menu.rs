//! The menus of files and folders, in the explorer and in the graph (Fase 5 spec, §11).

use super::*;
use crate::shell::name_edit::NamePlace;
use crate::shell::popup_menu::MenuItem;

type Items = Vec<Option<MenuItem>>;

/// shortcut: these wait for windows of their own, bases and file history.
pub(super) fn pending(label: &'static str, icon: ObsidianIcon) -> Option<MenuItem> {
    Some(MenuItem::new(label, Some(icon), |_, _, _| {}).disabled(true))
}

fn item(
    label: &'static str,
    icon: ObsidianIcon,
    path: &Path,
    run: impl Fn(&mut AppShell, PathBuf, &mut Context<AppShell>) + 'static,
) -> Option<MenuItem> {
    let path = path.to_path_buf();
    Some(MenuItem::new(label, Some(icon), move |shell, _, cx| run(shell, path.clone(), cx)))
}

impl AppShell {
    /// What the file of a card offers: to open it, about it, and where it is.
    pub(in crate::shell) fn file_card_items(&self, path: &Path) -> [Items; 3] {
        [
            vec![
                item("Abrir en pestaña nueva", ObsidianIcon::FilePlus, path, |shell, path, cx| shell.explorer_open_file(path, true, cx)).filter(|_| is_markdown_file(path)),
                pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2),
                None,
                item("Renombrar", ObsidianIcon::EditThree, path, |shell, path, cx| shell.ask_file_name(path, cx)),
                item("Mover archivo a...", ObsidianIcon::FolderTree, path, |shell, path, cx| shell.request_move(path, cx)),
                self.bookmark_item(path),
                item("Combinar el archivo entero con...", ObsidianIcon::GitMerge, path, |shell, path, cx| shell.choose_merge(path, cx)).filter(|_| is_markdown_file(path)),
            ],
            vec![
                open_outside(path),
                show_in_folder(path),
                item("Mostrar en el explorador de archivos", ObsidianIcon::FolderOpen, path, |shell, path, cx| shell.reveal_in_explorer(path, cx)),
            ],
            vec![self.copy_path_item(path)],
        ]
    }

    pub(in crate::shell) fn show_pane_menu(&mut self, tab: usize, button: Bounds<Pixels>, cx: &mut Context<Self>) {
        let items = self.pane_items(tab);
        self.show_menu_under(tab, button, items, cx);
    }

    /// The menu of a tab: how to close it, and for the one being seen also what its pane offers.
    pub(in crate::shell) fn show_note_tab_menu(&mut self, id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(group) = self.layout.group_of_tab(id).and_then(|group| self.layout.find_group(group)) else { return };
        let Some(at) = group.tabs.iter().position(|tab| tab.id == id) else { return };
        let (group_id, seen, pinned) = (group.id, group.active_tab == at, group.tabs[at].pinned);
        let docked = self.layout.zone_of(group_id) != Some(Zone::Center);
        let panel = match group.tabs[at].kind {
            TabKind::Panel(panel) => Some(panel),
            _ => None,
        };
        let note = group.tabs[at].kind == TabKind::MarkdownFile;
        let ids = |keep: &dyn Fn(usize) -> bool| -> Vec<usize> {
            group.tabs.iter().enumerate().filter(|(at, tab)| keep(*at) && !tab.pinned).map(|(_, tab)| tab.id).collect()
        };
        let close = |label: &'static str, ids: Vec<usize>| {
            Some(MenuItem::new(label, Some(ObsidianIcon::X), move |shell, _, cx| shell.close_tabs(ids.clone(), cx)))
        };
        let mut items = vec![close("Cerrar", vec![id])];
        if group.tabs.len() > 1 && !docked {
            items.push(close("Cerrar otras pestañas", ids(&|other| other != at)));
            if at + 1 < group.tabs.len() {
                items.push(close("Cerrar las pestañas a continuación", ids(&|other| other > at)));
            }
            items.push(Some(MenuItem::new("Cerrar todas las pestañas", Some(ObsidianIcon::X), move |shell, _, cx| shell.close_all_in(group_id, cx))));
        }
        if panel.is_some_and(|panel| !panel.follows_note()) {
            return self.show_menu(position, items, cx);
        }
        items.push(None);
        if let Some(panel) = panel {
            items.extend(self.anchor_items(panel));
        } else {
        items.push(Some(MenuItem::new(if pinned { "Desfijar" } else { "Fijar" }, Some(ObsidianIcon::Pin), move |shell, _, _| {
            shell.layout.toggle_pin(id);
        })));
        let linked = self.layout.is_linked(&group.tabs[at]);
        items.push(Some(MenuItem::new(if linked { "Desvincular pestaña" } else { "Vincular con pestaña..." }, Some(ObsidianIcon::Link), move |shell, _, cx| {
            match linked {
                true => shell.unlink_tab(id, cx),
                false => shell.knowledge.linking = Some(super::side_menus::Linking::Tab(id)),
            }
        })));
        }
        let mut pane = if seen { self.pane_items(id) } else { Vec::new() };
        // What changes the view of a note goes with the tab.
        if note && let Some(split) = pane.iter().position(Option::is_none) {
            items.extend(pane.drain(..split));
            pane.remove(0);
        }
        items.push(None);
        items.push(pending("Mover a una nueva ventana", ObsidianIcon::PictureInPicture));
        items.extend(pane);
        if seen {
            // What these do is for the tab in use.
            self.layout.focus_group(group_id);
        }
        self.show_menu(position, items, cx);
    }

    /// What a link offers. In a note being edited the first group goes before the rest of its menu.
    pub(in crate::shell) fn link_items(&self, source: Option<&Path>, link: &LinkTarget, reading: bool) -> Items {
        let copy = reading.then(|| [None, Some(MenuItem::new("Copiar", Some(ObsidianIcon::Copy), |_, _, _| {}).disabled(true))]).into_iter().flatten();
        let target = match link {
            LinkTarget::Tag(_) | LinkTarget::Footnote(_) | LinkTarget::FootnoteUse(..) => return Vec::new(),
            LinkTarget::Url(url) => {
                let (open, text) = (link.clone(), url.clone());
                let mut items = vec![Some(MenuItem::new("Abrir enlace en el navegador por defecto", Some(ObsidianIcon::GlobeTwo), move |shell, _, cx| {
                    shell.follow_link(None, &open, cx);
                }))];
                items.extend(copy);
                items.extend([None, Some(MenuItem::new("Copiar dirección URL", Some(ObsidianIcon::Link), move |_, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                }))]);
                return items;
            }
            LinkTarget::Note(target) => target,
        };
        let index = &self.knowledge.index;
        let found = match source {
            Some(source) => index.resolve_from(source, target),
            None => index.resolve(target),
        };
        let follow = |label: &'static str, icon, place| {
            let (link, source) = (link.clone(), source.map(Path::to_path_buf));
            Some(MenuItem::new(label, Some(icon), move |shell, _, cx| shell.follow_to(source.as_deref(), &link, place, cx)))
        };
        let Some(path) = found.map(|note| note.path.clone()) else {
            return vec![follow("Crear archivo", ObsidianIcon::FilePlus, LinkPlace::Here)];
        };
        let mut items = vec![
            follow("Abrir en pestaña nueva", ObsidianIcon::FilePlus, LinkPlace::NewTab),
            follow("Abrir a la derecha", ObsidianIcon::SeparatorVertical, LinkPlace::Right),
            pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2),
        ];
        let file = [
            None,
            item("Renombrar", ObsidianIcon::EditThree, &path, |shell, path, cx| shell.ask_file_name(path, cx)),
            item("Mover archivo a...", ObsidianIcon::FolderTree, &path, |shell, path, cx| shell.request_move(path, cx)),
            self.bookmark_item(&path),
        ];
        let copy_path = [None, self.copy_path_item(&path)];
        if reading {
            items.extend(file);
            items.extend(copy);
            items.extend(copy_path);
        } else {
            items.extend(copy_path);
            items.extend(file);
        }
        items.extend([
            None,
            open_outside(&path),
            show_in_folder(&path),
            item("Mostrar en el explorador de archivos", ObsidianIcon::FolderOpen, &path, |shell, path, cx| shell.reveal_in_explorer(path, cx)),
        ]);
        items
    }

    fn pane_items(&self, id: usize) -> Items {
        let Some(tab) = self.layout.find_tab_by_id(id) else { return Vec::new() };
        let run = |label: &'static str, icon, command: CommandId| {
            MenuItem::new(label, Some(icon), move |shell, _, cx| shell.execute_command(command, cx))
        };
        let note = tab.kind == TabKind::MarkdownFile;
        let reading = tab.view_mode == ViewMode::Reading;
        let mut items: Items = Vec::new();
        if note {
            let inline = tab.file_path.as_ref().is_some_and(|path| self.backlinks_in(path));
            items.push(Some(run("Enlaces entrantes en el documento", ObsidianIcon::LinksComingIn, CommandId::ToggleInlineBacklinks).checked(inline).of("backlink")));
            items.push(Some(run("Modo lectura", ObsidianIcon::BookOpen, CommandId::ToggleViewMode).checked(reading)));
            if !reading {
                items.push(Some(run("Modo fuente", ObsidianIcon::CodeTwo, CommandId::ToggleSource).checked(tab.source)));
            }
            items.push(None);
        }
        let docked = self.layout.group_of_tab(id).and_then(|group| self.layout.zone_of(group)) != Some(Zone::Center);
        let split = |label: &'static str, icon, axis| MenuItem::new(label, Some(icon), move |shell, _, cx| shell.split_tab(id, axis, cx));
        items.push(Some(split("Dividir a la derecha", ObsidianIcon::SeparatorVertical, SplitAxis::Vertical).disabled(docked)));
        items.push(Some(split("Dividir abajo", ObsidianIcon::SeparatorHorizontal, SplitAxis::Horizontal)));
        if matches!(tab.kind, TabKind::GraphView | TabKind::LocalGraph) {
            items.extend([None, pending("Copiar captura de pantalla", ObsidianIcon::Image)]);
            if tab.kind == TabKind::GraphView {
                items.push(Some(MenuItem::new("Marcar...", Some(ObsidianIcon::Bookmark), |shell, _, cx| shell.bookmark_active_tab(Vec::new(), cx)).of("bookmarks")));
            }
        }
        let Some(path) = tab.file_path.clone().filter(|_| note || tab.kind == TabKind::Attachment) else { return items };
        items.push(pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2));
        items.extend([
            None,
            item("Renombrar", ObsidianIcon::EditThree, &path, move |shell, path, cx| shell.start_name_edit(NamePlace::Title(id), path, None, cx)),
            item("Mover archivo a...", ObsidianIcon::FolderTree, &path, |shell, path, cx| shell.request_move(path, cx)),
            self.bookmark_item(&path),
        ]);
        if note {
            items.extend([
                item("Combinar el archivo entero con...", ObsidianIcon::GitMerge, &path, |shell, path, cx| shell.choose_merge(path, cx)),
                Some(run("Añadir propiedad de archivo", ObsidianIcon::PlusCircle, CommandId::AddProperty)),
                pending("Exportar a PDF", ObsidianIcon::FileDown),
                None,
                Some(run("Buscar...", ObsidianIcon::FileSearch, CommandId::FindInNote)),
                Some(run("Reemplazar...", ObsidianIcon::FileSearch, CommandId::ReplaceInNote).disabled(reading)),
            ]);
        }
        items.extend([
            None,
            self.copy_path_item(&path),
            None,
            pending("Abrir el historial de versiones", ObsidianIcon::History),
            linked_views(&path),
            None,
            open_outside(&path),
            show_in_folder(&path),
            item("Mostrar en el explorador de archivos", ObsidianIcon::FolderOpen, &path, |shell, path, cx| shell.reveal_in_explorer(path, cx)),
            None,
            item("Eliminar archivo", ObsidianIcon::Trash2, &path, |shell, path, cx| shell.request_delete(path, false, cx)).map(MenuItem::danger),
        ]);
        items
    }

    pub(in crate::shell) fn show_graph_node_menu(&mut self, path: PathBuf, position: Point<Pixels>, cx: &mut Context<Self>) {
        let title = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let items = vec![
            Some(MenuItem::title(title)),
            None,
            item("Abrir en pestaña nueva", ObsidianIcon::FilePlus, &path, |shell, path, cx| shell.explorer_open_file(path, true, cx)),
            pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2),
            None,
            item("Mover archivo a...", ObsidianIcon::FolderTree, &path, |shell, path, cx| shell.request_move(path, cx)),
            self.bookmark_item(&path),
            item("Combinar el archivo entero con...", ObsidianIcon::GitMerge, &path, |shell, path, cx| shell.choose_merge(path, cx)),
            None,
            self.copy_path_item(&path),
            None,
            linked_views(&path),
            None,
            open_outside(&path),
            show_in_folder(&path),
            item("Mostrar en el explorador de archivos", ObsidianIcon::FolderOpen, &path, |shell, path, cx| {
                shell.reveal_in_explorer(path, cx);
            }),
            None,
            item("Eliminar archivo", ObsidianIcon::Trash2, &path, |shell, path, cx| {
                shell.request_delete(path, false, cx);
            })
            .map(MenuItem::danger),
        ];
        self.show_menu(position, items, cx);
    }

    pub(in crate::shell) fn show_explorer_menu(&mut self, path: PathBuf, folder: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        let mut items: Items = if folder {
            vec![
                item("Nueva nota", ObsidianIcon::Edit, &path, |shell, path, cx| shell.explorer_create_note(Some(path), cx)),
                item("Nueva carpeta", ObsidianIcon::FolderOpen, &path, |shell, path, cx| shell.explorer_create_folder(Some(path), cx)),
                item("Nuevo lienzo", ObsidianIcon::LayoutDashboard, &path, |shell, path, cx| shell.create_board(Some(path), cx)).map(|item| item.of("canvas")),
                pending("Nueva base", ObsidianIcon::LayoutList),
                None,
                item("Hacer una copia", ObsidianIcon::Files, &path, |shell, path, cx| shell.explorer_duplicate(path, cx)),
                item("Mover carpeta a...", ObsidianIcon::FolderTree, &path, |shell, path, cx| shell.request_move(path, cx)),
                item("Buscar en la carpeta", ObsidianIcon::FolderSearch, &path, |shell, path, cx| shell.search_in_folder(path, cx)),
                self.bookmark_item(&path),
            ]
        } else {
            vec![
                item("Abrir en pestaña nueva", ObsidianIcon::FilePlus, &path, |shell, path, cx| shell.explorer_open_file(path, true, cx)),
                item("Abrir a la derecha", ObsidianIcon::SeparatorVertical, &path, |shell, path, cx| {
                    shell.explorer_open_file_to_right(path, cx);
                }),
                pending("Abrir en una nueva ventana", ObsidianIcon::PictureInPicture2),
                None,
                item("Hacer una copia", ObsidianIcon::Files, &path, |shell, path, cx| shell.explorer_duplicate(path, cx)),
                item("Mover archivo a...", ObsidianIcon::FolderTree, &path, |shell, path, cx| shell.request_move(path, cx)),
                self.bookmark_item(&path),
                item("Combinar el archivo entero con...", ObsidianIcon::GitMerge, &path, |shell, path, cx| shell.choose_merge(path, cx)),
            ]
        };
        items.extend([None, self.copy_path_item(&path), None]);
        if !folder {
            items.extend([pending("Abrir el historial de versiones", ObsidianIcon::History), None, open_outside(&path)]);
        }
        items.extend([
            show_in_folder(&path),
            None,
            item("Renombrar", ObsidianIcon::EditThree, &path, move |shell, path, cx| shell.start_name_edit(NamePlace::Explorer, path, None, cx)),
            item("Borrar", ObsidianIcon::Trash2, &path, move |shell, path, cx| shell.request_delete(path, folder, cx))
                .map(MenuItem::danger),
        ]);
        self.show_menu(position, items, cx);
    }

    fn bookmark_item(&self, path: &Path) -> Option<MenuItem> {
        let label = if self.is_bookmarked(path) { "Editar marcador" } else { "Marcar..." };
        item(label, ObsidianIcon::Bookmark, path, |shell, path, cx| shell.bookmark_path(path, cx))
    }

    fn file_url(&self, path: &Path) -> Option<String> {
        let vault = self.explorer.vault_root.as_deref()?.file_name()?.to_string_lossy();
        let relative = self.vault_path(path)?;
        let file = relative.strip_suffix(".md").unwrap_or(&relative);
        Some(format!("obsidian://open?vault={}&file={}", url_encoded(&vault), url_encoded(file)))
    }

    pub(in crate::shell) fn copy_url(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.layout.active_file_path().and_then(|path| self.file_url(path)) {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
            self.notice("URL copiado al portapapeles", cx);
        }
    }

    fn copy_path_item(&self, path: &Path) -> Option<MenuItem> {
        let relative = self.vault_path(path)?;
        let file = relative.strip_suffix(".md").unwrap_or(&relative);
        let url = self.file_url(path)?;
        let copy = |label, icon, text: String| {
            Some(MenuItem::new(label, Some(icon), move |_, _, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
            }))
        };
        let ways = vec![
            copy("como URL de Obsidian", ObsidianIcon::Link, url).filter(|_| !path.is_dir()),
            copy("desde la carpeta de la bóveda", ObsidianIcon::Vault, file.to_owned()),
            copy("desde la raíz del sistema", ObsidianIcon::HardDrive, path.display().to_string()),
        ];
        // Without this a missing entry would be a separator.
        let ways = ways.into_iter().filter(Option::is_some).collect();
        Some(MenuItem::new("Copiar ruta", Some(ObsidianIcon::Clipboard), |_, _, _| {}).submenu(ways))
    }

    fn open_linked_view(&mut self, panel: Panel, path: PathBuf, cx: &mut Context<Self>) {
        self.open_linked_tab_for(panel, path, cx);
    }

    pub(super) fn reveal_in_explorer(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.show_panel(Panel::Files, cx);
        self.explorer_point_at(path, cx);
    }

    fn search_in_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(relative) = self.explorer.vault_root.as_deref().and_then(|root| path.strip_prefix(root).ok()) else {
            return;
        };
        let folder = relative.to_string_lossy().replace('\\', "/");
        self.open_global_search(cx);
        self.set_global_search_query(format!("path:\"{folder}/\" "), cx);
    }
}

fn linked_views(path: &Path) -> Option<MenuItem> {
    let linked = |label, icon, tab: Panel| {
        item(label, icon, path, move |shell, path, cx| shell.open_linked_view(tab, path, cx)).map(|item| item.of(tab.plugin()))
    };
    let views = vec![
        item("Abrir gráfico local", ObsidianIcon::GitFork, path, |shell, path, cx| shell.open_local_graph(path, cx)).map(|item| item.of("graph")),
        linked("Abrir enlaces entrantes", ObsidianIcon::LinksComingIn, Panel::Backlinks),
        linked("Abrir enlaces salientes", ObsidianIcon::LinksGoingOut, Panel::OutgoingLinks),
        linked("Abrir las propiedades del archivo", ObsidianIcon::Info, Panel::FileProperties),
        linked("Abrir el esquema", ObsidianIcon::List, Panel::Outline),
    ];
    Some(MenuItem::new("Abrir en vista enlazada", Some(ObsidianIcon::Link), |_, _, _| {}).submenu(views))
}

fn open_outside(path: &Path) -> Option<MenuItem> {
    item("Abrir en la app por defecto", ObsidianIcon::ArrowUpRight, path, |_, path, cx| cx.open_with_system(&path))
}

fn show_in_folder(path: &Path) -> Option<MenuItem> {
    item("Mostrar en carpeta", ObsidianIcon::ArrowUpRight, path, |_, path, cx| cx.reveal_path(&path))
}

/// As `encodeURIComponent`.
fn url_encoded(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(byte.into());
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn urls_are_encoded_like_the_original() {
        assert_eq!(super::url_encoded("Carpeta/Año nuevo (1).png"), "Carpeta%2FA%C3%B1o%20nuevo%20(1).png");
    }
}
