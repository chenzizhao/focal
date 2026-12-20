# AGENTS.md

Guidance for coding agents working in this repository.

## Project

Focal is a personal, stripped-down fork of `niklas-heer/focal`: a native Rust/GPUI Markdown editor for macOS (iA Writer's minimal look with live rendering, opened from the terminal). See [README.md](README.md) for fork changes and usage.

## Invariants

- **The file is the document.** Opening and saving an unedited file must produce identical bytes. Never normalize whitespace, line endings or Markdown style. The only permitted rewrite is an edited table, serialized with aligned columns.
- **Native first.** Native Rust with GPUI (Metal on macOS), using macOS services (`objc2` bridges) where GPUI has none. No web views for editing (math and Vega charts run in embedded QuickJS; `WKWebView` is used only for Print/PDF export).
- **Stable rendering.** Styling must not flicker, jump or disappear while scrolling or typing.
- **Accessible.** The editor's accessibility tree carries the rendered text, the selection and tables. Keep it in step with rendering changes.

## Stack

- Rust (pinned in `rust-toolchain.toml`), a Cargo workspace:
  - `crates/focal-core`: the UI-free editor model. Markdown analysis with `pulldown-cmark`, line display maps, the buffer with undo, Markdown-aware edits, and accessibility text chunks. Put logic here and unit-test it.
  - `crates/focal`: the GPUI app through `gpui-kit` (pinned exactly; it pins `gpui-pre`). The window's root is a `Workspace` (`workspace.rs`) holding the `Editor` (`editor.rs`), bottom bar (`bar.rs`), folder mode (`folder.rs`), quick switcher (`switcher.rs`), and image viewer (`viewer.rs`). Tables are drawn in `table_view.rs` and edited through `grid.rs`; settings (`settings.rs`), menus (`menus.rs`), spelling/grammar (`spell.rs`), printing/PDF (`print.rs`), and accessibility (`accessibility.rs`) have their own modules. Icons are Lucide SVGs in `assets/icons`, built in through `icons.rs`.
- Commands: `mise run build`, `mise run run -- FILE`, `mise run test`, `mise run check` (fmt, Clippy with `-D warnings`, tests), `mise run stress`, `mise run bundle` (ad hoc `build/Focal.app`), `mise run install-app`, `mise run clean`.
- Packaging lives in `packaging/` (`Info.plist`, icon, Homebrew cask template `focal.rb`) and `scripts/` (`bundle`, `mathjax`, `vega`). Releases are published via `.github/workflows/release.yml` when pushing a `v*` tag.
- `unsafe` code is denied everywhere except narrow macOS bridges: `print.rs` (WebKit printing), `writing_tools.rs` (Apple Writing Tools), `SpellChecker::check` in `spell.rs`, and `tag` in `style.rs` (NaturalLanguage `NLTagger`). Other macOS OS calls live in `platform/macos.rs`.
- `FOCAL_TRACE=1` prints timings and the caret per change. `FOCAL_FOREGROUND=1` keeps `focal` in the terminal like `--wait`. `FOCAL_APPEARANCE=light` or `dark` overrides system appearance.
- Debug builds are large (several GB); run `mise run clean` when done.
- CI (`.github/workflows/check.yml`) runs `mise run check` on macOS (`macos-15`).

## Conventions

- Conventional commits, such as `feat(tables): …` or `fix(render): …`.
- The bundled iA Writer fonts are licensed under the SIL Open Font License 1.1 with the reserved name "iA Writer"; keep them unmodified alongside `assets/fonts/LICENSE.md`. Keep `assets/fonts/JetBrainsMono-OFL.txt`, `assets/icons/LICENSE`, `assets/mathjax/LICENSE`, and `assets/vega/LICENSE` alongside their assets.
