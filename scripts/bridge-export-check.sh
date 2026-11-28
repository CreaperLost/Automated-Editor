#!/usr/bin/env bash
# The agent's way in, end to end, with no window (VER-1): `aeroedits serve` listens on the
# private socket (macOS, Linux) or pipe (Windows), `aeroedits --mcp-stdio` relays an agent's
# calls to it, and a project made from the smoke recording exports an MP4 that ffprobe reads.
# CI runs it on macOS; it runs the same on Linux.
#
#   bash scripts/bridge-export-check.sh
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
# Short path: a unix socket path must fit in 104 bytes on macOS, and mktemp -d there
# gives a long /var/folders/... one.
work="$(mktemp -d /tmp/aeb.XXXXXX)"
cd "$repo/src-tauri"
cargo build --bin aeroedits
bin="${CARGO_TARGET_DIR:-$repo/src-tauri/target}/debug/aeroedits"
AEROEDITS_SMOKE_RECORDING="$work/recording" \
  cargo test --lib smoke_recording_for_scripts -- --ignored --nocapture | tee "$work/rec.log"
recording="$(sed -n 's/^RECORDING=//p' "$work/rec.log")"
# Its own settings, projects folder and socket: a HOME of its own.
export HOME="$work/home" AEROEDITS_MCP_DEV=bc NO_PROXY=localhost,127.0.0.1
mkdir -p "$HOME"
"$bin" serve > "$work/serve.log" 2>&1 &
serve=$!
trap 'kill $serve 2>/dev/null || true' EXIT
for _ in $(seq 120); do
  [ -n "$(find "$HOME" -name 'mcp*.sock' 2>/dev/null)" ] && break
  kill -0 $serve 2>/dev/null || { cat "$work/serve.log"; exit 1; }
  sleep 0.5
done
python3 "$repo/scripts/bridge-export-check.py" "$bin" "$recording" "$work" | tee "$work/bridge.log"
out="$(sed -n 's/^EXPORTED=//p' "$work/bridge.log")"
duration="$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$out")"
streams="$(ffprobe -v error -show_entries stream=codec_type -of csv=p=0 "$out" | sort | tr '\n' ' ')"
echo "bridge to export: $out, ${duration} s, streams: $streams"
case "$streams" in *audio*video*) ;; *) echo "expected audio and video"; exit 1 ;; esac
awk -v d="$duration" 'BEGIN { exit !(d > 1) }' || { echo "too short"; exit 1; }
# CI keeps the file and the logs ($BRIDGE_CHECK_OUT).
if [ -n "${BRIDGE_CHECK_OUT:-}" ]; then
  mkdir -p "$BRIDGE_CHECK_OUT"
  cp "$out" "$work/serve.log" "$work/bridge.log" "$BRIDGE_CHECK_OUT/"
fi
