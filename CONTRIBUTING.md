# Contributing to Rustdian

[Leer en español](CONTRIBUTING.es.md)

**Rustdian is an active work in progress and is not yet feature-complete.** All contributions are welcome — bug reports, bug fixes, performance improvements, UI/UX parity work, macOS and Windows support, English/i18n localization, tests, and documentation.

Both **English** and **Spanish** are welcome in issues, pull requests, and discussions.

## Ways to contribute

- **Report bugs or visual differences**: include steps to reproduce, your OS/GPU, and screenshots or logs when helpful.
- **Fix bugs or close parity gaps**: check the existing specifications in [docs/specs](docs/specs) and the current limits listed in [README.md](README.md#current-limits).
- **Platform support & localization**: Linux x86-64 is currently the primary tested target; help porting and testing on macOS and Windows or adding multi-language UI support is especially valuable.
- **Tests and benchmarks**: unit tests across the workspace crates and reproducible comparisons in [tools/parity](tools/parity).

## Original code and licenses

Rustdian is an independent open-source project licensed under the [Apache License 2.0](LICENSE).

- All contributed code must be **100% original Rust/GPUI**.
- **Never** copy, paste, or port proprietary code from Obsidian or any source with an incompatible license.
- The specifications in [docs/specs](docs/specs) record behavior, measurements and visual tokens. They come from running Obsidian and from inspecting its installed files (its style sheet and parts of its scripts), as each one cites, so this is **not** a clean-room project. Implementations are written from scratch from those specifications, without copying or porting its code.
- Icons come from Lucide and Feather, and fonts from their open-source projects, under the licenses in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Do not add artwork of Obsidian's.

## Development workflow

1. For large features or architectural changes, open an issue first to align on approach.
2. Keep pull requests focused on a single topic so they are easy to review.
3. Run the local checks before opening a PR:
   ```sh
   cargo check --workspace --locked
   TZ=America/Argentina/Buenos_Aires cargo test --workspace --locked
   ```
   *(The `TZ` override matches the timezone used to record the Bases date-formula fixture in `crates/rustdian-app/src/bases/answers.txt`.)*
4. If your change touches the UI, run the desktop app (`cargo run --locked -p rustdian-app`) and verify both **dark** and **light** themes.
5. Keep auxiliary scripts in Rust (matching `tools/parity/*.rs`) rather than adding ad-hoc Python dependencies.

## AI-Assisted Contributions Policy

Following established practices from projects like Zed, Ghostty, and LLVM, **AI coding tools are welcome in Rustdian**, provided a human remains firmly in charge of quality, comprehension, and communication.

### 1. Human-in-the-loop required (no autonomous PRs)
Using LLMs or coding agents (Claude, Codex, Copilot, Cursor, etc.) to explore the codebase, draft code, write tests, or debug is completely fine. However, **fully autonomous agent pull requests or unreviewed "drive-by" submissions are not accepted** and may be closed without review.

### 2. You own every line you submit
Before opening a PR, you must read, run, and genuinely understand every line of your diff. If you cannot explain *why* a change works or how it interacts with the rest of the workspace during code review, please do not submit it yet.

### 3. Disclose AI assistance
Clearly note in your pull request description whether AI tools were used, which tool(s) assisted, and roughly what they helped with (for example: drafting unit tests, refactoring a module, or investigating a bug).

### 4. Write communication in your own voice
Please write issue descriptions, pull request summaries, and review replies **yourself**. Keep them direct, concise, and factual — do not paste raw, verbose LLM-generated prose into discussions.
*(If you use a translator or LLM to polish a non-native language, feel free to keep it brief or simply write in Spanish or English directly.)*

### 5. Keep diffs grounded and verified
- Verify every technical claim locally with real compiler, test, and runtime output.
- Strip redundant AI-generated comments, unrelated refactors, and speculative changes outside the scope of your PR.
- Ensure all AI-assisted code is original and compatible with the [Apache License 2.0](LICENSE) (see [Original code and licenses](#original-code-and-licenses) above).
