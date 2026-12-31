"""Begins a new system: its entry in the ontology, its file in Rust and its name in `mod.rs`.

The entry says what the system touches, and the function in Rust asks for exactly that. So the two agree from the start, and
what is left to write is what the system does.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .knobs import written
from .model import Class, Ontology, OntologyError, snake
from .rust import definitions, formatted, path_of, system_name

DATA = "ontology/data/systems.jsonld"
FOLDER = "crates/sim/src/systems"
# Words that can't be the name of a module in Rust.
TAKEN = set(
    "as async await box break const continue crate do dyn else enum extern false final fn for gen if impl in let loop macro match mod move "
    "mut override priv pub ref return self static struct super trait true try type typeof union unsafe unsized use virtual where while "
    "yield".split()
)


@dataclass
class Wanted:
    """What somebody wants a system to be."""

    name: str
    summary: str
    after: str | None = None
    reads: list[str] = field(default_factory=list)
    writes: list[str] = field(default_factory=list)
    uses: list[str] = field(default_factory=list)
    spawns: list[str] = field(default_factory=list)
    removes: list[str] = field(default_factory=list)

    def touches(self) -> dict[str, list[str]]:
        return {how: names for how in ("reads", "writes", "uses", "spawns", "removes") if (names := getattr(self, how))}


def known(what: str, names: list[str], there: list[str]) -> None:
    for name in names:
        if name not in there:
            near = [one for one in there if one.lower() == name.lower()]
            hint = f"did you mean {near[0]}?" if near else f"there are {', '.join(there)}"
            raise OntologyError(f"there is no {what} {name}: {hint}")


def check(o: Ontology, wanted: Wanted) -> None:
    """Refuses what could never work, before anything is written."""
    name = wanted.name
    if not re.fullmatch(r"[a-z]+(_[a-z]+)*", name):
        raise OntologyError(f"{name} can't be the name of a system: use small letters, with _ between words, as in pass_time")
    if name in TAKEN:
        raise OntologyError(f"{name} is a word of Rust, so no file there can have it as its name")
    if name in map(system_name, o.systems()) or (o.root / FOLDER / f"{name}.rs").exists():
        raise OntologyError(f"there is a system {name} already")
    if entry_name(name) in o.retired:
        raise OntologyError(f"{entry_name(name)} was retired, so its name can't be used again")
    if wanted.after is not None:
        known("system", [wanted.after], [system_name(system) for system in o.systems()])
    state = [cls.name for cls in o.of_root("Component", "WorldState")]
    known("state", [*wanted.reads, *wanted.writes], state)
    owned = {name for entity in o.entities.values() for name in [*entity.has, *entity.may_have]}
    for name in [*wanted.reads, *wanted.writes]:
        if o.classes[name].root == "Component" and name not in owned:
            raise OntologyError(f"no entity has the component {name}: add it to dragon:has of one in ontology/schema/state.ttl")
    known("definition for the simulation", wanted.uses, [cls.name for cls in definitions(o, client=False)])
    known("entity", [*wanted.spawns, *wanted.removes], list(o.entities))
    if both := sorted(set(wanted.reads) & set(wanted.writes)):
        raise OntologyError(f"{both[0]} is read and written: say only that it is written, which includes reading it")
    if not (wanted.writes or wanted.spawns or wanted.removes):
        raise OntologyError("a system that changes nothing does nothing: say what it writes, spawns or removes")


def entry_name(name: str) -> str:
    return "System_" + "".join(word.capitalize() for word in name.split("_"))


def data(o: Ontology, wanted: Wanted) -> str:
    """The list of systems with the new one in its place. Those after it move back by one."""
    document = json.loads((o.root / DATA).read_text(encoding="utf-8"))
    graph: list[dict[str, Any]] = document["@graph"]
    names = [system_name(system) for system in o.systems()]
    place = names.index(wanted.after) + 1 if wanted.after else len(names)
    order = o.systems()[place - 1]["order"] + 1
    if any(node["order"] == order for node in graph):
        for node in graph:
            node["order"] += node["order"] >= order
    new = {
        "@id": f"dragon:{entry_name(wanted.name)}",
        "@type": "dragon:System",
        "summary": wanted.summary,
        "order": order,
        "sourceFile": f"{FOLDER}/{wanted.name}.rs",
        **{how: [f"dragon:{name}" for name in names] for how, names in wanted.touches().items()},
    }
    graph.append(new)
    graph.sort(key=lambda node: node["order"])
    return written(document)


def module(o: Ontology, name: str) -> str:
    """`mod.rs` with the new name in it, in the order of the alphabet."""
    path = o.root / FOLDER / "mod.rs"
    lines = path.read_text(encoding="utf-8").splitlines()
    line = f"pub(crate) mod {name};"
    first = next(i for i, one in enumerate(lines) if one.startswith("pub(crate) mod "))
    return "\n".join([*lines[:first], *sorted([*lines[first:], line])]) + "\n"


def queries(o: Ontology, wanted: Wanted) -> list[tuple[str, list[tuple[str, bool]]]]:
    """Which components to ask for together: for each entity those that it has. A component is asked for once."""
    left = {
        name: name in wanted.writes for name in o.classes if name in [*wanted.reads, *wanted.writes] and o.classes[name].root == "Component"
    }
    out = []
    while left:

        def has(entity: str) -> list[str]:
            known = o.entities[entity]
            return [name for name in left if name in [*known.has, *known.may_have]]

        # The one that has the most of them, and of those the first one.
        best = max(o.entities, key=lambda entity: len(has(entity)))
        own = has(best)
        out.append((best, [(name, left.pop(name)) for name in own]))
    return out


def rust(o: Ontology, wanted: Wanted) -> str:
    """A function that asks for exactly what the entry says, and does nothing yet."""
    paths: set[str] = set()
    asks: list[str] = []

    def named(cls: Class) -> str:
        paths.add(path_of(cls))
        return cls.name

    for name in wanted.uses:
        cls = o.classes[name]
        paths.add(f"defs::{name}")
        if not cls.single:
            paths.add("defs::Every")
        asks.append(f"{snake(name)}: Res<{name if cls.single else f'Every<{name}>'}>")
    for name in [*wanted.reads, *wanted.writes]:
        if o.classes[name].root == "WorldState":
            changes = name in wanted.writes
            asks.append(f"{'mut ' if changes else ''}{snake(name)}: {'ResMut' if changes else 'Res'}<{named(o.classes[name])}>")
    for how, helper in (("spawns", "Spawner"), ("removes", "Remover")):
        for name in getattr(wanted, how):
            paths |= {f"crate::births::{helper}", f"crate::components::{name}"}
            asks.append(f"mut {how}: {helper}<{name}>")
    listed = queries(o, wanted)
    loops = []
    for entity, parts in listed:
        every = "all" if len(listed) == 1 else f"all_{snake(entity).removesuffix('_entity')}"
        changes = any(change for _, change in parts)
        types = ", ".join(f"&{'mut ' if change else ''}{named(o.classes[name])}" for name, change in parts)
        found = ", ".join(f"{'mut ' if change else ''}{snake(name)}" for name, change in parts)
        one = len(parts) == 1
        asks.append(f"{'mut ' if changes else ''}{every}: Query<{types if one else f'({types})'}>")
        loops.append(
            f"    for {found if one else f'({found})'} in &{'mut ' if changes else ''}{every} {{\n"
            "        // Here goes what it does.\n    }\n"
        )
    warns = "    // The compiler warns about whatever is not used yet. When it is quiet, nothing is missing.\n"
    own = "".join(f"use {path};\n" for path in sorted(paths) if path.startswith("crate::"))
    others = "".join(f"use {path};\n" for path in sorted(paths) if not path.startswith("crate::"))
    head = "".join(f"//! {line}\n" for line in wanted.summary.splitlines())
    code = f"{head}\nuse bevy_ecs::prelude::*;\n{others}\n{own}\npub(crate) fn run({', '.join(asks)}) {{\n{warns}{''.join(loops)}}}\n"
    return formatted(code)


def system(o: Ontology, wanted: Wanted) -> dict[Path, str]:
    """All files of a new system."""
    check(o, wanted)
    return {
        o.root / DATA: data(o, wanted),
        o.root / FOLDER / "mod.rs": module(o, wanted.name),
        o.root / FOLDER / f"{wanted.name}.rs": rust(o, wanted),
    }
