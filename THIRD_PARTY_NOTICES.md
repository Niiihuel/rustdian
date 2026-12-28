# Credits and licenses

Rustdian's original code is available under [Apache 2.0](LICENSE). The following components keep their own licenses.

## Icons and type

- [Lucide](https://lucide.dev/license) and [Feather](https://github.com/feathericons/feather) supply the SVGs in [assets/icons/lucide](assets/icons/lucide). Rustdian uses names that describe the role of each icon. Some files have different stroke widths or filled shapes. See the [ISC and MIT notices](LICENSES/Lucide.txt).
- [Inter](https://github.com/rsms/inter/blob/master/LICENSE.txt) supplies the interface and text fonts, including static weights. [Rustdian Title](assets/fonts/inter/Inter-Title.ttf) derives from Inter Bold. The [tracking tool](tools/fonts/track.rs) changes the glyph advances and family name.
- [Source Code Pro](https://github.com/adobe-fonts/source-code-pro/blob/release/LICENSE.md) supplies the monospace fonts.
- [MathJax](https://github.com/mathjax/MathJax-src) supplies the math fonts. The [font notes](assets/fonts/mathjax/README.md) describe the format conversion and changes to the character maps.

The fonts and their derivatives are distributed under the [SIL Open Font License 1.1](LICENSES/OFL-1.1.txt).

## Software

Rustdian uses [GPUI](https://www.gpui.rs/) to render its interface. The [workspace manifest](Cargo.toml) lists direct dependencies and [Cargo.lock](Cargo.lock) records the exact Rust packages used by this source tree. The local [mpv crate](crates/mpv) calls a separately installed [libmpv](https://github.com/mpv-player/mpv) through its client API. The system library and its codecs are supplied by the operating system.

## Examples and reference material

The *Atlas austral* journal is fictional. The [illustration](examples/Atlas%20austral/Im%C3%A1genes/Las%20sierras.png) was made with OpenAI image generation. The [capture notes](docs/media/README.md) explain which material is generated and how the app was recorded.

[Obsidian](https://obsidian.md/) is referenced for interoperability and comparison. The [specifications](docs/specs) were made by running it and by inspecting its installed files: its style sheet and parts of its scripts. The copies of Inter and Source Code Pro were first taken from its package, under their own open license. [Historical captures](docs/parity/README.md) show the two programs side by side for those tests. Rustdian has its own [mark](assets/images/rustdian.svg) and is an independent project. Obsidian's application code and runtime are separate from this distribution.
