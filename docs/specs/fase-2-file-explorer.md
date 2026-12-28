# Fase 2: Vault y File Explorer — Especificación Técnica

> **Evidencia `rea`**: Extraída de `/usr/lib/obsidian/obsidian.asar` (Obsidian `1.15.1`, SHA-256 `42bf7f34782752f159d63c17ac6bac4ad01dd55709578f9879f76f8295abb2eb`): `app.css` y `app.js`.
> **Regla de implementación**: Todo código Rust/GPUI de `rustdian` es 100% original. Las medidas, tokens, íconos SVG y comportamientos de UI siguen exactamente esta especificación.

---

## 1. Jerarquía DOM y Estructura Visual (`.workspace-leaf-content[data-type="file-explorer"]`)

Dentro de `.workspace-split.mod-left-split`, cuando la pestaña activa es `Explorador de archivos` (`LeftSidebarTab::Files`), la jerarquía de Obsidian es:

```text
.workspace-leaf-content[data-type="file-explorer"]
├── .nav-header
│   └── .nav-buttons-container
│       ├── .nav-action-button ("Nueva nota" -> lucide-edit)
│       ├── .nav-action-button ("Nueva carpeta" -> lucide-folder-plus)
│       ├── .nav-action-button ("Cambiar orden de clasificación" -> lucide-sort-asc)
│       ├── .nav-action-button ("Mostrar archivo activo" -> lucide-gallery-vertical)
│       └── .nav-action-button ("Colapsar todo" / "Expandir todo" -> lucide-chevrons-down-up / lucide-chevrons-up-down)
└── .nav-files-container (flex-grow: 1; overflow-y: auto; overflow-x: hidden)
    └── .nav-folder.mod-root (título oculto)
        └── .nav-folder-children (sin margen/guía en raíz)
            ├── .tree-item.nav-folder [.is-collapsed]
            │   ├── .tree-item-self.nav-folder-title.mod-collapsible.is-clickable [.is-being-renamed | .has-active-menu]
            │   │   ├── .tree-item-icon.collapse-icon [.is-collapsed]
            │   │   │   └── svg.right-triangle (10x10px, stroke-width 4px, rotada -90deg si colapsada)
            │   │   └── .tree-item-inner.nav-folder-title-content
            │   └── .tree-item-children.nav-folder-children
            │       └── (hijos recursivos: subcarpetas y archivos .md)
            └── .tree-item.nav-file
                └── .tree-item-self.nav-file-title.is-clickable [.is-active | .is-selected | .is-being-renamed | .has-active-menu]
                    └── .tree-item-inner.nav-file-title-content
```

---

## 2. Medidas, Espaciado, Indentación y Colores Exactos (`app.css`)

### 2.1 Barra superior (`.nav-header` y `.nav-buttons-container`)
| Selector / Variable | Valor exacto (`app.css`) | Equivalente en `rustdian` |
|---|---|---|
| `.nav-header` padding | `var(--size-4-2)` (`8px`) | `p(theme.spacing.size_4_2)` |
| `.nav-buttons-container` | `display: flex; justify-content: center; gap: var(--size-2-1)` (`2px`) | `flex_row`, `justify_center`, `gap(px(2.0))` |
| `.nav-action-button` | botón `26px x 26px`, `border-radius: 4px`, ícono `16px` (`--icon-s`) | `size(px(26.0))`, `rounded(clickable_icon_radius)` |
| `.nav-action-button.is-active` | `color: var(--icon-color-focused); background-color: var(--background-modifier-hover)` | Estado activo para *Auto-reveal* o menú abierto |

### 2.2 Contenedor del árbol (`.nav-files-container`)
| Propiedad | Valor exacto (`app.css`) |
|---|---|
| `flex-grow` | `1` (con `min-h: 0` en GPUI) |
| `overflow-y` / `overflow-x` | `auto` / `hidden` |
| `padding` | `4px 12px 24px 12px` (`--size-4-1 --size-4-3 --size-4-6 --size-4-3`) |

### 2.3 Ítems del árbol (`.tree-item-self`, `.nav-folder-title`, `.nav-file-title`)
| Variable CSS | Valor exacto (`app.css`) | Dark | Light |
|---|---|---|---|
| `--nav-item-size` | `var(--font-ui-small)` | `13px` | `13px` |
| `--nav-item-radius` | `var(--radius-m)` | `8px` | `8px` |
| `--nav-item-padding` | `4px 8px 4px 24px` (`--size-4-1 --size-4-2 --size-4-1 --size-4-6`) | igual | igual |
| `--nav-item-margin-bottom` | `2px` (`--size-2-1`) | igual | igual |
| `line-height` | `var(--line-height-tight)` (`1.3`) | igual | igual |
| `--nav-item-color` | `var(--text-muted)` | `#B3B3B3` | `#5C5C5C` |
| `--nav-item-color-hover` | `var(--text-normal)` | `#DADADA` | `#222222` |
| `--nav-item-color-active` | `var(--text-normal)` | `#DADADA` | `#222222` |
| `--nav-item-background-hover` | `var(--background-modifier-hover)` | `rgba(255,255,255,0.067)` | `rgba(0,0,0,0.067)` |
| `--nav-item-background-active` | `var(--background-modifier-hover)` | `rgba(255,255,255,0.067)` | `rgba(0,0,0,0.067)` |
| `--nav-item-background-selected` | `color-mix(in oklch, var(--color-accent) 15%, transparent)` | `hsla(258°, 88%, 66%, 0.15)` | `hsla(258°, 88%, 66%, 0.15)` |
| `.tree-item-self.has-active-menu` | `box-shadow: 0 0 0 2px var(--background-modifier-border-focus)` | `#555555` | `#BDBDBD` |
| `.tree-item-self.is-being-renamed:focus-within` | `color: var(--nav-item-color-active); box-shadow: 0 0 0 2px var(--interactive-accent)` | Borde `2px` acento | Borde `2px` acento |

### 2.4 Indentación, Guías Verticales e Ícono de Colapso
| Selector / Variable | Valor exacto (`app.css`) |
|---|---|
| `--nav-item-children-margin-start` | `12px` (`--size-4-3`) |
| `--nav-item-children-padding-start` | `4px` (`--size-2-2`) |
| `--nav-indentation-guide-width` | `1px` (`--border-width`) |
| `--nav-indentation-guide-color` | `color-mix(in oklch, var(--mono-100) 12%, transparent)` (`rgba(255,255,255,0.12)` Dark / `rgba(0,0,0,0.12)` Light) |
| `.tree-item-children` | `margin-inline-start: 12px; padding-inline-start: 4px; border-inline-start: 1px solid var(--nav-indentation-guide-color)` |
| `.tree-item-icon.collapse-icon` | Ancho `16px` (`--size-4-4`), ubicado `20px` a la izquierda del texto (dentro de los `24px` de `padding-left`) |
| `.collapse-icon svg.svg-icon` | `10px x 10px`, color `var(--text-faint)`, `right-triangle` apuntando abajo cuando expandido y rotado `-90deg` (apuntando a la derecha) cuando colapsado |

---

## 3. Botones del Encabezado y Opciones de Ordenamiento (`app.js`)

Los 5 botones de `.nav-buttons-container` (extraídos de `nav-files-container` en `app.js`):

1. **Nueva nota (`ObsidianIcon::Edit`)**: Crea un nuevo archivo `.md` sin colisión (`Sin título.md`, `Sin título 1.md`, ...) en la carpeta seleccionada o raíz del vault, lo abre en la pestaña activa y activa el modo de renombrado inline.
2. **Nueva carpeta (`ObsidianIcon::FolderPlus`)**: Crea una nueva carpeta sin colisión (`Sin título`, `Sin título 1`, ...) en la carpeta seleccionada o raíz del vault y activa el modo de renombrado inline.
3. **Cambiar orden de clasificación (`ObsidianIcon::SortAsc`)**: Abre menú desplegable (`.menu`) con las opciones exactas de `Qb` / `Zb` en `app.js` + configuración de carpetas primero:
   - `Nombre de archivo (A a Z)` (`NameAsc`, por defecto)
   - `Nombre de archivo (Z a A)` (`NameDesc`)
   - *(separador)*
   - `Fecha de modificación (más reciente primero)` (`ModifiedDesc`)
   - `Fecha de modificación (más antigua primero)` (`ModifiedAsc`)
   - *(separador)*
   - `Carpetas primero` (toggle con checkmark, activado por defecto)
4. **Mostrar archivo activo (`ObsidianIcon::GalleryVertical`)**: Expande todas las carpetas ancestras del archivo `.md` abierto en la pestaña activa y lo resalta en el árbol.
5. **Colapsar todo / Expandir todo (`ObsidianIcon::ChevronsDownUp` / `ObsidianIcon::ChevronsUpDown`)**: Si hay al menos una carpeta expandida, muestra `ChevronsDownUp` ("Colapsar todo") y colapsa todas; si todas están colapsadas, muestra `ChevronsUpDown` ("Expandir todo") y las expande todas.

---

## 4. Menús Contextuales (`.menu`) y Modal de Confirmación (`.modal`)

### 4.1 Menú contextual de archivo `.md` (clic derecho sobre `.nav-file-title`)
Extraído de `onFileContextMenu` (`app.js`):
- `Abrir en una nueva pestaña` (`ObsidianIcon::FilePlus`)
- `Abrir a la derecha` (`ObsidianIcon::SeparatorVertical`)
- *(separador)*
- `Hacer una copia` (`ObsidianIcon::Files`)
- `Renombrar` (`ObsidianIcon::Pencil`)
- *(separador)*
- `Eliminar` (`ObsidianIcon::Trash2`, estilo `.menu-item.is-warning` en `--background-modifier-error`)

### 4.2 Menú contextual de carpeta (clic derecho sobre `.nav-folder-title`)
- `Nueva nota` (`ObsidianIcon::Edit`)
- `Nueva carpeta` (`ObsidianIcon::FolderPlus`)
- *(separador)*
- `Renombrar` (`ObsidianIcon::Pencil`)
- *(separador)*
- `Eliminar` (`ObsidianIcon::Trash2`, estilo `.menu-item.is-warning`)

### 4.3 Modal de confirmación de borrado (`.modal-container` + `.modal-bg` + `.modal`)
- Fondo atenuado (`.modal-bg`): `rgba(0, 0, 0, 0.5)` cubriendo el viewport completo.
- Tarjeta modal (`.modal`): `max-width: 440px`, `background: var(--background-primary)`, `border: 1px solid var(--background-modifier-border-hover)`, `border-radius: 12px` (`--modal-radius`), `padding: 16px`.
- Título (`.modal-title`): `15px` semibold (`Eliminar archivo` / `Eliminar carpeta`).
- Cuerpo: mensaje claro indicando el elemento a mover a la papelera del sistema (con advertencia si es una carpeta con elementos internos).
- Botones (`.modal-button-container`, alineados a la derecha con `gap: 8px`):
  - `Eliminar` (`button.mod-warning`: fondo `--background-modifier-error`, texto `--text-on-accent`).
  - `Cancelar` (fondo `--interactive-normal`, borde `--background-modifier-border-hover`).

---

## 5. Persistencia de Configuración JSON, Escaneo del Vault y Watcher (`rustdian-core`)

### 5.1 Archivo de configuración JSON local
- Ubicación multiplataforma vía `dirs::config_dir()`:
  - Linux: `~/.config/rustdian/config.json`
  - macOS: `~/Library/Application Support/rustdian/config.json`
  - Windows: `%APPDATA%\rustdian\config.json`
- Esquema JSON (`AppConfig`):
```json
{
  "last_vault": "/ruta/al/vault",
  "recent_vaults": [
    "/ruta/al/vault"
  ],
  "sort_order": "name_asc",
  "folders_first": true
}
```
- Al iniciar `rustdian`:
  - Si `last_vault` existe y es un directorio válido en disco, abre directamente el workspace con ese vault (o el usuario puede cambiar/abrir otro desde el perfil de bóveda inferior o el Starter).
  - Si no hay `last_vault` válido, muestra el Starter (`.starter-screen`) con la lista de `recent_vaults` (si hay) y botones reales conectados al selector de carpetas nativo del SO (`App::prompt_for_paths`).

### 5.2 Escaneo recursivo del árbol (`scan_vault`)
- Recorre recursivamente el directorio raíz del vault.
- **Filtros por defecto**:
  - Ignora `.git` y cualquier archivo o carpeta cuyo nombre comience por `.` (archivos ocultos / `.obsidian`, `.trash`, `.DS_Store`, etc.).
  - Incluye únicamente directorios y archivos con extensión `.md` (insensible a mayúsculas).
- Los títulos de archivo en el árbol se muestran sin la extensión `.md` (igual que Obsidian: `Bienvenido.md` -> `Bienvenido`).
- Ordenamiento insensible a mayúsculas con soporte para `NameAsc`, `NameDesc`, `ModifiedDesc`, `ModifiedAsc`, respetando `folders_first`.

### 5.3 Operaciones CRUD en disco
- **Crear nota**: Crea `<dir>/Sin título.md` (o `Sin título N.md` si existe) con contenido inicial vacío (o nota de bienvenida si es creación de vault nuevo).
- **Crear carpeta**: Crea `<dir>/Sin título` (o `Sin título N`).
- **Renombrar inline**: Valida nombre no vacío y sin separadores de ruta (`/` o `\`); para archivos `.md`, conserva o agrega `.md` automáticamente; rechaza colisiones con un archivo existente; actualiza las pestañas abiertas que apuntan a la ruta renombrada (o hijas si se renombró una carpeta).
- **Duplicar nota**: Crea `<stem> 1.md` (o siguiente índice disponible) copiando el contenido en disco.
- **Eliminar**: Tras confirmación en modal, mueve el archivo o carpeta a la **papelera del sistema** mediante el crate `trash` (Linux FreeDesktop Trash, Windows Recycle Bin, macOS Trash), con fallback seguro o notificación de error si falla; actualiza pestañas abiertas que referenciaban la ruta eliminada.

### 5.4 File Watcher en tiempo real (`notify`)
- Utiliza `notify::RecommendedWatcher` en modo recursivo sobre la raíz del vault.
- Ejecuta el watcher y el debounce (~120 ms) en un hilo de fondo dedicado (`std::thread`), ignorando eventos en rutas ocultas (`.git`, `.obsidian`, etc.).
- Envía una señal liviana por canal a un `cx.spawn` en `AppShell`, que re-escanea el árbol en `cx.background_executor()` y sólo actualiza el estado de UI + `cx.notify()` al finalizar — **cero bloqueo del hilo de renderizado**.

---

## 6. Interacción con Pestañas (Sin Editor Real en Fase 2)

- **Clic izquierdo** sobre un archivo `.md`: lo abre en la **pestaña activa** del grupo de paneles activo (reemplazando su contenido, aunque ya esté abierto en otra; ver `fase-1-app-shell.md` §15).
- **Ctrl+Clic** (Linux/Windows) / **Cmd+Clic** (macOS) o **Clic central (rueda)** sobre un archivo `.md`: lo abre en una **nueva pestaña** del grupo activo.
- **Doble clic o `F2`** sobre el elemento enfocado / menú contextual `Renombrar`: activa el editor inline de nombre (`Enter` confirma, `Escape` cancela).
- Cada pestaña vinculada a un archivo `.md` muestra:
  - Título del archivo (sin `.md`) en la pestaña y en `.view-header`.
  - Conteo real de palabras y caracteres en `.status-bar` leído desde disco.
  - Vista placeholder limpia con la ruta relativa del archivo (el editor Markdown real se implementa en fases posteriores).

---

## 7. Nombres (medido en Obsidian 1.15.1 en ejecución)

- "Nueva nota" y "Hacer una copia" de una nota la abren con el título de la nota en edición y todo seleccionado. "Nueva carpeta" ("Sin nombre") y la copia de una carpeta (plegada) editan el nombre en la fila del explorador. `F2` sobre una nota edita su título. El doble clic en una carpeta no renombra.
- El campo no cambia el aspecto del texto. En el explorador la fila lleva un anillo de 2 px `--interactive-accent`, sin fondo ni borde.
- Confirman `Enter`, `Tab` y `↓` en el título, `Enter` en el explorador, y perder el foco. `Escape` cancela. Un nombre vacío no se confirma con `Enter` y vuelve al anterior al perder el foco; uno con error también.
- El error aparece al escribir, 8 px debajo de la fila o del título: `.tooltip.mod-error` de 200 px de ancho en el explorador y 400 px en el título, fondo `--background-modifier-error`, texto blanco centrado 13/16,9 px, padding 8 12, radio 12, flecha de 10×5, sin animación.

| Caso | Texto | ¿Impide confirmar? |
|---|---|---|
| Contiene `\ / :` (en Windows también `* " < > \| ?`) | El nombre de archivo no puede contener ninguno de los siguientes caracteres: \ / : | Sí |
| Empieza con punto | El nombre de archivo no debe empezar con un punto. | Sí |
| Ya existe | Ya hay un archivo con ese nombre | Sí |
| Contiene `# ^ [ ] \|` | Los enlaces no funcionarán con nombres de archivos que contengan estos caracteres: # ^ [ ] \| | No |

## 8. Orden, revelado, arrastre y adjuntos (medido en Obsidian 1.15.1 en ejecución)

### 8.1 Orden

El botón abre un menú normal donde se hizo clic, sin quedar marcado como activo. Las carpetas van siempre primero y siempre de la A a la Z, aunque se elija otro orden.

Los nombres (sin extensión) se comparan como en `Intl.Collator` con `sensitivity: "base"` y `numeric: true`: espacio, signos, números por su valor («a2» antes que «a10») y letras sin mayúsculas ni acentos, con la ñ después de la n. Vale para todas las listas por nombre.

`Ordenar por nombre de archivo (A-Z)`, `(Z-A)` · separador · `Ordenar por fecha de edición (más reciente)`, `(más antiguo)` · separador · `Creado (nuevo-antiguo)`, `Creado (antiguo-nuevo)`. El elegido lleva tilde.

### 8.2 Mostrar automáticamente el archivo actual

- El cuarto botón es un interruptor. Encendido usa el fondo de hover.
- Al cambiar de nota abre sus carpetas y desplaza la lista lo justo: deja 5,5 px arriba o 2 px abajo.

### 8.3 Arrastre

| Elemento | Medida |
|---|---|
| Fila arrastrada | Fondo de acento `rgb(138,92,245)`, texto blanco |
| Etiqueta | A +5, +5 del puntero. Fondo negro al 0,85, radio 4, `6px 8px`, 13/16,9 px, peso 500, ancho máximo 300 |
| Primera línea | Ícono de archivo o carpeta y el nombre |
| Segunda línea | Opacidad 0,7: `Mover a "Carpeta"`, `Mover a "vault"` en la raíz, `Insertar enlace aquí` sobre una nota |
| Carpeta destino | Todo su bloque con acento al 0,1 y su título en color de acento. La raíz no se marca |
| Carpeta cerrada | Se abre a los 750 ms |

- Soltar en una carpeta mueve el archivo y revisa los enlaces.
- Soltar en una nota en edición escribe `[[Nombre]]` donde está el puntero (`![[foto.png]]` si es un adjunto).
- `Escape` cancela.

### 8.4 Tooltip de las filas

- Aparece después de 1 s, y de inmediato al pasar de una fila a otra. Va 8 px a la derecha de la barra, centrado con la fila.
- Archivo: `Última modificación: 2026-12-23 18:47` y `Creado: 2026-12-23 15:39`, centrados en dos líneas.
- Carpeta: `2 archivos, 1 carpeta`, contando todos los niveles.

### 8.5 Adjuntos

- Se listan las extensiones que Obsidian sabe abrir: `md`, imágenes (`bmp png jpg jpeg gif svg webp avif`), audio (`mp3 wav m4a 3gp flac ogg oga opus`), video (`mp4 webm ogv mov mkv`), `pdf`, `canvas` y `base`. El resto queda oculto.
- La fila muestra el nombre sin extensión y, a la derecha, la extensión en mayúsculas: 9 px, peso 600, `0 4px`, color tenue (apagado en la fila activa).
- Una imagen se abre en una pestaña con ícono, centrada, con margen `12px 12px 32px` y sin pasar el ancho del panel. La barra de estado solo cuenta los enlaces entrantes.
- Audio y video se abren en la misma pestaña que una imagen, y también se ven en notas (`![[…]]`) y en tarjetas («Audio y video»).

#### Audio y video

- **Motor:** la libmpv del sistema, por el crate propio `crates/mpv` (sin otros crates). Dibuja los cuadros en memoria, que es lo que GPUI puede mostrar. Sin libmpv instalada, rustdian no arranca.
- **Diferencia a propósito (pedida por el usuario):** Obsidian muestra los controles de Chromium; rustdian usa unos propios con las piezas de la aplicación.
- Barra de 42 px, como la de Obsidian: reproducir, tiempo, posición, sonido (el volumen aparece al poner el puntero encima), pantalla completa en video y velocidad (0,25× a 2×).
- El video toma su tamaño sin pasar el ancho disponible. La barra va encima, abajo, y mientras se reproduce se va 2,5 s después del último movimiento. Un clic pausa, dos llenan la pantalla.
- Teclas, sobre el último que se usó: espacio o `K`, flechas (5 s y volumen), Inicio, Fin, `M`, `F` y Escape.
- Sigue sonando aunque la nota esté en otra pestaña o el reproductor quede fuera de la vista; termina al cerrar la nota.
- Límites: el mismo archivo dos veces en una nota es un solo reproductor. No hay «Descargar» ni «Pantalla en pantalla». La vista previa al pasar el puntero muestra solo el nombre.

### 8.6 Selección múltiple y teclado (medido el 2026-12-24)

Estado: filas elegidas (en el orden en que se eligieron), fila con foco y ancla (última fila presionada).

| Gesto | Resultado |
|---|---|
| Clic en un archivo | Quita selección y foco, lo abre y el teclado pasa a la nota |
| Clic en el archivo ya abierto | No lo abre otra vez: el explorador toma el teclado y la fila el foco |
| Clic en una carpeta | Quita selección y foco, la abre o cierra; el explorador toma el teclado |
| Clic en el espacio vacío | Quita selección y foco |
| Alt + clic | Suma o quita la fila; al sumarla toma foco y ancla. No abre |
| Shift + clic | Suma del ancla a la fila. Ancla y foco no cambian |
| Ctrl + clic | Pestaña nueva; con Alt además, a la derecha |

Teclas, con el explorador en uso (`file-explorer:open` y su pestaña también se lo dan):

- ↑ ↓ mueven el foco por las filas a la vista, sin dar la vuelta. Sin foco parten del ancla, de la última elegida o del borde. Con Shift suman la anterior y la nueva. Con Ctrl abren el archivo sin salir del explorador.
- Enter y Espacio hacen lo del clic, sin quitar la selección; Ctrl + Enter abre en pestaña nueva.
- → abre una carpeta cerrada, baja a la primera fila de una abierta o abre el archivo. ← cierra una carpeta abierta, sube a la carpeta de una cerrada, cierra la del archivo y le da el foco; en un archivo de la raíz cierra todas.
- Escape quita la selección. F2 cambia el nombre de la fila con foco. Supr borra lo elegido (o la fila con foco), con una pregunta por archivo; después el foco va a la fila anterior o, si no hay, a la siguiente.
- Ctrl + C, X y V copian, cortan (fila al 50 %) y pegan archivos en la carpeta con foco, o en la del archivo con foco. Lo pegado queda elegido.
- Abrir otro archivo por otro camino quita la selección.

Aspecto: fila elegida con `--color-accent` al 15 % y texto normal, igual con el puntero encima. Foco: contorno de 2 px `--background-modifier-border-focus` por fuera de la fila, solo con el explorador en uso.

Clic derecho sobre una de varias filas elegidas: «Nueva carpeta con la selección de (N elementos)», «Mover N elementos a...», «Marcar...» y «Borrar» (pregunta por cada una). El contenido de una carpeta elegida no se cuenta aparte. La carpeta nueva se crea en la carpeta presionada o en la del archivo, y queda con el nombre en edición.

Arrastrar una de varias elegidas las lleva a todas. Etiqueta «2 files and 1 folders» (el original no la traduce) con el ícono `lucide-files`. En una carpeta: si alguna no puede ir ahí, no se acepta. En una nota: «Insertar enlaces aquí», uno por línea. En las pestañas: una pestaña nueva por archivo. En un lienzo: una tarjeta de 400 × 400 por archivo desde el puntero, separadas 45, diez por fila y por nombre, que quedan elegidas; las carpetas aportan sus archivos.

Mover a una carpeta donde el nombre ya existe agrega un número. La pregunta por los enlaces es una sola para todo lo movido.

La papelera de la bóveda (`.trash`) no conserva carpetas: todo queda junto y el segundo con un nombre toma un 2.

Diferencia abierta: al pegar archivos cortados, el original marca los nuevos después de responder la pregunta por los enlaces; rustdian, antes.

Diferencia a propósito: el original deja afuera `Carpeta2.md` cuando también está elegida `Carpeta`, porque compara el comienzo del texto. Rustdian compara carpetas.

## Lienzo (`.canvas`, medido el 2026-12-24)

### Archivo

JSON Canvas: `nodes` (`text`, `file`, `link`, `group`) y `edges`. Una entrada por línea, con tabuladores. Lo que rustdian no conoce se conserva. Un archivo vacío es un lienzo vacío. Uno que no se puede leer muestra el error y no se escribe.

### Vista

- Fondo `--background-primary` con puntos de radio 0,7 px en `--color-base-30`. Separación en unidades del lienzo: 20; 40 con zoom menor que −0,91; 80 menor que −2,16; 160 menor que −3,3.
- Zoom en potencias de dos, entre −4 y 1. Cada cuadro se acerca al destino con `1 − 0,984^ms`. Los botones cambian 0,5. «Reiniciar zoom» vuelve a 0. «Acercar para ajustar» deja 10 % de margen y no pasa de 0.
- Lo que no crece igual que el lienzo se multiplica por `m = 2^(−zoom/2)`: etiquetas, grosor de líneas, flechas y puntos para conectar.
- Con zoom menor que −1,7 no se ven las etiquetas de las tarjetas, y las de texto y notas muestran un ícono al 40 % o el nombre a 32 px, sobre el color al 10 %.

### Tarjetas

- Borde de 1 px `#7e7e7e` (oscuro) o `#c0c0c0` (claro), radio 8, fondo primario, sombra `0 .5px 1px .5px rgba(0,0,0,.1)`.
- Con color: borde de 2 px al 70 % y fondo al 7 %. Colores 1 a 6: rojo, naranja, amarillo, verde, cian y violeta; también `#rrggbb`.
- Elegida: borde y contorno de 2 px con el acento, o con su color si tiene.
- Texto de la tarjeta: vista de lectura con 16 px a los lados y arriba y abajo entre el 10 % del alto menos 3 y 16 px. Al editar, la vista en vivo.
- Etiqueta de nota o medio: 15 px, `--text-faint`, 4 px encima. Las notas van sin extensión.
- Grupo: sin fondo propio, su color al 7 % (gris si no tiene). Etiqueta de 22,5 px con relleno 4 × 8 y radio 4; con color va llena y el texto es negro o blanco según convenga.
- Imagen: ocupa la tarjeta, que toma su proporción.

### Líneas

- Salen 7 px del lado, curva de Bézier con los controles a la mitad de la distancia entre las puntas (entre 70 y 150 px) y llegan 7 px antes. Grosor `2·m`; con el puntero encima o elegida, `5,5·m` y un halo de `24·m` al 10 %, en 100 ms.
- Flecha: triángulo `0,0 6,5 10,4 −6,5 10,4`.
- Etiqueta en la mitad de la curva: 20 px, fondo primario, relleno de 6, radio 4 y hasta 17 em de ancho.

### Controles

- Derecha, a 8 px del borde: grupos de botones de 32 px con ícono de 16, separados 8: ajustes; acercar, reiniciar, ajustar y alejar; deshacer y rehacer; ayuda.
- Abajo al centro, a 16 px: tarjeta, nota y medio, de 48 px con ícono de 32. Se arrastran al lienzo o se presionan para agregar en el centro. Encima, el ícono sube 6 px en 90 ms.
- Menú de lo elegido: 34 px de alto, botones de 32 × 28, centrado 10 px encima (30 si hay etiqueta, 35 en un grupo). Eliminar, color, acercar y, según lo elegido: editar, crear grupo, alinear, dirección de línea, quitar etiqueta.
- Colores: ocho círculos de 24 px, 5 px debajo del menú.

### Manejo

- Presionar elige; Shift suma o quita. Arrastrar en el fondo elige lo que toca (los grupos, solo si quedan enteros). Con Ctrl crea una tarjeta de ese tamaño.
- Arrastrar una tarjeta mueve lo elegido y lo que está dentro de los grupos. Shift limita a un eje, Ctrl clona, Alt no ajusta. Se ajusta a la cuadrícula y a objetos a menos de 15 px, con guías.
- Bordes y esquinas cambian el tamaño, 50 px como mínimo. En el medio de cada lado aparece un punto de 20 px que empieza una línea. Al soltarla en el vacío ofrece «Agregar tarjeta» y «Agregar nota desde la bóveda».
- Doble clic en el fondo: tarjeta de 250 × 60, ya en edición. En una tarjeta: editarla. Las notas y grupos nuevos miden 400 × 400.
- Rueda: mover; con Shift, a los costados; con Ctrl o Espacio, zoom de `−delta/300` hacia el puntero. Botón del medio, derecho o Espacio: mover arrastrando.
- Teclas: flechas (una separación, cinco con Shift), Supr o Retroceso, Escape, Ctrl+A, Ctrl+Z, Ctrl+Y o Ctrl+Shift+Z, Ctrl+C, X y V, Shift+1 y Shift+2.

### Uso de las tarjetas (medido con mouse y teclado reales)

- El primer clic solo elige. Desde ahí, los vínculos, tareas, avisos, notas al pie, etiquetas y el botón de copiar responden como en lectura. Ctrl + clic y el botón del medio abren en otra pestaña.
- Un clic más sobre el texto, el código o el espacio vacío empieza a editar en ese punto: 150 ms después sobre el texto y 10 ms en lo demás. No ocurre sobre vínculos, botones, propiedades ni el título.
- El título y las propiedades de una nota se editan sin entrar en edición. Escape en una fila la deja con el teclado; en una nota pasa al texto. La lista de nombres conserva su tamaño aunque el lienzo esté más chico.
- El texto deja siempre 12 px a la derecha para la barra de desplazamiento.
- La rueda desplaza la tarjeta elegida o en edición, y mueve el lienzo sobre las demás.
- La nota de la tarjeta elegida es el archivo activo para los paneles, la barra de estado y el explorador.
- Una sección que no existe se avisa dentro de la tarjeta. Una nota que no existe ofrece crearla o elegir otra.
- Títulos y etiquetas actúan como su tarjeta. La etiqueta de una línea, los bordes de una tarjeta y sus puntos no tienen menú. Escape cierra el menú y suelta lo elegido.

### Agregar, soltar y pegar

- Tamaños: texto 250 × 60, archivo 400 × 400, video de YouTube 640 × 360.
- Archivos soltados: la esquina en el puntero, 45 px entre uno y otro, filas de diez, sin quedar elegidos. Los de afuera se copian a la carpeta de adjuntos y las carpetas a la raíz; los de la bóveda no se duplican.
- Pegar va al centro de la vista: imagen con la esquina ahí, dirección como tarjeta web, texto como tarjeta de texto.
- «Convertir a archivo…» propone `Untitled`. «Agregar página web» pide «Ingrese la URL» y marca en rojo una inválida.
- Acotar una nota a un bloque sin identificador le escribe uno de seis caracteres.

### Reglas de movimiento

- La primera flecha lleva a la próxima línea de la cuadrícula y las siguientes avanzan una separación.
- Doble clic en un borde ajusta el tamaño al contenido.
- Las franjas de los bordes miden 20 px por `m`. El marco de varias elegidas sobresale 10 px.
- Lo elegido queda a la vista con una separación de cuadrícula como margen.

### Selector de color

249 × 46 px, círculos de 24 px y anillo de 2 px. El último abre el color propio.

### Ajustes

Ubicación de los lienzos nuevos (tres opciones y carpeta), rueda (Panear o Ampliar), Ctrl + arrastre (seis opciones), etiquetas (Siempre, Al ponerse encima, Nunca), ajuste a cuadrícula y a objetos, y límite de zoom del contenido (−0,7 a 2,4 en pasos de 0,01). Con «Ampliar», la rueda acerca y Ctrl la vuelve a mover.

### El resto de la aplicación

- Búsqueda: solo el texto de las tarjetas de texto. Un lienzo cuenta como vínculo entrante y aparece en el grafo.
- Cambiar el nombre de un archivo o encabezado actualiza los lienzos que lo usan, también como fondo de grupo.
- Comandos: crear lienzo, saltar a un grupo y convertir a archivo.

### Diferencias

A propósito: en solo lectura las flechas no mueven tarjetas. Convertir a archivo conserva el identificador.

Límites: las páginas web muestran su dirección. Faltan «Exportar como imagen», «Abrir en una nueva ventana» y «Recargar página». No se reciben textos ni direcciones arrastrados desde otros programas. Una coincidencia de búsqueda no parpadea dentro de la tarjeta. Las imágenes de una tarjeta no abren el visor.

## PDF (medido el 2026-12-24)

Biblioteca: `hayro` 0.10 (Rust puro, Apache-2.0 o MIT). Dibuja las hojas y entrega cada letra con su posición.

### Barra

- 39 px: relleno 4 × 12, borde inferior de 1 px `--background-modifier-border`, separación 4.
- Botones de 28 × 24 con ícono de 16, desde la izquierda: barra lateral (`layout-list`, con acento si está abierta), sus opciones (`chevron-down`), espacio de 12, alejar, divisor de 1 × 16, acercar, opciones de pantalla (`chevron-down`), espacio de 12, casilla de página y total.
- Casilla: 57,4 × 30, número a la derecha. El clic elige todo. Se aplica con Enter o al salir. Un número fuera de rango vuelve al anterior. Texto: «de 5»; si las hojas tienen nombre propio, «(1 de 5)».
- Menú de la barra lateral: Miniaturas, Tabla de contenidos (deshabilitada si no hay) y Mostrar página en la tabla de contenidos. La opción activa lleva tilde y cierra la barra.
- Menú de pantalla: Ajustar al ancho, Ajustar al alto; Página única, Dos páginas (impar), Dos páginas (par); Adaptar al tema.

### Hojas

- Escala 1 = 96/72 px por punto. Entre 0,1 y 10. Al abrir, ajustada al ancho.
- Marco transparente de `4 × escala × 96/72` px (sin decimales) y contorno de 1 px `--background-modifier-border` (oscuro) o sombra (claro). Con dos páginas no hay marco: 4 px entre hojas y entre filas.
- Acercar: `ceil(escala × 1,1 × 10) / 10`. Alejar: `floor(escala / 1,1 × 10) / 10`. Conserva el centro. Un clic de rueda con Ctrl son cuatro pasos hacia el puntero.
- La página actual es la más visible.
- Teclado: flechas verticales 40 px, AvPág y RePág el alto menos un margen, Inicio y Fin. Izquierda y derecha cambian de página solo si está ajustada al ancho o al alto.
- «Adaptar al tema»: fondo `--background-primary` y colores invertidos en el tema oscuro. Vale para todos los PDF.
- Se recuerdan por archivo la página, la posición, el zoom, la barra lateral y las dos páginas.

### Barra lateral

- 140 px, se cambia de ancho con el borde derecho, entra en 275 ms con `cubic-bezier(0, .55, .45, 1)`.
- Miniaturas: 98 px de ancho, marco de 8, separación 4, relleno 12. Número abajo a la derecha: 12 px, `--background-secondary`, radio 3. La actual y la del puntero llevan el marco `--background-modifier-hover`.
- Índice: el árbol común, cerrado al abrir, con el número de hoja a la derecha.
- Menús: «Copiar enlace a la página N» y «Copiar enlace a “título”» (`#page=3&offset=72,780`).

### Texto y vínculos

- Selección: acento al 20 %. Menú: Copiar, Copiar como una cita (`> texto`, línea vacía y vínculo) y Copiar enlace a esta selección. Vínculo: `[[archivo.pdf#page=1&selection=8,7,10,46|archivo, página 1]]`; los números son renglón y letra del comienzo y del final.
- Vínculo interno o web: con el puntero encima, acento al 10 %. El interno lleva a su destino y el web abre el navegador.
- Al abrir con `#page=`, va a esa hoja; con `selection=` marca el texto, a 50 px del borde superior. Escape o un clic quitan la marca.

### Búsqueda (Ctrl+F)

- Fila de 43 px debajo de la barra, contra la derecha: resultado en cursiva («1 de 100 coincidencias»), campo de 300 px con «Coincidir mayúsculas y minúsculas», anterior, siguiente, ajustes, divisor y cerrar.
- Ajustes: panel de 200 px con Resaltar todo, Coincidir diacríticos y Palabras enteras.
- Busca 250 ms después de escribir. Enter y F3 siguen, con Shift vuelven, y al final da la vuelta. Actual: acento al 20 % con 2 px de contorno; las demás, amarillo. Sin resultados el campo va en rojo.

### Protegidos

Candado, «Este archivo PDF está protegido por contraseña», «Ingrese la contraseña debajo» y el campo. Una equivocada dice «Contraseña inválida».

### En una nota

`![[archivo.pdf]]`: la vista completa, con borde y sin marco en las hojas, del alto de una hoja o el de `&height=`. A la derecha de la barra, un menú con las acciones del vínculo.

## Bases

Medidas en Obsidian 1.15.1. El motor está en `crates/rustdian-app/src/bases/`; `answers.txt` guarda unas 590 fórmulas con lo que contesta el original, y una prueba las compara todas.

- **Archivo:** `filters` (texto, `and`, `or`, `not`), `formulas`, `properties` (`displayName`) y `views` (`order`, `sort`, `groupBy`, `limit`, `columnSize`, `filters`).
- **Fórmulas:** operadores, texto, números, listas, objetos, fechas, duraciones, vínculos, archivos y expresiones regulares, con `map`, `filter` y `reduce`. Los errores dicen lo mismo que en el original. Una fórmula mal escrita queda vacía.
- **Orden:** natural, sin mayúsculas ni acentos; lo vacío va al final en los dos sentidos. Sin `sort`, por nombre.
- **Barra:** 40 px con línea abajo. Botones de 24,9 px, radio 5 px, texto de 13 px; el contador, de 12 px. «Ordenar», «Grupo» y «Filtrar» van en color de acento si la vista los usa.
- **Tabla:** encabezado fijo y filas de 30 px, texto de 13,125 px, 8 px a cada lado. Una columna mide lo que su contenido, entre 40 y 300 px; la última ocupa lo que sobra.
- **Grupos:** título de 30 px sobre `--background-primary-alt`, 10 px más arriba salvo el primero; propiedad en 12 px y valor en negrita. Lo vacío es «Ninguno».
- **Celdas:** una propiedad se ve según su tipo; en un archivo que no es una nota, la celda lleva `--background-primary-alt`. Los errores de una fórmula van en rojo de 12 px con un triángulo.

- **Guardar:** cada cambio vuelve a leer el archivo y toca solo lo suyo; el resto queda como estaba. Claves en el orden del original: `filters`, `formulas`, `summaries`, `properties`, `views`; en una vista, `type`, `name`, `filters`, `groupBy`, `groupOrder`, `order`, `sort`, `limit`, `summaries` y lo demás.
- **Paneles:** 4 px bajo su botón, radio 8 px, borde `--background-modifier-border-hover`, fondo `--background-secondary`. Botón encendido mientras está abierto. Listas con buscador, filas de 24,9 px; las propiedades que se ven van primero y las otras, apagadas.
- **Filtros:** «Todas las vistas» (plegada) y «Esta vista». Cada regla tiene propiedad, prueba y valor, o la fórmula escrita con el botón `</>`. Una vista sin filtros abre con una regla vacía, que no se guarda.
- **Encabezado:** clic ordena (ascendente, descendente, nada); arrastrar mueve la columna; el borde derecho cambia su ancho; clic derecho abre su menú.
- **Editar:** clic en una celda la edita, con marco de acento de 2 px; Entrar guarda y baja, Tab va al lado, Escape deja lo que había. Flechas para moverse, Espacio marca, Supr vacía. Un archivo que no es una nota no se edita.
- **Buscar:** fila de 39 px bajo la barra; todas las palabras tienen que estar en alguna columna, sin mayúsculas ni acentos.
- **Nuevo:** crea la nota con lo que pide la plantilla (`newItemTemplate`), la carpeta (`newItemFolder`) o los filtros, y la abre en un panel de 452 px con el título para escribir.
- **Resúmenes:** fila al pie, y otra en cada grupo. «Average» cuenta los vacíos como cero, como el original. Un grupo sin ningún valor dice «Sin valor».
- **Tarjetas:** 12 px de margen y de separación, tantas por fila como entren con `cardSize`, radio 8 px, título de 15 px y 48 px por propiedad; la imagen mide el ancho por `imageAspectRatio`.
- **Lista:** filas de 21,75 px, con viñeta, número o nada; los valores van seguidos con `separator` o debajo con `indentProperties`.

Dentro de una nota: `![[x.base]]`, `![[x.base#Vista]]` y los bloques de código `base` se dibujan enteros, sin alto máximo, en lectura y en vista en vivo. Barra de 40 sin línea debajo, texto de 14, borde de 1 alrededor de la tabla (la lista no lo lleva). `this` es la nota que la muestra. El nombre de la vista y la cantidad se acortan con «…» si no entran. Lo que se cambia en un bloque se escribe en la nota. En vivo, `</>` selecciona el código.

Límites propios: mapas y tableros (`kanban`) se ven como tabla. No se crean resúmenes propios («Añadir resumen») y los que traiga el archivo no se calculan. Las reglas y los órdenes no se arrastran para cambiar su lugar. La misma base dos veces en una nota comparte su celda elegida y su búsqueda. `html()` muestra solo su texto y `icon()`, solo el nombre. Si una propiedad mezcla tipos en el vault, el icono del encabezado puede ser otro.
