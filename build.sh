#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

SKIP_TESTS=0
INSTALL=0
for arg in "$@"; do
  case "$arg" in
    --skip-tests) SKIP_TESTS=1 ;;
    --install) INSTALL=1 ;;
    *)
      echo "Usage: $0 [--skip-tests] [--install]" >&2
      exit 1
      ;;
  esac
done

if [ "$SKIP_TESTS" -eq 0 ]; then
  cargo test --locked --release
fi

cargo build --locked --release

TARGET_DIR="$(cargo metadata --no-deps --format-version 1 --locked | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"
BIN="$TARGET_DIR/release/plain-album"
mkdir -p dist
cp -f "$BIN" dist/plain-album
chmod +x dist/plain-album
ls -lh dist/plain-album

if [ "$INSTALL" -eq 1 ]; then
  mkdir -p "$HOME/.local/bin" \
           "$HOME/.local/share/icons/hicolor/256x256/apps" \
           "$HOME/.local/share/applications"
  install -m 755 dist/plain-album "$HOME/.local/bin/plain-album"
  install -m 644 ui/icon.png "$HOME/.local/share/icons/hicolor/256x256/apps/plain-album.png"
  cat > "$HOME/.local/share/applications/plain-album.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Plain Album
Comment=Browse, organize, and color-grade your photos
Exec=$HOME/.local/bin/plain-album
Icon=plain-album
Terminal=false
Categories=Graphics;Photography;
StartupWMClass=plain-album
EOF
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$HOME/.local/share/applications" || true
  fi
  echo "Installed to $HOME/.local/bin/plain-album"
fi
