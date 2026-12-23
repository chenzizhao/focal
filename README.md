<p align="center">
  <img src="assets/icon.png" alt="Focal's icon" width="96" height="96">
</p>

<h1 align="center">Focal</h1>

<p align="center">
  A personal, stripped-down fork of <a href="https://github.com/niklas-heer/focal">niklas-heer/focal</a> — a native Rust/GPUI Markdown editor for macOS.
</p>

See [upstream `niklas-heer/focal`](https://github.com/niklas-heer/focal) for full documentation, screenshots, shortcuts, and design notes.

## Changes from upstream

### Added / Changed

- **Auto-hide window chrome while typing** — hides traffic lights and top chrome while typing; restores on pointer movement.
- **Brighter dark focus mode** — raises dimmed-text opacity in dark mode from `0.3` to `0.5` (light mode stays `0.3`).
- **Wider blinking caret** — widened to `3px` for better visibility.
- **Slimmer app bundle (69 MB → ~17 MB)** — tuned release profile (`opt-level = "s"`, `lto = "fat"`, `codegen-units = 1`) and gzipped embedded MathJax & Vega JS bundles (`flate2`, decompressed on demand).
- **Default font set to JetBrains Mono** — bundled `JetBrains Mono` as the sole bundled and default prose/code font.

### Removed

- **Modal editing** — Vim and Helix modes (`vim.rs`, `helix.rs`, `modal.rs`, `keys.rs`, `search.rs`, `editor/modal.rs`) and *Editing Keys* menus/settings.
- **Most diagram renderers** — Mermaid, Graphviz, Svgbob, Pikchr, WaveDrom, GeoJSON/TopoJSON maps, STL 3D models, and external D2/PlantUML hooks. *(Kept: Vega, Vega-Lite, and MathJax.)*
- **Code-block syntax highlighting** — removed `highlight.rs` and all 20 `gpui-kit` `tree-sitter-*` grammar features.
- **Emoji shortcodes** — removed `emojis` crate and `:shortcode:` replacement.
- **Auto-updater** — removed `updates.rs`, `Sparkle.framework` bundling, and update checks.
- **Extra bundled fonts** — dropped bundled Libron, Commit Mono, and iA Writer Quattro/Duo/Mono. *(Bundled JetBrains Mono only; any installed macOS font remains selectable in Settings — see [Using iA Writer fonts](#using-ia-writer-fonts) below.)*
- **Linux support** — removed Linux platform backend, packaging, and scripts (macOS-only).

## Install (macOS)

```sh
brew install --cask chenzizhao/tap/focal
xattr -dr com.apple.quarantine /Applications/Focal.app
```

*(Ad-hoc signed, not Apple-notarized — clearing the quarantine attribute once avoids the Gatekeeper warning.)*

## Using iA Writer fonts

iA Writer fonts are not bundled in this fork, so install them on macOS and select them as a custom typeface in Focal:

1. **Install the fonts** via Homebrew:
   ```sh
   brew install --cask font-ia-writer-quattro font-ia-writer-duo font-ia-writer-mono
   ```
   Or download them directly from [iaolo/iA-Fonts](https://github.com/iaolo/iA-Fonts) and install the `.ttf` files via Font Book (or copy them to `~/Library/Fonts`).
2. **Select in Focal:** open **Settings (`⌘,`) → Text**, click **Other…** under Prose or Code, and choose `iA Writer Quattro S`, `iA Writer Duo S`, or `iA Writer Mono S` (or the variable `V` variants). *(Only monospaced families such as `iA Writer Mono S` appear in the Code picker.)*

## Build & install

Requires [mise](https://mise.jdx.dev) and `rustup` (toolchain pinned in `rust-toolchain.toml`):

```sh
mise run install-app   # build Focal.app and copy to /Applications
mise run check         # formatting, Clippy, and tests
```

## Terminal usage

```sh
focal notes.md         # open a file
focal ~/Notes          # open a folder with sidebar
cat draft.md | focal   # open piped text as a new document
focal --wait msg.md    # wait until window closes ($EDITOR)
```

## License

[MIT](LICENSE). Bundled JetBrains Mono typefaces are licensed under the [SIL Open Font License 1.1](assets/fonts/JetBrainsMono-OFL.txt), and Lucide icons under the [ISC license](assets/icons/LICENSE).
