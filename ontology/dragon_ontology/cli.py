"""The command line.

build    checks everything, tries generated Rust in a copy of the repository, and only then writes what is generated
check    checks everything, and that the generated files are up to date
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

from . import code, game, pages, rust, structure
from .model import Ontology, OntologyError, load

ROOT = Path(__file__).resolve().parents[2]
STAGES = [*structure.CHECKS, *game.CHECKS, *code.CHECKS]
# Everything that the simulation is compiled from.
STAGED = ("crates", ".cargo", "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rustfmt.toml", "clippy.toml")


def find_problems(o: Ontology) -> list[str]:
    problems: list[str] = []
    for stage, checks in STAGES:
        problems += [f"{stage}: {problem}" for check in checks for problem in check(o)]
        # What comes later relies on this, and would only repeat it in worse words. The first two are told together.
        if problems and stage != "Input":
            break
    return problems


def generate(o: Ontology) -> dict[str, str]:
    """Every generated file, by its path from the root."""
    return {**rust.generate(o), **pages.generate(o)}


def stale(files: dict[str, str]) -> list[str]:
    def same(path: str) -> bool:
        return (ROOT / path).is_file() and (ROOT / path).read_text(encoding="utf-8") == files[path]

    return [path for path in files if not same(path)]


def target() -> Path:
    return Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))


def try_contracts(files: dict[str, str]) -> str | None:
    """Compiles a copy of the repository with the new files and compares each system with its contract. Gives what is wrong."""
    copy = target() / "ontology-try"
    for name in STAGED:
        source = ROOT / name
        if source.is_dir():
            shutil.rmtree(copy / name, ignore_errors=True)
            shutil.copytree(source, copy / name, ignore=shutil.ignore_patterns("target"))
        elif source.is_file():
            copy.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, copy / name)
    for path, content in files.items():
        write(copy / path, content)
    command = ["cargo", "test", "--release", "-p", "sim", "--lib", "contract::"]
    env = {**os.environ, "CARGO_TARGET_DIR": str(target() / "ontology-try-build"), "CARGO_TERM_COLOR": "never"}
    done = subprocess.run(command, cwd=copy, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode == 0 and "test result: ok" in done.stdout and "running 0 tests" not in done.stdout:
        return None
    lines = (done.stderr + "\n" + done.stdout).splitlines()
    told = [line for line in lines if line.strip() and not line.lstrip().startswith(("Compiling", "Finished", "Running", "Downloaded"))]
    return "\n".join(told[:80])


def write(path: Path, content: str) -> None:
    """All of it or nothing: a file is complete before it takes the place of the old one."""
    path.parent.mkdir(parents=True, exist_ok=True)
    new = path.with_name(path.name + ".new")
    new.write_text(content, encoding="utf-8", newline="\n")
    new.replace(path)


def build(check_only: bool) -> int:
    try:
        o = load(ROOT)
        problems = find_problems(o)
        files = generate(o) if not problems else {}
    except OntologyError as error:
        print(f"[FAIL] {error}", file=sys.stderr)
        return 1
    if problems:
        print(f"[FAIL] {len(problems)} problem(s), so nothing was written:", file=sys.stderr)
        print("\n".join(f"  - {problem}" for problem in problems), file=sys.stderr)
        return 1
    print(f"[PASS] {len(o.entries)} definitions and systems, {len(o.rules)} rules")
    old = stale(files)
    if check_only:
        if old:
            print(f"[FAIL] out of date, run `uv run dragon-ontology build`: {', '.join(old)}", file=sys.stderr)
        return 1 if old else 0
    if any(path.endswith(".rs") for path in old):
        print("       trying the new Rust in a copy, which takes a minute the first time")
        wrong = try_contracts(files)
        if wrong:
            print(f"[FAIL] the code doesn't do what the ontology says, so nothing was written:\n{wrong}", file=sys.stderr)
            return 1
        print("[PASS] each system reads and changes exactly what it says")
    for path in old:
        write(ROOT / path, files[path])
        print(f"  wrote {path}")
    if o.one("SaveFormat"):
        write(ROOT / structure.LAYOUT, f"{rust.save_version(o)}\n{rust.save_layout(o)}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(prog="dragon-ontology", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build", help="check everything, then write what is generated")
    commands.add_parser("check", help="check everything, and that what is generated is up to date")
    args = parser.parse_args()
    return build(check_only=args.command == "check")


if __name__ == "__main__":
    sys.exit(main())
