"""Checks that the schema, the shapes, the data, the systems and the rules agree with one another."""

from __future__ import annotations

import re
from collections.abc import Iterator

from pyshacl import validate as shacl_validate
from rdflib import OWL, RDF, RDFS, SH, XSD, BNode, Literal, URIRef
from rdflib.collection import Collection

from .code import tokens
from .model import ENFORCERS, D, Entry, Field, Ontology, enforces, label_of, name_of, with_rule
from .rust import definitions, save_layout, save_version

SCALARS = {XSD.string, XSD.integer, XSD.double, XSD.boolean}
RESTS = ("Unit", "RustType", "Rule", "RuleGroup")
LAYOUT = "ontology/save-layout.txt"


def check_input(o: Ontology) -> list[str]:
    """What the loader refused."""
    return o.load_problems


# ---- The schema ----


def vocabulary(o: Ontology) -> list[URIRef]:
    return sorted({s for s in o.schema.subjects(RDF.type, None) if isinstance(s, URIRef) and str(s).startswith(str(D))}, key=str)


def check_vocabulary(o: Ontology) -> list[str]:
    """Everything is explained and declared, and each property says what it is on and what it holds."""
    problems = [f"{name_of(term)} has no rdfs:comment" for term in vocabulary(o) if not o.comment(term)]
    # Two files may have used the same name for two things. Then each would get the words of the other.
    once = (RDFS.comment, RDFS.domain, RDFS.range, D.unit, D.moreMeans, D.defaultsTo)
    problems += [
        f"{name_of(term)} is described twice: give one of the two another name"
        for term in vocabulary(o)
        if any(len(set(o.schema.objects(term, what))) > 1 for what in once)
    ]
    declared = set(vocabulary(o))
    for graph, where in ((o.schema, "schema"), (o.shapes, "shapes"), (o.rule_facts, "rules.ttl")):
        used = {p for p in graph.predicates() if str(p).startswith(str(D))}
        problems += [f"{name_of(p)} is used in {where} but declared nowhere" for p in sorted(used - declared, key=str)]
    for prop in o.properties():
        name, held = name_of(prop), list(o.schema.objects(prop, RDFS.range))
        if not o.domain(prop):
            problems.append(f"property {name} has no rdfs:domain")
        problems += [f"property {name} is on {name_of(d)}, which is not a class" for d in o.domain(prop) if d not in declared]
        if len(held) != 1:
            problems.append(f"property {name} needs exactly one rdfs:range")
        elif held[0] not in SCALARS | {OWL.Class} | declared:
            problems.append(f"property {name} has range {name_of(held[0])}, which the build doesn't know")
        else:
            plain = held[0] in SCALARS or (held[0], RDF.type, RDFS.Datatype) in o.schema
            if plain != ((prop, RDF.type, OWL.DatatypeProperty) in o.schema):
                problems.append(f"property {name} is the wrong kind: only text, numbers, flags and choices are DatatypeProperties")
    return problems


@enforces("Ontology 4", by="Schema")
def check_roots(o: Ontology) -> list[str]:
    """What is fixed, what changes and what changes it never mix: no class descends from two of the roots."""
    problems = []
    listed = [o.schema.value(node, OWL.members) for node in o.schema.subjects(RDF.type, OWL.AllDisjointClasses)]
    roots = {D[root] for root in ("Definition", "Part", "Entity", "Component", "WorldState", "System")}
    if not any(roots <= set(Collection(o.schema, members)) for members in listed if members is not None):
        problems.append("the schema must say that its roots are owl:AllDisjointClasses")
    for cls in sorted(o.schema.subjects(RDF.type, OWL.Class), key=str):
        if not isinstance(cls, URIRef):
            continue
        above = sorted(name_of(root) for root in o.ancestors(cls) & roots)
        if len(above) > 1:
            problems.append(f"class {name_of(cls)} is both a {above[0]} and a {above[1]}")
        if not above and name_of(cls) not in RESTS:
            problems.append(f"class {name_of(cls)} is no kind of {', '.join(sorted(name_of(root) for root in roots))}")
    return problems


@enforces("Ontology 1", by="Schema")
def check_numbers(o: Ontology) -> list[str]:
    """Every number has a unit and says what more of it means, and nothing else does."""
    problems = []
    for prop in o.properties():
        name = name_of(prop)
        is_number = o.schema.value(prop, RDFS.range) in (XSD.integer, XSD.double)
        unit = o.schema.value(prop, D.unit)
        if is_number and (unit is None or name_of(unit) not in o.units):
            problems.append(f"property {name} holds a number, so it needs a dragon:unit")
        if is_number and not o.schema.value(prop, D.moreMeans):
            problems.append(f"property {name} holds a number, so it must say in dragon:moreMeans what happens with more of it")
        if not is_number and unit is not None:
            problems.append(f"property {name} holds no number, so it can't have a dragon:unit")
    return problems


@enforces("Ontology 2")
def check_ranges(o: Ontology) -> list[str]:
    """Every number in a definition has a least and a most, from its shape or its unit, for the tune panel and for typing errors."""
    problems = []
    for cls in o.of_root("Definition", "Part"):
        for f in cls.fields.values():
            if f.kind != "number":
                continue
            if f.lowest is None or f.highest is None:
                problems.append(f"{cls.name}.{f.name} needs sh:minInclusive and sh:maxInclusive in its shape")
            elif f.range == "integer" and f.lowest < 0:
                problems.append(f"{cls.name}.{f.name} is a whole number, and those are never below 0 in Rust")
            elif f.lowest >= f.highest:
                problems.append(f"{cls.name}.{f.name} has nothing between its least and its most")
            elif f.unit and f.unit.lowest is not None and f.lowest < f.unit.lowest:
                problems.append(f"{cls.name}.{f.name} may be {f.lowest:g} in its shape, but {f.unit.name} is never below {f.unit.lowest:g}")
            elif f.unit and f.unit.highest is not None and f.highest > f.unit.highest:
                problems.append(
                    f"{cls.name}.{f.name} may be {f.highest:g} in its shape, but {f.unit.name} is never above {f.unit.highest:g}"
                )
    return problems


def check_choices(o: Ontology) -> list[str]:
    """Each list of choices is written once, in the schema, and something uses it."""
    problems = [
        f"the shape of {name_of(o.shapes.value(s, SH.path) or s)} writes its own choices with sh:in"
        for s in o.shapes.subjects(SH["in"], None)
    ]
    used = {o.schema.value(prop, RDFS.range) for prop in o.properties()} | set(o.schema.objects(None, D.byEach)) | {D.Enforcement}
    used |= o.lists_with_entries_for_the_build()
    for listed in sorted(o.schema.subjects(RDF.type, RDFS.Datatype), key=str):
        names = o.choices(listed)
        if not names or len(set(names)) != len(names):
            problems.append(f"{name_of(listed)} needs an owl:oneOf with at least one name, and none twice")
        if listed not in used:
            problems.append(f"no property has {name_of(listed)} as its range")
    return problems


def check_fields_and_shapes(o: Ontology) -> list[str]:
    """Each class has one closed shape that lists exactly the fields that the schema gives it, with the same ranges."""
    problems = []
    for cls in o.of_root("Definition", "Part", "System"):
        shapes = o.field_shapes(cls.uri)
        if len(shapes) != 1:
            problems.append(f"{cls.name} needs one shape with its fields, and has {len(shapes)}")
            continue
        if o.shapes.value(shapes[0], SH.closed) != Literal(True):
            problems.append(f"the shape of {cls.name} must be sh:closed, or a misspelled field would pass")
        in_shape, in_schema = o.shape_fields(cls.uri), {f.uri for f in cls.fields.values()}
        problems += [f"{cls.name}.{name_of(p)} is in the schema but not in its shape" for p in sorted(in_schema - set(in_shape), key=str)]
        problems += [f"{cls.name}.{name_of(p)} is in its shape but not in the schema" for p in sorted(set(in_shape) - in_schema, key=str)]
        for prop, shape in in_shape.items():
            limits = [*o.shapes.objects(shape, SH.datatype), *o.shapes.objects(shape, SH["class"])]
            held = o.schema.value(prop, RDFS.range)
            if held == OWL.Class:
                continue
            if len(limits) != 1:
                problems.append(f"{cls.name}.{name_of(prop)} needs exactly one sh:datatype or sh:class in its shape")
            elif limits[0] != held:
                problems.append(f"{cls.name}.{name_of(prop)} is a {name_of(limits[0])} in its shape but not in the schema")
        listed = {name_of(p) for p in o._list(cls.uri, D.fields)}
        shared = {"summary", "keptFor"}
        for name in sorted(listed ^ (set(cls.fields) - shared)):
            problems.append(f"{cls.name} must list {name} in dragon:fields exactly if it has that field")
    for shape, cls in sorted(o.shapes.subject_objects(SH.targetClass), key=str):
        if name_of(cls) not in o.classes:
            problems.append(f"{name_of(shape)} is for {name_of(cls)}, which is abstract or doesn't exist")
    return problems


def check_defaults(o: Ontology) -> list[str]:
    """A field with a default can be left out, and its default is a value that it could have."""
    problems = []
    for cls in o.classes.values():
        for f in (f for f in cls.fields.values() if f.default is not None):
            whole = type(f.default) is int
            number = whole or (type(f.default) is float and f.range != "integer")
            fits = {"flag": type(f.default) is bool, "choice": f.default in f.choices, "number": number}
            too_low = f.kind == "number" and number and f.lowest is not None and f.default < f.lowest
            too_high = f.kind == "number" and number and f.highest is not None and f.default > f.highest
            if not fits.get(f.kind, False) or too_low or too_high:
                problems.append(f"{cls.name}.{f.name} can't default to {f.default}")
            if f.required:
                problems.append(f"{cls.name}.{f.name} has a default, so its shape can't ask for it")
    return problems


# ---- Rules ----


def check_rules(o: Ontology) -> list[str]:
    """Every rule is held by what it says holds it, and nothing claims to hold a rule that there isn't."""
    problems = []
    levels, enforcers = o.choices(D.Enforcement), [*ENFORCERS, *o.shape_enforcers()]
    if len(o.rules) != len(set(o.rule_facts.subjects(RDF.type, D.Rule))):
        problems.append("two rules have the same group and number")
    for rule in o.rules.values():
        if rule.group not in o.groups or not rule.number or not rule.statement:
            problems.append(f"rule {name_of(rule.uri)} needs a group, a number and a statement")
        if not rule.enforced_by:
            problems.append(f"rule {rule.label} must say in enforcedBy what holds it, even if that is only Review")
        for level in rule.enforced_by:
            if level not in levels:
                problems.append(f"rule {rule.label} is enforcedBy {level}, which is not one of {', '.join(levels)}")
            elif level in ("Schema", "Shape", "Check") and not any((e.rule, e.by) == (rule.label, level) for e in enforcers):
                problems.append(f"rule {rule.label} says a {level} holds it, but none names it")
        if ("Test" in rule.enforced_by) != bool(rule.held_in):
            problems.append(f"rule {rule.label} must name its tests in heldIn exactly if a Test holds it")
        for test in rule.held_in:
            file, _, name = test.partition("::")
            path = o.root / file
            # Without comments and strings, so that a test that is only written about doesn't count.
            code = tokens(path.read_text(encoding="utf-8"))[0] if path.is_file() else ""
            found = re.search(rf"((?:#\[[^\]]*\]\s*)+)fn {re.escape(name)}\(", code)
            if not found or "#[test]" not in found[1]:
                problems.append(f"rule {rule.label} is heldIn {test}, but there is no such test")
            elif "#[ignore" in found[1]:
                problems.append(f"rule {rule.label} is heldIn {test}, but that test is ignored")
    for shape in sorted(set(o.shapes.subjects(D.enforces, None)), key=str):
        if o.shapes.value(shape, SH.targetClass) is None:
            problems.append(f"{name_of(shape)} holds a rule but has no sh:targetClass, so it would never look at anything")
    for e in enforcers:
        rule = o.rules.get(e.rule)
        if rule is None:
            problems.append(f"{e.name} enforces {e.rule}, which is not a rule")
        elif e.by not in rule.enforced_by:
            problems.append(f"{e.name} holds rule {e.rule} as a {e.by}, but the rule doesn't say so in enforcedBy")
    return sorted(set(problems))


# ---- Entries ----


def check_names(o: Ontology) -> list[str]:
    """Every entry is named for its class, what there is once is there once, and nothing gets a name that was retired."""
    problems = []
    prefixes = {c.name: c.prefix for c in o.of_root("Definition", "System")}
    problems += [f"class {name} has entries, so it needs an idPrefix" for name, prefix in prefixes.items() if not prefix]
    if len(set(prefixes.values())) != len(prefixes):
        problems.append("two classes share an idPrefix")
    for cls in o.of_root("Definition"):
        count = len(o.all(cls.name))
        if cls.single and count != 1:
            problems.append(f"there must be exactly one {cls.name}, and there are {count}")
        elif not count:
            problems.append(f"there is no {cls.name}, so its class has no use")
    for name, entry in o.entries.items():
        prefix = prefixes[entry.cls.name]
        wanted = f"{prefix}" if entry.cls.single else f"{prefix}_<PascalCase>"
        if not re.fullmatch(rf"{prefix}" if entry.cls.single else rf"{prefix}_[A-Z0-9][A-Za-z0-9]*", name):
            problems.append(f"{o.at(name)} must be named dragon:{wanted}")
    for cls in o.of_root("Definition"):
        each = o.schema.value(cls.uri, D.oneForEach)
        if each is not None:
            wanted, found = o.choices(each), tuple(entry.name.removeprefix(f"{cls.prefix}_") for entry in o.all(cls.name))
            if wanted != found:
                problems.append(
                    f"there must be one {cls.name} for each of {', '.join(wanted)}, in that order, and there are {', '.join(found)}"
                )
    problems += [f"{o.at(name)} was retired, so its name can't be used again" for name in o.retired if name in o.entries]
    return problems


def references(entry: Entry) -> Iterator[tuple[Entry, Field, str]]:
    for part in entry.walk():
        for f in part.cls.fields.values():
            if f.kind == "reference":
                value = part[f.name]
                yield from ((part, f, name) for name in (value if isinstance(value, tuple) else (value,)) if name)


def check_references(o: Ontology) -> list[str]:
    """Whatever names an entry names one that there is, and of the right class."""
    problems = []
    for entry in o.entries.values():
        for part, f, name in references(entry):
            other = o.entries.get(name)
            if other is None:
                problems.append(f"{o.at(part.label)}.{f.name} names {name}, which there isn't")
            elif D[f.range] not in o.ancestors(other.cls.uri):
                problems.append(f"{o.at(part.label)}.{f.name} names {name}, which is a {other.cls.name} and not a {f.range}")
    return problems


def check_shapes(o: Ontology) -> list[str]:
    """What the shapes refuse, each with the rule that its shape holds.

    Without RDFS inference, on purpose: a range would type whatever a property points at, and every sh:class would be true.
    """
    _, results, _ = shacl_validate(o.data, shacl_graph=o.shapes, ont_graph=o.schema, inference="none", advanced=True)
    problems = set()
    for result in results.subjects(RDF.type, SH.ValidationResult):
        # A rule about several fields has its words and its name on the outer shape, but the result names the inner one.
        shape = results.value(result, SH.sourceShape)
        outer = o.shapes.value(None, SH.property, shape) if isinstance(shape, BNode) else None
        shape = outer if outer is not None and o.shapes.value(outer, SH.closed) is None else shape
        rule = o.shapes.value(shape, D.enforces)
        said = o.shapes.value(shape, SH.message) or results.value(result, SH.resultMessage)
        focus = label_of(results.value(result, SH.focusNode))
        path, value = results.value(result, SH.resultPath), results.value(result, SH.value)
        where = f"{focus}.{name_of(path)}" if isinstance(path, URIRef) else focus
        got = f" (got {label_of(value)})" if value is not None and label_of(value) != focus else ""
        problem = f"{o.at(where)}: {said}{got}"
        problems.add(with_rule(problem, o.rule_label(rule)) if rule is not None else problem)
    return sorted(problems)


# ---- State ----


def check_components(o: Ontology) -> list[str]:
    """State holds what Rust can hold, belongs to an entity or a world, and says why when the ontology can't look inside."""
    problems = []
    owned = {name for entity in o.entities.values() for name in [*entity.has, *entity.may_have]}
    for entity in o.entities.values():
        for name in [*entity.has, *entity.may_have]:
            if name not in o.classes or o.classes[name].root != "Component":
                problems.append(f"{entity.name} has {name}, which is not a component")
    for cls in o.of_root("Component", "WorldState"):
        if cls.root == "Component" and cls.name not in owned:
            problems.append(f"no entity has the component {cls.name}")
        if cls.hand_written and (cls.fields or not cls.because):
            problems.append(f"{cls.name} is written by hand, so it needs dragon:because and can't have fields here")
        if not cls.hand_written and not cls.fields:
            problems.append(f"{cls.name} has no fields")
        for f in cls.fields.values():
            if f.kind not in ("rust", "number", "flag"):
                problems.append(f"{cls.name}.{f.name} holds a {f.range}, but state holds numbers, flags and types of Rust")
            if f.kind == "rust" and not o.rust_types[f.range].path:
                problems.append(f"{f.range} needs a dragon:rustPath")
    return problems


def check_systems(o: Ontology) -> list[str]:
    """Each system says what it touches, once, and nothing changes what is fixed."""
    problems = []
    seen: dict[object, str] = {}
    exclusive = [s.name for s in o.systems() if s["exclusiveBecause"]]
    if len(exclusive) > 1:
        problems.append(f"{' and '.join(exclusive)} are exclusive, but only one may be, because nobody can measure what they touch")
    state = {c.name for c in o.of_root("Component", "WorldState")}
    fixed = {c.name for c in definitions(o, client=False)}
    for system in o.systems():
        where = o.at(system.name)
        for key in ("order", "sourceFile"):
            if (key, system[key]) in seen:
                problems.append(f"{where} and {seen[key, system[key]]} have the same {key}, {system[key]}")
            seen[key, system[key]] = system.name
        for key in ("reads", "writes", "onlyWith", "onlyWithout"):
            problems += [
                f"{where} {key} {name}, which is not a component or a state of the world" for name in system[key] if name not in state
            ]
        for name in system["uses"]:
            if name not in fixed:
                problems.append(f"{where} uses {name}, which is not a definition that the simulation gets")
        for key in ("spawns", "removes"):
            problems += [f"{where} {key} {name}, which is not an entity" for name in system[key] if name not in o.entities]
        for name in sorted(set(system["reads"]) & set(system["writes"])):
            problems.append(f"{where} lists {name} as read and written; writing it includes reading it")
    return problems


@enforces("Systems 3")
def check_writers(o: Ontology) -> list[str]:
    """Whatever changes is changed by one system, or says why there are more. What nothing changes or reads has no use."""
    problems = []
    for cls in o.of_root("Component", "WorldState"):
        writers = [s.name for s in o.systems() if cls.name in s["writes"] and not s["exclusiveBecause"]]
        if len(writers) > 1 and not cls.writers_because:
            problems.append(f"{', '.join(writers)} all change {cls.name}, so it must say why in dragon:writersBecause")
        if len(writers) < 2 and cls.writers_because:
            problems.append(f"{cls.name} explains why several systems change it, but {'only ' + writers[0] if writers else 'none'} does")
        used = any(cls.name in [*s["reads"], *s["writes"], *s["onlyWith"], *s["onlyWithout"]] for s in o.systems())
        if used == bool(o._said(cls.uri, D.usedBesides)):
            wrong = "so dragon:usedBesides is for nothing" if used else "so it must say in dragon:usedBesides who does"
            problems.append(f"{'a' if used else 'no'} system touches {cls.name}, {wrong}")
    return problems


@enforces("Saves 1")
def check_save_layout(o: Ontology) -> list[str]:
    """When what a save holds changes, its version goes up. The file with the last layout is written by the build."""
    path = o.root / LAYOUT
    if not o.one("SaveFormat"):
        return []
    if not path.is_file():
        return [f"{LAYOUT} is missing, and only it says what the last saves held: get it back from Git"]
    version, _, before = path.read_text(encoding="utf-8").partition("\n")
    now = save_version(o)
    if before == save_layout(o):
        return []
    if now > int(version):
        return []
    changed = sorted(set(before.splitlines()) ^ set(save_layout(o).splitlines()))
    what = changed[0] if changed else "the same in another order"
    return [f"a save holds something else than before ({what}), so SaveFormat.saveVersion must be more than {version}"]


CHECKS = [
    ("Input", [check_input]),
    (
        "Schema",
        [check_vocabulary, check_roots, check_numbers, check_ranges, check_choices, check_fields_and_shapes, check_defaults, check_rules],
    ),
    ("Entries", [check_names, check_references, check_shapes]),
    ("State", [check_components, check_systems, check_writers, check_save_layout]),
]
