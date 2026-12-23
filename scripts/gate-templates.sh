#!/usr/bin/env bash
# Which graphic templates a pull request draws (graphics-gate.yml):
#   bash scripts/gate-templates.sh <base commit>
# prints them by name (`like,sticker`): the ones it changes, and five others picked at random when
# it changes what they share (their parts, the renderer, the gate). George, 23 Dec: "not all
# graphics need recreation, maybe do 5 graphics randomly". The pick follows from the commit, so a
# rerun draws the same ones. All of them: run the workflow by hand.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
templates=src-tauri/graphics/templates
names=()
shared=0
while IFS= read -r file; do
  case "$file" in
    "$templates"/blank/*) shared=1 ;;
    "$templates"/*/*)
      name="${file#"$templates"/}"; name="${name%%/*}"
      # Not one the change deletes.
      if [[ -d "$templates/$name" ]]; then names+=("$name"); fi ;;
    # These keep, move or list graphics and draw none.
    src-tauri/src/graphics/clear.rs|src-tauri/src/graphics/library.rs) ;;
    src-tauri/src/graphics/restyle.rs|src-tauri/src/graphics/versions.rs) ;;
    src-tauri/graphics/*|src-tauri/src/graphics/*) shared=1 ;;
    .github/workflows/graphics-gate.yml|scripts/gate-templates.sh) shared=1 ;;
  esac
done < <(git diff --name-only "$1" HEAD)
if ((shared)); then
  commit="$(git rev-parse HEAD)"
  while read -r _ name; do names+=("$name"); done < <(
    for dir in "$templates"/*/; do
      name="$(basename "$dir")"
      [[ "$name" == blank ]] || echo "$(printf '%s %s' "$commit" "$name" | cksum | cut -d' ' -f1) $name"
    done | sort -n | head -n 5
  )
fi
printf '%s\n' "${names[@]:-}" | sort -u | paste -sd, -
