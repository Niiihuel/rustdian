# Especificación Fase 1: App Shell y Layout

## Evidencia y origen (`rea`)

- **Artefacto inspeccionado**: `/usr/lib/obsidian/obsidian.asar` (Obsidian `1.15.1`, SHA-256 `42bf7f34782752f159d63c17ac6bac4ad01dd55709578f9879f76f8295abb2eb`)
- **Fuentes analizadas**: `app.css` (SHA-256 `1bca212a6bd589fbfbbb8db28b6274524e79de8d20a455e3b25ad69b358e4895`) y `app.js` (SHA-256 `31c39502ad7ca49b003ea3fb2fef5889b00160c0290e548e3cc5c6506b8c4d31`).

---

## 1. Jerarquía DOM principal de Obsidian

```text
body.is-frameless.is-hidden-frameless.show-ribbon
├── .titlebar                                    (fixed top, frameless window controls + drag region)
│   └── .titlebar-inner
│       ├── .titlebar-button-container.mod-left  (back/forward en macOS / logo en modo clásico)
│       ├── .titlebar-text                       (display:none en modo hidden-frameless)
│       └── .titlebar-button-container.mod-right (minimize, maximize/restore, close en Win/Linux)
├── .app-container                               (display:flex; flex-direction:column; 100%x100%)
│   └── .horizontal-main-container               (display:flex; flex:1 0 0; overflow:hidden)
│       └── .workspace                           (display:flex; width:100%; height:100%)
│           ├── .workspace-ribbon.mod-primary    (ribbon izquierdo fijo 44px; toggle arriba)
│           │   ├── .sidebar-toggle-button.mod-left
│           │   ├── .side-dock-actions           (acciones principales del vault)
│           │   └── .side-dock-settings          (vault switcher, ayuda, ajustes abajo)
│           ├── .workspace-split.mod-left-split  (sidebar izquierda colapsable + redimensionable)
│           │   ├── .workspace-tabs.mod-top
│           │   │   ├── .workspace-tab-header-container (header 40px con tabs de sidebar)
│           │   │   └── .workspace-tab-container        (contenido de la sidebar izquierda)
│           │   └── .workspace-leaf-resize-handle       (divisor derecho 1px / hover 3px)
│           ├── .workspace-split.mod-root        (área central: árbol recursivo de splits y tabs)
│           │   └── .workspace-split.mod-vertical / .mod-horizontal
│           │       └── .workspace-tabs
│           │           ├── .workspace-tab-header-container (altura 40px)
│           │           │   ├── .workspace-tab-header-container-inner
│           │           │   │   └── .workspace-tab-header (.is-active)
│           │           │   │       └── .workspace-tab-header-inner (icon, title, close)
│           │           │   ├── .workspace-tab-header-new-tab (+)
│           │           │   ├── .workspace-tab-header-spacer (área arrastrable de ventana)
│           │           │   └── .workspace-tab-header-tab-list / acciones de split
│           │           └── .workspace-tab-container -> .workspace-leaf -> .view-content
│           └── .workspace-split.mod-right-split (sidebar derecha colapsable + redimensionable)
│               ├── .workspace-leaf-resize-handle       (divisor izquierdo 1px / hover 3px)
│               └── .workspace-tabs.mod-top
└── .status-bar                                  (anclada abajo a la derecha, borde top+left)
    └── .status-bar-item (.mod-clickable)
```

---

## 2. Medidas exactas, bordes y estados por componente

### 2.1 `.app-container` y `.horizontal-main-container`
- `.app-container`: `display: flex; flex-direction: column; width: 100%; height: 100%`.
- `.horizontal-main-container`: `display: flex; flex: 1 0 0; width: 100%; overflow: hidden`.

### 2.2 `.titlebar` (Frameless / Custom Titlebar)
- En modo frameless integrado (`body.is-frameless.is-hidden-frameless`):
  - Altura de franja superior unificada con la barra de pestañas: `var(--header-height)` (`40px`; `.titlebar` ocupa `calc(var(--header-height) - 1px)` = `39px` sobre la línea inferior `1px` de `--tab-outline-color`).
  - En modo barra dedicada clásica: `--titlebar-height: 30px`.
  - Fondo: `--titlebar-background` = `--background-secondary` (`#282828` Dark / `#F6F6F6` Light).
  - Borde inferior: `--tab-outline-width: 1px` sólido `--tab-outline-color` (`--divider-color`: `#333333` Dark / `#E4E4E4` Light).
- Controles de ventana (`.titlebar-button-container.mod-right` en Windows y Linux):
  - Botones: `minimize` (`12x12` SVG `window-minimize`), `maximize/restore` (`12x12` SVG `window-maximize` / `window-restore`), `close` (`12x12` SVG `window-close`).
  - Padding por botón: `0 16px`, altura `100%`, `display: flex; align-items: center`.
  - Hover normal (`minimize`, `maximize`): `background-color: var(--background-modifier-hover)`.
  - Hover cerrar (`.titlebar-button.mod-close:hover`): `background-color: var(--background-modifier-error)` (`#FB464C` Dark / `#E93147` Light), ícono `#FFFFFF`.
  - Región arrastrable: toda el área libre de la barra superior (`WindowControlArea::Drag`), excluyendo botones y pestañas.

### 2.3 `.workspace-ribbon` (Ribbon izquierdo fijo)
- Ancho fijo: `--ribbon-width: 44px` (`flex: 0 0 44px`).
- Padding interno: `--ribbon-padding: 8px 4px 12px` (`var(--size-4-2) var(--size-4-1) var(--size-4-3)`).
- Gap vertical entre acciones: `var(--size-4-1)` (`4px`).
- Fondo:
  - Expandido: `--ribbon-background` (`--background-secondary`: `#282828` Dark / `#F6F6F6` Light).
  - Sidebar izquierda colapsada (`.workspace-ribbon.mod-primary.is-collapsed`): `--ribbon-background-collapsed` (`--background-primary`: `#1C1C1C` Dark / `#FFFFFF` Light).
- Borde derecho (`border-inline-end`): `--divider-width` (`1px`) sólido `--divider-color`.
- Encabezado superior del ribbon (`.workspace-ribbon.mod-primary:before`): altura `--header-height` (`40px`), fondo `--titlebar-background`, borde inferior `1px solid --tab-outline-color`, aloja `.sidebar-toggle-button.mod-left` centrado.
- Grupos internos:
  - `.side-dock-actions`: acciones superiores (ej. Quick Switcher / Buscar, Grafo, Nota diaria, Command Palette, Alternar tema).
  - `.side-dock-settings`: anclado abajo (`margin-top: auto`): Vault switcher (`vault`), Ayuda (`help`), Ajustes (`settings`).
- Botones de ícono (`.clickable-icon`):
  - Tamaño de ícono: `--icon-l` (`18px`) o `--icon-m` (`16px`), color `--icon-color` (`--text-muted`), opacidad `0.85`.
  - Radio: `--clickable-icon-radius` (`4px` / `--radius-s`).
  - Hover: `background-color: var(--background-modifier-hover)`, color `--icon-color-focused` (`--text-normal`), opacidad `1.0`.
  - Tooltip (`.tooltip`): fondo `--background-modifier-message` (`rgba(0, 0, 0, 0.90)`), texto `#FAFAFA`, `font-size: 13px` (`--font-ui-small`), `padding: 8px 12px` (`--size-4-2 --size-4-3`), `border-radius: 12px` (`--radius-l`), `max-width: 300px`.

### 2.4 `.workspace-split.mod-left-split` y `.mod-right-split` (Sidebars)
- Clase `WorkspaceSidedock` (`Ro` en `app.js`):
  - Ancho por defecto: **`300px`** (`this.size = 300`).
  - Ancho mínimo al redimensionar: **`200px`** (`u4 = 200`).
  - Umbral de auto-colapso al arrastrar: **`< 50px`** (colapsa automáticamente).
  - Ancho máximo: **`80%`** del ancho del workspace (`Math.clamp(d, 200, Math.max(200, workspaceWidth * 0.8))`).
- Fondo de paneles laterales: `--background-secondary` (`#282828` Dark / `#F6F6F6` Light).
- Barra superior de cada sidebar (`.workspace-tab-header-container`): altura `--header-height` (`40px`), fondo `--titlebar-background`, borde inferior `1px solid --divider-color`.
  - Tabs de sidebar: solo ícono (`--sidebar-tab-text-display: none`), padding horizontal, radio `--radius-s` (`4px`), activo con fondo `--background-modifier-hover` y color `--text-normal`.
- Colapso:
  - Botón superior izquierdo (`.sidebar-toggle-button.mod-left`) y botón superior derecho (`.sidebar-toggle-button.mod-right`, en la franja superior a la izquierda de los controles de ventana).
  - Atajos de teclado implementados en `rustdian`:
    - Alternar sidebar izquierda: `Ctrl+Shift+B` / `Cmd+Shift+B` y `Ctrl+B` / `Cmd+B`.
    - Alternar sidebar derecha: `Ctrl+Alt+B` / `Cmd+Alt+B` y `Ctrl+Shift+R` / `Cmd+Shift+R`.

### 2.5 `.workspace-leaf-resize-handle` (Divisores redimensionables)
- Grosor en reposo: `--divider-width: 1px`, color `--divider-color` (`#333333` Dark / `#E4E4E4` Light).
- Área interactiva / hover: `--divider-width-hover: 3px` (hit target cómodo de `5px` visualizando la línea `1px` en reposo y `3px` en hover/drag).
- Color hover / activo arrastrando: `--divider-color-hover` = `--interactive-accent` (`hsl(258, 88%, 66%)` Dark / `hsl(257, 88.88%, 70.95%)` Light).
- Cursores: `col-resize` para divisores verticales (sidebars y split vertical) y `row-resize` para split horizontal.

### 2.6 `.workspace-split.mod-root`, `.workspace-tabs` y `.workspace-tab-header`
- `.workspace-split.mod-root`: fondo `--background-primary` (`#1C1C1C` Dark / `#FFFFFF` Light), árbol recursivo de:
  - `SplitNode::Tabs(PaneGroup)` (hoja con sus propias pestañas).
  - `SplitNode::Split { axis: Vertical | Horizontal, children, ratios }` (subdivisión vertical = columnas lado a lado `.mod-vertical`; subdivisión horizontal = filas apiladas `.mod-horizontal`).
- `.workspace-tab-header-container`:
  - Altura: `--header-height: 40px`.
  - Fondo: `--tab-container-background` (`--background-secondary`).
  - Borde inferior: `1px solid --tab-outline-color` (`--divider-color`).
  - Padding horizontal: `8px` (`--size-4-2`).
- `.workspace-tab-header`:
  - Ancho base `--tab-width: 200px`, máximo `--tab-max-width: 320px`, `flex: 1 1 0; min-width: 0`.
  - Inactiva: fondo `transparent`, texto `--tab-text-color-focused` (`--text-muted`), divisor vertical sutil `1px` `--tab-divider-color` (`--background-modifier-border-hover`) entre pestañas adyacentes.
  - Hover inactiva: `.workspace-tab-header-inner` toma fondo `--background-modifier-hover` con radio `--radius-s` (`4px`).
  - Activa (`.is-active`): fondo `--background-primary`, texto `--text-normal`, borde superior/lateral `1px solid --tab-outline-color`, radios superiores `8px 8px 0 0` (spec `--tab-radius-active: 10px 10px 0 0`), fusionada con el contenido inferior (sin borde inferior).
  - Botón cerrar (`x`): `--icon-xs` (`14px`), padding `2px`, radio `--radius-m` (`8px`), hover fondo `--background-modifier-hover` + color `--text-normal`. Visible en la pestaña activa y al hacer hover en pestañas inactivas.
- Acciones en la barra de pestañas:
  - Botón nueva pestaña (`+`): `--icon-m` (`16px`), padding `4px`, hover `--background-modifier-hover`. Atajo: `Ctrl+T` / `Cmd+T`.
  - Cerrar pestaña activa: `Ctrl+W` / `Cmd+W`.
  - Botones de split en cada grupo de pestañas: **Split Vertical (derecha)** (`separator-vertical`) y **Split Horizontal (abajo)** (`separator-horizontal`).
- `.view-content` de cada leaf: fondo `--background-primary` con panel placeholder limpio indicando pestaña activa, grupo de split e instrucciones de interacción.

### 2.7 `.status-bar` (Barra de estado anclada abajo a la derecha)
- Posición: anclada en la esquina inferior derecha (`bottom: 0; right: 0`, flotando sobre el borde inferior del workspace con `width: auto`).
- Fondo: `--status-bar-background` (`--background-secondary`).
- Bordes: `1px solid --divider-color` solo arriba (`border-top`) y a la izquierda (`border-left`).
- Radio: `--status-bar-radius: 8px 0 0 0` (`border-top-left-radius: --radius-m`).
- Tipografía: `--status-bar-font-size: 12px` (`--font-ui-smaller`), color `--text-muted`, `line-height: 1`.
- Padding: `4px` (`--size-4-1`) vertical/izquierdo y `8px` (`--size-4-2`) derecho (`padding-inline-end`), `min-height: 18px` (altura total `27px` con el borde de arriba, medida en ejecución; ícono de modo de 16 px), `gap: 4px`.
- Ítems (`.status-bar-item`): `padding: 3px 4px`, radio `4px` (`--radius-s`); hover en `.mod-clickable`: fondo `--background-modifier-hover` + color `--text-normal`.
- Placeholders de Fase 1:
  - Backlinks (`0 backlinks`)
  - Conteo de palabras y caracteres (`0 palabras · 0 caracteres`)
  - Modo de vista actual (botón clickeable que alterna entre `Live Preview` y `Reading` como placeholder visual)
  - Indicador/alternador rápido de tema (`Dark` / `Light`).

---

## 3. Tokens adicionales a agregar en `crates/rustdian-theme/src/theme.rs`

Para evitar cualquier color o medida hardcodeada en la Fase 1:
- `colors.background_modifier_error`: `#FB464C` (Dark) / `#E93147` (Light)
- `colors.tooltip_background`: `hsla(0, 0, 0, 0.90)`
- `colors.tooltip_text`: `#FAFAFA`
- `colors.ribbon_background_collapsed`: `background_primary`
- `colors.tab_divider_color`: `background_modifier_border_hover`
- `shell.sidebar_default_width`: `300px`
- `shell.sidebar_min_width`: `200px`
- `shell.sidebar_collapse_threshold`: `50px`
- `shell.tab_width`: `200px`
- `shell.tab_max_width`: `320px`
- `shell.tab_radius_active`: `10px`
- `shell.clickable_icon_radius`: `4px`
- `radius.input`: `5px` (`--input-radius` / `--button-radius`)
- `shell.input_height`: `30px` (`--input-height`)
- `shell.starter_max_width`: `540px` (`.open-vault-options-container`)
- `shell.starter_button_width`: `100px` (`.open-vault-options .setting-item-control button`)
- `shell.starter_logo_size`: `90px` (`Dn(90)` en `starter.js`)

---

## 4. Pantalla de inicio / Selector de bóvedas (`.starter-screen`)

Extraída con `rea` desde `starter.html`, `starter.js` (SHA-256 `82db2d18168baf83494ce32c647bef65d806e7dcfd7a9b1851115f9dd707b40f`), `icon.png` (SHA-256 `eb979906d8258fc9ea69548a8f743f2480e99790354e0de39aa18720675b39d8`) y `app.css`.

### 4.1 Jerarquía DOM (primer inicio sin bóvedas recientes)

```text
body.starter.is-frameless
├── .titlebar (transparente, border: none; solo controles Min/Max/Close arriba a la derecha + drag)
└── .starter-screen (background-color: --background-primary; 100%x100%)
    └── .starter-screen-inner
        └── .splash (flex-col, centrado vertical/horizontal, padding-top: 36px)
            ├── .splash-brand (padding: 20px 0, text-align: center)
            │   ├── .splash-brand-logo (referencia de 90×90 px, marca propia en assets/images/rustdian.svg)
            │   ├── .splash-brand-logo-text (título marca, margin-top: 20px)
            │   └── .splash-brand-version ("Versión 1.15.1", --text-muted, 13px, margin-top: 8px)
            └── .open-vault-options-container (max-width: 540px, width: 100%)
                └── .open-vault-options.mod-open-vault (padding: 12px 36px)
                    ├── .quick-start-container (margin-bottom: 10px, centrado)
                    │   └── button.mod-cta ("Inicio rápido", font-size: 15px, padding: 8px 60px, radius: 5px)
                    └── .setting-group > .setting-items (bg: --background-primary-alt, radius: 12px)
                        ├── .setting-item: "Crear una bóveda nueva" + desc + button.mod-cta "Crear" (100x30px)
                        ├── divisor 1px (--background-modifier-border, inset 20px)
                        ├── .setting-item: "Abrir una carpeta como bóveda" + desc + button "Abrir" (100x30px)
                        ├── divisor 1px (--background-modifier-border, inset 20px)
                        ├── .setting-item: "Conectar con Obsidian Sync" + desc + button "Iniciar sesión" (100x30px)
                        ├── divisor 1px (--background-modifier-border, inset 20px)
                        └── .setting-item.mod-change-language:
                            ├── icono ayuda "?" (--text-faint, hover --text-muted)
                            └── select.dropdown (width: 100%, height: 30px, bg: --interactive-normal, radius: 5px, chevrons-up-down)
```

### 4.2 Medidas y comportamiento (medido en Obsidian 1.15.1 en ejecución)

- **Ventana propia** de 800×650, título «Obsidian», botones de 132×30 en total sobre `--background-secondary`. Sin bóvedas no hay lista a la izquierda.
- **Lista de bóvedas:** 280 px de ancho, margen 32 arriba y 8 a los lados. Fila: margen interno 8/24/8/12, radio 4, separación 4; nombre 15/19,5; ruta 12/16 atenuada, que corta en cualquier letra. Botón ⋮ de 30×30 a 12 px de arriba y 4 de la derecha. Al pasar: `--background-modifier-hover` y nombre en `--text-normal`; la ruta completa sale en un tooltip a la derecha.
- **Menú ⋮:** Renombrar, Mover | Mostrar en carpeta | Quitar de la lista (rojo). El nombre se edita en el lugar, con borde de acento y texto de 13,5; Enter o salir lo aplica, Escape lo cancela.
- **Marca:** 36+20 px arriba, logo de 90, nombre a 20 px, versión de 13 px a 8.
- **Opciones:** desde y=240,4, margen 12×36, 540 px como máximo, tarjeta de radio 12, filas con margen 20 y botones de 100×30. Sin bóvedas, «Inicio rápido» de 207×30 en y=252,4 con 10 px debajo.
- **Crear una bóveda:** fila «Atrás» de 24,9 px; título 15/600 con 16 px alrededor; campo de 150×30; «Explorar» y «Crear» de 100×30, el segundo centrado a 12 px.
- **Cambio de página:** 150 ms. La primera se va un 20 % a la izquierda (`ease-out`) y la otra entra desde el 100 % con `cubic-bezier(.33,1,.68,1)`.
- **Avisos:** a 38 px de arriba. Crear donde ya hay una carpeta con ese nombre avisa y no la toca.
- **Omitido a propósito:** «Conectar con Obsidian Sync» (servicio propietario) y el cambio de idioma (rustdian solo está en español).

---

## 5. Animaciones, Curvas de Pestañas, Tooltips y Menús (`app.css`)

Extraídos con `rea` desde `app.css` de Obsidian `1.15.1`:

### 5.1 Tokens de animación (`--anim-*`)
| Token CSS | Valor exacto | Uso |
|---|---|---|
| `--anim-duration-superfast` | `70ms` | Cambios de padding en contenedor de tabs (`75ms ease-in-out`). |
| `--anim-duration-fast` | `140ms` (`0.14s`) | Aparición de tooltips (`pop-down` / `pop-right`), transiciones de íconos. |
| `--anim-duration-moderate` | `300ms` (`0.3s`) | Colapso/expansión de sidebars y transiciones de paneles. |
| `--anim-duration-slow` | `560ms` (`0.56s`) | Animaciones de resorte (`--anim-motion-spring`). |
| `--anim-motion-smooth` | `cubic-bezier(0.45, 0.05, 0.55, 0.95)` | Curva suave general. |
| `--anim-motion-swing` | `cubic-bezier(0, 0.55, 0.45, 1)` | Curva ease-out para paneles y menús. |

### 5.2 Pestaña activa con curvas cóncavas (`--tab-curve: 10px`)
- `.workspace-tab-header.is-active`:
  - Se une al contenido inferior sin línea divisoria (`margin-bottom: -1px`), fondo `--background-primary`, borde superior y laterales `1px solid --tab-outline-color`, radios superiores `10px 10px 0 0`.
  - Pseudoelementos `:before` y `:after`: curvas cóncavas invertidas de `10px x 10px` en las esquinas inferior izquierda e inferior derecha conectando suavemente la pestaña con el borde inferior de `.workspace-tab-header-container`.
- Barra derecha de pestañas: únicamente muestra el botón `ChevronDown` (`v`); las acciones **Dividir a la derecha** y **Dividir hacia abajo** viven dentro del menú desplegable `.menu` (y en `MoreVertical` `⋮` + atajos `Ctrl+\` / `Ctrl+Shift+\`).

### 5.3 Visibilidad por defecto del Ribbon en Obsidian 1.15.1
- Por defecto en el arranque inicial (`body:not(.show-ribbon)`), el ribbon izquierdo permanece oculto; el layout comienza directamente con la sidebar izquierda (`[Folder, Search, Bookmark]` + botón de colapso a la derecha + pie `Obsidian Vault` / `?` / `⚙`).
- El ribbon puede mostrarse u ocultarse desde el menú (`Mostrar/ocultar ribbon`) o con `Ctrl+Shift+L`. Al colapsar la sidebar izquierda sin ribbon, el botón de expansión aparece en la esquina superior izquierda de la barra de pestañas.

### 5.4 Tooltip con flecha (`.tooltip` + `.tooltip-arrow`) y Menú flotante (`.menu`)
- `.tooltip`: fondo `--background-modifier-message` (`rgba(0,0,0,0.90)`), texto `#FAFAFA`, `13px`, `padding: 8px 12px`, `border-radius: 12px`, sombra `--shadow-s`, flecha triangular superior `.tooltip-arrow` (`5px`) y animación `pop-down` (`140ms`).
- `.menu`: fondo `--background-secondary`, borde `1px solid --background-modifier-border`, `border-radius: 8px`, `.menu-item` con `padding: 4px 8px`, `gap: 8px`, `13px`, hover `--background-modifier-hover`, y `.menu-separator` `1px solid --background-modifier-border`.

## 6. Cinta, notas diarias y plantillas (medido en Obsidian 1.15.1 en ejecución)

### 6.1 Cinta

- Se ve por defecto. Mide 44 px con su borde de 1 px. Botones de 28×24 en x 7,5, el primero en y 48 y uno cada 30 px, con íconos de 16 px. El botón de la barra izquierda va en (8, 8), sin tooltip.
- El tooltip sale a la derecha, en x 43,5, con 32,9 px de alto.
- Clic derecho: un menú con cada botón y su tilde, y `Ocultar menú de cinta`.
- Diferencia abierta: faltan `Crear nuevo lienzo` y `Crear nueva base`, porque esas vistas no existen.

### 6.2 Notas diarias

- Nombre por defecto `YYYY-MM-DD`. Meses y días en español; `Do` da `5º`.
- Anterior y siguiente recorren las que existen. En los extremos avisan `No hay nota diaria antes de esta.` y `No hay nota diaria después de esta.` Desde otra nota no hacen nada.

### 6.3 Plantillas

- `{{title}}` es el título de la nota abierta. `{{date}}` y `{{time}}` usan `YYYY-MM-DD` y `HH:mm` y aceptan otro formato tras `:`.
- Sin carpeta configurada: `Error al listar plantillas. No se configuró una carpeta de plantillas.`

## 7. Avisos de la esquina (medido en Obsidian 1.15.1 en ejecución)

300 px de ancho, a 32 px del borde de arriba y 10 px del derecho. Fondo negro al 0,9, radio 8, texto 13/16,9 px. Entran 350 px desde la derecha en 100 ms, quedan 4 s y se van subiendo 64 px mientras se desvanecen en 100 ms. Un clic los cierra.

## 8. Menús de pestañas y de panel (medido en Obsidian 1.15.1 en ejecución)

### 8.1 «Más opciones»

Cuelga del botón: los bordes derechos coinciden y queda 2 px por debajo. El botón conserva el fondo de hover mientras está abierto, y un segundo clic lo cierra.

Nota: `Enlaces entrantes en el documento`, `Modo lectura`, `Modo fuente` (solo en edición) · `Dividir a la derecha`, `Dividir abajo`, `Abrir en una nueva ventana` · `Renombrar`, `Mover archivo a...`, `Marcar...` o `Editar marcador`, `Combinar el archivo entero con...`, `Añadir propiedad de archivo`, `Exportar a PDF` · `Buscar...`, `Reemplazar...` (desactivado en lectura) · `Copiar ruta` › · `Abrir el historial de versiones`, `Abrir en vista enlazada` › · `Abrir en la app por defecto`, `Mostrar en carpeta`, `Mostrar en el explorador de archivos` · `Eliminar archivo` en rojo.

Imagen: lo mismo sin el primer grupo, sin combinar, propiedad, PDF ni búsqueda. Gráfico: dividir, `Copiar captura de pantalla` y, en el global, `Marcar...`. Otras vistas: solo dividir.

### 8.2 Clic derecho en una pestaña

- `Cerrar` y, si hay más de una, `Cerrar otras pestañas`, `Cerrar las pestañas a continuación` y `Cerrar todas las pestañas` · `Fijar`, `Vincular con pestaña...` · `Mover a una nueva ventana`.
- En la pestaña visible, el primer grupo de 8.1 va debajo de `Vincular con pestaña...` y el resto debajo de `Mover a una nueva ventana`.
- El botón del medio cierra la pestaña.

### 8.3 Flecha al final de las pestañas

`Apilar pestañas`, `Marcar 1 pestaña...` · `Cerrar todas las pestañas` · una fila por pestaña con su ícono y tilde en la visible. Se abre donde se hizo clic.

### 8.4 Diferencias abiertas

Ventanas nuevas, PDF, historial de versiones y captura del gráfico: las opciones están, desactivadas. El original muestra además el ícono de Sync en la barra de estado.

## 9. Pestaña vacía (medido en Obsidian 1.15.1 en ejecución)

Dos botones centrados en el panel, encabezado incluido: «Nueva nota» y «Ir a archivo». Alto 38,9 px con atajo y 34,9 sin él, margen 12, radio 26, borde de 1 px `--background-modifier-border`, separación 8, ícono de 16, texto 13/16,9. El atajo va en una pastilla del mismo radio.

## 10. Disposición guardada

Al cerrar y al cambiar de bóveda se guardan los paneles, las pestañas (con su modo, anclaje y vista vinculada), el ancho y la pestaña de cada barra lateral, las carpetas desplegadas, las notas recientes y las búsquedas. Al abrir se restaura lo que siga existiendo. Se guarda en la configuración de rustdian y no en `.obsidian/workspace.json`, para no pisar la de Obsidian. Dividir un panel muestra la misma vista en los dos lados.

## 11. Qué comandos se ofrecen (comparado por conjuntos en nueve estados)

La paleta y la lista de `/` solo muestran lo que se puede ejecutar. Se compararon los conjuntos completos con el cursor en un título, un párrafo, un enlace, una selección, una tabla y una tarea, y en lectura, el grafo y una pestaña vacía.

- «Fijar el foco en el grupo de…» solo si hay un grupo de ese lado; «Ir a la pestaña #N» solo si existe; «Cerrar las otras…» solo si hay otras sin anclar.
- «Eliminar el marcador del archivo actual» solo si tiene uno. «Marcar…» y «Anclar/Desanclar nota» en todo menos la pestaña vacía.
- En una tabla no se ofrecen cita, listas, casillas, destacado ni bloque de código. Mover fila o columna, solo hacia donde haya otra.
- «Insertar plantilla» se ofrece siempre; «Fijar el foco en el editor» con cualquier nota. «Muestra una animación histórica del gráfico» solo con el grafo activo.
- `Ctrl+F` en el grafo abre sus controles, despliega «Filtros» y deja el cursor en el campo.
- «Recargar la app sin guardar» vuelve a abrir la bóveda desde el disco.
- **Sin equivalente:** ventanas nuevas («Abrir bóveda...», «Nueva ventana», mover o abrir un panel en otra), zoom de la ventana, corrector ortográfico, exportar a PDF, Bases, Canvas, Sync, descargar adjuntos, importador de Markdown, notas de la versión y «Abrir un archivo externo a la bóveda...».

## 12. Arrastrar pestañas (medido en Obsidian 1.15.1 en ejecución, con mouse real)

- **Etiqueta** pegada al puntero (su esquina superior izquierda): ícono de 16, 6 px y el nombre, 13/19,5 px, peso 500, margen 6×8, radio 4, blanco sobre negro al 85 %.
- **Dónde cae**, según la distancia del puntero a cada borde del panel (encabezado de pestañas incluido) como parte de su ancho o su alto:

| Puntero | Resultado |
| --- | --- |
| Primer tercio del alto del encabezado de pestañas | Divide arriba |
| Resto del encabezado | Entra entre las pestañas |
| A menos del 33 % de la izquierda, la derecha o abajo | Divide de ese lado; gana el borde más cercano |
| A menos del 33 % de arriba, o en el centro | Entra entre las pestañas |
| Panel apilado, fuera del encabezado | No divide a los costados |

- **Entre las pestañas:** antes o después de la que está en la misma columna que el puntero, según la mitad en la que esté. Se marca con una barra de 4×28 px.
- **Al dividir:** la zona mide un tercio del panel, 40 px como mínimo. El resto del panel se achica para mostrar cómo queda.
- **Zona marcada:** `--interactive-accent` al 50 %, radio 8, 3 px hacia adentro. Aparece de golpe y pasa de un lugar a otro en 100 ms (`ease-in-out`), igual que el panel que se achica.
- La pestaña que se suelta queda activa. Un panel sin pestañas se cierra. `Escape` cancela.
- **Un archivo del explorador** sobre la mitad central de una pestaña no fijada la reemplaza («Abrir en esta pestaña», nombre en color de acento). Más cerca del borde, abre una nueva en ese lugar («Abrir en una pestaña nueva»). Sobre una nota en lectura, el grafo o una pestaña vacía, abre en esa pestaña.
- **Pestañas de las barras laterales:** la misma etiqueta y la misma marca (4 px de ancho, sobre el borde derecho o izquierdo del botón de 28×25). Con el puntero en cualquier lugar de su barra. La que se suelta queda activa.
- **Archivos de otra aplicación** sobre una carpeta del explorador: se copian ahí, con otro nombre si ya existe. La carpeta se marca igual que al mover una nota.
- **Resultados de búsqueda y menciones** se arrastran como un archivo del explorador. Sobre Marcadores, un archivo entra en el lugar marcado o en el grupo.
- Una pestaña de cualquier zona puede ir a otra; ver §14.

### 12.1 Pie de la bóveda

- El nombre ocupa todo el ancho libre. Con el puntero encima, la flecha pasa de `--text-faint` a `--text-muted`, y al segundo sale la ruta de la bóveda, un renglón vacío y «600 archivos, 12 carpetas» (la etiqueta de los vínculos: 300 px como máximo, corta después de `-`).
- Ayuda y Configuración no tienen etiqueta.
- shortcut: el conteo no incluye los archivos de tipos que el explorador no lista.

### 12.2 Pestañas apiladas (medido en Obsidian 1.15.1 en ejecución, 2026-12-24)

- Todas las notas quedan abiertas en una fila que se desliza, cada una detrás de su lomo de 40 px. En el encabezado solo queda `+`.
- **Ancho de cada nota:** 700 px, o lo que dejan los lomos si es menos, con 300 px como mínimo.
- **Lomos:** el de la pestaña `i` nunca pasa de `40·i` por la izquierda ni de `ancho − 40·(n − i)` por la derecha. Una nota se corta donde empieza el lomo siguiente.
- **Lomo, de arriba hacia abajo:** vínculo o fijada, cruz de 20 px, ícono de 14 px en una caja de 22 px y título girado de 13 px (`--text-normal`), con 2 px entre ellos y 8 px arriba. A la izquierda, una línea de 1 px (`--tab-outline-color`) y la sombra `-8px 0 8px` negra al 5 %. Sin etiquetas y sin fondo con el puntero encima, salvo en la cruz y en el ícono.
- **Elegir una pestaña** (o hacer clic en su nota) la trae entera a la vista si no lo está, lo justo. Dura √distancia/60 segundos, con `cubic-bezier(.4, 0, 0, 1)`.
- **Rueda:** con `Shift`, a lo ancho, con el deslizamiento de siempre. Sin `Shift` es de la nota. La barra de 12 px va abajo.
- **Al arrastrar,** una pestaña entra entre los lomos; un archivo va a la nota que está bajo el puntero.
- GPUI no gira texto: el título se dibuja con los contornos de la Inter incluida (`crates/rustdian-editor/src/sideways.rs`). shortcut: usa esa fuente aunque se elija otra para la interfaz.

## 13. Pestañas vinculadas (medido en Obsidian 1.15.1 en ejecución)

- `Vincular con pestaña...` espera un clic: el panel bajo el puntero se tiñe con el acento al 50 %. `Escape` cancela. Una pestaña ya vinculada ofrece `Desvincular pestaña`.
- Vincular no cambia nada por sí solo. Desde entonces **comparten la nota, el desplazamiento y el fijado**; no comparten el modo ni el cursor. El desplazamiento va por renglón, así que coincide entre lectura y edición.
- Vincular con una pestaña fijada fija a las dos.
- Los íconos de una pestaña avisan `Cerrar` y `Desfijar`, 3 px debajo. Fondo redondeado de radio 8 con el puntero encima; el de fijar, con tinte de acento. La cruz pasa a `--text-normal`.
- El botón de la barra derecha está siempre al final del encabezado de arriba a la derecha, antes de los botones de la ventana (134 px).
- La marca de dónde cae una pestaña se dibuja debajo de los botones de la ventana y de la barra de estado.
- El encabezado muestra un eslabón de 14 px en color de acento. Con el puntero encima cambia al eslabón roto, aparece `Desvincular pestaña` y todas las vinculadas se tiñen con el acento al 25 %, sin contar el encabezado de pestañas. El clic desvincula esa.

## 14. Barras laterales divididas y paneles movibles (medido en Obsidian 1.15.1 en ejecución, con mouse real)

Ventana de 1360×860, barras de 300 px. Las tres zonas (centro, izquierda, derecha) son árboles de grupos y una pestaña puede ir de cualquiera a cualquiera.

**Grupos de una barra**

| Dato | Valor |
|---|---|
| Reparto | un grupo nuevo va debajo; las alturas quedan iguales (izquierda 44,0,300,409 y 44,409,300,409; el perfil de la bóveda, 41,9 px, queda debajo de todos) |
| Cabecera de cada grupo | 40 px, solo íconos de 28×25 a 8 px del borde y 7 px de arriba, separación 3 px, fondo `--background-secondary`, línea inferior |
| Primer grupo de la derecha | deja lugar a los botones de la ventana |
| Tirador | 3 px en el borde inferior de cada grupo menos el último |
| División | solo arriba o abajo; soltar en un borde lateral no divide, agrega la pestaña al grupo |
| Zona que se marca al dividir | un tercio del grupo, como en el centro |
| Divisor | 3 px sobre el final del grupo, con una línea de 1 px en el último; no ocupa lugar (vale también en el centro) |

**Una nota en una barra:** ícono `file`, sin cabecera de vista, fondo secundario, margen interno de 20 px (32 en el centro), texto de 14,4 px con línea de 21,6 (0,9 del tamaño elegido), título de 23,3/28 px.

**Un panel en el centro:** pestaña con ícono, título y cierre. El explorador, la búsqueda y las etiquetas no tienen cabecera de vista; los demás sí. En esquema, marcadores y todas las propiedades los botones van arriba de la cabecera; en enlaces entrantes, debajo. Los botones van en una fila de 40 px centrada, el contenido ocupa todo el ancho con fondo primario. La nota activa sigue siendo la última.

**Barra vacía:** al sacar la última pestaña la barra se cierra. Abierta a mano muestra «La barra lateral esta vacía, intente arrastrar un panel aquí.» (13/16,9 px, `--text-muted`, a 30 px del borde y 33 de arriba, 240 de ancho). Soltar en cualquier punto crea el grupo; la zona marcada es la barra entera.

**Menú de una pestaña de la barra:** explorador, búsqueda, marcadores y etiquetas solo tienen «Cerrar». Los paneles ligados a una nota: «Cerrar», «Fijar», «Vincular con pestaña...», «Mover a una nueva ventana», «Dividir a la derecha» (deshabilitado) y «Dividir abajo». Una nota tiene el menú completo de nota con «Dividir a la derecha» deshabilitado. Ninguna ofrece cerrar otras pestañas.

**Cerrar y reabrir:** «Deshacer cierre de pestaña» devuelve el panel a su barra. Un comando que muestra un panel cerrado lo agrega al primer grupo de su barra.

**Diferencias abiertas:** de cada panel hay uno solo; «Dividir abajo» en un panel abre una segunda vista que sigue la misma nota, pero no queda ligada a los comandos del panel. «Mover a una nueva ventana» no está.

## 15. Dónde se abre cada cosa y qué recuerda el historial (medido en Obsidian 1.15.1 en ejecución)

| Origen | Lugar |
| --- | --- |
| Clic en un archivo, diario, nota al azar, lienzo nuevo, grafo | La pestaña activa, aunque la nota ya esté abierta en otra |
| Ctrl + clic, Ctrl + N, nota nueva, Ctrl en el selector | Pestaña nueva después de la activa |
| Ctrl + T, el botón +, reabrir una cerrada, abrir con la activa fijada | Pestaña nueva al final |

- Una pestaña vacía siempre se aprovecha. El grafo local y las vistas de una nota (enlaces, esquema) nunca se reemplazan.
- Atrás y adelante devuelven el modo, el cursor (solo al editar), la primera fila visible y el grafo global. Abrir la misma nota no agrega una visita. Cambiar de modo conserva la fila. Después de un grafo se usa el modo por defecto.
- Los comandos que muestran un panel y el clic en su pestaña le dan el teclado: en Buscar, al campo; en los demás, a la lista.
