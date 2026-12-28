//! The commands, their names and their keys, as the original has them (Fase 4 spec, §5).


use gpui::{Action, KeyBinding};

use rustdian_editor::{EditCommand, Inline, TableCommand};
use rustdian_theme::ObsidianIcon;

use crate::shell;

/// Identificador tipado de cada comando ejecutable desde la Command Palette (`Ctrl+P`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandId {
    OpenQuickSwitcher,
    OpenCommandPalette,
    OpenGlobalSearch,
    CreateNewNote,
    CreateNewFolder,
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    ReopenTab,
    SaveActiveNote,
    ToggleViewMode,
    SplitVertical,
    SplitHorizontal,
    ToggleLeftSidebar,
    ToggleRightSidebar,
    ToggleRibbon,
    OpenGraphView,
    OpenLocalGraph,
    ShowBacklinks,
    ShowOutgoing,
    ShowTags,
    ShowOutline,
    ShowAllProperties,
    ShowFileProperties,
    OpenLinkedBacklinks,
    OpenLinkedOutgoing,
    OpenLinkedOutline,
    ToggleInlineBacklinks,
    AddProperty,
    RevealActiveFile,
    ToggleReadableLineLength,
    ToggleTheme,
    OpenVaultStarter,
    OpenSettings,
    NavigateBack,
    NavigateForward,
    MoveFile,
    MergeFile,
    DuplicateFile,
    DeleteFile,
    ShowBookmarks,
    BookmarkTab,
    BookmarkSearch,
    Unbookmark,
    BookmarkHeading,
    BookmarkAllTabs,
    OpenHelp,
    OpenSandbox,
    ShowDebugInfo,
    ShowTrash,
    Edit(EditCommand),
    FindInNote,
    ReplaceInNote,
    ToggleSource,
    ToggleFold,
    CursorAbove,
    CursorBelow,
    FoldMore,
    FoldLess,
    FoldAll,
    UnfoldAll,
    /// 9 is the last one.
    SelectTab(u8),
    TogglePin,
    ToggleStackedTabs,
    ToggleLineNumbers,
    IncreaseFont,
    DecreaseFont,
    CopyPath,
    CopyFullPath,
    OpenWithDefaultApp,
    ShowInFolder,
    EditTitle,
    NewNoteHere,
    NewNoteRight,
    OpenToday,
    NewCanvas,
    JumpToGroup,
    CardToFile,
    OpenRandom,
    NewUnique,
    UniqueLink,
    ManageLayouts,
    LoadLayout,
    SaveLayout,
    SaveAndLoadLayout,
    ShowFootnotes,
    OpenRecovery,
    /// The next daily note, or the one before.
    StepDaily(bool),
    InsertTemplate,
    InsertDate,
    InsertTime,
    FollowLink(LinkPlace),
    FocusEditor,
    FocusPane(Toward),
    CloseGroup,
    CloseOthersInGroup,
    CloseOthers,
    ToggleDefaultMode,
    FoldProperties,
    HeadingMenu,
    TextMenu,
    AddAlias,
    ClearProperties,
    CopyUrl,
    SwitchVault,
    Reload,
    SwitchTheme,
    CloseWindow,
    ShowExplorer,
    AttachFile,
    BookmarkBlock,
    AnimateGraph,
    RenameHeading,
    ExtractHeading,
    ExtractSelection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkPlace {
    Here,
    NewTab,
    Right,
}

impl LinkPlace {
    /// Where a click with these keys opens a link.
    pub fn of(keys: gpui::Modifiers) -> Self {
        match (keys.secondary(), keys.alt) {
            (true, true) => Self::Right,
            (true, false) => Self::NewTab,
            _ => Self::Here,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Toward {
    Left,
    Right,
    Up,
    Down,
}

/// Descriptor de un comando registrado en la Command Palette.
#[derive(Debug, Clone, Copy)]
pub struct CommandDescriptor {
    pub id: CommandId,
    pub category: &'static str,
    pub label: &'static str,
    shortcut: Option<CommandShortcut>,
}

impl CommandDescriptor {
    pub fn full_label(self) -> String {
        if self.category.is_empty() {
            return self.label.to_owned();
        }
        format!("{}: {}", self.category, self.label)
    }

    pub fn config_key(self) -> String {
        format!("{:?}", self.id)
    }

    pub fn effective_hotkeys(self, settings: &rustdian_core::Settings) -> Vec<String> {
        if let Some(keys) = settings.hotkeys.get(&self.config_key()) {
            return keys.clone();
        }
        let Some(shortcut) = self.shortcut else { return Vec::new() };
        let modifier = if cfg!(target_os = "macos") && !matches!(self.id, CommandId::NextTab | CommandId::PreviousTab) { "cmd" } else { "ctrl" };
        [Some(shortcut.primary), shortcut.alias].into_iter().flatten()
            // `!` marks the keys that go without Ctrl.
            .map(|keys| keys.strip_prefix('!').map_or_else(|| format!("{modifier}-{keys}"), str::to_owned)).collect()
    }

    pub fn action(self) -> Option<Box<dyn Action>> {
        let shortcut = self.shortcut?;
        let bind = shortcut.bind?;
        Some(bind(&format!("ctrl-{}", shortcut.primary)).action().boxed_clone())
    }
}

#[derive(Debug, Clone, Copy)]
struct CommandShortcut {
    primary: &'static str,
    alias: Option<&'static str>,
    bind: Option<fn(&str) -> KeyBinding>,
}

impl CommandShortcut {
    fn bindings(self) -> impl Iterator<Item = KeyBinding> {
        self.bind.into_iter().flat_map(move |bind| {
            [Some(self.primary), self.alias]
                .into_iter()
                .flatten()
                .flat_map(move |keys| {
                    ["ctrl", "cmd"].map(|modifier| bind(&format!("{modifier}-{keys}")))
                })
        })
    }
}

macro_rules! bound {
    ($action:ident, $primary:literal $(, $alias:literal)?) => {
        Some(CommandShortcut {
            primary: $primary,
            alias: [$(Some($alias),)? None][0],
            bind: Some(|keys| KeyBinding::new(keys, shell::$action, Some("RustdianShell"))),
        })
    };
}

pub fn format_hotkey(key: &str) -> String {
    key.split('-').map(|part| match part {
        "ctrl" => "Ctrl".to_owned(),
        "cmd" => "Cmd".to_owned(),
        "super" => "Super".to_owned(),
        "win" => "Win".to_owned(),
        "alt" if cfg!(target_os = "macos") => "Option".to_owned(),
        "alt" => "Alt".to_owned(),
        "shift" => "Shift".to_owned(),
        "tab" => "Tab".to_owned(),
        "enter" => "Enter".to_owned(),
        "left" => "←".to_owned(),
        "right" => "→".to_owned(),
        "-" | "" if key.ends_with("--") => "-".to_owned(),
        _ => part.to_ascii_uppercase(),
    }).collect::<Vec<_>>().join("+")
}

pub fn command_bindings(settings: &rustdian_core::Settings) -> impl Iterator<Item = KeyBinding> + '_ {
    ALL_COMMANDS.iter().filter_map(move |command| {
        (!settings.hotkeys.contains_key(&command.config_key())).then_some(command.shortcut).flatten()
    }).flat_map(CommandShortcut::bindings)
}

impl CommandId {
    /// Its mark in the lists of the settings; the rest get a question mark.
    pub fn icon(self) -> ObsidianIcon {
        use {EditCommand::*, Inline::*, TableCommand::*};
        match self {
            Self::Edit(InsertWikilink) => ObsidianIcon::BracketGlyph,
            Self::Edit(Heading(1)) => ObsidianIcon::Heading1,
            Self::Edit(Heading(2)) => ObsidianIcon::Heading2,
            Self::Edit(Heading(3)) => ObsidianIcon::Heading3,
            Self::Edit(Heading(4)) => ObsidianIcon::Heading4,
            Self::Edit(Heading(5)) => ObsidianIcon::Heading5,
            Self::Edit(Heading(6)) => ObsidianIcon::Heading6,
            Self::HeadingMenu | Self::Edit(Heading(0)) => ObsidianIcon::HeadingGlyph,
            Self::Edit(Table(AlignCenter)) => ObsidianIcon::AlignCenter,
            Self::Edit(Table(AlignLeft)) => ObsidianIcon::AlignLeft,
            Self::Edit(Table(AlignRight)) => ObsidianIcon::AlignRight,
            Self::ShowAllProperties => ObsidianIcon::Archive,
            Self::Edit(Table(RowDown)) => ObsidianIcon::ArrowDown,
            Self::PreviousTab | Self::NavigateBack | Self::Edit(Table(ColumnLeft)) => ObsidianIcon::ArrowLeft,
            Self::NextTab | Self::NavigateForward | Self::Edit(Table(ColumnRight)) => ObsidianIcon::ArrowRight,
            Self::Edit(Table(RowUp)) => ObsidianIcon::ArrowUp,
            Self::OpenWithDefaultApp => ObsidianIcon::ArrowUpRight,
            Self::Edit(Toggle(Bold)) => ObsidianIcon::Bold,
            Self::ShowBookmarks => ObsidianIcon::Bookmark,
            Self::Unbookmark | Self::BookmarkBlock | Self::BookmarkHeading | Self::BookmarkAllTabs | Self::BookmarkTab => ObsidianIcon::BookmarkPlus,
            Self::ToggleViewMode => ObsidianIcon::BookOpen,
            Self::OpenToday | Self::InsertDate => ObsidianIcon::CalendarDays,
            Self::OpenRecovery => ObsidianIcon::RotateCcw,
            Self::StepDaily(false) => ObsidianIcon::CalendarMinus,
            Self::StepDaily(true) => ObsidianIcon::CalendarPlus,
            Self::Edit(ChecklistStatus) | Self::Edit(CycleList) => ObsidianIcon::SquareCheck,
            Self::InsertTime => ObsidianIcon::Clock,
            Self::Edit(InsertCodeBlock) => ObsidianIcon::Code,
            Self::Edit(Toggle(Code)) | Self::ToggleSource => ObsidianIcon::CodeTwo,
            Self::CopyPath | Self::InsertTemplate | Self::Edit(Table(ColumnCopy)) | Self::Edit(Table(RowCopy)) => ObsidianIcon::Copy,
            Self::Edit(SwapLineDown) => ObsidianIcon::CornerRightDown,
            Self::Edit(SwapLineUp) => ObsidianIcon::CornerRightUp,
            Self::ToggleFold | Self::FoldProperties => ObsidianIcon::Diff,
            Self::EditTitle | Self::RenameHeading => ObsidianIcon::EditThree,
            Self::Edit(ClearFormatting) => ObsidianIcon::Eraser,
            Self::NewNoteRight | Self::NewNoteHere | Self::CreateNewNote => ObsidianIcon::FilePlus,
            Self::ShowExplorer | Self::DuplicateFile | Self::ShowInFolder => ObsidianIcon::Files,
            Self::NewCanvas => ObsidianIcon::LayoutDashboard,
            Self::JumpToGroup => ObsidianIcon::Move,
            Self::CardToFile => ObsidianIcon::FileInput,
            Self::OpenRandom => ObsidianIcon::Dice,
            Self::NewUnique => ObsidianIcon::BoxGlyph,
            Self::ManageLayouts | Self::LoadLayout | Self::SaveAndLoadLayout => ObsidianIcon::Layout,
            Self::SaveLayout => ObsidianIcon::Save,
            Self::Edit(InsertFootnote) | Self::ShowFootnotes => ObsidianIcon::FileSignature,
            Self::CreateNewFolder => ObsidianIcon::FolderPlus,
            Self::MoveFile => ObsidianIcon::FolderTree,
            Self::CursorAbove | Self::CursorBelow => ObsidianIcon::MousePointerClick,
            Self::FoldMore => ObsidianIcon::FoldVertical,
            Self::AddAlias => ObsidianIcon::Forward,
            Self::OpenLocalGraph | Self::OpenGraphView => ObsidianIcon::GitFork,
            Self::MergeFile => ObsidianIcon::GitMerge,
            Self::CopyFullPath => ObsidianIcon::HardDrive,
            Self::Edit(Toggle(HighlightColor('🟡'))) | Self::Edit(Toggle(HighlightColor('🔵'))) | Self::Edit(Toggle(HighlightColor('🟣'))) | Self::Edit(Toggle(HighlightColor('🟠'))) | Self::Edit(Toggle(HighlightColor('🔴'))) | Self::Edit(Toggle(HighlightColor('🟢'))) | Self::Edit(Toggle(Highlight)) => ObsidianIcon::Highlighter,
            Self::Edit(Indent) => ObsidianIcon::Indent,
            Self::ShowFileProperties => ObsidianIcon::Info,
            Self::Edit(Toggle(Italic)) => ObsidianIcon::Italic,
            Self::ToggleStackedTabs => ObsidianIcon::Layers,
            Self::UniqueLink | Self::FollowLink(_) | Self::OpenLinkedBacklinks | Self::ToggleInlineBacklinks | Self::ShowBacklinks | Self::OpenLinkedOutgoing | Self::ShowOutgoing | Self::Edit(InsertLink) => ObsidianIcon::Link,
            Self::Edit(BulletList) | Self::OpenLinkedOutline | Self::ShowOutline => ObsidianIcon::List,
            Self::Edit(NumberedList) | Self::ToggleLineNumbers => ObsidianIcon::ListOrdered,
            Self::UnfoldAll => ObsidianIcon::MaximizeTwo,
            Self::TextMenu => ObsidianIcon::Menu,
            Self::FoldAll => ObsidianIcon::Minimize2,
            Self::Edit(InsertRule) => ObsidianIcon::Minus,
            Self::RevealActiveFile | Self::OpenQuickSwitcher => ObsidianIcon::Navigation,
            Self::Edit(Unindent) => ObsidianIcon::Outdent,
            Self::ClearProperties => ObsidianIcon::PackageX,
            Self::Edit(Table(RowAfter)) => ObsidianIcon::PanelBottomClose,
            Self::Edit(Table(ColumnBefore)) => ObsidianIcon::PanelLeftClose,
            Self::Edit(Table(ColumnAfter)) => ObsidianIcon::PanelRightClose,
            Self::Edit(Table(RowBefore)) => ObsidianIcon::PanelTopClose,
            Self::AttachFile => ObsidianIcon::Paperclip,
            Self::Edit(Toggle(Comment)) => ObsidianIcon::Percent,
            Self::TogglePin => ObsidianIcon::Pin,
            Self::AddProperty => ObsidianIcon::PlusCircle,
            Self::Edit(Blockquote) | Self::Edit(InsertCallout) => ObsidianIcon::Quote,
            Self::ToggleReadableLineLength => ObsidianIcon::Ruler,
            Self::ExtractHeading | Self::ExtractSelection | Self::Edit(DeleteParagraph) => ObsidianIcon::Scissors,
            Self::OpenGlobalSearch | Self::FindInNote | Self::ReplaceInNote | Self::BookmarkSearch => ObsidianIcon::Search,
            Self::SplitHorizontal => ObsidianIcon::SeparatorHorizontal,
            Self::SplitVertical => ObsidianIcon::SeparatorVertical,
            Self::OpenSettings => ObsidianIcon::Settings,
            Self::Edit(Toggle(Math)) => ObsidianIcon::Sigma,
            Self::Edit(InsertMathBlock) => ObsidianIcon::SigmaSquare,
            Self::Edit(InsertEmbed) => ObsidianIcon::StickyNote,
            Self::Edit(Toggle(Strikethrough)) => ObsidianIcon::Strikethrough,
            Self::Edit(InsertTable) => ObsidianIcon::Table,
            Self::Edit(InsertTag) | Self::ShowTags => ObsidianIcon::Tag,
            Self::OpenCommandPalette => ObsidianIcon::TerminalSquare,
            Self::DeleteFile | Self::Edit(Table(ColumnDelete)) | Self::Edit(Table(RowDelete)) => ObsidianIcon::Trash2,
            Self::ReopenTab => ObsidianIcon::Undo2,
            Self::FoldLess => ObsidianIcon::UnfoldVertical,
            Self::CopyUrl => ObsidianIcon::LucideVault,
            Self::AnimateGraph => ObsidianIcon::Wand,
            Self::CloseGroup | Self::CloseTab | Self::CloseOthersInGroup | Self::CloseOthers | Self::CloseWindow => ObsidianIcon::X,
            Self::OpenHelp => ObsidianIcon::QuestionMarkGlyph,
            Self::SwitchVault | Self::OpenVaultStarter => ObsidianIcon::Vault,
            _ => ObsidianIcon::QuestionMarkGlyph,
        }
    }

    /// The part of the application that has the command; without it, the command goes too.
    pub fn plugin(self) -> Option<&'static str> {
        Some(match self {
            Self::OpenGlobalSearch => "global-search",
            Self::MergeFile | Self::ExtractHeading | Self::ExtractSelection => "note-composer",
            Self::ShowBacklinks | Self::OpenLinkedBacklinks | Self::ToggleInlineBacklinks => "backlink",
            Self::ShowOutgoing | Self::OpenLinkedOutgoing => "outgoing-link",
            Self::ShowOutline | Self::OpenLinkedOutline => "outline",
            Self::ShowExplorer | Self::RevealActiveFile | Self::CreateNewNote | Self::NewNoteHere | Self::NewNoteRight | Self::CreateNewFolder
            | Self::MoveFile | Self::DuplicateFile => "file-explorer",
            Self::ShowBookmarks | Self::BookmarkTab | Self::BookmarkSearch | Self::Unbookmark | Self::BookmarkHeading | Self::BookmarkBlock
            | Self::BookmarkAllTabs => "bookmarks",
            Self::OpenToday | Self::StepDaily(_) => "daily-notes",
            Self::OpenRecovery => "file-recovery",
            Self::NewCanvas | Self::JumpToGroup | Self::CardToFile => "canvas",
            Self::OpenRandom => "random-note",
            Self::NewUnique | Self::UniqueLink => "zk-prefixer",
            Self::ManageLayouts | Self::LoadLayout | Self::SaveLayout | Self::SaveAndLoadLayout => "workspaces",
            Self::ShowFootnotes => "footnotes",
            Self::OpenCommandPalette => "command-palette",
            Self::ShowTags => "tag-pane",
            Self::InsertTemplate | Self::InsertDate | Self::InsertTime => "templates",
            Self::OpenQuickSwitcher => "switcher",
            Self::ShowAllProperties | Self::ShowFileProperties => "properties",
            Self::OpenGraphView | Self::OpenLocalGraph | Self::AnimateGraph => "graph",
            _ => return None,
        })
    }

    /// Commands about the open note are not offered without one.
    pub fn needs_note(self) -> bool {
        matches!(
            self,
            Self::SaveActiveNote
                | Self::ToggleViewMode
                | Self::OpenLocalGraph
                | Self::OpenLinkedBacklinks
                | Self::OpenLinkedOutgoing
                | Self::OpenLinkedOutline
                | Self::ToggleInlineBacklinks
                | Self::AddProperty
                | Self::AddAlias
                | Self::ClearProperties
                | Self::CopyUrl
                | Self::RevealActiveFile
                | Self::MoveFile
                | Self::MergeFile
                | Self::DuplicateFile
                | Self::DeleteFile
                | Self::Unbookmark
                | Self::BookmarkHeading
                | Self::FindInNote
                | Self::FoldAll
                | Self::UnfoldAll
                | Self::CopyPath
                | Self::CopyFullPath
                | Self::OpenWithDefaultApp
                | Self::ShowInFolder
                | Self::EditTitle
                | Self::FocusEditor
                | Self::FoldProperties
        )
    }

    /// Commands that are only offered while a note is being edited.
    pub fn needs_editor(self) -> bool {
        matches!(
            self,
            Self::Edit(_) | Self::ReplaceInNote | Self::ToggleSource | Self::ToggleFold | Self::CursorAbove | Self::CursorBelow | Self::FoldMore | Self::FoldLess | Self::BookmarkHeading
                | Self::UniqueLink | Self::InsertDate | Self::InsertTime | Self::HeadingMenu | Self::TextMenu | Self::AttachFile | Self::BookmarkBlock
        )
    }
}

const fn plain(id: CommandId, label: &'static str) -> CommandDescriptor {
    CommandDescriptor { id, category: "", label, shortcut: None }
}

const fn keyed(id: CommandId, label: &'static str, keys: &'static str) -> CommandDescriptor {
    CommandDescriptor { shortcut: Some(CommandShortcut { primary: keys, alias: None, bind: None }), ..plain(id, label) }
}

const fn table(command: TableCommand, label: &'static str) -> CommandDescriptor {
    CommandDescriptor { category: "Tabla", ..plain(CommandId::Edit(EditCommand::Table(command)), label) }
}

/// Catálogo centralizado de todos los comandos funcionales de `rustdian`.
pub const ALL_COMMANDS: &[CommandDescriptor] = &[
    CommandDescriptor {
        id: CommandId::OpenQuickSwitcher,
        category: "Selector rápido",
        label: "Abrir selector rápido",
        shortcut: bound!(OpenQuickSwitcher, "o"),
    },
    CommandDescriptor {
        id: CommandId::OpenCommandPalette,
        category: "Paleta de comandos",
        label: "Abrir paleta de comandos",
        shortcut: bound!(OpenCommandPalette, "p"),
    },
    CommandDescriptor {
        id: CommandId::OpenGlobalSearch,
        category: "Buscar",
        label: "Buscar en todos los archivos",
        shortcut: bound!(OpenGlobalSearch, "shift-f"),
    },
    CommandDescriptor {
        id: CommandId::CreateNewNote,
        category: "",
        label: "Crear nueva nota",
        shortcut: bound!(CreateNewNote, "n"),
    },
    CommandDescriptor {
        id: CommandId::CreateNewFolder,
        category: "Explorador de archivos",
        label: "Crear nueva carpeta",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::NextTab,
        category: "",
        label: "Ir a la siguiente pestaña",
        shortcut: bound!(NextTab, "tab"),
    },
    CommandDescriptor {
        id: CommandId::PreviousTab,
        category: "",
        label: "Ir a la pestaña anterior",
        shortcut: bound!(PreviousTab, "shift-tab"),
    },
    CommandDescriptor {
        id: CommandId::ReopenTab,
        category: "",
        label: "Deshacer cerrar pestaña",
        shortcut: bound!(ReopenTab, "shift-t"),
    },
    CommandDescriptor {
        id: CommandId::SaveActiveNote,
        category: "",
        label: "Guardar el archivo actual",
        shortcut: Some(CommandShortcut {
            primary: "s",
            alias: None,
            bind: None,
        }),
    },
    CommandDescriptor {
        id: CommandId::ToggleViewMode,
        category: "",
        label: "Alternar entre modo edición y vista previa",
        shortcut: bound!(ToggleViewMode, "e"),
    },
    CommandDescriptor {
        id: CommandId::NewTab,
        category: "",
        label: "Nueva pestaña",
        shortcut: bound!(NewTab, "t"),
    },
    CommandDescriptor {
        id: CommandId::CloseTab,
        category: "",
        label: "Cerrar la pestaña actual",
        shortcut: bound!(CloseTab, "w"),
    },
    CommandDescriptor {
        id: CommandId::SplitVertical,
        category: "",
        label: "Dividir a la derecha",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::SplitHorizontal,
        category: "",
        label: "Dividir abajo",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ToggleLeftSidebar,
        category: "",
        label: "Alternar barra lateral izquierda",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ToggleRightSidebar,
        category: "",
        label: "Alternar barra lateral derecha",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ToggleRibbon,
        category: "",
        label: "Alternar cinta",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::OpenGraphView,
        category: "Vista gráfica",
        label: "Abrir vista gráfica",
        shortcut: bound!(OpenGraphView, "g"),
    },
    CommandDescriptor {
        id: CommandId::OpenLocalGraph,
        category: "Vista gráfica",
        label: "Abrir gráfico local",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowBacklinks,
        category: "Enlaces entrantes",
        label: "Mostrar panel de enlaces entrantes",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowOutgoing,
        category: "Enlaces salientes",
        label: "Mostrar panel de enlaces salientes",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowTags,
        category: "Panel de Etiquetas",
        label: "Mostrar panel de etiquetas",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowOutline,
        category: "Esquema",
        label: "Mostrar panel de esquema",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowAllProperties,
        category: "Vista de propiedades",
        label: "Mostrar todas las propiedades",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowFileProperties,
        category: "Vista de propiedades",
        label: "Mostrar propiedades de archivo",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::OpenLinkedBacklinks,
        category: "Enlaces entrantes",
        label: "Abrir enlaces entrantes para el archivo actual",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::OpenLinkedOutgoing,
        category: "Enlaces salientes",
        label: "Abrir enlaces salientes del archivo actual",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ToggleInlineBacklinks,
        category: "Enlaces entrantes",
        label: "Alternar enlaces entrantes en el documento",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::AddProperty,
        category: "",
        label: "Añadir propiedad",
        shortcut: bound!(AddProperty, ";"),
    },
    CommandDescriptor {
        id: CommandId::RevealActiveFile,
        category: "Explorador de archivos",
        label: "Mostrar archivo actual en el explorador de archivos",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ToggleReadableLineLength,
        category: "",
        label: "Alternar longitud de línea legible",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ToggleTheme,
        category: "",
        label: "Alternar modo claro/oscuro",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::OpenVaultStarter,
        category: "",
        label: "Gestionar bóvedas",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::OpenSettings,
        category: "",
        label: "Abrir ajustes",
        shortcut: bound!(OpenSettings, ","),
    },
    CommandDescriptor {
        id: CommandId::NavigateBack,
        category: "",
        label: "Navegar atrás",
        shortcut: bound!(NavigateBack, "alt-left"),
    },
    CommandDescriptor {
        id: CommandId::NavigateForward,
        category: "",
        label: "Navegar adelante",
        shortcut: bound!(NavigateForward, "alt-right"),
    },
    CommandDescriptor {
        id: CommandId::MoveFile,
        category: "",
        label: "Mover archivo a otra carpeta",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::MergeFile,
        category: "Compositor de notas",
        label: "Combinar el archivo actual con otro archivo...",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::DuplicateFile,
        category: "",
        label: "Hacer una copia del archivo actual",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::DeleteFile,
        category: "",
        label: "Eliminar archivo actual",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::ShowBookmarks,
        category: "Marcadores",
        label: "Mostrar marcadores",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::BookmarkTab,
        category: "Marcadores",
        label: "Marcar...",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::BookmarkSearch,
        category: "Marcadores",
        label: "Marcar la búsqueda actual...",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::Unbookmark,
        category: "Marcadores",
        label: "Eliminar el marcador del archivo actual",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::BookmarkHeading,
        category: "Marcadores",
        label: "Marcar el encabezado bajo el cursor...",
        shortcut: None,
    },
    CommandDescriptor {
        id: CommandId::BookmarkAllTabs,
        category: "Marcadores",
        label: "Marcar todas las pestañas...",
        shortcut: None,
    },
    keyed(CommandId::OpenHelp, "Abrir ayuda", "!f1"),
    plain(CommandId::OpenSandbox, "Abrir bóveda de prueba"),
    plain(CommandId::ShowDebugInfo, "Mostrar información de depuración"),
    plain(CommandId::ShowTrash, "Mostrar papelera"),
    CommandDescriptor { category: "Esquema", ..plain(CommandId::OpenLinkedOutline, "Abrir el esquema del archivo actual") },
    keyed(CommandId::FindInNote, "Buscar en archivo actual", "f"),
    keyed(CommandId::ReplaceInNote, "Buscar y reemplazar en el archivo actual", "h"),
    keyed(CommandId::Edit(EditCommand::Toggle(Inline::Bold)), "Alternar negrita para la selección", "b"),
    keyed(CommandId::Edit(EditCommand::Toggle(Inline::Italic)), "Alternar cursiva para la selección", "i"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::Strikethrough)), "Alternar tachado"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::Highlight)), "Alternar resaltado para la selección"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::HighlightColor('🔴'))), "Activar o desactivar el resaltado en rojo"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::HighlightColor('🟠'))), "Activar o desactivar el resaltado en naranja"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::HighlightColor('🟡'))), "Activar o desactivar el resaltado en amarillo"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::HighlightColor('🟢'))), "Activar o desactivar el resaltado en verde"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::HighlightColor('🔵'))), "Activar o desactivar el resaltado en azul"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::HighlightColor('🟣'))), "Activar o desactivar el resaltado en morado"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::Code)), "Alternar código"),
    plain(CommandId::Edit(EditCommand::Toggle(Inline::Math)), "Alternar bloque de ecuación en párrafo"),
    keyed(CommandId::Edit(EditCommand::Toggle(Inline::Comment)), "Alternar comentarios para la selección", "/"),
    plain(CommandId::Edit(EditCommand::ClearFormatting), "Limpiar formato"),
    plain(CommandId::Edit(EditCommand::BulletList), "Alternar lista"),
    plain(CommandId::Edit(EditCommand::NumberedList), "Alternar lista numerada"),
    keyed(CommandId::Edit(EditCommand::ChecklistStatus), "Alternar estado de caja de verificación", "l"),
    plain(CommandId::Edit(EditCommand::CycleList), "Alternar viñeta/caja de verificación"),
    plain(CommandId::Edit(EditCommand::Blockquote), "Alternar bloque de cita"),
    plain(CommandId::Edit(EditCommand::Heading(0)), "Quitar encabezado"),
    plain(CommandId::Edit(EditCommand::Heading(1)), "Fijar como encabezado 1"),
    plain(CommandId::Edit(EditCommand::Heading(2)), "Fijar como encabezado 2"),
    plain(CommandId::Edit(EditCommand::Heading(3)), "Fijar como encabezado 3"),
    plain(CommandId::Edit(EditCommand::Heading(4)), "Fijar como encabezado 4"),
    plain(CommandId::Edit(EditCommand::Heading(5)), "Fijar como encabezado 5"),
    plain(CommandId::Edit(EditCommand::Heading(6)), "Fijar como encabezado 6"),
    plain(CommandId::Edit(EditCommand::Indent), "Sangrar elemento de lista"),
    plain(CommandId::Edit(EditCommand::Unindent), "Desangrar elemento de lista"),
    plain(CommandId::Edit(EditCommand::SwapLineUp), "Intercambiar línea hacia arriba"),
    plain(CommandId::Edit(EditCommand::SwapLineDown), "Intercambiar línea hacia abajo"),
    keyed(CommandId::Edit(EditCommand::DeleteParagraph), "Eliminar párrafo", "d"),
    keyed(CommandId::Edit(EditCommand::InsertLink), "Insertar enlace", "k"),
    plain(CommandId::Edit(EditCommand::InsertWikilink), "Añadir enlace interno"),
    plain(CommandId::Edit(EditCommand::InsertEmbed), "Añadir adjunto"),
    plain(CommandId::Edit(EditCommand::InsertTag), "Añadir etiqueta"),
    plain(CommandId::Edit(EditCommand::InsertCallout), "Insertar destacado"),
    plain(CommandId::Edit(EditCommand::InsertCodeBlock), "Insertar bloque de código"),
    plain(CommandId::Edit(EditCommand::InsertMathBlock), "Insertar bloque de ecuación"),
    plain(CommandId::Edit(EditCommand::InsertRule), "Insertar línea horizontal"),
    plain(CommandId::Edit(EditCommand::InsertTable), "Insertar tabla"),
    plain(CommandId::Edit(EditCommand::InsertFootnote), "Insertar nota al pie"),
    table(TableCommand::ColumnBefore, "Añadir una columna a la izquierda"),
    table(TableCommand::ColumnAfter, "Añadir una columna a la derecha"),
    table(TableCommand::ColumnLeft, "Mover la columna a la izquierda"),
    table(TableCommand::ColumnRight, "Mover la columna a la derecha"),
    table(TableCommand::ColumnCopy, "Duplicar la columna"),
    table(TableCommand::ColumnDelete, "Borrar la columna"),
    table(TableCommand::AlignLeft, "Alinear a la izquierda"),
    table(TableCommand::AlignCenter, "Alinear al centro"),
    table(TableCommand::AlignRight, "Alinear a la derecha"),
    table(TableCommand::RowBefore, "Añadir una fila encima"),
    table(TableCommand::RowAfter, "Añadir una fila debajo"),
    table(TableCommand::RowUp, "Mover la fila arriba"),
    table(TableCommand::RowDown, "Mover la fila abajo"),
    table(TableCommand::RowCopy, "Duplicar la fila"),
    table(TableCommand::RowDelete, "Borrar la fila"),
    plain(CommandId::ToggleSource, "Alternar entre vista previa y código fuente"),
    plain(CommandId::ToggleFold, "Alternar colapso de la línea actual"),
    plain(CommandId::CursorAbove, "Añadir cursor encima"),
    plain(CommandId::CursorBelow, "Añadir cursor debajo"),
    plain(CommandId::FoldMore, "Colapsar más"),
    plain(CommandId::FoldLess, "Colapsar menos"),
    plain(CommandId::FoldAll, "Colapsar todos los títulos y listas"),
    plain(CommandId::UnfoldAll, "Expandir todos los títulos y listas"),
    keyed(CommandId::SelectTab(1), "Ir a la pestaña #1", "1"),
    keyed(CommandId::SelectTab(2), "Ir a la pestaña #2", "2"),
    keyed(CommandId::SelectTab(3), "Ir a la pestaña #3", "3"),
    keyed(CommandId::SelectTab(4), "Ir a la pestaña #4", "4"),
    keyed(CommandId::SelectTab(5), "Ir a la pestaña #5", "5"),
    keyed(CommandId::SelectTab(6), "Ir a la pestaña #6", "6"),
    keyed(CommandId::SelectTab(7), "Ir a la pestaña #7", "7"),
    keyed(CommandId::SelectTab(8), "Ir a la pestaña #8", "8"),
    keyed(CommandId::SelectTab(9), "Ir a la última pestaña", "9"),
    plain(CommandId::TogglePin, "Anclar/Desanclar nota"),
    plain(CommandId::ToggleStackedTabs, "Alternar pestañas apiladas"),
    plain(CommandId::ToggleLineNumbers, "Alternar números de línea"),
    plain(CommandId::IncreaseFont, "Aumentar el tamaño de la fuente"),
    plain(CommandId::DecreaseFont, "Reducir el tamaño de la fuente"),
    plain(CommandId::CopyPath, "Copiar ruta del archivo"),
    plain(CommandId::CopyFullPath, "Copiar la ruta del archivo actual desde la raíz del sistema"),
    plain(CommandId::OpenWithDefaultApp, "Abrir en la app por defecto"),
    plain(CommandId::ShowInFolder, "Mostrar en carpeta"),
    keyed(CommandId::EditTitle, "Editar nombre del archivo", "!f2"),
    plain(CommandId::NewNoteHere, "Crear nueva nota en la pestaña actual"),
    keyed(CommandId::NewNoteRight, "Crear nota a la derecha", "shift-n"),
    CommandDescriptor { category: "Recuperación de archivos", ..plain(CommandId::OpenRecovery, "Abrir capturas guardadas") },
    CommandDescriptor { category: "Notas diarias", ..plain(CommandId::OpenToday, "Abrir la nota de hoy") },
    CommandDescriptor { category: "Canvas", ..plain(CommandId::NewCanvas, "Crear nuevo lienzo") },
    CommandDescriptor { category: "Canvas", ..plain(CommandId::JumpToGroup, "Saltar a un grupo") },
    CommandDescriptor { category: "Canvas", ..plain(CommandId::CardToFile, "Convertir a archivo...") },
    CommandDescriptor { category: "Nota aleatoria", ..plain(CommandId::OpenRandom, "Abrir nota al azar") },
    CommandDescriptor { category: "Creador de notas únicas", ..plain(CommandId::NewUnique, "Crear nueva nota única") },
    CommandDescriptor { category: "Creador de notas únicas", ..plain(CommandId::UniqueLink, "Añadir enlace interno único") },
    CommandDescriptor { category: "Espacios de trabajo", ..plain(CommandId::LoadLayout, "Cargar disposición de espacio de trabajo") },
    CommandDescriptor { category: "Espacios de trabajo", ..plain(CommandId::SaveLayout, "Guardar disposición") },
    CommandDescriptor { category: "Espacios de trabajo", ..plain(CommandId::SaveAndLoadLayout, "Guardar y cargar otra disposición") },
    CommandDescriptor { category: "Espacios de trabajo", ..plain(CommandId::ManageLayouts, "Gestionar disposiciones de espacio de trabajo") },
    CommandDescriptor { category: "Vista de notas al pie", ..plain(CommandId::ShowFootnotes, "Mostrar notas al pie") },
    CommandDescriptor { category: "Notas diarias", ..plain(CommandId::StepDaily(false), "Abrir la nota diaria anterior") },
    CommandDescriptor { category: "Notas diarias", ..plain(CommandId::StepDaily(true), "Abrir la siguiente nota diaria") },
    CommandDescriptor { category: "Plantillas", ..plain(CommandId::InsertTemplate, "Insertar plantilla") },
    CommandDescriptor { category: "Plantillas", ..plain(CommandId::InsertDate, "Insertar fecha actual") },
    CommandDescriptor { category: "Plantillas", ..plain(CommandId::InsertTime, "Insertar hora actual") },
    keyed(CommandId::FollowLink(LinkPlace::Here), "Seguir el enlace bajo el cursor", "!alt-enter"),
    keyed(CommandId::FollowLink(LinkPlace::NewTab), "Abrir el enlace bajo el cursor en una nueva pestaña", "enter"),
    keyed(CommandId::FollowLink(LinkPlace::Right), "Abrir el enlace bajo el cursor a la derecha", "alt-enter"),
    plain(CommandId::HeadingMenu, "Alternar cabecera"),
    plain(CommandId::AddAlias, "Añadir alias"),
    plain(CommandId::ClearProperties, "Borrar propiedades"),
    plain(CommandId::CopyUrl, "Copiar URL de Obsidian"),
    plain(CommandId::SwitchVault, "Cambiar bóveda..."),
    plain(CommandId::Reload, "Recargar la app sin guardar"),
    plain(CommandId::SwitchTheme, "Cambiar tema..."),
    CommandDescriptor { shortcut: bound!(CloseWindow, "shift-w"), ..plain(CommandId::CloseWindow, "Cerrar ventana") },
    CommandDescriptor { category: "Explorador de archivos", ..plain(CommandId::ShowExplorer, "Mostrar el explorador de archivos") },
    plain(CommandId::AttachFile, "Insertar archivo adjunto"),
    CommandDescriptor { category: "Marcadores", ..plain(CommandId::BookmarkBlock, "Marcar bloque bajo el cursor...") },
    CommandDescriptor { category: "Vista gráfica", ..plain(CommandId::AnimateGraph, "Muestra una animación histórica del gráfico") },
    plain(CommandId::TextMenu, "Mostrar menú contextual bajo cursor"),
    plain(CommandId::RenameHeading, "Renombrar este encabezado..."),
    CommandDescriptor { category: "Compositor de notas", ..plain(CommandId::ExtractHeading, "Extraer este encabezado...") },
    CommandDescriptor { category: "Compositor de notas", ..plain(CommandId::ExtractSelection, "Extraer la selección actual...") },
    plain(CommandId::FocusEditor, "Fijar el foco en el editor"),
    plain(CommandId::FocusPane(Toward::Left), "Fijar el foco en el grupo de pestañas de la izquierda"),
    plain(CommandId::FocusPane(Toward::Right), "Fijar el foco en el grupo de pestañas de la derecha"),
    plain(CommandId::FocusPane(Toward::Up), "Fijar el foco en el grupo de pestañas de encima"),
    plain(CommandId::FocusPane(Toward::Down), "Fijar el foco en el grupo de pestañas de abajo"),
    plain(CommandId::CloseGroup, "Cerrar este grupo de pestañas"),
    plain(CommandId::CloseOthersInGroup, "Cerrar las otras pestañas del grupo"),
    plain(CommandId::CloseOthers, "Cerrar todas las otras pestañas"),
    plain(CommandId::ToggleDefaultMode, "Alternar modo por defecto para las pestañas nuevas"),
    plain(CommandId::FoldProperties, "Alternar colapso de propiedades en el archivo actual"),
];

#[cfg(test)]
mod command_palette_tests {
    use super::*;

    fn command(id: CommandId) -> CommandDescriptor {
        *ALL_COMMANDS.iter().find(|command| command.id == id).unwrap()
    }

    #[test]
    fn default_keys_are_written_as_the_palette_shows_them() {
        let shown = |id| command(id).effective_hotkeys(&rustdian_core::Settings::default()).iter().map(|keys| format_hotkey(keys)).collect::<Vec<_>>();
        let modifier = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
        assert_eq!(shown(CommandId::SaveActiveNote), [format!("{modifier}+S")]);
        assert!(command(CommandId::SaveActiveNote).action().is_none());
        assert_eq!(shown(CommandId::OpenHelp), ["F1"]);
        assert!(shown(CommandId::OpenSandbox).is_empty());
    }

    #[test]
    fn palette_actions_preserve_all_shell_bindings_and_aliases() {
        let bindings: Vec<_> = command_bindings(&rustdian_core::Settings::default()).collect();
        let expected = [
            (CommandId::NewTab, "t", "NewTab"),
            (CommandId::OpenGraphView, "g", "OpenGraphView"),
            (CommandId::AddProperty, ";", "AddProperty"),
            (CommandId::NavigateBack, "alt-left", "NavigateBack"),
            (CommandId::NavigateForward, "alt-right", "NavigateForward"),
            (CommandId::CloseTab, "w", "CloseTab"),
            (CommandId::ReopenTab, "shift-t", "ReopenTab"),
            (CommandId::CloseWindow, "shift-w", "CloseWindow"),
            (CommandId::NextTab, "tab", "NextTab"),
            (CommandId::PreviousTab, "shift-tab", "PreviousTab"),
            (CommandId::OpenSettings, ",", "OpenSettings"),
            (CommandId::OpenQuickSwitcher, "o", "OpenQuickSwitcher"),
            (CommandId::OpenCommandPalette, "p", "OpenCommandPalette"),
            (CommandId::OpenGlobalSearch, "shift-f", "OpenGlobalSearch"),
            (CommandId::CreateNewNote, "n", "CreateNewNote"),
            (CommandId::ToggleViewMode, "e", "ToggleViewMode"),
        ];
        assert_eq!(bindings.len(), expected.len() * 2);
        for (id, keys, action_name) in expected {
            let action = command(id).action().unwrap();
            assert_eq!(action.name(), format!("rustdian_shell::{action_name}"));
            for modifier in ["ctrl", "cmd"] {
                let key = gpui::Keystroke::parse(&format!("{modifier}-{keys}")).unwrap();
                assert_eq!(bindings.iter().filter(|binding| {
                    binding.action().name() == action.name()
                        && binding.match_keystrokes(std::slice::from_ref(&key)) == Some(false)
                }).count(), 1, "{modifier}-{keys}");
            }
        }
    }
}

pub fn switcher_note_stem(query: &str) -> Option<&str> {
    let trimmed = query.trim();
    let stem = trimmed.get(..trimmed.len().saturating_sub(3))
        .filter(|prefix| trimmed[prefix.len()..].eq_ignore_ascii_case(".md"))
        .unwrap_or(trimmed).trim();
    (!stem.is_empty() && !stem.starts_with('.') && !stem.contains(['/', '\\', '\0', ':']))
        .then_some(stem)
}
