# Comparing Rustdian and Obsidian

These checks answer three questions. How fast does each app start and how much RAM, CPU and GPU does it use? How many bytes are in each program and its linked libraries? What does each program report for the same notes? The runtime and disk checks use Obsidian 1.16.2; the archived behavioral checks use Obsidian 1.15.1.

## Runtime performance (startup, RAM, CPU and GPU)

Measured on 28 December 2026 on CachyOS Linux x86-64 (kernel `7.3.7-2-cachyos`), AMD Ryzen 9 270 (16 threads), AMD Radeon 780M integrated GPU (`amdgpu`, PCI `0000:65:00.0`, `DRI_PRIME=0`), Wayland session. Both apps opened *Cielo de invierno.md* (with its embedded 3 MB PNG panorama) in disposable copies of [Atlas austral](../../examples/Atlas%20austral) in dark mode, using isolated config/profile/cache directories.

Each app ran one untimed warm-up launch to initialize its profile, saved workspace and GPU shader cache, followed by **five timed alternating runs** (`Rustdian`, `Obsidian`, `Obsidian`, `Rustdian`, …). Each run waited 5 s after spawn to settle and then observed a 10 s idle window with no interaction.

| Metric (median and min–max across 5 runs) | Obsidian 1.16.2 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| Startup to ready note | 1,011.5 ms (770.2–1,131.7) | 505.2 ms (327.6–676.7) |
| RAM total PSS (full process tree) | 488.7 MiB (479.3–490.0) | 83.6 MiB (82.8–84.4) |
| RAM private (full process tree) | 341.1 MiB (330.8–341.9) | 82.6 MiB (81.8–83.5) |
| OS processes (idle) | 7 (7–7) | 1 (1–1) |
| CPU time startup + settle (0–5 s) | 3,840 ms (2,040–4,100) | 330 ms (300–390) |
| CPU usage at idle (5–15 s, % of 1 core) | 0.2% (0.0–0.3) | 0.0% (0.0–0.8) |
| GPU engine time startup + settle (0–5 s) | 18.6 ms (13.4–20.5) | 174.1 ms (163.9–471.6) |
| GPU engine usage at idle (5–15 s) | 0.0% (0.0–0.0) | 0.0% (0.0–3.7) |
| GPU resident VRAM | 22.2 MiB (1.3–23.7) | 9.8 MiB (0.9–9.8) |
| GPU resident GTT | 147.4 MiB (127.0–200.4) | 178.3 MiB (178.3–187.3) |
| **GPU resident total (VRAM + GTT)** | **169.6 MiB** (149.2–201.7) | **188.1 MiB** (188.1–188.2) |

### Measurement method and limits

The [runtime benchmark program](../../tools/parity/bench.rs) collects kernel counters across the **entire process tree** rooted at each launched binary:

- **Startup readiness**: Rustdian is launched with `--control` and polled over its local Unix socket until `state` confirms *Cielo de invierno.md* is open. Obsidian is launched with `--ozone-platform=wayland --remote-debugging-port=<port>` and polled over localhost CDP until `app.workspace.layoutReady` is true and `getActiveFile()` returns *Cielo de invierno.md*. Both local control channels add minor overhead and are not strictly identical readiness gates (for example, they do not measure compositor frame scanout).
- **RAM**: summed from `/proc/<pid>/smaps_rollup` (`Pss` and `Private_Clean + Private_Dirty`) across every process in the tree at `t = 15 s`. Using PSS avoids double-counting pages shared across Electron's 7 processes.
- **CPU**: summed from `/proc/<pid>/stat` (`utime + stime`, plus root `cutime + cstime` for exited children). Idle percentage is `(cpu_15s - cpu_5s) / wall_secs × 100%`, where `100%` equals one full logical CPU core.
- **GPU**: summed from per-process `amdgpu` DRM counters in `/proc/<pid>/fdinfo/*` (`drm-engine-*`, `drm-resident-vram`, `drm-resident-gtt`), deduplicated by `drm-client-id`. Both apps used the same `amdgpu` device (`0000:65:00.0`).
- **GPU profiling notes & next optimization targets**: Inspecting `gpui 0.2.2` and `blade-graphics 0.7.1` explains why Rustdian holds a steady `188.0–188.1 MiB` of resident GPU memory and `~174 ms` of startup GPU engine work: `blade-graphics` configures Vulkan memory with `gpu_alloc::Config::i_am_prototyping()` (large free-list chunks in GTT), `BladeRenderer` eagerly builds all graphics pipelines and allocates a full-window 4× MSAA intermediate path texture (`path_sample_count = 4`), and `BladeAtlas` uploads embedded images such as *Las sierras.png* (`2172 × 724`) into atlas textures. Future optimization profiling should focus on Vulkan allocator tuning and deferred pipeline creation in GPUI/Blade, glyph and texture atlas sizing, releasing Canvas/PDF/Graph GPU resources when tabs are hidden, and virtualizing very large Markdown files and Bases tables.
- **Scope**: These numbers reflect warm page/shader cache on one Linux Wayland machine and a 29-note vault with no third-party plugins. They do not measure cold boot from uncached disk, very large vaults, interactive scrolling/typing frame pacing or battery draw.

Run this from the repository root on Linux Wayland with an `amdgpu` (or DRM fdinfo-capable) GPU:

```sh
cargo build --release --locked -p rustdian-app
rustc --edition 2024 -O tools/parity/bench.rs -o target/bench
target/bench --runs 5
```

## Files on disk

Measured on 28 December 2026 on CachyOS Linux x86-64. The installed packages were Obsidian 1.16.2-1, Electron 43.8.9-1 and mpv 0.42.0-4.1. Rustdian 0.1.0 was built from this workspace with rustc 1.99.1 and the locked release profile. The measurement uses the normal desktop binary.

| Scope | Obsidian bytes | Rustdian bytes |
| --- | ---: | ---: |
| App payload | 25,859,012 | 48,505,872 |
| Separate runtime directory | 354,323,908 | 0 |
| Additional linked libraries | 114,862,264 | 4,805,600 |
| **Total** | **495,045,184** | **53,311,472** |

The [measurement program](../../tools/parity/footprint.rs) sums the lengths of regular files, skips symlinks in directory walks and counts each device and inode once per column. It includes all files in `/usr/lib/obsidian` and `/usr/lib/electron43` for Obsidian. Rustdian's executable embeds its assets and draws through GPUI, with no separate runtime directory. The last component counts additional files resolved by `ldd` for the Electron executable and the Rustdian binary (11 shared libraries for Rustdian). On Unix, Rustdian loads `libmpv` lazily via `dlopen` only when playing audio or video, so `libmpv` and its FFmpeg/codec dependencies are not part of the startup `ldd` closure (they are loaded at runtime if media playback is used). One MiB is 1,048,576 bytes.

Shared libraries and Electron can serve other apps. This method includes their full size in each applicable column. It excludes launcher scripts, separately installed icons, GPU drivers loaded at runtime, user profiles, caches, vaults, development packages and build artifacts outside the selected paths. Results depend on the package versions and distribution. Download size and incremental installation cost were not measured.

Run this from the repository root with trusted local executables. The optional three arguments are the Obsidian directory, the Electron directory and the Rustdian binary.

```sh
cargo build --release --locked -p rustdian-app
rustc --edition 2024 tools/parity/footprint.rs -o target/footprint
target/footprint /usr/lib/obsidian /usr/lib/electron43 target/release/rustdian
```

## Note and graph

The [reference fixture](../../tools/parity/reference.sh) defines five notes. The captured vault also has four unlinked files named `Borrador.md`, `Prop.md`, `Prop2.md` and `Prueba.md`. The graph includes an unresolved link to `No existe`.

| Observation | Obsidian 1.15.1 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| Words in *Inicio* | 24 | 24 |
| Characters in *Inicio* | 151 | 151 |
| Properties in *Inicio* | 5 | 5 |
| Backlinks to *Inicio* | 1 | 1 |
| Visible graph nodes | 10 | 10 |
| Unresolved nodes | 1 | 1 |
| Isolated nodes | 5 | 5 |

The [original note capture](notes-x11.png) and [original graph capture](graph-x11.png) are paired 1360 × 860 Xvfb sessions from 23 December 2026. The left half is Obsidian 1.15.1 and the right half is an earlier Rustdian build. The [reference notes](../specs/fase-0-design-system.md) identify that version by its archive hash. Obsidian was updated locally before the final disk measurement. The comparison uses the archived reference observations.

On 28 December the counts were checked again with the [current Rustdian note](notes-rustdian.png) and [current Rustdian graph](graph-rustdian.png) using the [isolated capture build](../media/README.md#capture-method). The graph reports seven directed links, including links in both directions between *Inicio* and *Beta*. Equal counts do not establish identical formatting, layout, motion or behavior.

[![Archive showing the same note in Obsidian on the left and an earlier Rustdian build on the right](notes-x11.png)](notes-x11.png)

<details>
<summary>Repeat the X11 comparison on Linux</summary>

Use separate temporary profiles and the sample notes only. These commands assume the Arch packages and paths in the two launch scripts, Xvfb, xdotool, curl and a Vulkan software driver. Set `VK_DRIVER_FILES` to your lavapipe manifest if necessary. The reference script starts a local debugging endpoint on port 9333. Use an isolated test environment.

```sh
cargo build --locked -p rustdian-app
session=$(mktemp -d)
tools/parity/reference.sh "$session"
touch "$session"/vault/{Borrador,Prop,Prop2,Prueba}.md
tools/parity/rustdian.sh "$session"
export RUSTDIAN_CONTROL="$session/rustdian.sock"
target/debug/rustdian call open '{"path":"Inicio.md"}'
target/debug/rustdian call state
target/debug/rustdian call command '{"id":"OpenGraphView"}'
target/debug/rustdian call state
```

Open *Inicio* and the graph on the reference display. Keep orphan nodes visible and leave tags and attachments off. The status bar and node labels give the counts above. The reference app may now be a different version. Stop both apps and their virtual displays after the test.

```sh
kill "$(cat "$session/rustdian.pid")" "$(cat "$session/obsidian.pid")"
kill "$(cat "$session/rustdian-x.pid")" "$(cat "$session/obsidian-x.pid")"
```

</details>

## Bases formulas

The [reference file](../../crates/rustdian-app/src/bases/answers.txt) stores 588 cases collected from Obsidian 1.15.1. The [test](../../crates/rustdian-app/src/bases/tests.rs) builds temporary notes, evaluates each expression and compares its formatted value, null or error text. It checks the displayed result, including repeated expressions in different contexts. It does not compare internal value types or establish compatibility with every possible formula.

```sh
cargo test --locked -p rustdian-app formulas_answer_as_the_original
```

The test matched **588 out of 588** recorded cases.

## Core features and built-in plugins

Rustdian currently implements **24 of Obsidian's 29 built-in core plugins** (with some partial views noted in [README.md](../../README.md#current-limits)). Three local core plugins remain to be implemented (**Audio recorder**, **Slides**, **Web viewer**), while **Sync** and **Publish** are Obsidian's proprietary hosted services. A third-party/community plugin system will not be started until the local official core features are complete.

| Official Obsidian plugin | Status in Rustdian | Evidence in source |
| --- | --- | --- |
| Backlinks | Implemented | `ShowBacklinks`, [link_panels.rs](../../crates/rustdian-app/src/knowledge_ui/link_panels.rs) |
| Bases | Implemented (table/cards/list; map & Kanban fall back to table) | [bases.rs](../../crates/rustdian-app/src/bases.rs), [bases/table.rs](../../crates/rustdian-app/src/bases/table.rs) |
| Bookmarks | Implemented | [bookmarks.rs](../../crates/rustdian-app/src/knowledge_ui/bookmarks.rs) |
| Canvas | Implemented (web cards show URL) | [canvas_board.rs](../../crates/rustdian-app/src/canvas_board.rs), [canvas_view.rs](../../crates/rustdian-app/src/canvas_view.rs) |
| Command palette | Implemented | [command_modal.rs](../../crates/rustdian-app/src/command_modal.rs) |
| Daily notes | Implemented | [daily.rs](../../crates/rustdian-app/src/daily.rs) |
| File explorer | Implemented | [file_explorer.rs](../../crates/rustdian-app/src/file_explorer.rs) |
| File recovery | Implemented | [recovery.rs](../../crates/rustdian-app/src/recovery.rs), `snapshots` |
| Footnotes view | Implemented | `ShowFootnotes`, [footnotes_panel.rs](../../crates/rustdian-app/src/knowledge_ui/footnotes_panel.rs) |
| Graph view | Implemented (no screen eyedropper) | [graph_view.rs](../../crates/rustdian-app/src/graph_view.rs), [graph_data.rs](../../crates/rustdian-app/src/graph_data.rs) |
| Note composer | Implemented | `Merge` and `Extract` in [shell.rs](../../crates/rustdian-app/src/shell.rs) |
| Outgoing links | Implemented | `ShowOutgoing`, [link_panels.rs](../../crates/rustdian-app/src/knowledge_ui/link_panels.rs) |
| Outline | Implemented | `ShowOutline`, [side_panels.rs](../../crates/rustdian-app/src/knowledge_ui/side_panels.rs) |
| Page preview | Implemented | [page_preview.rs](../../crates/rustdian-app/src/page_preview.rs) |
| Properties view | Implemented | `ShowAllProperties`, [properties.rs](../../crates/rustdian-app/src/knowledge_ui/properties.rs) |
| Quick switcher | Implemented | `OpenQuickSwitcher`, [prompt.rs](../../crates/rustdian-app/src/prompt.rs) |
| Random note | Implemented | `OpenRandom`, [pages.rs](../../crates/rustdian-app/src/settings_ui/pages.rs) |
| Search | Implemented | [search_panel.rs](../../crates/rustdian-app/src/knowledge_ui/search_panel.rs) |
| Slash commands | Implemented (off by default, as in Obsidian) | `slash-command` in [suggest.rs](../../crates/rustdian-app/src/knowledge_ui/suggest.rs) and [pages.rs](../../crates/rustdian-app/src/settings_ui/pages.rs) |
| Tags view | Implemented | `ShowTags`, [side_panels.rs](../../crates/rustdian-app/src/knowledge_ui/side_panels.rs) |
| Templates | Implemented | `InsertTemplate`, [pages.rs](../../crates/rustdian-app/src/settings_ui/pages.rs) |
| Unique note creator | Implemented | [unique.rs](../../crates/rustdian-app/src/unique.rs) |
| Word count | Implemented | `NoteStats`, `render_status_bar` in [shell.rs](../../crates/rustdian-app/src/shell.rs) |
| Workspaces | Implemented | [layouts.rs](../../crates/rustdian-app/src/layouts.rs) |
| Audio recorder | Not implemented yet | Audio/video playback exists via `libmpv`; microphone recording does not |
| Slides | Not implemented yet | — |
| Web viewer | Not implemented yet | Canvas web cards currently display their URL |
| Sync | Not implemented (proprietary hosted service) | Local vaults can be synced externally (Git, Syncthing, etc.) |
| Publish | Not implemented (proprietary hosted service) | — |
