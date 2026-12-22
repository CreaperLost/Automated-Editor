#!/usr/bin/env bash
# Builds the Mac app and its .dmg (Apple Silicon) with everything the release has: the bundled
# FFmpeg, the models on ONNX Runtime (CPU) and the built-in review model (llama.cpp on Metal),
# which needs CMake. The app is signed ad hoc (tauri.macos.conf.json): no Apple account.
#
#   bash scripts/build-macos.sh [--no-local-llm]
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
features="tauri-app,parakeet,local-llm"
case "${1:-}" in
  "") ;;
  --no-local-llm) features="tauri-app,parakeet" ;;
  *) echo "Usage: build-macos.sh [--no-local-llm]" >&2; exit 1 ;;
esac
if [[ "$(uname -s)-$(uname -m)" != Darwin-arm64 ]]; then
  echo "The Mac app is built on an Apple Silicon Mac." >&2
  exit 1
fi
if [[ "$features" == *local-llm* ]] && ! command -v cmake >/dev/null; then
  echo "The local model needs CMake (brew install cmake), or pass --no-local-llm." >&2
  exit 1
fi
# The Tauri CLI: the one installed with cargo, else npm's prebuilt copy.
tauri=(npx --yes @tauri-apps/cli@2.12.4)
if cargo tauri --version >/dev/null 2>&1; then tauri=(cargo tauri); fi

cd -- "$repo_root"
npm --prefix front-end ci --include=dev
cd -- "$repo_root/src-tauri"
node scripts/fetch-ffmpeg.mjs
# Cargo strips release builds with Apple's `strip`, and macOS 27's writes some libraries that the
# system then refuses to load ("mis-aligned LINKEDIT string pool"), which stops the build.
export CARGO_PROFILE_RELEASE_STRIP=false
# With CI set the bundler does not ask Finder to arrange the .dmg's window, which needs someone to
# allow it and times out otherwise. The .dmg still holds the app beside a link to Applications.
export CI=true
"${tauri[@]}" build --ci --features "$features" --bundles app,dmg --config tauri.ffmpeg.conf.json
printf 'Installer output: %s/src-tauri/target/release/bundle/dmg\n' "$repo_root"
