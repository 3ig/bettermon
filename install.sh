#!/usr/bin/env bash
# Build and install Bettermon for the current user (no root needed).
set -euo pipefail
cd "$(dirname "$0")"
APP_ID=io.github.bettermon.CosmicAppletBettermon
cargo build --release
install -Dm755 target/release/cosmic-ext-applet-bettermon "$HOME/.local/bin/cosmic-ext-applet-bettermon"
sed "s|^Exec=.*|Exec=$HOME/.local/bin/cosmic-ext-applet-bettermon|" "res/$APP_ID.desktop" \
  | install -Dm644 /dev/stdin "$HOME/.local/share/applications/$APP_ID.desktop"
install -Dm644 res/icon.svg "$HOME/.local/share/icons/hicolor/scalable/apps/$APP_ID.svg"
# Restart a running instance so the panel picks up the new binary.
pkill -f "$HOME/.local/bin/cosmic-ext-applet-bettermon" 2>/dev/null || true
echo "Installed. Add 'Bettermon' in Settings → Desktop → Panel → Applets (if not already added)."
