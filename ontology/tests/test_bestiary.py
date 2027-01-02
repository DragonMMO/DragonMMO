"""Checks the page docs/site/bestiary.html: that every creature is on it with its numbers, and that it is safe."""

from __future__ import annotations

import re
from html import unescape
from pathlib import Path

from conftest import Copy, real

from dragon_ontology import bestiary
from dragon_ontology.cli import ROOT
from dragon_ontology.model import load


def page(root: Path) -> str:
    return bestiary.generate(load(root))[bestiary.BESTIARY]


def card(text: str, name: str) -> str:
    found = re.search(rf'<article id="{name}">.*?</article>', text, re.DOTALL)
    assert found, f"{name} isn't there"
    return unescape(re.sub(r"<[^>]+>", " ", found[0]))


def test_every_creature_is_there_with_all_that_it_has() -> None:
    o, text = real(), page(ROOT)
    for creature in o.all("Creature"):
        said = card(text, creature["creatureName"])
        assert creature["summary"] in said
        for form in creature["forms"]:
            assert form["form"] in said and f"{form['weighs']:.0f} kg" in said
        for region, one in bestiary.homes_of(o, creature):
            assert f"{bestiary.words(region)}, {bestiary.percent(one['density'])}" in said and region["summary"] in said
        assert o.entries[creature["habitat"]]["summary"] in said
    for fish in o.all("Fish"):
        said = card(text, fish["creatureName"])
        assert fish["summary"] in said and o.entries[fish["likesWater"]]["summary"] in said
        for region, _ in bestiary.waters_of(o, fish):
            assert region["summary"] in said
    assert text.count("<article") == len(o.all("Creature")) + len(o.all("Fish")) == text.count('<td data-by="') // 6


def test_regions_show_what_they_have_and_what_they_lack() -> None:
    table = re.search(r'<table id="regions">.*?</table>', page(ROOT), re.DOTALL)
    assert table
    rows = re.findall(r"<tr><th>([^<]+)</th>(.*?)</tr>", table[0].split("<tbody>")[1], re.DOTALL)
    assert [name for name, _ in rows] == [bestiary.words(region) for region in real().all("Region")]
    assert "sheep</a> 25%" in dict(rows)["Plateau"] and "–" in dict(rows)["Plateau"]
    assert "deer" in dict(rows)["East"] and "sheep" not in dict(rows)["East"]
    assert "trout" in dict(rows)["Lake"] and "trout" not in dict(rows)["East"]


def test_what_is_luck_has_no_numbers() -> None:
    """How many there are in the world is different in each one. How large a herd can be belongs to the creature."""
    text = page(ROOT)
    assert "in the world" not in text.lower()
    assert "6 to 12" in card(text, "sheep") and "shoals of 8 to 16" in card(text, "trout")
    row = re.search(r'<tr><td data-by="sheep">.*?</tr>', text)
    assert row and ">3 to 25%</td>" in row[0]


def test_it_says_how_filling_and_how_fast_they_are() -> None:
    o = real()
    adult = o.entry("DragonAge_Adult")
    # As many well done ewes fill an adult as the balance runs say of raw ones, by how much better they are then.
    target = o.entry("BalanceTarget_MealsToFillAdult")
    ewes = o.one("Diet")["toastedIsWorth"] / bestiary.fills(o, 70.0, adult)
    assert target["least"] <= ewes <= target["most"]
    assert bestiary.chase(9.5, 10.5) == "is caught, 1 m/s slower"
    assert bestiary.chase(20.0, 15.0) == "gets away from it, 5 m/s faster"


def test_what_a_creature_lacks_is_told(copy: Copy) -> None:
    copy.bring("art/sheep/model.json", "art/deer/model.json", "docs/site/creatures/sheep.jpg")
    assert bestiary.lacks(load(copy.root), load(copy.root).entry("Creature_Sheep")) == []
    copy.edit("ontology/data/creatures/sheep.jsonld", '"call": "sheep/lamb"', '"call": "deer/fawn"')
    o = load(copy.root)
    assert bestiary.lacks(o, o.entry("Creature_Sheep")) == ["a voice of its own, because it has that of the deer"]
    deer = bestiary.lacks(o, o.entry("Creature_Deer"))
    assert {"female form", "young ones", "a voice", "a picture"} <= set(deer)
    assert "a picture" in card(page(copy.root), "deer")


def test_nothing_in_the_data_breaks_out(copy: Copy) -> None:
    evil = "</p><script>alert(1)</script> @@ROWS@@"
    copy.edit("ontology/data/creatures/deer.jsonld", '"summary": "', f'"summary": "{evil}')
    text = page(copy.root)
    assert evil in card(text, "deer")
    assert text.count("<script>") == 1


def test_it_loads_only_its_pictures() -> None:
    text = page(ROOT)
    assert set(re.findall(r'src="([^"]+)"', text)) <= {
        f"creatures/{c['creatureName']}.jpg" for c in [*real().all("Creature"), *real().all("Fish")]
    }
    assert not re.search(r"\bfetch\(|XMLHttpRequest|\bimport\b|@import|url\(|WebSocket|innerHTML|insertAdjacentHTML|\beval\(", text)
    assert "default-src 'none'" in text
