#!/usr/bin/env python3
"""Work the roadmap in this folder doesn't know about, read from git, so it can't go stale.

    python scripts/roadmap_status.py            # what is on other branches or not committed
    python scripts/roadmap_status.py --check    # fails when app code was committed without a word
                                                # on the roadmap (scripts/test-all.sh runs it)

The first form runs by itself when a Claude Code session starts (.claude/settings.json).

--check looks at every commit since --base that changes the app. Each must do one of these:
  * change docs/ROADMAP.md in the same commit;
  * say why not in its message, on a line of its own:   Roadmap: a bug fix, no item
  * be named by a later commit that brings the roadmap up to date:   Roadmap-covers: 1a2b3c4 5d6e7f8
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
ROADMAP = "docs/ROADMAP.md"
APP = ("src-tauri/src/", "src-tauri/graphics/", "front-end/src/")
SHOWN = 6


def git(*args: str, timeout: int = 60) -> str | None:
    """What git answers, or None when it fails."""
    try:
        done = subprocess.run(
            ["git", *args], cwd=REPO, capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=timeout,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    return done.stdout if done.returncode == 0 else None


def lines(*args: str) -> list[str]:
    return (git(*args) or "").splitlines()


def patch_ids(*args: str) -> set[str]:
    """The ids of the changes a git command prints. Piped as bytes: decoding changes the ids."""
    try:
        diff = subprocess.run(["git", *args], cwd=REPO, capture_output=True, timeout=60).stdout
        out = subprocess.run(["git", "patch-id", "--stable"], cwd=REPO, input=diff, capture_output=True, timeout=60).stdout
    except (OSError, subprocess.TimeoutExpired):
        return set()
    return {line.split()[0].decode() for line in out.splitlines()}


def waiting(main: str) -> list[tuple[str, list[str]]]:
    """Branches with commits this folder lacks, without those a pull request already merged."""
    refs: dict[str, str] = {}
    for row in lines("for-each-ref", "--no-merged", "HEAD", "--format=%(objectname) %(refname)",
                     "refs/heads", "refs/remotes/origin"):
        tip, ref = row.split(" ", 1)
        if not ref.endswith("/HEAD"):
            refs.setdefault(tip, ref)
    with ThreadPoolExecutor(6) as pool:
        # "+ <sha> <subject>": a commit whose change is not in this folder.
        cherry = pool.map(lambda tip: [r[2:].split(" ", 1) for r in lines("cherry", "-v", "HEAD", tip) if r[0] == "+"], refs)
        new = {tip: rows for tip, rows in zip(list(refs), cherry) if rows}
        bases = {tip: (git("merge-base", main, tip) or "").strip() for tip in new}
        # A squash merge puts a whole branch in main as one commit with the same change. Compared one
        # at a time: git gives other ids when several commits come in one stream.
        known = {base for base in bases.values() if base}
        oldest = (git("merge-base", "--octopus", main, *known) or "").strip() if known else ""
        singles = lines("rev-list", "--first-parent", "--no-merges", f"{oldest}..{main}") if oldest else []
        squashed = set().union(*pool.map(lambda sha: patch_ids("diff", f"{sha}^", sha), singles))
        own = pool.map(lambda tip: patch_ids("diff", bases[tip], tip) if bases[tip] else set(), new)
        merged = [tip for tip, ids in zip(list(new), own) if ids & squashed]
    # What a merged branch holds is merged, also when another branch still points at it.
    done = set(lines("rev-list", *merged, "--not", main)) if merged else set()
    found = []
    for tip, rows in new.items():
        left = [f"{sha[:8]} {subject}" for sha, subject in rows if sha not in done]
        if left:
            found.append((refs[tip].removeprefix("refs/heads/").removeprefix("refs/remotes/"), left))
    return found


def unsaved() -> list[str]:
    """Other folders of this repository with changes not committed."""
    out = []
    for row in lines("worktree", "list", "--porcelain"):
        if row.startswith("worktree "):
            folder = Path(row[9:])
            if folder.exists():
                changed = len(lines("-C", str(folder), "status", "--porcelain"))
                if changed:
                    here = " (this folder)" if folder.resolve() == REPO else ""
                    out.append(f"{folder}{here}: {changed} files")
    return out


def unrecorded(base: str) -> list[str]:
    """Commits since `base` that change the app and say nothing about the roadmap."""
    log = git("log", "--reverse", "--no-renames", "--name-only", "--format=%x1e%H%x1f%P%x1f%B%x1f", f"{base}..HEAD")
    if log is None:
        sys.exit(f"Can't read the commits since {base}")
    late, covered = [], []
    for entry in log.split("\x1e")[1:]:
        sha, parents, message, names = entry.split("\x1f")
        for row in re.findall(r"^Roadmap-covers:(.*)$", message, re.MULTILINE):
            covered += re.findall(r"\b[0-9a-f]{7,40}\b", row)
        files = names.split("\n")
        if len(parents.split()) > 1 or not any(f.startswith(APP) for f in files):
            continue
        if ROADMAP in files or re.search(r"^Roadmap:[ \t]*\S", message, re.MULTILINE):
            continue
        late.append((sha, message.strip().splitlines()[0]))
    return [f"{sha[:8]} {subject}" for sha, subject in late if not any(sha.startswith(c) for c in covered)]


def show(rows: list[str]) -> None:
    for row in rows[:SHOWN]:
        print(f"    {row}")
    if len(rows) > SHOWN:
        print(f"    and {len(rows) - SHOWN} more")


def check(base: str) -> int:
    if (git("rev-parse", "--is-shallow-repository") or "").strip() == "true":
        print("This copy has only part of the history, so the commits can't be checked.")
        print("Get the rest first: git fetch --unshallow --filter=blob:none origin")
        return 1
    if git("rev-parse", "--verify", "--quiet", f"{base}^{{commit}}") is None:
        print(f"No {base} here to compare with: git fetch origin")
        return 1
    late = unrecorded(base)
    if not late:
        print(f"Every commit that changes the app since {base} is on the roadmap or says why not.")
        return 0
    print("These commits change the app, and the roadmap was not updated with them:")
    for row in late:
        print(f"    {row}")
    print(f"Bring {ROADMAP} up to date, and end that commit's message with:")
    print("    Roadmap-covers: " + " ".join(row.split()[0] for row in late))
    return 1


def status(main: str) -> int:
    git("fetch", "--quiet", "origin", timeout=8)  # offline: what is known here is used
    if git("rev-parse", "--verify", "--quiet", main) is None:
        print(f"Roadmap status: no {main} here to compare with.")
        return 0
    branches, folders, late = waiting(main), unsaved(), unrecorded(main)
    if not (branches or folders or late):
        print("Roadmap status: no work outside this branch.")
        return 0
    print(f"Roadmap status, from git. {ROADMAP} in this folder may not know this work. Read it before")
    print("saying what is done or next, and before starting an item.")
    for name, new in branches:
        pushed = name.startswith("origin/") or bool(lines("branch", "-r", "--contains", name))
        print(f"  {name}: {len(new)} commits not here{'' if pushed else ', only on this computer'}")
        show(new)
    if folders:
        print("  Not committed yet:")
        show(folders)
    if late:
        print("  On this branch, with no word on the roadmap:")
        show(late)
    return 0


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="fail when a commit left the roadmap behind")
    ap.add_argument("--base", default="origin/main", help="compare with this (default: origin/main)")
    args = ap.parse_args()
    return check(args.base) if args.check else status(args.base)


if __name__ == "__main__":
    raise SystemExit(main())
