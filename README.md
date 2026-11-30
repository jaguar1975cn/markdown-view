# mdview — desktop Markdown viewer (Rust)

Uses the OS webview (WebKitGTK on Linux, WebView2 on Windows) — no installed browser needed.
All JS/CSS (mermaid, svg-pan-zoom, highlight.js, GitHub styles) is embedded in the binary.

    mdview [file.md]

Features: GFM (tables, task lists, strikethrough, footnotes, alerts, autolinks), raw HTML,
local/remote images, syntax highlighting, mermaid diagrams (click → zoom/pan overlay; images too),
relative `.md` links open in-app with back/forward, external links open in the system browser,
live reload on save, table of contents, find, zoom, light/dark theme, drag & drop.

Shortcuts: Ctrl+O open · F5 reload · Ctrl+F find · Ctrl+T contents · Ctrl+Shift+W page width (960 → 1200 → full) · Ctrl +/−/0 zoom · Alt+←/→ back/forward.

## Build

Linux (Fedora): `sudo dnf install webkit2gtk4.1-devel gtk3-devel` (Debian/Ubuntu: `libwebkit2gtk-4.1-dev libgtk-3-dev`)
then `cargo build --release` → `target/release/mdview`. Runtime needs `webkit2gtk4.1`.

Windows: `cargo build --release` with the MSVC toolchain. Runtime needs WebView2
(preinstalled on Windows 10/11).
