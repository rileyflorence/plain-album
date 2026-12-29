#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"

install -Dm755 "$DIR/plain-album" "$PREFIX/bin/plain-album"
install -Dm644 "$DIR/plain-album.png" "$PREFIX/share/icons/hicolor/256x256/apps/plain-album.png"
install -Dm644 "$DIR/plain-album.desktop" "$PREFIX/share/applications/plain-album.desktop"

if [ "$PREFIX" != "$HOME/.local" ]; then
  sed -i "s|^Exec=.*|Exec=$PREFIX/bin/plain-album|" "$PREFIX/share/applications/plain-album.desktop"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$PREFIX/share/applications" || true
fi

echo "Installed Plain Album to $PREFIX/bin/plain-album"
