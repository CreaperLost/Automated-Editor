#!/usr/bin/env bash
# Checks a built .dmg as a user gets it: sealed (a badly sealed app shows as "damaged" with no way
# to open it), the pinned FFmpeg inside, nothing the Mac may lack, and a real export from it.
# Used by package.yml and release.yml.
#
#   mac-dmg-check.sh <file.dmg>      EXPECT_MODELS=1: the local models must be in the build
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
dmg="$1"
work="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/dmg-check.XXXXXX")"
mount="$work/dmg"
hdiutil attach "$dmg" -nobrowse -readonly -mountpoint "$mount" >/dev/null
trap 'hdiutil detach "$mount" >/dev/null || true' EXIT
app="$(ls -d "$mount"/*.app)"

codesign --verify --deep --strict --verbose=2 "$app"
test -s "$app/Contents/Resources/licenses/FFMPEG-LICENSE.txt"
test -s "$app/Contents/Resources/licenses/FFMPEG-SOURCE.txt"
for tool in ffmpeg ffprobe; do
  # The bundler signs these again (ad hoc), so the pinned file is signed the same way to compare.
  cp "$repo/src-tauri/binaries/$tool-aarch64-apple-darwin" "$work/$tool"
  codesign --force -s - "$work/$tool" 2>/dev/null
  cmp "$app/Contents/MacOS/$tool" "$work/$tool"
done
for tool in aeroedits ffmpeg ffprobe; do
  program="$app/Contents/MacOS/$tool"
  # Only libraries that every Mac has, and no newer macOS than tauri.macos.conf.json asks for.
  if otool -L "$program" | tail -n +2 | grep -vE '^[[:space:]]+(/usr/lib/|/System/)'; then
    echo "$tool needs a library the Mac may not have"
    exit 1
  fi
  vtool -show-build "$program" | awk -v tool="$tool" '
    $1 == "minos" { split($2, v, "."); print tool " needs macOS " $2; seen = 1
                    if (v[1] > 13 || (v[1] == 13 && v[2] > 4)) bad = 1 }
    END { exit bad || !seen }' || { echo "$tool needs a newer macOS than 13.4"; exit 1; }
done
python3 "$here/mac-app-export-check.py" "$app" "$repo/test/fixtures/clip.mp4" "$work" |
  tee "$work/check.log"
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then tail -n 1 "$work/check.log" >> "$GITHUB_STEP_SUMMARY"; fi
