"""The tune panel: which numbers it can change while the game runs, and how its changes get back into the data."""

from __future__ import annotations

import json
import math
import re
from collections.abc import Iterator
from pathlib import Path
from typing import Any

from rdflib import SH

from .model import PREFIX, Entry, Field, Ontology, OntologyError, name_of, snake
from .rust import BY, definitions, formatted, o_term, plural, said_in_game

KNOBS = "crates/client/src/developer/knobs.rs"


def knobs_in(entry: Entry, rust: str, path: str = "") -> Iterator[tuple[Field, str, str]]:
    """Each number and flag of an entry, with its place in Rust and in the data."""
    for f in entry.cls.fields.values():
        if not said_in_game(f):
            continue
        at, inside = f"{rust}.{f.rust_name}", f"{path}{f.name}"
        value = entry[f.name]
        if f.kind == "nested":
            parts = value if f.many else (value,)
            for index, part in enumerate(parts):
                place = f"[{index}]" if f.many else ""
                yield from knobs_in(part, f"{at}{place}", f"{inside}{place}.")
        elif f.kind in ("number", "flag") and f.by_each:
            yield from ((f, f"{at}[{index}]", f"{inside}.{name}") for index, name in enumerate(f.by_each))
        elif f.kind in ("number", "flag") and not f.many and (f.required or f.default is not None):
            yield f, at, inside


def parts_in(entry: Entry, path: str = "") -> Iterator[tuple[Entry, str]]:
    """An entry and everything inside it, each with the beginning of its fields' places in the data."""
    yield entry, path
    for f in entry.cls.fields.values():
        if f.kind == "nested" and said_in_game(f) and entry[f.name]:
            for index, part in enumerate(entry[f.name] if f.many else (entry[f.name],)):
                yield from parts_in(part, f"{path}{f.name}{f'[{index}]' if f.many else ''}.")


def rules_between(o: Ontology, entry: Entry) -> Iterator[tuple[str, str, bool, str]]:
    """Which number of an entry has to be less than which other one, whether they may be the same, and what the shape says to that."""
    for part, path in parts_in(entry):
        shapes = {shape for kind in o.ancestors(part.cls.uri) for shape in o.shapes.subjects(SH.targetClass, kind)}
        found = [
            (
                f"{path}{name_of(o.shapes.value(listed, SH.path))}",
                f"{path}{name_of(more)}",
                same,
                str(o.shapes.value(shape, SH.message) or ""),
            )
            for shape in shapes
            for listed in o.shapes.objects(shape, SH.property)
            for same, how in ((False, SH.lessThan), (True, SH.lessThanOrEquals))
            for more in o.shapes.objects(listed, how)
        ]
        yield from sorted(found)


def lists_in(entry: Entry, rust: str) -> Iterator[tuple[str, int]]:
    """Each list inside an entry, and how many there are in it. Outer ones come first."""
    for f in entry.cls.fields.values():
        if f.kind == "nested" and said_in_game(f):
            at, value = f"{rust}.{f.rust_name}", entry[f.name]
            if f.many:
                yield at, len(value)
            for index, part in enumerate(value if f.many else (value,) if value else ()):
                yield from lists_in(part, f"{at}[{index}]" if f.many else at)


def topic(o: Ontology, entry: Entry) -> str:
    """What the panel groups by: the data file, such as `Dragon, fire`."""
    return ", ".join(Path(o.files[entry.name]).with_suffix("").parts[1:]).capitalize()


def text(words: str) -> str:
    return json.dumps(words, ensure_ascii=False)


def knobs(o: Ontology) -> str:
    """What counts at once when it changes. What needs a restart isn't in the panel, nor what says that it is tuned by hand."""
    # What the schema says about a field is the same for all entries.
    about: dict[str, str] = {}
    groups: list[tuple[str, str]] = []
    lists: list[tuple[str, int]] = []
    for client in (False, True):
        whole = "client" if client else "game"
        for cls in definitions(o, client):
            # Without a number there is nothing to tune, such as in a line of the help.
            has_numbers = any(f.kind in ("number", "nested") and said_in_game(f) for f in cls.fields.values())
            if cls.needs_restart or o._said(cls.uri, o_term("tunedByHand")) or not has_numbers:
                continue
            if not cls.single:
                lists.append((f"{whole}.{plural(o, cls)}", len(o.all(cls.name))))
            for index, entry in enumerate(o.all(cls.name)):
                rust = f"{whole}.{snake(cls.name)}" if cls.single else f"{whole}.{plural(o, cls)}[{index}]"
                lines = []
                places: dict[str, int] = {}
                lists += lists_in(entry, rust)
                for f, at, path in knobs_in(entry, rust):
                    places[path] = len(places)
                    game, own = ("_", "client") if client else ("game", "_")
                    if f.kind == "flag":
                        get, put, least, most, unit = f"f64::from(u8::from({at}))", "x > 0.5", 0.0, 1.0, "yes or no"
                    else:
                        kind = "u32" if f.range == "integer" else "f64" if f.precise else "f32"
                        get = f"f64::from({at})" if kind != "f64" else at
                        put, least, most, unit = (
                            "x" if kind == "f64" else f"x as {kind}",
                            f.lowest,
                            f.highest,
                            f.unit.name if f.unit else "",
                        )
                    if f.name not in about:
                        about[f.name] = (
                            f"const {snake(f.name).upper()}: About = About {{ unit: {text(unit)}, "
                            f"least: {float(least or 0)!r}, most: {float(most or 0)!r}, "
                            f"whole: {str(f.range in ('integer', 'boolean')).lower()}, short: {str(not f.precise).lower()}, "
                            f"help: {text(f.comment)}, more: {text(f.more_means or '')} }};"
                        )
                    lines.append(
                        f"Knob {{ field: {text(path)}, about: &{snake(f.name).upper()}, "
                        f"get: |{game}, {own}| {get}, set: |{game}, {own}, x| {at} = {put} }},"
                    )
                rules = [
                    f"Between {{ less: {places[less]}, more: {places[more]}, same: {str(same).lower()}, says: {text(says)} }},"
                    for less, more, same, says in rules_between(o, entry)
                    if less in places and more in places
                ]
                if lines:
                    named = f"topic: {text(topic(o, entry))}, entry: {text(entry.name)}"
                    groups.append((topic(o, entry), f"Group {{ {named}, knobs: &[{''.join(lines)}], rules: &[{''.join(rules)}] }},"))
    enough = " && ".join(f"{at}.len() == {count}" for at, count in lists)
    out = [
        BY,
        "use defs::Definitions;\n",
        "use super::tune::{About, Between, Group, Knob};",
        "use crate::tuning::ClientDefinitions;\n",
        "/// All numbers that can change while the game runs, by the entry that they are in. Those of one topic are together.",
        "pub const GROUPS: &[Group] = &[",
        *(group for _, group in sorted(groups, key=lambda group: group[0])),
        "];\n",
        "/// Whether every number above is where it says. Data from after this build may have other lists.",
        "#[allow(clippy::len_zero)]",
        f"pub fn fits(game: &Definitions, client: &ClientDefinitions) -> bool {{ {enough or 'true'} }}\n",
    ]
    return formatted("\n".join([*out, *about.values()]))


# ---- Back into the data ----


def written(document: dict[str, Any]) -> str:
    """A data file the way all of them are written: a line for each field, and one for each part of a long list."""
    out = ["{", f'  "@context": {json.dumps(document["@context"])},', '  "@graph": [']
    graph = document["@graph"]
    for number, node in enumerate(graph):
        out += ["    {", f'      "@id": {json.dumps(node["@id"])}, "@type": {json.dumps(node["@type"])},']
        rest = [(key, value) for key, value in node.items() if not key.startswith("@")]
        for place, (key, value) in enumerate(rest):
            comma = "," if place < len(rest) - 1 else ""
            line = f"      {json.dumps(key)}: {json.dumps(value, ensure_ascii=False)}{comma}"
            if isinstance(value, list) and value and isinstance(value[0], dict) and len(line) > 140:
                parts = [json.dumps(part, ensure_ascii=False) for part in value]
                out += [f"      {json.dumps(key)}: [", ",\n".join(f"        {part}" for part in parts), f"      ]{comma}"]
            else:
                out.append(line)
        out.append("    }" + ("," if number < len(graph) - 1 else ""))
    return "\n".join([*out, "  ]", "}"]) + "\n"


def put(node: dict[str, Any], path: str, value: object) -> None:
    """Changes one value inside an entry. `path` is like moments[2].wings.up"""
    steps = [int(step) if step.isdigit() else step for step in re.findall(r"[^.\[\]]+", path)]
    at: Any = node
    for step in steps[:-1]:
        at = at.setdefault(step, {}) if isinstance(at, dict) and isinstance(step, str) else at[step]
    at[steps[-1]] = value


def value_at(node: Any, path: str) -> object:
    """One value inside an entry, or inside its text in the data."""
    for step in re.findall(r"[^.\[\]]+", path):
        node = node[int(step) if step.isdigit() else step]
    return node


def moved_on(o: Ontology, node: dict[str, Any], name: str, path: str, was: object) -> str | None:
    """Says so if the data has another number by now than when somebody began to change it."""
    try:
        now = value_at(node, path)
    except (KeyError, IndexError, TypeError):
        # It isn't written there, so its default counts. What there isn't at all is told later.
        try:
            now = value_at(o.entry(name), path)
        except (KeyError, IndexError, TypeError):
            return None
    numbers = [type(value) in (int, float) for value in (now, was)]
    # The game has most numbers with 32 bits.
    if now == was or all(numbers) and math.isclose(now, was, rel_tol=1e-6, abs_tol=1e-12):
        return None
    return f"{name}.{path} is {json.dumps(now)} in the data by now, and was {json.dumps(was)} when it was changed in the game"


def tuned(o: Ontology, changes: Path) -> dict[Path, str]:
    """The data files with the changes from the tune panel in them. The changes are checked by loading the result."""
    try:
        listed = json.loads(changes.read_text(encoding="utf-8"))["changes"]
        wanted = [(str(one["entry"]), str(one["field"]), one["value"]) for one in listed]
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        raise OntologyError(f"{changes} is not a file that the tune panel wrote: {error}") from error
    if not all("was" in one for one in listed):
        raise OntologyError(f"{changes} is from an older game: it doesn't say what the numbers were. Export them again with this one")
    documents: dict[Path, dict[str, Any]] = {}
    late: list[str] = []
    for (name, path, value), one in zip(wanted, listed, strict=True):
        if name not in o.files:
            raise OntologyError(f"{changes} changes {name}, which there isn't")
        file = o.root / "ontology" / o.files[name]
        if file not in documents:
            documents[file] = json.loads(file.read_text(encoding="utf-8"))
        node = next(node for node in documents[file]["@graph"] if node["@id"] == PREFIX + name)
        if said := moved_on(o, node, name, path, one["was"]):
            late.append(said)
        try:
            put(node, path, value)
        except (KeyError, IndexError, TypeError) as error:
            raise OntologyError(f"{changes} changes {name}.{path}, which there isn't") from error
    if late:
        raise OntologyError("; ".join(late) + ". Build the ontology, and the game asks which one counts")
    return {file: written(document) for file, document in documents.items()}
