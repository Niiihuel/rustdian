# Fase 6 — Settings y pulido de pestañas

Referencia observada en Obsidian Desktop 1.15.1. REA 6.10.1 extrajo `/usr/lib/obsidian/obsidian.asar` en `ev_2e9d7db7f7cddb9ddb60bbe6a6c5efdf073843657b2b7dd01f0843bdc4fd4ef2`. Los offsets corresponden a los miembros extraídos. La captura del usuario muestra la unión de la pestaña activa con el panel, el cierre y la acción de nueva pestaña. El diseño de Rustdian conserva sus propias superficies y componentes.

## Evidencia del modal

| Zona | Evidencia en el ASAR |
|---|---|
| Dimensiones | `app.css:70699–71050` define ancho del 90% y alto del 85% de la ventana, máximos de 1100 × 1000 px, radio de 12 px y borde de 1 px. `140597–142024` define la navegación lateral con base del 25%, rango de 200–250 px, separador y scroll independiente. |
| Categorías | `274442–275254`. Texto de interfaz de 13 px, relleno de 4 × 8 px, radio de 8 px y superficie de hover para la categoría activa. La navegación usa el fondo secundario. El contenido usa fondo primario y tarjetas con fondo primario alternativo y divisores de 1 px. |
| Filas | `74083–74725` y `143288–144023`. Grupos con radio de 12 px y relleno de 20 px. Título de 13 px y peso normal, descripción atenuada y control a la derecha. |
| Controles | `277708–279679` describe el switch apagado, encendido con acento, foco visible y deshabilitado a opacidad 0,5. `216929–218286` describe el selector. `238805–240663` describe pista, relleno, thumb y hover de sliders. `153300–154579` describe las teclas en monoespaciada, acciones de quitar/restaurar y conflictos. |
| Datos | `app.js:3265740` expone tamaño de texto de 10–30 px, paso 1. `3285019` expone sangría de 2–8, paso 1, default 4. `3281260` y `3282206` registran ancho legible y números de línea. `3291920–3294326` registra ubicación de notas, formato y sintaxis de vínculos. `autoSave` no aparece como preferencia en el ASAR. |

## Ventana de ajustes (medida en ejecución)

Reemplaza a la interfaz propia anterior. Medidas a 900 × 700 px, tema oscuro.

- **Ventana:** aparte, de 900 × 700 y centrada sobre la principal, con el título "Preferencias - bóveda". La opción "Abrir ajustes en una ventana nueva" viene activada; sin ella se abre como recuadro dentro de la ventana.
- **Barra de título:** 30 px con el borde, fondo secundario y texto de 13 px en negrita. Botones de 44 px de ancho.
- **Navegación:** 225 px con el borde. Buscador de 200 × 30 a 12 px del borde. Grupos con relleno vertical de 12 px y título de 12 px, peso 600, tenue y con 8 px de relleno.
- **Sección:** 188 × 24,9 px, relleno de 4 × 8, radio 8 y 2 px entre una y otra. Ícono de 16 px y texto de 13 px a 24 px. La activa y la que está bajo el puntero llevan el fondo de hover.
- **Contenido:** relleno de 48 px arriba, 32 px a los lados y 64 px abajo, más 12 px para la barra de desplazamiento.
- **Grupo:** fondo `#232323`, radio 12. Entre grupos, 24 px. Su título mide 15 px, peso 600, con 16 px a los lados y 16 px abajo.
- **Fila:** relleno de 20 px, línea de 1 px entre filas y 12 px entre el texto y el control. Nombre de 13/16,9 px; descripción de 12/15,6 px, apagada y a 4 px.
- **Controles:** interruptor de 40 × 22 con círculo de 18; lista y botón de 30 px de alto; campo de 220 × 30; deslizador de 100 × 4 con círculo de 16 y su valor a la izquierda; flecha de 16 px en las filas que abren otra página.
- **Página interior:** barra con flecha para volver y título de 13 px, peso 600. El contenido empieza a 48 px.
- **Atajos y complementos:** filas compactas, relleno de 8 × 16. Buscador de 30 px a 16 px del borde. Filtros redondeados de 25,6 px ("Todos", "Asignados", "Asignados por mí", "No asignados"). Cada atajo es una etiqueta redondeada de 20 px con su cruz; sin atajo dice "Vacío". Al agregar uno muestra "Presione las teclas..." en color de acento. Los interruptores de complementos miden 34 × 19.
- **Buscar ajustes:** reemplaza la navegación por las secciones con coincidencias, cada una con sus filas a 32 px del borde. Muestra tres por sección y después "N más". Lo encontrado va en negrita.
- **Menú de cinta y comandos fijados:** filas de 40 px con ícono, nombre, cruz para quitar y agarre para reordenar.

### Opciones que funcionan

| Sección | Opciones |
|---|---|
| Acerca de | Versión, ayuda |
| Apariencia | Tema base (con "Adaptar al sistema"), color de acento, fuentes, tamaño y ajuste rápido con Ctrl + rueda |
| Interfaz | Barra de título de pestaña, menú de cinta y sus botones, ventana de ajustes aparte |
| Editor | Vista y modo por defecto, estado, título en línea, ancho legible, saltos estrictos, propiedades, plegado, números de línea, guías, pares automáticos, listas inteligentes, tabulación |
| Archivos y enlaces | Archivo al abrir, foco en pestañas nuevas, ubicación de notas y adjuntos, enlaces, todos los tipos, papelera, exclusiones, reconstruir caché |
| Complementos | Compositor, enlaces entrantes, notas diarias, paleta, plantillas y selector |

### Sin equivalente

Cuenta, licencias, actualizaciones, idioma, temas y CSS de la comunidad, Llavero, Sync, Canvas, Bases, Vim, corrector ortográfico, zoom y menús nativos. No se muestran controles que no hacen nada.

## Pestañas

`app.css:78768` documenta ancho base de 200 px, máximo de 320 px y curva de unión de 10 px. `186344–187967` y `190737–194354` documentan separación de pestañas, superficie activa, cruce con el borde del contenido, cierre de 14 px y estados de foco, hover, activa y fijada. `app.js:1378490–1379530` registra las acciones del grupo, `1382108–1382900` el apilado, `1394947–1395690` el fijado y `2517361–2518394` navegación por teclado.

Rustdian usa una pestaña activa conectada al contenido con radios propios y una línea continua. La pestaña inactiva muestra el cierre al pasar el puntero, la fijada muestra su ícono y los nombres largos se recortan. Mantener el acceso al botón de más y al chevron cuando el grupo ocupa poco espacio. Selección con clic, cierre con clic medio, arrastre para ordenar y mover entre grupos, navegación circular por teclado y reapertura de una pestaña cerrada. El arrastre y la reapertura preservan el documento y su identidad dentro de la sesión. La compatibilidad con ventanas independientes queda fuera de este pulido.

Fuentes de los flujos. [Settings](https://obsidian.md/help/settings) · [Hotkeys](https://obsidian.md/help/hotkeys) · [Tabs](https://obsidian.md/help/tabs)

## Recuperación de archivos (medida en ejecución)

Viene activada. Guarda capturas del texto de cada nota **fuera de la bóveda** y permite volver a una anterior.

### Reglas

- Se intenta una captura cuando una nota cambia en disco y cuando se abre. Si pasaron menos de *Intervalo* minutos desde la última de esa nota, queda pendiente y se reintenta cada minuto. Si el texto es igual al de la última, no se guarda.
- Valores iniciales: 5 minutos y 7 días. Las vencidas se borran al abrir la bóveda y cada hora. Se guardan en `.obsidian/file-recovery.json` como números (`intervalMinutes`, `keepDays`); un campo vacío o fuera de rango queda en su mínimo (0 y 1).
- Comando "Recuperación de archivos: Abrir capturas guardadas". Abre en la nota actual, con su versión más nueva elegida.

### Ventana

- 90 % × 85 % de la ventana, máximo 1100 × 1000. Desde los ajustes se abre en la ventana de ajustes. Cruz de 24 px a 6 px de arriba y 12 px de la derecha.
- **Izquierda:** 250 px con el borde, fondo secundario. Buscador de 30 px a 8 px ("Elegir un archivo..."). Al enfocarlo ofrece las notas con capturas, por orden alfabético, que contienen lo escrito (hasta 100; filas de 31,5 px, relleno 6 × 12, texto de 15 px). Lista con relleno 8 y filas de 46,4 px: relleno 8, 4 px entre filas, radio 4, fecha de 13/16,9 ("mié., 23 de dic. de 2026 22:28") y tamaño de 10,4/13,5 apagado. La elegida lleva el acento de fondo y texto blanco.
- **Derecha:** barra de 47 px con borde abajo (relleno 8 40 8 16), nombre de la nota en 15 px, "Mostrar cambios" con interruptor chico, "Copiar" y "Restaurar esta versión". Debajo el texto en 16/20,8 con relleno 24 sobre el fondo de campo.
- Vacía: "Por favor seleccione un archivo a la izquierda para ver sus capturas."; sin ninguna captura: "No se encontraron capturas.".
- Teclado: ↓ desde el buscador pasa a la lista, ↑ en la primera vuelve; Enter elige; Escape cierra la lista de sugerencias y después la ventana.
- **Restaurar** escribe esa versión en la nota, la guarda como captura nueva y avisa "Se ha restaurado exitosamente la versión del hace 3 minutos".

### Mostrar cambios

Compara con la versión anterior (con nada si es la primera). Texto de 15/19,5 y relleno 0 8 en cada renglón.

- Renglones quitados en rojo al 20 % y agregados en verde al 20 %, primero todos los quitados del bloque y después los agregados. El lado más corto se completa con renglones vacíos de color.
- Si los dos renglones de un par comparten más de la mitad, las palabras distintas llevan el color al 40 %. Una palabra son letras sin acento, números y `_`; cualquier otro signo cuenta solo.
- Se ven 3 renglones iguales alrededor de cada cambio. El resto se pliega en "N lines folded" (en inglés también en el original; 13 px, apagado, centrado, 8 px arriba y abajo, acento al pasar el puntero) si son más de 5 en una punta o más de 10 entre dos cambios. Un clic los muestra.

### Ajustes

"Intervalo de captura", "Longitud del historial", "Capturas" (botón "Ver") y "Limpiar historial" (botón rojo suave "Limpiar"). Limpiar pregunta con texto en naranja y avisa "Capturas limpiadas.".

## Medidas agregadas en la segunda pasada

- **Como recuadro** (sin ventana propia): 90 % × 85 %, máximo 1100 × 1000. La navegación mide el 25 %, entre 200 y 250 px. El contenido no pasa de 700 px y se centra; el margen nunca baja de 32 px. El título de una página interior sigue ese margen.
- **Lista bajo un campo:** a 5 px del campo, con la coincidencia en negrita. Las carpetas se buscan por texto seguido; los archivos por letras salteadas, el mejor primero.
- **Añadir exclusión:** 560 × 210 px. Campo a 34,3 px del título, ayuda de 13/16,9 tenue a 8 px y botones a 37,5 px. La lista ofrece al final "+ lo escrito", que se agrega tal cual.

### Listas y páginas que faltaban describir

- **Lista desplegable:** botón de 30 px, 10,4 px a la izquierda y 31,2 a la derecha, flechas de 13 px a 8,45 del borde. La lista es la que dibuja Chromium: pegada abajo, no más angosta que el botón, borde `#858585`, filas de 24 px con 11 a los lados. La señalada va en `#444` sobre `#99c8ff`.
- **Elegir un archivo** (plantillas, archivo al abrir): botón de 30 px con el nombre, la cruz para vaciarlo y flechas de 14 px. Abre a 35 px una lista de 242 px con buscador («Escriba para empezar a buscar...»), filas de 29 px y 300 de alto como máximo.
- **Fuentes:** página propia para interfaz, texto y monoespaciada. Arriba las elegidas, en orden de uso, que se arrastran y se quitan. Sin ninguna: «No hay ninguna fuente personalizada en uso ahora mismo. Añada una abajo.» Abajo, buscador y fuentes instaladas, cada una escrita con su fuente. Un nombre que no está se puede agregar igual, con «No se ha detectado esta fuente en su sistema.»
- **Comandos fijados:** `+` de 24 px junto al título, que abre la paleta para elegir. Cada fila lleva el ícono del comando; uno que ya no existe, un signo de pregunta y su identificador. Vacío: «No se encontraron comandos.»
- **Vista previa de página:** filas de 35 px como mínimo con interruptor chico, un lugar por fila, y buscador «Filtrar...».
- **Complementos:** interruptor chico. Con el complemento encendido aparecen antes el engranaje (si tiene página) y el `+` de atajos (si tiene comandos), que abre los atajos ya filtrados. El cambio vale en el momento.
- **Resultados de la búsqueda de ajustes:** en el orden de las secciones y, adentro, en el de las filas.
- **Ctrl + rueda** sobre una nota cambia el tamaño del texto de a 1 px, entre 10 y 30, si «Ajuste rápido de tamaño» está activado.

### Ayuda, bóveda de prueba e información de depuración

- **Ayuda:** ventana propia con logo de 90 px, nombre y versión, y una tarjeta de 492 px con cuatro filas: documentación, Discord, foro y bóveda de prueba.
- **Bóveda de prueba:** carpeta temporal nueva cada vez, que solo puede escribir el usuario.
- **Información de depuración:** texto en un recuadro y los botones «Copiar al portapapeles», «Bóveda de prueba» y «Listo».

## Borrar (medido el 2026-12-24)

- **Pestañas:** la del archivo borrado vuelve al anterior de su historial. Sin historial queda vacía, y se cierra si el panel tiene otras. Vale también si el archivo se borra desde afuera. Rustdian no la toca si tiene cambios sin guardar.
- **Papelera del sistema que falla:** «No se pudo mover «nota.md» a la papelera del sistema. Para eliminarlo de todos modos, cambia el ajuste «Archivos eliminados».», con el botón «Preferencias».
- **Botón rojo:** con el foco al abrir. `Tab` pasa al otro.

### Adjuntos sin uso

Se pregunta después de borrar la nota, si solo ella los usaba. Un clic afuera no cierra esta ventana.

- 560 px. Texto a 26,3 px del título. Debajo, centrados, dos botones de 28 × 24 con 4 px entre ellos: «Árbol de archivos» y «Galería». El activo lleva `--background-modifier-active-hover` y su ícono el acento.
- La vista mide 526 px, con 200 de alto como mínimo, y se desplaza. Al pie, línea de 1 px y botones con 16 px alrededor.
- **Árbol:** filas de 29,3 px con 2 entre ellas, radio 8 y 17 px por nivel, con guía. Casilla de 15 a 24 px, ícono de 16 a 45 y nombre de 13 px a 65. Lo elegido lleva el acento al 15 % y texto normal; lo demás, texto apagado y fondo solo con el puntero encima. Carpetas primero. Una carpeta marca o desmarca todo lo de adentro, y está marcada solo si todo lo está.
- **Galería:** cuatro columnas con 4 px entre ellas. Imagen recortada a un cuadrado de radio 4, con sombra abajo y borde de 1 px. Casilla de 18,4 px a 8 px de la esquina. Los demás archivos, ícono y nombre. Van primero los enlazados y después los incrustados.

Diferencias: en el original la casilla de un archivo queda mal dibujada si se hace clic justo sobre ella (la fila sí cambia); en rustdian cambian las dos. Las esquinas de las imágenes de la galería no se redondean.

## Complementos opcionales (medido en ejecución)

Apagados de fábrica, como en el original. Encenderlos o apagarlos tiene efecto en el momento: comandos, cinta, páginas de ajustes y pestaña de la barra derecha.

### Comandos diagonales (`slash-command`)

- `/` abre la lista al comienzo de un renglón o después de un espacio, mientras se escribe. Se cierra sin resultados o con un espacio, y borrar no la vuelve a abrir.
- Sale desde la `/`, con el ancho de su contenido, 500 px como máximo, y 300 de alto. Filas de 31,5 px con margen 6×12, coincidencias en negrita y el atajo en una pastilla, pegada al texto en la fila más larga.
- Enter o un clic borra lo escrito desde la `/` y ejecuta el comando.

### Creador de notas únicas (`zk-prefixer`)

- «Crear nueva nota única» usa la hora con el formato `YYYYMMDDHHmm`. Si alguna nota ya empieza así, avanza la menor unidad que cambie el texto (minuto, hora, día, semana, mes, año) hasta una libre.
- Abre en edición, con el cursor al final del título.
- «Añadir enlace interno único» escribe `[[nombre]]` con el cursor detrás del nombre. Con una selección, `[[nombre selección]]` y queda elegido lo de adentro.
- Ajustes, en `.obsidian/zk-prefixer.json`: `folder`, `template` y `format`.
- Diferencias abiertas: el aviso de plantilla inexistente no tiene el botón «Ajustes»; con varios cursores, el enlace va solo en el principal.

### Nota aleatoria (`random-note`)

Botón en la cinta (dado) y comando. Con `Ctrl`, en otra pestaña.

### Espacios de trabajo (`workspaces`)

- Botón en la cinta (`lucide-layout`) y cuatro comandos: «Cargar disposición de espacio de trabajo», «Guardar disposición», «Guardar y cargar otra disposición» y «Gestionar disposiciones de espacio de trabajo».
- Una disposición guarda los paneles, sus pestañas y las barras laterales. No guarda el texto, ni las carpetas desplegadas, ni las notas recientes.
- **Ventana:** 560 px. Campo de 30 px a 11,3 px del título, «Guardar la disposición de espacio de trabajo actual como...», y «Guardar» a 8 px. Debajo, a 16 px, línea `--divider-color` y una fila por disposición: nombre 15/19,5, «Modificada hace…» 12/15,6 tenue, «Cargar» y una cruz («Borrar disposición»). 20 px entre filas, 13 px hasta la primera. La activa lleva la etiqueta `ACTIVA`.
- Enter guarda, vacía el campo y deja la ventana abierta. Un nombre repetido reemplaza al anterior en su lugar. Sin nombre: «Por favor ingrese un nombre para la nueva disposición.» Al guardar: «Disposición guardada satisfactoriamente.»
- **Selector:** «Escriba el nombre de la disposición...»; vacío, «No se han encontrado disposiciones guardadas.»
- «Guardar disposición» guarda en la activa, o abre la ventana si no hay. «Guardar y cargar otra» guarda antes la activa. Borrar no pide confirmación.
- Se guardan en la configuración de rustdian y no en `.obsidian/workspaces.json`, que tiene el formato de Obsidian.
