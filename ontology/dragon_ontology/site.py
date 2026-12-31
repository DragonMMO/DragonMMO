"""Writes docs/site/index.html: all that the ontology says, on one page to search and to click through.

The page is `site_template.html` with the facts in it as JSON. It loads nothing else, so it works from a folder too.
"""

from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any

from . import code, pages, sides
from .code import GENERATED, sources
from .model import Class, D, Entry, Field, Ontology, name_of
from .rust import held_type, is_built, is_for_tools, o_term, parts_of, plural, snake, system_name

SITE = "docs/site/index.html"
TEMPLATE = Path(__file__).with_name("site_template.html")
MARK = "@@FACTS@@"
# What a system says about others, and what the page calls that.
TOUCHES = {
    "uses": "uses",
    "reads": "reads",
    "writes": "changes",
    "onlyWith": "only with",
    "onlyWithout": "not with",
    "spawns": "spawns",
    "removes": "removes",
}
# These are told with an entry, and not as fields of it.
ASIDE = ("summary", "keptFor")


def only(**facts: Any) -> dict[str, Any]:
    """The facts that say something. A zero does."""
    return {key: value for key, value in facts.items() if value is not None and value is not False and value not in ("", (), [])}


def described_in(o: Ontology) -> dict[str, str]:
    """The schema file of each name, from the root of the repository."""
    found = {}
    for path in sorted((o.root / "ontology/schema").rglob("*.ttl")):
        for name in re.findall(r"^dragon:(\w+) a ", path.read_text(encoding="utf-8"), re.MULTILINE):
            found[name] = path.relative_to(o.root).as_posix()
    return found


# ---- What there can be ----


def field(o: Ontology, cls: Class, f: Field) -> dict[str, Any]:
    is_state = cls.root in ("Component", "WorldState")
    facts = only(
        name=f.name,
        kind=f.kind,
        range=f.range,
        help=f.comment,
        unit=f.unit.name if f.unit else None,
        more=f.more_means,
        lowest=f.lowest,
        highest=f.highest,
        required=f.required,
        many=f.many,
        choices=f.choices,
        byEach=f.by_each,
        rust=held_type(o, f) if is_state else None,
        rangeHelp=o.rust_types[f.range].comment if f.kind == "rust" else None,
        transient=f.transient,
        forTheBuild=f.for_the_build,
    )
    # Apart from the others, because a default of false says something.
    return facts if f.default is None else {**facts, "default": f.default}


def used_by(o: Ontology, cls: Class) -> str | None:
    """Who reads a definition besides systems."""
    if is_built(o, cls):
        return o._said(cls.uri, o_term("readBy")) or "Only the build uses it."
    if cls.client:
        return "Only the client uses it."
    if is_for_tools(o, cls):
        return "Only the balance runs use it, and never the game."
    return f"Code reads it as `{snake(cls.name) if cls.single else plural(o, cls)}`."


def described(o: Ontology, cls: Class, schema: dict[str, str]) -> dict[str, Any]:
    entries = o.all(cls.name)
    return only(
        name=cls.name,
        root=cls.root,
        side=sides.of_class(o, cls),
        help=cls.comment,
        schema=schema.get(cls.name),
        file=f"ontology/{o.files[entries[0].name]}" if entries else None,
        single=cls.single,
        usedBy=used_by(o, cls) if cls.root == "Definition" else None,
        restart=cls.needs_restart,
        handWritten=cls.hand_written,
        because=cls.because,
        writersBecause=cls.writers_because,
        usedBesides=o._said(cls.uri, o_term("usedBesides")),
        fields=[field(o, cls, f) for f in cls.fields.values() if f.name not in ASIDE],
    )


# ---- What there is ----


def plain(value: Any) -> Any:
    """A value as JSON. A part becomes an object with the fields that are written in it."""
    if isinstance(value, Entry):
        return {name: plain(inside) for name, inside in value.values.items()}
    if isinstance(value, dict):
        return {key: plain(inside) for key, inside in value.items()}
    return [plain(inside) for inside in value] if isinstance(value, tuple) else value


def entry(o: Ontology, one: Entry) -> dict[str, Any]:
    values = {name: plain(value) for name, value in one.values.items() if name not in ASIDE}
    facts = only(name=one.name, of=one.cls.name, file=f"ontology/{o.files[one.name]}", summary=one["summary"], keptFor=one.get("keptFor"))
    return {**facts, "values": values}


def system(one: Entry) -> dict[str, Any]:
    return only(
        name=one.name,
        called=system_name(one),
        side=sides.SERVER,
        order=one["order"],
        summary=one["summary"],
        file=one["sourceFile"],
        exclusive=one["exclusiveBecause"],
    )


def edges(o: Ontology) -> list[list[str]]:
    """What has to do with what: who, how, and with whom."""
    out = [[s.name, how, name] for s in o.systems() for key, how in TOUCHES.items() for name in s[key]]
    for entity in o.entities.values():
        out += [[entity.name, "has", name] for name in entity.has]
        out += [[entity.name, "may have", name] for name in entity.may_have]
    for cls in o.of_root("Definition"):
        ranges = {f.range for c in [cls, *parts_of(o, [cls])] for f in c.fields.values() if f.kind == "reference"}
        others = {name for r in ranges for name in ([r] if r in o.classes else map(name_of, o.leaves(D[r])))}
        out += [[cls.name, "refers to", name] for name in sorted(others)]
    return out


def files(o: Ontology, schema: dict[str, str]) -> list[dict[str, Any]]:
    listed = sources(o.root)
    homes = sides.of_files(o, [source.path for source in listed])
    out = [
        only(
            path=source.path,
            side=homes[source.path],
            help="Generated." if source.path in GENERATED else pages.says(source),
            generated=source.path in GENERATED,
        )
        for source in listed
    ]
    held: dict[str, list[str]] = {}
    for name, file in o.files.items():
        kinds = held.setdefault(f"ontology/{file}", [])
        if o.entries[name].cls.name not in kinds:
            kinds.append(o.entries[name].cls.name)
    out += [only(path=path, side=sides.BUILD, help=f"The entries of {', '.join(kinds)}.") for path, kinds in sorted(held.items())]
    said: dict[str, list[str]] = {}
    for name, path in schema.items():
        kinds = said.setdefault(path, [])
        if name in o.classes or name in o.entities:
            kinds.append(name)
    out += [only(path=path, side=sides.BUILD, help=f"Describes {', '.join(kinds)}.") for path, kinds in sorted(said.items())]
    return out


def facts(o: Ontology) -> dict[str, list[Any]]:
    schema = described_in(o)
    return {
        "classes": [described(o, cls, schema) for cls in o.classes.values() if cls.root != "System"],
        "entities": [only(name=e.name, side=sides.SERVER, help=e.comment, schema=schema.get(e.name)) for e in o.entities.values()],
        "entries": [entry(o, one) for one in o.entries.values() if one.cls.root == "Definition"],
        "systems": [system(one) for one in o.systems()],
        "edges": edges(o),
        "sides": [
            only(name=name, help=said, crates=[c for c in sides.crates(o) if sides.of_crate(o, c) == name])
            for name, said in sides.MEANS.items()
        ],
        "units": [only(name=u.name, help=u.comment, lowest=u.lowest, highest=u.highest) for u in o.units.values()],
        "groups": [only(name=name, title=title, statement=said) for name, (_, title, said) in o.groups.items()],
        "rules": [
            only(
                name=name_of(r.uri),
                label=r.label,
                group=r.group,
                number=r.number,
                statement=r.statement,
                why=r.why,
                held=pages.held_by(o, r),
            )
            for r in o.rules.values()
        ],
        "files": files(o, schema),
        "planned": [ability.name for ability in o.all("Ability") if ability["planned"]],
        "unused": code.check_nothing_is_unused(o),
    }


def as_script(said: dict[str, list[Any]]) -> str:
    """JSON that nothing can end early inside a script tag. Each fact has a line of its own, so that Git shows what changed."""
    lists = [
        f'"{name}": [\n' + ",\n".join(json.dumps(fact, ensure_ascii=False, separators=(",", ":")) for fact in listed) + "\n]"
        for name, listed in said.items()
    ]
    return ("{\n" + ",\n".join(lists) + "\n}").replace("<", "\\u003c")


def page(said: dict[str, list[Any]]) -> str:
    before, _, after = TEMPLATE.read_text(encoding="utf-8").partition(MARK)
    return before + as_script(said) + after


def generate(o: Ontology) -> dict[str, str]:
    return {SITE: page(facts(o))}
