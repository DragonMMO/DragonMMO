"""Checks `new system`, and that the whole example in AGENTS.md is true."""

from __future__ import annotations

import json
import re
import shlex
import subprocess
from pathlib import Path

import pytest
from conftest import Copy, real

from dragon_ontology import cli, scaffold
from dragon_ontology.cli import ROOT
from dragon_ontology.model import OntologyError, load


def wanted(name: str = "chill", **more) -> scaffold.Wanted:
    return scaffold.Wanted(name, "It is cold.", **({"writes": ["Needs"]} | more))


def put(copy: Copy, one: scaffold.Wanted) -> str:
    """Writes the files of a new system, and gives the Rust."""
    files = scaffold.system(load(copy.root), one)
    for path, text in files.items():
        path.write_text(text, encoding="utf-8", newline="\n")
    return files[copy.root / f"crates/sim/src/systems/{one.name}.rs"]


def example() -> tuple[dict[str, str], scaffold.Wanted]:
    """The files that AGENTS.md shows, by their paths, and the system that its command asks for."""
    text = (ROOT / "AGENTS.md").read_text(encoding="utf-8").partition("## A whole example")[2].partition("## Conventions")[0]
    files = dict(re.findall(r"`((?:ontology|crates)/[\w/]+\.(?:ttl|jsonld|rs))`[^\n]*:\n\n```\w+\n(.*?)```", text, re.DOTALL))
    command = next(line for line in text.splitlines() if line.startswith("uv run dragon-ontology new system "))
    return files, cli.wanted(cli.arguments(shlex.split(command)[3:]))


def test_a_new_system_is_in_its_place_and_the_build_knows_it(copy: Copy) -> None:
    put(copy, wanted(after="live", reads=["Body"], uses=["Diet"]))
    o = load(copy.root)
    names = [scaffold.system_name(system) for system in o.systems()]
    assert names[names.index("live") + 1] == "chill"
    assert [system["order"] for system in o.systems()] == list(range(1, len(names) + 1))
    assert copy.problems() == []


def test_nothing_else_in_the_data_changes(copy: Copy) -> None:
    before = json.loads((copy.root / scaffold.DATA).read_text(encoding="utf-8"))["@graph"]
    put(copy, wanted(after="live"))
    after = [node for node in json.loads((copy.root / scaffold.DATA).read_text(encoding="utf-8"))["@graph"] if "Chill" not in node["@id"]]
    for node in (*before, *after):
        del node["order"]
    assert before == after


def test_the_function_asks_for_what_the_entry_says(copy: Copy) -> None:
    text = put(
        copy,
        wanted(reads=["Body", "Clock", "Breed", "Id"], writes=["Needs", "Deeds"], uses=["Diet", "Habitat"], removes=["AnimalEntity"]),
    )
    flat = " ".join(text.split())
    for said in (
        "diet: Res<Diet>",
        "habitat: Res<Every<Habitat>>",
        "clock: Res<Clock>",
        "mut deeds: ResMut<Deeds>",
        "mut removes: Remover<AnimalEntity>",
        "mut all_dragon: Query<(&Body, &Id, &mut Needs)>",
        "all_animal: Query<&Breed>",
        "for (body, id, mut needs) in &mut all_dragon {",
        "for breed in &all_animal {",
        "use crate::births::Remover;",
        "use crate::Id;",
    ):
        assert said in flat, text


@pytest.mark.parametrize(
    ("one", "expected"),
    [
        (wanted("Chill"), "use small letters"),
        (wanted("loop"), "is a word of Rust"),
        (wanted("digest"), "there is a system digest already"),
        (wanted(after="lives"), "there is no system lives: there are obey"),
        (wanted(writes=["needs"]), "there is no state needs: did you mean Needs?"),
        (wanted(uses=["CameraFeel"]), "there is no definition for the simulation CameraFeel"),
        (wanted(spawns=["Animal"]), "there is no entity Animal"),
        (wanted(reads=["Needs"]), "say only that it is written"),
        (wanted(writes=[], reads=["Body"]), "a system that changes nothing does nothing"),
    ],
)
def test_what_can_not_work_is_refused(one: scaffold.Wanted, expected: str) -> None:
    with pytest.raises(OntologyError, match=re.escape(expected)):
        scaffold.system(real(), one)


def test_a_component_that_nobody_has_is_named(copy: Copy) -> None:
    """It looked for an entity that has it, forever."""
    copy.append("ontology/schema/state.ttl", 'dragon:Scars a owl:Class ; rdfs:subClassOf dragon:Component ; rdfs:comment "Old wounds." .')
    with pytest.raises(OntologyError, match="no entity has the component Scars: add it to dragon:has"):
        scaffold.system(load(copy.root), wanted(writes=["Scars"]))


def test_a_retired_name_stays_retired(copy: Copy) -> None:
    copy.append("ontology/retired.txt", "System_Chill")
    with pytest.raises(OntologyError, match="was retired"):
        scaffold.system(load(copy.root), wanted())


def test_nothing_is_written_if_it_is_refused(copy: Copy, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(cli, "ROOT", copy.root)
    before = (copy.root / scaffold.DATA).read_bytes()
    assert cli.begin(wanted("digest")) == 1
    assert "nothing was written" in capsys.readouterr().err and (copy.root / scaffold.DATA).read_bytes() == before


def test_a_number_without_code_waits_only_for_a_new_system(
    copy: Copy, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setattr(cli, "ROOT", copy.root)
    monkeypatch.setattr(cli, "try_contracts", lambda files: None)
    files, one = example()
    for path, text in files.items():
        if path.startswith("ontology/"):
            (copy.root / path).write_text(text, encoding="utf-8", newline="\n")
    assert cli.begin(one) == 0
    assert "[TODO] nothing in the code reads Chill.chillMinutes" in capsys.readouterr().out
    assert "chill_minutes" in (copy.root / "crates/defs/src/generated.rs").read_text(encoding="utf-8")
    assert cli.build(check_only=True) == 1
    assert "nothing in the code reads Chill.chillMinutes" in capsys.readouterr().err


def test_the_whole_example_in_agents_md_is_true(copy: Copy) -> None:
    files, one = example()
    assert [Path(path).suffix for path in files] == [".ttl", ".ttl", ".jsonld", ".rs"]
    for path, text in files.items():
        if path.startswith("ontology/"):
            (copy.root / path).write_text(text, encoding="utf-8", newline="\n")
    begun = put(copy, one)
    # The example says that the command made all but the inside of the loop.
    code = files[f"crates/sim/src/systems/{one.name}.rs"]
    head = next(line for line in begun.splitlines() if line.startswith("pub(crate) fn run"))
    assert head in code and next(line for line in begun.splitlines() if line.startswith("    for ")) in code
    (copy.root / f"crates/sim/src/systems/{one.name}.rs").write_text(code, encoding="utf-8", newline="\n")
    assert copy.problems() == []
    done = subprocess.run(["rustfmt", "--check", "--config-path", str(ROOT)], input=code.encode(), capture_output=True)
    assert done.returncode == 0, done.stdout.decode()


def test_the_skills_name_what_there_is() -> None:
    """They only point to AGENTS.md, so its headings have to be there."""
    guide = (ROOT / "AGENTS.md").read_text(encoding="utf-8")
    skills = sorted((ROOT / ".claude/skills").glob("*/SKILL.md"))
    assert [path.parent.name for path in skills] == ["add-number", "add-system"]
    for path in skills:
        text = path.read_text(encoding="utf-8")
        assert text.startswith(f"---\nname: {path.parent.name}\ndescription: ")
        for heading in ("Ontology first", "A whole example", "Where to make a change", "Before you send it"):
            assert heading not in text or f"## {heading}" in guide, heading
        assert (path.parent / "../../../AGENTS.md").resolve() == ROOT / "AGENTS.md"
    assert (ROOT / "CLAUDE.md").read_text(encoding="utf-8").strip() == "@AGENTS.md"
