<div align="center">

<img src="assets/images/rustdian.svg" alt="" width="88" height="88">

# Rustdian

**A native Markdown workspace for local notes, built in Rust with GPUI.**

[![Build](https://img.shields.io/github/actions/workflow/status/Niiihuel/rustdian/build.yml?branch=main&label=build)](https://github.com/Niiihuel/rustdian/actions/workflows/build.yml)
[![Version](https://img.shields.io/badge/version-0.1.0-0088ff)](Cargo.toml)
[![Rust 2024](https://img.shields.io/badge/Rust-2024-0088ff?logo=rust&logoColor=white)](Cargo.toml)
[![GPUI](https://img.shields.io/badge/GPUI-0.2.2-8566eb)](https://www.gpui.rs/)
[![Linux](https://img.shields.io/badge/platform-Linux-6155f5?logo=linux&logoColor=white)](#build-on-linux)
[![Apache 2.0](https://img.shields.io/github/license/Niiihuel/rustdian?color=34c759)](LICENSE)
[![Stars](https://img.shields.io/github/stars/Niiihuel/rustdian?style=flat&logo=github&color=ffcc00)](https://github.com/Niiihuel/rustdian/stargazers)
[![Sponsor](https://img.shields.io/badge/sponsor-%E2%9D%A4-ff2d55?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/Niiihuel)

**[Watch the demo](docs/media/rustdian.mp4) · [Try the sample vault](#try-atlas-austral) · [Obsidian comparison](#obsidian-and-rustdian) · [Contributing](#contributing) · [Español](README.es.md)**

![Rustdian in dark mode, with a field note about the winter sky, a file tree and the notes that link back to it](docs/media/workspace.png)

</div>

**Rustdian** opens a folder of Markdown files as a vault. Write a note, link it with `[[wikilinks]]`, then follow its connections in the graph. The same notes can appear as cards on a canvas or rows in a searchable table.

> [!NOTE]
> **Work in progress:** Rustdian is still in active development and is not yet feature-complete. **All contributions are welcome** — see [Contributing](#contributing) and [CONTRIBUTING.md](CONTRIBUTING.md). The interface is currently in Spanish. **Use a copy of your vault** while testing edits, renames and file moves.

## A 42-second tour

[![Watch Rustdian highlight connections, move a card on a canvas and update a note from a table](docs/media/tour.webp)](docs/media/rustdian.mp4)

**[Full video · MP4 · 1360 × 860](docs/media/rustdian.mp4)** · [Download](https://raw.githubusercontent.com/Niiihuel/rustdian/main/docs/media/rustdian.mp4) · [Chapters and capture notes](docs/media/README.md)

Follow a link to *Omega Centauri*, find another observation, and add a link with autocomplete. At 0:28, checking *Dibujado* in the catalog updates the property in the Markdown file.

## Inside a vault

| [Search and link completion](docs/media/search.png) | [Graph and color groups](docs/media/graph.png) |
| :---: | :---: |
| [![A search for binoculares beside a wikilink suggestion for Omega Centauri](docs/media/search.png)](docs/media/search.png) | [![Twenty-nine notes colored by folder in the graph](docs/media/graph.png)](docs/media/graph.png) |
| **[Canvas](docs/media/canvas.png)** | **[Bases](docs/media/catalog.png)** |
| [![A light canvas with the observation plan, linked cards and an illustration of the observatory](docs/media/canvas.png)](docs/media/canvas.png) | [![The same vault as a table with type, instrument, date and checkbox columns](docs/media/catalog.png)](docs/media/catalog.png) |

- **Editing** supports live preview, source and reading modes, folding, tables, math and multiple cursors.
- **Navigation** includes full-vault search, backlinks, tags, bookmarks, quick switching and local or global graphs.
- **Canvas and Bases** let you connect cards, filter and sort notes, evaluate formulas and edit properties from a table.
- **Attachments** open beside your notes, including images, PDFs, audio and video.

## Build on Linux

Use a current stable Rust toolchain, a C/C++ toolchain, `pkg-config`, Vulkan drivers and the development packages for libmpv, XKB, XCB and Wayland. The [Linux workflow](.github/workflows/build.yml) lists Ubuntu packages. Linux x86-64 is the platform tested here.

```sh
git clone git@github.com:Niiihuel/rustdian.git
cd rustdian
cargo run --release --locked -p rustdian-app
```

The build embeds the fonts and icons, and loads the system's `libmpv` on demand when opening audio or video attachments. Run `cargo test --workspace --locked` to test all five crates.

## Try Atlas austral

[Atlas austral](examples/Atlas%20austral) is a fictional observing journal from the mountains of Córdoba, Argentina. It includes 29 notes, a canvas, a catalog and an illustration.

1. Copy the sample folder to a location where you can edit it.
2. Choose **Abrir una carpeta como bóveda** in Rustdian and select the copy. Open **Cielo de invierno**. Press **Ctrl E** to switch between editing and reading.
3. Follow **Omega Centauri**, then press **Ctrl Shift F** and search for `binoculares`. Press **Ctrl G** to explore the graph.
4. Open **Plan de observación** to move a card or **Catálogo** to edit a property. **Ctrl O** takes you back to any note.

## Obsidian and Rustdian

Measured on the same CachyOS Linux x86-64 machine (AMD Ryzen 9 270, Radeon 780M, Wayland), opening *Cielo de invierno* in disposable copies of *Atlas austral*.

### Runtime (median of 5 alternating runs)

| Metric | Obsidian 1.16.2 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| Startup to ready note | 1,011.5 ms | 505.2 ms |
| RAM total (PSS, full process tree) | 488.7 MiB | 83.6 MiB |
| RAM private (full process tree) | 341.1 MiB | 82.6 MiB |
| OS processes (idle) | 7 | 1 |
| CPU time during startup + settle (5 s) | 3,840 ms | 330 ms |
| CPU usage at idle (10 s, % of 1 core) | 0.2% | 0.0% |
| GPU engine time during startup + settle (5 s) | 18.6 ms | 174.1 ms |
| GPU engine usage at idle (10 s) | 0.0% | 0.0% |
| GPU resident memory (VRAM + GTT) | 169.6 MiB | 188.1 MiB |

Rustdian runs as a single process with roughly **5.8× less total RAM**, **2× faster startup**, **~11× less startup CPU work**, and **0.0% median CPU and GPU usage at idle**. Because GPUI draws the full UI and glyph/image atlases directly through Vulkan, Rustdian uses more GPU engine time during startup and keeps slightly more resident GTT memory.

### Disk footprint

Rustdian has a larger single executable, while Obsidian depends on a separate Electron runtime and larger shared-library closure. On Unix, Rustdian loads `libmpv` on demand (`dlopen`) only when playing audio or video.

| Logical file size | Obsidian 1.16.2 | Rustdian 0.1.0 |
| --- | ---: | ---: |
| App files alone | 24.66 MiB | 46.26 MiB |
| App plus runtime | 362.57 MiB | 46.26 MiB |
| Additional linked libraries | 109.54 MiB | 4.58 MiB |
| **App, runtime and linked libraries** | **472.11 MiB** | **50.84 MiB** |

Shared files can already be installed, so disk totals do not predict incremental space on another machine. **Behavioral checks** use an earlier Obsidian 1.15.1 reference: Rustdian matched **588 of 588** recorded Bases formula results, and both apps counted 24 words, 151 characters, five properties and one backlink on the same test note. The [measurements and screenshots](docs/parity/README.md) include the full min–max ranges, commands, inputs and limitations.

### Current limits

- **Official core features first (24 / 29 implemented), no community plugin system yet:** Rustdian implements 24 of Obsidian's 29 built-in core plugins (including Bases, Canvas, Graph, File recovery, Workspaces and Slash commands). **Audio recorder**, **Slides** and **Web viewer** are not implemented yet, and **Sync** / **Publish** are Obsidian's proprietary hosted services. A third-party plugin system and ecosystem will not be started until the remaining local core features are finished. See the full [core plugin status table](docs/parity/README.md#core-features-and-built-in-plugins).
- **Incomplete views and details:** Canvas web cards show their URL. Map and Kanban views in Bases fall back to a table. The graph color picker lacks a screen eyedropper. Moving a whole vault still needs manual verification. The [design notes](docs/specs) document the reference behavior and remaining differences.

## Contributing

**Rustdian is not finished yet and all contributions are welcome** — bug reports, bug fixes, UI/UX parity work, performance improvements, macOS and Windows support, English/i18n localization, tests and documentation. English and Spanish are both welcome.

- **AI tools are welcome with a human in the loop:** You may use coding assistants (Claude, Codex, Copilot, Cursor, etc.), provided you read, test and understand every line you submit, disclose AI assistance in your PR, and write PR descriptions and review replies in your own words. Fully autonomous or unreviewed AI PRs are not accepted.
- **Original code:** All code must be original Rust/GPUI compatible with Apache 2.0 (never copy or port proprietary code). To be open about it: the [specifications](docs/specs) come from running Obsidian and from inspecting its installed files, including parts of its scripts, and each one cites what it looked at.

Read [CONTRIBUTING.md](CONTRIBUTING.md) ([versión en español](CONTRIBUTING.es.md)) before opening a pull request.

## Support

If Rustdian is useful to you, [star the repository](https://github.com/Niiihuel/rustdian/stargazers) or [sponsor development](https://github.com/sponsors/Niiihuel).

## Star history

<a href="https://www.star-history.com/?repos=Niiihuel%2Frustdian&type=date&legend=top-left">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=Niiihuel%2Frustdian&type=date&legend=top-left&theme=dark">
    <img alt="Rustdian stars over time" src="https://api.star-history.com/chart?repos=Niiihuel%2Frustdian&type=date&legend=top-left" width="640">
  </picture>
</a>

## License

Rustdian is an independent project released under the [Apache License 2.0](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) for fonts, icons and other credits. Rustdian is unaffiliated with Obsidian.
