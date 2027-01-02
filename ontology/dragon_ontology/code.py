"""Checks that the Rust code keeps to what the ontology says, as far as its text can show. What the compiled code can show is
checked by the test in crates/sim/src/contract.rs, and what types can show by clippy.toml."""

from __future__ import annotations

import functools
import re
import tomllib
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

from .model import Ontology, enforces, snake, text_of
from .rust import (
    CLIENT_DEFS,
    COMPONENTS,
    CONTRACTS,
    DEFS,
    DEVELOPER_SYSTEMS,
    FOR_DEVELOPERS,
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
    "crates/flight/src/crash.rs",
    "crates/flight/src/dodge.rs",
    "crates/flight/src/grapple.rs",
    "crates/flight/src/helm.rs",
    "crates/flight/src/hurl.rs",
    "crates/flight/src/rake.rs",
    "crates/flight/src/soar.rs",
    "crates/flight/src/strike.rs",
    "crates/client/src/abilities.rs",
    "crates/client/src/arrow.rs",
    "crates/client/src/duel.rs",
    "crates/client/src/eye.rs",
    "crates/client/src/health.rs",
    "crates/client/src/hints.rs",
    "crates/client/src/marks.rs",
    "crates/client/src/pools.rs",
    "crates/client/src/throw.rs",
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


FOR_TESTS = re.compile(r"^[ \t]*#\[cfg\(test\)\]", re.MULTILINE)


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
        """The code without its tests. Every line stays where it was."""
        code, left = self.code, []
        end = 0
        for found in FOR_TESTS.finditer(code):
            if found.start() < end:
                continue
            left.append(code[end : found.start()])
            end = ends(code, found.end())
            left.append("\n" * code.count("\n", found.start(), end))
        return "".join([*left, code[end:]])


def ends(code: str, at: int) -> int:
    """Where an item ends that comes next: at its semicolon or after its block, but not inside of brackets, as in [f32; 2]."""
    depth = 0
    while at < len(code):
        depth += {"(": 1, "[": 1, ")": -1, "]": -1}.get(code[at], 0)
        at += 1
        if depth == 0 and code[at - 1] in ";{":
            return at if code[at - 1] == ";" else closes(code, at)
    return at


def closes(code: str, at: int) -> int:
    """Where a block ends that has just begun."""
    depth = 1
    while depth and at < len(code):
        depth += {"{": 1, "}": -1}.get(code[at], 0)
        at += 1
    return at


def sources(root: Path, *folders: str) -> list[Source]:
    paths = [path for folder in folders or ("crates",) for path in sorted((root / folder).rglob("*.rs"))]
    return [Source(path.relative_to(root).as_posix(), text_of(path)) for path in paths]


def functions(code: str) -> list[tuple[int, int]]:
    """From where to where each function goes, by its lines. The code has no strings and comments any more."""
    found = []
    for start in re.finditer(r"^[ \t]*(?:pub(?:\([^)]*\))? )?(?:const )?fn \w+", code, re.MULTILINE):
        opens = code.find("{", start.end())
        if opens < 0:
            continue
        found.append((code.count("\n", 0, start.start()), code.count("\n", 0, closes(code, opens + 1))))
    return found


# 1.5, 1.5e-3, 1e-3, 35. and 5_f32, but not the 0 in pair.0, the ends of 0..5, or 1.max(2).
FRACTION = re.compile(
    r"(?<![\w.])(?:\d[\d_]*\.\d[\d_]*(?:[eE][+-]?\d+)?|\d[\d_]*[eE][+-]?\d+"
    r"|\d[\d_]*(?=_?f(?:32|64)\b)|\d[\d_]*\.(?![\w.]))"
)
# A line with nothing else on it than an attribute.
ATTRIBUTE = re.compile(r"\s*#\[.*\]\s*")
# What a comment above it doesn't cover as a whole. Above a function it does.
BLOCK = re.compile(r"\s*(?:unsafe |pub(?:\([^)]*\))? )*(?:impl|mod|trait)\b|.*\b(?:if|for|while|loop|match|else)\b.*\{\s*$")


@enforces("Ontology 3")
def check_loose_numbers(o: Ontology) -> list[str]:
    """A number with a fraction in converted code says why it isn't in the data: `// fixed: why` on or above its line or function."""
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
                if BLOCK.match(lines[j]):
                    break
                depth += sum({"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}.get(c, 0) for c in lines[j])
                if lines[j].strip() and depth <= 0 and re.search(r"[;},]\s*$", lines[j]):
                    break
        for first, last in functions(source.game):
            above = first - 1
            # Between a reason and its function there may be more comments, and attributes.
            while above >= 0 and (said[above].strip() if not lines[above].strip() else ATTRIBUTE.fullmatch(lines[above])):
                if above in fixed:
                    covered |= set(range(first, last + 1))
                above -= 1
        for i, line in enumerate(lines):
            loose = [x for x in FRACTION.findall(line) if float(x.replace("_", "")) not in PLAIN]
            if loose and i not in covered:
                problems.append(
                    f"{source.path}:{i + 1} has the number {loose[0]}: put it in ontology/data, or say why not with `// fixed: why`"
                )
    return problems


@enforces("Systems 1")
def check_system_files(o: Ontology) -> list[str]:
    """Each system has a file of its own with a function `run`, each such file is a system, and none of them names another.

    Those that are only for developers are in another folder, together with what they need.
    """
    problems = []
    folder = "crates/sim/src/systems/"
    declared = {system["sourceFile"]: system.name for system in o.systems()}
    files = {source.path: source for source in sources(o.root, folder) if not source.path.endswith("/mod.rs")}
    files |= {source.path: source for source in sources(o.root, DEVELOPER_SYSTEMS) if source.path in declared}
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
        if others and (found := re.search(rf"\b(?:systems::|developer::|super::)(?:\{{[^}}]*\b)?({others})\b", source.code)):
            problems.append(
                f"{path} names the system {found[1]}. Systems never call each other: what both need goes into a module beside them"
            )
        elif found := re.search(r"\b(?:super|systems)\b", source.game):
            problems.append(f"{path} says `{found[0]}`, which could lead to another system: name what it needs by its path from `crate`")
    for source in sources(o.root, "crates/sim/src"):
        if source.path not in GENERATED and source.path not in files and (found := re.search(r"\bsystems::(\w+|[*{])", source.game)):
            problems.append(f"{source.path} names systems::{found[1]}, but only the schedule runs systems")
    return problems


@enforces("Release 2")
def check_opponents_stay_out(o: Ontology) -> list[str]:
    """The simulation has its folder for developers behind the feature `developer`, and only the client's own feature asks for that."""
    problems = []
    lib = next(source for source in sources(o.root, "crates/sim/src") if source.path == "crates/sim/src/lib.rs")
    lines = lib.text.splitlines()
    where = [i for i, line in enumerate(lib.code.splitlines()) if re.search(r"\bmod developer\b", line)]
    if any(i == 0 or lines[i - 1].strip() != FOR_DEVELOPERS.strip() for i in where):
        problems.append(f"{lib.path} must have `mod developer` behind {FOR_DEVELOPERS.strip()}")
    # Cargo builds a crate once, with every feature that anyone asks for. So a single wrong word brings opponents to everyone.
    shared = manifest((o.root / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["dependencies"]["sim"]
    if shared.get("default-features", True) or "developer" in shared.get("features", []):
        problems.append(
            "Cargo.toml must have sim with `default-features = false` and without the feature `developer`, or every build has it"
        )
    client = manifest((o.root / "crates/client/Cargo.toml").read_text(encoding="utf-8"))
    own = client["dependencies"]["sim"]
    if own.get("features") or own.get("default-features"):
        problems.append(
            "crates/client needs sim with features of its own, and so would every player. Ask for them in its feature `developer`"
        )
    return problems


@functools.lru_cache(maxsize=64)
def manifest(text: str) -> dict:
    """What a Cargo.toml says. Nobody may change it."""
    return tomllib.loads(text)


def needed(root: Path, crate: str) -> Iterator[tuple[str, str]]:
    """The crates that a crate needs, on any system: how it calls them, and what they are."""
    said = manifest((root / "crates" / crate.removeprefix("dragon_") / "Cargo.toml").read_text(encoding="utf-8"))
    for table in (said, *said.get("target", {}).values()):
        for name, how in table.get("dependencies", {}).items():
            yield name, how.get("package", name) if isinstance(how, dict) else name


@enforces("Systems 4")
def check_sim_stands_alone(o: Ontology) -> list[str]:
    """The simulation runs without a window, so no crate that it needs may draw, play sounds or know the client."""
    problems, left, seen = [], ["sim"], set()
    while left:
        crate = left.pop()
        if crate in seen:
            continue
        seen.add(crate)
        names = sorted({name for both in needed(o.root, crate) for name in both})
        problems += [f"crates/{crate} needs {name}, and sim needs crates/{crate}" for name in names if name in NEVER_IN_SIM]
        left += [name for name in names if (o.root / "crates" / name.removeprefix("dragon_") / "Cargo.toml").is_file()]
    return problems


@functools.lru_cache(maxsize=4096)
def names_read(code: str) -> tuple[frozenset[str], frozenset[str]]:
    """All names in some code, and those that stand where a field is read: `.name`, or `name` in a pattern or a struct."""
    fields = re.findall(r"\.\s*([a-z_]\w*)\b(?!\s*(?:\(|::))|[{,(]\s*(?:ref\s+)?(?:mut\s+)?([a-z_]\w*)\s*(?=[,:}])", code)
    return frozenset(re.findall(r"[A-Za-z_]\w*", code)), frozenset(one or other for one, other in fields)


def for_the_game(path: str) -> bool:
    return ("/src/" in path or path.startswith("crates/tools/")) and not path.startswith("crates/defs/")


def code_for(o: Ontology, client: bool, tools: bool) -> tuple[frozenset[str], frozenset[str]]:
    """What the code reads that gets these definitions, without tests and the tune panel, which has all of them."""

    def counts(path: str) -> bool:
        if path in GENERATED or path == "crates/client/src/developer/tune.rs":
            return False
        if tools:
            return path.startswith("crates/sim/examples/balance/")
        return path.startswith("crates/client/src/") if client else for_the_game(path)

    read = [names_read(source.game) for source in sources(o.root) if counts(source.path) and not source.path.endswith("tests.rs")]
    return frozenset().union(*(names for names, _ in read)), frozenset().union(*(fields for _, fields in read))


# How a problem begins that is only that somebody still has to write the code.
UNREAD = "nothing in the code reads"


@enforces("Ontology 5")
def check_nothing_is_unused(o: Ontology) -> list[str]:
    """The game's code names every definition and reads a field of the name of each field, and something refers to what is for the build."""
    problems = []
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
        known, fields = code_for(o, client, tools)
        for cls in classes:
            kept = all(entry["keptFor"] for entry in o.all(cls.name))
            name = snake(cls.name) if cls.single else plural(o, cls)
            if kept:
                continue
            if cls.name not in known and name not in known:
                problems.append(f"{UNREAD} {cls.name}: use it, delete it, or say in keptFor what will")
        for cls in [*classes, *parts_of(o, classes)]:
            if cls.root == "Definition" and all(entry["keptFor"] for entry in o.all(cls.name)):
                continue
            for f in cls.fields.values():
                if said_in_game(f) and f.rust_name not in fields:
                    problems.append(f"{UNREAD} {cls.name}.{f.name}")
    for cls in o.of_root("Definition"):
        if is_built(o, cls) and not o._said(cls.uri, o_term("readBy")):
            for entry in o.all(cls.name):
                if entry.name not in referred and not entry["keptFor"]:
                    problems.append(f"{o.at(entry.name)} is for the build, but nothing refers to it")
    return problems


def as_tuple(value: object) -> tuple:
    return value if isinstance(value, tuple) else (value,) if value else ()


CHECKS = [("Code", [check_loose_numbers, check_system_files, check_opponents_stay_out, check_sim_stands_alone, check_nothing_is_unused])]
