"""Reads the ontology and answers questions about it. Checks and generators use this and need no RDF.

What there can be, from `schema` and `shapes`:

- `o.classes["Diet"]` is a `Class`: a definition, a part of one, a component, a state of the world, or `System`. It has
  `fields`, each a `Field` with its kind, unit, range and what more of it means.
- `o.of_root("Component")` lists the classes under a root, and `o.entities` what kinds of things have which components.

What there is, from `data`:

- `o.all("Region")` lists the entries of a class in the order of their files, and `o.entry("Region_Meadow")` is one of them.
- An `Entry` is read like a dictionary: `entry["roamMetres"]`. A reference is the other's name, a part another `Entry`, a list
  a tuple, and a table a dictionary by choice. What was left out gives its default, `()` for a list, and otherwise None.

The loader converts and guesses nothing. A value of the wrong type, a misspelled field, a key that is written twice: each is a
problem with its file, entry and field, collected in `o.load_problems`.
"""

from __future__ import annotations

import functools
import json
import math
import re
from collections.abc import Callable, Iterable, Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from rdflib import OWL, RDF, RDFS, SH, XSD, Graph, Literal, Namespace, URIRef
from rdflib.collection import Collection
from rdflib.term import Node

BASE = "https://github.com/DragonMMO/DragonMMO/ontology#"
D = Namespace(BASE)
PREFIX = "dragon:"
# Named by every data file as its @context. Generated from the schema for other JSON-LD tools. The build itself uses the schema.
CONTEXT = "context.jsonld"
ROOTS = ("Definition", "Part", "Component", "WorldState", "System")
LARGEST_INTEGER = 2**32 - 1


class OntologyError(Exception):
    """The ontology can't be read far enough to check it."""


def name_of(node: Node) -> str:
    return str(node).rsplit("#", 1)[-1]


def label_of(node: Node) -> str:
    """Where something is written, from the IRI of an entry or a part: Region_A/likes/0002 is Region_A.likes[2]."""
    return re.sub(r"/(\d+)", lambda index: f"[{int(index[1])}]", name_of(node)).replace("/", ".")


def snake(name: str) -> str:
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", name).lower()


def expand(written: object) -> URIRef | None:
    """The full id of `dragon:Name`, and None for anything else."""
    if not isinstance(written, str) or not written.startswith(PREFIX):
        return None
    name = written.removeprefix(PREFIX)
    return D[name] if re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*", name) else None


# ---- Rules ----


@dataclass(frozen=True)
class Rule:
    label: str  # such as "Game 4"
    uri: URIRef
    group: str
    number: int
    statement: str
    why: str | None
    enforced_by: tuple[str, ...]
    held_in: tuple[str, ...]  # tests by their names, for what the build itself can't hold


@dataclass(frozen=True)
class Enforcer:
    name: str
    rule: str
    by: str


# Filled as the modules with checks are imported. Shapes are found in the shapes themselves.
ENFORCERS: list[Enforcer] = []

type Check = Callable[[Ontology], list[str]]


def with_rule(problem: str, rule: str) -> str:
    return f"{problem} (rule: {rule})"


def enforces(rule: str, by: str = "Check") -> Callable[[Callable[[Ontology], Iterable[str]]], Check]:
    """Marks a check as what holds a rule, and ends each of its messages with that rule."""

    def mark(check: Callable[[Ontology], Iterable[str]]) -> Check:
        ENFORCERS.append(Enforcer(check.__name__, rule, by))

        @functools.wraps(check)
        def checked(o: Ontology) -> list[str]:
            return [with_rule(problem, rule) for problem in check(o)]

        return checked

    return mark


# ---- What there can be ----


@dataclass(frozen=True)
class Unit:
    name: str
    comment: str
    lowest: float | None
    highest: float | None


@dataclass(frozen=True)
class RustType:
    """A type that is written by hand in Rust, and why the ontology doesn't look inside."""

    name: str
    path: str
    comment: str
    opaque_because: str | None


@dataclass(frozen=True)
class Field:
    name: str
    uri: URIRef
    kind: str  # number, flag, text, choice, reference, class, nested or rust
    range: str
    comment: str
    unit: Unit | None
    more_means: str | None
    lowest: float | None
    highest: float | None
    required: bool
    least: int  # how many there have to be, and the most, for a list
    most: int | None
    choices: tuple[str, ...]
    by_each: tuple[str, ...]  # the choices that a table has a value for
    default: Any
    precise: bool
    transient: bool
    renamed: str | None
    for_the_build: bool  # checks use it, and the game doesn't get it
    as_number: bool  # a reference that the game gets as the place in the list

    @property
    def many(self) -> bool:
        return self.most is None or self.most > 1

    @property
    def rust_name(self) -> str:
        return self.renamed or snake(self.name)


@dataclass(frozen=True)
class Class:
    name: str
    uri: URIRef
    root: str
    comment: str
    prefix: str | None
    single: bool  # there is exactly one, named for its class
    client: bool  # only the client program knows it
    needs_restart: str | None
    checks_itself: bool
    hand_written: str | None  # the path in Rust of a component that isn't generated
    because: str | None
    writers_because: str | None
    default: bool  # a component that begins with nothing in it
    fields: dict[str, Field]


@dataclass(frozen=True)
class EntityClass:
    name: str
    comment: str
    has: tuple[str, ...]
    may_have: tuple[str, ...]


@dataclass(frozen=True, eq=False)
class Entry:
    cls: Class
    uri: URIRef
    values: dict[str, Any]

    @property
    def name(self) -> str:
        return name_of(self.uri)

    @property
    def label(self) -> str:
        return label_of(self.uri)

    def __getitem__(self, name: str) -> Any:
        described = self.cls.fields[name]
        if name in self.values:
            return self.values[name]
        return () if described.many else described.default

    def get(self, name: str) -> Any:
        return self[name] if name in self.cls.fields else None

    def walk(self) -> Iterator[Entry]:
        yield self
        for value in self.values.values():
            for item in value if isinstance(value, tuple) else (value,):
                if isinstance(item, Entry):
                    yield from item.walk()


# What a schema and its shapes describe. Working it out takes longer than all else, and nothing changes a graph once it is read.
VOCABULARIES: dict[tuple[Graph, Graph], tuple[dict, dict, dict, dict]] = {}


@dataclass
class Ontology:
    root: Path
    schema: Graph
    shapes: Graph
    data: Graph = field(default_factory=Graph)
    units: dict[str, Unit] = field(default_factory=dict)
    rust_types: dict[str, RustType] = field(default_factory=dict)
    classes: dict[str, Class] = field(default_factory=dict)
    entities: dict[str, EntityClass] = field(default_factory=dict)
    entries: dict[str, Entry] = field(default_factory=dict)
    files: dict[str, str] = field(default_factory=dict)  # the file each entry is in, from ontology/
    rules: dict[str, Rule] = field(default_factory=dict)
    groups: dict[str, tuple[int, str, str]] = field(default_factory=dict)  # number, title and statement
    rule_facts: Graph = field(default_factory=Graph)
    retired: tuple[str, ...] = ()
    load_problems: list[str] = field(default_factory=list)

    def __post_init__(self) -> None:
        known = VOCABULARIES.get((self.schema, self.shapes))
        if known:
            self.units, self.rust_types, self.classes, self.entities = known
            return
        for uri in sorted(self.schema.subjects(RDF.type, D.Unit), key=str):
            self.units[name_of(uri)] = Unit(name_of(uri), self.comment(uri), self._number(uri, D.lowest), self._number(uri, D.highest))
        for uri in sorted(self.schema.subjects(RDF.type, D.RustType), key=str):
            path, why = self._said(uri, D.rustPath) or "", self._said(uri, D.because)
            self.rust_types[name_of(uri)] = RustType(name_of(uri), path, self.comment(uri), why)
        for root in ROOTS:
            for uri in self.leaves(D[root]):
                self.classes[name_of(uri)] = self._class(uri, root)
        for uri in self.leaves(D.Entity):
            has, may = (tuple(name_of(c) for c in self._list(uri, listed)) for listed in (D.has, D.mayHave))
            self.entities[name_of(uri)] = EntityClass(name_of(uri), self.comment(uri), has, may)
        VOCABULARIES.clear()
        VOCABULARIES[self.schema, self.shapes] = self.units, self.rust_types, self.classes, self.entities

    # ---- Asking ----

    def of_root(self, *roots: str) -> list[Class]:
        return [c for c in self.classes.values() if c.root in roots]

    def all(self, class_name: str) -> list[Entry]:
        return [entry for entry in self.entries.values() if entry.cls.name == class_name]

    def entry(self, name: str) -> Entry:
        return self.entries[name]

    def one(self, class_name: str) -> Entry | None:
        return next(iter(self.all(class_name)), None)

    def systems(self) -> list[Entry]:
        return sorted(self.all("System"), key=lambda system: system["order"] or 0)

    def at(self, label: str) -> str:
        """Where to look: the file that an entry is in, and the place inside it."""
        file = self.files.get(re.split(r"[.\[]", label)[0])
        return f"{file}: {label}" if file else label

    def rule_label(self, uri: Node) -> str:
        name = name_of(uri)
        group = next((group for group in self.groups if re.fullmatch(rf"{group}\d+", name)), None)
        return f"{group} {name.removeprefix(group)}" if group else name

    def shape_enforcers(self) -> list[Enforcer]:
        named = self.shapes.subject_objects(D.enforces)
        return sorted((Enforcer(name_of(shape), self.rule_label(rule), "Shape") for shape, rule in named), key=str)

    # ---- Reading the schema ----

    def comment(self, node: Node) -> str:
        return str(self.schema.value(node, RDFS.comment) or "")

    def _said(self, node: Node, annotation: URIRef) -> str | None:
        value = self.schema.value(node, annotation)
        return None if value is None else name_of(value) if isinstance(value, URIRef) else str(value)

    def _marked(self, node: Node, annotation: URIRef) -> bool:
        return self.schema.value(node, annotation) == Literal(True)

    def _number(self, node: Node, annotation: URIRef) -> float | None:
        value = self.schema.value(node, annotation)
        return None if value is None else float(value)

    def _list(self, node: Node, annotation: URIRef) -> list[Node]:
        value = self.schema.value(node, annotation)
        return list(Collection(self.schema, value)) if value is not None else []

    def properties(self) -> list[URIRef]:
        found = set(self.schema.subjects(RDF.type, OWL.DatatypeProperty)) | set(self.schema.subjects(RDF.type, OWL.ObjectProperty))
        return sorted(found, key=str)

    def ancestors(self, cls: Node) -> set[Node]:
        return set(self.schema.transitive_objects(cls, RDFS.subClassOf))

    def leaves(self, cls: Node) -> list[URIRef]:
        """The kinds of a class that have no kinds of their own. The others are abstract, and so are the roots besides System."""
        kinds = set(self.schema.transitive_subjects(RDFS.subClassOf, cls)) - ({cls} - {D.System})
        return sorted((c for c in kinds if self.schema.value(None, RDFS.subClassOf, c, any=True) is None), key=str)

    def domain(self, prop: Node) -> set[Node]:
        """The classes a property is on, with a union written out."""
        classes: set[Node] = set()
        for node in self.schema.objects(prop, RDFS.domain):
            union = self.schema.value(node, OWL.unionOf)
            classes |= set(Collection(self.schema, union)) if union else {node}
        return classes

    def field_shapes(self, cls: Node) -> list[Node]:
        """The shapes that list the fields of a class. There should be one. The others are rules about several fields."""
        shapes = self.shapes.subjects(SH.targetClass, cls)
        return [shape for shape in shapes if self.shapes.value(shape, SH.closed) is not None]

    def shape_fields(self, cls: Node) -> dict[URIRef, Node]:
        found: dict[URIRef, Node] = {}
        for shape in self.field_shapes(cls):
            for listed in self.shapes.objects(shape, SH.property):
                path = self.shapes.value(listed, SH.path)
                if isinstance(path, URIRef):
                    found[path] = listed
        return found

    def lists_with_entries_for_the_build(self) -> set[Node]:
        """Choices that the code names, though the game doesn't get what the entries say about each of them."""
        built = [cls.uri for cls in self.of_root("Definition") if self._marked(cls.uri, D.onlyForTheBuild)]
        return {listed for uri in built for listed in self.schema.objects(uri, D.oneForEach)}

    def choices(self, listed: Node | None) -> tuple[str, ...]:
        names = self.schema.value(listed, OWL.oneOf) if listed is not None else None
        return tuple(str(name) for name in Collection(self.schema, names)) if names is not None else ()

    def _class(self, uri: URIRef, root: str) -> Class:
        in_shape, kinds = self.shape_fields(uri), self.ancestors(uri)
        order = {prop: i for i, prop in enumerate(self._list(uri, D.fields))}
        mine = [p for p in self.properties() if self.domain(p) & kinds]
        mine.sort(key=lambda p: (order.get(p, -1), str(p)))
        return Class(
            name=name_of(uri),
            uri=uri,
            root=root,
            comment=self.comment(uri),
            prefix=self._said(uri, D.idPrefix),
            single=self._marked(uri, D.single),
            client=self._marked(uri, D.onlyForTheClient),
            needs_restart=self._said(uri, D.needsRestart),
            checks_itself=self._marked(uri, D.checksItself),
            hand_written=self._said(uri, D.handWritten),
            because=self._said(uri, D.because),
            writers_because=self._said(uri, D.writersBecause),
            default=self._marked(uri, D.beginsEmpty),
            fields={name_of(p): self._field(p, in_shape.get(p)) for p in mine},
        )

    def _field(self, prop: URIRef, shape: Node | None) -> Field:
        held = self.schema.value(prop, RDFS.range)
        choices = self.choices(held)
        unit = self.units.get(self._said(prop, D.unit) or "")

        def limit(path: URIRef) -> float | None:
            value = self.shapes.value(shape, path) if shape is not None else None
            return None if value is None else float(value)

        least, most = limit(SH.minCount), limit(SH.maxCount)
        each = self.schema.value(prop, D.byEach)
        lowest, highest = limit(SH.minInclusive), limit(SH.maxInclusive)
        default = self.schema.value(prop, D.defaultsTo)
        return Field(
            name=name_of(prop),
            uri=prop,
            kind=self._kind(held, choices),
            range=name_of(held) if held is not None else "",
            comment=self.comment(prop),
            unit=unit,
            more_means=self._said(prop, D.moreMeans),
            lowest=lowest if lowest is not None else unit.lowest if unit else None,
            highest=highest if highest is not None else unit.highest if unit else None,
            required=bool(least),
            least=int(least or 0),
            # A component has no shape. All its fields are there, once.
            most=1 if shape is None or each is not None else None if most is None else int(most),
            choices=choices,
            by_each=self.choices(each),
            default=default.toPython() if default is not None and held != XSD.double else float(default) if default is not None else None,
            precise=self._marked(prop, D.precise),
            transient=self._marked(prop, D.transient),
            renamed=self._said(prop, D.rustName),
            for_the_build=self._marked(prop, D.onlyForTheBuild),
            as_number=self._marked(prop, D.asNumber),
        )

    def _kind(self, held: Node | None, choices: tuple[str, ...]) -> str:
        if choices:
            return "choice"
        plain = {XSD.integer: "number", XSD.double: "number", XSD.boolean: "flag", XSD.string: "text", OWL.Class: "class"}
        if held in plain:
            return plain[held]
        if (held, RDF.type, D.RustType) in self.schema:
            return "rust"
        return "nested" if held is not None and D.Part in self.ancestors(held) else "reference"


# ---- Reading JSON ----


class JsonObject(dict):
    """A JSON object that remembers which keys were written twice. A plain one silently forgets."""

    repeated: tuple[str, ...] = ()


def parse_json(text: str) -> Any:
    def keep(pairs: list[tuple[str, Any]]) -> JsonObject:
        node, keys = JsonObject(pairs), [key for key, _ in pairs]
        node.repeated = tuple(sorted({key for key in keys if keys.count(key) > 1}))
        return node

    return json.loads(text, object_pairs_hook=keep)


def shown(value: object) -> str:
    text = json.dumps(value)
    return text if len(text) <= 60 else f"{text[:57]}..."


# Stands for a value that was refused, since None is what JSON's null is read as.
REFUSED = object()


class Reader:
    """Reads one data file into entries, and into a graph for the shapes to check."""

    def __init__(self, ontology: Ontology, file: str) -> None:
        self.o, self.file = ontology, file
        self.context = "../" * file.count("/") + CONTEXT
        self.problems: list[str] = []

    def note(self, where: str, problem: str) -> None:
        self.problems.append(f"{self.file}: {where} {problem}")

    def refuse(self, where: str, problem: str) -> Any:
        self.note(where, problem)
        return REFUSED

    def read(self, written: bytes) -> list[Entry]:
        try:
            document = parse_json(written.decode("utf-8"))
        except (ValueError, RecursionError) as error:
            raise OntologyError(f"{self.file}: this isn't valid JSON: {error}") from error
        in_form = isinstance(document, JsonObject) and set(document) == {"@context", "@graph"} and not document.repeated
        if not in_form or document["@context"] != self.context or not isinstance(document["@graph"], list) or not document["@graph"]:
            raise OntologyError(f'{self.file}: must hold only "@context": "{self.context}" and "@graph" with a list of entries')
        read = [self.read_entry(node, f"@graph[{index}]") for index, node in enumerate(document["@graph"])]
        return [entry for entry in read if entry is not None]

    def read_entry(self, node: object, where: str) -> Entry | None:
        if not isinstance(node, JsonObject):
            return self.note(where, f"must be an object, not {shown(node)}")
        kind = expand(node.get("@type"))
        uri, cls = expand(node.get("@id")), self.o.classes.get(name_of(kind)) if kind else None
        if uri is None:
            return self.note(where, f"needs an @id written {PREFIX}Name, not {shown(node.get('@id'))}")
        if cls is None or cls.root not in ("Definition", "System"):
            return self.note(name_of(uri), f"has @type {shown(node.get('@type'))}, but only definitions and systems are written in data")
        return self.read_object(cls, node, uri, name_of(uri), ("@id", "@type"))

    def read_object(self, cls: Class, node: JsonObject, uri: URIRef, where: str, keywords: tuple[str, ...] = ()) -> Entry:
        """One object whose class is known. Missing fields are left for the shapes to find."""
        self.o.data.add((uri, RDF.type, cls.uri))
        for key in node.repeated:
            self.note(f"{where}.{key}", "is written twice")
        values = {}
        for key, written in node.items():
            described = cls.fields.get(key)
            if key.startswith("@"):
                if key not in keywords:
                    self.note(f"{where}.{key}", "isn't allowed here: only an entry has an @id and @type, and only a file a @context")
            elif described is None:
                self.note(f"{where}.{key}", f"is not a field of {cls.name}")
            else:
                value = self.read_field(described, written, uri, f"{where}.{key}")
                if value is not REFUSED:
                    values[key] = value
        return Entry(cls, uri, values)

    def read_field(self, f: Field, written: object, subject: URIRef, where: str) -> Any:
        if written is None:
            return self.refuse(where, "is null: leave the field out instead")
        if f.by_each:
            return self.read_table(f, written, subject, where)
        if not f.many:
            if isinstance(written, list):
                return self.refuse(where, "holds one value, not a list")
            return self.read_value(f, written, subject, URIRef(f"{subject}/{f.name}"), where)
        if not isinstance(written, list):
            return self.refuse(where, "is a list, even with one value in it")
        if not written:
            return self.refuse(where, "is an empty list: leave the field out instead")
        places = [(item, URIRef(f"{subject}/{f.name}/{index:04}"), f"{where}[{index}]") for index, item in enumerate(written)]
        values = [self.read_value(f, item, subject, uri, place) for item, uri, place in places]
        for index, value in enumerate(values):
            if isinstance(value, str) and value in values[:index]:
                self.note(f"{where}[{index}]", f"names {value} a second time")
        return tuple(value for value in values if value is not REFUSED)

    def read_table(self, f: Field, written: object, subject: URIRef, where: str) -> Any:
        """An object with a value for each of some choices."""
        if not isinstance(written, JsonObject):
            return self.refuse(where, f"must be an object with a value for each of {', '.join(f.by_each)}")
        for key in written.repeated:
            self.note(f"{where}.{key}", "is written twice")
        for key in written:
            if key not in f.by_each:
                self.note(f"{where}.{key}", f"is not one of {', '.join(f.by_each)}")
        missing = [key for key in f.by_each if key not in written]
        if missing:
            self.note(where, f"has no value for {', '.join(missing)}")
        places = {key: URIRef(f"{subject}/{f.name}/{key}") for key in f.by_each if key in written}
        table = {key: self.read_value(f, written[key], subject, uri, f"{where}.{key}") for key, uri in places.items()}
        return {key: value for key, value in table.items() if value is not REFUSED}

    def read_value(self, f: Field, written: object, subject: URIRef, inside: URIRef, where: str) -> Any:
        if written is None:
            return self.refuse(where, "is null: leave it out instead")
        value, node = getattr(self, f"_read_{f.kind}")(f, written, inside, where)
        if value is not REFUSED:
            self.o.data.add((subject, f.uri, node))
        return value

    def _read_number(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        # Not isinstance: to Python, true is an integer.
        if type(written) is not int and (type(written) is not float or f.range == "integer"):
            wanted = "a whole number" if f.range == "integer" else "a number"
            return self.refuse(where, f"must be {wanted}, not {shown(written)}"), None
        if not math.isfinite(written) if type(written) is float else abs(written) > LARGEST_INTEGER:
            return self.refuse(where, "is too large, or not a number at all"), None
        unit = f"{f.unit.name}, " if f.unit else ""
        if f.lowest is not None and written < f.lowest:
            return self.refuse(where, f"is {written:g} ({unit}so {f.more_means} with more of it), but the least is {f.lowest:g}"), None
        if f.highest is not None and written > f.highest:
            return self.refuse(where, f"is {written:g} ({unit}so {f.more_means} with more of it), but the most is {f.highest:g}"), None
        value = written if f.range == "integer" else float(written)
        return value, Literal(value)

    def _read_flag(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        if type(written) is not bool:
            return self.refuse(where, f"must be true or false, not {shown(written)}"), None
        return written, Literal(written)

    def _read_text(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        if not isinstance(written, str) or not written.strip():
            return self.refuse(where, f"must be text, not {shown(written)}"), None
        return written, Literal(written)

    def _read_choice(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        if not isinstance(written, str) or written not in f.choices:
            return self.refuse(where, f"must be one of {', '.join(f.choices)}, not {shown(written)}"), None
        return written, Literal(written, datatype=D[f.range])

    def _read_reference(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        uri = expand(written)
        if uri is None:
            return self.refuse(where, f"must name a {f.range}, written {PREFIX}Name, not {shown(written)}"), None
        return name_of(uri), uri

    def _read_class(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        uri = expand(written)
        known = {**self.o.classes, **self.o.entities}
        if uri is None or name_of(uri) not in known:
            return self.refuse(where, f"must name a class of the schema, not {shown(written)}"), None
        return name_of(uri), uri

    def _read_nested(self, f: Field, written: object, inside: URIRef, where: str) -> tuple[Any, Node | None]:
        if not isinstance(written, JsonObject):
            return self.refuse(where, f"must be an object with the fields of a {f.range}, not {shown(written)}"), None
        return self.read_object(self.o.classes[f.range], written, inside, where), inside


# ---- Loading ----


def data_context(schema: Graph) -> dict[str, Any]:
    """The JSON-LD context of the data files: what each key means, and the type of its value."""
    context: dict[str, Any] = {"@vocab": BASE, "dragon": BASE, "xsd": str(XSD)}
    for prop in schema.subjects(RDF.type, OWL.ObjectProperty):
        context[name_of(prop)] = {"@type": "@id"}
    for prop in schema.subjects(RDF.type, OWL.DatatypeProperty):
        held = schema.value(prop, RDFS.range)
        if schema.value(prop, D.byEach) is not None:
            context[name_of(prop)] = {"@container": "@index"}
        elif held is not None and held != XSD.string:
            context[name_of(prop)] = {"@type": f"{'dragon' if str(held).startswith(BASE) else 'xsd'}:{name_of(held)}"}
    return dict(sorted(context.items()))


@functools.lru_cache(maxsize=8)
def parse_turtle(files: tuple[tuple[str, str], ...]) -> Graph:
    """One graph of all the files, by name and text. Nothing changes it, so the same files needn't be read twice."""
    graph = Graph()
    for name, text in files:
        try:
            graph.parse(data=text, format="turtle")
        except Exception as error:  # rdflib raises whatever its parser happens to trip over
            raise OntologyError(f"{name}: this isn't valid Turtle: {error}") from error
    return graph


def text_of(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except UnicodeDecodeError as error:
        raise OntologyError(f"{path.name}: this isn't valid UTF-8: {error}") from error


def read_turtle(folder: Path, pattern: str = "**/*.ttl") -> Graph:
    return parse_turtle(tuple((path.name, text_of(path)) for path in sorted(folder.glob(pattern))))


def read_rules(o: Ontology, facts: Graph) -> None:
    def said(node: Node, annotation: URIRef) -> str:
        return str(facts.value(node, annotation) or "")

    def number(node: Node) -> int:
        written = said(node, D.number)
        return int(written) if written.isdigit() else 0

    o.rule_facts = facts
    for group in sorted(facts.subjects(RDF.type, D.RuleGroup), key=number):
        o.groups[name_of(group)] = (number(group), said(group, D.title), said(group, D.statement))
    for uri in facts.subjects(RDF.type, D.Rule):
        group = name_of(facts.value(uri, D.group) or "")
        levels, tests = (tuple(sorted(map(str, facts.objects(uri, said)))) for said in (D.enforcedBy, D.heldIn))
        rule = Rule(f"{group} {number(uri)}", uri, group, number(uri), said(uri, D.statement), said(uri, D.why) or None, levels, tests)
        o.rules[rule.label] = rule
    o.rules = dict(sorted(o.rules.items(), key=lambda item: (o.groups.get(item[1].group, (0,))[0], item[1].number)))


def load(root: Path) -> Ontology:
    """Loads everything under root/ontology."""
    folder = root / "ontology"
    o = Ontology(root, read_turtle(folder / "schema"), read_turtle(folder / "shapes"))
    read_rules(o, read_turtle(folder, "rules.ttl"))
    retired = folder / "retired.txt"
    lines = text_of(retired).splitlines() if retired.is_file() else []
    o.retired = tuple(line.strip() for line in lines if line.strip() and not line.startswith("#"))
    paths = sorted((folder / "data").rglob("*.jsonld"))
    if not paths:
        raise OntologyError(f"no data files in {folder / 'data'}")
    for path in paths:
        reader = Reader(o, path.relative_to(folder).as_posix())
        for entry in reader.read(path.read_bytes()):
            if entry.name in o.entries:
                reader.note(entry.name, f"is declared twice, here and in {o.files[entry.name]}")
                continue
            o.entries[entry.name] = entry
            o.files[entry.name] = reader.file
        o.load_problems += reader.problems
    in_order_of_their_numbers(o)
    return o


CREATURE_NUMBERS = "ontology/creature-numbers.txt"
EFFECT_NUMBERS = "ontology/effect-numbers.txt"
# What a creature can be. The numbers of each begin at 0.
ANIMALS = ("Creature", "Fish")
# What saves and messages know by a number, and the file in which the last build left the numbers.
NUMBERED = {CREATURE_NUMBERS: ANIMALS, EFFECT_NUMBERS: ("Effect",)}


def numbered_before(o: Ontology, file: str) -> list[str]:
    """The names in one of these files, in the order of their numbers."""
    path = o.root / file
    return [line.partition(" ")[2] for line in text_of(path).splitlines()] if path.is_file() else []


def in_order_of_their_numbers(o: Ontology) -> None:
    """New ones come after those that have a number already, whatever they and their files are called."""
    for file, sorts in NUMBERED.items():
        before = {name: number for number, name in enumerate(numbered_before(o, file))}
        for sort in sorts:
            for entry in sorted(o.all(sort), key=lambda entry: (before.get(entry.name, len(before)), entry.name)):
                del o.entries[entry.name]
                o.entries[entry.name] = entry
