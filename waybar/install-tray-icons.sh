#!/usr/bin/env bash
set -euo pipefail

icons="${1:?}/icons/hicolor/scalable/apps"
style="$(dirname -- "${BASH_SOURCE[0]}")/style.css"
active=$(awk '$1 == "@define-color" && $2 == "panel_active" { sub(/;$/, "", $3); print $3 }' "$style")
[[ "$active" =~ ^#[a-fA-F0-9]{6}$ ]]
install -d "$icons"

install_update_icon() {
    local name=$1 color=$2
    install -m 0644 /dev/stdin "$icons/$name.svg" <<EOF
<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 96 96">
  <text x="48" y="85.5" text-anchor="middle" font-family="JetBrainsMono Nerd Font Propo" font-size="103"
        fill="$color" stroke="$color" stroke-width="1.8">&#xf0bd;</text>
</svg>
EOF
}

for variant in blue dark light; do
    install_update_icon "cachy-update-$variant" '#f1f2f6'
    install_update_icon "cachy-update_updates-available-$variant" "$active"
    install_update_icon "cachy-update_updates-available-$variant-cb" "$active"
done
