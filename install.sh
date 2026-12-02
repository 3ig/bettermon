#!/usr/bin/env bash
# Build and install Bettermon for the current user (no root needed).
#
#   ./install.sh             build + install into ~/.local
#   ./install.sh --uninstall remove it again
#
# For a system-wide or packaged install use the justfile:
#   just build-release && sudo just install
set -euo pipefail
cd "$(dirname "$0")"

APP_ID=io.github._3ig.Bettermon
BIN=cosmic-ext-applet-bettermon
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
BIN_DIR="$HOME/.local/bin"

if [[ "${1:-}" == "--uninstall" ]]; then
  pkill -f "$BIN_DIR/$BIN" 2>/dev/null || true
  rm -f "$BIN_DIR/$BIN" "$DATA/applications/$APP_ID.desktop" "$DATA/icons/hicolor/scalable/apps/$APP_ID.svg"
  echo "Uninstalled. Remove Bettermon from your panel in Settings → Desktop → Panel → Applets."
  exit 0
fi

cargo build --release
install -Dm755 "target/release/$BIN" "$BIN_DIR/$BIN"
# ~/.local/bin isn't always on the panel's PATH, so point Exec at the binary.
sed "s|^Exec=.*|Exec=$BIN_DIR/$BIN|" "res/$APP_ID.desktop" \
  | install -Dm644 /dev/stdin "$DATA/applications/$APP_ID.desktop"
install -Dm644 res/icon.svg "$DATA/icons/hicolor/scalable/apps/$APP_ID.svg"
# Restart a running instance so the panel picks up the new binary.
pkill -f "$BIN_DIR/$BIN" 2>/dev/null || true
echo "Installed. Add 'Bettermon' in Settings → Desktop → Panel → Applets (if not already added)."
