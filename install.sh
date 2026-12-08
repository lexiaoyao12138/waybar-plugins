#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_DIR="$HOME/.local/bin"
SHARE_DIR="$HOME/.local/share/omarchy-waybar"
SYSTEMD_DIR="$HOME/.config/systemd/user"
WAYBAR_DIR="$HOME/.config/waybar"

echo "[1/5] Building omarchy-waybar..."
cd "$ROOT_DIR"
qmake6 omarchy-waybar.pro
make -j"$(nproc)"

echo "[2/5] Installing binary and QML/i18n assets..."
install -d "$BIN_DIR" "$SHARE_DIR/i18n/en" "$SHARE_DIR/i18n/zh-CN" "$SYSTEMD_DIR"
install -m 0755 "$ROOT_DIR/build/omarchy-waybar" "$BIN_DIR/omarchy-waybar.new"
mv "$BIN_DIR/omarchy-waybar.new" "$BIN_DIR/omarchy-waybar"
install -D -m 0644 "$ROOT_DIR/plugins/clock/src/third_party/sxtwl/LICENSE" "$SHARE_DIR/licenses/sxtwl/LICENSE"

rm -rf "$SHARE_DIR/qml"
cp -r "$ROOT_DIR/qml" "$SHARE_DIR/qml"
for plugin in clock audio network weather; do
  install -d "$SHARE_DIR/plugins/$plugin"
  rm -rf "$SHARE_DIR/plugins/$plugin/qml"
  cp -r "$ROOT_DIR/plugins/$plugin/qml" "$SHARE_DIR/plugins/$plugin/qml"
done
cp "$ROOT_DIR/omarchy-source/default/i18n/locales.json" "$SHARE_DIR/i18n/locales.json"
cp "$ROOT_DIR/omarchy-source/default/i18n/en/shell.json" "$SHARE_DIR/i18n/en/shell.json"
cp "$ROOT_DIR/omarchy-source/default/i18n/zh-CN/shell.json" "$SHARE_DIR/i18n/zh-CN/shell.json"

echo "[3/5] Installing systemd user service..."
install -m 0644 "$ROOT_DIR/systemd/omarchy-waybar.service" "$SYSTEMD_DIR/omarchy-waybar.service"
systemctl --user daemon-reload
systemctl --user enable --now omarchy-waybar.service
systemctl --user restart omarchy-waybar.service

echo "[4/5] Updating Waybar config and style (with backups)..."
if [[ -d "$WAYBAR_DIR" ]]; then
  if [[ -f "$WAYBAR_DIR/config.jsonc" && ! -f "$WAYBAR_DIR/config.jsonc.bak" ]]; then
    cp "$WAYBAR_DIR/config.jsonc" "$WAYBAR_DIR/config.jsonc.bak"
  fi
  if [[ -f "$WAYBAR_DIR/style.css" && ! -f "$WAYBAR_DIR/style.css.bak" ]]; then
    cp "$WAYBAR_DIR/style.css" "$WAYBAR_DIR/style.css.bak"
  fi
  install -m 0644 "$ROOT_DIR/waybar/config.jsonc" "$WAYBAR_DIR/config.jsonc"
  install -m 0644 "$ROOT_DIR/waybar/style.css" "$WAYBAR_DIR/style.css"
fi

echo "[5/5] Restarting omarchy-waybar-niri.service..."
systemctl --user restart omarchy-waybar-niri.service

echo "Done."
