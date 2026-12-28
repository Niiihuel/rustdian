# Comparing Rustdian and Obsidian

These checks answer three questions. How fast does each app start and how much RAM, CPU and GPU does it use? How many bytes are in each program and its linked libraries? What does each program report for the same notes? The runtime and disk checks use Obsidian 1.16.2; the archived behavioral checks use Obsidian 1.15.1.

## Runtime performance (startup, RAM, CPU and GPU)

Measured on 28 December 2026 on CachyOS Linux x86-64 (kernel `7.3.7-2-cachyos`), AMD Ryzen 9 270 (16 threads), AMD Radeon 780M integrated GPU (`amdgpu`, PCI `0000:65:00.0`, `DRI_PRIME=0`), Wayland session. Both apps opened *Cielo de invierno.md* (with its embedded 3 MB PNG panorama) in disposable copies of [Atlas austral](../../examples/Atlas%20austral) in dark mode, using isolated config/profile/cache directories.

Each app ran one untimed warm-up launch to initialize its profile, saved workspace and GPU shader cache, followed by **five timed alternating runs** (`Rustdian`, `Obsidian`, `Obsidian`, `Rustdian`, …). Each run waited 5 s after spawn to settle and then observed a 10 s idle window with no interaction.

| Metric (median and min–max across 5 runs) | Obsidian 1.16.2 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| Startup to ready note | 885.8 ms (831.7–1,161.1) | 540.4 ms (245.2–983.0) |
| RAM total PSS (full process tree) | 495.2 MiB (494.6–500.6) | 127.2 MiB (65.4–130.7) |
| RAM private (full process tree) | 347.3 MiB (345.8–352.5) | 126.2 MiB (60.0–129.7) |
| OS processes (idle) | 7 (7–7) | 1 (1–1) |
| CPU time startup + settle (0–5 s) | 2,310 ms (1,900–2,540) | 420 ms (320–580) |
| CPU usage at idle (5–15 s, % of 1 core) | 0.7% (0.3–1.8) | 1.1% (0.7–1.6) |
| GPU engine time startup + settle (0–5 s) | 17.9 ms (14.2–22.6) | 180.7 ms (166.7–501.5) |
| GPU engine usage at idle (5–15 s) | 0.1% (0.0–0.3) | 0.3% (0.3–3.3) |
| GPU resident VRAM | 30.2 MiB (18.2–34.7) | 25.5 MiB (16.8–35.5) |
| GPU resident GTT | 128.8 MiB (103.1–153.8) | 162.5 MiB (152.6–171.3) |
| **GPU resident total (VRAM + GTT)** | **157.3 MiB** (133.2–184.0) | **188.0 MiB** (188.0–188.1) |

### Measurement method and limits

The [runtime benchmark program](../../tools/parity/bench.rs) collects kernel counters across the **entire process tree** rooted at each launched binary:

- **Startup readiness**: Rustdian is launched with `--control` and polled over its local Unix socket until `state` confirms *Cielo de invierno.md* is open. Obsidian is launched with `--ozone-platform=wayland --remote-debugging-port=<port>` and polled over localhost CDP until `app.workspace.layoutReady` is true and `getActiveFile()` returns *Cielo de invierno.md*. Both local control channels add minor overhead and are not strictly identical readiness gates (for example, they do not measure compositor frame scanout).
- **RAM**: summed from `/proc/<pid>/smaps_rollup` (`Pss` and `Private_Clean + Private_Dirty`) across every process in the tree at `t = 15 s`. Using PSS avoids double-counting pages shared across Electron's 7 processes.
- **CPU**: summed from `/proc/<pid>/stat` (`utime + stime`, plus root `cutime + cstime` for exited children). Idle percentage is `(cpu_15s - cpu_5s) / wall_secs × 100%`, where `100%` equals one full logical CPU core.
- **GPU**: summed from per-process `amdgpu` DRM counters in `/proc/<pid>/fdinfo/*` (`drm-engine-*`, `drm-resident-vram`, `drm-resident-gtt`), deduplicated by `drm-client-id`. Both apps used the same `amdgpu` device (`0000:65:00.0`).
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
| App payload | 25,859,012 | 52,431,248 |
| Separate runtime directory | 354,323,908 | 0 |
| Additional linked libraries | 114,862,264 | 255,337,928 |
| **Total** | **495,045,184** | **307,769,176** |

The [measurement program](../../tools/parity/footprint.rs) sums the lengths of regular files, skips symlinks in directory walks and counts each device and inode once per column. It includes all files in `/usr/lib/obsidian` and `/usr/lib/electron43` for Obsidian. Rustdian's executable embeds its assets and draws through GPUI. It has no separate runtime directory. The last component counts additional files resolved by `ldd` for the Electron executable and the Rustdian binary, including the latter's libmpv dependencies. One MiB is 1,048,576 bytes.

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
