#!/usr/bin/env python3
"""The mistakes George reported in an edit, tested again (EVAL-4). Free: made-up media, no AI call.

    python3 scripts/past-mistakes.py                 # build the Rust tests and run the list
    python3 scripts/past-mistakes.py --tests <file>  # with a test program already built

The list is test/past-mistakes.json. A mistake with `open` is known and waits for that roadmap
item: it may fail, and says so when it no longer does. Every named test has to exist.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUST = ROOT / "src-tauri"


def test_program():
    if "--tests" in sys.argv:
        return str(Path(sys.argv[sys.argv.index("--tests") + 1]).resolve())
    build = subprocess.run(
        ["cargo", "test", "--lib", "--no-run", "--color", "never"],
        cwd=RUST, capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    found = re.findall(r"Executable.*\((.*)\)", build.stderr)
    if build.returncode or not found:
        sys.exit(build.stderr[-4000:] or "No test program was built")
    return str(RUST / found[-1])


def main():
    mistakes = json.loads((ROOT / "test/past-mistakes.json").read_text(encoding="utf-8"))
    names = [t for m in mistakes for t in m["tests"]]
    run = subprocess.run(
        [test_program(), "--exact", "--include-ignored", *names],
        cwd=RUST, capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    # A test that prints can push its verdict off its own line, so read the closing lists too.
    ran = dict(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. (ok|FAILED)", run.stdout, re.M))
    bad = 0
    for m in mistakes:
        missing = [t for t in m["tests"] if t not in ran]
        failed = [t for t in m["tests"] if ran.get(t) == "FAILED"]
        waits = m.get("open")
        if missing:
            verdict, bad = "NO TEST", bad + 1
        elif failed and waits:
            verdict = f"STILL OPEN, waits for {waits}"
        elif failed:
            verdict, bad = "BACK", bad + 1
        elif waits:
            verdict, bad = f"GONE: take `open` out of the list ({waits})", bad + 1
        else:
            verdict = "stays fixed"
        print(f"{m['was']}: {verdict}")
        for t in missing + failed:
            print(f"    {t}")
    if bad:
        print(run.stdout[-3000:], run.stderr[-1500:])
    sys.exit(1 if bad else 0)


main()
