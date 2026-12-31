"""Checks that the Rust code keeps to what the ontology says, as far as its text can show. What the compiled code can show is
checked by the test in crates/sim/src/contract.rs, and what types can show by clippy.toml."""

from __future__ import annotations

import functools
import re
from dataclasses import dataclass
from pathlib import Path

from .model import Ontology, enforces, snake
from .rust import (
    CLIENT_DEFS,
    COMPONENTS,
    CONTRACTS,
    DEFS,
    SCHEDULE,
    TOOL_DEFS,
    definitions,
    is_built,
    o_term,
    parts_of,
    plural,
    said_in_game,
)

GENERATED = {DEFS, CLIENT_DEFS, TOOL_DEFS, COMPONENTS, SCHEDULE, CONTRACTS, "crates/client/src/developer/knobs.rs"}
# Files whose numbers have all been looked at. A number that stays in one of them says why.
CONVERTED = (
    "crates/sim/src/",
    "crates/flight/src/helm.rs",
    "crates/client/src/eye.rs",
    "crates/client/src/hints.rs",
    "crates/client/src/marks.rs",
)
# These say nothing on their own: nothing, all, half and twice.
PLAIN = {0.0, 0.5, 1.0, 2.0}
# What sim must never know, or it would no longer run without a window.
NEVER_IN_SIM = ("render", "client", "wgpu", "winit", "cpal")


@functools.lru_cache(maxsize=4096)
def tokens(text: str) -> tuple[str, str]:
    """The text without its comments and strings, and without its code. Both keep every line where it was."""
    code, comments = [], []
    pattern = re.compile(
        r"//[^\n]*|/\*.*?\*/|b?r(#*)\".*?\"\1|b?\"(?:\\.|[^\"\\])*\"|b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.)|[^'\\])'", re.DOTALL
    )
    end = 0
    for found in pattern.finditer(text):
        between, one = text[end : found.start()], found[0]
        blank = re.sub(r"[^\n]", " ", one)
        is_comment = one.startswith(("//", "/*"))
        code += [between, blank if is_comment or not one.endswith('"') else '"' + blank[1:-1] + '"']
        comments += [re.sub(r"[^\n]", " ", between), one if is_comment else blank]
        end = found.end()
    code.append(text[end:])
    comments.append(re.sub(r"[^\n]", " ", text[end:]))
    return "".join(code), "".join(comments)


@dataclass(frozen=True)
class Source:
    path: str
    text: str

    @property
    def code(self) -> str:
        return tokens(self.text)[0]

    @property
    def comments(self) -> str:
        return tokens(self.text)[1]

    @property
    def game(self) -> str:
        """The code without its tests, which stand at the end of a file."""
        return self.code.split("#[cfg(test)]\nmod ", 1)[0]


def sources(root: Path, *folders: str) -> list[Source]:
    paths = [path for folder in folders or ("crates",) for path in sorted((root / folder).rglob("*.rs"))]
    return [Source(path.relative_to(root).as_posix(), path.read_text(encoding="utf-8")) for path in paths]


def functions(code: str) -> list[tuple[int, int]]:
    """From where to where each function goes, by its lines. The code has no strings and comments any more."""
    found = []
    for start in re.finditer(r"^[ \t]*(?:pub(?:\([^)]*\))? )?(?:const )?fn \w+", code, re.MULTILINE):
        opens = code.find("{", start.end())
        if opens < 0:
            continue
        depth, at = 1, opens + 1
        while depth and at < len(code):
            depth += {"{": 1, "}": -1}.get(code[at], 0)
            at += 1
        found.append((code.count("\n", 0, start.start()), code.count("\n", 0, at)))
    return found


@enforces("Ontology 3")
def check_loose_numbers(o: Ontology) -> list[str]:
    """A number in converted code says why it isn't in the data: `// fixed: why` on its line, above it, or above its function."""
    problems = []
    for source in sources(o.root, "crates"):
        if source.path in GENERATED or not source.path.startswith(CONVERTED) or source.path.endswith("tests.rs"):
            continue
        said = source.comments.splitlines()
        lines = source.game.splitlines()
        fixed = {i for i, line in enumerate(said) if re.search(r"// fixed: \S", line)}
        # A comment above something counts for the statement below it, up to a line that ends one.
        covered = set(fixed)
        for i in fixed:
            if lines[i].strip() if i < len(lines) else True:
                continue
            depth = 0
            for j in range(i + 1, len(lines)):
                covered.add(j)
                depth += sum({"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(c, 0) for c in lines[j])
                if lines[j].strip() and depth <= 0 and re.search(r"[;},]\s*$", lines[j]):
                    break
        for first, last in functions(source.game):
            above = first - 1
            while above >= 0 and not lines[above].strip() and said[above].strip():
                if above in fixed:
                    covered |= set(range(first, last + 1))
                above -= 1
        for i, line in enumerate(lines):
            loose = [x for x in re.findall(r"(?<![\w.])\d[\d_]*\.\d+(?:e-?\d+)?", line) if float(x.replace("_", "")) not in PLAIN]
            if loose and i not in covered:
                problems.append(
                    f"{source.path}:{i + 1} has the number {loose[0]}: put it in ontology/data, or say why not with `// fixed: why`"
                )
    return problems


@enforces("Systems 1")
def check_system_files(o: Ontology) -> list[str]:
    """Each system has a file of its own with a function `run`, each such file is a system, and none of them names another."""
    problems = []
    folder = "crates/sim/src/systems/"
    declared = {system["sourceFile"]: system.name for system in o.systems()}
    files = {source.path: source for source in sources(o.root, folder) if not source.path.endswith("/mod.rs")}
    for path, name in declared.items():
        if path not in files:
            problems.append(f"{o.at(name)} is in {path}, but there is no such file")
        elif not re.search(r"^pub\(crate\) fn run\b", files[path].code, re.MULTILINE):
            problems.append(f"{path} is the system {name}, so it needs a `pub(crate) fn run`")
    names = {Path(path).stem for path in declared}
    for path, source in files.items():
        if path not in declared:
            problems.append(f"{path} is in the folder of the systems, but no system has it as its sourceFile")
        others = "|".join(sorted(names - {Path(path).stem}))
        if others and (found := re.search(rf"\b(?:systems::|super::)(?:\{{[^}}]*\b)?({others})\b", source.code)):
            problems.append(
                f"{path} names the system {found[1]}. Systems never call each other: what both need goes into a module beside them"
            )
    return problems


@enforces("Systems 4")
def check_sim_stands_alone(o: Ontology) -> list[str]:
    """The simulation runs without a window, so no crate that it needs may draw, play sounds or know the client."""
    problems, left, seen = [], ["sim"], set()
    while left:
        crate = left.pop()
        if crate in seen:
            continue
        seen.add(crate)
        text = (o.root / "crates" / crate.removeprefix("dragon_") / "Cargo.toml").read_text(encoding="utf-8")
        needs = re.search(r"^\[dependencies\]\n(.*?)(?=^\[|\Z)", text, re.MULTILINE | re.DOTALL)
        names = re.findall(r"^([\w-]+)[ .]", needs[1] if needs else "", re.MULTILINE)
        problems += [f"crates/{crate} needs {name}, and sim needs crates/{crate}" for name in names if name in NEVER_IN_SIM]
        left += [name for name in names if (o.root / "crates" / name.removeprefix("dragon_") / "Cargo.toml").is_file()]
    return problems


@functools.lru_cache(maxsize=2)
def _read_names(root: Path) -> frozenset[str]:
    code = " ".join(source.code for source in sources(root) if source.path not in GENERATED)
    return frozenset(re.findall(r"[A-Za-z_]\w*", code))


def names_in_code(o: Ontology) -> frozenset[str]:
    """Every name in the code that isn't generated."""
    return _read_names(o.root)


@enforces("Ontology 5")
def check_nothing_is_unused(o: Ontology) -> list[str]:
    """The game's code names every definition and every field that it gets, and what only the build gets is referred to."""
    problems, known = [], names_in_code(o)
    referred = {
        name
        for entry in o.entries.values()
        for part in entry.walk()
        for f in part.cls.fields.values()
        if f.kind == "reference"
        for name in as_tuple(part[f.name])
    }
    for client, tools in ((False, False), (True, False), (False, True)):
        classes = definitions(o, client, tools)
        for cls in classes:
            kept = all(entry["keptFor"] for entry in o.all(cls.name))
            name = snake(cls.name) if cls.single else plural(o, cls)
            if kept:
                continue
            if cls.name not in known and name not in known:
                problems.append(f"nothing in the code reads {cls.name}: use it, delete it, or say in keptFor what will")
        for cls in [*classes, *parts_of(o, classes)]:
            if cls.root == "Definition" and all(entry["keptFor"] for entry in o.all(cls.name)):
                continue
            for f in cls.fields.values():
                if said_in_game(f) and f.rust_name not in known:
                    problems.append(f"nothing in the code reads {cls.name}.{f.name}")
    for cls in o.of_root("Definition"):
        if is_built(o, cls) and not o._said(cls.uri, o_term("readBy")):
            for entry in o.all(cls.name):
                if entry.name not in referred and not entry["keptFor"]:
                    problems.append(f"{o.at(entry.name)} is for the build, but nothing refers to it")
    return problems


def as_tuple(value: object) -> tuple:
    return value if isinstance(value, tuple) else (value,) if value else ()


CHECKS = [("Code", [check_loose_numbers, check_system_files, check_sim_stands_alone, check_nothing_is_unused])]
