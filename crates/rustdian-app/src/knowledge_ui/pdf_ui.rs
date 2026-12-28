//! How a PDF is drawn and used. See `docs/specs/fase-2-file-explorer.md`, "PDF".

use gpui::{CursorStyle, KeyDownEvent, RenderImage, fill};

use rustdian_theme::bezier;
use super::search_panel::SearchBox;
use super::*;
use rustdian_theme::bars_beside;
use crate::graph_view::toggle;
use crate::pdf_doc::{Dest, Entry, OpenError, PageLink, PdfDoc, Target, TextItem, Zoom};
use crate::pdf_view::{BAR, Find, FindOptions, Jump, LIT_FRAME, Lit, Marked, Over, PdfPlace, PdfView, SIDE_TURN, Side, Spread, Stage, THUMB_BOX, Want, joined, jumps, thumb_height};
use crate::text_field::{FieldKey, FieldText, TextField};

/// The place of this many files is remembered.
const PLACES: usize = 20;
const SEARCH_DELAY: Duration = Duration::from_millis(250);
const LINE: f32 = 40.;
/// How long one inside a note is kept without being seen.
const OUT_OF_VIEW: Duration = Duration::from_secs(10);
const SWING: [f32; 4] = [0., 0.55, 0.45, 1.];
/// What two pages of text share when a key goes from one to the next.
const PAGE_OVERLAP: f32 = 24.;

/// What was done away from the interface.
enum Done {
    Text(Vec<(usize, Vec<TextItem>, Vec<PageLink>)>),
    Picture(usize, f32, Option<(u32, u32, Vec<u8>)>, bool),
}

pub(in crate::shell) fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
}

fn changed(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|file| file.modified()).ok()
}

/// The entry with its number and those above it, in the order in which they are seen.
fn number_entries<'a>(entries: &'a [Entry], above: &[usize], list: &mut Vec<(&'a Entry, Vec<usize>)>) {
    for entry in entries {
        let mut path = above.to_vec();
        path.push(list.len());
        list.push((entry, path.clone()));
        number_entries(&entry.inside, &path, list);
    }
}

/// The last entry that starts in this page or before.
fn entry_of(doc: &PdfDoc, page: usize) -> Option<Vec<usize>> {
    let mut list = Vec::new();
    number_entries(&doc.entries, &[], &mut list);
    let place = |entry: &Entry| match &entry.target {
        Some(Target::Inside(dest)) if dest.page <= page => Some(dest.page),
        _ => None,
    };
    list.into_iter().filter_map(|(entry, path)| Some((place(entry)?, path))).max_by_key(|(page, _)| *page).map(|(_, path)| path)
}

fn found_text(find: &Find) -> String {
    let word = if find.found.len() == 1 { "coincidencia" } else { "coincidencias" };
    match find.found.len() {
        0 => String::new(),
        many if many > 1000 => format!("{} de más de 1000 {word}", find.current + 1),
        many => format!("{} de {many} {word}", find.current + 1),
    }
}

/// A PDF in a note, a card or a preview, which is used right there.
#[derive(Clone, IntoElement)]
pub(in crate::shell) struct PdfInside {
    shell: Entity<AppShell>,
    id: usize,
    path: PathBuf,
    source: Option<PathBuf>,
    target: String,
    button: bool,
}

impl PdfInside {
    // shortcut: the same link twice in a note shares its page and zoom; telling them apart needs their place in the text.
    pub(in crate::shell) fn new((shell, holder): (&Entity<AppShell>, usize), path: PathBuf, source: Option<&Path>, target: &str) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        (holder, &path, target).hash(&mut hasher);
        // Never the number of a tab.
        let id = hasher.finish() as usize | 1 << (usize::BITS - 1);
        Self { shell: shell.clone(), id, path, source: source.map(Path::to_path_buf), target: target.to_owned(), button: false }
    }

    pub(in crate::shell) fn with_room(self, button: bool) -> Self {
        Self { button, ..self }
    }
}

impl gpui::RenderOnce for PdfInside {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.shell.clone().update(cx, |shell, cx| shell.render_pdf_inside(self, cx))
    }
}

impl AppShell {
    // --- State

    pub(in crate::shell) fn sync_pdfs(&mut self, window: &Window, cx: &mut Context<Self>) {
        let is_open = |tab: &&TabItem| tab.kind == TabKind::Attachment;
        let open: HashMap<usize, PathBuf> =
            self.layout.tabs().into_iter().filter(is_open).filter_map(|tab| Some((tab.id, tab.file_path.clone().filter(|path| is_pdf(path))?))).collect();
        // One in a note stays for a while when it is scrolled out of the view.
        let is_gone = |(id, pdf): &(&usize, &PdfView)| pdf.inside.map_or(open.get(id) != Some(&pdf.path), |seen| seen.elapsed() > OUT_OF_VIEW);
        let gone: Vec<usize> = self.pdfs.iter().filter(is_gone).map(|(id, _)| *id).collect();
        for id in gone {
            if let Some(path) = open.get(&id).filter(|path| !self.pdfs[&id].path.exists() && path.exists()) {
                self.pdfs.get_mut(&id).expect("it is open").path = path.clone();
                continue;
            }
            self.pdf_places = self.pdf_places_now();
            let pdf = self.pdfs.remove(&id).expect("it is open");
            for field in [SearchBox::PdfFind(id), SearchBox::PdfPage(id), SearchBox::PdfPassword(id)] {
                self.knowledge.filters.remove(&field);
            }
            let pictures = pdf.pictures.into_values().chain(pdf.thumbs.into_values());
            drop_pictures(pictures.filter_map(|picture| picture.image).collect(), cx);
        }
        for (id, path) in open {
            if self.pdfs.contains_key(&id) {
                continue;
            }
            let mut pdf = PdfView::new(path.clone(), None);
            if let Some(place) = self.vault_path(&path).and_then(|path| self.pdf_places.iter().find(|place| place.path == path)) {
                pdf.recall(place.clone());
            }
            self.pdfs.insert(id, pdf);
            self.load_pdf(id, String::new(), cx);
        }
        if let Some((path, goal)) = self.pdf_goal.take()
            && let Some(id) = self.layout.active_tab().filter(|tab| tab.file_path.as_deref() == Some(&path)).map(|tab| tab.id)
            && let Some(pdf) = self.pdfs.get_mut(&id)
        {
            pdf.marked = None;
            pdf.jumps = goal;
        }
        let dark = self.pdf_background(cx);
        let ids: Vec<usize> = self.pdfs.keys().copied().collect();
        for id in ids {
            // The number of the page counts when its field is left.
            let number = SearchBox::PdfPage(id);
            if self.knowledge.filter_focused != Some(number) && self.knowledge.filters.contains_key(&number) {
                self.go_to_written_page(id);
            }
            let pdf = self.pdfs.get_mut(&id).expect("it is open");
            let page = pdf.page;
            pdf.settle(pdf.view_size(), None);
            if pdf.page != page {
                pdf.reveal_thumb();
            }
            if pdf.find.as_ref().is_some_and(|find| find.pending) && pdf.has_all_text() {
                pdf.search();
            }
            if pdf.copying && pdf.has_all_text() {
                pdf.copying = false;
                cx.write_to_clipboard(ClipboardItem::new_string(pdf.selected_text()));
            }
            self.work_on_pdf(id, window.scale_factor(), dark, cx);
        }
    }

    /// The color of the pages when they follow a dark theme.
    fn pdf_background(&self, cx: &Context<Self>) -> Option<[u8; 3]> {
        let theme = cx.global::<AppTheme>();
        (self.pdf_themed && theme.mode == ThemeMode::Dark).then(|| {
            let color = gpui::Rgba::from(theme.colors.background_primary);
            [color.r, color.g, color.b].map(|part| (part * 255.).round() as u8)
        })
    }

    pub(in crate::shell) fn pdf_places_now(&self) -> Vec<PdfPlace> {
        let mut open: Vec<_> = self.pdfs.iter().filter(|(_, pdf)| pdf.inside.is_none()).collect();
        open.sort_by_key(|(id, _)| std::cmp::Reverse(**id));
        let mut places: Vec<PdfPlace> = Vec::new();
        let now = open.into_iter().filter_map(|(_, pdf)| pdf.place(self.vault_path(&pdf.path)?));
        for place in now.chain(self.pdf_places.iter().cloned()) {
            if !places.iter().any(|known| known.path == place.path) {
                places.push(place);
            }
        }
        places.truncate(PLACES);
        places
    }

    fn load_pdf(&mut self, id: usize, password: String, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        let path = pdf.path.clone();
        pdf.stamp = changed(&path);
        pdf.password = password.clone();
        cx.spawn(async move |shell, cx| {
            let (file, tried) = (path.clone(), password.clone());
            let opened = cx.background_executor().spawn(async move {
                let data = std::fs::read(&file).map_err(|_| OpenError::Broken)?;
                PdfDoc::open(data, &tried)
            });
            let opened = opened.await;
            let _ = shell.update(cx, |shell, cx| {
                let Some(pdf) = shell.pdfs.get_mut(&id).filter(|pdf| pdf.path == path) else { return };
                let field = SearchBox::PdfPassword(id);
                match opened {
                    Ok(doc) => {
                        pdf.show(doc);
                        if shell.knowledge.filter_focused == Some(field) {
                            shell.knowledge.filter_focused = None;
                        }
                    }
                    // Another program may be half way through writing it.
                    Err(_) if pdf.doc().is_some() => {}
                    Err(OpenError::Locked) => {
                        pdf.stage = Stage::Locked(!password.is_empty());
                        if shell.active_pdf() == Some(id) && shell.knowledge.filter_focused.is_none() {
                            shell.knowledge.filter_focused = Some(field);
                        }
                    }
                    Err(OpenError::Broken) => pdf.stage = Stage::Broken,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Another program changed the files.
    pub(in crate::shell) fn reload_pdfs(&mut self, cx: &mut Context<Self>) {
        let stale: Vec<_> = self.pdfs.iter().filter(|(_, pdf)| changed(&pdf.path) != pdf.stamp).map(|(id, pdf)| (*id, pdf.password.clone())).collect();
        for (id, password) in stale {
            self.load_pdf(id, password, cx);
        }
    }

    /// One thing at a time: what is seen now goes before what was seen when the last one started.
    fn work_on_pdf(&mut self, id: usize, density: f32, dark: Option<[u8; 3]>, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        let Some((want, doc)) = pdf.want(density, dark.is_some()).zip(pdf.doc().cloned()) else { return };
        pdf.busy = true;
        cx.spawn(async move |shell, cx| {
            let from = doc.clone();
            let work = cx.background_executor().spawn(async move {
                let text = |page| (page, from.text(page), from.links(page));
                match want {
                    Want::Text(page) => Done::Text(vec![text(page)]),
                    Want::AllText => Done::Text((0..from.pages.len()).map(text).collect()),
                    Want::Picture(page, scale) => Done::Picture(page, scale, from.picture(page, scale, dark), false),
                    Want::Thumb(page, scale) => Done::Picture(page, scale, from.picture(page, scale, dark), true),
                }
            });
            let done = work.await;
            let _ = shell.update(cx, |shell, cx| {
                let Some(pdf) = shell.pdfs.get_mut(&id).filter(|pdf| pdf.doc().is_some_and(|now| Arc::ptr_eq(now, &doc))) else { return };
                pdf.busy = false;
                match done {
                    Done::Text(pages) => {
                        for (page, text, links) in pages {
                            pdf.text.insert(page, Arc::new(text));
                            pdf.links.insert(page, Arc::new(links));
                        }
                    }
                    Done::Picture(page, scale, picture, thumb) => {
                        let image = picture.and_then(|(width, height, data)| image::RgbaImage::from_raw(width, height, data));
                        let image = image.map(|image| Arc::new(RenderImage::new(vec![image::Frame::new(image)])));
                        let gone = pdf.keep_picture(page, scale, dark.is_some(), image, thumb);
                        drop_pictures(gone, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn active_pdf(&self) -> Option<usize> {
        self.layout.active_tab().map(|tab| tab.id).filter(|id| self.pdfs.contains_key(id))
    }

    /// The one inside a note that has the keyboard.
    pub(in crate::shell) fn used_pdf(&self) -> Option<usize> {
        let (tab, id) = self.pdf_used?;
        (self.layout.active_tab().is_some_and(|active| active.id == tab) && self.pdfs.contains_key(&id)).then_some(id)
    }

    /// Whether this button is of a PDF that is being drawn and the pointer is on another one.
    pub(in crate::shell) fn of_another_pdf(&self, key: &str) -> bool {
        key.starts_with("pdf-") && self.pdf_drawn.get() != self.pdf_over
    }

    /// Goes to a part of a PDF that is being opened.
    pub(in crate::shell) fn aim_pdf(&mut self, path: &Path, part: &str) {
        let goal = jumps(part);
        if is_pdf(path) && !goal.is_empty() {
            self.pdf_goal = Some((path.to_path_buf(), goal));
        }
    }

    fn go_to_written_page(&mut self, id: usize) {
        let Some(field) = self.knowledge.filters.remove(&SearchBox::PdfPage(id)) else { return };
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        let Some(doc) = pdf.doc() else { return };
        let written = field.text().trim();
        let named = doc.labels.as_ref().and_then(|labels| labels.iter().position(|label| label == written));
        let page = named.or_else(|| written.parse::<usize>().ok()?.checked_sub(1)).filter(|page| *page < doc.pages.len());
        if let Some(page) = page.filter(|page| *page != pdf.page) {
            pdf.go_to_page(page);
        }
    }

    // --- Search

    pub(in crate::shell) fn find_in_pdf(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.active_pdf() else { return false };
        let pdf = self.pdfs.get_mut(&id).expect("it is open");
        if pdf.doc().is_none() {
            return true;
        }
        let before = pdf.closed_find.take();
        pdf.find.get_or_insert_with(|| before.unwrap_or_else(|| Find { query: String::new(), options: self.pdf_find, found: Vec::new(), current: 0, pending: false, turn: 0, settings: false, switched: None }));
        let field = self.knowledge.filters.entry(SearchBox::PdfFind(id)).or_default();
        field.select_all();
        if let Some(window) = window {
            window.focus(&self.focus_handle);
        }
        self.close_all_popups();
        self.knowledge.filter_focused = Some(SearchBox::PdfFind(id));
        self.pdf_search_changed(id, cx);
        self.reset_caret_blink(cx);
        cx.notify();
        true
    }

    pub(super) fn pdf_finds_nothing(&self, id: usize) -> bool {
        let find = self.pdfs.get(&id).and_then(|pdf| pdf.find.as_ref());
        find.is_some_and(|find| !find.query.is_empty() && !find.pending && find.found.is_empty())
    }

    fn close_pdf_find(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.knowledge.filter_focused == Some(SearchBox::PdfFind(id)) {
            self.knowledge.filter_focused = None;
        }
        if let Some(pdf) = self.pdfs.get_mut(&id) {
            pdf.closed_find = pdf.find.take();
        }
        cx.notify();
    }

    /// Searches a moment after the last letter.
    pub(in crate::shell) fn pdf_search_changed(&mut self, id: usize, cx: &mut Context<Self>) {
        let query = self.knowledge.filters.get(&SearchBox::PdfFind(id)).map(|field| field.text().to_owned()).unwrap_or_default();
        let Some(find) = self.pdfs.get_mut(&id).and_then(|pdf| pdf.find.as_mut()) else { return };
        if find.query == query {
            return;
        }
        find.turn += 1;
        let turn = find.turn;
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(SEARCH_DELAY).await;
            let _ = shell.update(cx, |shell, cx| {
                if let Some(find) = shell.pdfs.get_mut(&id).and_then(|pdf| pdf.find.as_mut()).filter(|find| find.turn == turn) {
                    (find.query, find.pending) = (query, true);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn change_pdf_find(&mut self, id: usize, change: impl FnOnce(&mut FindOptions), cx: &mut Context<Self>) {
        if let Some(find) = self.pdfs.get_mut(&id).and_then(|pdf| pdf.find.as_mut()) {
            let before = find.options;
            change(&mut find.options);
            find.pending = !find.query.is_empty() && FindOptions { all: before.all, ..find.options } != before;
            self.pdf_find = find.options;
            cx.notify();
        }
    }

    // --- Links

    fn pdf_link(&self, id: usize, page: usize, part: String, alias: Option<String>) -> Option<String> {
        let pdf = self.pdfs.get(&id)?;
        let name = pdf.path.file_stem()?.to_string_lossy();
        let alias = match alias {
            Some(alias) => format!("{name}, {alias}"),
            None => format!("{name}, página {}", page + 1),
        };
        self.link_to_part(&pdf.path, &format!("#page={}{part}", page + 1), Some(&alias), None)
    }

    fn copy_pdf_link(&self, id: usize, page: usize, part: String, alias: Option<String>, cx: &mut Context<Self>) {
        if let Some(link) = self.pdf_link(id, page, part, alias) {
            cx.write_to_clipboard(ClipboardItem::new_string(link));
        }
    }

    fn selection_link(&self, id: usize) -> Option<String> {
        let (from, to) = self.pdfs.get(&id)?.selection()?;
        // A link marks a stretch of one page.
        let (item, letter) = if to.0 == from.0 { (to.1, to.2) } else { self.pdfs[&id].last_spot(from.0) };
        self.pdf_link(id, from.0, format!("&selection={},{},{item},{letter}", from.1, from.2), None)
    }

    fn follow_pdf_target(&mut self, id: usize, target: &Target, cx: &mut Context<Self>) {
        match target {
            Target::Inside(dest) => {
                if let Some(pdf) = self.pdfs.get_mut(&id) {
                    pdf.jumps.push(Jump::To(dest.clone()));
                }
            }
            Target::Web(address) => self.follow_link(None, &LinkTarget::Url(address.clone()), cx),
        }
        cx.notify();
    }

    // --- Keys

    pub(in crate::shell) fn handle_pdf_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.used_pdf().or_else(|| self.active_pdf()) else { return false };
        let (key, mods) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        let focused = self.knowledge.filter_focused;
        let ours = [SearchBox::PdfFind(id), SearchBox::PdfPage(id), SearchBox::PdfPassword(id)];
        if focused.is_some_and(|which| !ours.contains(&which)) || self.editing_property() || self.popup_menu.is_some() {
            return false;
        }
        let pdf = self.pdfs.get_mut(&id).expect("it is open");
        let plain = !mods.secondary() && !mods.alt;
        if key == "f3" && plain && pdf.find.is_some() {
            pdf.step_found(mods.shift);
            cx.notify();
            return true;
        }
        if key == "escape" && plain && focused != Some(SearchBox::PdfPage(id)) {
            let marked = pdf.marked.take().is_some();
            if let Some(find) = &mut pdf.find {
                find.settings = false;
                self.close_pdf_find(id, cx);
            } else if !marked {
                self.knowledge.filter_focused = None;
                return focused.is_some();
            }
            cx.notify();
            return true;
        }
        if let Some(which) = focused {
            match (key, which) {
                ("enter", SearchBox::PdfFind(_)) => pdf.step_found(mods.shift),
                ("enter", SearchBox::PdfPassword(_)) => {
                    let password = self.knowledge.filters.remove(&which).map(|field| field.text().to_owned()).unwrap_or_default();
                    self.load_pdf(id, password, cx);
                }
                ("enter", SearchBox::PdfPage(_)) => {
                    self.go_to_written_page(id);
                    let pdf = self.pdfs.get_mut(&id).expect("it is open");
                    pdf.settle(pdf.view_size(), None);
                    let shown = pdf.page_name(pdf.page);
                    self.knowledge.filters.insert(which, TextField::new(shown));
                }
                ("enter" | "tab", _) => self.knowledge.filter_focused = None,
                ("escape", _) => {
                    self.knowledge.filters.remove(&which);
                    self.knowledge.filter_focused = None;
                }
                _ => match self.knowledge.filters.entry(which).or_default().key(event, cx) {
                    FieldKey::Ignored => return false,
                    FieldKey::Changed if which == SearchBox::PdfFind(id) => self.pdf_search_changed(id, cx),
                    _ => {}
                },
            }
            self.reset_caret_blink(cx);
            cx.notify();
            return true;
        }
        if pdf.doc().is_none() {
            return false;
        }
        if mods.secondary() && !mods.alt && !mods.shift {
            match key {
                // Inside a note it is the note that is searched.
                "f" if pdf.inside.is_none() => return self.find_in_pdf(Some(window), cx),
                "a" => pdf.pick_all(),
                "c" if pdf.selection().is_some() => {
                    // The text of the pages that were never seen is read first.
                    pdf.copying = true;
                }
                // These would change the note.
                "c" | "x" | "v" | "z" | "y" => return pdf.inside.is_some(),
                _ => return false,
            }
            cx.notify();
            return true;
        }
        if !plain {
            return false;
        }
        let ((x, y), (_, high)) = (pdf.at(), pdf.seen());
        let page = ((high - PAGE_OVERLAP) * 0.875).floor();
        let fits = !matches!(pdf.zoom, Zoom::To(_) | Zoom::Same);
        match key {
            "down" => pdf.go((x, y + LINE)),
            "up" => pdf.go((x, y - LINE)),
            "pagedown" => pdf.go((x, y + page)),
            "pageup" => pdf.go((x, y - page)),
            "space" => pdf.go((x, if mods.shift { y - page } else { y + page })),
            "home" => pdf.go((x, 0.)),
            "end" => pdf.go((x, f32::MAX)),
            "left" if fits => pdf.go_to_page(pdf.page.saturating_sub(1)),
            "right" if fits => pdf.go_to_page(pdf.page + 1),
            "left" => pdf.go((x - LINE, y)),
            "right" => pdf.go((x + LINE, y)),
            _ => return pdf.inside.is_some() && !key.starts_with('f'),
        }
        cx.notify();
        true
    }

    // --- Pointer

    fn press_pdf(&mut self, id: usize, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle);
        self.finish_property_edit(cx);
        self.finish_name_edit(cx);
        self.close_all_popups();
        self.knowledge.filter_focused = None;
        cx.notify();
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        if event.button == MouseButton::Right {
            return self.show_pdf_text_menu(id, event.position, cx);
        }
        pdf.marked = None;
        pdf.pressed = pdf.over_at(event.position);
        if let Some((spot, _)) = pdf.spot_at(event.position) {
            pdf.press(spot, event.click_count, event.modifiers.shift);
        }
    }

    fn move_on_pdf(&mut self, id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        if pdf.side_drag {
            pdf.side_width = f32::from(position.x - pdf.area.get().left()).floor().clamp(140., (f32::from(pdf.area.get().size.width) / 2.).floor().max(140.));
            return cx.notify();
        }
        if pdf.picking {
            // Outside of the view it goes on that way.
            let (view, (x, y)) = (pdf.scroll.bounds(), pdf.at());
            let past = f32::from((position.y - view.bottom()).max(px(0.)) + (position.y - view.top()).min(px(0.)));
            if past != 0. {
                pdf.go((x, y + past));
            }
            if let Some(((_, spot), (picked, _))) = pdf.picked.zip(pdf.spot_at(position))
                && spot != picked
            {
                pdf.picked = pdf.picked.map(|(from, _)| (from, picked));
                cx.notify();
            }
            return;
        }
        let over = pdf.over_at(position);
        if over != pdf.over {
            pdf.over = over;
            cx.notify();
        }
    }

    fn release_pdf(&mut self, id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        pdf.side_drag = false;
        if !std::mem::take(&mut pdf.picking) {
            return;
        }
        let pressed = std::mem::take(&mut pdf.pressed);
        if let Over::Link(page, at) = pressed
            && pdf.selection().is_none()
            && pdf.over_at(position) == pressed
            && let Some(target) = pdf.links.get(&page).and_then(|links| Some(links.get(at)?.target.clone()))
        {
            self.follow_pdf_target(id, &target, cx);
        }
        cx.notify();
    }

    fn wheel_pdf(&mut self, id: usize, event: &gpui::ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        let by = f32::from(event.delta.pixel_delta(px(40.)).y);
        let place = event.position - pdf.scroll.bounds().origin;
        if pdf.turned * by < 0. {
            pdf.turned = 0.;
        }
        // A click of a wheel makes four.
        pdf.turned += by / 30.;
        let steps = pdf.turned.trunc();
        pdf.turned -= steps;
        let steps = steps as i32;
        if steps != 0 {
            pdf.step_zoom(steps, Some((f32::from(place.x), f32::from(place.y))));
            cx.notify();
        }
    }

    // --- Menus

    fn show_pdf_text_menu(&mut self, id: usize, position: Point<Pixels>, cx: &mut Context<Self>) {
        let copy = move |quote: bool| {
            move |shell: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                let Some(pdf) = shell.pdfs.get(&id) else { return };
                let mut text = pdf.selected_text();
                if quote {
                    let link = shell.selection_link(id).unwrap_or_default();
                    text = format!("> {}\n\n{link}", text.replace('\n', "\n> "));
                }
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        };
        let Some(pdf) = self.pdfs.get(&id) else { return };
        let link = match pdf.over_at(position) {
            Over::Link(page, at) => pdf.links.get(&page).and_then(|links| Some((page, links.get(at)?.name.clone()?))),
            _ => None,
        };
        let mut items = vec![
            Some(MenuItem::new("Copiar", Some(ObsidianIcon::Copy), copy(false))),
            Some(MenuItem::new("Copiar como una cita", Some(ObsidianIcon::Copy), copy(true))),
            Some(MenuItem::new("Copiar enlace a esta selección", Some(ObsidianIcon::Copy), move |shell, _, cx| {
                if let Some(link) = shell.selection_link(id) {
                    cx.write_to_clipboard(ClipboardItem::new_string(link));
                }
            })),
            None,
        ];
        if pdf.selection().is_none() {
            items.clear();
        }
        items.extend(link.map(|(page, name)| {
            Some(MenuItem::new("Copiar enlace a la anotación", Some(ObsidianIcon::Copy), move |shell, _, cx| {
                shell.copy_pdf_link(id, page, format!("&annotation={name}"), None, cx);
            }))
        }));
        if !items.is_empty() {
            self.show_menu(position, items, cx);
        }
    }

    /// Under a button of the bar, given how far it is from the left.
    fn show_pdf_menu(&mut self, id: usize, key: &'static str, left: f32, items: Vec<Option<MenuItem>>, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get(&id) else { return };
        // The button ends 8 px above the pages.
        let button = Bounds::new(pdf.area.get().origin + point(px(left), px(-32.)), gpui::size(px(28.), px(24.)));
        self.show_menu_below(key, button, items, cx);
    }

    fn show_pdf_side(&mut self, id: usize, side: Side) {
        let Some(pdf) = self.pdfs.get_mut(&id) else { return };
        if pdf.side == side || pdf.doc().is_none() {
            return;
        }
        if pdf.side == Side::Closed || side == Side::Closed {
            pdf.side_turn = Some((std::time::Instant::now(), pdf.side));
        }
        if pdf.side != Side::Closed {
            pdf.last_side = pdf.side;
        }
        if pdf.inside.is_some() && side != Side::Closed {
            pdf.side_width = if side == Side::Contents { 275. } else { 140. };
        }
        pdf.side = side;
        pdf.reveal_thumb();
    }

    fn pdf_side_menu(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(doc) = self.pdfs.get(&id).and_then(|pdf| pdf.doc()) else { return };
        let (contents, side) = (!doc.entries.is_empty(), self.pdfs[&id].side);
        let item = |label: &'static str, icon, wanted: Side| {
            Some(
                MenuItem::new(label, Some(icon), move |shell: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                    shell.show_pdf_side(id, if side == wanted { Side::Closed } else { wanted });
                    cx.notify();
                })
                .checked(side == wanted)
                .disabled(wanted == Side::Contents && !contents),
            )
        };
        let reveal = MenuItem::new("Mostrar página en la tabla de contenidos", Some(ObsidianIcon::ListStart), move |shell, _, cx| {
            let Some(pdf) = shell.pdfs.get_mut(&id) else { return };
            let Some(path) = pdf.doc().and_then(|doc| entry_of(doc, pdf.page)) else { return };
            pdf.entry = path.last().copied();
            for above in &path[..path.len() - 1] {
                shell.knowledge.toggled.insert(entry_key(id, *above));
            }
            shell.show_pdf_side(id, Side::Contents);
            cx.notify();
        });
        let items = vec![
            item("Miniaturas", ObsidianIcon::LayoutGrid, Side::Pages),
            item("Tabla de contenidos", ObsidianIcon::List, Side::Contents),
            None,
            Some(reveal.disabled(!contents)),
        ];
        self.show_pdf_menu(id, "pdf-side-options", 44., items, cx);
    }

    fn pdf_display_menu(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdfs.get(&id) else { return };
        let (zoom, spread) = (pdf.zoom, pdf.spread);
        let fit = |label: &'static str, icon, wanted: Zoom| {
            let run = move |shell: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                if let Some(pdf) = shell.pdfs.get_mut(&id) {
                    pdf.zoom = wanted;
                }
                cx.notify();
            };
            Some(MenuItem::new(label, Some(icon), run).checked(zoom == wanted))
        };
        let pages = |label: &'static str, icon, wanted: Spread| {
            let run = move |shell: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                if let Some(pdf) = shell.pdfs.get_mut(&id) {
                    pdf.set_spread(wanted);
                }
                cx.notify();
            };
            Some(MenuItem::new(label, Some(icon), run).checked(spread == wanted))
        };
        let adapt = MenuItem::new("Adaptar al tema", Some(ObsidianIcon::Palette), |shell, _, cx| {
            shell.pdf_themed = !shell.pdf_themed;
            cx.notify();
        });
        let items = vec![
            fit("Ajustar al ancho", ObsidianIcon::MoveHorizontal, Zoom::Width),
            fit("Ajustar al alto", ObsidianIcon::MoveVertical, Zoom::Height),
            None,
            pages("Página única", ObsidianIcon::RectangleVertical, Spread::Single),
            pages("Dos páginas (impar)", ObsidianIcon::RectangleVerticalDouble, Spread::Odd),
            pages("Dos páginas (par)", ObsidianIcon::RectangleVerticalDouble, Spread::Even),
            None,
            Some(adapt.checked(self.pdf_themed)),
        ];
        self.show_pdf_menu(id, "pdf-display", 161., items, cx);
    }

    // --- Drawing

    fn render_pdf_inside(&mut self, asked: PdfInside, cx: &mut Context<Self>) -> AnyElement {
        let (id, theme) = (asked.id, cx.global::<AppTheme>().clone());
        let now = Some(std::time::Instant::now());
        if !self.pdfs.contains_key(&id) {
            let mut pdf = PdfView::new(asked.path.clone(), now);
            pdf.jumps = asked.target.split_once('#').map(|(_, part)| jumps(part)).unwrap_or_default();
            self.pdfs.insert(id, pdf);
            self.load_pdf(id, String::new(), cx);
        }
        let pdf = self.pdfs.get_mut(&id).expect("it is open");
        pdf.inside = now;
        let wide = pdf.area.get().size.width;
        if let Some(doc) = pdf.doc().filter(|_| !pdf.sheets.boxes.is_empty() && pdf.tall.is_none_or(|(before, _)| before != wide)) {
            let written = asked.target.split_once('#').and_then(|(_, part)| part.split('&').find_map(|part| part.strip_prefix("height=")?.parse::<f32>().ok()));
            let page = doc.pages[pdf.page].1 * pdf.unit();
            // With the bar and without the line under it.
            pdf.tall = Some((wide, written.filter(|height| *height > 0.).unwrap_or(page) + 38.));
        }
        let tall = pdf.tall.map_or(800., |(_, tall)| tall);
        let colors = &theme.colors;
        div()
            .relative()
            .flex()
            .w_full()
            .h(px(tall))
            .cursor_default()
            .occlude()
            .child(self.render_pdf_with(id, Some(&asked), &theme, cx))
            .child(crate::shell::canvas_ui::canvas_view::corners(theme.radius.s, colors.background_primary).absolute().inset_0())
            .child(ring(px(0.), theme.radius.s, colors.background_modifier_border).border_1())
            // The note under it has nothing to do with these.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .into_any_element()
    }

    pub(in crate::shell) fn render_pdf(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        self.render_pdf_with(id, None, theme, cx)
    }

    fn render_pdf_with(&self, id: usize, inside: Option<&PdfInside>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        self.pdf_drawn.set(id);
        let Some(pdf) = self.pdfs.get(&id) else { return div().flex_1().into_any_element() };
        let whole = div()
            .id(("pdf", id))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(theme.colors.background_primary)
            .capture_any_mouse_down(cx.listener(move |shell, event, window, cx| {
                if shell.pdfs.get(&id).is_some_and(|pdf| pdf.inside.is_some()) {
                    shell.pdf_used = shell.layout.active_tab().map(|tab| (tab.id, id));
                }
                shell.leave_pdf_field(event, window, cx);
            }))
            .on_hover(cx.listener(move |shell, hovered: &bool, _, cx| {
                if *hovered && shell.pdf_over != id {
                    shell.pdf_over = id;
                    cx.notify();
                }
            }))
            // Its line and the one of the note around it are the same.
            .when(inside.is_some(), |el| el.p(px(1.)).rounded(theme.radius.s));
        match &pdf.stage {
            // Nor does the original say that a file is broken.
            Stage::Reading | Stage::Broken => return whole.child(self.render_pdf_bar(id, inside, theme, cx)).into_any_element(),
            Stage::Locked(tried) => return whole.child(self.render_pdf_bar(id, inside, theme, cx)).child(self.render_pdf_password(id, *tried, theme, cx)).into_any_element(),
            Stage::Ready(_) => {}
        }
        let area = pdf.area.clone();
        let shell = cx.entity();
        let measure = gpui::canvas(
            move |bounds, window, _| {
                // Only its size changes what is drawn.
                if area.replace(bounds).size != bounds.size {
                    window.request_animation_frame();
                }
            },
            move |_, _, window, _| {
                let moved = shell.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Bubble && !cx.has_active_drag() {
                        moved.update(cx, |shell, cx| shell.move_on_pdf(id, event.position, cx));
                    }
                });
                window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Bubble && event.button == MouseButton::Left {
                        shell.update(cx, |shell, cx| shell.release_pdf(id, event.position, cx));
                    }
                });
            },
        );
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(measure.absolute().top_0().left_0().size_full())
            .pt(px(pdf.find_height()))
            .child(self.render_pdf_body(id, theme, cx))
            .when(pdf.find.is_some(), |el| el.child(self.render_pdf_find(id, theme, cx)));
        whole.child(self.render_pdf_bar(id, inside, theme, cx)).child(body).into_any_element()
    }

    /// The buttons take the keyboard from the fields, which take it back if they were pressed.
    fn leave_pdf_field(&mut self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.pdf_field = self.knowledge.filter_focused.take();
        cx.notify();
    }

    fn render_pdf_bar(&self, id: usize, inside: Option<&PdfInside>, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let pdf = &self.pdfs[&id];
        let pages = pdf.doc().map_or(0, |doc| doc.pages.len());
        let divider = || div().flex_shrink_0().w(px(1.)).h(px(16.)).bg(colors.background_modifier_border);
        let spacer = || div().flex_shrink_0().w(px(12.));
        let step = move |by: i32| {
            move |shell: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                if let Some(pdf) = shell.pdfs.get_mut(&id) {
                    pdf.step_zoom(by, None);
                }
                cx.notify();
            }
        };
        let total = if pdf.doc().is_some_and(|doc| doc.labels.is_some()) { format!("({} de {pages})", pdf.page + 1) } else { format!("de {pages}") };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .h(px(39.))
            .w_full()
            .px(px(12.))
            .border_b_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .child(self.nav_button("pdf-side", "Alternar barra lateral", ObsidianIcon::LayoutList, pdf.side != Side::Closed, theme, cx, move |shell, _, _, cx| {
                let Some(pdf) = shell.pdfs.get(&id) else { return };
                shell.show_pdf_side(id, if pdf.side == Side::Closed { pdf.last_side } else { Side::Closed });
                cx.notify();
            }))
            .child(self.nav_button("pdf-side-options", "Opciones de barra lateral", ObsidianIcon::ChevronDown, false, theme, cx, move |shell, _, _, cx| shell.pdf_side_menu(id, cx)))
            .child(spacer())
            .child(self.nav_button("pdf-zoom-out", "Alejar", ObsidianIcon::ZoomOut, false, theme, cx, step(-1)))
            .child(divider())
            .child(self.nav_button("pdf-zoom-in", "Acercar", ObsidianIcon::ZoomIn, false, theme, cx, step(1)))
            .child(self.nav_button("pdf-display", "Opciones de pantalla", ObsidianIcon::ChevronDown, false, theme, cx, move |shell, _, _, cx| shell.pdf_display_menu(id, cx)))
            .child(spacer())
            .child(self.render_pdf_page_field(id, pdf.page_name(pdf.page), theme, cx))
            .child(tabular(div()).flex_shrink_0().text_size(px(13.)).line_height(px(16.9)).text_color(colors.text_normal).child(total))
            .when_some(inside.cloned(), |el, inside| {
                let edge = if inside.button { 36. } else { 12. };
                let more = self.nav_button("pdf-more", "Abrir", ObsidianIcon::MoreVertical, false, theme, cx, move |shell, _, _, cx| {
                    let Some(pdf) = shell.pdfs.get(&id) else { return };
                    let button = Bounds::new(pdf.area.get().top_right() - point(px(edge + 28.), px(32.)), gpui::size(px(28.), px(24.)));
                    let items = shell.link_items(inside.source.as_deref(), &LinkTarget::Note(inside.target.clone()), true);
                    // It is not the menu of a text.
                    let items = items.into_iter().filter(|item| item.as_ref().is_none_or(|item| item.label != "Copiar")).collect();
                    shell.show_menu_under(id, button, items, cx);
                });
                el.pr(px(edge)).child(div().flex_1()).child(more)
            })
            .into_any_element()
    }

    /// A bordered field without icons.
    fn render_pdf_field(&self, id: usize, which: SearchBox, shown: String, theme: &AppTheme, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let colors = &theme.colors;
        let focused = self.knowledge.filter_focused == Some(which);
        let hidden = matches!(which, SearchBox::PdfPassword(_));
        let field = self.knowledge.filters.get(&which).cloned().unwrap_or_else(|| TextField::new(shown.clone()));
        let field = if hidden { field.dotted() } else { field };
        let shell = cx.entity();
        let press = move |at: usize, extend: bool, clicks: usize, window: &mut Window, cx: &mut App| {
            shell.update(cx, |shell, cx| {
                let arriving = shell.pdf_field != Some(which);
                let field = shell.knowledge.filters.entry(which).or_insert_with(|| TextField::new(shown.clone()));
                if arriving && !hidden {
                    field.select_all();
                } else {
                    let at = if hidden { field.undotted(at) } else { at };
                    field.press(at, extend, clicks);
                }
                shell.focus_search_box(which, window, cx);
                cx.notify();
            })
        };
        let press = std::rc::Rc::new(press);
        let (whole, end) = (press.clone(), field.text().len());
        // Digits are all as wide.
        let digits = field.text().chars().count() as f32 * 8.2 + 2.;
        div()
            .id(("pdf-field", id))
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .h(px(30.))
            .px(px(9.))
            .rounded(px(5.))
            .bg(colors.background_modifier_form_field)
            .child(ring(px(0.), px(5.), if focused { colors.background_modifier_border_focus } else { colors.background_modifier_border }).border_1())
            .when(focused, |el| el.child(ring(px(2.), px(5.), colors.background_modifier_border_focus)))
            .text_size(px(13.))
            .line_height(px(16.9))
            .text_color(colors.text_normal)
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                whole(end, event.modifiers.shift, event.click_count, window, cx);
            })
            .child(tabular(div()).flex().min_w_0().map(|el| if hidden { el.flex_1() } else { el.w(px(digits)).ml_auto() }).child(FieldText {
                id: "pdf-field-text".into(),
                field,
                placeholder: if hidden { "Contraseña".into() } else { "".into() },
                focused,
                caret_visible: self.caret_visible,
                placeholder_color: colors.text_faint,
                caret_color: colors.caret_color,
                selection_color: colors.selection_background,
                on_press: press,
            }))
    }

    fn render_pdf_page_field(&self, id: usize, shown: String, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        self.render_pdf_field(id, SearchBox::PdfPage(id), shown, theme, cx).w(px(57.4)).into_any_element()
    }

    fn render_pdf_password(&self, id: usize, tried: bool, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let (hint, color) = if tried { ("Contraseña inválida", colors.text_warning) } else { ("Ingrese la contraseña debajo", colors.text_normal) };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(4.))
            .text_size(px(15.))
            .line_height(px(19.5))
            .text_color(colors.text_normal)
            .child(obsidian_icon(ObsidianIcon::LockThin, px(32.), colors.text_normal).mb(px(4.5)))
            .child("Este archivo PDF está protegido por contraseña")
            .child(div().text_size(px(13.)).line_height(px(16.9)).text_color(color).child(hint))
            .child(self.render_pdf_field(id, SearchBox::PdfPassword(id), String::new(), theme, cx).w(px(220.)).mt(px(8.)))
            .into_any_element()
    }

    fn render_pdf_find(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let find = self.pdfs[&id].find.as_ref().expect("it is open");
        let which = SearchBox::PdfFind(id);
        let hover = colors.background_modifier_hover;
        let letter_case = div()
            .id("pdf-find-case")
            .group(ICON_GROUP)
            .flex()
            .items_center()
            .justify_center()
            .w(px(24.))
            .h(px(20.))
            .rounded(px(4.))
            .cursor_pointer()
            .when(find.options.case, |el| el.bg(hover))
            .hover(move |el| el.bg(hover))
            .child(obsidian_icon(ObsidianIcon::LetterCase, px(16.), if find.options.case { colors.text_accent } else { colors.icon_color }))
            .on_hover(cx.listener(|shell, hovered, _, cx| shell.set_hovered_tooltip("pdf-find-case", *hovered, cx)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |shell, _, _, cx| {
                cx.stop_propagation();
                shell.change_pdf_find(id, |options| options.case = !options.case, cx);
            }));
        let letter_case = self.with_tooltip("pdf-find-case", "Coincidir mayúsculas y minúsculas", TooltipPlacement::BottomNear, theme, letter_case);
        let step = move |back: bool| {
            move |shell: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                if let Some(pdf) = shell.pdfs.get_mut(&id) {
                    pdf.step_found(back);
                }
                cx.notify();
            }
        };
        let field = self
            .render_search_box(which, Some(letter_case.into_any_element()), theme, cx)
            .w(px(300.))
            .flex_shrink_0();
        let settings = find.settings.then(|| self.render_pdf_find_settings(id, find, theme, cx));
        div()
            .occlude()
            .capture_any_mouse_down(cx.listener(Self::leave_pdf_field))
            .absolute()
            .top_0()
            .left_0()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(4.))
            .h(px(43.))
            .w_full()
            .px(px(6.))
            .border_b_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .text_size(px(13.))
            .line_height(px(16.9))
            .child(div().mx(px(8.)).italic().text_color(colors.text_muted).child(found_text(find)))
            .child(field)
            .child(self.nav_button("pdf-find-back", "Shift + F3", ObsidianIcon::ArrowUp, false, theme, cx, step(true)))
            .child(self.nav_button("pdf-find-next", "F3", ObsidianIcon::ArrowDown, false, theme, cx, step(false)))
            .child(self.nav_button("pdf-find-settings", "Ajustes de búsqueda", ObsidianIcon::SlidersHorizontal, find.settings, theme, cx, move |shell, _, _, cx| {
                if let Some(find) = shell.pdfs.get_mut(&id).and_then(|pdf| pdf.find.as_mut()) {
                    find.settings = !find.settings;
                }
                cx.notify();
            }))
            .child(div().w(px(1.)).h(px(16.)).bg(colors.background_modifier_border))
            .child(self.nav_button("pdf-find-close", "Cerrar", ObsidianIcon::X, false, theme, cx, move |shell, _, _, cx| shell.close_pdf_find(id, cx)))
            .children(settings)
            .into_any_element()
    }

    fn render_pdf_find_settings(&self, id: usize, find: &Find, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let (colors, options) = (&theme.colors, find.options);
        type Part = fn(&mut FindOptions) -> &mut bool;
        let rows: [(&'static str, bool, Part); 3] = [
            ("Resaltar todo", options.all, |options| &mut options.all),
            ("Coincidir diacríticos", options.accents, |options| &mut options.accents),
            ("Palabras enteras", options.words, |options| &mut options.words),
        ];
        let rows: Vec<_> = rows
            .into_iter()
            .map(|(name, on, part)| {
                div().flex().items_start().justify_between().h(px(27.)).pt(px(4.)).mb(px(8.)).bg(colors.background_primary_alt).child(name).child(
                    toggle(name, on, find.switched == Some(name), theme).id(name).on_click(cx.listener(move |shell, _, _, cx| {
                        if let Some(find) = shell.pdfs.get_mut(&id).and_then(|pdf| pdf.find.as_mut()) {
                            find.switched = Some(name);
                        }
                        shell.change_pdf_find(id, |options| *part(options) = !*part(options), cx);
                    })),
                )
            })
            .collect();
        let panel = div()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|shell, _, _, cx| {
                shell.knowledge.filter_focused = None;
                cx.notify();
            }))
            .on_mouse_down_out(cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                let Some(pdf) = shell.pdfs.get_mut(&id) else { return };
                // Its button closes it by itself.
                let corner = pdf.area.get().top_right() + point(px(-71.), px(9.));
                if let Some(find) = pdf.find.as_mut().filter(|_| !Bounds::new(corner, gpui::size(px(28.), px(24.))).contains(&event.position)) {
                    find.settings = false;
                    cx.notify();
                }
            }))
            .absolute()
            .top(px(39.))
            .right(px(43.))
            .w(px(200.))
            .px(px(8.))
            .py(px(4.))
            .rounded(theme.radius.m)
            .border_1()
            .border_color(colors.background_modifier_border)
            .bg(colors.background_primary)
            .shadow(theme.shadow_s())
            .text_color(colors.text_normal)
            .children(rows);
        gpui::deferred(panel).into_any_element()
    }

    /// The side bar and the pages.
    fn render_pdf_body(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let pdf = &self.pdfs[&id];
        let wide = pdf.side_width;
        let turn = pdf.side_turn.filter(|(since, _)| since.elapsed() < SIDE_TURN);
        let shown = match turn {
            Some((_, Side::Closed)) => pdf.side,
            Some((_, before)) => before,
            None => pdf.side,
        };
        let side = (shown != Side::Closed).then(|| self.render_pdf_side(id, shown, theme, cx));
        if pdf.inside.is_some() {
            // It goes over the pages, which do not move.
            let opening = pdf.side != Side::Closed;
            let side = side.map(|side| {
                let side = div().absolute().top_0().h_full().occlude().child(side);
                match turn {
                    Some(_) => side
                        .with_animation(("pdf-side", usize::from(opening)), Animation::new(SIDE_TURN), move |el, t| {
                            let t = bezier(SWING, t);
                            el.left(px(-wide * if opening { 1. - t } else { t }))
                        })
                        .into_any_element(),
                    None => side.left_0().into_any_element(),
                }
            });
            return div().relative().flex().flex_1().min_h_0().w_full().overflow_hidden().child(self.render_pdf_pages(id, theme, cx)).children(side).into_any_element();
        }
        // Over the pages, which are drawn after the side bar.
        let (hover, dragged) = (theme.colors.divider_color_hover, pdf.side_drag);
        let edge = side.is_some().then(|| {
            div()
                .id("pdf-side-edge")
                .absolute()
                .top_0()
                .bottom_0()
                .left(px(wide - 1.))
                .w(px(3.))
                .cursor(CursorStyle::ResizeColumn)
                .child(hover_fade("line", Duration::from_millis(200), dragged, move |amount, bounds, window| window.paint_quad(fill(bounds, hover.opacity(amount)))).size_full())
                .on_mouse_down(MouseButton::Left, cx.listener(move |shell, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(pdf) = shell.pdfs.get_mut(&id) {
                        pdf.side_drag = true;
                    }
                }))
        });
        let opening = pdf.side != Side::Closed;
        let view = pdf.view_size();
        let row = div()
            .absolute()
            .top_0()
            .h_full()
            .flex()
            .children(side)
            .child(self.render_pdf_pages(id, theme, cx))
            .children(edge);
        // While it moves, the room that the bar leaves or takes is only seen at the right.
        let row = row.w(view.width + px(if shown == Side::Closed { 0. } else { wide }));
        let row = match turn {
            Some(_) => {
                row.with_animation(("pdf-side", usize::from(opening)), Animation::new(SIDE_TURN), move |el, t| {
                    let t = bezier(SWING, t);
                    el.left(px(-wide * if opening { 1. - t } else { t }))
                })
                .into_any_element()
            }
            None => row.left_0().into_any_element(),
        };
        div().relative().flex_1().min_h_0().w_full().overflow_hidden().child(row).into_any_element()
    }

    fn render_pdf_pages(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let pdf = &self.pdfs[&id];
        let (view, seen) = (pdf.view_size(), pdf.seen());
        let sheets = &pdf.sheets;
        let near: Vec<usize> = pdf.in_view().into_iter().map(|(page, _)| page).collect();
        let near = near.first().map_or(0..0, |first| first.saturating_sub(1)..(near[near.len() - 1] + 2).min(sheets.boxes.len()));
        let pages = near.map(|page| self.render_pdf_page(pdf, page, theme)).collect::<Vec<_>>();
        let cursor = match (pdf.picking, pdf.over) {
            (false, Over::Link(..)) => CursorStyle::PointingHand,
            (true, _) | (_, Over::Text) => CursorStyle::IBeam,
            _ => CursorStyle::Arrow,
        };
        let wheel = cx.entity();
        div()
            .id(("pdf-pages", id))
            .relative()
            .flex_shrink_0()
            .w(view.width)
            .h_full()
            .bg(colors.background_primary)
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(move |shell, event, window, cx| shell.press_pdf(id, event, window, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event, window, cx| shell.press_pdf(id, event, window, cx)))
            .child(
                div()
                    .id("pages")
                    .w(px(seen.0))
                    .h(px(seen.1))
                    .overflow_scroll()
                    .track_scroll(&pdf.scroll)
                    .child(div().relative().w(px(sheets.size.0.max(seen.0))).h(px(sheets.size.1)).children(pages)),
            )
            .child(
                gpui::canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        window.on_mouse_event(move |event: &gpui::ScrollWheelEvent, phase, window, cx| {
                            if phase == gpui::DispatchPhase::Capture && event.modifiers.secondary() && hitbox.should_handle_scroll(window) {
                                wheel.update(cx, |shell, cx| shell.wheel_pdf(id, event, cx));
                                cx.stop_propagation();
                            }
                        });
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(bars_beside(("pdf-bars", id), &pdf.scroll, theme))
            .into_any_element()
    }

    fn render_pdf_page(&self, pdf: &PdfView, page: usize, theme: &AppTheme) -> AnyElement {
        let colors = &theme.colors;
        let (sheet, frame) = (pdf.sheets.boxes[page], pdf.sheets.frame);
        let (width, height) = (sheet.size.width - frame * 2., sheet.size.height - frame * 2.);
        let (accent, lit_color) = (colors.color_accent, Hsla::from(gpui::rgb(0xffd000)));
        let mut marks: Vec<(Bounds<Pixels>, Hsla, bool)> = Vec::new();
        // Rounded, unless they are over each other, as the lines of a stretch are.
        let mut mark = |boxes: Vec<Bounds<Pixels>>, around: f32, color: Hsla| {
            let (parts, twice) = joined(&boxes.into_iter().map(|area| area.dilate(px(around))).collect::<Vec<_>>());
            marks.extend(parts.into_iter().map(|area| (area, color.opacity(0.2), around > 0. && !twice)));
        };
        let boxes = |marked: Marked| pdf.boxes_of(page, (page, marked[0], marked[1]), (page, marked[2], marked[3]));
        if let Some(find) = &pdf.find {
            let here = |current: bool| find.found.iter().enumerate().filter(move |(at, (of, _))| *of == page && (*at == find.current) == current);
            if find.options.all {
                mark(here(false).flat_map(|(_, (_, marked))| boxes(*marked)).collect(), 3., colors.syntax_function);
            }
            mark(here(true).flat_map(|(_, (_, marked))| boxes(*marked)).collect(), 3., accent);
        }
        if let Some((_, Lit::Text(marked))) = pdf.marked.as_ref().filter(|(of, _)| *of == page) {
            mark(boxes(*marked), 4., lit_color);
        }
        if let Some((from, to)) = pdf.selection() {
            mark(pdf.selected_boxes(page, from, to), 0., accent);
        }
        let unit = pdf.unit();
        let place = |area| pdf.area_of(page, area);
        let links = pdf.links.get(&page).map(|links| links.as_slice()).unwrap_or_default();
        let lit = pdf.marked.as_ref().filter(|(of, _)| *of == page).and_then(|(_, lit)| links.iter().find(|link| matches!(lit, Lit::Link(name) if link.name.as_ref() == Some(name))));
        let frames: Vec<_> = links.iter().filter_map(|link| Some((place(link.area), link.frame?))).map(|(area, (wide, color))| {
            let area = Bounds::from_corners(area.origin.map(|side| side.floor()), area.bottom_right().map(|side| side.round()));
            (area, px((wide * unit).floor().max(1.)), Hsla::from(gpui::rgb(color)))
        }).collect();
        if let Over::Link(_, at) = pdf.over
            && pdf.over == Over::Link(page, at)
            && let Some(link) = links.get(at)
        {
            marks.push((place(link.area), accent.opacity(0.1), false));
        }
        let painted = gpui::canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for (area, color, ringed) in marks {
                    let area = Bounds::new(bounds.origin + area.origin, area.size);
                    window.paint_quad(fill(area, color).corner_radii(if ringed { px(4.) } else { px(0.) }));
                }
                for (area, wide, color) in frames {
                    let area = Bounds::new(bounds.origin + area.origin, area.size);
                    window.paint_quad(gpui::outline(area, color, gpui::BorderStyle::Solid).border_widths(wide));
                }
            },
        );
        let picture = |left: Pixels, top: Pixels| {
            let picture = pdf.pictures.get(&page)?;
            let image = picture.image.clone()?;
            // At its own size it is not blurred by a stretch of less than a pixel.
            let own = image.size(0);
            let (wide, high) = if picture.fresh(unit) {
                let density = picture.density(unit);
                (own.width.0 as f32 / density, own.height.0 as f32 / density)
            } else {
                (width, height)
            };
            Some(gpui::img(gpui::ImageSource::Render(image)).absolute().left(left).top(top).w(px(wide)).h(px(high)))
        };
        let light = theme.mode == ThemeMode::Light;
        let back = if self.pdf_themed { colors.background_primary } else { gpui::white() };
        let lit = lit.map(|link| {
            let area = place(link.area).dilate(px(LIT_FRAME));
            let whole = div().absolute().left(area.left()).top(area.top()).w(area.size.width).h(area.size.height).rounded(theme.radius.s);
            // Shadows also go under what throws them, so this part of the page is drawn again.
            whole
                .shadow(theme.shadow_s())
                .child(div().absolute().inset_0().overflow_hidden().bg(back).children(picture(-area.left(), -area.top())))
                .child(div().absolute().inset_0().rounded(theme.radius.s).border_4().border_color(lit_color.opacity(0.8)).bg(lit_color.opacity(0.1)))
        });
        div()
            .absolute()
            .left(px(sheet.origin.x + frame))
            .top(px(sheet.origin.y + frame))
            .w(px(width))
            .h(px(height))
            .when(light, |el| el.shadow(rustdian_theme::shadows(&[(0.1, 2., 8.)])))
            .child(ring(px(1.), px(0.), if light { gpui::black().opacity(0.05) } else { colors.background_modifier_border }))
            .child(div().absolute().inset_0().overflow_hidden().bg(back).children(picture(px(0.), px(0.))))
            .children(lit)
            .child(painted.absolute().top_0().left_0().size_full())
            .into_any_element()
    }

    fn render_pdf_side(&self, id: usize, shown: Side, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let pdf = &self.pdfs[&id];
        let content = match shown {
            Side::Contents => self.render_pdf_contents(id, theme, cx),
            _ => self.render_pdf_thumbs(id, theme, cx),
        };
        div()
            .relative()
            .flex()
            .flex_shrink_0()
            .w(px(pdf.side_width))
            .h_full()
            .border_r_1()
            .border_color(colors.divider_color)
            .bg(colors.background_primary)
            .child(content)
            .into_any_element()
    }

    fn render_pdf_thumbs(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let pdf = &self.pdfs[&id];
        let doc = pdf.doc().expect("it is ready");
        let light = theme.mode == ThemeMode::Light;
        let edge = if light { gpui::black().opacity(0.15) } else { colors.background_modifier_border };
        let hover = colors.background_modifier_hover;
        let near = pdf.thumbs_in_view(doc);
        let thumbs: Vec<_> = doc
            .pages
            .iter()
            .enumerate()
            .map(|(page, size)| {
                let height = thumb_height(*size);
                let space = div().relative().flex_shrink_0().w(px(THUMB_BOX)).h(px(height + 16.));
                if !near.contains(&page) {
                    return space.into_any_element();
                }
                let name = pdf.page_name(page);
                let picture = pdf.thumbs.get(&page).and_then(|picture| picture.image.clone());
                space
                    .id(("pdf-thumb", page))
                    .cursor_pointer()
                    // The picture covers all but the frame of the original.
                    .rounded(theme.radius.s)
                    .when(pdf.page == page, |el| el.bg(hover))
                    .hover(move |el| el.bg(hover))
                    .child(
                        div()
                            .absolute()
                            .top(px(8.))
                            .left(px(8.))
                            .w(px(98.))
                            .h(px(height))
                            .when(light, |el| el.shadow(rustdian_theme::shadows(&[(0.2, 2., 8.)])))
                            .p(px(1.))
                            .children(picture.map(|image| gpui::img(gpui::ImageSource::Render(image)).size_full()))
                            .child(ring(px(1.), px(0.), edge)),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(12.))
                            .bottom(px(12.))
                            .px(px(4.))
                            .py(px(2.))
                            .rounded(px(3.))
                            .bg(colors.background_secondary)
                            .text_size(px(12.))
                            .line_height(px(12.))
                            .text_color(colors.text_muted)
                            .child(name),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        if let Some(pdf) = shell.pdfs.get_mut(&id) {
                            pdf.go_to_page(page);
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                        let label = format!("Copiar enlace a la página {}", page + 1);
                        let copy = MenuItem::new(label, Some(ObsidianIcon::Copy), move |shell, _, cx| shell.copy_pdf_link(id, page, String::new(), None, cx));
                        shell.show_menu(event.position, vec![Some(copy)], cx);
                    }))
                    .into_any_element()
            })
            .collect();
        let (area, tall) = (pdf.side_width - 1., pdf.thumbs_height(doc));
        // In a narrow bar a thumb goes past both sides, and only the right one can be reached.
        let bar = if tall > f32::from(pdf.view_size().height) { BAR } else { 0. };
        let past = ((THUMB_BOX + 24. + bar - area) / 2.).max(0.);
        let low = if past > 0. { BAR } else { 0. };
        let rows = div().flex().flex_shrink_0().flex_wrap().justify_center().gap(px(4.)).w(px(area - bar)).py(px(12.)).px(px(12. - past)).children(thumbs);
        div()
            .relative()
            .size_full()
            .pr(px(bar))
            .pb(px(low))
            .child(
                div()
                    .id(("pdf-thumbs", id))
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&pdf.thumbs_scroll)
                    .child(div().w(px(area - bar + past)).child(rows)),
            )
            .children(bars_beside(("pdf-thumb-bars", id), &pdf.thumbs_scroll, theme))
            .into_any_element()
    }

    fn render_pdf_contents(&self, id: usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let pdf = &self.pdfs[&id];
        let doc = pdf.doc().expect("it is ready");
        let mut number = 0;
        let rows = self.render_pdf_entries(id, &doc.entries, 0, &mut number, theme, cx);
        div().id(("pdf-contents", id)).size_full().p(px(8.)).child(rows).scrollable(&scroll_handle(("pdf-contents", id), cx), theme).into_any_element()
    }

    /// `number` is that of the next entry.
    fn render_pdf_entries(&self, id: usize, entries: &[Entry], depth: usize, number: &mut usize, theme: &AppTheme, cx: &mut Context<Self>) -> AnyElement {
        let colors = &theme.colors;
        let indent = px(17. * depth as f32);
        let doc = self.pdfs[&id].doc().expect("it is ready");
        let mut list = div().relative().flex().flex_col().w_full();
        for entry in entries {
            let at = *number;
            *number += 1;
            let key = entry_key(id, at);
            let inside = (!entry.inside.is_empty()).then(|| self.render_pdf_entries(id, &entry.inside, depth + 1, number, theme, cx));
            let page = match &entry.target {
                Some(Target::Inside(dest)) => Some((dest.page, doc.point(dest), dest.clone())),
                _ => None,
            };
            let name = page.as_ref().map(|(page, ..)| self.pdfs[&id].page_name(*page));
            let picked = self.pdfs[&id].entry == Some(at);
            let (target, dest, title) = (entry.target.clone(), page.map(|(.., dest)| dest), entry.title.clone());
            let row = side_row(SharedString::from(key.clone()), px(24.) + indent, theme)
                .when(picked, |el| el.bg(colors.background_modifier_hover).text_color(colors.text_normal))
                .when(entry.bold, |el| el.font_weight(gpui::FontWeight::BOLD))
                .when(entry.italic, |el| el.italic())
                .on_click(cx.listener(move |shell, _, _, cx| {
                    if let Some(pdf) = shell.pdfs.get_mut(&id) {
                        pdf.entry = Some(at);
                    }
                    if let Some(target) = &target {
                        shell.follow_pdf_target(id, target, cx);
                    }
                }))
                .when_some(dest, |el, dest| {
                    el.on_mouse_down(MouseButton::Right, cx.listener(move |shell, event: &MouseDownEvent, _, cx| {
                        let (title, dest) = (title.clone(), dest.clone());
                        let label = format!("Copiar enlace a “{title}”");
                        let copy = MenuItem::new(label, Some(ObsidianIcon::Copy), move |shell, _, cx| {
                            shell.copy_pdf_link(id, dest.page, offset_part(&dest), Some(title.clone()), cx);
                        });
                        shell.show_menu(event.position, vec![Some(copy)], cx);
                    }))
                })
                .when(inside.is_some(), |el| {
                    let turned = key.clone();
                    el.child(
                        div()
                            .id("fold")
                            .absolute()
                            .left(indent + px(4.))
                            .top_0()
                            .bottom_0()
                            .w(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(self.chevron(&key, false, theme))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                cx.stop_propagation();
                                shell.toggle_fold(turned.clone(), cx);
                            })),
                    )
                })
                .child(row_label(entry.title.clone(), theme))
                .children(name.map(|name| flair(name, theme)));
            let width = px(self.pdfs[&id].side_width - 1. - 16.);
            let inside = inside.and_then(|inside| self.fold(&key, false, Some(width), || {
                let guide = div().absolute().top_0().bottom_0().left(indent + px(12.)).w(px(1.)).bg(colors.indentation_guide_color);
                div().relative().child(inside).child(guide).into_any_element()
            }));
            list = list.child(row).children(inside);
        }
        list.into_any_element()
    }
}

fn entry_key(id: usize, at: usize) -> String {
    format!("pdf:{id}:{at}")
}

/// Where a place is, as links write it.
fn offset_part(dest: &Dest) -> String {
    let side = |side: Option<f32>| side.map(|side| side.to_string()).unwrap_or_default();
    match (dest.x, dest.y, dest.zoom) {
        (None, None, _) => String::new(),
        (x, y, Zoom::To(zoom)) => format!("&offset={},{},{zoom}", side(x), side(y)),
        (x, y, _) => format!("&offset={},{}", side(x), side(y)),
    }
}

/// Frees them once the window is not in use.
fn drop_pictures(pictures: Vec<Arc<RenderImage>>, cx: &mut Context<AppShell>) {
    if !pictures.is_empty() {
        cx.defer(move |cx| {
            for picture in pictures {
                cx.drop_image(picture, None);
            }
        });
    }
}
