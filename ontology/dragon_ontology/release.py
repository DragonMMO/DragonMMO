"""Refuses to let a build out that has something in it for developers, or that nobody could build again."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

# Words that only the files of the feature `developer` have, and the library that draws them. A build for others has none of them.
MARKS = (b"Messages travel through", b"dragon-ontology apply", b"Flies on trained reflexes", b"With more of it, ", b"egui")


def git(root: Path, *command: str) -> str:
    done = subprocess.run(["git", *command], cwd=root, capture_output=True, text=True, encoding="utf-8")
    return done.stdout.rstrip() if done.returncode == 0 else ""


def state_problems(root: Path) -> list[str]:
    """Whether what is built is what everyone can see."""
    problems = []
    if changed := git(root, "status", "--porcelain"):
        problems.append(f"there are changes that aren't committed: {', '.join(line[3:] for line in changed.splitlines()[:5])}")
    if (root / "tuned.json").exists():
        problems.append("tuned.json has numbers from the tune panel that are not in the data: apply it or delete it")
    if not git(root, "branch", "--remotes", "--contains", "HEAD"):
        problems.append("nobody else has this commit yet: push it first")
    return problems


def program_problems(program: Path) -> list[str]:
    """Whether the finished program has something that only developers need."""
    if not program.is_file():
        return [f"there is no {program}"]
    inside = program.read_bytes()
    return [f"{program.name} has the words of a tool for developers in it: {mark.decode()!r}" for mark in MARKS if mark in inside]


def build_for_others(root: Path, target: Path) -> tuple[Path, str | None]:
    """The program without the feature `developer`, and what went wrong."""
    command = ["cargo", "build", "--release", "-p", "client", "--no-default-features"]
    env = {**os.environ, "CARGO_TARGET_DIR": str(target), "CARGO_TERM_COLOR": "never"}
    done = subprocess.run(command, cwd=root, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    program = target / "release" / ("client.exe" if os.name == "nt" else "client")
    return program, None if done.returncode == 0 else "\n".join(done.stderr.splitlines()[-20:])
