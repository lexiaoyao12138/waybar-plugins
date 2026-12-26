#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
SHARE_DIR="$HOME/.local/share/omarchy-waybar"
SYSTEMD_DIR="$HOME/.config/systemd/user"
WAYBAR_DIR="$HOME/.config/waybar"

echo "[1/5] Building omarchy-waybar (Rust + CPUI via nix develop)..."
cd "$ROOT_DIR"
NIX_REMOTE=daemon nix --extra-experimental-features "nix-command flakes" \
  develop "path:$ROOT_DIR" --command cargo build --release --bin omarchy-waybar

echo "[2/5] Installing binary and licenses..."
install -d "$BIN_DIR" "$SYSTEMD_DIR"
install -m 0755 "$ROOT_DIR/target/release/omarchy-waybar" "$BIN_DIR/omarchy-waybar.new"
mv "$BIN_DIR/omarchy-waybar.new" "$BIN_DIR/omarchy-waybar"
install -D -m 0644 "$ROOT_DIR/crates/waybar-backends/third_party/sxtwl/LICENSE" "$SHARE_DIR/licenses/sxtwl/LICENSE"
install -D -m 0644 "$ROOT_DIR/crates/waybar-backends/third_party/omarchy/LICENSE" "$SHARE_DIR/licenses/omarchy/LICENSE"

echo "[3/5] Installing systemd user service..."
install -m 0644 "$ROOT_DIR/systemd/omarchy-waybar.service" "$SYSTEMD_DIR/omarchy-waybar.service"
if command -v cachy-update >/dev/null; then
    "$ROOT_DIR/waybar/install-tray-icons.sh" "$SHARE_DIR"
    install -d "$SYSTEMD_DIR/omarchy-waybar-niri.service.d"
    printf '[Service]\nEnvironment="XDG_DATA_DIRS=%%h/.local/share/omarchy-waybar:%s"\n' \
        "${XDG_DATA_DIRS:-/usr/local/share:/usr/share}" \
        > "$SYSTEMD_DIR/omarchy-waybar-niri.service.d/50-tray-icons.conf"
fi
systemctl --user daemon-reload
systemctl --user enable --now omarchy-waybar.service
systemctl --user restart omarchy-waybar.service

echo "[4/5] Checking Waybar config (preserving existing user config)..."
if [[ -d "$WAYBAR_DIR" ]]; then
  if [[ ! -f "$WAYBAR_DIR/config.jsonc" ]]; then
    install -m 0644 "$ROOT_DIR/waybar/config.jsonc" "$WAYBAR_DIR/config.jsonc"
  fi
  if [[ ! -f "$WAYBAR_DIR/style.css" ]]; then
    install -m 0644 "$ROOT_DIR/waybar/style.css" "$WAYBAR_DIR/style.css"
  fi
fi

echo "[5/5] Restarting omarchy-waybar-niri.service..."
systemctl --user restart omarchy-waybar-niri.service

echo "Done."
