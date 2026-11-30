#!/usr/bin/env bash
# Install mdview on Linux: binary, icons, desktop entry, and *.md file association.
#
#   ./install.sh                 per-user install into ~/.local (no root needed)
#   ./install.sh --system        system-wide install into /usr/local (uses sudo)
#   ./install.sh --prefix DIR    install into DIR/{bin,share}
#   ./install.sh --no-default    don't make mdview the default app for Markdown
#   ./install.sh --no-build      don't run cargo; use the existing target/release/mdview
#   ./install.sh --uninstall     remove what this script installed (same prefix options apply)
set -euo pipefail

APP=mdview
SRC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${HOME}/.local"
SYSTEM=0
SET_DEFAULT=1
BUILD=1
UNINSTALL=0
MIME_TYPES=(text/markdown text/x-markdown)
ICON_SIZES=(16 24 32 48 64 128 256 512)

usage() { sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; }

while [[ $# -gt 0 ]]; do
    case "$1" in
        --system)     SYSTEM=1; PREFIX=/usr/local ;;
        --prefix)     [[ $# -ge 2 ]] || { echo "--prefix needs a directory" >&2; exit 2; }; PREFIX="$2"; shift ;;
        --prefix=*)   PREFIX="${1#--prefix=}" ;;
        --no-default) SET_DEFAULT=0 ;;
        --no-build)   BUILD=0 ;;
        --uninstall)  UNINSTALL=1 ;;
        -h|--help)    usage; exit 0 ;;
        *) echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

if [[ "$(uname -s)" != Linux ]]; then
    echo "install.sh supports Linux only." >&2
    exit 1
fi

PREFIX="${PREFIX%/}"
BIN_DIR="$PREFIX/bin"
APPS_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor"
DESKTOP_FILE="$APPS_DIR/$APP.desktop"

# Use sudo only when the prefix isn't writable by us.
SUDO=""
if [[ $EUID -ne 0 ]]; then
    probe="$PREFIX"
    while [[ ! -e "$probe" ]]; do probe="$(dirname "$probe")"; done
    if [[ ! -w "$probe" ]] || { [[ $SYSTEM -eq 1 ]] && [[ ! -w "$PREFIX/share" ]]; }; then
        command -v sudo >/dev/null || { echo "Need root to write to $PREFIX (sudo not found)." >&2; exit 1; }
        SUDO=sudo
    fi
fi
run() { ${SUDO:+$SUDO} "$@"; }

refresh_caches() {
    if command -v update-desktop-database >/dev/null; then
        run update-desktop-database -q "$APPS_DIR" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null && [[ -f "$ICON_DIR/index.theme" ]]; then
        run gtk-update-icon-cache -q -t -f "$ICON_DIR" || true
    fi
    # Some desktops only notice new icons after the directory mtime changes.
    run touch "$ICON_DIR" 2>/dev/null || true
}

if [[ $UNINSTALL -eq 1 ]]; then
    echo "Removing $APP from $PREFIX"
    run rm -f "$BIN_DIR/$APP" "$DESKTOP_FILE" "$ICON_DIR/scalable/apps/$APP.svg"
    for s in "${ICON_SIZES[@]}"; do run rm -f "$ICON_DIR/${s}x${s}/apps/$APP.png"; done
    refresh_caches
    if command -v xdg-mime >/dev/null; then
        for m in "${MIME_TYPES[@]}"; do
            if [[ "$(xdg-mime query default "$m" 2>/dev/null)" == "$APP.desktop" ]]; then
                echo "Note: $APP.desktop is still listed as the default for $m in ~/.config/mimeapps.list;"
                echo "      choose another app with 'Open With…' or: xdg-mime default <app>.desktop $m"
            fi
        done
    fi
    echo "Done."
    exit 0
fi

# ---- build ----
BINARY="$SRC_DIR/target/release/$APP"
if [[ $BUILD -eq 1 ]]; then
    if command -v cargo >/dev/null; then
        echo "Building release binary…"
        (cd "$SRC_DIR" && cargo build --release)
    elif [[ ! -x "$BINARY" ]]; then
        echo "cargo not found and $BINARY does not exist." >&2
        exit 1
    else
        echo "cargo not found; using existing $BINARY"
    fi
fi
[[ -x "$BINARY" ]] || { echo "Binary not found: $BINARY (build it or drop --no-build)" >&2; exit 1; }

# ---- install ----
echo "Installing $APP into $PREFIX${SUDO:+ (via sudo)}"
run install -Dm755 "$BINARY" "$BIN_DIR/$APP"

run install -Dm644 "$SRC_DIR/assets/icons/$APP.svg" "$ICON_DIR/scalable/apps/$APP.svg"
for s in "${ICON_SIZES[@]}"; do
    run install -Dm644 "$SRC_DIR/assets/icons/$APP-$s.png" "$ICON_DIR/${s}x${s}/apps/$APP.png"
done

tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
cat > "$tmp" <<EOF
[Desktop Entry]
Type=Application
Name=Markdown Viewer
GenericName=Markdown Viewer
Comment=View Markdown files with diagrams, tables and images
Exec="$BIN_DIR/$APP" %f
TryExec=$BIN_DIR/$APP
Icon=$APP
Terminal=false
StartupNotify=true
StartupWMClass=$APP
MimeType=$(IFS=';'; echo "${MIME_TYPES[*]}");
Categories=Office;Viewer;Utility;TextTools;
Keywords=markdown;md;mermaid;viewer;
EOF
run install -Dm644 "$tmp" "$DESKTOP_FILE"

refresh_caches

# ---- file association (always per-user: mimeapps.list lives in the user's config) ----
if [[ $SET_DEFAULT -eq 1 ]]; then
    if command -v xdg-mime >/dev/null; then
        for m in "${MIME_TYPES[@]}"; do xdg-mime default "$APP.desktop" "$m"; done
        echo "Default app for Markdown: $(xdg-mime query default text/markdown)"
    else
        echo "xdg-mime not found; skipping file association (install xdg-utils to set it)."
    fi
fi

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Note: $BIN_DIR is not on your PATH (the desktop entry works regardless)." ;;
esac

echo "Installed: $BIN_DIR/$APP"
echo "Open a .md file from your file manager, or run: $APP FILE.md"
