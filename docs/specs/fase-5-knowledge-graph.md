# Fase 5: Wikilinks, Backlinks, Properties y Graph View

La referencia es Obsidian Desktop 1.15.1, sin temas ni plugins externos. Esta spec separa los valores extraídos del paquete de las decisiones de implementación en Rust/GPUI. No se porta código de Obsidian.

## Evidencia y límites

- REA 6.10.1, `extract-artifact`, Evidence `ev_75b10f325dd7b58d97112b00e3e2436f88373994e61005dd50756ccd23322a43`, `/usr/lib/obsidian/obsidian.asar`, SHA-256 `42bf7f34782752f159d63c17ac6bac4ad01dd55709578f9879f76f8295abb2eb`.
- `app.css`: `1bca212a6bd589fbfbbb8db28b6274524e79de8d20a455e3b25ad69b358e4895`. `app.js`: `31c39502ad7ca49b003ea3fb2fef5889b00160c0290e548e3cc5c6506b8c4d31`. Las referencias numéricas son offsets de los miembros extraídos (CSS ASCII en las zonas citadas; JS en bytes). La evidencia estática anterior `ev_bdd909179b85b1e6db662a73b2b12025e2ce53602b38513e4f496550cdf1dd64` confirma el artefacto y la cobertura parcial de `app.js`.
- (Superado por la sección 9.) No se obtuvo observación interactiva de Obsidian: discovery CDP expiró; una segunda configuración sí registró la carga del ASAR, pero no presentó una ventana capturable por Xvfb. Por eso no se afirma paridad de animación, foco, texto de interfaz ni pixel a pixel. Los valores alternativos de CSS no resueltos por modo se conservan como alternativas, no como mediciones.

## 1. Wikilink y autocompletado

| Evidencia CSS | Comportamiento visual |
|---|---|
| `259387`, `268428`: `.suggestion-container` | Popup absoluto, superficie de sugerencia/primaria, borde `--background-modifier-border` y sombra `--shadow-s`, radio `--radius-m` (8 px), ancho máximo 500 px y alto máximo 300 px. |
| `271294`: `.suggestion` | Scroll vertical, 6 px de relleno (`--size-2-3`). |
| `271346`, `271596`, `271758`: `.suggestion-item` | Escritorio: `--font-ui-medium` (15 px), padding 6 px × 12 px, margen inferior 1 px, radio 4 px. Selección: `--background-modifier-hover`. |
| `.suggestion-highlight` | Énfasis de coincidencias en negrita (`700`); otro selector usa `--highlight-background`. |

**Contrato Rustdian:** parsear `[[nota]]` y `[[nota|alias]]` conservando destinos y rangos UTF-8; el alias no cambia el destino. `[[` abre la lista cerca del cursor; el texto ingresado filtra instantáneamente; flechas recorren, Enter/Tab aceptan y Esc cierra. No interceptar Enter/Tab sin popup. `Ctrl+Clic` (Cmd en macOS) sobre un vínculo resuelto abre la nota. Mantener comportamiento de clic normal y posiciones del editor. Resolver rutas explícitas antes que nombres simples y no elegir una coincidencia ambigua silenciosamente.

## 2. Backlinks y Outgoing Links

| Evidencia CSS/JS | Presentación o registro |
|---|---|
| `.backlink-pane` / `.outgoing-link-pane` | Scroll vertical; padding horizontal 12 px; superior 4 px para Backlinks y 12 px para Outgoing; inferior `max(safe-area, 32 px)`. |
| `.search-result-container` | Padding 4 px arriba, 1 px horizontal, 16 px abajo; encabezados `.tree-item-self` con `--nav-heading-color`, peso medio y sangría inicial 8 px. |
| `app.js:3015400…3015800` | `outgoing-link`, `outgoing-links:open`, ícono `lucide-link`. |

**Contrato Rustdian:** en la sidebar derecha, mostrar menciones enlazadas entrantes agrupadas por nota origen (línea/fragmento visible si está disponible) y enlaces salientes de la nota activa. Las menciones no enlazadas van en su propia sección. Al cambiar de nota o vault, cambiar los datos. Un índice dirigido en memoria (`petgraph`) se alimenta de Markdown del vault y se reemplaza o actualiza a partir del watcher; no leer todos los archivos en render. Usar identidad por ruta para notas homónimas y limpiar datos anteriores al cambiar de vault. No incluir los ejemplos de código como menciones. Los vínculos escritos en propiedades cuentan (§11).

## 3. Properties

| Evidencia CSS | Presentación |
|---|---|
| `.metadata-container` | Superficie transparente, sin borde externo ni radio; margen inferior `2rem`; el selector de vista desplaza la caja −4 px. |
| `334277`: `.metadata-properties-heading` | Padding 4 px, margen inferior 8 px, interlineado 1.2. |
| `.metadata-properties`, `.metadata-property` | Columna de filas clave/valor, gap de tema 0/3 px; radio de foco 6 px; fondo/contorno propios en hover y foco. |
| `.metadata-property-key`, `337220`, `.metadata-property-value` | Etiqueta con ícono y `--text-muted`; ancho configurable con variantes 7em/7.5em/9em. Valor en `--text-normal`, fuente menor `.875em`, separación 4 px; alto según variante `1.75 ×` / `2.25 ×` tamaño preferido. |

**Contrato Rustdian:** leer una cabecera YAML delimitada al inicio, respetar orden de claves y distinguir texto, lista, número, booleano y otros valores. Mostrar filas encima del contenido (debajo del título); no renderizar la cabecera válida una segunda vez como Markdown en lectura. No borrar ni reescribir YAML inválido ni modificar offsets del documento al mostrar las propiedades. La edición visual se describe en las opciones adicionales.

## 4. Graph View

| Token (`app.css`) | Valor |
|---|---|
| Fondo / texto | `--background-primary` / `--graph-text: var(--text-normal)` (`#1C1C1C`/`#DADADA` oscuro, `#FFFFFF`/`#222222` claro). |
| Nodo normal / en foco | `--graph-node: var(--text-muted)` (`#B3B3B3` oscuro, `#5C5C5C` claro) / `--graph-node-focused: var(--text-accent)`. |
| Arista | `--graph-line: var(--color-base-35, var(--background-modifier-border-focus))` (`#3F3F3F` oscuro, `#DADADA` claro). |
| Nodos especializados | No resuelto: `--text-faint`. Etiqueta: `--color-green` (`#44CF6E`/`#08B94E`). Adjunto: `--color-yellow` (`#E0DE71`/`#E0AC00`). |
| `.graph-controls` | Arriba a la derecha, 12 px de separación, 240 px de ancho, radio de menú 8 px, borde de menú y sombra `--shadow-s`. Cerrado: compacto, padding 6 px. Restablecer: inset derecho 36 px (`.mod-reset`). |
| `448443`: `.graph-control-section-header` | `--font-ui-small` (13 px), peso medio; cada sección padding 6 px × 12 px, separador de 1 px. |

`app.js:2364753` registra `graph:open`; la UI se deriva de `graph-controls` (`2369769`); sección de fuerzas (`2384780…2386450`) expone `centerStrength`, `repelStrength`, `linkStrength` y `linkDistance`. No se copia el algoritmo. En `rustdian`, la pestaña nativa usa el canvas acelerado por GPUI para pintar; la simulación de fuerzas corre en Rust, no en un shader. Rueda: zoom centrado en el puntero; arrastre de lienzo: paneo; al pasar por un nodo se distinguen nodo, vecinos y aristas incidentes; clic sin arrastre abre la nota. El estado de cámara corresponde a la pestaña y no se mezcla entre vaults. Exponer controles de fuerzas trazables a las claves de arriba con escala y defaults propios explícitos si no están corroborados.

## 5. Opciones adicionales de la Fase 5

La segunda extracción de REA, `ev_f3ff3cc12ff6d0b58674bd563dfb4721a24bb40456506242b7b5805c5881aed7`, confirma los siguientes controles en el mismo ASAR. Se usan los comportamientos documentados y controles propios de Rustdian.

| Evidencia en `app.js` | Opciones |
|---|---|
| `2378058–2380449` | Filtro de archivos, etiquetas, adjuntos, archivos existentes, huérfanos. Para el grafo local: profundidad, entrantes, salientes y enlaces entre vecinos. |
| `2380730–2383292` | Grupos con consulta, color, eliminación y orden de prioridad. |
| `2383472–2384697` | Flechas, umbral de texto, tamaño del nodo y grosor del enlace. |
| `2384919–2386121` | Fuerzas de centro, repulsión, enlace y distancia. |
| `2365054`, `2370286` | Animación del grafo. |
| `2648418–2648878` | Comandos para mostrar Backlinks, abrir la pestaña vinculada y alternar las menciones al pie. |
| `2652650–2653451`, `1309112–1309873` | Controles de plegado, contexto, filtro y orden. Las opciones de orden son nombre, modificación y creación, en ambos sentidos. |
| `3015702`, `3015867` | Comandos de enlaces salientes para la nota activa y para una nota específica. |

- [Ayuda oficial del grafo](https://obsidian.md/help/plugins/graph). El grafo admite zoom por teclado, paneo con flechas, arrastre, navegación por nodo, opciones de visualización y animación cronológica. El grafo local usa la nota de origen y tiene controles propios.
- [Ayuda oficial de enlaces entrantes](https://obsidian.md/help/plugins/backlinks). El panel puede plegar resultados, ampliar contexto, ordenar y filtrar. Las menciones sin enlace se muestran en una sección separada. También documenta pestañas vinculadas a una nota y menciones al pie del documento.
- [Ayuda oficial de enlaces salientes](https://obsidian.md/help/plugins/outgoing-links). Se distinguen vínculos existentes y menciones del nombre o alias de otra nota.
- [Ayuda oficial de propiedades](https://obsidian.md/help/properties). Los modos son visible, oculto y fuente. Los tipos documentados son texto, lista, número, casilla, fecha, fecha y hora, y etiquetas. La vista de fuente permite trabajar sobre el YAML original.
- [Ayuda oficial de vínculos internos](https://obsidian.md/help/links). Los destinos admiten rutas relativas al vault, encabezados y bloques. El texto mostrado por un alias pertenece al vínculo y se conserva por separado.

La implementación usa una interfaz propia. Para los controles cuya escala no se midió en una sesión interactiva, los rangos de cámara, fuerzas y visualización son convenciones de Rustdian.

### Decisiones de implementación

- El filtro del grafo admite términos, frases entre comillas, exclusión con `-`, `AND`, `OR` y los campos `file:`, `path:`, `content:` y `tag:`. Los grupos aplican el primer color coincidente en el orden elegido y usan una paleta seleccionable.
- Los adjuntos se muestran según el inventario visible y se revelan en el gestor de archivos del sistema. Un vínculo ambiguo queda sin resolver hasta usar una ruta explícita.
- La edición visual valida el nuevo valor y conserva el cuerpo de la nota. El guardado serializa el mapa YAML, lo que puede cambiar su formato y omitir comentarios. La vista de fuente permite editar YAML conservando manualmente su formato.

## 6. Checklist de aceptación

- **Wikilinks.** En una nota, escribí `[[`, filtrá por el nombre o alias de otra nota y recorré las sugerencias con las flechas. Confirmá con Enter o Tab y probá cerrar con Esc. Abrí el destino con Ctrl+Clic en Linux/Windows o Cmd+Clic en macOS. Probá un destino con alias, una ruta de carpeta y un encabezado o bloque.
- **Paneles.** Abrí Backlinks y Outgoing Links desde la paleta o la sidebar derecha. Cambiá de nota y revisá que las menciones correspondan a la nota activa. Probá plegar, filtrar, ampliar el contexto, ordenar y abrir una mención en su línea. Abrí una pestaña de enlaces vinculada a una nota y cambiá de nota en el editor.
- **Properties.** Abrí una nota con YAML de texto, número, lista, casilla, fecha y etiquetas. Alterná las vistas visible, oculta y fuente desde la paleta. Abrí el editor de propiedades con Ctrl/Cmd+; y verificá que el cambio se guarda en el encabezado. Probá un YAML inválido.
- **Grafo.** Abrí las vistas global y local desde la paleta. En los ajustes probá filtros, grupos, flechas, umbral de texto, tamaño, grosor, animación, fuerzas y restablecimiento. En el grafo local, variá la profundidad y los enlaces entrantes, salientes y entre vecinos. Usá la rueda para acercar, arrastrá el lienzo, pasá el mouse sobre un nodo y abrilo con clic.
- **Watcher.** Creá o editá desde fuera de Rustdian una nota con un vínculo visible en el grafo. Confirmá que incorpora o retira el nodo y las menciones. Al abrir otra bóveda, comprobá que el grafo y los paneles muestran su propio índice.

## 7. Revisión de arrastre y controles del grafo

La extracción de REA `ev_62095f0f7cb835e1f52d5ab3b9c7f0bea473de148ead4144bde672507433e1b6` incluye el renderizador en `app.js` y el simulador en `sim.js`. Las dos capturas de la revisión muestran la barra superior, los controles cerrados y el estado inferior.

| Evidencia | Comportamiento y ajuste en rustdian |
|---|---|
| `app.js:2115868–2116727`, `2118661–2119600`; `sim.js:16799–16860` | El arrastre de un nodo fija temporalmente sus coordenadas en el simulador. Al soltar, la simulación vuelve a moverlo. El arrastre de fondo desplaza la cámara. Un clic sin arrastre abre la nota. |
| `app.js:2369768–2370586`; `app.css:445347–445611`, `447475–448045` | Con el panel cerrado hay dos accesos por ícono, Ajustes y Animación. El segundo ejecuta la misma animación cronológica disponible en el panel. La referencia usa margen de 12 px, relleno de 6 px y 8 px entre acciones. Rustdian usa su propia barra compacta con los íconos existentes, estados de hover y tooltips. |
| Captura de la barra superior y las medidas de la Fase 1 | El chevron de pestañas queda junto al botón de la sidebar derecha. El espacio reservado equivale a la suma de los anchos de esos controles de ventana y del botón de la sidebar, incluidos sus márgenes. |
| `app.js:3194726–3195227`, `3222645–3223143`; `app.css:172146`, `468021–468210` | El indicador inferior de la referencia es del plugin Sync. La revisión posterior documenta cuándo aparece y retira el acceso a la carpeta de la bóveda. |

Para validar el arrastre, repetí el gesto sobre un nodo con zoom aplicado y desde el fondo. El nodo debe seguir el puntero y soltarlo debe dejar actuar a las fuerzas. La cámara conserva su posición durante el arrastre del nodo. Abrí y cerrá los ajustes, iniciá la animación desde el acceso compacto, y verificá sus estados de hover.

## 8. Estado de Sync y menú del grupo de pestañas

REA extrajo el mismo ASAR en `ev_4af1e93145dd0c6181c5aca096cc71c6d4c56cc25b6ae8ebfdf9010f14fc6841`. Las cuatro capturas del usuario muestran el estado inferior y el menú en ambas aplicaciones.

| Evidencia | Comportamiento |
|---|---|
| `app.js:3194040–3194930`, `3222580–3223145`; `app.css:172146–172351`, `468021–468210` | Sync crea el ícono al activarse el plugin. El tooltip encima usa el mensaje del servicio. El ícono y color dependen del estado calculado. Antes de la inicialización usa el indicador de actividad, sin bóveda remota usa la variante desconectada y una sincronización confirmada usa un check. Una barra vacía se oculta. Rustdian trabaja con bóvedas locales y retira el botón que abría la carpeta del grafo. |
| `app.js:1378490–1379530`, `1382108–1382900`; `app.css:79391–79472`, `201690–204583` | El chevron muestra Apilar/Desapilar, el cierre en bloque y la lista del grupo con ícono y marca de la activa. El modo apilado pertenece al grupo y presenta fichas laterales de las pestañas. El cierre omite pestañas fijadas. |
| `app.js:2827168–2827560`, `2609006–2609380`, `2390355–2391280`; `i18n/es.txt` | Marcadores agrega la acción cuando hay destinos marcables. El número corresponde a esos destinos. El diálogo crea un grupo con título opcional y permite guardarlo dentro de otro grupo. Una nota aporta su ruta, y un grafo global aporta su configuración. |
| `app.css:248035–249626`; capturas 3 y 4 | Filas con ícono y título, un separador para el cierre y otro para la lista de pestañas. Los títulos largos se recortan dentro del menú y la marca activa ocupa una columna propia. Rustdian usa tamaños y superficies de su sistema de menú. |

En Rustdian, el apilado usa fichas laterales seleccionables en el panel activo. El menú de la pestaña conserva las acciones de nota y permite fijarla. El cierre en bloque guarda los cambios pendientes antes de cerrar las pestañas sin fijar. Los marcadores se guardan por bóveda y se pueden abrir desde la barra lateral. Incluyen notas y el grafo global con sus filtros, grupos, fuerzas y opciones de visualización. Los grupos de marcadores admiten un título y un grupo padre.

Fuentes para los flujos de referencia. [Pestañas](https://obsidian.md/help/tabs) · [Marcadores](https://obsidian.md/help/plugins/bookmarks)

### Validación del menú y el estado inferior

- Abrí el grafo y revisá que la esquina inferior quede libre. Al volver a una nota, aparecen sus indicadores de edición.
- Abrí el chevron en un grupo con varias pestañas. Elegí una desde la lista y comprobá la marca de la activa. Apilá el grupo, alterná entre sus fichas laterales y volvé a la disposición horizontal.
- Marcá las pestañas de un grupo con una nota y un grafo global. Guardá un grupo con nombre y volvé a abrir ambos destinos desde Marcadores. El grafo recupera las opciones guardadas.
- Fijá una pestaña desde `⋮`, modificá una nota sin fijar y cerrá todas desde el chevron. La nota se guarda y la pestaña fijada queda abierta.

## 9. Mediciones en ejecución (Obsidian 1.15.1)

Reemplaza las convenciones propias de las secciones 4 y 5 y el límite declarado en "Evidencia y límites": Obsidian ahora corre aislado con `tools/parity/reference.sh` y se consulta con `tools/parity/cdp.mjs`. Los valores son observaciones del programa en marcha (estilos calculados, estado del renderizador y mensajes del simulador), no código portado.

### Grafo

| Aspecto | Valor medido |
|---|---|
| Radio del nodo | `clamp(3·√(peso+1), 8, 30)` × tamaño. El peso cuenta los enlaces en ambos sentidos. En pantalla escala con `√zoom`. |
| Zoom | ×1,5 cada 120 px de rueda, entre 1/128 y 8, anclado en el puntero. Avanza 15 % de la distancia por cuadro y se detiene a menos de 1 %. |
| Etiqueta | `14 + radio/4` px, interlineado 1,25, a 5 px del nodo, escala `√zoom`. Opacidad `1 + log2(zoom) − umbral`, limitada a 0–1. |
| Hover | Lo no relacionado baja a opacidad 0,2 y el nodo pasa a `--interactive-accent`. Ambos conservan 90 % de la diferencia por cuadro. La etiqueta baja 15 px y mantiene al menos su tamaño normal. |
| Flechas | 8 px, color del texto, opacidad `zoom − 0,3` limitada a 0–0,5. |
| No resuelto | `--text-faint` a opacidad 0,5. |
| Controles de fuerza | Centro 0–1 (0,5187), repulsión 0–20 (10), enlace 0–1 (1), distancia 30–500 (250). Coeficientes: centro y enlace `(100^u − 1)/99`, repulsión `u³`. |
| Otros controles | Umbral −3–3 en pasos de 0,1 (0). Nodo y línea 0,1–5 (1). |
| Simulación | Orden: centro, enlaces, repulsión, colisión. Repulsión ∝ 1/d. Enlace dividido por el menor peso de los extremos y repartido según el peso. Colisión de radio 60 y fuerza 0,5, sin control visible. Velocidad ×0,6. Temperatura −2,28 % por paso, desde 1 al abrir y 0,3 al cambiar. |
| Panel | Abierto, con las cuatro secciones plegadas. 240 px, secciones 6 × 12 px, encabezado 24,9 px, filas de 31 px, interruptor 34 × 19 px (150 ms), deslizador de 69,8 px con perilla de 16 px. |

El test `the_simulation_reproduces_obsidian` compara un paso y el equilibrio con datos del original. Diferencia máxima de forma: 4,4 px (Obsidian varía hasta 10 px entre corridas).

### Grupos, animación y teclado

| Aspecto | Valor medido |
|---|---|
| Grupos | Consulta con la misma sintaxis que el panel de búsqueda; gana el primer grupo que coincide. Colores de los nuevos, en orden: `e05252 e0b152 b1e052 52e052 52e0b1 52b1e0 5252e0 b152e0 e052b1`. |
| Selector de color | Es el de Chromium: 234×252 px, área de 232×138, barra de tono, valores RGB, HSL o HEX. Rustdian lo dibuja propio; el cuentagotas queda deshabilitado. |
| Animación histórica | Agrega las notas por fecha. Paso visible `1 + ⌊v·t⌋`, con `v = clamp(0,5·√pasos, 5, 100)` por segundo. |
| Nodo nuevo | Junto al promedio de sus vecinos ya ubicados o, si no tiene, en un anillo alrededor de los demás. |
| Teclado | `+` y `-` acercan y alejan 1,1 por cuadro de 1/60 s; las flechas mueven 1000 px/s y con `Shift`, el triple. |
| Guardado | `.obsidian/graph.json`, con los nombres de Obsidian y sin tocar los campos desconocidos. |

### Tipografía

Inter es variable y GPUI no aplica el eje `wght` en Linux, por lo que los pesos 500, 600 y 700 se veían como 400. `assets/fonts/inter/Inter-*.ttf` son instancias estáticas de la misma fuente (`opsz` 14). Chromium no aplica ajuste óptico por tamaño. Los pesos 620, 640, 660, 680 y 900 son de los títulos.

### Diferencias abiertas de la fase

- **Barra derecha.** Falta dividirla y sacar pestañas a otra ventana.
- **Menús.** Quedan deshabilitados los que dependen de funciones de otras fases: ventana nueva, historial de versiones, lienzo y base.
- **Grafo.** Falta el cuentagotas del selector de color: necesita el portal del escritorio (`Screenshot.PickColor`) y una dependencia directa de `ashpd`, a decidir.
- **Barra de estado.** Falta el ícono de Sync: el servicio es de Obsidian.
- **Vista previa de una nota.** No se puede escribir ni marcar tareas dentro de ella.

El grafo global se abre en la pestaña activa y un clic en un nodo abre la nota en esa misma pestaña; con Ctrl, en una nueva al lado. Atrás vuelve al grafo.

## 10. Properties y barra de estado (medido en Obsidian 1.15.1)

Ventana de 1360 × 860, tema oscuro, con mouse y teclado reales.

### Tipo elegido y tipo del valor

- Un valor sin tipo conocido (un objeto, o una lista con algo que no es texto) se ve como JSON en `--text-warning`, en un renglón cortado con "…", con el ícono `file-question`. No se edita ahí. Los nulos de una lista no cuentan ni se ven.
- El tipo elegido para un nombre ignora mayúsculas y rige solo si el valor encaja: texto con texto, número con número, casilla con sí o no, fecha con una fecha o vacío, y lista o etiquetas con un texto o una lista de textos. Un valor vacío encaja siempre.
- Si no encaja, el valor se ve según lo que es, el ícono es el del tipo elegido y a la derecha hay un aviso: `alert-triangle` de 16 px en `--text-warning`, caja de 28 × 25 a 2 px de los bordes, radio 4, fondo naranja al 15 % con el puntero encima y la ayuda «Error de tipeo, se esperaba Número».
- El aviso, o elegir en el menú un tipo que no encaja, abre «¿Mostrar como number?»: «Tus datos de text no son compatibles. Se adaptarán para ajustarse al nuevo formato.», con Actualizar (en acento, con el foco) y Cancelar. Los tipos van con su nombre interno: `text`, `multitext`, `number`, `checkbox`, `date`, `datetime`, `unknown`. Abierta desde el aviso, el botón no muestra el anillo hasta usar Tab.
- Actualizar muestra el valor como el tipo elegido y pone el foco en él. La nota cambia al salir del campo en texto y número (`[a, 1]` → `a,1`, `42` → `"42"`, `hola` → vacío) y recién al editar en listas, casillas y fechas.
- Elegir un tipo nunca reescribe el valor por sí solo.
- Diferencia a propósito: un objeto pasado a texto queda como su JSON. Obsidian guarda `[object Object]` y pierde el dato.
- Límites: Obsidian también toma como fecha algunos valores raros (`42` es 2042) y rustdian los marca con el aviso. Un cambio de `.obsidian/types.json` hecho por otro programa se lee al abrir la bóveda.
- En el panel de toda la bóveda, el menú de varias propiedades elegidas tiene Tipo de propiedad ▸ (Automático en rojo y los seis tipos) y Eliminar propiedades.

### Medidas del bloque

| Elemento | Valor |
|---|---|
| Columna de la nota | 700 px, centrada en el ancho menos 12 px reservados para la barra de desplazamiento. El bloque empieza 4 px a la izquierda del texto. Padding 8 px arriba y abajo, margen inferior 32 px. |
| Encabezado | "Propiedades", 16/19,2 px, peso 500, padding 4 px, margen inferior 8 px. Un clic pliega el bloque. |
| Fila | 29 px (texto, lista) o 28 px (fecha, casilla, número), separación 3 px, radio 6 px. |
| Clave y valor | Ícono de 16 px en una caja de 20 × 28. Clave hasta x = 144. Valor con padding 4 × 8, 14/21 px. |
| Contorno | Hover 1 px `--background-modifier-border-hover`. Foco 2 px `--background-modifier-border-focus`. La celda en edición usa `--background-modifier-hover`. |
| `tags` | Pastilla de 21 px, acento al 10 %, × de 14 px, separación 6 px. |
| Otras listas | Texto normal y × en `--text-faint`, sin fondo. `aliases` muestra `[[…]]` literal. |
| Casilla | 16 px, radio 4 px, tilde del CSS original en `--background-primary`. |
| Fecha | `dd/mm/aaaa`, cifras de ancho fijo, barras tenues, glifo de 12 px y botón de nota diaria (22 px). |
| Añadir propiedad | 29 px de alto, radio 5 px, hover con fondo y `--text-normal`. |
| Sin valor | "Sin valor" en `--text-faint`. |

### Comportamiento

| Acción | Resultado |
|---|---|
| Clic en el ícono | Menú de 190,5 px: Tipo de propiedad ▸, Cortar, Copiar, Pegar, Eliminar. Submenú: Automático (con el tipo entre paréntesis solo si está en uso), Casilla de verificación, Fecha, Fecha y hora, Lista, Número, Texto. En `tags`, `aliases` y `cssclasses` no hay Automático, se suma su tipo propio (Etiquetas, Alias) y todo está deshabilitado. |
| Enter en la clave | Renombra y pasa al valor. |
| Enter en el valor | Guarda y enfoca la fila. En listas agrega el elemento y sigue en el campo. |
| Escape | Descarta lo escrito y enfoca la fila. Con sugerencias abiertas, primero las cierra. |
| Fila enfocada | Ver «Filas de propiedades». |
| Retroceso en una lista vacía de texto | Selecciona la última pastilla. |
| Tipo de un valor vacío | El que esa propiedad tiene en el resto de la bóveda, recordado durante la sesión. |
| Clic en el texto | Pone el cursor en esa letra; arrastrar selecciona, doble clic toma la palabra. |
| Alta | Fila nueva con la clave en edición. Si queda sin nombre, desaparece. |
| Sugerencias | Clave: `aliases`, `cssclasses` y las propiedades de la bóveda que la nota no tiene. Valor: los ya usados en esa propiedad y, en `tags`, todas las etiquetas. `[[` busca notas. Coincidencias en negrita, primera opción elegida salvo en listas sin texto. |

### Filas de propiedades: teclado, selección, orden y errores (medido en Obsidian 1.15.1 en ejecución, 2026-12-24)

**Quién tiene el teclado.** Título de la nota, encabezado «Propiedades», cada fila, «Añadir propiedad» y el texto, en ese orden. El que lo tiene lleva un anillo de 2 px `--background-modifier-border-focus`.

| Desde | Tecla | Resultado |
|---|---|---|
| Primera línea del texto | ↑ | «Añadir propiedad»; con el bloque plegado, el encabezado; sin propiedades, el título elegido entero. |
| Título | ↓ | El encabezado; sin propiedades, el texto. Enter y Tab van al texto. |
| Encabezado | ← / → | Pliega y despliega. |
| Encabezado | ↑ / ↓, `j` | El título elegido entero / la primera fila, o el texto si está plegado. |
| Fila | Enter, Espacio | El valor, elegido entero. `A` deja el cursor al final e `i` al principio. |
| Fila | ← o `h` / → o `l` | La clave, con el cursor al final / el valor. |
| Fila | ↑, `k`, Shift+Tab / ↓, `j`, Tab | Fila anterior (o el encabezado) / siguiente (o «Añadir propiedad»). |
| Añadir propiedad | Enter, Espacio | Alta. ↑ va a la última fila y ↓ al texto. |
| Fila o Añadir | `o` | Alta. |
| Fila o Añadir | Inicio, Alt+↓ | El texto. |
| Fila | Shift+↑ / Shift+↓ | Elige esta fila y la vecina; si las dos ya lo estaban, suelta la primera. |
| Fila o Añadir | Ctrl+A | Elige todas. Escape las suelta. |
| Fila | Supr | Borra las elegidas, o la fila, sin preguntar. Sigue la fila que quedó en su lugar. Sin ninguna, el texto. |
| Fila | Ctrl+C, Ctrl+X | Las elegidas o la fila, como YAML sin `---`. Ctrl+V las agrega y combina. |
| Casilla | Espacio / Enter, Escape | La cambia / vuelve a la fila. |

Con dos o más elegidas, Enter y las letras de edición no hacen nada. En el panel lateral no hay encabezado y no se sale hacia el título ni el texto.

**Mouse.** Alt + clic en el ícono suma o quita la fila; Shift + clic, todas hasta ella. Clic derecho en el ícono abre su menú sin soltar las elegidas. «Eliminar» borra solo esa fila; Cortar y Copiar toman las elegidas. Una elegida lleva el acento al 15 %.

**Encabezado, clic derecho.** Añadir propiedad · Ordenar ▸ (Nombre (A-Z), Nombre (Z-A)) · Borrar propiedades, en rojo. El original ordena solo lo que se ve y lo guarda con el próximo cambio; rustdian lo guarda en el momento (difiere a propósito). Plegado, la flecha queda a la vista con el acento.

**Arrastre.** Desde el ícono, tras 10 px. La fila sigue al puntero con fondo `--background-primary`, radio 4 y sombra `0 2px 8px`; en su lugar queda un hueco con el acento al 30 % y radio 5. El lugar es el más cercano a la esquina de la fila arrastrada. Las demás se corren en 300 ms con `cubic-bezier(.2, 0, 0, 1)`. Al soltar vuelve en `distancia / 1,2` ms, entre 150 y 320. Escape no lo cancela.

**Modo fuente.** No hay bloque: se ve el YAML, con fuente monoespaciada de 14 px y `--text-muted`.

**YAML que no se puede leer.**

- Vista en vivo: el YAML a la vista, de color `--text-error`. Donde está el error, un carácter blanco sobre ese color.
- Lectura y panel: caja `--text-error` al 10 %, relleno 4 × 8, radio 4. «Propiedades inválidas», 16 px y peso 500, y el botón «Mostrar fuente», 14 px, que pasa a edición con el cursor al principio.

### Campo de fecha (medido con teclado y mouse reales)

- Se edita por partes: día, mes, año y, en "Fecha y hora", hora, minutos y a.m./p.m. (sin esta última donde la región usa 24 horas). Un clic elige la parte; en otro lugar del campo, la primera.
- La parte elegida: 19 px de alto, 1 px más ancha de cada lado, `#99C8FF` con texto negro (oscuro) o `#3064CE` con texto blanco (claro). Son colores del sistema, no del tema.
- Dos cifras: día y mes 20 px, barra 5, coma 7, dos puntos 4, espacio 3.
- **Cifras.** Pasa sola a la parte siguiente con dos cifras o cuando otra ya no cabe (`7` → `07`). Fuera de rango toma el extremo: `35` → `31`, `00` → `01`. El año no pasa nunca y conserva las últimas cuatro (`20251` → `0251`).
- **Flechas.** Izquierda y derecha cambian de parte; arriba y abajo suman y restan, y dan la vuelta en los extremos. Vacía, arriba pone el mínimo y abajo el máximo; en el año, arriba pone el actual.
- `Retroceso` y `Supr` vacían la parte (`dd`, `mm`, `aaaa`, `--`, `---`). `Inicio` y `Fin` no hacen nada.
- `Tab` recorre las partes y después el glifo del calendario, con un anillo de 18 px y 2 px de grosor (`#959595` u `#E9C277`); ahí `Enter` abre el calendario. `Mayús+Tab` vuelve.
- Una fecha que no existe o a la que le falta una parte **vacía el valor** al confirmar. `Escape` descarta.
- El botón de la nota diaria está solo en "Fecha".
- Copiar y pegar usan `aaaa-mm-dd`: no se midió en el original.

### Texto de varios renglones

- Renglones de 21 px con 4 px arriba y abajo; el texto largo se parte. `Mayús+Enter` agrega un renglón y lo pegado conserva los suyos.
- Arriba, abajo, `Inicio` y `Fin` van por renglón visible; en el primero, arriba va al principio y en el último, abajo va al final. Con `Ctrl`, `Inicio` y `Fin` van a los extremos. Tres clics eligen el renglón.
- Los valores con varios renglones no se sugieren.

### Calendario del campo de fecha

El original abre el selector nativo de Chromium, con los colores y la letra del sistema. Por decisión del usuario (2026-12-23) Rustdian usa uno propio con el diseño de Obsidian; esta diferencia es deliberada.

- Se abre con un clic en el glifo del campo, 4 px debajo de él, en el mes de la fecha guardada o en el actual. Superficie de menú: `--background-secondary`, borde de 1 px, radio 8, padding 8, `--shadow-s`.
- Encabezado: "enero de 2026" (13 px, peso 600) y flechas de 28×24. Un clic en el título muestra los doce meses del año, y las flechas pasan a mover un año.
- Seis semanas desde el lunes, celdas de 28 px, 12 px. Elegido: acento con `--text-on-accent`. Hoy: `--text-accent`. Fuera del mes: `--text-faint`. Hover y foco del teclado: `--background-modifier-hover`.
- Pie: "Borrar" vacía el valor y "Hoy" pone la fecha actual. En "Fecha y hora" se conserva la hora.
- Teclado: flechas por día y semana, `RePág` y `AvPág` por mes, `Enter` elige, `Escape` cierra. Escribir un número lo cierra y edita el campo.

### YAML guardado

Listas con sangría de 2, comillas dobles solo cuando hacen falta, nulos vacíos, textos de varias líneas con `|-`. El test `frontmatter_is_written_in_the_measured_layout` usa la salida del original.

### Barra de estado

27 px de alto, padding 4 × 8 × 4 × 4, separación 4 px, 12 px. Orden: enlaces entrantes ("1 enlace entrante", "2 entrantes"), propiedades (oculto si no hay), ícono de modo, palabras y caracteres.

El conteo excluye el frontmatter. Los caracteres son unidades UTF-16. El guion y el apóstrofo forman parte de la palabra; el punto y la coma, solo entre cifras. El test `text_stats_match_the_measured_counts` usa once textos medidos.

## 11. Barra derecha (medido en Obsidian 1.15.1)

Ventana de 1360×860, barra de 300 px, tema oscuro. La barra original no tiene título de panel: debajo de las pestañas viene la fila de botones o directamente el contenido.

### Pestañas

Orden: Enlaces entrantes (`links-coming-in`), Enlaces salientes (`links-going-out`), Etiquetas (`tags`), Todas las propiedades (`archive`), Esquema (`list`). "Propiedades del archivo" (`info`) aparece como sexta al hacer clic en "N propiedades" de la barra de estado. Cada pestaña mide 28×25 con paso de 31 px; si no entran, la tira se desplaza hasta mostrar la activa.

Clic derecho en una pestaña: Cerrar, Fijar o Desfijar, Vincular con pestaña... o Desvincular pestaña, Mover a una nueva ventana y, en la activa, Dividir a la derecha y Dividir abajo. Al vincular, la nota bajo el puntero se tiñe con el acento al 50 %.

### Fila de botones y filtro

- 40 px de alto, padding 8, botones centrados de 28×24 con separación de 2, radio 4, ícono de 16. Activo: fondo hover y texto normal.
- Con el filtro visible la fila mide 78 px. Campo de 30 px, margen 4 0, padding 4 8 4 30, 13 px, anillo de foco de 2 px, texto de ayuda "Escriba para empezar a buscar...".
- El menú de orden sale en el clic +2 px; si no entra a la derecha, se abre hacia la izquierda. Marca a la derecha de la opción activa.

| Panel | Botones |
| --- | --- |
| Entrantes | Colapsar resultados (`list`), Mostrar más contexto (`move-vertical`), Cambiar el orden (`sort-asc`), Mostrar filtro de búsqueda (`search`) |
| Salientes | ninguno |
| Etiquetas | Cambiar el orden, Mostrar etiquetas anidadas (`folder-tree`, activo al inicio), Expandir/Colapsar todo, Mostrar filtro |
| Todas las propiedades | Cambiar el orden, Mostrar filtro |
| Esquema | Mostrar filtro, Autodesplazar a la sección actual (`gallery-vertical`), Colapsar/Expandir todo |

### Filas y grupos

- Contenido con padding lateral 12, inferior 32 y superior 4 (12 en Salientes, Etiquetas y Propiedades del archivo).
- Fila: 24,9 px de alto, margen inferior 2, padding 4 8 4 24, 13/16,9 px, texto atenuado; hover con fondo y texto normal. Contador de 12 px a la derecha, tenue (atenuado en hover).
- Cabecera de sección: igual, padding 4 8, peso 500, texto normal; tenue cuando está plegada. Ayuda "Clic para colapsar" / "Clic para expandir".
- Hijos: 17 px más de sangría por nivel, guía de 1 px a 12 px del borde del padre.
- Plegar y desplegar: altura en 100 ms y chevron girando 90° en 100 ms `ease-in-out`.

### Menciones

- Caja sobre `--background-primary` con anillo de 1 px, radio 4 y margen 4 0 8. Mención: padding 8 20 8 12, 12/15,6 px, separador de 1 px. Coincidencia con texto normal sobre amarillo al 30 %.
- Hover: fondo `--text-selection` (acento al 33 % en oscuro y al 20 % en claro), texto normal, flechas de 22×18 arriba y abajo a la derecha (suman un bloque de contexto por clic) y, en las menciones sin enlace, botón "Enlace" de 23 px de alto.
- Los enlaces de una misma línea comparten fila; cada mención sin enlace tiene la suya. El contador cuenta menciones.
- Sin contexto se muestra la línea, con 100 caracteres a cada lado y "..." donde se corta. "Más contexto" muestra el párrafo o el ítem de lista entero.
- El filtro es por archivo: queda el archivo cuyo nombre o contenido contiene el texto, con todas sus menciones.
- "Menciones sin enlace" empieza plegada y sin contador. Vacíos: "No se encontraron enlaces entrantes." y "No se encontraron menciones sin enlace.".
- Los vínculos de las propiedades cuentan en el grafo y en los paneles, solo si ocupan todo el valor entre comillas (`rel: "[[Nota]]"`). Su fila muestra `clave: valores`, una por propiedad, antes de las del cuerpo.
- Clic: abre la nota con el cursor al comienzo de la coincidencia, que queda resaltada.
- Salientes: destino con ícono `link` de 14 px, o `file-plus` y ayuda "No creado aún" si falta. Si la nota está en una carpeta, la carpeta va debajo (11,05/14,4 px, tenue; fila de 39,3 px). `[[Nota#Título]]` tiene su propia fila: ícono `heading`, el título y la nota debajo. "Menciones no enlazadas" empieza abierta y cada mención agrega el destino en una etiqueta de 23,6 px.

### Etiquetas, propiedades y esquema

- El botón de plegar etiquetas dice siempre "Expandir todo", aunque alterne. El de Esquema sí cambia de texto e ícono.
- Etiquetas de toda la bóveda sin `#`. El padre suma los usos de sus hijas. Orden inicial: frecuencia descendente y, a igual frecuencia, nombre. Clic: busca `tag:#nombre`. El filtro compara la ruta completa y conserva los padres.
- Propiedades de toda la bóveda con el ícono de su tipo; `tags`, `aliases` y `cssclasses` siempre están. Clic: busca `["nombre"]`.
- Esquema: el encabezado de la sección del cursor queda activo. Clic: salta y deja resaltada la línea. Vacío: "No se encontraron encabezados.".
- Propiedades del archivo: filas de 29 px sin separación, línea inferior de 1 px, clave de 135 px, texto de 13 px; "Añadir propiedad" de 24,9 px con ícono de 14.

## 12. Autocompletado y pares automáticos (medido en Obsidian 1.15.1)

Reemplaza el comportamiento de la sección 1.

### Cuándo se abre

- Solo al escribir, no al mover el cursor dentro de un enlace. Si ya está abierto, sigue al mover el cursor dentro del mismo enlace.
- `Esc` lo cierra hasta el próximo cambio de texto. Flechas circulares; `Enter` y `Tab` aceptan.
- `[[` sin texto no tiene fila elegida: Abajo elige la primera, Arriba la última y Enter no hace nada. En los demás casos la primera viene elegida.
- Aparece 5 px debajo de la línea, alineado con lo que sigue a `[[` o a `#`.

### Listas

| Texto | Filas | Al aceptar |
|---|---|---|
| `[[` | Notas por modificación reciente, carpeta debajo (`Carpeta/`), y al final los destinos que no existen | `[[Nota]]` |
| `[[Nota#`, `[[#` | Encabezados en orden, con `H1`…`H6` a la derecha. Sin encabezados: "Encabezado" | `[[Nota#Título]]` |
| `[[Nota#^`, `[[Nota^` | Todos los bloques sin marcas, con su id debajo si lo tienen | `[[Nota#^id]]`; si no hay id lo crea en la nota destino |
| `[[##`, `[[^^` | Encabezados o bloques de toda la bóveda, con la ruta debajo (`Prueba > bloque1`) | igual |
| `[[Nota\|` | Una fila: lo escrito, o "Texto mostrado" tenue si está vacío; destino debajo; ícono `forward` | `[[Nota\|texto]]`, o `[[Nota]]` si está vacío |
| `#` | Etiquetas de la bóveda | `#etiqueta ` con espacio |

- Id nuevo: 6 dígitos hexadecimales. Va al final del párrafo (` ^84f09b`); si el bloque es un encabezado, en un párrafo propio debajo.
- Sin coincidencias: "No se encontraron resultados"; Enter acepta lo escrito.

### Medidas

- Contenedor: máximo 500×300, borde 1, radio 8, sombra `--shadow-s`; 500 de ancho fijo cuando muestra las ayudas, si no el del contenido. Lista con padding 6.
- Fila: padding 6 12, margen inferior 1, 15/19,5 px; segunda línea 12/15,6 px atenuada; dato a la derecha atenuado, a 12 px y con 4 de margen final. Coincidencias en peso 700.
- Ayudas (solo en la lista de notas), centradas, padding 8, separación 12, 12/15,6 px: "# para enlazar el encabezado", "^ para enlazar bloques", "| para cambiar el texto mostrado".

### Pares automáticos

- `[`, `(`, `{`, `"`, `'` y `` ` `` escriben su cierre si lo que sigue es espacio, fin de línea o un cierre. Las comillas no se duplican al lado de una letra (`a"b`, `don't`).
- Escribir el cierre que ya está delante solo avanza. Retroceso entre un par vacío borra los dos.
- Con texto seleccionado lo envuelven, y también `*`, `_`, `~` y `=`. La selección se conserva.

## 13. Mover, combinar y actualizar enlaces (medido en Obsidian 1.15.1)

- **Mover archivo a...** abre un selector (fase 4, §5) con las carpetas de la bóveda, `/` primero. `Enter` mueve; si no hay coincidencias la fila es lo escrito con «Presione Enter para crear» y debajo «No se encontraron carpetas.». `shift ↵` crea la carpeta escrita.
- **Combinar el archivo entero con...** abre el mismo selector con notas (recientes si no se escribió nada). `Enter` agrega el texto debajo, `shift ↵` arriba, `ctrl ↵` crea una nota nueva. Entre los dos textos queda al menos una línea en blanco. Propiedades: conserva el orden del destino, une las listas y en los demás casos gana el valor de la nota combinada, salvo que esté vacío. Después abre el destino y elimina la nota combinada.
- **Actualizar enlaces**: al renombrar, mover o combinar, si para algún enlace cambian los archivos que puede nombrar (§13.1) y por eso se escribe distinto se pregunta «¿Quiere actualizar los enlaces internos que enlazan a este archivo?» y «Esto afectará N enlaces en M archivo(s).», con `Siempre actualizar`, `Solo una vez` y `No actualizar`. Mover una nota de nombre único no cambia nada y no pregunta. Se corrigen wikilinks, embeds, enlaces Markdown (espacios como `%20`, conserva `.md`) y los del encabezado YAML; se conserva el encabezado, y también el texto mostrado salvo que fuera el nombre o la ruta del archivo, que pasa a ser el nuevo. El código no se toca. Los nombres no distinguen mayúsculas.

### 13.1 Qué archivo nombra un enlace

Leído en `getLinkpathDest` y `fileToLinktext` (`app.js`, desplazamientos `1556016` y `1558490`) y comprobado llamándolos.

- Se busca por el nombre de archivo, sin distinguir mayúsculas: primero tal como está escrito si tiene un punto y si no, con `.md`.
- Un nombre solo con un único archivo llega siempre. Si hay varios, o el enlace trae carpeta: `./` y `../` parten de la carpeta de la nota; gana el que tiene exactamente esa ruta desde la raíz; si no, los que terminan con lo escrito, primero los de la carpeta de la nota o más adentro y después por ruta más corta. Con `/` adelante solo vale la ruta exacta.
- Al escribir uno. *Más corta*: el nombre si ningún otro archivo se llama igual, y si no la ruta desde la raíz. *Relativa*: `../` por cada carpeta que haya que subir, sin `./`. *Absoluta*: la ruta desde la raíz, sin `/` adelante. Las notas van sin `.md`, salvo en los enlaces Markdown.
- Enlace Markdown: `[nombre](ruta.md)`; sin texto si no es una nota. Solo se escapan espacios, `\` y caracteres de control.

### Diálogos

| Parte | Valor |
| --- | --- |
| Fondo | claro `rgba(220,220,220,.34)`, oscuro `rgba(10,10,10,.34)` (0,4 × 0,85) |
| Ventana | 560 px, padding 16, radio 12, borde `#DADADA` / `#3F3F3F`, sin animación; botón de cerrar de 24 px a 6 px de arriba y 12 de la derecha |
| Sombra | `0 1.8px 7.3px .07`, `0 6.3px 24.7px .114` y claro `0 15px 30px .1` / oscuro `0 30px 90px .2` |
| Título | 15 px, peso 600, margen inferior 11,25 |
| Párrafos | 15/19,5 px, margen vertical 15 (colapsado) |
| Botones | fila con margen superior 22,5, separación 8, alto 30, padding 12, 13 px, radio 5; peligro `#E93147` / `#FB464C` |
| Foco | aro de 3 px `#BDBDBD` / `#555555`; empieza en la acción principal |
| Casilla | 15 px a la izquierda, separación 6, «No preguntar de nuevo» |

Eliminar: «Eliminar archivo» o «Eliminar carpeta», «¿Está seguro de que quiere eliminar "nombre.md"?», «Será movido a la papelera de su sistema.» y, si la carpeta tiene contenido, «Esta carpeta no está vacía.» y «Si continúa, todos los archivos en esta carpeta serán eliminados.». Botones `Cancelar`, `Eliminar`. Si la papelera falla **no** se borra: «No se pudo mover «X» a la papelera del sistema.». Combinar: botones `Combinar`, `Cancelar`.

## 14. Vista previa al pasar por un enlace (medido en Obsidian 1.15.1)

Complemento «Vista previa» (`page-preview`), activado de fábrica. Capturas y medidas con el puntero real, ventana de 1360×860.

### Cuándo aparece

- Leyendo una nota alcanza con dejar el puntero sobre el enlace. En el resto (búsqueda y menciones, editor, encabezado de pestaña, explorador, propiedades, marcadores, esquema y grafo) hace falta `Ctrl`, tenido de antes o apretado después sin salir del elemento y dentro de los 2 s del último movimiento. Cada origen se cambia en Preferencias.
- Aparece a los 300 ms con una transición de opacidad de 80 ms, curva `--anim-motion-swing`. Salir antes la cancela.
- Queda mientras el puntero esté sobre el enlace, sobre ella o sobre otra vista abierta desde ella. Al salir de todo espera 300 ms y se va sin transición. Una nueva del mismo origen reemplaza a la anterior al mostrarse.
- Los enlaces de adentro abren otra vista encima.

### Lugar

- A 10 px por debajo del enlace y con su mismo borde izquierdo. Si no entra (margen de 10 px con la ventana), arriba; si tampoco, del lado con más lugar y con el alto recortado. Nunca se sale por la derecha: el borde queda a 10 px.
- En el grafo se ubica respecto del puntero, a 10 px por arriba y por abajo.

### Contenido

| Parte | Valor |
| --- | --- |
| Caja | borde 1 `--background-modifier-border`, radio 8, `--shadow-s`, fondo `--background-primary` |
| Nota | 450 px de ancho, hasta 400 de alto con desplazamiento, margen interno 32, texto 16/24 |
| Abrir | botón de 24 px a 4 px de arriba y de la derecha, ícono `maximize-2` de 16 |
| Propiedades | plegadas; desplegarlas se recuerda para las siguientes |
| Resultado de búsqueda | la nota entera, en la línea encontrada, con su bloque iluminado |
| Sección | su título con 8 px debajo (no 16) y su texto |
| Encabezado o bloque | solo esa parte; si no está, «Imposible encontrar “X” en NOTA» como título de nivel 5 |
| Imagen | hasta 450 px de ancho, sin margen |
| Otro archivo | ícono de 16 y nombre centrados, 13,125/17,06 px atenuado, margen 8, fondo `--background-secondary-alt` |
| Sin crear | `"X" no se ha creado todavía. Haga clic para crearla.`, 16/20,8 px centrado y atenuado, margen 20, mismo fondo; el clic la crea |

Preferencias › Vista previa: título «Requerir Ctrl para desencadenar la vista previa de página al ponerse encima», filtro «Filtrar...» y un interruptor por origen: Búsqueda, Enlaces Entrantes y Enlaces Salientes · Vista previa (apagado) · Editor · Encabezado de pestaña · Explorador de archivos · Vista de propiedades · Marcadores · Esquema · Vista gráfica. «Bases» no está porque rustdian no tiene bases.

Dos reglas del texto que salieron de esta medición: leyendo, el nombre de un bloque (`^id` al final, o solo en su renglón) no se muestra; y un enlace bajo el puntero toma `--link-color-hover` con el subrayado del mismo color, también si la nota no existe.

### Escribir adentro (medido el 2026-12-24)

- Un clic sobre el texto pasa la vista a edición, con el cursor donde se hizo. Vale para la nota entera, una sección (su título queda fijo arriba), un bloque y una nota al pie. Las imágenes, los archivos y las notas sin crear no se editan.
- Borde de 1 px más contorno de 2 px, los dos en `--background-modifier-border-focus`. El alto pasa a ser el del texto en edición, con 32 px debajo; en una nota al pie, 12 × 16 px.
- La vista no se va al sacar el puntero. `Escape` o un clic afuera la cierran. Un comando que no es de edición también.
- Una casilla se marca con un clic sin entrar en edición.
- Lo escrito llega enseguida a la pestaña que tenga la nota; si no hay ninguna, al archivo a los 2 s o al cerrar la vista.

Límites propios: adentro no se autocompleta `[[` ni se abren imágenes en el visor. Si la nota cambió afuera y no se reconoce el lugar, no se escribe y la barra de estado lo dice.

En el esquema, las propiedades y el panel de notas al pie vinculados a una nota, el contenido sigue a esa nota y no a la activa. Al elegir un resultado de búsqueda, su renglón queda en el medio.

## 15. Notas al pie (medido en Obsidian 1.15.1)

Complemento «Vista de notas al pie» (`footnotes`), apagado de fábrica. Agrega la última pestaña de la barra derecha.

### Panel

| Parte | Valor |
| --- | --- |
| Panel | margen 12 arriba y a los lados |
| Fila | margen interno 6, separación 4, radio 4; línea de 1 px `--background-modifier-border` debajo, salvo en la última |
| Número | 13,125/19,69 px, cifras de ancho fijo, atenuado; tenue si la nota no se usa |
| Texto | 13,125/19,69 px, con 12 px libres a la derecha |
| Editando | fondo `--background-modifier-hover`, borde de 2 px `--background-modifier-border-focus`, sin línea |
| Botón | 24×24, `maximize-2` de 16, a 4 px de arriba y de la derecha; tooltip «Abrir enlace» |

- Orden por primer uso; al final, tenues, las que no se usan. De dos con el mismo nombre vale la primera. Sin ninguna: «No se encontraron notas al pie.»
- Un clic edita ahí mismo, con el cursor donde se hizo. Enter agrega un renglón con sangría. Escape o un clic afuera termina.
- El botón lleva a la definición y la ilumina.

### Vista previa

450 px de ancho, margen 12×16, texto 13,125/19,69 px y el mismo botón. Se ubica a 10 px de la caja de las letras subidas, no del renglón. Si la nota no existe: fondo `--background-secondary-alt`, 16/24 px centrado y atenuado, «La nota al pie [^x] no se encontró. Haga clic para crearla.»; el clic la agrega al final.

Diferencia abierta: en el panel, las casillas de una nota no se pueden marcar con un clic.
