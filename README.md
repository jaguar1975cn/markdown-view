# mdview — desktop Markdown viewer (Rust)

[![CI](https://github.com/jaguar1975cn/markdown-view/actions/workflows/ci.yml/badge.svg)](https://github.com/jaguar1975cn/markdown-view/actions/workflows/ci.yml)

Uses the OS webview (WebKitGTK on Linux, WebView2 on Windows) — no installed browser needed.
All JS/CSS (mermaid, svg-pan-zoom, highlight.js, GitHub styles) is embedded in the binary.

    mdview [file.md]

Features: GFM (tables, task lists, strikethrough, footnotes, alerts, autolinks), raw HTML,
local/remote images, syntax highlighting, mermaid diagrams (click → zoom/pan overlay; images too),
relative `.md` links open in-app with back/forward, external links open in the system browser,
live reload on save, table of contents, find, zoom, light/dark theme, drag & drop.

Shortcuts: Ctrl+O open · F5 reload · Ctrl+F find · Ctrl+T contents · Ctrl+Shift+W page width (960 → 1200 → full) · Ctrl +/−/0 zoom · Alt+←/→ back/forward.

## Install (Linux)

    ./install.sh              # builds, installs to ~/.local, makes mdview the default for .md files
    ./install.sh --system     # /usr/local (sudo); also --prefix DIR, --no-default, --no-build
    ./install.sh --uninstall  # same prefix options apply

Installs the binary, hicolor icons and a `mdview.desktop` entry, then runs
`xdg-mime default mdview.desktop text/markdown`.

## Build

Linux (Fedora): `sudo dnf install webkit2gtk4.1-devel gtk3-devel` (Debian/Ubuntu: `libwebkit2gtk-4.1-dev libgtk-3-dev`)
then `cargo build --release` → `target/release/mdview`. Runtime needs `webkit2gtk4.1`.

Windows: `cargo build --release` with the MSVC toolchain (the icon in
`assets/icons/mdview.ico` is embedded into the .exe by `build.rs`). Runtime needs WebView2
(preinstalled on Windows 10/11).

Prebuilt Linux and Windows binaries are produced by GitHub Actions for every push
(download them from the workflow run's artifacts); pushing a `v*` tag publishes a release.

## License

MIT — see [LICENSE](LICENSE). Bundled third-party web assets (mermaid, svg-pan-zoom,
highlight.js, github-markdown-css) keep their own licenses; see
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
