"""Gives new numbers to the running game as soon as a file of the ontology is saved.

The game looks at its data files by itself, in builds with the feature `developer`. So all that this does is check, and
write them if everything holds together. The numbers come first and the pages after that, because only a person reads those.
"""

from __future__ import annotations

import sys
import time
from collections.abc import Callable
from pathlib import Path

from . import sides
from .model import Ontology, OntologyError, load
from .site import plain

# Seconds between two looks at the files.
LOOKS = 0.25
WATCHED = ("schema", "shapes", "data")
FILES = ("rules.ttl", "retired.txt")


def stamps(root: Path) -> dict[Path, tuple[int, int]]:
    """What tells whether a file was saved again."""
    folder, found = root / "ontology", {}
    paths = [path for name in WATCHED for path in (folder / name).rglob("*") if path.suffix in (".ttl", ".jsonld")]
    for path in [*paths, *(folder / name for name in FILES)]:
        try:
            said = path.stat()
        except OSError:
            # An editor may put a new file in the place of the old one, and be in the middle of that. Or somebody else has it open.
            continue
        found[path] = (said.st_mtime_ns, said.st_size)
    return found


def values(o: Ontology) -> dict[str, object]:
    return {f"{name}.{field}": plain(value) for name, entry in o.entries.items() for field, value in entry.values.items()}


def changed(before: Ontology | None, now: Ontology) -> list[str]:
    """What is different in the data, one line each."""
    if before is None:
        return []
    old, new = values(before), values(now)

    def shown(value: object) -> str:
        text = str(value)
        return text if len(text) < 60 else text[:57] + "..."

    changes = [f"{at}: {shown(old[at])} -> {shown(new[at])}" for at in new if at in old and old[at] != new[at]]
    return changes + [f"{at}: new, {shown(new[at])}" for at in new if at not in old] + [f"{at}: gone" for at in old if at not in new]


class Watch:
    """What the last good look found. `find`, `quick` and `slow` are those of the command line."""

    def __init__(
        self,
        root: Path,
        find: Callable[[Ontology], list[str]],
        quick: Callable[[Ontology], dict[str, str]],
        slow: Callable[[Ontology], dict[str, str]],
        write: Callable[[Path, str], None],
    ) -> None:
        self.root, self.find, self.quick, self.slow, self.write = root, find, quick, slow, write
        self.good: Ontology | None = None
        # Why the last look came to no end. It may be over a moment later, without anyone saving a file.
        self.blocked: str | None = None

    def different(self, files: dict[str, str]) -> list[str]:
        def same(path: Path, text: str) -> bool:
            return path.is_file() and path.read_text(encoding="utf-8") == text

        return [path for path, text in files.items() if not same(self.root / path, text)]

    def put(self, files: dict[str, str]) -> list[str]:
        """Writes what is different, and says what that was."""
        old = self.different(files)
        for path in old:
            self.write(self.root / path, files[path])
        return old

    def look(self, say: Callable[[str], None] = print) -> bool:
        """Checks everything once. Says whether the game may have what there is now."""
        try:
            good = self.check(say)
        except OSError as error:
            # Another program has a file open, such as an editor, a virus scanner, or the game that reads its numbers.
            wrong = f"{error.strerror or error}: {error.filename or 'some file'}"
            if wrong != self.blocked:
                say(f"[WAIT] {wrong}. This tries again until it works.")
            self.blocked = wrong
            return False
        except UnicodeDecodeError as error:
            say(f"[FAIL] a file isn't valid UTF-8. The game keeps the numbers that it has: {error}")
            good = False
        self.blocked = None
        return good

    def check(self, say: Callable[[str], None]) -> bool:
        started = time.monotonic()
        # The code may have changed too since the last time.
        sides.reads.cache_clear()
        try:
            o = load(self.root)
            problems = self.find(o)
        except OntologyError as error:
            problems = [str(error)]
        if problems:
            say(f"[FAIL] {len(problems)} problem(s). The game keeps the numbers that it has:")
            say("\n".join(f"  - {problem}" for problem in problems))
            return False
        files = self.quick(o)
        rust = [path for path in self.different(files) if path.endswith(".rs")]
        if rust:
            say(f"[WAIT] this changes Rust, so the game has to be built again: {', '.join(rust)}")
            say("       Run `uv run dragon-ontology build` and start the game again. Until then it keeps the numbers that it has.")
            return False
        numbers = self.put(files)
        for line in changed(self.good, o):
            say(f"  {line}")
        self.good = o
        took = f"{time.monotonic() - started:.1f} s"
        say(f"[PASS] {took}: {'the game can have the new numbers' if numbers else 'the game has all of it already'}")
        for path in self.put(self.slow(o)):
            say(f"  wrote {path}")
        return True

    def run(self) -> int:
        seen = stamps(self.root)
        print("Watching ontology/. Save a file there, and the running game gets the new numbers. Ctrl+C ends it.")
        try:
            self.look()
            while True:
                sys.stdout.flush()
                time.sleep(LOOKS)
                now = stamps(self.root)
                if now == seen:
                    if self.blocked:
                        self.look()
                    continue
                # Some editors save in several steps, and `apply` writes several files.
                while True:
                    time.sleep(LOOKS)
                    later = stamps(self.root)
                    if later == now:
                        break
                    now = later
                seen = now
                print()
                self.look()
        except KeyboardInterrupt:
            print("\nNobody watches any more.")
            return 0
