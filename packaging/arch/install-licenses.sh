#!/usr/bin/env bash
set -euo pipefail

destination=${1:?}
third_party="$(dirname -- "${BASH_SOURCE[0]}")/../../crates/waybar-backends/third_party"

for component in omarchy sxtwl; do
    install -Dm644 "$third_party/$component/LICENSE" "$destination/$component-LICENSE"
done
