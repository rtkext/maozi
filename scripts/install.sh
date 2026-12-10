#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

APP_NAME="Maozi"
BUNDLE_NAME="${APP_NAME}.app"
GUI_BIN="maozi"
QL_BIN="maozi-ql"

MODE="system"
UNINSTALL=0
SKIP_BUILD=0
WITH_QL=1
WITH_BIN=1
CODESIGN=1
OS_OVERRIDE=""
PREFIX=""
APP_DIR=""
BIN_DIR=""
TARGET_DIR=""

usage() {
    cat <<'EOF'
Install Maozi (GUI + optional standalone maozi-ql) onto macOS or Linux.

USAGE:
  ./scripts/install.sh [OPTIONS]

OPTIONS:
  --system             Install system-wide (default):
                         macOS: /Applications/Maozi.app + /usr/local/bin/{maozi,maozi-ql}
                         Linux: /usr/local/{bin,share/maozi,share/applications,share/icons}
  --user               Install for the current user (no root needed):
                         macOS: ~/Applications/Maozi.app + ~/.local/bin/{maozi,maozi-ql}
                         Linux: ~/.local/{bin,share/maozi,share/applications,share/icons}
  --prefix <DIR>       Install prefix on Linux, or CLI bin parent (<DIR>/bin) on macOS
  --app-dir <DIR>      macOS .app bundle parent directory (overrides --system/--user)
  --bin-dir <DIR>      Directory for CLI symlinks on macOS (or binaries on Linux)
  --target-dir <DIR>   Cargo target directory (default: <repo>/target)
  --skip-build         Use pre-built binaries in <target-dir>/release without calling cargo
  --no-ql              Do not build or install standalone maozi-ql
  --no-bin             macOS only: do not create CLI symlinks in --bin-dir
  --no-codesign        macOS only: skip ad-hoc codesign of Maozi.app
  --uninstall          Remove installed bundle / binaries / desktop entry / symlinks
  --os <macos|linux>   Override OS detection (for staged packaging/testing)
  -h, --help           Show this help message
EOF
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --system) MODE="system" ;;
        --user) MODE="user" ;;
        --prefix)
            shift
            [ "$#" -gt 0 ] || { echo "Error: --prefix requires a directory" >&2; exit 2; }
            PREFIX="$1"
            ;;
        --prefix=*) PREFIX="${1#--prefix=}" ;;
        --app-dir)
            shift
            [ "$#" -gt 0 ] || { echo "Error: --app-dir requires a directory" >&2; exit 2; }
            APP_DIR="$1"
            ;;
        --app-dir=*) APP_DIR="${1#--app-dir=}" ;;
        --bin-dir)
            shift
            [ "$#" -gt 0 ] || { echo "Error: --bin-dir requires a directory" >&2; exit 2; }
            BIN_DIR="$1"
            ;;
        --bin-dir=*) BIN_DIR="${1#--bin-dir=}" ;;
        --target-dir)
            shift
            [ "$#" -gt 0 ] || { echo "Error: --target-dir requires a directory" >&2; exit 2; }
            TARGET_DIR="$1"
            ;;
        --target-dir=*) TARGET_DIR="${1#--target-dir=}" ;;
        --os)
            shift
            [ "$#" -gt 0 ] || { echo "Error: --os requires macos or linux" >&2; exit 2; }
            OS_OVERRIDE="$1"
            ;;
        --os=*) OS_OVERRIDE="${1#--os=}" ;;
        --skip-build) SKIP_BUILD=1 ;;
        --no-ql) WITH_QL=0 ;;
        --no-bin) WITH_BIN=0 ;;
        --no-codesign) CODESIGN=0 ;;
        --uninstall) UNINSTALL=1 ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
    shift
done

detect_os() {
    if [ -n "$OS_OVERRIDE" ]; then
        case "$OS_OVERRIDE" in
            macos|Darwin|darwin) echo "macos" ;;
            linux|Linux) echo "linux" ;;
            *) echo "Error: unsupported --os '$OS_OVERRIDE'" >&2; exit 2 ;;
        esac
        return
    fi
    case "$(uname -s)" in
        Darwin) echo "macos" ;;
        Linux) echo "linux" ;;
        *)
            echo "Error: unsupported OS '$(uname -s)'. Only macOS and Linux are supported by install.sh." >&2
            exit 1
            ;;
    esac
}

to_abspath() {
    case "$1" in
        /*) printf '%s\n' "$1" ;;
        *) printf '%s/%s\n' "$(pwd)" "$1" ;;
    esac
}

TARGET_OS="$(detect_os)"
if [ -z "$TARGET_DIR" ]; then
    TARGET_DIR="$REPO_ROOT/target"
fi
TARGET_DIR="$(to_abspath "$TARGET_DIR")"

if [ "$TARGET_OS" = "macos" ]; then
    if [ -z "$APP_DIR" ]; then
        if [ "$MODE" = "user" ]; then
            APP_DIR="$HOME/Applications"
        else
            APP_DIR="/Applications"
        fi
    fi
    if [ -z "$BIN_DIR" ]; then
        if [ -n "$PREFIX" ]; then
            BIN_DIR="$PREFIX/bin"
        elif [ "$MODE" = "user" ]; then
            BIN_DIR="$HOME/.local/bin"
        else
            BIN_DIR="/usr/local/bin"
        fi
    fi
    APP_DIR="$(to_abspath "$APP_DIR")"
    BIN_DIR="$(to_abspath "$BIN_DIR")"
else
    if [ -z "$PREFIX" ]; then
        if [ "$MODE" = "user" ]; then
            PREFIX="$HOME/.local"
        else
            PREFIX="/usr/local"
        fi
    fi
    PREFIX="$(to_abspath "$PREFIX")"
    if [ -z "$BIN_DIR" ]; then
        BIN_DIR="$PREFIX/bin"
    fi
    BIN_DIR="$(to_abspath "$BIN_DIR")"
fi

needs_priv_for_dir() {
    local dir="$1"
    while [ ! -e "$dir" ]; do
        local parent
        parent="$(dirname "$dir")"
        [ "$parent" != "$dir" ] || break
        dir="$parent"
    done
    [ ! -w "$dir" ]
}

run_for_dir() {
    local dir="$1"
    shift
    if needs_priv_for_dir "$dir"; then
        if [ "$(id -u)" -ne 0 ]; then
            if command -v sudo >/dev/null 2>&1; then
                sudo "$@"
                return
            fi
            echo "Error: '$dir' is not writable and sudo is unavailable. Re-run with --user or choose a writable destination." >&2
            exit 1
        fi
    fi
    "$@"
}

read_package_version() {
    local ver
    ver="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "$REPO_ROOT/Cargo.toml" | head -n 1)"
    if [ -n "$ver" ]; then
        echo "$ver"
    else
        echo "0.1.0"
    fi
}

render_template() {
    local template="$1"
    local output="$2"
    shift 2
    cp "$template" "$output"
    while [ "$#" -ge 2 ]; do
        local key="$1"
        local val="$2"
        shift 2
        local escaped
        escaped="$(printf '%s' "$val" | sed 's/[&|\\]/\\&/g')"
        sed -i.bak "s|@${key}@|${escaped}|g" "$output"
        rm -f "${output}.bak"
    done
}

build_macos_icns() {
    local png_src="$1"
    local dest_resources="$2"
    local work_dir="$3"

    if command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
        local iconset="$work_dir/AppIcon.iconset"
        mkdir -p "$iconset"
        local sz
        for sz in 16 32 128 256 512; do
            sips -z "$sz" "$sz" "$png_src" --out "$iconset/icon_${sz}x${sz}.png" >/dev/null 2>&1 || true
            local sz2=$((sz * 2))
            sips -z "$sz2" "$sz2" "$png_src" --out "$iconset/icon_${sz}x${sz}@2x.png" >/dev/null 2>&1 || true
        done
        if iconutil -c icns "$iconset" -o "$dest_resources/AppIcon.icns" >/dev/null 2>&1; then
            echo "AppIcon"
            return
        fi
    fi

    cp "$png_src" "$dest_resources/AppIcon.png"
    echo "AppIcon.png"
}

uninstall_macos() {
    local bundle_dest="$APP_DIR/$BUNDLE_NAME"
    if [ -e "$bundle_dest" ]; then
        echo "Removing $bundle_dest"
        run_for_dir "$APP_DIR" rm -rf "$bundle_dest"
    fi
    if [ "$WITH_BIN" -eq 1 ]; then
        local name
        for name in "$GUI_BIN" "$QL_BIN"; do
            local link_path="$BIN_DIR/$name"
            if [ -L "$link_path" ] || [ -e "$link_path" ]; then
                local target=""
                [ -L "$link_path" ] && target="$(readlink "$link_path" || true)"
                if [ -z "$target" ] || [ "${target#*"$BUNDLE_NAME"}" != "$target" ]; then
                    echo "Removing $link_path"
                    run_for_dir "$BIN_DIR" rm -f "$link_path"
                fi
            fi
        done
    fi
    echo "Uninstall complete."
}

uninstall_linux() {
    local share_dir="$PREFIX/share/maozi"
    local desktop_file="$PREFIX/share/applications/maozi.desktop"
    local icon_file="$PREFIX/share/icons/hicolor/32x32/apps/maozi.png"
    local name
    for name in "$GUI_BIN" "$QL_BIN"; do
        if [ -e "$BIN_DIR/$name" ] || [ -L "$BIN_DIR/$name" ]; then
            echo "Removing $BIN_DIR/$name"
            run_for_dir "$BIN_DIR" rm -f "$BIN_DIR/$name"
        fi
    done
    if [ -d "$share_dir" ]; then
        echo "Removing $share_dir"
        run_for_dir "$PREFIX/share" rm -rf "$share_dir"
    fi
    if [ -f "$desktop_file" ]; then
        echo "Removing $desktop_file"
        run_for_dir "$PREFIX/share/applications" rm -f "$desktop_file"
    fi
    if [ -f "$icon_file" ]; then
        echo "Removing $icon_file"
        run_for_dir "$PREFIX/share/icons" rm -f "$icon_file"
    fi
    echo "Uninstall complete."
}

if [ "$UNINSTALL" -eq 1 ]; then
    if [ "$TARGET_OS" = "macos" ]; then
        uninstall_macos
    else
        uninstall_linux
    fi
    exit 0
fi

build_release_binaries() {
    if ! command -v cargo >/dev/null 2>&1; then
        echo "Error: cargo not found on PATH." >&2
        exit 1
    fi
    echo "Building release binaries (locked)..."
    cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --target-dir "$TARGET_DIR" --release --locked --bin "$GUI_BIN"
    if [ "$WITH_QL" -eq 1 ]; then
        cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --target-dir "$TARGET_DIR" --release --locked -p maozi-quicklook --bin "$QL_BIN"
    fi
}

if [ "$SKIP_BUILD" -eq 0 ]; then
    build_release_binaries
fi

RELEASE_DIR="$TARGET_DIR/release"
GUI_SRC="$RELEASE_DIR/$GUI_BIN"
QL_SRC="$RELEASE_DIR/$QL_BIN"

[ -f "$GUI_SRC" ] || { echo "Error: missing binary $GUI_SRC (run without --skip-build first)" >&2; exit 1; }
if [ "$WITH_QL" -eq 1 ] && [ ! -f "$QL_SRC" ]; then
    echo "Error: missing binary $QL_SRC (run without --skip-build or pass --no-ql)" >&2
    exit 1
fi

STAGING="$(mktemp -d)"
cleanup() {
    rm -rf "$STAGING"
}
trap cleanup EXIT

VERSION="$(read_package_version)"

if [ "$TARGET_OS" = "macos" ]; then
    STAGED_APP="$STAGING/$BUNDLE_NAME"
    STAGED_CONTENTS="$STAGED_APP/Contents"
    STAGED_MACOS="$STAGED_CONTENTS/MacOS"
    STAGED_RESOURCES="$STAGED_CONTENTS/Resources"

    mkdir -p "$STAGED_MACOS" "$STAGED_RESOURCES/third-party"
    cp "$GUI_SRC" "$STAGED_MACOS/$GUI_BIN"
    chmod 755 "$STAGED_MACOS/$GUI_BIN"
    if [ "$WITH_QL" -eq 1 ]; then
        cp "$QL_SRC" "$STAGED_MACOS/$QL_BIN"
        chmod 755 "$STAGED_MACOS/$QL_BIN"
    fi

    if [ -d "$REPO_ROOT/third-party/yazi-plugins" ]; then
        cp -R "$REPO_ROOT/third-party/yazi-plugins" "$STAGED_RESOURCES/third-party/"
    fi

    ICON_FILE="$(build_macos_icns "$REPO_ROOT/assets/icon.png" "$STAGED_RESOURCES" "$STAGING")"
    render_template \
        "$REPO_ROOT/assets/macos/Info.plist.in" \
        "$STAGED_CONTENTS/Info.plist" \
        "VERSION" "$VERSION" \
        "ICON_FILE" "$ICON_FILE"
    printf 'APPL????' > "$STAGED_CONTENTS/PkgInfo"

    if [ "$CODESIGN" -eq 1 ] && command -v codesign >/dev/null 2>&1; then
        codesign --force --deep --sign - "$STAGED_APP" >/dev/null
    fi

    BUNDLE_DEST="$APP_DIR/$BUNDLE_NAME"
    echo "Installing $BUNDLE_NAME to $BUNDLE_DEST"
    run_for_dir "$APP_DIR" mkdir -p "$APP_DIR"
    run_for_dir "$APP_DIR" rm -rf "$BUNDLE_DEST"
    run_for_dir "$APP_DIR" cp -R "$STAGED_APP" "$BUNDLE_DEST"

    if [ "$WITH_BIN" -eq 1 ]; then
        run_for_dir "$BIN_DIR" mkdir -p "$BIN_DIR"
        run_for_dir "$BIN_DIR" ln -sf "$BUNDLE_DEST/Contents/MacOS/$GUI_BIN" "$BIN_DIR/$GUI_BIN"
        echo "Linked CLI: $BIN_DIR/$GUI_BIN -> $BUNDLE_DEST/Contents/MacOS/$GUI_BIN"
        if [ "$WITH_QL" -eq 1 ]; then
            run_for_dir "$BIN_DIR" ln -sf "$BUNDLE_DEST/Contents/MacOS/$QL_BIN" "$BIN_DIR/$QL_BIN"
            echo "Linked CLI: $BIN_DIR/$QL_BIN -> $BUNDLE_DEST/Contents/MacOS/$QL_BIN"
        fi
    fi

    echo "Installed $APP_NAME $VERSION to $BUNDLE_DEST"
else
    SHARE_DIR="$PREFIX/share/maozi"
    APPS_DIR="$PREFIX/share/applications"
    ICONS_DIR="$PREFIX/share/icons/hicolor/32x32/apps"

    run_for_dir "$BIN_DIR" mkdir -p "$BIN_DIR"
    run_for_dir "$BIN_DIR" install -m 755 "$GUI_SRC" "$BIN_DIR/$GUI_BIN"
    if [ "$WITH_QL" -eq 1 ]; then
        run_for_dir "$BIN_DIR" install -m 755 "$QL_SRC" "$BIN_DIR/$QL_BIN"
    fi

    if [ -d "$REPO_ROOT/third-party/yazi-plugins" ]; then
        run_for_dir "$SHARE_DIR" mkdir -p "$SHARE_DIR/third-party"
        run_for_dir "$SHARE_DIR" rm -rf "$SHARE_DIR/third-party/yazi-plugins"
        run_for_dir "$SHARE_DIR" cp -R "$REPO_ROOT/third-party/yazi-plugins" "$SHARE_DIR/third-party/"
    fi

    run_for_dir "$ICONS_DIR" mkdir -p "$ICONS_DIR"
    run_for_dir "$ICONS_DIR" install -m 644 "$REPO_ROOT/assets/icon.png" "$ICONS_DIR/maozi.png"

    STAGED_DESKTOP="$STAGING/maozi.desktop"
    render_template \
        "$REPO_ROOT/assets/linux/maozi.desktop.in" \
        "$STAGED_DESKTOP" \
        "EXEC_PATH" "$BIN_DIR/$GUI_BIN" \
        "ICON_NAME" "maozi"

    run_for_dir "$APPS_DIR" mkdir -p "$APPS_DIR"
    run_for_dir "$APPS_DIR" install -m 644 "$STAGED_DESKTOP" "$APPS_DIR/maozi.desktop"

    if command -v update-desktop-database >/dev/null 2>&1 && [ -w "$APPS_DIR" ]; then
        update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
    fi

    echo "Installed $APP_NAME $VERSION to $PREFIX"
fi

if [ "$WITH_BIN" -eq 1 ]; then
    case ":${PATH:-}:" in
        *":$BIN_DIR:"*) ;;
        *)
            echo "Note: $BIN_DIR is not in your PATH. Add it to launch '$GUI_BIN' from any shell."
            ;;
    esac
fi
