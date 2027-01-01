"""Checks the page docs/site/index.html: that all of the ontology is in it, and that it is safe and loads nothing."""

from __future__ import annotations

import json
import re
from html.parser import HTMLParser

import pytest
from conftest import Copy, real

from dragon_ontology import site
from dragon_ontology.cli import ROOT
from dragon_ontology.model import load


class Page(HTMLParser):
    """What a browser makes of the page: the tags, and the text of each script."""

    def __init__(self, text: str) -> None:
        super().__init__()
        self.tags: list[tuple[str, dict[str, str | None]]] = []
        self.scripts: list[str] = []
        self.feed(text)
        self.close()

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.tags.append((tag, dict(attrs)))
        if tag == "script":
            self.scripts.append("")

    def handle_data(self, data: str) -> None:
        if self.lasttag == "script" and self.cdata_elem == "script":
            self.scripts[-1] += data

    @property
    def facts(self) -> dict:
        return json.loads(self.scripts[0])


@pytest.fixture(scope="module")
def text() -> str:
    return site.generate(real())[site.SITE]


@pytest.fixture(scope="module")
def facts(text: str) -> dict:
    return Page(text).facts


def names(listed: list[dict]) -> list[str]:
    return [one["name"] for one in listed]


def test_everything_is_on_the_page(facts: dict) -> None:
    o = real()
    assert names(facts["classes"]) == [cls.name for cls in o.classes.values() if cls.root != "System"]
    assert names(facts["entries"]) == [entry.name for entry in o.entries.values() if entry.cls.root == "Definition"]
    assert names(facts["systems"]) == [system.name for system in o.systems()]
    assert names(facts["entities"]) == list(o.entities)
    assert names(facts["units"]) == list(o.units)
    assert [rule["label"] for rule in facts["rules"]] == list(o.rules)
    assert all(rule["held"] for rule in facts["rules"])
    paths = {file["path"] for file in facts["files"]}
    assert {system["file"] for system in facts["systems"]} | {entry["file"] for entry in facts["entries"]} <= paths


def test_every_field_says_what_the_ontology_says(facts: dict) -> None:
    o = real()
    for cls in facts["classes"]:
        fields = {name: f for name, f in o.classes[cls["name"]].fields.items() if name not in site.ASIDE}
        assert names(cls["fields"] if "fields" in cls else []) == list(fields)
        for said in cls.get("fields", []):
            f = fields[said["name"]]
            assert said["help"] == f.comment
            assert (said.get("lowest"), said.get("highest"), said.get("default")) == (f.lowest, f.highest, f.default)
            assert (said.get("unit"), said.get("more")) == (f.unit.name if f.unit else None, f.more_means)
    diet = next(entry for entry in facts["entries"] if entry["name"] == "TheDiet")
    assert diet["values"]["rawIsWorth"] == o.entry("TheDiet")["rawIsWorth"]


def test_what_systems_touch_is_in_the_graph(facts: dict) -> None:
    edges = {tuple(edge) for edge in facts["edges"]}
    for system in real().systems():
        for key, how in site.TOUCHES.items():
            assert {(system.name, how, name) for name in system[key]} <= edges
    assert {("DragonEntity", "has", "Body"), ("DragonEntity", "may have", "Pilot"), ("NewDragon", "refers to", "Place")} <= edges
    known = {one["name"] for key in ("classes", "systems", "entities") for one in facts[key]}
    assert {name for who, _, whom in edges for name in (who, whom)} <= known


def test_it_says_where_everything_runs(facts: dict) -> None:
    sides = {one["name"] for one in facts["sides"]}
    for listed in ("systems", "entities", "files"):
        assert all(one["side"] in sides for one in facts[listed]), listed
    assert all(one.get("side") in sides for one in facts["classes"] if one["root"] != "Part")
    assert {one["side"] for one in facts["systems"]} == {"server"}


def test_what_is_unused_or_planned_is_told(copy: Copy) -> None:
    copy.set("TheSoundMix", keptFor="A later mixer.")
    copy.edit("crates/sim/src/systems/live.rs", "diet.fire_dries", "diet.water_dries")
    copy.set("Ability_Fireball", planned="Somebody has to write it first.")
    copy.edit("crates/client/src/main.rs", "AbilityName::Fireball => self.charges = down,", "")
    said = site.facts(load(copy.root))
    assert said["planned"] == ["Ability_Fireball"]
    assert [entry["name"] for entry in said["entries"] if entry.get("keptFor")] == ["TheSoundMix"]
    assert any("Diet.fireDries" in problem for problem in said["unused"])
    assert site.facts(real())["unused"] == []


def test_it_loads_nothing(text: str) -> None:
    page = Page(text)
    for tag, how in page.tags:
        assert "src" not in how and "srcset" not in how, tag
        assert tag in ("a", "link") or "href" not in how, tag
        assert tag != "link" or how["href"] == "data:,"
        assert tag not in ("iframe", "object", "embed", "base", "img")
    template = site.TEMPLATE.read_text(encoding="utf-8")
    assert not re.search(r"\bfetch\(|XMLHttpRequest|\bimport\b|@import|url\(|WebSocket|sendBeacon", template)
    assert "default-src 'none'" in template


def test_facts_become_text_and_never_html() -> None:
    template = site.TEMPLATE.read_text(encoding="utf-8")
    assert not re.search(r"innerHTML|outerHTML|insertAdjacentHTML|document\.write|\beval\(|new Function|DOMParser|setHTML", template)
    assert template.count(site.MARK) == 1


@pytest.mark.parametrize("evil", ["</script><script>alert(1)</script>", "<!--<script>", "</SCRIPT >", site.MARK, 'a "quote" \\ and \u2028'])
def test_nothing_in_the_data_breaks_out(copy: Copy, evil: str) -> None:
    copy.set("TheDiet", summary=evil)
    said = site.facts(load(copy.root))
    page = Page(site.page(said))
    assert len(page.scripts) == 2
    assert next(entry for entry in page.facts["entries"] if entry["name"] == "TheDiet")["summary"] == evil
    assert "<" not in page.scripts[0]


def test_the_same_ontology_gives_the_same_bytes(text: str) -> None:
    assert site.generate(load(ROOT))[site.SITE] == text
    assert "\r" not in text
