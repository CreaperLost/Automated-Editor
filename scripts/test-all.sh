#!/usr/bin/env bash
# Every headless check in one command. Run it before finishing any change.
#
#   bash scripts/test-all.sh                    # everything
#   bash scripts/test-all.sh --changed [base]   # only what the change touches (base: origin/main)
#   bash scripts/test-all.sh --quick            # while working: no exports, GPU set or front-end
#                                               # build; with --changed too, only what it touches
#   bash scripts/test-all.sh --changed [base] --list   # print the parts it would run, and stop
#
# Parts, side by side (each one's output is printed whole when it ends):
#   rust    cargo fmt --check, the Rust tests, the GPU compositor/export tests on a software
#           adapter, the smoke exports, and clippy with no warnings allowed
#   front   typecheck, tests, build, and the preview's screenshots when Playwright is there
#   docs    doc links, and that commits kept the roadmap up (always: seconds)
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
[[ -d "$HOME/.cargo/bin" ]] && export PATH="$HOME/.cargo/bin:$PATH"

quick=0; changed=0; list=0; base=origin/main
while (($#)); do
  case "$1" in
    --quick) quick=1 ;;
    --list) list=1 ;;
    --changed) changed=1; [[ -n "${2:-}" && "$2" != --* ]] && { base="$2"; shift; } ;;
    *) echo "unknown option $1 (see the top of scripts/test-all.sh)" >&2; exit 2 ;;
  esac
  shift
done

# --- What to run ------------------------------------------------------------------------------
parts=(rust front)
if ((changed)); then
  if from="$(git merge-base "$base" HEAD 2>/dev/null)"; then
    files="$(git diff --name-only "$from"; git ls-files --others --exclude-standard)"
    parts=()
    # What both stand on: the tools, this script and the cloud set-up.
    shared='^(scripts/(test-all|cloud-setup|check-env)\.sh|rust-toolchain\.toml|\.nvmrc|\.github/workflows/cloud-check\.yml)$'
    grep -qE "$shared|^src-tauri/|^test/|^front-end/public/graphic-cards/" <<<"$files" && parts+=(rust)
    grep -qE "$shared|^front-end/" <<<"$files" && parts+=(front)
  else
    echo "No common commit with $base: running everything" >&2
  fi
fi
if ((list)); then echo "${parts[*]:-}"; exit 0; fi
wants() { [[ " ${parts[*]:-} " == *" $1 "* ]]; }

export CARGO_TERM_COLOR="${CARGO_TERM_COLOR:-always}"
# AeroEdits' own code unoptimised (its dependencies stay optimised): it compiles in less than half
# the time and the tests take as long (23 Dec 2026: 90 s against 206, tests 240 s against 255).
export CARGO_PROFILE_DEV_OPT_LEVEL="${CARGO_PROFILE_DEV_OPT_LEVEL:-0}"
# On CI a missing FFmpeg must fail, not skip.
if [[ -n "${CI:-}" ]]; then export AEROEDITS_REQUIRE_FFMPEG=1; fi

out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT

# --- Steps ------------------------------------------------------------------------------------
# Each part runs in its own shell and writes its results to $out/<lane>.results.
step() {  # step <lane> <name> <command...>
  local lane="$1" name="$2"; shift 2
  local log="$out/$lane.log" start=$SECONDS verdict=PASS
  "$@" >"$log" 2>&1 || verdict=FAIL
  local took=$((SECONDS - start))
  # One write, so parts that end together don't mix their lines.
  { printf '\n\033[1m==> %s: %s (%ss)\033[0m\n' "$name" "$verdict" "$took"; cat "$log"; } >"$log.shown"
  cat "$log.shown"
  echo "$verdict  $name (${took}s)" >>"$out/$lane.results"
  if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
    grep -hE '^(smoke:|SKIPPED)' "$log" | sed 's/^/::notice title=smoke test::/' || true
    # On GitHub Actions, the failure's last lines as an annotation: annotations are readable
    # without signing in, unlike job logs (handy from a phone or an unauthenticated session).
    if [[ $verdict == FAIL ]]; then
      local tail_text
      tail_text="$(grep -vE '^\s*$' "$log" | sed 's/\x1b\[[0-9;]*m//g' | tail -n 25 | sed ':a;N;$!ba;s/%/%25/g;s/\r//g;s/\n/%0A/g')"
      echo "::error title=test-all: $name failed::$tail_text"
    fi
  fi
  [[ $verdict == PASS ]]
}
skip() { echo "SKIP  $2: $3" >>"$out/$1.results"; }

have_vulkan() { ls /usr/share/vulkan/icd.d/*.json >/dev/null 2>&1; }

rust_part() {
  cd "$root/src-tauri" || return
  step rust "rustfmt" cargo fmt --check
  # `--lib`: every test is in the library. Plain `cargo test` compiles the whole crate a second
  # time for a binary and doc tests that hold none.
  step rust "build the Rust tests" cargo test --lib --no-run || return
  # Run directly: through cargo they would wait for clippy, which holds the build folder.
  local tests
  tests="$(cargo test --lib --no-run 2>&1 | sed -n 's/.*Executable.*(\(.*\)).*/\1/p' | tr '\\' / | tail -n 1)"
  [[ -x "$tests" ]] || { echo "FAIL  Rust tests: no test program found" >>"$out/rust.results"; return; }
  # Built: clippy (its own compile) runs beside the tests, which mostly wait on FFmpeg.
  if cargo clippy --version >/dev/null 2>&1; then
    step clippy "clippy (lib and recorder, no warnings)" cargo clippy --lib -p aeroedits -p aero-recorder -- -D warnings &
  else
    skip clippy "clippy" "not installed (rustup component add clippy)"
  fi
  step rust "Rust tests" "$tests" --skip smoke::
  # The recorder (REC-1) is its own crate: its lib and integration tests, and its lints.
  step rust "recorder tests" cargo test -p aero-recorder
  # The mistakes George reported, by name (test/past-mistakes.json): seconds.
  local python
  for python in python3 python; do
    if "$python" -c "" >/dev/null 2>&1; then
      step rust "past mistakes" "$python" "$root/scripts/past-mistakes.py" --tests "$tests"
      break
    fi
  done
  if ((quick)); then
    skip rust "GPU tests" "--quick"
    skip rust "smoke exports" "--quick"
  else
    if have_vulkan || [[ "$(uname -s)" != "Linux" ]]; then
      step rust "GPU tests (software adapter)" "$tests" gpu --include-ignored
    else
      skip rust "GPU tests" "no Vulkan driver (apt install mesa-vulkan-drivers)"
    fi
    step rust "smoke: silence cut, mouth noise, loudness, portrait captions -> export -> ffprobe" \
      "$tests" smoke:: --nocapture
  fi
  wait
}

front_part() {
  cd "$root/front-end" || return
  step front "front-end typecheck" npx tsc --noEmit
  step front "front-end tests" npm run --silent test:cleanup
  if ((quick)); then
    skip front "front-end build" "--quick"
    return
  fi
  step front "front-end build" npx vite build
  # The UI with a canned backend, screenshotted (front-end/preview-screenshots/); needs Playwright.
  if node -e "require('playwright')" >/dev/null 2>&1; then
    step front "front-end preview screenshots" \
      bash -c 'npm run --silent build:preview && npm run --silent screenshots'
  else
    skip front "front-end preview screenshots" "no Playwright (npm i --no-save playwright)"
  fi
}

docs_part() {
  # Windows has a `python3` that only opens the Store, so ask each to run.
  local python
  for python in python3 python; do
    if "$python" -c "" >/dev/null 2>&1; then
      step docs "doc links" "$python" scripts/check_doc_links.py --all
      step docs "roadmap kept up" "$python" scripts/roadmap_status.py --check --base "$base"
      return
    fi
  done
  skip docs "doc links and roadmap" "no Python"
}

(docs_part) &
if wants front; then (front_part) & else skip front "front-end" "not touched"; fi
if wants rust; then (rust_part) & else skip rust "Rust" "not touched"; fi
wait

# --- Summary ----------------------------------------------------------------------------------
results="$(cat "$out"/{rust,clippy,front,docs}.results 2>/dev/null)"
printf '\n\033[1mSummary (%ss)\033[0m\n' "$SECONDS"
sed 's/^/  /' <<<"$results"
if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
  echo "::notice title=test-all summary::$(sed ':a;N;$!ba;s/\n/%0A/g' <<<"$results")"
fi
! grep -q '^FAIL' <<<"$results"
