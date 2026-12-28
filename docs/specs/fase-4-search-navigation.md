# Fase 4: Quick Switcher, Command Palette y Búsqueda Global — Especificación Técnica

> **Artefacto de referencia**: `/usr/lib/obsidian/obsidian.asar` (Obsidian `1.15.1`, SHA-256 `42bf7f34782752f159d63c17ac6bac4ad01dd55709578f9879f76f8295abb2eb`). La evidencia original cita `app.css` y `app.js` (`PromptModal`, `switcher:open`, `command-palette:open`, `global-search:open`).
>
> **Revalidación**: REA `6.10.1`, Evidence `ev_bdd909179b85b1e6db662a73b2b12025e2ce53602b38513e4f496550cdf1dd64`, analizó estáticamente `app.js` del mismo ASAR. Las demás entradas quedaron fuera de esta revalidación y el grafo no confirma interacciones en ejecución. Una lectura directa de `app.js` corrobora las tres cadenas de comandos en bytes `3120562` (`switcher:open`), `2969072` (`command-palette:open`) y `2349014` (`global-search:open`); el grafo parcial de REA no las resolvió como nodos, por lo que no prueba la ruta de ejecución. La lectura de `app.css` también distingue las variantes de escritorio (`80vw`, `40px`) de las táctiles (`100vw`, `var(--touch-size-l)`).

---

## 1. Modal `.prompt` (Quick Switcher `Ctrl+O` y Command Palette `Ctrl+P`)

### 1.1 Medidas y tokens exactos (`app.css`)
| Selector / Variable | Valor exacto (`app.css`) | Uso en `rustdian` |
|---|---|---|
| `--prompt-width` / `--prompt-max-width` | `700px` / `80vw` | Modal flotante centrado en el tercio superior (`top: 12vh`, `w: 680px..700px`) |
| `--prompt-max-height` | `70vh` | Lista `.prompt-results` con scroll vertical interno |
| `--prompt-background` | `var(--background-primary)` | `#1C1C1C` Dark / `#FFFFFF` Light |
| `--prompt-border-color` | `var(--background-modifier-border-hover)` | `#3F3F3F` Dark / `#DADADA` Light |
| `.prompt` border-radius | `var(--radius-l)` (`12px`) | `rounded(theme.radius.l)` + `shadow_lg()` |
| `.prompt-input` | `height: 40px` (`--prompt-input-height`), `padding: 0 24px`, `font-size: 15px` (`--font-ui-medium`), `border-bottom: 1px solid var(--background-secondary)` | Campo de texto enfocado al abrir con cursor parpadeante (`--caret-color`) y botón limpiar `X` |
| `.prompt-results` | `padding: 12px` (`--size-4-3`), `overflow-y: auto` | Resultados ordenados por puntaje fuzzy |
| `.suggestion-item` | `padding: 6px 12px`, `border-radius: 4px`, `font-size: 13px` (`--font-ui-small`) | `.is-selected`: `bg(--background-modifier-hover)`, texto `--text-normal` |
| `.suggestion-note` | `font-size: 11px` (`0.8em`), `color: var(--text-muted)` | Ruta relativa de la carpeta padre en Quick Switcher |
| `.suggestion-highlight` | `bg: var(--highlight-background)` | Resalta los caracteres coincidentes del fuzzy match (amarillo translúcido) |
| `.suggestion-hotkey` | `border-radius: 9999px` (`2em`), `padding: 2px 6px`, `font-size: 12px`, `bg: var(--background-modifier-hover)` | Píldora de atajo de teclado en Command Palette |
| `.prompt-instructions` | `padding: 8px`, `gap: 12px`, `font-size: 12px`, `color: var(--text-muted)`, `border-top: 1px solid var(--divider-color)` | Leyenda inferior de teclas (`↑↓`, `↵`, `Ctrl+↵`, `Shift+↵`, `Esc`) |

### 1.2 Comportamiento funcional — Quick Switcher (`Ctrl+O` / `Cmd+O`)
- Se abre desde atajo `Ctrl+O` / `Cmd+O`, desde el ícono **Selector rápido (`Layers`)** del Ribbon izquierdo o desde la Command Palette.
- En `rustdian`, realiza **fuzzy search instantáneo** (usando `nucleo-matcher`) sobre el nombre y la ruta relativa de los archivos visibles del vault actual, incluidos los adjuntos. No sigue enlaces simbólicos ni incluye carpetas internas ocultas. Distingue los adjuntos de las notas: seleccionarlos no crea una nota con el mismo nombre ni ejecuta archivos. La disponibilidad de vistas nativas para cada formato no se infiere del análisis estático de Obsidian.
- Si la consulta está vacía, muestra los archivos del vault ordenados por relevancia/recientes.
- Navegación por teclado:
  - `↑` / `↓`: mover selección entre resultados.
  - `Enter`: abrir el archivo seleccionado en la pestaña activa (o si no hay coincidencia exacta / se selecciona la opción `"Crear nota «<query>»"`, crea la nota `.md` en la raíz del vault y la abre lista para editar!).
  - `Ctrl+Enter` / `Cmd+Enter`: abrir el archivo seleccionado en una **nueva pestaña**.
  - `Shift+Enter`: crear inmediatamente una nota nueva con el texto ingresado como nombre (aunque existan otras coincidencias).
  - `Escape`: cerrar modal.

### 1.3 Comportamiento funcional — Command Palette (`Ctrl+P` / `Cmd+P`)
- Se abre desde atajo `Ctrl+P` / `Cmd+P` o desde el ícono **Paleta de comandos (`Terminal`)** del Ribbon izquierdo.
- Registra un **catálogo centralizado de comandos reales de `rustdian`** (con ID, categoría, título, ícono y atajo visible en píldora `.suggestion-hotkey`), entre ellos:
  - Selector rápido (`Ctrl+O`)
  - Búsqueda global en todos los archivos (`Ctrl+Shift+F`)
  - Nueva nota en el vault (`Ctrl+N`)
  - Nueva carpeta en el vault
  - Nueva pestaña (`Ctrl+T`) / Cerrar pestaña actual (`Ctrl+W`)
  - Guardar nota actual (`Ctrl+S`)
  - Alternar Modo Edición / Modo Lectura (`Ctrl+E`)
  - Dividir panel a la derecha (`Ctrl+\`) / Dividir hacia abajo (`Ctrl+Shift+\`)
  - Alternar Sidebar izquierda (`Ctrl+B`) / Sidebar derecha (`Ctrl+Alt+B`) / Ribbon (`Ctrl+Shift+L`)
  - Abrir Vista gráfica
  - Mostrar archivo activo en el Explorador
  - Alternar ancho de línea legible (`700px`)
  - Alternar tema Dark / Light (`Ctrl+Shift+T`)
  - Cambiar de bóveda (Abrir Starter) / Abrir carpeta como bóveda
  - Configuración / Ayuda y atajos
- Filtra instantáneamente con fuzzy search (resaltando coincidencias), navega con `↑`/`↓` y ejecuta el comando con `Enter` o clic.

---

## 2. Búsqueda Global Full-Text (`Ctrl+Shift+F` / Sidebar Izquierda)

### 2.1 Diseño visual exacto (`app.css`)
| Selector | Valor exacto (`app.css`) |
|---|---|
| `.search-input-container` | Input con ícono `Search` a la izquierda, botón limpiar `X` a la derecha, borde acento al enfocar |
| `.search-results-info` | `padding: 0 12px 8px`, `border-bottom: 1px solid var(--background-modifier-border)`, `font-size: 12px`, `color: var(--text-muted)` — muestra `"X resultados en Y archivos"` |
| `.search-result-file-title` | Encabezado de archivo colapsable (con flecha `right-triangle`, nombre del archivo en `--text-normal` y contador de coincidencias) |
| `.search-result-file-matches` | `bg: var(--background-primary)`, `border: 1px solid var(--background-modifier-border)`, `border-radius: 4px`, `margin: 4px 0 8px`, `font-size: 12px` |
| `.search-result-file-match` | `padding: 8px 12px`, `border-bottom: 1px solid var(--background-modifier-border)`, hover `bg(--selection-background)`, `color(--text-normal)` |
| `.search-result-file-matched-text` | `color: var(--text-normal)`, `background-color: var(--highlight-background)` (`rgba(224,222,113,0.35)` Dark / `rgba(224,172,0,0.30)` Light) |

### 2.2 Panel y lenguaje de búsqueda (medido en Obsidian 1.15.1)

Reemplaza el índice Tantivy de la primera versión: el original compara texto literal, y `crates/rustdian-core/src/query.rs` hace lo mismo sobre las notas que ya están en memoria.

- Campo con `Aa` (mayúsculas) y ajustes a la derecha. Los ajustes muestran los interruptores Colapsar resultados, Mostrar más contexto y Explicar término de búsqueda.
- Debajo, cantidad de resultados y orden. Las filas son las de las menciones de la fase 5 (§11): archivo plegable, contador y caja con las coincidencias, sin números de línea.
- Operadores: `path:`, `file:`, `tag:`, `line:`, `section:`, `block:`, `task:`, `task-todo:`, `task-done:`, `match-case:`, `ignore-case:`, `content:`, `["propiedad"]`, `["propiedad":valor]`, comillas, `/regex/`, `OR`, `-` y paréntesis.
- Al enfocar el campo se sugieren operadores y el historial (10). "Buscar en la carpeta" escribe `path:"Carpeta/" `.
- Clic en una coincidencia: abre la nota en ese punto. `Ctrl+Clic`: en otra pestaña.

---

### 2.3 Copiar resultados (medido en Obsidian 1.15.1 en ejecución)

Ventana de 560 px. Cuadro de texto de 172 px, con todo seleccionado y foco (texto 13/16,9, margen 4×8). Debajo, tres filas con línea entre ellas y margen 16: nombre 13/16,9, ayuda 12/15,6 atenuada a 4 px. «Copiar resultados» copia, avisa «Resultados copiados al portapapeles.» y no cierra; «Listo» cierra.

| Opción | Valores | En `.obsidian/global-search.json` |
| --- | --- | --- |
| Mostrar ruta | no: el nombre, sin `.md`; sí: la ruta completa | `showFullPath` |
| Estilo de enlace | Ninguno, Enlace wiki `[[x]]`, Enlace Markdown `[nombre](x)` | `linkStyle`: `none`, `wikilink`, `markdown` |
| Prefijo de lista | Ninguno, Guion, Asterisco, Lista numerada | `listStyle`: `none`, `-`, `*`, `num` |

Diferencia abierta: el texto no se puede editar antes de copiarlo.

## 3. Auditoría de Íconos Conectados en Fase 4
- Ribbon izquierdo `Layers` (*Selector rápido*): abre **Quick Switcher (`Ctrl+O`)**.
- Ribbon izquierdo `Terminal` (*Paleta de comandos*): abre **Command Palette (`Ctrl+P`)**.
- Ribbon izquierdo `Search` y pestaña `Search` de la Sidebar izquierda: abre/enfoca **Búsqueda Global (`Ctrl+Shift+F`)** (§2.2).
- Todos los atajos (`Ctrl+O`, `Ctrl+P`, `Ctrl+Shift+F`, `Ctrl+N`, `Ctrl+E`) registrados como acciones GPUI en `shell::bind_keys` y visibles en Command Palette y en el modal de Ayuda.

## 4. Checklist de validación visual en rustdian

Usá un vault de prueba con `Notas/Diario.md`, una imagen PNG y una nota con la palabra `brújula` bien por debajo de la primera pantalla. No hace falta tocar un vault personal.

| Flujo | Acción y resultado esperado |
|---|---|
| Selector rápido | `Ctrl+O`, escribí `dri` y abrí `Diario` con flechas y `Enter`. Probá una imagen por nombre exacto y un nombre nuevo terminado en `.md`: la imagen se previsualiza sin crear una nota; para el nombre nuevo podés elegir la fila de creación y se crea una sola extensión `.md`. |
| Paleta | `Ctrl+P`, buscá «Nueva pestaña» y verificá el atajo `Ctrl+T`. Probá `Enter` y, en otra apertura, clic: cada uno abre exactamente una pestaña. |
| Resultados y salto | `Ctrl+Shift+F`, buscá `brújula` y verificá grupos por nota y el texto resaltado. Elegí el resultado fuera de pantalla: el editor debe mostrar esa línea. `Ctrl+Clic` debe hacerlo en otra pestaña. |
| Aislamiento y guardado | Cambiá rápidamente de consulta y luego de vault: no deben quedar filas del anterior. En una nota activa con cambios, abrí un resultado de la misma nota antes del autoguardado y confirmá que el texto editado se conserva. |

En macOS usá `Cmd` en lugar de `Ctrl` en los atajos principales.

## 5. Selectores, medido en Obsidian 1.15.1 en ejecución

Reemplaza las medidas de §1 donde no coincidan. Los cuatro selectores (cambiador rápido, paleta, mover, combinar) comparten la ventana.

| Parte | Valor |
| --- | --- |
| Ventana | 700 px (máx. 80 % del ancho), arriba al 15 % del alto, alto máximo 70 %, radio 12; fondo, borde y sombra como los diálogos de la fase 5, §13 |
| Campo | alto 49 con línea inferior, texto 15 px a 24 px del borde; círculo de borrar de 17 px siempre visible, centrado a 30 px del borde derecho |
| Resultados | padding 12; fila de 31,5 px con padding 6/12, radio 4 y 1 px entre filas; seleccionada con el fondo de hover |
| Coincidencias | negrita 700, sin fondo |
| Atajo | 12/15,6 px, padding 2/6, radio 24, fondo de hover, «Ctrl + G»; uno por cada atajo |
| Sin resultados | centrado, color tenue, padding 12/8/8 |
| Ayuda | 12 px, padding 8, centrada; la paleta no tiene |

- **Cambiador rápido**: «Escriba el nombre del archivo para cambiar o crear...». Sin texto muestra las notas recientes, por orden en que se dejaron. Las filas son la ruta sin `.md`; la búsqueda prefiere el nombre y después la ruta, e incluye enlaces a notas que no existen. Solo si no hay coincidencias ofrece lo escrito con «Presione Enter para crear» en color de acento. `ctrl ↵` pestaña nueva, `ctrl alt ↵` a la derecha, `shift ↵` crear.
- **Paleta**: «Selecciona un comando...», alfabética, con «Categoría: Nombre»; hasta 100 filas; «No se encontraron comandos.».
- Orden con texto: puntaje, posición de la primera letra que coincide y largo.

## 6. Marcadores, medido en Obsidian 1.15.1 en ejecución

Se guardan en `.obsidian/bookmarks.json`, `{"items": [...]}`. Cada uno tiene `type` (`file`, `folder`, `search`, `graph`, `url`, `group`), `ctime` en milisegundos y, según el tipo, `path`, `subpath`, `query`, `options`, `url`, `items`; `title` solo si se cambió el nombre. Lo que no se conoce se conserva.

| Parte | Valor |
| --- | --- |
| Botones | «Marcar la etiqueta activa...», «Nuevo grupo de marcadores», «Colapsar todo» / «Expandir todo», «Mostrar filtro de búsqueda»; 28×24, 2 px entre ellos |
| Fila | alto 24,9 con 2 px debajo, 13 px, radio 8; sangría 24 px y 17 más por nivel; icono de 14 px en una caja de 16 a 20 px del texto; flecha de 10 px en los grupos |
| Línea del grupo | 1 px, `rgba(255,255,255,.12)`, a 12 px del borde de la fila y 17 más por nivel |
| Activa | la nota abierta: fondo de hover y texto normal |
| Vacío | «No se encontraron marcadores», centrado, tenue |
| Iconos | nota, encabezado (`heading`), carpeta, lupa, grafo, globo (`globe-2`) |

- El nombre sin título es la ruta sin carpeta ni `.md` más el `#encabezado`, la consulta o la dirección. Los marcadores de archivos que ya no existen no se muestran, pero se conservan.
- Un clic abre la nota (con Ctrl, en otra pestaña), va al encabezado, busca, abre el grafo con sus opciones, muestra la carpeta en el explorador o pliega el grupo.
- El filtro busca en el nombre sin distinguir mayúsculas; un grupo que coincide se muestra entero, y de los demás queda el camino hasta la coincidencia.
- Menú: «Abrir en pestaña nueva», «Abrir a la derecha», «Abrir en una nueva ventana» (notas, grafos y grupos); «Renombrar», «Editar...» (en grupos, «Marcar la etiqueta activa...» y «Nuevo grupo de marcadores»); «Mostrar en el explorador de archivos» (notas y carpetas); «Eliminar», sin preguntar. En el vacío, solo «Nuevo grupo de marcadores».
- Un grupo nuevo se llama «Grupo sin título» y se renombra en la fila: contorno de acento de 2 px, texto seleccionado. Vacío o Escape no cambia nada.
- Arrastre: ver §6.1. Junto al puntero (+5, +5) va el nombre en negro al 85 %, 13 px, peso 500, padding 6/8, y debajo lo que pasaría al soltar, 12/15,6 px.
- Diálogo de 560 px: «Añadir marcador», «Editar marcador» o «Add 2 bookmarks» (sin traducir en el original). Campos «Ruta» / «Consulta» / «URL» (solo lectura), «Título» (vacío, con el nombre por defecto detrás; en grafos, «Gráfico sin título») y «Grupo de marcadores» (grupos con cuatro espacios por nivel y una opción vacía). Al editar, «Eliminar» a la izquierda. Enter guarda. Guardar no abre el panel.
- Varios a la vez van en un grupo nuevo con la fecha y la hora por nombre («24 de diciembre de 2026 4:48»). El cuadro muestra el primer grupo como elegido, pero si no se elige ninguno el grupo nuevo queda afuera.
- Íconos: nota `file`, encabezado `heading`, bloque `toy-brick`, lienzo `layout-dashboard`. «Marcar bloque» con texto elegido lo propone de título.
- Varias pestañas crean un grupo cuyo nombre por defecto es la fecha: «23 de diciembre de 2026 18:07».
- La nota marcada muestra en su encabezado un marcador relleno de acento, «Marcador creado», que abre la edición. Marcar algo ya marcado también la abre.
- Mover o renombrar un archivo corrige sus marcadores.

### 6.1 Teclado, selección y arrastre de los paneles en árbol

Marcadores, Esquema, Etiquetas y Todas las propiedades comparten el mismo comportamiento.

**Teclado.** Clic en el panel, en su pestaña o abrirlo con un comando le da el teclado. La fila con foco lleva un anillo de 2 px `--background-modifier-border-focus`, que se oculta mientras hay un menú abierto o el teclado está en otro lado.

| Tecla | Efecto |
| --- | --- |
| ↑ ↓ | Mueve el foco; sin foco, sigue desde la última fila abierta |
| Mayús + ↑ ↓ | Elige la fila de la que sale y a la que llega |
| Ctrl + ↑ ↓ | Además abre la fila, salvo que se pueda plegar |
| ← | Pliega; si ya está plegada o no se puede, va al padre. En el primer nivel pliega todo |
| → | Despliega, o va al primer hijo |
| Enter, Espacio | Abre la fila |
| Escape | Quita la selección |
| F2 | Renombra (Marcadores) |
| Supr | Elimina sin preguntar (Marcadores y Todas las propiedades); el foco va a la fila de arriba o, si no hay, a la de abajo |
| Ctrl + C, X, V | Copia, corta y pega marcadores: al final del grupo con foco, o del grupo de la fila |

**Selección.** Alt + clic agrega o quita una fila; Mayús + clic elige desde la última apretada. Fila elegida: acento al 15 %, texto normal. Un clic en el vacío la quita. Clic en la nota ya abierta solo le da el foco. Solo los marcadores de una nota entera se marcan como abiertos.

- Ctrl + clic en una búsqueda guardada, etiqueta o propiedad suma su término a la búsqueda, o lo quita si ya está. El término usa las mayúsculas de la etiqueta (`tag:#Foo`).
- Menú de varios marcadores: «Abrir en pestaña nueva», «Abrir a la derecha», «Abrir en una nueva ventana», «Eliminar». De varias propiedades: «Tipo de propiedad» y «Eliminar propiedades», sin separador.

**Arrastre.** Una fila suelta queda elegida al arrastrarla; varias muestran «N marcadores».

- Sobre una fila que se pliega (el 90 % central de su alto): fondo de acento al 10 % y texto de acento. Se abre a los 750 ms. Soltar en un grupo abierto lo pone al principio; en uno cerrado, después de él.
- Sobre lo demás va antes o después según la mitad: línea de acento de 4 px, 3 px sobre el borde de arriba o 1 px dentro del de abajo, desde el borde del panel o a 7 px más 17 por nivel. Las filas que se arrastran no son un lugar, y no hay línea donde nada cambiaría.
- Archivos y carpetas del explorador entran como marcadores, varios en su orden. Un encabezado entra titulado `nota#Encabezado`.
- Sobre una nota inserta un enlace por marcador, con el título como texto. Un encabezado de la misma nota queda `[[#Encabezado]]`. Mientras tanto un cursor aparte de 1 px muestra el lugar; el de la nota no se mueve hasta soltar, y ahí la nota toma el teclado.
- Sobre el centro de una pestaña, uno solo se abre en ella; sobre los bordes o el espacio libre, en pestañas nuevas. Los encabezados no se sueltan en pestañas. En lienzos y en carpetas del explorador no pasa nada.

**Esquema.** Arrastrar un encabezado mueve su sección entera y cada parte queda terminada en un renglón vacío. Después de una fila abierta o cerrada es antes del próximo encabezado del texto. La línea de «después» de una fila sin hijos va un nivel más adentro. Debajo de la última fila hay línea pero no mueve nada.

Diferencia a propósito: en Obsidian, Espacio sobre una etiqueta o propiedad abre la búsqueda y ese mismo espacio reemplaza lo buscado. En rustdian queda el término.

## 7. Buscar dentro de la nota, medido en Obsidian 1.15.1 en ejecución

| Elemento | Medida |
|---|---|
| Contenedor | `8px 0`, ancho el menor entre 700 y el del panel menos 32 |
| Fila | 30 px, `0 8px`, separación de 8 |
| Campo | 13 px, ícono a la izquierda, `2 / 4` a la derecha en 12 px apagado |
| Botones | 28×24, separación de 4: anterior, siguiente, todos (no en lectura) y cerrar |
| Reemplazar | Una segunda fila con campo y dos botones |

- La barra empuja la nota: 46 px, u 84 con reemplazo.
- Al abrir usa el texto seleccionado. No distingue mayúsculas. Empieza por la primera coincidencia desde el cursor y la centra.
- En edición solo la coincidencia actual lleva borde; en lectura lo llevan todas.
- `Enter` y `F3` avanzan, con `Shift` retroceden. `Alt+Enter` selecciona todas. `Tab` pasa al reemplazo; ahí `Enter` reemplaza una y `Ctrl+Alt+Enter` todas.
- `Escape` cierra y deja seleccionada la actual.
