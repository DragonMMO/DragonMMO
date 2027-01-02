"""The command line.

build    checks everything, tries generated Rust in a copy of the repository, and only then writes what is generated
check    checks everything, and that the generated files are up to date
apply    takes over the numbers that the tune panel of the game exported, then builds
release  builds the game without what developers need, and refuses to let it out if something is left
new      begins a new system: its entry, its file in Rust and its name in mod.rs
watch    checks each time that a file of the ontology is saved, and gives new numbers to the running game
replay   plays the recorded scenarios with an older version of the code and with this one, and compares them
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

from . import code, game, knobs, pages, release, replay, rust, scaffold, sides, structure, watch
from .model import Ontology, OntologyError, load

ROOT = Path(__file__).resolve().parents[2]
STAGES = [*structure.CHECKS, *game.CHECKS, *code.CHECKS, *sides.CHECKS]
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


def for_the_game(o: Ontology) -> dict[str, str]:
    """The generated Rust and the data files."""
    return {**rust.generate(o), knobs.KNOBS: knobs.knobs(o)}


def for_people(o: Ontology) -> dict[str, str]:
    """The pages, and what the next build has to know about this one."""
    # Without the layout, nobody would notice that a save holds something else. So it is as needed as the others.
    layout = {structure.LAYOUT: f"{rust.save_version(o)}\n{rust.save_layout(o)}"} if o.one("SaveFormat") else {}
    numbers = {game.TILE_NUMBERS: game.tile_numbers(o)}
    return {**pages.generate(o), **layout, **numbers}


def generate(o: Ontology) -> dict[str, str]:
    """Every generated file, by its path from the root."""
    return {**for_the_game(o), **for_people(o)}


def stale(files: dict[str, str]) -> list[str]:
    def same(path: str) -> bool:
        return (ROOT / path).is_file() and (ROOT / path).read_text(encoding="utf-8") == files[path]

    return [path for path in files if not same(path)]


def target() -> Path:
    """Where Cargo builds, see .cargo/config.toml. A relative path counts from the root, because Cargo runs there."""
    local = ROOT / ".cargo/local.toml"
    own = tomllib.loads(local.read_text(encoding="utf-8")) if local.is_file() else {}
    return (ROOT / (os.environ.get("CARGO_TARGET_DIR") or own.get("build", {}).get("target-dir") or "target")).resolve()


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
    env = {**os.environ, "CARGO_TARGET_DIR": str(target() / "ontology-try-build"), "CARGO_TERM_COLOR": "never"}
    for command, tests in (
        # Everything that has generated code in it compiles, the data files fit, and systems keep to their contracts.
        (["check", "-p", "client", "-p", "sim", "--all-targets"], False),
        (["test", "-p", "defs", "--lib"], True),
        (["test", "-p", "sim", "--lib", "contract::"], True),
    ):
        command = ["cargo", command[0], "--release", *command[1:]]
        done = subprocess.run(command, cwd=copy, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
        ran = "test result: ok" in done.stdout and "running 0 tests" not in done.stdout
        if done.returncode or (tests and not ran):
            break
    else:
        return None
    lines = (done.stderr + "\n" + done.stdout).splitlines()
    told = [
        line
        for line in lines
        if line.strip() and not line.lstrip().startswith(("Compiling", "Checking", "Finished", "Running", "Downloaded"))
    ]
    return "\n".join(told[:80])


def write(path: Path, content: str) -> None:
    """All of it or nothing: a file is complete before it takes the place of the old one."""
    path.parent.mkdir(parents=True, exist_ok=True)
    new = path.with_name(path.name + ".new")
    new.write_text(content, encoding="utf-8", newline="\n")
    new.replace(path)


def build(check_only: bool, begins: bool = False) -> int:
    """`begins` is for a new system: what no code reads yet is then only told, or its types could never be there before its code."""
    try:
        o = load(ROOT)
        problems = find_problems(o)
        left = [problem for problem in problems if begins and problem.startswith(f"Code: {code.UNREAD}")]
        problems = [problem for problem in problems if problem not in left]
        files = generate(o) if not problems else {}
    except OntologyError as error:
        print(f"[FAIL] {error}", file=sys.stderr)
        return 1
    if problems:
        print(f"[FAIL] {len(problems)} problem(s), so nothing was written:", file=sys.stderr)
        print("\n".join(f"  - {problem}" for problem in problems), file=sys.stderr)
        return 1
    print(f"[PASS] {len(o.entries)} definitions and systems, {len(o.rules)} rules")
    for problem in left:
        print(f"[TODO] {problem.removeprefix('Code: ')}")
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
    return 0


def apply(changes: Path) -> int:
    """Takes over what the tune panel exported, if all of it holds together."""
    try:
        files = knobs.tuned(load(ROOT), changes)
    except OntologyError as error:
        print(f"[FAIL] nothing was changed: {error}", file=sys.stderr)
        return 1
    before = {path: path.read_text(encoding="utf-8") for path in files}
    done = False
    try:
        for path, content in files.items():
            write(path, content)
        done = build(check_only=False) == 0
    finally:
        # Also after Ctrl+C, or when something else went wrong.
        if not done:
            mixed = False
            for path, content in before.items():
                # Somebody may have saved that file meanwhile, and then theirs stays.
                if path.read_text(encoding="utf-8") == files[path]:
                    write(path, content)
                    continue
                mixed = True
                name = path.relative_to(ROOT).as_posix()
                print(
                    f"       {name} was changed meanwhile, so it stays as it is now. Look at it: it may have both changes", file=sys.stderr
                )
            if not mixed:
                print("       so nothing was changed in ontology/data", file=sys.stderr)
    if not done:
        return 1
    for path in files:
        print(f"  changed {path.relative_to(ROOT).as_posix()}")
    return 0


def ship() -> int:
    """Checks whether a build of this state may go out to others."""
    if build(check_only=True):
        return 1
    problems = release.state_problems(ROOT)
    print("       building the game without the feature `developer`")
    program, wrong = release.build_for_others(ROOT, target() / "release-check")
    problems += [f"it doesn't build without the feature `developer`:\n{wrong}"] if wrong else release.program_problems(program)
    if problems:
        print("[FAIL] not ready to go out:\n" + "\n".join(f"  - {problem}" for problem in problems), file=sys.stderr)
        return 1
    print(f"[PASS] ready to go out: {program}")
    print("       It also needs assets/, LICENSE, and the licences of the libraries: see CREDITS.md")
    return 0


def replays(version: str) -> int:
    same, said = replay.compare(ROOT, target(), version)
    print(f"[{'PASS' if same else 'FAIL'}] compared with {version}: {said}")
    return 0 if same else 1


def begin(wanted: scaffold.Wanted) -> int:
    """Writes what a new system begins with, and then says what is still missing."""
    try:
        files = scaffold.system(load(ROOT), wanted)
    except OntologyError as error:
        print(f"[FAIL] nothing was written: {error}", file=sys.stderr)
        return 1
    for path, content in files.items():
        write(path, content)
        print(f"  wrote {path.relative_to(ROOT).as_posix()}")
    if build(check_only=False, begins=True):
        print("       The new files stay. Go on from here, and build again.", file=sys.stderr)
        return 1
    print(f"\nNow write what it does in {scaffold.FOLDER}/{wanted.name}.rs. Then build, which wants every number to be read.")
    return 0


def arguments(words: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(prog="dragon-ontology", description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("build", help="check everything, then write what is generated")
    commands.add_parser("check", help="check everything, and that what is generated is up to date")
    taken = commands.add_parser("apply", help="take over the numbers that the tune panel of the game exported, then build")
    taken.add_argument("changes", type=Path, help="the file that the panel wrote")
    commands.add_parser("release", help="check that a build has nothing in it for developers, and that all of it is pushed")
    older = commands.add_parser("replay", help="play all recorded scenarios with an older version and with this one, and compare")
    older.add_argument("version", nargs="?", default="main", help="a commit, a branch or a tag. Without one it is `main`")
    commands.add_parser("watch", help="check whenever a file is saved, and give new numbers to the running game")
    kinds = commands.add_parser("new", help="begin something new").add_subparsers(dest="kind", required=True)
    fresh = kinds.add_parser("system", help="a new step of a tick, with its entry and its file in Rust")
    fresh.add_argument("name", help="what it does, in small letters, such as digest or pass_time")
    fresh.add_argument("--summary", required=True, help="one sentence that says what it does")
    fresh.add_argument("--after", help="the system that runs before it. Without this it is the last one")
    for how, what in (
        ("reads", "components and world state that it only looks at"),
        ("writes", "components and world state that it changes"),
        ("uses", "definitions whose numbers it needs"),
        ("spawns", "entities that it brings in"),
        ("removes", "entities that it takes away"),
    ):
        fresh.add_argument(f"--{how}", nargs="+", default=[], metavar="NAME", help=what)
    return parser.parse_args(words)


def wanted(args: argparse.Namespace) -> scaffold.Wanted:
    touched = {how: getattr(args, how) for how in ("reads", "writes", "uses", "spawns", "removes")}
    return scaffold.Wanted(args.name, args.summary, args.after, **touched)


def main() -> int:
    args = arguments()
    if args.command == "watch":
        return watch.Watch(ROOT, find_problems, for_the_game, for_people, write).run()
    if args.command == "new":
        return begin(wanted(args))
    if args.command == "release":
        return ship()
    if args.command == "replay":
        return replays(args.version)
    if args.command == "apply":
        return apply(args.changes)
    return build(check_only=args.command == "check")


if __name__ == "__main__":
    sys.exit(main())
