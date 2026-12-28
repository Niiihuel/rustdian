# Evaluación técnica: Integración del crate `editor` de Zed en `rustdian`

## Contexto

`rustdian` utiliza **GPUI** como framework de UI acelerado por GPU y busca aprovechar el motor de edición de **Zed** manteniendo:
- Un Cargo workspace limpio y multiplataforma para **Linux** (Wayland/X11), **Windows** (MSVC / Direct3D 11 / DirectWrite) y **macOS** (Metal / CoreText).
- Tiempos de compilación iterativos razonables durante el desarrollo fase por fase.
- Capacidad futura de implementar funciones específicas de Obsidian (Live Preview, wikilinks `[[...]]`, callouts, embeds, frontmatter YAML colapsable).

Se inspeccionó directamente el monorepo de Zed (referencia local en `../referencias/zed`, commit `483b746`, archivos `Cargo.toml`, `crates/editor/Cargo.toml`, `crates/gpui/Cargo.toml`, `crates/gpui_platform/Cargo.toml`, `crates/rope/Cargo.toml`, `crates/text/Cargo.toml`, `crates/multi_buffer/Cargo.toml`).

---

## Opciones evaluadas

### Opción A: Dependencia `git` directa al crate `editor` de `zed-industries/zed`

```toml
# Ejemplo descartado
editor = { git = "https://github.com/zed-industries/zed", rev = "483b746" }
```

**Ventajas:**
- Declaración única en `Cargo.toml`, reproducible en cualquier máquina.

**Desventajas críticas (verificadas en el repo de Zed):**
1. **Alto acoplamiento interno (`crates/editor/Cargo.toml`)**: `editor` no es un crate autocontenido; depende directamente de `workspace`, `project`, `lsp`, `dap`, `client`, `rpc`, `git`, `db` (`sqlez`/SQLite), `ui`, `theme`, `multi_buffer`, `language`, `settings`, `telemetry`, `edit_prediction_types`, etc. (~150+ crates del monorepo).
2. **`[patch.crates-io]` incompatibles con dependencias `git`**: El `Cargo.toml` raíz de Zed define 13 overrides en `[patch.crates-io]` (incluyendo forks de `calloop`, `notify`, `async-task`, `tree-sitter-language`, `webrtc-sys` y un patch por ruta local `scratch = { path = "tooling/corgi/patches/scratch" }`). Cargo **ignora** los `[patch]` de dependencias externas, por lo que depender por `git` falla o exige duplicar manualmente los patches en `rustdian/Cargo.toml`.
3. **Conflicto de versiones de `gpui`**: `editor` requiere el `gpui` + `gpui_platform` exacto de ese commit de Zed; no puede coexistir con `gpui = "0.2.2"` de crates.io (serían tipos incompatibles en tiempo de compilación).
4. **Costo en Windows**: Clonar todo el historial/monorepo de Zed y compilar `webrtc-sys`/`cxx`/`sqlez`/`lsp`/`dap` en MSVC añade minutos de build y dependencias nativas innecesarias para un editor de notas Markdown.
5. **Extensibilidad limitada**: No permite parchear `editor` para renderizado Live Preview de Obsidian sin mantener un fork de Zed.

---

### Opción B: Workspace local / Git submodule de Zed (`vendor/zed` o `../referencias/zed`)

```toml
# Ejemplo con submodule o checkout local
gpui = { path = "../../vendor/zed/crates/gpui" }
gpui_platform = { path = "../../vendor/zed/crates/gpui_platform" }
editor = { path = "../../vendor/zed/crates/editor" }
```

**Ventajas:**
- Evita clonar Zed en cada `cargo update` y permite usar el checkout local ya disponible (`../referencias/zed`) o un git submodule fijado a un commit.
- Permite replicar exactamente los `[patch.crates-io]` de Zed (incluido `scratch`) y aplicar parches locales a `editor` si se necesitan hooks para Live Preview / decoraciones Markdown.
- Garantiza una única instancia consistente de `gpui` entre la app y `editor`.

**Desventajas:**
- Si se enlaza `crates/editor` completo, sigue arrastrando `workspace`, `project`, `lsp`, `dap`, `client`, `rpc`, `sqlez` y ~150+ crates.
- Exige que todo desarrollador (incluyendo Windows) inicialice el submodule y cumpla los requisitos de build de Zed (Clang/LLVM, CMake, Windows SDK).
- **Licencia**: `crates/editor` (al igual que `rope`, `text` y `multi_buffer`) tiene licencia `GPL-3.0-or-later`, mientras que `gpui` es `Apache-2.0`.

---

### Opción C: Arquitectura desacoplada en `rustdian-editor` (Recomendada)

- En la **Fase 0 (Base)**, el workspace compila con **`gpui = "=0.2.2"`** desde `crates.io` (con soporte nativo completo para Windows D3D11/DirectWrite, Linux Wayland/X11 y macOS, y tiempos de `cargo check` de segundos).
- Toda la integración con el editor vive detrás de un crate dedicado: **`crates/rustdian-editor`**, que expone el contrato `EditorDocument` / `EditorBackend` y el componente GPUI `EditorView`.
- Cuando lleguemos a la fase del editor Markdown (tras su `docs/specs/fase-X.md`), podremos decidir con precisión entre dos rutas dentro de `rustdian-editor` **sin reescribir el resto de la app**:
  1. **Ruta C1 (Zed Text Core ligero — preferida si buscamos máxima fidelidad y build rápido en Windows)**: Integrar vía submodule/path local únicamente las capas de núcleo de Zed sin IDE (`sum_tree` + `rope` + `text` + `tree-sitter-md`) o adaptar su arquitectura de `DisplayMap`/Rope directamente sobre `gpui`, evitando `lsp`/`dap`/`rpc`/`workspace`/`sqlez`.
  2. **Ruta C2 (Zed `crates/editor` completo vía submodule local)**: Activar `vendor/zed` como submodule local (nunca `git = "..."` directo por el problema de `[patch.crates-io]`), migrar el workspace al `gpui` + `gpui_platform` del submodule y montar `editor::Editor` detrás del adaptador de `rustdian-editor`.

---

## Conclusión

| Criterio | Git directo (`crates/editor`) | Workspace/Submodule local (`crates/editor`) | Desacoplado (`rustdian-editor`) + `gpui` crates.io |
|---|---|---|---|
| Compilación rápida en Windows | Baja (rompe sin replicar 13 patches) | Media-Baja (~150+ crates IDE) | **Alta** (segundos, 100% MSVC nativo) |
| Mantenimiento de `[patch.crates-io]` | Frágil / manual | Controlado localmente | **Ninguno requerido en Fase 0** |
| Soporte futuro para Live Preview Obsidian | Muy difícil sin fork | Posible parcheando submodule | **Óptimo** (puerto limpio en `rustdian-editor`) |
| Licencia base | GPL-3.0-or-later | GPL-3.0-or-later | Apache-2.0 (hasta decidir integración GPL) |

**Decisión para Fase 0**: Usar **Opción C** (`gpui = "=0.2.2"` de crates.io + `crates/rustdian-editor` con la interfaz preparada). Si más adelante se opta por montar `crates/editor` de Zed literalmente, deberá hacerse vía **submodule / workspace local** (Opción B), **no** vía dependencia `git` directa (Opción A), debido al acoplamiento de `[patch.crates-io]` y la versión interna de `gpui`.
