# Especificación Fase 0: Extracción de Tokens y Design System

## Evidencia y origen (`rea`)

- **Artefacto inspeccionado**: `/usr/lib/obsidian/obsidian.asar`
- **SHA-256 del ASAR**: `42bf7f34782752f159d63c17ac6bac4ad01dd55709578f9879f76f8295abb2eb`
- **Versión observada (`package.json`)**: `1.15.1`
- **Archivo CSS analizado**: `app.css` (`600,178 bytes`, SHA-256 `1bca212a6bd589fbfbbb8db28b6274524e79de8d20a455e3b25ad69b358e4895`)
- **Alcance Clean-Room**: Únicamente se documentan valores numéricos, fórmulas cromáticas y tokens CSS como referencia de diseño. Ningún código ni asset propietario es copiado a `rustdian`.

---

## 1. Paleta de Colores (Dark y Light)

### 1.1 Escala base (`--color-base-*`) y acento raíz

En `body`:

| Token CSS | Valor exacto |
|---|---|
| `--accent-h` | `258` |
| `--accent-s` | `88%` |
| `--accent-l` | `66%` |

Escala monocromática en `.theme-dark` vs `.theme-light`:

| Token CSS | `.theme-dark` | `.theme-light` |
|---|---|---|
| `--color-base-00` | `#1C1C1C` | `#ffffff` |
| `--color-base-05` | `#212121` | `#fcfcfc` |
| `--color-base-10` | `#232323` | `#fafafa` |
| `--color-base-20` | `#282828` | `#f6f6f6` |
| `--color-base-25` | `#2e2e2e` | `#efefef` |
| `--color-base-30` | `#333333` | `#e4e4e4` |
| `--color-base-35` | `#3f3f3f` | `#dadada` |
| `--color-base-40` | `#555555` | `#bdbdbd` |
| `--color-base-50` | `#666666` | `#ababab` |
| `--color-base-60` | `#999999` | `#707070` |
| `--color-base-70` | `#b3b3b3` | `#5c5c5c` |
| `--color-base-100` | `#dadada` | `#222222` |
| `--mono-0` | `black` (`#000000`) | `white` (`#ffffff`) |
| `--mono-100` | `white` (`#ffffff`) | `black` (`#000000`) |

Fórmulas de acento derivadas:

| Token CSS | `.theme-dark` | `.theme-light` |
|---|---|---|
| `--color-accent` | `hsl(258, 88%, 66%)` (`#8A5CF5`) | `hsl(258, 88%, 66%)` (`#8A5CF5`) |
| `--color-accent-1` | `hsl(255, 89.76%, 75.9%)` (`#A68AF9`) | `hsl(257, 88.88%, 70.95%)` (`#9973F7`) |
| `--color-accent-2` | `hsl(253, 92.4%, 85.14%)` (`#C6B4FC`) | `hsl(255, 89.76%, 75.9%)` (`#A68AF9`) |

---

### 1.2 Tokens semánticos requeridos (Dark y Light)

| Token CSS | Definición en `app.css` | Resuelto `.theme-dark` | Resuelto `.theme-light` |
|---|---|---|---|
| `--background-primary` | `var(--color-base-00)` | `#1C1C1C` | `#FFFFFF` |
| `--background-primary-alt` | `var(--color-base-10)` | `#232323` | `#FAFAFA` |
| `--background-secondary` | `var(--color-base-20)` | `#282828` | `#F6F6F6` |
| `--background-secondary-alt` | Dark: `var(--color-base-30)` / Light: `var(--color-base-05)` | `#333333` | `#FCFCFC` |
| `--background-modifier-hover` | `color-mix(in oklch, var(--mono-100) 6.7%, transparent)` | `hsla(0, 0%, 100%, 0.067)` | `hsla(0, 0%, 0%, 0.067)` |
| `--background-modifier-active-hover` | `color-mix(in oklch, var(--interactive-accent) 10%, transparent)` | `hsla(258, 88%, 66%, 0.10)` | `hsla(257, 88.88%, 70.95%, 0.10)` |
| `--background-modifier-border` | `var(--color-base-30)` | `#333333` | `#E4E4E4` |
| `--background-modifier-border-hover` | `var(--color-base-35)` | `#3F3F3F` | `#DADADA` |
| `--background-modifier-border-focus` | `var(--color-base-40)` | `#555555` | `#BDBDBD` |
| `--background-modifier-form-field` | Dark: `var(--color-base-25)` / Light: `var(--color-base-00)` | `#2E2E2E` | `#FFFFFF` |
| `--text-normal` | `var(--color-base-100)` | `#DADADA` | `#222222` |
| `--text-muted` | `var(--color-base-70)` | `#B3B3B3` | `#5C5C5C` |
| `--text-faint` | `var(--color-base-50)` | `#666666` | `#ABABAB` |
| `--text-on-accent` | `white` | `#FFFFFF` | `#FFFFFF` |
| `--text-accent` | Dark: `var(--color-accent-1)` / Light: `var(--color-accent)` | `hsl(255, 89.76%, 75.9%)` | `hsl(258, 88%, 66%)` |
| `--divider-color` | `var(--background-modifier-border)` | `#333333` | `#E4E4E4` |
| `--divider-color-hover` | `var(--interactive-accent)` | `hsl(258, 88%, 66%)` | `hsl(257, 88.88%, 70.95%)` |
| `--interactive-normal` | Dark: `var(--color-base-30)` / Light: `var(--color-base-00)` | `#333333` | `#FFFFFF` |
| `--interactive-hover` | Dark: `var(--color-base-35)` / Light: `var(--color-base-10)` | `#3F3F3F` | `#FAFAFA` |
| `--interactive-accent` | Dark: `var(--color-accent)` / Light: `var(--color-accent-1)` | `hsl(258, 88%, 66%)` (`#8A5CF5`) | `hsl(257, 88.88%, 70.95%)` (`#9973F7`) |
| `--interactive-accent-hover` | Dark: `var(--color-accent-1)` / Light: `var(--color-accent-2)` | `hsl(255, 89.76%, 75.9%)` (`#A68AF9`) | `hsl(255, 89.76%, 75.9%)` (`#A68AF9`) |

---

## 2. Tipografía

### 2.1 Familias tipográficas (`body`)

| Token CSS | Valor exacto en `app.css` |
|---|---|
| `--font-default` | `ui-sans-serif, -apple-system, BlinkMacSystemFont, system-ui, "Segoe UI", "Google Sans Flex", Roboto, "Inter Variable", "Inter", "Apple Color Emoji", "Segoe UI Emoji", "Segoe UI Symbol", sans-serif` |
| `--font-monospace-default` | `ui-monospace, SFMono-Regular, "Cascadia Mono", "Roboto Mono", "DejaVu Sans Mono", "Liberation Mono", Menlo, Monaco, "Consolas", "Source Code Pro", monospace` |
| `--font-interface` | `var(--font-interface-override), var(--font-interface-theme), var(--default-font, "??"), var(--font-default)` |
| `--font-text` | `var(--font-text-override), var(--font-text-theme), var(--font-default)` |
| `--font-monospace` | `var(--font-monospace-override), var(--font-monospace-theme), var(--font-monospace-default)` |

**Fuentes exactas extraídas de `obsidian.asar` con `rea`**:
- `--font-interface` y `--font-text`: **`Inter Variable`** (`public/InterVariable.woff2` y `public/InterVariable-Italic.woff2`, descomprimidas sin pérdida con `woff2_decompress` a `assets/fonts/inter/InterVariable*.ttf`).
- `--font-monospace`: la primera instalada de la lista de `--font-monospace-default`; la última es **`Source Code Pro`**, que viene con la app (`public/SourceCodePro-{Regular,Italic,Bold,BoldItalic}.ttf` en `assets/fonts/source-code-pro/`).

### 2.2 Escala tipográfica y pesos (`body`)

| Token CSS | Valor exacto |
|---|---|
| `--font-ui-smaller` | `12px` |
| `--font-ui-small` | `13px` |
| `--font-ui-medium` | `15px` |
| `--font-ui-large` | `20px` |
| `--font-text-size` | `16px` |
| `--font-smallest` | `0.8em` (`12.8px` sobre `16px`) |
| `--font-smaller` | `0.875em` (`14px` sobre `16px`) |
| `--font-small` | `0.933em` (`~14.93px` sobre `16px`) |
| `--line-height-normal` | `1.5` |
| `--line-height-tight` | `1.3` |
| `--font-thin` .. `--font-black` | `100`, `200`, `300`, `400`, `500`, `600`, `700`, `800`, `900` |

---

## 3. Espaciados y Radios

### 3.1 Escala de espaciados (`body`)

| Token CSS | Valor exacto |
|---|---|
| `--size-2-1` | `2px` |
| `--size-2-2` | `4px` |
| `--size-2-3` | `6px` |
| `--size-4-1` | `4px` |
| `--size-4-2` | `8px` |
| `--size-4-3` | `12px` |
| `--size-4-4` | `16px` |
| `--size-4-5` | `20px` |
| `--size-4-6` | `24px` |
| `--size-4-8` | `32px` |
| `--size-4-9` | `36px` |
| `--size-4-10` | `40px` |
| `--size-4-12` | `48px` |
| `--size-4-16` | `64px` |
| `--size-4-18` | `72px` |

### 3.2 Radios de borde (`body`)

| Token CSS | Valor exacto |
|---|---|
| `--radius-s` | `4px` |
| `--radius-m` | `8px` |
| `--radius-l` | `12px` |
| `--radius-xl` | `24px` |

---

## 4. Medidas base del Shell e Íconos

### 4.1 Dimensiones del Shell (`body` y reglas de layout)

| Token / Regla | Valor exacto en `app.css` | Notas |
|---|---|---|
| `--header-height` | `40px` | Altura de `.view-header` (`padding: 0 var(--size-4-3)` = `0 12px`). |
| `--titlebar-height` | `30px` | Barra superior de ventana. |
| `--ribbon-width` | `44px` | Ancho de `.workspace-ribbon` (`0px` cuando `body:not(.show-ribbon)`). Padding: `8px 4px 12px`. |
| `--divider-width` | `1px` | Grosor estándar de divisores (`--divider-width-hover: 3px`, `--border-width: 1px`). |
| `--status-bar-height` *(derivado)* | **No existe como variable CSS en `app.css`** | `.status-bar` define `min-height: 18px`, `padding: var(--size-4-1)` (`4px`, y `padding-inline-end: 8px`), `font-size: 12px`, borde superior `1px`, y `.status-bar-item` tiene `padding: 3px 4px; line-height: 1` (`18px` interno). Altura total efectiva: **`26px`** (`27px` incluyendo borde superior `1px`). En `AppTheme` se modela `status_bar_height = px(26.0)` con `status_bar_min_content_height = px(18.0)`. |

### 4.2 Escala de Íconos

Los íconos que distribuye Rustdian (`assets/icons/lucide`) son dibujos de Lucide y Feather: los 268 coinciden con los de sus paquetes publicados (comprobado el 2026-12-28; ver [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md)). Lo que sigue describe cómo los registra Obsidian y sirve de referencia para nombres y tamaños.

En `app.js` de Obsidian 1.15.1 los íconos vectoriales se registran en dos tablas internas (`viewBox="0 0 24 24"`, `stroke="currentColor"`, `stroke-width="2"`, `stroke-linecap="round"`, `stroke-linejoin="round"`):
- `vO` (44 íconos propios de Obsidian, ej. `vault`, `sidebar-toggle-button-icon`, `right-triangle`, `tab-frame`).
- `xb` (1,935 íconos vectoriales base usados por el shell, ej. `folder`, `folder-open`, `files`, `file`, `search`, `git-fork`, `calendar-check`, `settings`, `sun`, `moon`, `plus`, `bookmark`, `tag`, `terminal`, `chevron-right`, `chevron-down`, `pin`, `x`).

| Token CSS | Valor exacto | Stroke width |
|---|---|---|
| `--icon-xs` | `14px` | `2px` |
| `--icon-s` | `16px` | `2px` |
| `--icon-m` (default `--icon-size`) | `16px` | `2px` |
| `--icon-l` | `18px` | `1.75px` |
| `--icon-xl` | `32px` | `1.25px` |
| `--icon-opacity` / `hover` / `active` | `0.85` / `1.0` / `1.0` | — |

---

## 5. Pestañas, íconos, sombras y texto (medido el 2026-12-24)

### 5.1 Pestañas

| Token CSS | Oscuro | Claro |
|---|---|---|
| `--tab-container-background` | `#282828` | `#f6f6f6` |
| `--tab-background-active` | `#1c1c1c` | `#ffffff` |
| `--tab-inner-background-hover` | blanco 6,7 % | negro 6,7 % |
| `--tab-text-color` / `-active` | `#666666` / `#b3b3b3` | `#ababab` / `#5c5c5c` |
| `--tab-text-color-focused-active-current` | `#dadada` | `#222222` |
| `--tab-divider-color` / `--tab-outline-color` | `#3f3f3f` / `#333333` | `#dadada` / `#e4e4e4` |
| `--tab-font-size`, márgenes del contenedor | 13 px, 8 px | igual |

### 5.2 Íconos

`--icon-opacity` es 0,85 en reposo y 1 con el puntero encima, con el botón apretado, activo o con su menú abierto. Colores: `--text-muted`; activo, `--text-accent`.

### 5.3 Sombras (desplazamiento vertical, desenfoque, opacidad del negro)

| Sombra | Oscuro | Claro | Dónde |
|---|---|---|---|
| `--shadow-s` | 1 2 .121 · 3,4 6,7 .179 · 15 30 .3 | 1 2 .028 · 3,4 6,7 .042 · 15 30 .07 | menús, sugerencias, tooltips, vistas previas |
| `--shadow-l` | 1,8 7,3 .071 · 6,3 24,7 .112 · 30 90 .2 | igual · 15 30 .1 | ventanas y paletas |
| `--input-shadow` | 2 4 .15 · 1 1,5 .1 · 1 2 .2, filo blanco .09 | 1 2 .065, filo negro .12 | botones y listas desplegables |
| `--input-shadow-hover` | 2 3 .3 · 1 1,5 .2 · 1 2 .4, filo blanco .16 | 1 2 .1, filo negro .17 | los mismos con el puntero encima |
| `--slider-thumb-shadow` | 0 2 .1 · 2 6 .1 | igual | perilla de los deslizadores |

Con el foco, un botón cambia la sombra por un anillo de 3 px en `--background-modifier-border-focus`. El botón rojo tiene la misma sombra y no cambia de color con el puntero encima.

### 5.4 Transiciones con el puntero encima

- Botones y listas: fondo y sombra, 150 ms `ease-in-out`.
- Divisores: caja de 3 px, con la línea de 1 px en su borde. Entera pasa a `--divider-color-hover` en 200 ms `ease-in-out`, y sigue así mientras se arrastra.
- Íconos: opacidad, 140 ms `ease-in-out`.

### 5.5 Texto

- El original dibuja el texto en grises, sin corrección de gamma. GPUI la aplica: se la anula con `ZED_FONTS_GAMMA=1.0` y `ZED_FONTS_GRAYSCALE_ENHANCED_CONTRAST=0.0` al arrancar, salvo que ya estén definidas.
- Los títulos llevan `letter-spacing: -0.015em`, que GPUI no tiene. `tools/fonts/track.rs` escribe una copia de la fuente con ese ajuste en los avances: `Inter-Title.ttf`, familia `Rustdian Title`. Con otra fuente elegida en los ajustes se pierde.
- Los pesos intermedios son archivos aparte (`Inter-620` a `Inter-900`), porque GPUI no usa los ejes de una fuente variable.

---

## 6. Criterios de verificación visual (Showcase Fase 0)

1. La app inicia con las fuentes exactas extraídas de Obsidian (`Inter Variable` y `Source Code Pro`) cargadas sin errores.
2. El botón de alternancia **Dark / Light** actualiza en vivo todos los tokens (`AppTheme`) sin reiniciar la ventana.
3. El Showcase muestra:
   - Muestras de toda la paleta semántica Dark/Light con nombres de tokens y valores exactos.
   - Escala tipográfica (`--font-ui-smaller` a `--font-ui-large`, `--font-text-size` y `--font-monospace`).
   - Escala de espaciados (`--size-2-1` a `--size-4-16`), radios (`--radius-s`, `--radius-m`, `--radius-l`) y medidas del shell (`40px`, `44px`, `1px`, `26px`).
   - Grilla de íconos SVG de Lucide y Feather renderizados vía `gpui::svg()`.

## Rueda del mouse (medida en Obsidian en ejecución, 2026-12-24)

- Un paso de rueda mueve **120 px** en **200 ms** con `ease-in-out`: a los 85 ms lleva 44 px, a los 152 ms 106 px.
- Tres pasos cada 40 ms llegan a 360 px unos 230 ms después del primero: un paso nuevo conserva la velocidad que había. Es la curva de desplazamiento de Chromium; dura menos cuanto más falta (de 200 ms con 120 px a 100 ms con 480 px o más).
- El destino se limita al final de la zona. Una zona que ya está en su final le deja la rueda a la que la contiene.
- Touchpad: llega suave del sistema y no se anima.
- Código: `crates/rustdian-theme/src/wheel.rs`, dentro de la barra de desplazamiento, así que vale para toda zona con barra. El grafo, el lienzo y el visor de imágenes usan la rueda sin suavizar.
- Las tiras de pestañas laterales no se deslizan: saltan 120 px por paso, con la rueda en cualquier dirección (el original lo hace en su propio código).
