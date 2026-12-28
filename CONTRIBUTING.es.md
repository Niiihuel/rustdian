# Contribuir a Rustdian

[Read in English](CONTRIBUTING.md)

**Rustdian es un proyecto en desarrollo activo y todavía no está completo.** Todas las contribuciones son bienvenidas: reportes de errores, correcciones, mejoras de rendimiento, paridad visual o funcional, soporte para macOS y Windows, internacionalización (i18n), tests y documentación.

Podés abrir issues, discusiones y pull requests tanto en **español** como en **inglés**.

## Cómo contribuir

- **Reportar errores o diferencias visuales**: incluí pasos para reproducir, sistema operativo/GPU y capturas o logs si ayudan.
- **Corregir bugs o cerrar brechas de paridad**: revisá las especificaciones en [docs/specs](docs/specs) y los límites actuales en [README.es.md](README.es.md#l%C3%ADmites-actuales).
- **Multiplataforma e idiomas**: hoy la plataforma principal probada es Linux x86-64; cualquier ayuda para compilar y probar en macOS/Windows o agregar soporte multilenguaje es muy valiosa.
- **Tests y benchmarks**: pruebas unitarias en los crates del workspace y mediciones reproducibles en [tools/parity](tools/parity).

## Código original y licencias

Rustdian es un proyecto independiente open-source bajo la [licencia Apache 2.0](LICENSE).

- Todo el código aportado debe ser **Rust / GPUI 100 % original**.
- **Nunca** copies, pegues ni portes código propietario de Obsidian ni de fuentes con licencias incompatibles.
- Las especificaciones de [docs/specs](docs/specs) registran comportamiento, medidas y tokens visuales. Salen de usar Obsidian y de inspeccionar sus archivos instalados (su hoja de estilos y partes de sus scripts), como cita cada una, así que este **no** es un proyecto «clean-room». Las implementaciones se escriben desde cero a partir de esas especificaciones, sin copiar ni portar su código.
- Los íconos vienen de Lucide y Feather, y las fuentes de sus proyectos de código abierto, con las licencias de [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). No agregues dibujos propios de Obsidian.

## Flujo de trabajo

1. Para funcionalidades grandes o cambios de arquitectura, abrí primero un issue para coordinar el enfoque.
2. Mantené cada pull request enfocado en un tema concreto para facilitar la revisión.
3. Ejecutá las comprobaciones locales antes de abrir un PR:
   ```sh
   cargo check --workspace --locked
   TZ=America/Argentina/Buenos_Aires cargo test --workspace --locked
   ```
   *(La variable `TZ` coincide con la zona horaria en la que se registró el archivo de referencia de fechas de Bases en `crates/rustdian-app/src/bases/answers.txt`.)*
4. Si tocás interfaz, ejecutá la aplicación (`cargo run --locked -p rustdian-app`) y comprobá los temas **oscuro** y **claro**.
5. Para scripts auxiliares, priorizá Rust (como en `tools/parity/*.rs`) sin sumar dependencias innecesarias.

## Pautas para contribuciones asistidas por IA

Siguiendo las prácticas establecidas por proyectos como Zed, Ghostty y LLVM, **el uso de herramientas de IA es bienvenido en Rustdian**, siempre que una persona mantenga el control real sobre la calidad, la comprensión del código y la comunicación.

### 1. Revisión humana obligatoria (sin PRs autónomos)
Podés usar asistentes o agentes de código (Claude, Codex, Copilot, Cursor, etc.) para explorar el código, escribir borradores, crear tests o depurar. Sin embargo, **no se aceptan pull requests generados de forma totalmente autónoma ni envíos masivos sin revisión humana**; podrán cerrarse sin revisión.

### 2. Sos responsable de cada línea que enviás
Antes de abrir un PR tenés que leer, ejecutar y entender realmente cada línea del diff. Si durante la revisión no podés explicar *por qué* funciona un cambio o cómo interactúa con el resto del proyecto, no abras el PR todavía.

### 3. Transparencia sobre el uso de IA
Indicá brevemente en la descripción del pull request si usaste herramientas de IA, cuál(es) usaste y en qué partes ayudaron (por ejemplo: redacción de tests, refactorización o depuración).

### 4. Comunicación escrita por vos
Escribí **vos mismo** los issues, descripciones de PR y respuestas de revisión. Mantené los mensajes directos, concisos y concretos; evitá pegar textos largos o genéricos generados por un LLM.
*(Si usás un traductor o LLM para pulir un idioma que no es el tuyo, mantenelo breve o escribí directamente en español o inglés.)*

### 5. Cambios verificados y acotados
- Validá cada afirmación técnica localmente con salidas reales de compilación, tests y ejecución.
- Limpiá comentarios redundantes generados por IA, refactors no relacionados y cambios fuera del alcance del PR.
- Asegurate de que todo código asistido por IA sea original y compatible con la [licencia Apache 2.0](LICENSE) (ver [Código original y licencias](#c%C3%B3digo-original-y-licencias)).
