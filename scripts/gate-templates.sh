#!/usr/bin/env bash
# Which graphic templates a change needs drawn (graphics-gate.yml):
#   bash scripts/gate-templates.sh <base commit>
# prints `all`, or the changed templates by name (`like,sticker`). A change outside the
# templates' own folders (their shared parts, the renderer, the gate) can move any of them.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
names=()
while IFS= read -r file; do
  case "$file" in
    src-tauri/graphics/templates/blank/*) echo all; exit ;;
    src-tauri/graphics/templates/*/*)
      name="${file#src-tauri/graphics/templates/}"
      names+=("${name%%/*}") ;;
    src-tauri/graphics/*|src-tauri/src/graphics/*|.github/workflows/graphics-gate.yml|scripts/gate-templates.sh)
      # The part of the app that only keeps, moves or lists graphics draws none.
      case "${file##*/}" in
        clear.rs|library.rs|restyle.rs|versions.rs) ;;
        *) echo all; exit ;;
      esac ;;
  esac
done < <(git diff --name-only "$1" HEAD)
printf '%s\n' "${names[@]:-}" | sort -u | paste -sd,
