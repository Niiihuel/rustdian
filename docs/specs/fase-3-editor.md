# Fase 3: Integración del Editor Core (Arquitectura Zed) y Vista Markdown — Especificación Técnica

> **Evidencia `rea`**: Extraída de `/usr/lib/obsidian/obsidian.asar` (Obsidian `1.15.1`, SHA-256 `42bf7f34782752f159d63c17ac6bac4ad01dd55709578f9879f76f8295abb2eb`): `app.css` y `app.js` (`MarkdownView`, `EditableFileView`, `ItemView`).
> **Arquitectura del editor**: Sigue la **Ruta C1** documentada en [zed-editor-evaluation.md](../architecture/zed-editor-evaluation.md): motor de texto propio inspirado en Zed dentro de `crates/rustdian-editor` (`ropey::Rope` + Tree-sitter + renderizado GPUI con `StyledText` / `TextRun` y `Element` nativo), manteniendo compilación rápida multiplataforma sobre `gpui = "=0.2.2"`.

---

## 1. Layout del Área de Edición (`.view-header`, `.markdown-source-view`, `.markdown-preview-view`)

### 1.1 Encabezado de vista (`.view-header`)
| Selector / Variable | Valor exacto (`app.css` / `app.js`) | Comportamiento funcional |
|---|---|---|
| `.view-header` | `height: 40px` (`--header-height`), `padding: 0 12px`, `gap: 8px`, `bg: var(--background-primary)`, `border-bottom: 1px solid transparent` | Barra superior de cada panel de pestañas |
| `.view-header-nav-buttons` | `display: flex; align-items: center; --icon-size: 16px` (`lucide-arrow-left`, `lucide-arrow-right`) | Historial **por pestaña** (`back_history` / `forward_history`). Se deshabilita visualmente (`--text-faint`) si la pila está vacía |
| `.view-header-title-container` | `flex: 1 1 auto; gap: 4px; font-size: 13px (--font-ui-small); font-weight: 400; min-width: 0` | Agrupa breadcrumbs de carpetas + título editable |
| `.view-header-title-parent` | `color: var(--text-muted); display: flex; overflow: hidden` | Oculto si el archivo está en la raíz del vault |
| `.view-header-breadcrumb` | `padding: 2px 4px; border-radius: 4px` (`--radius-s`); hover: `bg(--background-modifier-hover)`, `color(--text-normal)` | Al hacer clic, abre la sidebar izquierda (si está cerrada), expande y selecciona la carpeta en el File Explorer |
| `.view-header-breadcrumb-separator` | Texto `/` con `padding: 2px 1px; color: var(--text-faint)` | Separador entre segmentos de ruta relativa |
| `.view-header-title` | Editable inline (`contenteditable` en Obsidian) | Clic activa edición inline del nombre del archivo; `Enter` renombra el `.md` en disco y actualiza pestañas/árbol; `Escape` cancela; `Tab` devuelve el foco al cuerpo del editor |
| `.view-actions` (`modeButtonEl`) | `lucide-book-open` en modo edición / `lucide-edit-3` (`Pencil`) en modo lectura | Alterna modo Edición ↔ Lectura de la pestaña activa. `Ctrl+Clic` / `Cmd+Clic` divide a la derecha en el modo opuesto |
| `.view-actions` (`moreOptionsButtonEl`) | `lucide-more-vertical` (`⋮`) | Abre menú contextual con acciones reales de la vista (cambiar modo, dividir vertical/horizontal, renombrar, eliminar archivo, cerrar pestaña, alternar tema) |

### 1.2 Contenedor centrado del documento (`--file-line-width` y `--file-margins`)
| Variable CSS (`app.css`) | Valor exacto | Uso en `rustdian` |
|---|---|---|
| `--file-line-width` | `700px` | Ancho máximo centrado (`.max_w(px(700.0))` + `.mx_auto()`) cuando "Ancho de línea legible" está activo |
| `--file-margins-x` | `var(--size-4-8)` (`32px`) | Padding horizontal del viewport de edición y lectura |
| `--file-margins-y` | `var(--size-4-8)` (`32px`) | Padding vertical superior/inferior (`32px` arriba, `120px` abajo para scroll cómodo) |
| `--caret-color` | `var(--text-normal)` (`#DADADA` Dark / `#222222` Light) | Cursor fino (`1.2px`) con parpadeo estándar (`530 ms`), sin fondo resaltado en `.cm-activeLine` |
| `.inline-title` | `font-size: 1.618em` (`26px`), `font-weight: 700`, `line-height: 1.2`, `margin-bottom: 0.5em` (`13px`), `cursor: text` | Título grande al inicio de la nota (sincronizado con `.view-header-title`; editable inline para renombrar el `.md` en disco) |

### 1.3 Tipografía y estilos Markdown (`.markdown-source-view` y `.markdown-preview-view`)
| Elemento | Variables exactas (`app.css`) | Medidas en `rustdian` (base `16px`) |
|---|---|---|
| Texto base | `--font-text` (`Inter Variable`), `--font-text-size: 16px`, `--line-height-normal: 1.5` | `16px`, `line-height: 24px` |
| `H1` | `--h1-size: 1.618em`, `--h1-weight: 700`, `--h1-line-height: 1.2` | `26px`, `Bold`, `lh 31px` |
| `H2` | `--h2-size: 1.462em`, `--h2-weight: 680`, `--h2-line-height: 1.2` | `23px`, `Bold`, `lh 28px` |
| `H3` | `--h3-size: 1.318em`, `--h3-weight: 660`, `--h3-line-height: 1.3` | `21px`, `Semibold`, `lh 27px` |
| `H4` | `--h4-size: 1.188em`, `--h4-weight: 640`, `--h4-line-height: 1.4` | `19px`, `Semibold`, `lh 26px` |
| `H5` | `--h5-size: 1.076em`, `--h5-weight: 620`, `--h5-line-height: 1.5` | `17px`, `Semibold`, `lh 25px` |
| `H6` | `--h6-size: 1em`, `--h6-weight: 600`, `--h6-line-height: 1.5` | `16px`, `Semibold`, `lh 24px` |
| Código inline | `--font-monospace` (`Source Code Pro`), `--code-size: 0.875em` (`14px`), `--code-background: var(--background-primary-alt)`, `--code-radius: 4px`, `padding: 0.15em 0.3em` | Fondo `--background-primary-alt`, borde sutil, fuente monoespaciada |
| Bloque de código (`pre`) | `padding: 12px 16px`, `min-height: 38px`, `bg: var(--code-background)`, `border-radius: 4px`, `font-family: Source Code Pro` | Resaltado sintáctico Tree-sitter para lenguajes soportados (`rust`, `js`, `ts`, `python`, `json`, `toml`, `css`, `html`) + etiqueta de lenguaje |
| Cita (`blockquote`) | `border-left: 2px solid var(--interactive-accent)`, `padding-left: 16px`, `bg: transparent` | Borde izquierdo `2px` en `--interactive-accent` |
| Listas (`ul` / `ol` / tareas) | `--list-indent-editing: 0.75em`, `--list-marker-color: var(--text-faint)`, checkboxes interactivos en modo lectura | Viñetas, numeración y casillas `[ ]` / `[x]` clicables que actualizan el archivo `.md` |
| Separador (`hr`) | `--hr-thickness: 2px`, `--hr-color: var(--background-modifier-border)` | Línea horizontal de `2px` |
| Enlaces / Wikilinks | `--text-accent` (`#A68BF8` Dark / `#7B5BF2` Light), subrayado en hover | Resaltado en editor y lectura |

### 1.4 Paleta de resaltado de sintaxis Tree-sitter (`--code-*` de `app.css`)
| Token semántico | Variable Obsidian (`app.css`) | Dark | Light |
|---|---|---|---|
| Encabezados (`# H1..H6`) | `--text-normal` (negrita) + marcadores `#` en `--text-faint` | `#DADADA` / `#666666` | `#222222` / `#ABABAB` |
| Sintaxis / puntuación Markdown (`*`, `` ` ``, `>`, `-`) | `--text-faint` / `--code-punctuation` | `#666666` / `#B3B3B3` | `#ABABAB` / `#5C5C5C` |
| Enlaces / URLs / Wikilinks | `--text-accent` | `hsl(255°, 89.76%, 75.9%)` | `hsl(258°, 88%, 66%)` |
| Código inline / bloques | `--code-normal` (`--text-normal`) sobre `--code-background` | `#DADADA` sobre `#232323` | `#222222` sobre `#FAFAFA` |
| Palabras clave (`keyword`) | `--code-keyword` (`--color-pink`) | `#FA99CD` | `#D53984` |
| Cadenas (`string`) | `--code-string` (`--color-green`) | `#44CF6E` | `#08B94E` |
| Comentarios (`comment`) | `--code-comment` (`--text-faint`) | `#666666` | `#ABABAB` |
| Funciones (`function`) | `--code-function` (`--color-yellow`) | `#E0DE71` | `#E0AC00` |
| Propiedades / tipos (`property` / `type`) | `--code-property` (`--color-cyan`) | `#53DFDD` | `#00BFBC` |
| Números / constantes (`value`) | `--code-value` (`--color-purple`) | `#A882FF` | `#7852EE` |
| Operadores / etiquetas (`operator` / `tag`) | `--code-operator` (`--color-red`) | `#FB464C` | `#E93147` |
| Importante / énfasis fuerte (`important`) | `--code-important` (`--color-orange`) | `#E9973F` | `#EC7500` |

---

## 2. Auditoría Funcional Completa de Íconos y Controles (Evidencia `rea`)

Cada ícono visible en la interfaz tiene un destino comprobado contra `app.js` y comportamiento funcional real:

| Ubicación | Ícono / Control | Acción en Obsidian (`app.js`) | Estado en `rustdian` (Fase 3) |
|---|---|---|---|
| **Left Sidebar Header** | `FolderClosed` | Abre el Explorador de archivos | **Funcional** (árbol real + CRUD + watcher) |
| **Left Sidebar Header** | `Search` | Búsqueda global en el vault | **Funcional (básica)** — filtrado rápido de archivos `.md` por nombre o contenido en el panel |
| **Left Sidebar Header** | `Bookmark` | Marcadores del vault | Panel informativo (planificado para fase posterior) |
| **Left Sidebar Header** | `SidebarToggleLeftOpen` | Colapsa sidebar izquierda | **Funcional** (con animación suave `220ms`) |
| **File Explorer Header** | `Edit`, `FolderPlus`, `SortAsc`, `GalleryVertical`, `ChevronsDownUp/UpDown` | Crear nota, crear carpeta, menú orden, revelar activo, colapsar/expandir todo | **100% Funcional** |
| **Left Sidebar Footer** | `ChevronsUpDown` + Nombre del Vault | Abre el selector de bóvedas (Starter) | **Funcional** |
| **Left Sidebar Footer** | `HelpCircle` | Abre ayuda / atajos de teclado | **Funcional** (abre modal de atajos y guía de `rustdian`) |
| **Left Sidebar Footer** | `Settings` | Abre configuración de la app | **Funcional** (abre modal de Configuración: tema Dark/Light, ancho de línea legible `700px`, modo por defecto, orden y ruta de `config.json`) |
| **View Header (`.view-header`)** | `ArrowLeft` (`←`) | `leaf.history.go(-1)` | **Funcional** (historial real de navegación atrás por pestaña, deshabilitado si vacío) |
| **View Header (`.view-header`)** | `ArrowRight` (`→`) | `leaf.history.go(+1)` | **Funcional** (historial real de navegación adelante por pestaña) |
| **View Header (`.view-header`)** | Breadcrumbs (`carpeta /`) | Revela la carpeta en el File Explorer | **Funcional** (abre sidebar si estaba cerrada, expande y selecciona la carpeta) |
| **View Header (`.view-header`)** | Título (`.view-header-title`) | Edita inline y renombra el archivo `.md` | **Funcional** (`Enter` renombra en disco y sincroniza pestañas/árbol; `Escape` cancela) |
| **View Header (`.view-header`)** | `BookOpen` / `Pencil` | Alterna Edición ↔ Lectura (`Ctrl+Clic` divide en modo opuesto) | **Funcional** por pestaña (incluyendo `Ctrl+Clic`) |
| **View Header (`.view-header`)** | `MoreVertical` (`⋮`) | Menú de vista (cambiar modo, dividir, renombrar, eliminar, cerrar) | **Funcional** (todas las acciones conectadas) |
| **Right Sidebar Header** | `ListTree` (Esquema / Outline) | Lista encabezados `# H1..H6` de la nota activa y salta al hacer clic | **Funcional** (extraído en vivo del documento activo, clic salta a la línea!) |
| **Right Sidebar Header** | `Tag` (Etiquetas) | Lista etiquetas `#tag` de la nota activa | **Funcional** (extraídas en vivo del documento activo) |
| **Right Sidebar Header** | `LinksComingIn` / `LinksGoingOut` | Enlaces entrantes / salientes (`[[wikilinks]]`) | **Funcional (salientes en vivo)** — extrae `[[...]]` del documento activo; entrantes se completarán en la fase de grafo/índice |
| **Status Bar** | `X entrantes` | Abre panel de enlaces en sidebar derecha | **Funcional** |
| **Status Bar** | `Pencil`/`BookOpen` + modo | Alterna Edición ↔ Lectura de la pestaña activa | **Funcional** |
| **Status Bar** | `X palabras · Y caracteres` | Conteo en tiempo real del documento activo | **Funcional** (actualización instantánea en cada edición) |
| **Status Bar** | `Moon`/`Sun` + tema | Alterna tema Dark ↔ Light | **Funcional** |
| **Titlebar / Top Right** | `SidebarToggleRight`, Min, Max, Close | Alternar sidebar derecha y controles de ventana | **100% Funcional** |

---

## 3. Arquitectura del Editor (`crates/rustdian-editor`)

### 3.1 Buffer y estado de edición (`document.rs`)
- Basado en `ropey::Rope` (B-tree Rope eficiente O(log N) para inserción, borrado y mapeo línea ↔ byte/char).
- Cursor y selección en índices de carácter (`anchor: usize`, `head: usize`) con `preferred_column` para navegación vertical fluida (`↑`/`↓`).
- Pila de **Undo / Redo** (`Ctrl+Z`, `Ctrl+Shift+Z` / `Ctrl+Y`) agrupando snapshots de edición y restaurando cursor exacto.
- Operaciones completas:
  - Escritura Unicode completa (`key_char`), `Enter` (con auto-continuación limpia o salto de línea), `Tab` (inserta 2 espacios o indenta), `Backspace` / `Delete` (y `Ctrl+Backspace` por palabra).
  - Movimiento: `Left`, `Right`, `Up`, `Down`, `Home`, `End`, `PageUp`, `PageDown`, `Ctrl+Left`/`Ctrl+Right` (por palabra), `Ctrl+Home`/`Ctrl+End`, y extensión de selección con `Shift`.
  - Portapapeles del sistema GPUI: `Ctrl+A` (seleccionar todo), `Ctrl+C` (copiar), `Ctrl+X` (cortar), `Ctrl+V` (pegar).
  - Clic con ratón sobre cualquier línea/columna para posicionar el cursor con precisión (`TextSystem::shape_line` / `closest_index_for_x`) y arrastre para seleccionar texto, más doble clic para seleccionar palabra y triple clic para seleccionar línea.
- `revision: u64` y `saved_revision: u64` para saber si hay cambios pendientes de guardado.

### 3.2 Resaltado de sintaxis con Tree-sitter (`syntax.rs`)
- Usa **`tree-sitter`** (`0.25`) + gramática Markdown (**`tree-sitter-md`** bloque + inline) para parsear el buffer y producir spans coloreados por línea (`HighlightSpan { range, kind }`).
- Además, para bloques de código cercados (```` ```rust ````, ```` ```js ````, ```` ```python ````, ```` ```json ````, ```` ```toml ````, ```` ```css ````, ```` ```html ````), aplica las gramáticas `tree-sitter-*` ya disponibles en el workspace para colorear el código dentro del bloque.
- Extrae también metadatos en vivo del documento:
  - `OutlineHeading { level, text, line }` (para el panel **Esquema** de la sidebar derecha).
  - `tags: Vec<String>` (`#etiquetas`, para el panel **Etiquetas**).
  - `outgoing_links: Vec<String>` (`[[wikilinks]]`, para el panel **Enlaces salientes**).

### 3.3 Auto-guardado con debounce (sin perder el cursor)
- Cada modificación del documento incrementa `revision` y dispara un temporizador asíncrono con debounce (`500 ms`) en `AppShell`.
- Al vencer el debounce, escribe el contenido en disco de forma segura en `cx.background_executor()` y registra el timestamp/contenido guardado para que el `VaultWatcher` (`notify`) **no** recargue ni reinicie el cursor tras nuestro propio guardado.
- Si el archivo fue modificado externamente en disco y el editor no tiene cambios locales sin guardar, cambian solo los renglones distintos, como una edición que se puede deshacer. Un cursor dentro de lo que cambió va al principio de esa parte.
- También soporta guardado manual inmediato con `Ctrl+S` / `Cmd+S`.

### 3.4 Modo Lectura (`reading.rs`)
- Parsea el Markdown con **`pulldown-cmark`** (con tablas, tachado y listas de tareas GFM habilitados).
- Renderiza nativamente en GPUI respetando exactamente las medidas de Obsidian (`--file-line-width: 700px`, `--file-margins: 32px`, `H1`..`H6`, párrafos, listas anidadas, tareas interactivas `[ ]`/`[x]` clicables, citas con borde `--interactive-accent`, bloques de código con resaltado Tree-sitter, tablas limpias, separadores `hr`, negrita, cursiva, código inline, enlaces y `[[wikilinks]]`).

---

## 4. Live Preview (medido en Obsidian 1.15.1 en ejecución)

Reemplaza lo dicho en §1.3 donde difiera. Medidas para texto de 16 px y ancho legible de 684 px.

### 4.1 Cuándo se ve cada marca

- Una marca se oculta y reaparece cuando el cursor o la selección tocan su elemento, bordes incluidos. Sin foco en el editor se ocultan todas.
- Negrita, cursiva, tachado, resaltado, código, enlaces y escapes: el elemento es de la primera a la última marca.
- `#` de título y `>` de cita: el elemento es el renglón. `>` no se quita, queda transparente.
- Viñeta: solo al tocar el guion. Tarea: al tocar `- [ ]`. Los números se ven siempre.
- Bloque de código: al tocar cualquier renglón del bloque aparecen las dos líneas de ```` ``` ````.
- `---`, callouts: al tocar sus renglones. Las tablas no muestran su texto.
- Modo código fuente: todo a la vista, sin los 16 px de los títulos ni los 12 px de las listas.

### 4.2 Medidas

| Elemento | Medidas |
|---|---|
| Títulos | 16 px arriba. Tamaño 1,618 / 1,462 / 1,318 / 1,188 / 1,076 / 1 em; alto 1,2 / 1,2 / 1,3 / 1,4 / 1,5 / 1,5. Interletrado de h1 −0,015 em. Negrita dentro: 900 |
| Negrita | 600 |
| Código | 14 px, fondo `--code-background`, radio 4, 4,2 px a los lados, 2,1 arriba y abajo. Con las marcas a la vista no lleva los lados |
| Etiqueta | 14 px, fondo del acento al 10 %, redondeada, 9,1 px a los lados, 24 px de alto |
| Enlaces | `--text-accent` subrayado; `[[`, `]]`, `[`, `](`, `)` en `--text-faint`. Externo: ícono de 14,4 px detrás |
| Nota al pie | Referencia 12,8 px elevada; definición 14/21 px |
| `^identificador` al final del renglón | Letras sin acento, números y guiones, sin espacios detrás. 0,8 del tamaño del texto, elevado como una nota al pie, en `--text-muted`. En lectura no se ve |
| Comentario | `--text-faint`, siempre a la vista |
| Lista | 1,2 px arriba y abajo. Marca a 12 px. Cada nivel suma 36 px, con guía de 1 px a 14,6 px. Los renglones siguientes arrancan donde el texto |
| Viñeta | Círculo de 4,8 px en `--text-faint`, a 2,8 px del guion |
| Casilla | 16×16, radio 4, borde `--text-faint`. Marcada: acento. `[x]` tacha el renglón en `--text-muted`; otros signos solo la marcan |
| Cita | 15 px por nivel, barra de 2 px en el acento |
| Bloque de código | 14/21 px, 16 px a la izquierda, radio 4 en las puntas. Lenguaje arriba a la derecha, 12 px, `--text-muted`; un clic copia |
| Separador | 2 px al medio de un renglón de 24 |
| Selección | Todo el alto del renglón; 4,5 px más cuando sigue en el renglón siguiente |
| Cursor | 1 px, alto de la letra, 1,2 s |

### 4.2.1 Subrayado y vínculos con el puntero encima

- Subrayado: 150/2048 del tamaño de la letra, redondeado y con 1 px como mínimo; deja encima lo mismo que mide. Da 2 px en los títulos 1 a 3 y 1 px en el resto.
- Con el cursor en el vínculo se ve su fuente, y ahí solo se subraya la dirección, con sus paréntesis, no el texto ni lo que va entre `[[ ]]`.
- Vínculo a una nota que no existe: `--text-accent` al 70 %, subrayado en el acento al 30 %. Al editar, solo `[[ ]]` se distingue; `[texto](nota)` se ve igual exista o no.
- Con el puntero encima, los vínculos pasan a `--text-accent-hover`. El que no tiene nota, al editar, pasa a `--text-accent`; en lectura, a `--text-accent-hover`.
- La etiqueta cambia el fondo del 10 al 20 % solo en lectura.

### 4.2.2 Marcas sin cerrar

Al editar, lo que se abre y todavía no se cerró ya se ve con su formato:

| Marca | Hasta dónde llega |
|---|---|
| `**` `__` `*` `_` `***` `~~` `==` | El final del párrafo o del ítem. La marca se oculta con el cursor fuera de ella y de su renglón |
| `` ` `` | El final del renglón |
| `[[`, `[` | El final del renglón: corchetes en `--text-faint`, texto en `--text-accent` sin subrayar, siempre a la vista |
| `[texto]` | Igual, con su cierre. Seguido de `(`, `[` o `:` se ve como un vínculo |
| `%%`, `<!--` | El final de la nota, también a través de títulos y listas |
| `$$` al comienzo de un renglón | El final de la nota, como código de fórmula |

- Abre si detrás no hay un espacio. Pegada a una letra por la izquierda no abre `_`, ni las demás cuando detrás viene un signo.
- `[!nota]` y `[/]` al comienzo de una cita o de un ítem no cuentan.
- Dentro de un comentario, negrita, cursiva, resaltado, código y citas llevan el color del texto; vínculos y etiquetas, el suyo.
- En lectura nada de esto se aplica: lo que no se cerró se ve como texto.
- Límite propio: `$$` en medio de un renglón no abre nada si se cierra en otro.

### 4.2.3 Comentarios en lectura

- Un renglón que empieza con `%%` y no lo cierra abre un comentario hasta el siguiente `%%`, o hasta el final de su cita, de su ítem o de la nota. No se ve. Lo que sigue al cierre es un párrafo nuevo.
- En medio de un renglón, `%%…%%` se oculta solo si se cierra en el mismo renglón.
- `<!-- … -->` se oculta siempre que se cierre.
- Los títulos de un comentario de bloque no entran en el esquema. Los vínculos y etiquetas dentro de `%%` cuentan; los de `<!-- -->` y de los bloques HTML, no.

### 4.2.4 Flechas

`->`, `-->`, `<->`, `<-->`, `<-`, `<--` y `=>` se dibujan como flechas en el texto y no en los títulos 1 a 3 ni en el código. El cursor entra entre sus signos, que se reparten el ancho. Límite propio: con tres guiones o más se ven los guiones.

### 4.2.5 Enlaces en lectura

- Un enlace externo cuyo texto no es su dirección muestra la dirección en un globo encima, a 8 px, tras 1 s; el siguiente sale en el acto. Máximo 300 px, cortado tras `?` o `-`, si no en cualquier letra. Uno interno con `|` muestra el destino (`Nota > Título`) solo si no hay vista previa.
- El ícono es parte del enlace: el globo se centra contándolo, y crece con la letra.
- El código y lo resaltado dentro de un enlace llevan el color del texto y el subrayado del enlace. Editando, el código lleva el del enlace.
- Una dirección escrita como texto de un enlace no es otro enlace.
- La selección deja huecos en el relleno del código y las etiquetas. Apretar en cualquier lugar de la nota la quita.
- Apretar una llamada de nota al pie cierra su vista previa hasta que el puntero sale.
- Al copiar: tabulador entre celdas, un salto entre ítems compactos, dos entre párrafos.

### 4.3 Renglones y clics

- Corta después de un espacio, y también después de `?`, `-`, `–`, `—`, `…` y antes de `(`, `[`, `{` cuando no hay letra delante. Una palabra más ancha que el renglón se corta donde llegue.
- Flechas arriba y abajo, Inicio y Fin trabajan con renglones visibles.
- Un clic en un enlace lo abre, en una casilla la marca y en una etiqueta busca `tag:#…`; en los tres casos el cursor no se mueve. Con las marcas a la vista, el clic ubica el cursor.
- Un clic en un callout, un bloque HTML, una nota incrustada o el aviso de un archivo que falta selecciona toda su fuente **al soltar** (`click`, no `mousedown`), con el cursor al comienzo; igual su botón de editar. En una fórmula selecciona lo que hay entre sus signos, sin los saltos de línea contiguos. Los enlaces, la flecha de plegar y los avisos de notas sin crear hacen lo suyo. Una imagen dentro de un callout no abre el visor. (Medido el 2026-12-24; corrige la versión anterior.)
- En lectura, enlaces, casillas, etiquetas e imágenes actúan al soltar el botón sobre el mismo lugar.
- Un clic en los márgenes de la columna no hace nada. Debajo del texto, dentro de la columna, lleva el cursor al final.
- Después del último renglón queda media vista vacía. Una nota que entra entera en la vista no se desplaza ni muestra barra.

### 4.4 Pliegues

- Flecha a la izquierda del renglón, visible con el mouse encima o plegado. Títulos hasta el próximo de igual o mayor nivel; el resto según la sangría.
- Plegado: `…` en `--text-faint`, 8 px después del texto.

---

## 5. Lectura y bloques dibujados (medido en Obsidian 1.15.1 en ejecución)

Reemplaza §3.4 donde difiera. Lectura y Live Preview comparten el dibujo del texto.

### 5.1 Lectura

- Márgenes: párrafo, lista, cita, callout y código 16 px arriba y abajo, que se superponen (vale el mayor). Título 40 px arriba y 16 abajo; 16 arriba si sigue a otro título; el primero de la nota, 0. Separador: 2 px con 32 px a cada lado.
- Lista: 30,28 px el primer nivel, 36 px los siguientes; 1,2 px arriba y abajo de cada ítem. Viñeta de 4,8 px con centro a 12,8 px del texto; guía de 1 px en esa misma vertical. Casilla a 24 px del texto. Número en `--text-faint`, termina 4,5 px antes del texto.
- Cita: barra de 2 px y 24 px de sangría por nivel.
- Bloque de código: 12 px arriba y abajo, 16 a los lados, renglones de 24 px con letra de 14. Botón de copiar a 6 px de la esquina, con el mouse encima.
- `[[a#b]]` se lee "a > b". Los comentarios `%%…%%` no se ven. Los enlaces externos llevan ícono, también los escritos sin corchetes.
- Notas al pie: al final, después de un separador, 14/21 px, sangría de 26,5 px.

- Debajo de la nota queda la mitad del alto visible más 32 px, en los dos modos.

### 5.2 Callouts

Fondo del color al 10 %, radio 4, relleno 12/12/12/24. Título de 16/20,8 px, peso 600, en el color, con ícono de 16 px a 4 px. Contenido con 16 px arriba y abajo. Con `-` o `+` lleva flecha después del título y un clic en el título lo pliega. Sin título usa el tipo con mayúscula inicial. En Live Preview, con el mouse encima, botón de editar de 28×24 a 4 px de la esquina.

| Tipos | Color (oscuro) | Ícono |
|---|---|---|
| note y desconocidos | `#027aff` | pencil |
| abstract, summary, tldr | `#53dfdd` | clipboard-list |
| info | `#027aff` | info |
| todo | `#027aff` | check-circle-2 |
| tip, hint, important | `#53dfdd` | flame |
| success, check, done | `#44cf6e` | check |
| question, help, faq | `#e9973f` | help-circle |
| warning, caution, attention | `#e9973f` | alert-triangle |
| failure, fail, missing | `#fb464c` | x |
| danger, error | `#fb464c` | zap |
| bug | `#fb464c` | bug |
| example | `#a882ff` | list |
| quote, cite | `#9e9e9e` | quote |

### 5.3 Tablas

- 16 px arriba y abajo. Celdas con 4/8 px de relleno, renglón de 20,8 px, borde de 1 px compartido en `--background-modifier-border`, ancho mínimo 63,33 px con borde. Encabezado en 600. Las columnas toman el ancho de su texto y se achican si la tabla no entra.
- En Live Preview nunca se ve el texto fuente: se edita en la celda, sin recuadro de foco.
- `Tab` y `Mayús+Tab` recorren las celdas y seleccionan su texto; `Enter` baja, también seleccionando. En la última agregan una fila. `Mayús+Enter` inserta `<br>`, que se ve como salto de renglón.
- Izquierda y derecha pasan a la celda vecina en los bordes (al final o al comienzo de su texto). Arriba y abajo cambian de fila; en los extremos salen de la tabla. `Ctrl+A` selecciona la celda.
- `|` se escribe `\|`. Al editar, las columnas del archivo quedan alineadas: ancho del texto más largo, 3 como mínimo; centrado y derecha según `:-:` y `-:`.
- Franjas de 16 px a la derecha y debajo: con el mouse encima muestran un `+` de 15 px en `--text-faint` y agregan columna o fila.
- Diferencia: Obsidian alinea el archivo ya al hacer clic; Rustdian, con la primera edición, para no modificar una nota que solo se miró.

### 5.3.1 Filas, columnas y celdas (medido con mouse real en Obsidian 1.15.1)

- **Manijas:** arriba de cada columna y a la izquierda de cada fila, encabezado incluido, en franjas de 14 px. Con el mouse encima, seis puntos de 15 px en `--text-faint`.
- **Clic en una manija:** elige la fila o la columna. **Arrastrarla** la lleva al lugar de la que está bajo el puntero: la manija, de 18 px y con el largo de la fila o columna más 3, va en `--interactive-accent` con los puntos en blanco y radio 4 del lado de afuera; una barra de 4 px marca el borde donde cae. La que se movió queda elegida. `Escape` cancela.
- **Arrastrar por encima de varias celdas** las elige en rectángulo.
- **Lo elegido:** fondo de acento al 10 % sobre los bordes interiores y contorno de 2 px, radio 4, 1 px hacia afuera. Sin cursor, y las letras no escriben.
- **Teclas:** `Mayús+flechas` agranda o achica desde la última celda. Una flecha sola lleva el cursor a la primera celda (arriba, izquierda) o al final de la última (abajo, derecha).
- `Supr` y `Retroceso` borran las filas o columnas enteras, o la tabla si está toda elegida; si no, vacían las celdas y dejan el cursor en la última. `Retroceso` lo deja en la fila o columna anterior.
- `Ctrl+C` y `Ctrl+X` copian una tabla de Markdown con su alineación; `Ctrl+V` pega celda sobre celda desde la primera.
- **Clic derecho** en la manija de una fila: lo mismo que `Fila ›`. En la de una columna: ordenar y lo mismo que `Columna ›`. Sobre celdas elegidas: `Cortar`, `Copiar`, `Pegar` · `Formato ›` · alinear · `Vaciar las celdas`, `Borrar las celdas`. El formato y la alineación se aplican a todas.
- Pegar un texto que no es una tabla sobre celdas elegidas no se midió: rustdian lo pone en la primera.

### 5.4 Incrustados

- Nota: barra de 2 px en el acento, 24 px de sangría, nombre en 600 y 24 px de alto, contenido como en lectura. Botón de abrir arriba a la derecha. `![[nota#título]]` muestra solo esa sección.
- Imagen: §5.4.1.
- Archivo que falta: caja de 37 px, letra de 14, fondo `--code-background`, radio 8. Sin extensión o con `.md`, `.canvas` o `.base`: `"x" no se ha creado todavía. Haga clic para crearla.`, se puede apretar y con el puntero encima pasa a `--text-normal` sobre `--background-secondary`; con otra: `No se encontró “x”.`, sin acción.
- Archivo de un tipo que no se muestra (`datos.xyz`): la misma caja con el ícono `file` de 18 px y el nombre; al apretarla se abre.
- En Live Preview, con el cursor en el renglón se ve además el texto fuente arriba; el nombre va en el acento **sin subrayar**, exista o no la nota.
- En Live Preview un incrustado entre palabras deja siempre un renglón antes y otro después, aunque estén vacíos. En una lista arranca donde el texto del ítem.

### 5.4.1 Imágenes (medido el 2026-12-24)

- Van **en el renglón, entre las palabras**, también en listas, citas, títulos y celdas. Ancho máximo el de la nota, esquinas de 4 px. `|100` fija el ancho, `|100x40` el ancho y el alto (la deforma).
- **Lectura y celdas:** el borde de abajo se apoya en la línea base. **Editando:** en el fondo del renglón. El renglón crece hacia arriba y el texto queda abajo.
- **El texto fuente no se ve** al poner el cursor: la imagen es una sola letra para las flechas y el borrado. El cursor a su lado mide lo que el renglón.
- **Elegida** (clic, clic derecho, o `←`/`→` estando al lado): esquinas de 8, borde de 2 px `--text-muted` y otro de 2 px `--background-primary` por dentro. Sin cursor. El cursor queda en su comienzo. La misma flecha otra vez sale por el otro lado.
- **Teclas con la imagen elegida:** `Intro` edita la dirección, `Tab` lo que sigue a `|`, `Espacio` la abre en el visor, `Supr` o `Retroceso` la borran, `+` o `=` y `-` cambian el ancho al múltiplo de 25 siguiente (de 20 al ancho de la nota), `0` quita el tamaño. Una letra se escribe delante.
- **Con el puntero encima** (o elegida): dos botones de 28 × 24 a 8 px de la esquina de arriba a la derecha, `Acercar` (`zoom-in`) y `Editar este bloque` (`code-2`), íconos de 16, sobre `--background-primary` al 80 % con radio 6 y relleno 2; aparecen en 70 ms. En las de menos de 80 px solo cuando está elegida.
- **Esquina de abajo a la derecha:** zona de 30 px, marca de 10 px en `--text-muted` a 6 px de los bordes, visible con el puntero encima. Arrastrarla cambia el tamaño en vivo (marca en el acento, mínimo 20 px) y al soltar escribe el ancho entero después de `|`.
- **Editar:** muestra el texto fuente en un renglón con el nombre elegido, y la imagen debajo por encima de lo que sigue; el renglón conserva la altura de la imagen. `Escape` vuelve a la imagen elegida.
- **Menú:** `Copiar imagen`, `Intercambiar archivo...`, `Eliminar imagen`, `Restablecer tamaño` · abrir (pestaña, derecha, ventana) · `Renombrar`, `Mover archivo a...`, `Marcar...` · `Copiar ruta ›` · `Abrir en la app por defecto`, `Mostrar en carpeta`, `Mostrar en el explorador de archivos` · `Eliminar imagen` (el archivo).
- **Visor** (doble clic, botón, `Espacio`, o clic en lectura): fondo negro al 90 %, la imagen centrada a su tamaño y con 8 px de margen si no entra, nombre arriba en 13 px blanco sobre un degradado de 30 px, cerrar a 12 px de la derecha. Sale de su lugar en la nota en 200 ms (`cubic-bezier(0.4,0,0.22,1)`) y vuelve igual. En lectura también lo abre el botón derecho. `Escape`, `Espacio` o un clic fuera cierran; `←`/`→` pasan a las otras de la nota; `=`/`-` y `Ctrl+rueda` acercan de 1 a 10, `Ctrl+rueda` hacia el puntero; con más de 1 la rueda y el arrastre la mueven y se va el nombre.
- **Intercambiar archivo:** el diálogo de siempre con `Seleccionar el archivo a insertar`, solo imágenes, sin ayuda abajo; conserva el tamaño. Doble clic en la esquina quita el tamaño. El ancho al arrastrar es el mayor entre lo que se aleja en horizontal y lo que se aleja en vertical por la proporción.
- **`<img src width height style>`** (medido el 2026-12-24): se ve igual en los dos modos, sin esquinas ni botones, apoyada en la línea base. Ancho en px o en %, o alto solo. En Live Preview un clic selecciona su fuente; en lectura abre el visor. Límites propios: sin archivo se ve su `alt` sin el dibujo de imagen rota, y no se bajan las de la web. Los botones sobre una imagen no desenfocan lo de atrás (GPUI no lo permite).

### 5.5 Más medidas de Live Preview

- Guiones y números de lista usan cifras tabulares (`tnum`): "- " mide 14,67 px.
- Peso de los títulos: 700 / 680 / 660 / 640 / 620 / 600; negrita dentro, 200 más. El renglón del título de nivel 2 mide 1 px más que en lectura.
- Ícono de enlace externo: 13,2 px, `#888`, 4 px debajo del borde superior de la letra.

## 6. Comandos, modos y detalles (medido en Obsidian 1.15.1 en ejecución)

### 6.1 Modos

- Tres modos: `Leyendo`, `Codigo fuente` y `Vista previa`. El menú del ícono de la barra de estado los muestra con esos nombres y tilde en el activo.
- En modo fuente no se oculta ninguna marca ni se dibuja ningún bloque.
- Una pestaña conserva su modo al abrir otra nota en ella. Las nuevas usan el modo por defecto, que se cambia por comando y avisa: `El modo de visualización por defecto ha sido cambiado a modo lectura.`

### 6.2 Enlaces con el teclado

`Alt+Enter` sigue el enlace bajo el cursor, `Ctrl+Enter` lo abre en una pestaña nueva y `Ctrl+Alt+Enter` a la derecha.

### 6.3 Encabezados

- Menú de nivel junto al cursor: `Sin encabezado`, `Encabezado 1` a `Encabezado 6`.
- `Renombrar este encabezado...` y `Extraer este encabezado...` solo se ofrecen con el cursor en ese renglón.
- Renombrar: ventana de 560 px, campo de 29 px, `Guardar` (acento) y `Cancelar`. Corrige los enlaces y avisa `Actualizado 5 enlaces en 2 archivos.`
- Extraer: el selector dice `Seleccione el archivo en el que combinar...` y trae el título escrito. `Ctrl+Enter` crea el archivo y `Shift+Enter` agrega al principio. En la nota queda `[[Nombre]]`, con el cursor detrás, y se ofrece corregir los enlaces.

### 6.4 Pliegues por comando

Plegar más y plegar menos cambian un nivel por vez alrededor del cursor. También se puede plegar y desplegar todo.

### 6.5 Resaltados de color

`==🔴texto==` y sus variantes pintan el fondo al 0,3 de opacidad:

| Color | Oscuro | Claro |
|---|---|---|
| Rojo | `#fb464c` | `#e93147` |
| Naranja | `#e9973f` | `#ec7500` |
| Verde | `#44cf6e` | `#08b94e` |
| Azul | `#027aff` | `#086ddd` |
| Púrpura | `#a882ff` | `#7852ee` |

### 6.6 Otros detalles

- Las etiquetas HTML del código fuente llevan el nombre en rojo y los signos en color apagado.
- `[-]`, `[/]` y otros estados son tareas igual que `[x]`.
- `<br>` corta el renglón también en Live Preview.
- En lectura, los párrafos no conservan la sangría inicial.

### 6.7 Menú contextual del texto

Medido en ejecución con clic derecho y con `Mostrar menú contextual bajo cursor`. Entre paréntesis, el ícono. `›` abre un submenú y `·` separa grupos.

- **Texto**: `Añadir enlace` (link), `Añadir enlace existente` (external-link) · `Formato ›` (paintbrush), `Párrafo ›` (pilcrow), `Insertar ›` (list-plus) · `Cortar` (scissors), `Copiar` (copy), `Pegar` (clipboard-check), `Pegar como texto sin formato` (clipboard-type), `Seleccionar todo` (box-select).
- **Con selección**: el segundo grupo empieza con `Buscar por "…"` (search, 24 caracteres como máximo) y `Extraer la selección actual...` (git-branch-plus). Sin selección, cortar y copiar están apagados. Con varios renglones, se apagan los dos enlaces.
- **Enlace interno**: antes, `Abrir en pestaña nueva`, `Abrir a la derecha`, `Abrir en una nueva ventana`. `Editar enlace` (text-cursor-input) reemplaza a `Formato` y selecciona el destino. Al final: `Copiar ruta ›` · `Renombrar`, `Mover archivo a...`, marcador · abrir por defecto, mostrar en carpeta y en el explorador. Si la nota no existe, solo `Crear archivo`. El cursor no se mueve.
- **Enlace externo**: `Abrir enlace en el navegador por defecto` (globe-2) al principio y `Copiar dirección URL` (link) al final. **Etiqueta**: `Editar etiqueta`.
- **Encabezado**: al final, `Renombrar este encabezado...`, `Marcar este encabezado...` y `Extraer este encabezado...`.
- **Formato**: `Negrita`, `Cursiva`, `Tachado`, `Resaltado ›` · `Código`, `Fórmula matemática`, `Comentario` · `Limpiar formato`. Los activos llevan tilde. `Resaltado` abre un tercer nivel: `Predeterminado` y seis colores con un círculo de 16 px.
- **Párrafo**: viñetas, numerada, tareas · `Título 1` a `Título 6`, `Cuerpo` (tilde en el actual) · `Cita`.
- **Insertar**: `Nota al pie`, `Tabla`, `Destacado`, `Regla horizontal` · `Bloque de código`, `Bloque matemático`, `Nueva base`.
- **Celda de tabla**: `Párrafo` e `Insertar` apagados. Al final: `Fila ›`, `Columna ›` · ordenar A-Z y Z-A. Mover solo aparece cuando es posible.
- **Ordenar**: el encabezado queda fijo; los números van por valor, sin distinguir mayúsculas ni tildes; las celdas vacías van primero en A-Z y últimas en Z-A.
- Entrar en una celda, con el mouse o el teclado, ya deja la tabla alineada en el archivo.
- **Submenús**: nacen 4 px dentro del borde derecho, a la altura de su renglón. Suben si no entran abajo y cambian de lado si no entran a la derecha.
- **Lectura**: solo los enlaces tienen menú: el del archivo, o el de la dirección con `Copiar`.
- `Renombrar` abre la ventana `Renombrar archivo`, igual a la de los encabezados (§6.3).

### 6.8 Archivos adjuntos

- Pegar una imagen la guarda en la raíz de la bóveda como `Pasted image AAAAMMDDHHMMSS.png` y escribe `![[…]]` en el cursor.
- Soltar un archivo de afuera sobre la nota, o `Insertar archivo adjunto`, lo copia con su nombre. Si el nombre está ocupado, agrega ` 1`, ` 2`, etc.
- Con varios archivos, los enlaces se separan con un renglón vacío.

### 6.9 Otros comandos

- `Añadir alias` agrega `aliases:` si no está y lleva el teclado a su valor. `Borrar propiedades` quita todo el bloque.
- `Copiar URL de Obsidian` avisa `URL copiado al portapapeles`.
- `Cambiar bóveda...` y `Cambiar tema...` son selectores de 700 px. La opción en uso lleva la marca `ACTIVA`: 16 px de alto, letra de 10 px, fondo de acento y radio de 4 px.
- `Marcar bloque bajo el cursor...` propone un identificador de seis cifras hexadecimales, y solo lo escribe en la nota al guardar el marcador.
- `Cerrar ventana` (`Ctrl+Shift+W`) guarda antes lo pendiente.

### 6.10 Colores del código

Medidos letra por letra en los dos modos. Obsidian usa un analizador para editar y otro para leer, así que el mismo código cambia de color:

| Parte | Edición | Lectura |
|---|---|---|
| Palabras del lenguaje | rosa | rosa |
| Textos | verde | verde |
| Números | violeta | violeta |
| Operadores | rojo | rojo |
| Paréntesis, comas, punto y coma | normal | apagado |
| Nombre que se declara | normal | amarillo si es función o clase; si no, normal |
| Nombre que se usa | celeste | normal, amarillo si se llama |
| Miembro (`a.b`) | amarillo | amarillo |
| Clave de un objeto o de JSON | amarillo | celeste |
| `true`, `null` | normal | violeta y rosa |
| Expresión regular | verde | naranja |

- Con gramática propia: JavaScript, TypeScript, Rust, Python, JSON, TOML, CSS y HTML (con sus scripts y estilos).
- Por palabras: Bash, C, C++, Java, Kotlin, C#, Dart, Swift, Go, PHP, Lua, SQL, YAML, INI y diff.
- Los demás lenguajes quedan sin color.

### 6.11 Fórmulas

Medidas signo por signo en Obsidian 1.15.1 (MathJax 4.1.3).

- **Qué es una fórmula:** `$x$` en un renglón, sin espacio pegado a los signos y sin un dígito después; `$$x$$` va en renglón propio. `\$` y el código no abren fórmulas.
- **Fuentes:** las de MathJax (Apache-2.0). Los tamaños son 1, 0,707 y 0,5 em.
- **Composición:** reglas de TeX. Eje a 0,25 em, línea de 0,06 em, exponente a 0,413 em (0,363 dentro del texto) e índice a 0,15 em. Una fracción lleva 0,12 em a cada lado.
- **Matrices:** 1 em entre columnas y 0,4 em entre filas; `cases` usa 0,2 em y `aligned` 0,3 em.
- **Fórmula en renglón propio:** centrada, con 16 px arriba y abajo. En lectura, dos bloques `$$` seguidos quedan a 11,2 px.
- **Renglón con fórmula:** crece solo si la fórmula no entra en 18 px sobre la línea base o 6 px debajo.
- **Edición:** con el cursor dentro se ve el código. En un bloque `$$`, de una línea o de varias, se ve todo el código y, debajo, el resultado.
- **Colores del código:** fuente monoespaciada cursiva de 14 px. `$` en color de acento, comandos y `^ _ &` rojos, letras celestes, números violetas, llaves apagadas y comentarios tenues.
- **Errores:** si no se puede leer, muestra el código en rojo sobre amarillo. Un comando desconocido va en rojo dentro de la fórmula.

- **`\tag{1}`** pone `(1)` y `\tag*{A}` pone `A` contra el borde derecho, 2 px hacia adentro, a la altura de su renglón; en `align`, cada uno en el suyo. La fórmula sigue centrada en la nota. Con etiqueta el renglón mide solo lo que sus signos (16 px como mínimo por los paréntesis), más el relleno. `equation` no se numera sola.
- Un `$$x$$` entre palabras va en su propio renglón. Leyendo, el texto que sigue pierde el espacio inicial; editando lo conserva.

- **Macros:** `\newcommand`, `\renewcommand` (con argumentos y uno opcional), `\def`, `\let` y `\DeclareMathOperator`. Lo que define una fórmula vale para todas las que se dibujan después, también en otras notas, hasta cerrar la aplicación. Con más de 1000 reemplazos o 5 KB, la fórmula es un error.
- **Números:** el original no numera ecuaciones; `\ref` da `???` y `\eqref`, `(???)`.

Límites propios: sin química (`\ce`), sin `\newenvironment`, sin `\def` con signos entre los argumentos y sin líneas en `array`. `???` va en el color del texto y no en el de los vínculos. El original da error si un `\label` se dibuja dos veces; acá no.

### 6.12 HTML

- **Dentro del texto:** `b strong i em u ins s del mark kbd code sub sup small big a font` y `span` con color. Con el cursor dentro se ve el código.
- `sub` y `sup` miden 13,33 px, bajan 4,2 px o suben 6,3 px, y agrandan su renglón. `kbd` mide 14 px, con relleno de 1,4 × 3,5 px y radio de 4 px.
- En edición, `mark` es amarillo pleno con texto negro y `code` no lleva fondo; en lectura los dos usan el tema.
- `q` pone comillas “ ” y, dentro de otro, ‘ ’. Llevan el color del texto.
- **Bloques:** §6.12.1. El triángulo de `details` mide 9 × 10 px y el texto empieza a 17 px.
- **Código:** `<` y `>` apagados, nombre rojo, atributos amarillos y valores verdes.

- **Entidades** (`&amp;`, `&copy;`, `&#241;`): en lectura se ve el signo, salvo dentro de código. Editando se ve el texto fuente.

### 6.12.1 Bloques de HTML (medido el 2026-12-24)

- Todo elemento de bloque se lee con lo que tiene adentro, a cualquier nivel. `script`, `style` y los comentarios no se ven. Un `<li>`, `<td>`, `<p>` o `<dt>` sin cerrar termina donde empieza el siguiente.
- **En lectura** cada elemento tiene el aspecto de su par en Markdown: listas con 30,28 px de sangría, citas con barra, `pre` con fondo de código, tablas de §5.3, línea de 2 px.
- **Editando** los bloques usan el aspecto de un navegador: listas a 40 px sin guías, citas a 40 px de cada lado sin barra, `pre` sin fondo, y tablas y líneas sin espacio alrededor. Los demás conservan 16 px arriba y abajo dentro del bloque.
- Editando, el bloque llega hasta la etiqueta que lo cierra aunque haya renglones vacíos en medio, y el Markdown de adentro queda como texto. En lectura el renglón vacío lo corta y lo de adentro se lee como Markdown.
- `dl` lleva 16 px alrededor y `dd` 40 px a la izquierda. `figure`, las dos cosas.
- **Tablas:** `colspan`, `rowspan`, `align` y `text-align` valen. Una celda que ocupa varias columnas las ensancha en proporción a lo que tenían. `caption` va centrado arriba, 20,8 px, sin borde. El texto de las celdas va arriba.
- **Bloques dentro de una celda**, también en tablas de Markdown (`<ul><li>…`): renglones de 20,8 px, ítems con 1,2 px arriba y abajo, 16 px alrededor de listas y párrafos. Al editar la celda se ve todo el código.
- **Controles** (`button`, `input`, `select`, `textarea`, `progress`, `meter`), también entre palabras, sobre la línea del texto: botón de 30 px con relleno de 12 y letra de 13; campo de 220 × 30; `textarea` de 200 × 43,8; `progress` de 160 × 6; `meter` de 80 × 8; `range` de 100 × 4 con botón de 18; color de 22, redondo; casillas de 16. Un `input` sin `type`, y los de archivo y envío, llevan el aspecto del navegador.
- Una tabla que abre la nota queda pegada al título en lectura; editando deja un renglón vacío de 20,8 px antes.

Límites propios: un `iframe` es una caja de su tamaño (300 × 150 si no lo dice) con la dirección, que se abre en el navegador; Obsidian muestra la página. Los controles solo se dibujan: no se escribe ni se elige en ellos (en Obsidian tampoco se guarda lo que se pone). No valen su `style`, `size` ni `cols`. `pre` usa la letra de código de 14 px y no de 16. Dentro de una celda, `details` está siempre abierto y una tabla anidada se ve como renglones.

### 6.13 Notas al pie

Las líneas sangradas que siguen a una definición son parte de ella: 14 px y renglón de 21 px. En lectura, un título después de una definición queda a 16 px y no a 40 px.

### 6.14 Teclado: cursores, Enter y deshacer

Medido con las mismas teclas en las dos apps (`xdotool`, unas 100 combinaciones de texto, cursor y tecla).

- **Varios cursores.** Alt+clic agrega un cursor, y sobre uno que ya está lo quita; arrastrando, agrega una selección. Ctrl+Alt+↑/↓ agrega uno en el renglón de arriba o de abajo de cada uno. Escape deja el principal, y con uno solo suelta la selección. Los que se tocan se juntan.
- Cada tecla vale para todos y se deshace de una vez. Con varios, Enter no sigue las listas. Tab, Ctrl+X y Ctrl+Mayús+K valen una vez por renglón.
- Copiar junta las selecciones con saltos de línea, o los renglones enteros si no hay ninguna. Al pegar tantos renglones como cursores, va uno a cada uno.
- Los comandos «Añadir cursor encima/debajo» cuentan letras desde el comienzo del renglón vecino, aunque sea más corto: pueden caer en el siguiente. Se copia tal cual.
- **Cursor:** 1 px, alto 20, `--caret-color`, y también se ve en la punta de una selección. Parpadea cada 1200 ms, la mitad apagado.
- **Deshacer** junta lo escrito o borrado con menos de 500 ms entre teclas, si el cursor no se movió. Enter y pegar empiezan un paso nuevo, y lo que se escribe enseguida va con ellos.
- **Enter** se lleva el espacio que sigue al cursor, salvo en código, citas y renglones con sangría. En el texto que sigue a un ítem, con la misma sangría que él, empieza otro ítem; si ese renglón está vacío, le saca la sangría.
- **↑ y ↓** entre un ítem y otro renglón: la columna se cuenta desde donde empieza el texto de cada uno, después de la viñeta y la casilla. Bien a la izquierda, el cursor queda antes de las marcas ocultas (al bajar a un título, después de los `#`). Re Pág y Av Pág no lo hacen.
- Diferencias abiertas: dentro de una cita el texto de un ítem no empieza otro, y al borrar un renglón junto a una lista el cursor puede caer una letra al costado.

### 6.15 Listas con otro tamaño de texto (medido a 13, 16, 20 y 26 px)

Todo crece con el texto (`em` = tamaño / 16): sangría 36 em, margen vertical de cada ítem 1,2 em, lugar de la marca 12 em, viñeta 4,8 em. La casilla mide 16 em, con márgenes fijos de 11,33 y 3,33 px.

Leyendo, el margen de una lista es de 30,28 em, y de 36 em si está dentro de otra **del mismo tipo** (con números o con viñetas) a cualquier profundidad.

### 6.16 Saltos dentro de una nota

- **Editando:** el cursor va al comienzo y el destino queda en el medio de la vista; si es más alto que ella, queda en el medio su primer renglón. Un enlace a un título ilumina toda la sección hasta el próximo título del mismo nivel o mayor; uno a un bloque, el bloque; a una nota al pie, su definición; el esquema, solo el título; la búsqueda, el renglón.
- El resaltado es `--highlight-background` con radio 4, del alto de las letras (no del renglón) y sin los renglones vacíos. No se apaga solo: dura hasta el próximo clic en la nota o Escape, y acompaña lo que se escribe.
- **Leyendo:** el bloque queda arriba de todo y se ilumina entero 3 s, con 0,25 s de entrada y de salida. Las notas al pie van al medio.

### 6.17 Selección y copia

- Leyendo se puede seleccionar arrastrando, con doble y triple clic, y copiar; se copia el texto sin las marcas. Arrastrar cerca del borde desplaza la nota.
- Sin selección, `Ctrl+C` y `Ctrl+X` toman el renglón entero, y pegarlo lo pone encima del actual. Pegar una dirección sobre una selección arma el enlace.
- `Ctrl+]` y `Ctrl+[` cambian la sangría; `Ctrl+Mayús+K` borra el renglón.

### 6.18 Usos de las notas al pie

- `^[texto]` define y usa a la vez, y se numera con las demás. El segundo uso de la misma nota se escribe `[1-1]`, y cada uno tiene su `↩︎` al final. Uno sin definición muestra solo su nombre, sin corchetes.
- Letras de 12,8 px subidas 0,28 em editando; de 13,33 px subidas 0,37 em leyendo.

### 6.19 Título de la nota

`letter-spacing` de −0,015 em. GPUI no lo tiene, así que `assets/fonts/inter/Inter-Title.ttf` es la misma negrita con ese espacio en los avances (`tools/fonts/track.rs`).
