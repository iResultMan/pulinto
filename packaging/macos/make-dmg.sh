#!/bin/bash
# Builds PuLinTo-<version>.dmg on a Mac, without an Apple Developer ID:
# a universal (x86_64 + arm64) PuLinTo.app signed ad-hoc, a shortcut to
# /Applications and the file "Как открыть PuLinTo.txt".
#
#   packaging/macos/make-dmg.sh [--out target/macos-dist] [--version 1.1.0]
#
# Needs: Xcode Command Line Tools (xcode-select --install) and rustup with the
# targets x86_64-apple-darwin and aarch64-apple-darwin. bash 3.2 is enough.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
HERE="$ROOT/packaging/macos"
OUT="$ROOT/target/macos-dist"
VERSION=""
TARGETS="x86_64-apple-darwin aarch64-apple-darwin"

while [ $# -gt 0 ]; do
    case "$1" in
        --out) OUT="$2"; shift 2 ;;
        --version) VERSION="$2"; shift 2 ;;
        *) echo "Unknown option: $1" >&2; exit 2 ;;
    esac
done

if [ -z "$VERSION" ]; then
    VERSION="$(awk '/^\[workspace.package\]/{f=1; next} /^\[/{f=0} f && /^version/{split($0, a, "\""); print a[2]; exit}' "$ROOT/Cargo.toml")"
fi
[ -n "$VERSION" ] || { echo "Cannot read the version from Cargo.toml" >&2; exit 1; }

# --- what is missing -------------------------------------------------------
MISSING=""
need() { MISSING="$MISSING
  - $1"; }

[ "$(uname -s)" = "Darwin" ] || { echo "make-dmg.sh runs on macOS only" >&2; exit 1; }
xcode-select -p >/dev/null 2>&1 || need "Xcode Command Line Tools: run  xcode-select --install"
for tool in cargo rustup lipo codesign hdiutil iconutil sips python3; do
    command -v "$tool" >/dev/null 2>&1 || need "$tool is not installed (rustup: https://rustup.rs; the others come with the Command Line Tools)"
done
if command -v rustup >/dev/null 2>&1; then
    INSTALLED="$(rustup target list --installed 2>/dev/null || true)"
    for target in $TARGETS; do
        echo "$INSTALLED" | grep -qx "$target" || need "Rust target $target: run  rustup target add $target"
    done
fi
if [ -n "$MISSING" ]; then
    echo "Cannot build the DMG, missing:$MISSING" >&2
    exit 1
fi

# --- build -----------------------------------------------------------------
# The linker records the minimum in each slice: 10.15 for Intel, 11.0 for
# Apple Silicon (those Macs shipped with 11). Info.plist says 10.15 for both.
cd "$ROOT"
# The About window shows when this build was made, so two DMGs of one
# version can be told apart.
export PULINTO_BUILD="$(date '+%Y-%m-%d %H:%M')"
for target in $TARGETS; do
    case "$target" in
        x86_64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=10.15 ;;
        aarch64-apple-darwin) export MACOSX_DEPLOYMENT_TARGET=11.0 ;;
    esac
    echo "== cargo build $target"
    cargo build --release --locked --target "$target" \
        -p pulintod -p pulinto-macos --bin pulintod --bin pulinto-typist
done

UNIVERSAL="$ROOT/target/macos-universal"
mkdir -p "$UNIVERSAL"
for bin in pulintod pulinto-typist; do
    lipo -create \
        "$ROOT/target/x86_64-apple-darwin/release/$bin" \
        "$ROOT/target/aarch64-apple-darwin/release/$bin" \
        -output "$UNIVERSAL/$bin"
done

# --- PuLinTo.app -----------------------------------------------------------
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/pulinto-dmg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
STAGE="$WORK/stage"
APP="$STAGE/PuLinTo.app"
RES="$APP/Contents/Resources"
mkdir -p "$APP/Contents/MacOS" "$RES/languages" "$RES/dict" "$RES/licenses"

# The executable is the one CFBundleExecutable names; the typist stays out of the app.
install -m 755 "$UNIVERSAL/pulintod" "$APP/Contents/MacOS/pulintod"
python3 -I "$HERE/info_plist.py" "$VERSION" > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Language data: Russian and English only (it.* is not published).
for lang in ru us; do cp -R "$ROOT/data/languages/$lang" "$RES/languages/$lang"; done
for f in ru.fst en.fst; do install -m 644 "$ROOT/data/dict/$f" "$RES/dict/$f"; done
for f in NOTICE LICENSE-MIT LICENSE-APACHE LICENSE-CC-BY-4.0; do install -m 644 "$ROOT/$f" "$RES/licenses/$f"; done

# Icon: an iconset from the 1024 px picture, then iconutil.
ICONSET="$WORK/AppIcon.iconset"
mkdir -p "$ICONSET"
for size in 16 32 128 256 512; do
    double=$((size * 2))
    sips -z "$size" "$size" "$HERE/AppIcon-1024.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
    sips -z "$double" "$double" "$HERE/AppIcon-1024.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$RES/AppIcon.icns"

# --- ad-hoc signature ------------------------------------------------------
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

ARCHS="$(lipo -info "$APP/Contents/MacOS/pulintod")"
echo "$ARCHS"
case "$ARCHS" in *x86_64*arm64*|*arm64*x86_64*) ;; *) echo "The binary is not universal" >&2; exit 1 ;; esac
SIGNATURE="$(codesign -dv "$APP" 2>&1)"
echo "$SIGNATURE" | grep -q 'Signature=adhoc' || { echo "The signature is not ad-hoc:" >&2; echo "$SIGNATURE" >&2; exit 1; }

# --- DMG -------------------------------------------------------------------
ln -s /Applications "$STAGE/Applications"
install -m 644 "$HERE/how-to-open.txt" "$STAGE/Как открыть PuLinTo.txt"
DMG="$OUT/PuLinTo-$VERSION.dmg"
rm -f "$DMG"
hdiutil create -volname "PuLinTo" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
hdiutil verify "$DMG" >/dev/null
(cd "$OUT" && shasum -a 256 "PuLinTo-$VERSION.dmg" > "PuLinTo-$VERSION.dmg.sha256")

echo "done: $DMG"
ls -la "$OUT"
