<div align="center">

<img src="assets/images/rustdian.svg" alt="" width="88" height="88">

# Rustdian

**Tus notas Markdown, sus enlaces y sus archivos en una aplicación nativa hecha con Rust y GPUI.**

[![Build](https://img.shields.io/github/actions/workflow/status/Niiihuel/rustdian/build.yml?branch=main&label=build)](https://github.com/Niiihuel/rustdian/actions/workflows/build.yml)
[![Version](https://img.shields.io/badge/version-0.1.0-0088ff)](Cargo.toml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024-0088ff?logo=rust&logoColor=white)](Cargo.toml)
[![GPUI](https://img.shields.io/badge/GPUI-0.2.2-8566eb)](https://www.gpui.rs/)
[![Linux](https://img.shields.io/badge/platform-Linux-6155f5?logo=linux&logoColor=white)](#compilar-en-linux)
[![Apache 2.0](https://img.shields.io/github/license/Niiihuel/rustdian?color=34c759)](LICENSE)
[![Stars](https://img.shields.io/github/stars/Niiihuel/rustdian?style=flat&logo=github&color=ffcc00)](https://github.com/Niiihuel/rustdian/stargazers)
[![Sponsor](https://img.shields.io/badge/sponsor-%E2%9D%A4-ff2d55?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/Niiihuel)

**[Ver el video](docs/media/rustdian.mp4) · [Probar la bóveda](#probar-atlas-austral) · [Comparar con Obsidian](#obsidian-y-rustdian) · [Contribuir](#contribuir) · [English](README.md)**

![Rustdian en tema oscuro con una bitácora del cielo de invierno, el explorador de archivos y los enlaces entrantes](docs/media/workspace.png)

</div>

**Rustdian** abre una carpeta de archivos Markdown como bóveda. Escribí una nota, conectala con otras usando `[[enlaces]]` y seguí las conexiones en el grafo. También podés organizar esas notas en un lienzo o verlas como filas de una tabla.

> [!NOTE]
> **En desarrollo:** Rustdian todavía no está completo y sigue en desarrollo activo. **Todas las contribuciones son bienvenidas** — mirá [Contribuir](#contribuir) y [CONTRIBUTING.es.md](CONTRIBUTING.es.md). La interfaz está actualmente en español. **Usá una copia de tu bóveda** para probar ediciones, cambios de nombre y movimientos de archivos.

## Recorrido de 42 segundos

[![Ver Rustdian resaltar conexiones, mover una tarjeta en el lienzo y actualizar una nota desde una tabla](docs/media/tour.webp)](docs/media/rustdian.mp4)

**[Video completo · MP4 · 1360 × 860](docs/media/rustdian.mp4)** · [Descargar](https://raw.githubusercontent.com/Niiihuel/rustdian/main/docs/media/rustdian.mp4) · [Capítulos y método de captura](docs/media/README.md)

El recorrido empieza con un enlace a *Omega Centauri*. Después de buscar otra observación, se agrega un enlace con el autocompletado. En el segundo 28, al marcar *Dibujado* en el catálogo se actualiza la propiedad en el archivo Markdown.

## Dentro de una bóveda

| [Búsqueda y autocompletado](docs/media/search.png) | [Grafo y grupos de colores](docs/media/graph.png) |
| :---: | :---: |
| [![Búsqueda de binoculares y sugerencia para enlazar Omega Centauri](docs/media/search.png)](docs/media/search.png) | [![Grafo de 29 notas agrupadas por carpeta y color](docs/media/graph.png)](docs/media/graph.png) |
| **[Canvas](docs/media/canvas.png)** | **[Bases](docs/media/catalog.png)** |
| [![Plan de observación en tema claro con tarjetas, flechas y una ilustración del observatorio](docs/media/canvas.png)](docs/media/canvas.png) | [![Catálogo de objetos con tipo, instrumento, fecha y casilla de verificación](docs/media/catalog.png)](docs/media/catalog.png) |

- **Edición** con vista previa en vivo, código fuente, lectura, plegado de secciones, tablas, fórmulas y varios cursores.
- **Navegación** por búsqueda en toda la bóveda, enlaces entrantes, etiquetas, marcadores, selector rápido y grafos locales o globales.
- **Lienzos y Bases** para conectar tarjetas, filtrar y ordenar notas, evaluar fórmulas y editar propiedades desde una tabla.
- **Adjuntos** para ver imágenes y PDF o reproducir audio y video junto a las notas.

## Compilar en Linux

Necesitás Rust estable reciente, herramientas de compilación de C/C++, `pkg-config`, un controlador Vulkan y los paquetes de desarrollo de libmpv, XKB, XCB y Wayland. El [flujo de compilación](.github/workflows/build.yml) incluye los paquetes para Ubuntu. La plataforma probada es Linux x86-64.

```sh
git clone git@github.com:Niiihuel/rustdian.git
cd rustdian
cargo run --release --locked -p rustdian-app
```

El binario incluye las fuentes y los íconos, y carga la `libmpv` del sistema bajo demanda al abrir adjuntos de audio o video. Ejecutá `cargo test --workspace --locked` para probar los cinco paquetes del proyecto.

## Probar Atlas austral

[Atlas austral](examples/Atlas%20austral) es una bitácora ficticia de observación en las sierras de Córdoba, Argentina. Incluye 29 notas, un lienzo, un catálogo y una ilustración.

1. Copiá la carpeta de ejemplo a una ubicación donde puedas editarla.
2. Elegí **Abrir una carpeta como bóveda**, seleccioná la copia y abrí **Cielo de invierno**. Alterná entre edición y lectura con **Ctrl E**.
3. Seguí el enlace a **Omega Centauri**. Buscá `binoculares` con **Ctrl Shift F** y explorá el grafo con **Ctrl G**.
4. Mové una tarjeta en **Plan de observación** o cambiá una propiedad desde **Catálogo**. Con **Ctrl O** podés volver a cualquier nota.

## Obsidian y Rustdian

Medido en el mismo equipo con CachyOS Linux x86-64 (AMD Ryzen 9 270, Radeon 780M, Wayland), abriendo *Cielo de invierno* sobre copias desechables de *Atlas austral*.

### Rendimiento en ejecución (mediana de 5 corridas alternadas)

| Métrica | Obsidian 1.16.2 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| Arranque hasta nota lista | 1.011,5 ms | 505,2 ms |
| RAM total (PSS, árbol de procesos) | 488,7 MiB | 83,6 MiB |
| RAM privada (árbol de procesos) | 341,1 MiB | 82,6 MiB |
| Procesos del sistema (en reposo) | 7 | 1 |
| Tiempo de CPU en arranque + estabilización (5 s) | 3.840 ms | 330 ms |
| Uso de CPU en reposo (10 s, % de 1 núcleo) | 0,2 % | 0,0 % |
| Tiempo de GPU en arranque + estabilización (5 s) | 18,6 ms | 174,1 ms |
| Uso de GPU en reposo (10 s) | 0,0 % | 0,0 % |
| Memoria residente en GPU (VRAM + GTT) | 169,6 MiB | 188,1 MiB |

Rustdian corre en un solo proceso con aproximadamente **5,8× menos RAM total**, **arranque 2× más rápido**, **~11× menos trabajo de CPU al iniciar** y **0,0 % de mediana en CPU y GPU en reposo**. Como GPUI dibuja toda la interfaz y sus atlas directamente por Vulkan, Rustdian usa más tiempo de motor GPU al iniciar y mantiene algo más de memoria GTT residente.

### Tamaño en disco

Rustdian tiene un ejecutable único más grande, mientras que Obsidian requiere un entorno Electron separado y más bibliotecas enlazadas. En Unix, Rustdian carga `libmpv` bajo demanda (`dlopen`) solo al reproducir audio o video.

| Tamaño lógico de los archivos | Obsidian 1.16.2 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| Archivos de la aplicación | 24,66 MiB | 46,26 MiB |
| Aplicación con entorno de ejecución | 362,57 MiB | 46,26 MiB |
| Bibliotecas enlazadas adicionales | 109,54 MiB | 4,58 MiB |
| **Aplicación, entorno y bibliotecas** | **472,11 MiB** | **50,84 MiB** |

Algunos archivos compartidos pueden estar instalados de antemano, por lo que estos totales no predicen el espacio adicional en otra máquina. **Las pruebas de comportamiento** usan una referencia anterior de Obsidian 1.15.1: Rustdian coincidió en los **588 resultados** registrados de fórmulas de Bases, y ambas aplicaciones contaron 24 palabras, 151 caracteres, cinco propiedades y un enlace entrante en la misma nota. Las [mediciones y capturas](docs/parity/README.md) incluyen los rangos mínimo–máximo, comandos, datos de prueba y sus límites.

### Límites actuales

- **Primero las funciones oficiales (24 / 29 implementadas), sin sistema de plugins todavía:** Rustdian ya implementa 24 de los 29 complementos oficiales de Obsidian (incluyendo Bases, Canvas, Vista gráfica, Recuperación de archivos, Espacios de trabajo y Comandos de barra diagonal). Todavía faltan **Grabadora de audio**, **Diapositivas (Slides)** y **Visor web**, mientras que **Sync** y **Publish** son servicios propietarios en la nube de Obsidian. El sistema y ecosistema de plugins de la comunidad no se desarrollará hasta completar primero los complementos oficiales locales. Mirá la [tabla de estado completa](docs/parity/README.md#core-features-and-built-in-plugins).
- **Vistas y detalles pendientes:** las tarjetas web del lienzo muestran su dirección; Bases abre los mapas y tableros Kanban como tablas; el selector de color del grafo todavía no tiene cuentagotas de pantalla; falta comprobar a mano el traslado de una bóveda completa. Las [especificaciones](docs/specs) describen el comportamiento de referencia y las diferencias pendientes.

## Contribuir

**Rustdian todavía no está terminado y todas las contribuciones son bienvenidas**: reportes de errores, correcciones, paridad visual/funcional, mejoras de rendimiento, soporte para macOS y Windows, internacionalización, tests y documentación. Se aceptan issues y PRs en español o inglés.

- **Herramientas de IA bienvenidas con revisión humana:** podés usar asistentes de código (Claude, Codex, Copilot, Cursor, etc.) siempre que leas, pruebes y entiendas cada línea que enviás, indiques el uso de IA en el PR y escribas las descripciones y respuestas con tus propias palabras. No se aceptan PRs totalmente autónomos ni sin revisión humana.
- **Código original:** todo el código debe ser Rust/GPUI original compatible con Apache 2.0 (nunca copiar ni portar código propietario). Para ser transparentes: las [especificaciones](docs/specs) salen de usar Obsidian y de inspeccionar sus archivos instalados, incluidas partes de sus scripts, y cada una cita lo que miró.

Leé [CONTRIBUTING.es.md](CONTRIBUTING.es.md) ([English version](CONTRIBUTING.md)) antes de abrir un pull request.

## Apoyar el proyecto

Si Rustdian te sirve, podés [dejar una estrella](https://github.com/Niiihuel/rustdian/stargazers) o [apoyar el desarrollo](https://github.com/sponsors/Niiihuel).

## Historial de estrellas

<a href="https://www.star-history.com/?repos=Niiihuel%2Frustdian&type=date&legend=top-left">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=Niiihuel%2Frustdian&type=date&legend=top-left&theme=dark">
    <img alt="Evolución de las estrellas de Rustdian" src="https://api.star-history.com/chart?repos=Niiihuel%2Frustdian&type=date&legend=top-left" width="640">
  </picture>
</a>

## Licencia

Rustdian es un proyecto independiente bajo la [licencia Apache 2.0](LICENSE). Los [créditos](THIRD_PARTY_NOTICES.md) detallan las licencias de las fuentes, los íconos y otros componentes. Rustdian no está afiliado a Obsidian.
