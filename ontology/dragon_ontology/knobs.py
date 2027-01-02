"""The tune panel: which numbers it can change while the game runs, and how its changes get back into the data."""

from __future__ import annotations

import json
import re
from collections.abc import Iterator
from pathlib import Path
from typing import Any

from .model import PREFIX, Entry, Field, Ontology, OntologyError, snake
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


def text(words: str) -> str:
    return json.dumps(words, ensure_ascii=False)


def knobs(o: Ontology) -> str:
    """What counts at once when it changes. What needs a restart isn't in the panel, nor what says that it is tuned by hand."""
    # What the schema says about a field is the same for all entries.
    about: dict[str, str] = {}
    out = [
        BY,
        "use super::tune::{About, Group, Knob};\n",
        "/// All numbers that can change while the game runs, by the entry that they are in.",
        "pub const GROUPS: &[Group] = &[",
    ]
    for client in (False, True):
        whole = "client" if client else "game"
        for cls in definitions(o, client):
            # Without a number there is nothing to tune, such as in a line of the help.
            has_numbers = any(f.kind in ("number", "nested") and said_in_game(f) for f in cls.fields.values())
            if cls.needs_restart or o._said(cls.uri, o_term("tunedByHand")) or not has_numbers:
                continue
            for index, entry in enumerate(o.all(cls.name)):
                rust = f"{whole}.{snake(cls.name)}" if cls.single else f"{whole}.{plural(o, cls)}[{index}]"
                lines = []
                for f, at, path in knobs_in(entry, rust):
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
                if lines:
                    out.append(f"Group {{ entry: {text(entry.name)}, knobs: &[{''.join(lines)}] }},")
    return formatted("\n".join([*out, "];\n", *about.values()]))


# ---- Back into the data ----


def written(document: dict[str, Any]) -> str:
    """A data file the way all of them are written: a line for each field, and one for each part of a long one."""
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
            elif isinstance(value, dict) and len(line) > 200:
                parts = [f"{json.dumps(name)}: {json.dumps(part, ensure_ascii=False)}" for name, part in value.items()]
                out += [f"      {json.dumps(key)}: {{", ",\n".join(f"        {part}" for part in parts), f"      }}{comma}"]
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


def tuned(o: Ontology, changes: Path) -> dict[Path, str]:
    """The data files with the changes from the tune panel in them. The changes are checked by loading the result."""
    try:
        listed = json.loads(changes.read_text(encoding="utf-8"))["changes"]
        wanted = [(str(one["entry"]), str(one["field"]), one["value"]) for one in listed]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise OntologyError(f"{changes} is not a file that the tune panel wrote: {error}") from error
    documents: dict[Path, dict[str, Any]] = {}
    for name, path, value in wanted:
        if name not in o.files:
            raise OntologyError(f"{changes} changes {name}, which there isn't")
        file = o.root / "ontology" / o.files[name]
        if file not in documents:
            documents[file] = json.loads(file.read_text(encoding="utf-8"))
        node = next(node for node in documents[file]["@graph"] if node["@id"] == PREFIX + name)
        try:
            put(node, path, value)
        except (KeyError, IndexError, TypeError) as error:
            raise OntologyError(f"{changes} changes {name}.{path}, which there isn't") from error
    return {file: written(document) for file, document in documents.items()}
