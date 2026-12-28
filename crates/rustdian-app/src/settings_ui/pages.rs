//! What each section of the settings holds (Fase 6 spec). The texts are those of the original.

use rustdian_core::{CanvasDrag, CanvasLabels};

use super::super::daily::{DAY_FORMAT, format_date};
use super::super::unique::UNIQUE_FORMAT;
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(in crate::shell) enum Page {
    About,
    #[default]
    Appearance,
    Interface,
    Editor,
    Files,
    Hotkeys,
    Plugins,
    Canvas,
    Composer,
    Unique,
    Backlinks,
    Preview,
    Daily,
    Palette,
    Templates,
    Switcher,
    Recovery,
}

impl Page {
    pub const OPTIONS: [Self; 7] =
        [Self::About, Self::Appearance, Self::Interface, Self::Editor, Self::Files, Self::Hotkeys, Self::Plugins];
    pub const PLUGINS: [Self; 10] =
        [Self::Canvas, Self::Composer, Self::Unique, Self::Backlinks, Self::Daily, Self::Palette, Self::Templates, Self::Recovery, Self::Switcher, Self::Preview];

    pub fn title(self) -> &'static str {
        match self {
            Self::About => "Acerca de",
            Self::Canvas => "Canvas",
            Self::Appearance => "Apariencia",
            Self::Interface => "Interfaz",
            Self::Editor => "Editor",
            Self::Files => "Archivos y enlaces",
            Self::Hotkeys => "Atajos de teclado",
            Self::Plugins => "Complementos principales",
            Self::Composer => "Compositor de notas",
            Self::Unique => "Creador de notas únicas",
            Self::Backlinks => "Enlaces entrantes",
            Self::Preview => "Vista previa",
            Self::Daily => "Notas diarias",
            Self::Palette => "Paleta de comandos",
            Self::Templates => "Plantillas",
            Self::Switcher => "Selector rápido",
            Self::Recovery => "Recuperación de archivos",
        }
    }

    pub fn icon(self) -> ObsidianIcon {
        match self {
            Self::About => ObsidianIcon::CircleUser,
            Self::Appearance => ObsidianIcon::Palette,
            Self::Interface => ObsidianIcon::Monitor,
            Self::Editor => ObsidianIcon::EditThree,
            Self::Files => ObsidianIcon::FolderCog,
            Self::Hotkeys => ObsidianIcon::Command,
            Self::Plugins => ObsidianIcon::ToyBrick,
            Self::Canvas => ObsidianIcon::LayoutDashboard,
            Self::Composer => ObsidianIcon::Merge,
            Self::Unique => ObsidianIcon::SheetsInBox,
            Self::Backlinks => ObsidianIcon::LinksComingIn,
            Self::Preview => ObsidianIcon::ScanEye,
            Self::Daily => ObsidianIcon::Calendar,
            Self::Palette => ObsidianIcon::Terminal,
            Self::Templates => ObsidianIcon::Files,
            Self::Switcher => ObsidianIcon::FileSearch,
            Self::Recovery => ObsidianIcon::History,
        }
    }

    /// The part of the application that has to be on for the section to be listed.
    pub fn plugin(self) -> Option<&'static str> {
        PLUGINS.iter().find(|plugin| plugin.page == Some(self)).map(|plugin| plugin.id)
    }
}

/// A page inside a section.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Sub {
    Ribbon,
    Excluded,
    InterfaceFont,
    TextFont,
    MonoFont,
}

impl Sub {
    pub fn title(self) -> &'static str {
        match self {
            Self::Ribbon => "Menú de cinta",
            Self::Excluded => "Archivos excluidos",
            Self::InterfaceFont => "Fuente de la interfaz",
            Self::TextFont => "Fuente del texto",
            Self::MonoFont => "Fuente monoespaciada",
        }
    }

    pub fn fonts(self, settings: &mut Settings) -> Option<&mut Vec<String>> {
        match self {
            Self::InterfaceFont => Some(&mut settings.interface_fonts),
            Self::TextFont => Some(&mut settings.text_fonts),
            Self::MonoFont => Some(&mut settings.mono_fonts),
            _ => None,
        }
    }
}

/// Everything that is written by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::shell) enum Field {
    Search,
    Hotkeys,
    Plugins,
    Preview,
    Font,
    Exclusion,
    VaultName,
    VaultRename,
    StartFile,
    NoteFolder,
    AttachmentFolder,
    AttachmentSubfolder,
    CanvasFolder,
    DailyFormat,
    DailyFolder,
    DailyTemplate,
    TemplateFolder,
    TemplateDate,
    TemplateTime,
    MergeTemplate,
    SnapshotMinutes,
    SnapshotDays,
    UniqueFolder,
    UniqueTemplate,
    UniqueFormat,
}

/// What is offered while writing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::shell) enum Offer {
    Nothing,
    Folders,
    Files,
}

impl Field {
    pub fn offer(self) -> Offer {
        match self {
            Self::Exclusion | Self::NoteFolder | Self::CanvasFolder | Self::AttachmentFolder | Self::DailyFolder | Self::TemplateFolder | Self::UniqueFolder => Offer::Folders,
            Self::StartFile | Self::DailyTemplate | Self::MergeTemplate | Self::UniqueTemplate => Offer::Files,
            _ => Offer::Nothing,
        }
    }

    /// The file of the vault and the key where Obsidian keeps it.
    pub fn stored(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::DailyFormat => ("daily-notes", "format"),
            Self::DailyFolder => ("daily-notes", "folder"),
            Self::DailyTemplate => ("daily-notes", "template"),
            Self::TemplateFolder => ("templates", "folder"),
            Self::TemplateDate => ("templates", "dateFormat"),
            Self::TemplateTime => ("templates", "timeFormat"),
            Self::MergeTemplate => ("note-composer", "template"),
            Self::SnapshotMinutes => ("file-recovery", "intervalMinutes"),
            Self::SnapshotDays => ("file-recovery", "keepDays"),
            Self::UniqueFolder => ("zk-prefixer", "folder"),
            Self::UniqueTemplate => ("zk-prefixer", "template"),
            Self::UniqueFormat => ("zk-prefixer", "format"),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Slider {
    Font,
    Tab,
    /// From how far the text of the cards is drawn.
    Far,
}

impl Slider {
    pub fn range(self) -> (i16, i16) {
        let wide = |(least, most): (u8, u8)| (least.into(), most.into());
        match self {
            Self::Font => wide(Settings::FONT_RANGE),
            Self::Tab => wide(Settings::TAB_RANGE),
            Self::Far => Settings::FAR_RANGE,
        }
    }

    pub fn value(self, settings: &Settings) -> i16 {
        match self {
            Self::Font => settings.font_size.into(),
            Self::Tab => settings.tab_size.into(),
            Self::Far => settings.canvas.far,
        }
    }

    pub fn set(self, settings: &mut Settings, value: i16) {
        let small = |value: i16| u8::try_from(value).unwrap_or_default();
        match self {
            Self::Font => settings.font_size = small(value),
            Self::Tab => settings.tab_size = small(value),
            Self::Far => settings.canvas.far = value,
        }
    }

    pub fn shown(self, value: i16) -> String {
        match self {
            Self::Far => format!("{:.0}%", 1.2_f64.powf(f64::from(value) / 100.) * 100.),
            _ => value.to_string(),
        }
    }
}

type Act = fn(&mut AppShell, &mut Context<AppShell>);

pub(super) enum Control {
    None,
    Switch(bool, fn(&mut Settings) -> &mut bool),
    Select(Vec<SharedString>, usize, fn(&mut AppShell, usize, &mut Context<AppShell>)),
    Slider(Slider),
    Text(Field, &'static str),
    /// A file, chosen from a list that opens under the button.
    File(Field),
    Button(&'static str, ButtonKind, Act),
    Accent,
    Open(Sub),
}

pub(super) struct Line {
    pub text: SharedString,
    /// Ends with a link to the reference of date formats.
    pub reference: bool,
    /// Ends with this, highlighted.
    pub sample: Option<String>,
}

pub(super) struct Row {
    pub name: &'static str,
    pub lines: Vec<Line>,
    pub control: Control,
}

impl Row {
    fn new(name: &'static str, description: impl Into<SharedString>, control: Control) -> Self {
        let text: SharedString = description.into();
        let lines = if text.is_empty() { Vec::new() } else { vec![Line { text, reference: false, sample: None }] };
        Self { name, lines, control }
    }

    /// The two lines under a date format, or a time one.
    fn format(mut self, format: &str) -> Self {
        self.lines.push(Line { text: "Para más opciones, vea: ".into(), reference: true, sample: None });
        let sample = Some(format_date(chrono::Local::now(), format));
        self.lines.push(Line { text: "Así es como se verá: ".into(), reference: false, sample });
        self
    }

    pub fn description(&self) -> String {
        self.lines.iter().map(|line| line.text.as_ref()).collect::<Vec<_>>().join(" ")
    }
}

pub(super) struct Group {
    pub title: &'static str,
    pub rows: Vec<Row>,
}

pub(super) struct Plugin {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub page: Option<Page>,
    /// It has commands, so its keys can be looked up.
    pub commands: bool,
}

const fn plugin(id: &'static str, name: &'static str, description: &'static str, page: Option<Page>, commands: bool) -> Plugin {
    Plugin { id, name, description, page, commands }
}

pub(super) const PLUGINS: [Plugin; 23] = [
    plugin("global-search", "Buscar", "Buscar palabras clave en todas las notas.", None, true),
    plugin("canvas", "Canvas", "Ordena y conecta notas en un lienzo infinito.", Some(Page::Canvas), true),
    plugin("slash-command", "Comandos de barra diagonal", "Habilita la opción para permitir comandos de barra diagonal en el editor tipeando una barra diagonal hacia adelante.", None, false),
    plugin("note-composer", "Compositor de notas", "Combina, dividide y refactoriza notas.", Some(Page::Composer), true),
    plugin("word-count", "Conteo de palabras", "Muestra el número de palabras en la barra de estado.", None, false),
    plugin("zk-prefixer", "Creador de notas únicas", "Crea notas con prefijo de marca de tiempo único para flujos de trabajo como Zettelkasten o slip box.", Some(Page::Unique), true),
    plugin("backlink", "Enlaces entrantes", "Muestre el número de enlaces entrantes en la barra de estatus.", Some(Page::Backlinks), true),
    plugin("outgoing-link", "Enlaces salientes", "Mostrar enlaces salientes y detectar menciones no enlazadas de otras notas en la nota actual.", None, true),
    plugin("workspaces", "Espacios de trabajo", "Guardar y cargar una disposición de espacio de trabajo.", None, true),
    plugin("outline", "Esquema", "Muestra el esquema del archivo actual o el panel enlazado.", None, true),
    plugin("file-explorer", "Explorador de archivos", "Vea todos los archivos en su bóveda.", None, true),
    plugin("bookmarks", "Marcadores", "Marcar archivos y búsquedas usadas frecuentemente.", None, true),
    plugin("random-note", "Nota aleatoria", "Abre una nota al azar. Útil para repasar y descubrir.", None, true),
    plugin("daily-notes", "Notas diarias", "Abrir la nota de hoy o crear una si no hay una presente.", Some(Page::Daily), true),
    plugin("command-palette", "Paleta de comandos", "Escriba un comando para invocarlo. No es necesario usar la interfaz de usuario para recordar un atajo.", Some(Page::Palette), true),
    plugin("tag-pane", "Panel de Etiquetas", "Muestra sus etiquetas junto con el número de ocurrencias.", None, true),
    plugin("templates", "Plantillas", "Insertar contenido de plantillas desde una carpeta de archivo de plantillas.", Some(Page::Templates), true),
    plugin("file-recovery", "Recuperación de archivos", "Le permite recuperar capturas recientes para enmendar pérdidas accidentales de información. Las capturas solo incluyen los archivos Markdown.", Some(Page::Recovery), true),
    plugin("switcher", "Selector rápido", "Abra cualquier archivo sin dejar su teclado. Ctrl/Cmd+O para activar.", Some(Page::Switcher), true),
    plugin("footnotes", "Vista de notas al pie", "Mostrar una lista de notas al pie en la nota actual.", None, true),
    plugin("properties", "Vista de propiedades", "Muestra los metadatos de tus archivos", None, true),
    plugin("page-preview", "Vista previa", "Mostrar la vista previa de una nota al colocar el cursor sobre un link interno. Ctrl/Cmd + cursor en modo edición.", Some(Page::Preview), false),
    plugin("graph", "Vista gráfica", "Vea un resumen gráfico de cuales notas están enlazadas con cuales.", None, true),
];

const DAY_FORMATS: [&str; 4] = ["YYYY-MM-DD", "YYYY.MM.DD", "YYYY/MM/DD", "YYYY/MM/YYYY-MM-DD"];
const FOLDER_EXAMPLE: &str = "Ejemplo: carpeta1/carpeta2";
const FOLDERS: [&str; 3] = ["Carpeta de la bóveda", "Misma carpeta donde está el archivo", "En la carpeta especificada abajo"];

fn choose(options: &[&'static str], selected: usize, set: fn(&mut AppShell, usize, &mut Context<AppShell>)) -> Control {
    Control::Select(options.iter().map(|option| SharedString::from(*option)).collect(), selected, set)
}

impl AppShell {
    pub(super) fn settings_groups(&self, page: Page) -> Vec<Group> {
        let value = &self.config.settings;
        let group = |title, rows| Group { title, rows };
        let row = Row::new;
        match page {
            Page::About => vec![group("", vec![
                row(concat!("Versión ", env!("CARGO_PKG_VERSION")), "", Control::None),
                row("Obtener ayuda", "Obtenga ayuda para usar rustdian.", Control::Button("Abrir", ButtonKind::Normal, |shell, cx| {
                    shell.execute_command(CommandId::OpenHelp, cx);
                    cx.activate(true);
                })),
            ])],
            Page::Appearance => vec![
                group("", vec![
                    row("Tema base", "Esquema de colores por defecto de rustdian.", choose(
                        &["Oscuro", "Claro", "Adaptar al sistema"],
                        value.color_scheme as usize,
                        |shell, at, cx| shell.change_settings(cx, |settings| {
                            settings.color_scheme = [ColorScheme::Dark, ColorScheme::Light, ColorScheme::System][at];
                        }),
                    )),
                    row("Color acentuado", "Color acentuado en toda la aplicación.", Control::Accent),
                ]),
                group("Fuente", vec![
                    row("Fuente de la interfaz", "Configurar la fuente de la interfaz en todo rustdian.", Control::Open(Sub::InterfaceFont)),
                    row("Fuente del texto", "Configurar la fuente para las vistas de edición y lectura.", Control::Open(Sub::TextFont)),
                    row("Fuente monoespaciada", "Configurar la fuente para lugares como bloques de código e información preliminar.", Control::Open(Sub::MonoFont)),
                    row("Tamaño de fuente", "Tamaño de fuente en píxeles que afecta al editor y la vista previa.", Control::Slider(Slider::Font)),
                    row("Ajuste rápido del tamaño de fuente", "Ajuste el tamaño de la fuente usando Ctrl + Rueda del ratón, o usando el gesto de pellizcar y acercar del trackpad.",
                        Control::Switch(value.wheel_font_size, |settings| &mut settings.wheel_font_size)),
                ]),
            ],
            Page::Interface => vec![
                group("", vec![
                    row("Mostrar la barra de título de pestaña", "Mostrar el encabezado en la parte superior de todas las pestañas.",
                        Control::Switch(value.show_tab_header, |settings| &mut settings.show_tab_header)),
                    row("Mostrar menú de cinta", "Muestra una barra de herramientas vertical en el costado de la ventaja.",
                        Control::Switch(value.show_ribbon, |settings| &mut settings.show_ribbon)),
                    row("Menú de cinta", "Escoja los comandos que aparecen en el menú de cinta en la barra de navegación.", Control::Open(Sub::Ribbon)),
                ]),
                group("Avanzado", vec![
                    row("Abrir ajustes en una ventana nueva", "Abre los ajustes en su propia ventana en lugar de integrarlos en la aplicación.",
                        Control::Switch(value.settings_window, |settings| &mut settings.settings_window)),
                ]),
            ],
            Page::Editor => vec![
                group("", vec![
                    row("Vista por defecto para nuevas pestañas", "La vista por defecto en que se abre una nueva pestaña de Markdown.", choose(
                        &["Vista de edición", "Vista de lectura"],
                        value.open_in_reading.into(),
                        |shell, at, cx| shell.change_settings(cx, |settings| settings.open_in_reading = at == 1),
                    )),
                    row("Modo de edición predeterminado", "Seleccione el modo de edición predeterminado al abrir un nuevo panel.", choose(
                        &["Modo vista previa", "Modo fuente"],
                        value.open_in_source.into(),
                        |shell, at, cx| shell.change_settings(cx, |settings| settings.open_in_source = at == 1),
                    )),
                    row("Estado del editor", "Mostrar el estado del editor en la barra de estado y un botón para cambiar el modo del editor.",
                        Control::Switch(value.show_editor_status, |settings| &mut settings.show_editor_status)),
                ]),
                group("Pantalla", vec![
                    row("Título en línea", "Mostrar el nombre de archivo como un título editable en línea con el contenido del archivo.",
                        Control::Switch(value.inline_title, |settings| &mut settings.inline_title)),
                    row("Longitud de línea legible", "Limita la longitud de línea máxima. Muestra menos contenido en pantalla, pero los párrafos largos son más legibles.",
                        Control::Switch(value.readable_line_length, |settings| &mut settings.readable_line_length)),
                    row("Saltos de línea estrictos", "En modo previsualización, ignora los saltos de una sola línea según las especificaciones de Markdown. Desactívelo para que los saltos de una sola línea se muestren en previsualización.",
                        Control::Switch(value.strict_line_breaks, |settings| &mut settings.strict_line_breaks)),
                    row("Propiedades en el documento", "Elija cómo se muestran las propiedades en el editor. Seleccione \"Fuente\" para mostrar las propiedades en formato YAML.", choose(
                        &["Visibles", "Ocultas", "Fuente"],
                        value.properties as usize,
                        |shell, at, cx| shell.set_properties_mode([PropertiesMode::Visible, PropertiesMode::Hidden, PropertiesMode::Source][at], cx),
                    )),
                    row("Colapsar encabezado", "Permite colapsar el contenido bajo un encabezado.",
                        Control::Switch(value.fold_headings, |settings| &mut settings.fold_headings)),
                    row("Colapsar texto sangrado", "Permite colapsar una porción con el mismo indentado, por ejemplo, listas.",
                        Control::Switch(value.fold_lists, |settings| &mut settings.fold_lists)),
                    row("Números de línea", "Muestra los números de línea.", Control::Switch(value.line_numbers, |settings| &mut settings.line_numbers)),
                    row("Guías de sangría", "Muestra líneas de relación verticales entre viñetas que sirven como asistencia visual.",
                        Control::Switch(value.indent_guides, |settings| &mut settings.indent_guides)),
                ]),
                group("Comportamiento", vec![
                    row("Emparejamiento automático de corchetes", "Empareja automáticamente los corchetes y las comillas.",
                        Control::Switch(value.pair_brackets, |settings| &mut settings.pair_brackets)),
                    row("Emparejamiento automático de sintaxis Markdown", "Empareja automáticamente los símbolos para negrita y cursiva.",
                        Control::Switch(value.pair_markdown, |settings| &mut settings.pair_markdown)),
                    row("Listas con sangrado inteligente", "La aplicación gestiona la sangría y las viñetas.",
                        Control::Switch(value.smart_lists, |settings| &mut settings.smart_lists)),
                    row("Usar tabulación", "Active esta opción para usar tabulaciones como sangrado al presionar la tecla \"Tab\" o desactívela para usar espacios.",
                        Control::Switch(value.use_tabs, |settings| &mut settings.use_tabs)),
                    row("Tamaño de la tabulación", "Número de espacios a los que equivale una tabulación.", Control::Slider(Slider::Tab)),
                ]),
            ],
            Page::Files => self.file_groups(),
            Page::Composer => vec![group("", vec![
                row("Texto después de la extracción", "Qué mostrar en lugar del texto seleccionado después de extraerlo.", choose(
                    &["Enlazar al nuevo archivo", "Incrustar nuevo archivo", "Ninguno"],
                    value.extract_leaves as usize,
                    |shell, at, cx| shell.change_settings(cx, |settings| {
                        settings.extract_leaves = [ExtractLeaves::Link, ExtractLeaves::Embed, ExtractLeaves::Nothing][at];
                    }),
                )),
                row("Ubicación de la plantilla", "La plantilla a usar al mezclar o extraer. Variables disponibles : {{content}}, {{fromTitle}}, {{newTitle}}, {{date:FORMAT}}, e.g. {{date:YYYY-MM-DD}}.",
                    Control::File(Field::MergeTemplate)),
                row("Confirma la combinación de notas", "Preguntar antes de combinar dos archivos.",
                    Control::Switch(value.confirm_merge, |settings| &mut settings.confirm_merge)),
            ])],
            Page::Recovery => vec![group("", vec![
                row("Intervalo de captura", "Intervalo mínimo en minutos entre dos capturas.", Control::Text(Field::SnapshotMinutes, "")),
                row("Longitud del historial", "Cantidad de días durante los que se guardan las capturas.", Control::Text(Field::SnapshotDays, "")),
                row("Capturas", "Ver y recuperar capturas guardadas.", Control::Button("Ver", ButtonKind::Normal, |shell, cx| shell.open_recovery(true, cx))),
                row("Limpiar historial", "Limpiar todas las capturas.",
                    Control::Button("Limpiar", ButtonKind::SoftDanger, |shell, cx| shell.ask(crate::shell::dialogs::Question::ClearSnapshots, cx))),
            ])],
            Page::Unique => {
                let format = Some(self.setting_text(Field::UniqueFormat)).filter(|text| !text.is_empty()).unwrap_or(UNIQUE_FORMAT.into());
                vec![group("", vec![
                    row("Ubicación de archivo nuevo", "La ruta de la carpeta para crear la nota única nueva.", Control::Text(Field::UniqueFolder, FOLDER_EXAMPLE)),
                    row("Ubicación de plantilla", "La ruta al archivo que se usará como plantilla.", Control::File(Field::UniqueTemplate)),
                    row("Formato de prefijo único", "", Control::Text(Field::UniqueFormat, UNIQUE_FORMAT)).format(&format),
                ])]
            }
            Page::Canvas => {
                let canvas = &value.canvas;
                let mut rows = vec![row("Ubicación por defecto para nuevos archivos de canvas", "", choose(&FOLDERS, canvas.location as usize, |shell, at, cx| shell.change_settings(cx, |settings| {
                    settings.canvas.location = [NewNoteLocation::Vault, NewNoteLocation::CurrentFolder, NewNoteLocation::ChosenFolder][at];
                })))];
                if canvas.location == NewNoteLocation::ChosenFolder {
                    rows.push(row("Carpeta para crear nuevos archivos de canvas", "Los nuevos archivos de canvas aparecerán dentro de esta carpeta.", Control::Text(Field::CanvasFolder, FOLDER_EXAMPLE)));
                }
                rows.extend([
                    row("Comportamiento por defecto de la rueda del mouse", "", choose(&["Panear", "Ampliar"], usize::from(canvas.wheel_zooms), |shell, at, cx| {
                        shell.change_settings(cx, |settings| settings.canvas.wheel_zooms = at == 1);
                    })),
                    row("Comportamiento por defecto de la tecla Ctrl + Drag", "", choose(
                        &["Mostrar menú", "Agregar tarjeta", "Agregar nota desde la bóveda", "Agregar medio desde la bóveda", "Agregar página web", "Crear grupo"],
                        canvas.drag as usize,
                        |shell, at, cx| shell.change_settings(cx, |settings| {
                            settings.canvas.drag = [CanvasDrag::Menu, CanvasDrag::Card, CanvasDrag::Note, CanvasDrag::Media, CanvasDrag::Web, CanvasDrag::Group][at];
                        }),
                    )),
                    row("Mostrar etiqueta de tarjeta", "", choose(&["Siempre", "Al ponerse encima", "Nunca"], canvas.labels as usize, |shell, at, cx| {
                        shell.change_settings(cx, |settings| settings.canvas.labels = [CanvasLabels::Always, CanvasLabels::Hover, CanvasLabels::Never][at]);
                    })),
                    row("Ajustar a la cuadrícula", "Ajustar tarjetas a la cuadrícula del fondo al mover y redimensionar.",
                        Control::Switch(canvas.snap_to_grid, |settings| &mut settings.canvas.snap_to_grid)),
                    row("Ajustar a objetos", "Ajustar tarjetas a los objetos cercanos al mover y redimensionar.",
                        Control::Switch(canvas.snap_to_objects, |settings| &mut settings.canvas.snap_to_objects)),
                    row("Umbral de zoom para ocultar el contenido de una tarjeta", "Los valores más bajos incrementarán el rendimiento, pero ocultarán el contenido de una tarjeta al alejarse.",
                        Control::Slider(Slider::Far)),
                ]);
                vec![group("", rows)]
            }
            Page::Backlinks => vec![group("", vec![
                row("Enlaces entrantes en el documento", "Mostrar enlaces entrantes en el documento por defecto al abrir nuevos paneles.",
                    Control::Switch(value.backlinks_in_note, |settings| &mut settings.backlinks_in_note)),
            ])],
            Page::Preview => {
                let keys = &value.preview_keys;
                let row = |name, on, set: fn(&mut Settings) -> &mut bool| row(name, "", Control::Switch(on, set));
                vec![group("Requerir Ctrl para desencadenar la vista previa de página al ponerse encima", vec![
                    row("Búsqueda, Enlaces Entrantes y Enlaces Salientes", keys.search, |settings| &mut settings.preview_keys.search),
                    row("Vista previa", keys.reading, |settings| &mut settings.preview_keys.reading),
                    row("Editor", keys.editor, |settings| &mut settings.preview_keys.editor),
                    row("Encabezado de pestaña", keys.tabs, |settings| &mut settings.preview_keys.tabs),
                    row("Explorador de archivos", keys.explorer, |settings| &mut settings.preview_keys.explorer),
                    row("Vista de propiedades", keys.properties, |settings| &mut settings.preview_keys.properties),
                    row("Marcadores", keys.bookmarks, |settings| &mut settings.preview_keys.bookmarks),
                    row("Esquema", keys.outline, |settings| &mut settings.preview_keys.outline),
                    row("Vista gráfica", keys.graph, |settings| &mut settings.preview_keys.graph),
                ])]
            }
            Page::Daily => {
                let format = self.setting_text(Field::DailyFormat);
                let format = if format.is_empty() { DAY_FORMAT.to_owned() } else { format };
                let now = chrono::Local::now();
                let options = DAY_FORMATS.iter().map(|format| format_date(now, format).into()).chain(["Personalizado".into()]);
                let selected = DAY_FORMATS.iter().position(|known| *known == format).unwrap_or(DAY_FORMATS.len());
                vec![group("", vec![
                    row("Formato de fecha", "Elige cómo se nombran las notas diarias en tu bóveda.", Control::Select(options.collect(), selected, |shell, at, cx| {
                        if let Some(format) = DAY_FORMATS.get(at) {
                            shell.write_setting(Field::DailyFormat, format, cx);
                        }
                    })),
                    row("Formato personalizado", "", Control::Text(Field::DailyFormat, DAY_FORMAT)).format(&format),
                    row("Ubicación del nuevo archivo", "La carpeta para crear una nota diaria nueva.", Control::Text(Field::DailyFolder, FOLDER_EXAMPLE)),
                    row("Ubicación de la plantilla", "La ruta al archivo para usar como plantilla.", Control::File(Field::DailyTemplate)),
                ])]
            }
            Page::Templates => {
                let format = |field, default: &str| Some(self.setting_text(field)).filter(|text| !text.is_empty()).unwrap_or(default.into());
                let again = |mut row: Row, text: &'static str| {
                    row.lines.push(Line { text: text.into(), reference: false, sample: None });
                    row
                };
                vec![group("", vec![
                    row("Ubicación de la carpeta de plantillas", "Los archivos en esta carpeta estarán disponibles como plantillas.", Control::Text(Field::TemplateFolder, FOLDER_EXAMPLE)),
                    again(row("Formato de fecha", "{{date}} en la plantilla será reemplazado con este valor.", Control::Text(Field::TemplateDate, DAY_FORMAT)),
                        "También puede usar {{date:YYYY-MM-DD}} para sobreescribir el formato una vez.")
                        .format(&format(Field::TemplateDate, DAY_FORMAT)),
                    again(row("Formato de tiempo", "{{time}} en la plantilla será reemplazado con este valor.", Control::Text(Field::TemplateTime, "HH:mm")),
                        "También puede usar {{time:HH:mm}} para sobreescribir el formato una vez.")
                        .format(&format(Field::TemplateTime, "HH:mm")),
                ])]
            }
            Page::Switcher => vec![group("", {
                let mut rows = vec![
                row("Mostrar solo archivos existentes", "Decida si mostrar o no los enlaces a archivos que no han sido creados aún.",
                    Control::Switch(value.switcher_existing_only, |settings| &mut settings.switcher_existing_only)),
                row("Mostrar adjuntos", "Mostrar archivos adjuntos como imágenes, videos y PDFs.",
                    Control::Switch(value.switcher_attachments, |settings| &mut settings.switcher_attachments)),
                ];
                // There are none in the vault otherwise.
                if value.show_all_types {
                    rows.push(row("Mostrar todos los tipos", "Mostrar todos los archivos incluyendo aquellos que rustdian no puede abrir. Estos serán abiertos con la app por defecto.",
                        Control::Switch(value.switcher_all_types, |settings| &mut settings.switcher_all_types)));
                }
                rows
            })],
            // These draw their own lists.
            Page::Hotkeys | Page::Plugins | Page::Palette => Vec::new(),
        }
    }

    fn file_groups(&self) -> Vec<Group> {
        let value = &self.config.settings;
        let row = Row::new;
        let mut files = vec![row("Archivo predeterminado al abrir", "Elija qué archivo se abrirá cuando la aplicación se inicie.", choose(
            &["Último abierto", "Nueva nota", "Archivo específico", "Nota diaria"],
            value.start_note as usize,
            |shell, at, cx| shell.change_settings(cx, |settings| {
                settings.start_note = [StartNote::Last, StartNote::New, StartNote::Chosen, StartNote::Daily][at];
            }),
        ))];
        if value.start_note == StartNote::Chosen {
            files.push(row("Archivo a abrir", "Seleccione un archivo específico para abrir de forma predeterminada.", Control::File(Field::StartFile)));
        }
        files.push(row("Siempre fijar el foco en las pestañas nuevas", "Al abrir un enlace en una nueva pestaña, cambiar a esta inmediatamente.",
            Control::Switch(value.focus_new_tabs, |settings| &mut settings.focus_new_tabs)));
        files.push(row("Ubicación por defecto para nuevas notas", "Dónde se ubican los archivos nuevos.", choose(
            &FOLDERS,
            value.new_note_location as usize,
            |shell, at, cx| shell.change_settings(cx, |settings| {
                settings.new_note_location = [NewNoteLocation::Vault, NewNoteLocation::CurrentFolder, NewNoteLocation::ChosenFolder][at];
            }),
        )));
        if value.new_note_location == NewNoteLocation::ChosenFolder {
            files.push(row("Carpeta por defecto para las notas nuevas", "Las notas nuevas aparecerán en esta carpeta.", Control::Text(Field::NoteFolder, FOLDER_EXAMPLE)));
        }
        files.push(row("Ubicación predeterminada para los archivos adjuntos nuevos", "Dónde se ubican los archivos adjuntos recién agregados.", choose(
            &[FOLDERS[0], FOLDERS[1], "En la subcarpeta de la carpeta actual", FOLDERS[2]],
            value.attachment_location as usize,
            |shell, at, cx| shell.change_settings(cx, |settings| {
                settings.attachment_location =
                    [AttachmentLocation::Vault, AttachmentLocation::CurrentFolder, AttachmentLocation::Subfolder, AttachmentLocation::ChosenFolder][at];
            }),
        )));
        match value.attachment_location {
            AttachmentLocation::ChosenFolder => files.push(row("Ubicación de la carpeta de adjuntos",
                "Los adjuntos nuevos se agregarán aquí. Incluye imágenes importadas (arrastrar y soltar o pegar) y grabaciones de audio.",
                Control::Text(Field::AttachmentFolder, "Adjuntos"))),
            AttachmentLocation::Subfolder => files.push(row("Nombre de la subcarpeta",
                "Si su archivo está en \"bóveda/carpeta\", y su nombre de la subcarpeta establecida en \"adjuntos\", los archivos adjuntos se guardarán en \"bóveda/carpeta/adjuntos\".",
                Control::Text(Field::AttachmentSubfolder, "Adjuntos"))),
            _ => {}
        }
        vec![
            Group { title: "", rows: files },
            Group { title: "Enlaces", rows: vec![
                row("Nuevo formato de enlace", "Tipo de enlace que se debe insertar cuando se generan los enlaces internos automáticamente.", choose(
                    &["Usar la ruta más corta cuando sea posible", "Ruta relativa al archivo", "Ruta absoluta en la bóveda"],
                    value.link_path_format as usize,
                    |shell, at, cx| shell.change_settings(cx, |settings| {
                        settings.link_path_format = [LinkPathFormat::Shortest, LinkPathFormat::Relative, LinkPathFormat::Absolute][at];
                    }),
                )),
                row("Actualizar los enlaces internos automáticamente", "Desactívelo si desea que se le pregunte si actualizar los enlaces luego de renombrar un archivo.",
                    Control::Switch(value.always_update_links, |settings| &mut settings.always_update_links)),
                row("Usar [[Wikilinks]]", "Active esta opción si desea generar Wikilinks automáticamente para [[enlaces]] e ![[imágenes]]. Desactívela para generar enlaces de Markdown en su lugar.",
                    Control::Switch(value.use_wikilinks, |settings| &mut settings.use_wikilinks)),
                row("Mostrar todos los tipos de archivo", "Muestra archivos con cualquier extensión, incluso si rustdian no puede abrirlos de forma nativa, para que pueda vincularlos y verlos en el Explorador de Archivos y el Selector Rápido.",
                    Control::Switch(value.show_all_types, |settings| &mut settings.show_all_types)),
            ] },
            Group { title: "Papelera", rows: vec![
                row("Confirmar antes de eliminar archivos", "Evita eliminar archivos accidentalmente.",
                    Control::Switch(value.confirm_delete, |settings| &mut settings.confirm_delete)),
                row("Eliminar adjuntos al eliminar archivos", "Eliminar automáticamente los adjuntos enlazados al archivo eliminado si no se usan en otro lugar.", choose(
                    &["Preguntar cada vez", "Siempre", "Nunca"],
                    value.orphan_attachments as usize,
                    |shell, at, cx| shell.change_settings(cx, |settings| {
                        settings.orphan_attachments = [OrphanAttachments::Ask, OrphanAttachments::Delete, OrphanAttachments::Keep][at];
                    }),
                )),
                row("Archivos eliminados", "Qué hacer con los archivos eliminados.", choose(
                    &["Mover a la papelera de reciclaje", "Mover a la papelera de rustdian (carpeta .trash)", "Eliminar permanentemente"],
                    value.trash as usize,
                    |shell, at, cx| shell.change_settings(cx, |settings| {
                        settings.trash = [TrashKind::System, TrashKind::Vault, TrashKind::Permanent][at];
                    }),
                )),
            ] },
            Group { title: "Avanzado", rows: vec![
                row("Archivos excluidos", "Los archivos excluidos se ocultarán o se harán menos visibles en diferentes lugares como el Selector Rápido, la función de Sugerencia de Enlaces y la Vista Gráfica.",
                    Control::Open(Sub::Excluded)),
                row("Reconstruir caché de la bóveda", "Reconstruir el caché podría tomar segundos o minutos dependiendo del tamaño de su bóveda.",
                    Control::Button("Reconstruir", ButtonKind::Normal, |shell, cx| {
                        shell.refresh_explorer_tree(cx);
                        shell.notice("Se reconstruyó el caché de la bóveda.", cx);
                    })),
            ] },
        ]
    }

    /// What a field holds: the query being written, a setting, or a key of the vault.
    pub(in crate::shell) fn setting_text(&self, field: Field) -> String {
        let settings = &self.config.settings;
        if let Some((plugin, key)) = field.stored() {
            let default = match field {
                Field::DailyFormat => DAY_FORMAT,
                Field::SnapshotMinutes => "5",
                Field::SnapshotDays => "7",
                _ => "",
            };
            return self.plugin_text(plugin, key).unwrap_or_else(|| default.to_owned());
        }
        match field {
            Field::StartFile => settings.start_path.display().to_string(),
            Field::NoteFolder => settings.new_note_folder.display().to_string(),
            Field::CanvasFolder => settings.canvas.folder.display().to_string(),
            Field::AttachmentFolder => settings.attachment_folder.display().to_string(),
            Field::AttachmentSubfolder => settings.attachment_subfolder.display().to_string(),
            _ => self.settings_ui.texts.get(&field).cloned().unwrap_or_default(),
        }
    }

    pub(in crate::shell) fn write_setting(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        if let Some((plugin, key)) = field.stored() {
            let least = match field {
                Field::SnapshotMinutes => Some(0),
                Field::SnapshotDays => Some(1),
                _ => None,
            };
            let value = match least {
                Some(least) => match text.parse::<f64>().ok().filter(|number| number.is_finite() && *number >= f64::from(least)) {
                    Some(number) if number.fract() == 0. => (number as i64).into(),
                    Some(number) => number.into(),
                    None => least.into(),
                },
                None => text.into(),
            };
            if let Err(error) = self.write_plugin_text(plugin, key, value) {
                self.notice(format!("No se pudo guardar la configuración: {error}"), cx);
            }
            cx.notify();
            return;
        }
        let path = PathBuf::from(text.trim().trim_matches('/'));
        match field {
            Field::StartFile => self.change_settings(cx, |settings| settings.start_path = path),
            Field::NoteFolder => self.change_settings(cx, |settings| settings.new_note_folder = path),
            Field::CanvasFolder => self.change_settings(cx, |settings| settings.canvas.folder = path),
            Field::AttachmentFolder => self.change_settings(cx, |settings| settings.attachment_folder = path),
            Field::AttachmentSubfolder => self.change_settings(cx, |settings| settings.attachment_subfolder = path),
            _ => {
                self.settings_ui.texts.insert(field, text.to_owned());
            }
        }
        cx.notify();
    }
}
