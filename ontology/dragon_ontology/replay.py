"""Plays the recorded scenarios with an older version of the code and with this one, on this PC, and compares them.

Another PC may round differently, so recordings are never kept or compared across machines.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path

RECORD = ["-p", "sim", "--example", "record"]
RECORDER = "crates/sim/examples/record"


def run(command: list[str], where: Path, target: Path) -> subprocess.CompletedProcess[str]:
    env = {**os.environ, "CARGO_TARGET_DIR": str(target), "CARGO_TERM_COLOR": "never"}
    return subprocess.run(command, cwd=where, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")


def record(checkout: Path, target: Path, island: Path, to: Path) -> str | None:
    """Builds the recorder of a checkout and runs it with the data of that checkout. Gives what went wrong."""
    assets = target / "assets"
    shutil.rmtree(assets, ignore_errors=True)
    shutil.copytree(checkout / "assets/data", assets / "data")
    shutil.copytree(island, assets / "island")
    shutil.rmtree(to, ignore_errors=True)
    done = run(["cargo", "run", "--release", *RECORD, "--", str(assets), str(to)], checkout, target)
    return None if done.returncode == 0 else "\n".join(done.stderr.splitlines()[-20:])


def compare(root: Path, target: Path, version: str) -> tuple[bool, str]:
    """Whether this code does the same as another version of it, and what the comparison says."""
    island = root / "assets/island"
    if not island.is_dir():
        return False, "the island is missing. Get it with: cargo run --release -p tools -- fetch"
    if run(["git", "rev-parse", "--verify", f"{version}^{{commit}}"], root, target).returncode:
        return False, f"git doesn't know {version}"
    old = target / "replay" / "old"
    run(["git", "worktree", "remove", "--force", str(old)], root, target)
    # What is left of one that was cut off. It is a copy of what is in Git.
    shutil.rmtree(old, ignore_errors=True)
    made = run(["git", "worktree", "add", "--force", "--detach", str(old), version], root, target)
    if made.returncode:
        return False, made.stderr
    try:
        if not (old / RECORDER).is_dir():
            return False, f"{version} is older than the recorder in {RECORDER}, so it can't play the scenarios: name a later version"
        before, now = target / "replay/before", target / "replay/now"
        for checkout, builds, to in ((old, target / "replay-old", before), (root, target / "replay-new", now)):
            if wrong := record(checkout, builds, island, to):
                return False, wrong
        done = run(["cargo", "run", "--release", *RECORD, "--", "compare", str(before), str(now)], root, target / "replay-new")
        same = done.returncode == 0
        return same, done.stdout.strip() if same else "\n".join([done.stdout.strip(), done.stderr.strip()]).strip()
    finally:
        run(["git", "worktree", "remove", "--force", str(old)], root, target)
