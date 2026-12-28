# Comparing Rustdian and Obsidian

These checks answer two questions. How many bytes are in each program and its linked libraries? What does each program report for the same notes? The two comparisons have different reference versions.

## Files on disk

Measured on 28 December 2026 on CachyOS Linux x86-64. The installed packages were Obsidian 1.16.2-1, Electron 43.8.9-1 and mpv 0.42.0-4.1. Rustdian 0.1.0 was built from this workspace with rustc 1.99.1 and the locked release profile. The measurement uses the normal desktop binary.

| Scope | Obsidian bytes | Rustdian bytes |
| --- | ---: | ---: |
| App payload | 25,859,012 | 52,431,248 |
| Separate runtime directory | 354,323,908 | 0 |
| Additional linked libraries | 114,862,264 | 255,337,928 |
| **Total** | **495,045,184** | **307,769,176** |

The [measurement program](../../tools/parity/footprint.rs) sums the lengths of regular files, skips symlinks in directory walks and counts each device and inode once per column. It includes all files in `/usr/lib/obsidian` and `/usr/lib/electron43` for Obsidian. Rustdian's executable embeds its assets and draws through GPUI. It has no separate runtime directory. The last component counts additional files resolved by `ldd` for the Electron executable and the Rustdian binary, including the latter's libmpv dependencies. One MiB is 1,048,576 bytes.

Shared libraries and Electron can serve other apps. This method includes their full size in each applicable column. It excludes launcher scripts, separately installed icons, GPU drivers loaded at runtime, user profiles, caches, vaults, development packages and build artifacts outside the selected paths. Results depend on the package versions and distribution. No RAM, startup time, download size or incremental installation cost was measured.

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
