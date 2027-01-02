"""Writes docs/site/bestiary.html: every creature with its picture and its numbers, and what it still lacks.

It is for whoever designs the game. The page is `bestiary_template.html` with the creatures in it as plain HTML, so it also
works without scripts. The pictures beside it, in docs/site/creatures, come from `tools creature`.
"""

from __future__ import annotations

import json
import re
from collections import Counter
from collections.abc import Callable
from html import escape
from pathlib import Path
from typing import Any

from .model import Entry, Ontology

BESTIARY = "docs/site/bestiary.html"
PICTURES = "docs/site/creatures"
TEMPLATE = Path(__file__).with_name("bestiary_template.html")
# Where the template gets its parts.
MARKS = ("@@COUNT@@", "@@ROWS@@", "@@REGIONS@@", "@@CREATURES@@")
FORMS = {"Male": "males", "Female": "females", "Young": "young"}


def about(value: float) -> str:
    """A number for people, with no more digits than they can use."""
    return f"{value:,.0f}" if value >= 10 else f"{value:.1f}".removesuffix(".0")


def words(entry: Entry) -> str:
    """The name of an entry for people, so that Habitat_OpenGrass becomes Open grass."""
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", entry.name.split("_", 1)[-1]).capitalize()


def some(count: int, one: str, more: str) -> str:
    return f"{count} {one if count == 1 else more}"


def homes_of(o: Ontology, creature: Entry) -> list[tuple[Entry, Entry]]:
    """The regions that it lives in, each with what its herds are like there."""
    return [(region, one) for region in o.all("Region") for one in region["residents"] if one["creature"] == creature.name]


def heads(homes: list[tuple[Entry, Entry]]) -> Counter[str]:
    """How many of each form there are in the whole world."""
    return Counter({form: sum(one["herdsHere"] * one[field] for _, one in homes) for form, field in FORMS.items()})


def recipe(o: Ontology, name: str) -> dict[str, Any] | None:
    """How its model is made, from art/<name>/model.json."""
    file = o.root / "art" / name / "model.json"
    return json.loads(file.read_text(encoding="utf-8")) if file.is_file() else None


def has_picture(o: Ontology, name: str) -> bool:
    return (o.root / PICTURES / f"{name}.jpg").is_file()


def lacks(o: Ontology, creature: Entry) -> list[str]:
    """What a creature that is done would have."""
    own = {form["form"]: form for form in creature["forms"]}
    made = recipe(o, creature["creatureName"])
    out = [f"{form.lower()} {'ones' if form == 'Young' else 'form'}" for form in FORMS if form not in own]
    silent = [form.lower() for form, one in own.items() if not one["call"]]
    if silent:
        out.append("a voice" if len(silent) == len(own) else f"a voice for the {' and '.join(silent)}")
    borrowed = sorted({one["call"].split("/")[0] for one in own.values() if one["call"]} - {creature["creatureName"]})
    out += [f"a voice of its own, because it has that of the {name}" for name in borrowed]
    if made is None:
        out.append("a model")
    elif not made.get("simpler") and any(len(files) < 2 for files in made["shapes"].values()):
        out.append("simpler shapes for greater distances")
    if not has_picture(o, creature["creatureName"]):
        out.append("a picture")
    if not creature["symbol"]:
        out.append("a symbol")
    if not homes_of(o, creature):
        out.append("a region to live in")
    return out


def fills(o: Ontology, kilograms: float, age: Entry) -> float:
    """How much of a belly it fills when it is well done. 1 is all of it."""
    diet = o.one("Diet")
    return kilograms * diet["toastedIsWorth"] / (diet["bellyHolds"] * age["weighs"])


def runs(o: Ontology, age: str) -> float:
    """How fast a dragon of this age runs on foot, as the balance runs hold it to."""
    target = next(t for t in o.all("BalanceTarget") if (t["measure"], t["age"]) == ("RunSpeed", age))
    return (target["least"] + target["most"]) / 2


def chase(own: float, dragon: float) -> str:
    """Who wins on foot. Flying dragons are always faster."""
    if own >= dragon:
        return f"gets away from it, {about(own - dragon)} m/s faster"
    return f"is caught, {about(dragon - own)} m/s slower"


def facts(o: Ontology, creature: Entry) -> dict[str, Any]:
    homes = homes_of(o, creature)
    life = o.entries[creature["temperament"]]
    speeds = {form["form"]: life["moves"]["runSpeed"] * form["runsFaster"] for form in creature["forms"]}
    weights = {form["form"]: form["weighs"] for form in creature["forms"]}
    return {
        "name": creature["creatureName"],
        "entry": creature.name,
        "file": o.files[creature.name],
        "summary": creature["summary"],
        "symbol": creature["symbol"],
        "life": life,
        "habitat": o.entries[creature["habitat"]],
        "homes": homes,
        "herds": sum(one["herdsHere"] for _, one in homes),
        "heads": heads(homes),
        "weights": weights,
        "speeds": speeds,
        "lacks": lacks(o, creature),
    }


def symbol(path: str | None) -> str:
    return f'<svg viewBox="0 0 100 100" aria-hidden="true"><path d="{escape(path)}"/></svg>' if path else ""


def row(o: Ontology, one: dict[str, Any]) -> str:
    """Its line in the table. Each cell says what to sort by."""
    adult = o.entry("DragonAge_Adult")
    heaviest, fastest = max(one["weights"].values()), max(one["speeds"].values())
    cells = [
        (one["name"], f'<a href="#{one["name"]}">{symbol(one["symbol"])}{one["name"]}</a>'),
        (one["heads"].total(), str(one["heads"].total())),
        (one["herds"], str(one["herds"])),
        (heaviest, f"{about(heaviest)} kg"),
        (fills(o, heaviest, adult), f"{fills(o, heaviest, adult):.0%}"),
        (fastest, f"{about(fastest)} m/s"),
        (len(one["lacks"]), "nothing" if not one["lacks"] else some(len(one["lacks"]), "thing", "things")),
    ]
    return "<tr>" + "".join(f'<td data-by="{escape(str(by))}">{shown}</td>' for by, shown in cells) + "</tr>"


def card(o: Ontology, one: dict[str, Any]) -> str:
    name, ages = one["name"], o.all("DragonAge")
    forms = "".join(
        f"<tr><th>{form}</th><td>{one['heads'][form]}</td><td>{about(weighs)} kg</td>"
        + "".join(f"<td>{fills(o, weighs, age):.0%}</td>" for age in (ages[0], ages[-1]))
        + f"<td>{about(one['speeds'][form])} m/s</td></tr>"
        for form, weighs in one["weights"].items()
    )
    filled = "".join(f"<th>Fills {age['age'].lower()}</th>" for age in (ages[0], ages[-1]))
    fastest = max(one["speeds"].values())
    chased = "".join(f"<li><b>{age['age']}:</b> it {chase(fastest, runs(o, age['age']))}</li>" for age in ages)
    homes = "".join(
        f"<li><b>{words(region)}:</b> {escape(region['summary'])}</li>" for region in dict.fromkeys(region for region, _ in one["homes"])
    )
    missing = "".join(f"<li>{escape(what)}</li>" for what in one["lacks"])
    life = one["life"]
    picture = (
        f'<img src="creatures/{name}.jpg" alt="The {name} in the game" width="800" height="450" loading="lazy">'
        if has_picture(o, name)
        else '<div class="none">No picture yet</div>'
    )
    return f"""<article id="{name}">
{picture}
<div>
<h2>{symbol(one["symbol"])}{name}</h2>
<p class="lead">{escape(one["summary"])}</p>
<table><thead><tr><th>Form</th><th>In the world</th><th>Weighs</th>{filled}<th>Runs</th></tr></thead>
<tbody>{forms}</tbody></table>
<h3>Chased on foot</h3><ul>{chased}</ul>
<h3>How it lives</h3><p>{words(life)}: {escape(life["summary"])}</p>
<h3>What ground it likes</h3><p>{words(one["habitat"])}: {escape(one["habitat"]["summary"])}</p>
<h3>Where it lives</h3><p>{"Somewhere else in every world, in these regions:" if homes else "Nowhere yet."}</p><ul>{homes}</ul>
<h3>What is missing</h3><ul class="missing">{missing or "<li>Nothing.</li>"}</ul>
<p class="small">Change it in <code>ontology/{one["file"]}</code>.</p>
</div>
</article>"""


def roles(o: Ontology) -> list[tuple[str, Callable[[dict[str, Any]], bool]]]:
    """What an animal can be for the game, and how its numbers show that."""
    adult = o.entry("DragonAge_Adult")

    def meal(one: dict[str, Any]) -> float:
        return fills(o, max(one["weights"].values()), adult)

    return [
        ("Small meal", lambda one: meal(one) < 0.25),
        ("Meal", lambda one: 0.25 <= meal(one) < 1.0),
        ("Large meal", lambda one: meal(one) >= 1.0),
        ("Only from the air", lambda one: max(one["speeds"].values()) >= runs(o, "Adult")),
    ]


def region(o: Ontology, one: Entry, all_of_them: list[dict[str, Any]]) -> str:
    """Its line in the table of regions. An empty field is a gap in the map."""
    own = {resident["creature"] for resident in one["residents"]}
    here = [creature for creature in all_of_them if creature["entry"] in own]
    cells = "".join(
        f"<td>{', '.join(f'<a href="#{creature["name"]}">{creature["name"]}</a>' for creature in here if fits(creature)) or '–'}</td>"
        for _, fits in roles(o)
    )
    return f"<tr><th>{words(one)}</th>{cells}</tr>"


def generate(o: Ontology) -> dict[str, str]:
    all_of_them = sorted((facts(o, creature) for creature in o.all("Creature")), key=lambda one: one["name"])
    text = TEMPLATE.read_text(encoding="utf-8")
    animals = sum(one["heads"].total() for one in all_of_them)
    parts = (
        f"{some(len(all_of_them), 'creature', 'creatures')}, {animals:,} animals",
        "\n".join(row(o, one) for one in all_of_them),
        "<thead><tr><th>Region</th>"
        + "".join(f"<th>{role}</th>" for role, _ in roles(o))
        + "</tr></thead>\n<tbody>\n"
        + "\n".join(region(o, one, all_of_them) for one in o.all("Region"))
        + "\n</tbody>",
        "\n".join(card(o, one) for one in all_of_them),
    )
    # All at once, because a mark may also stand in the data.
    told = dict(zip(MARKS, parts, strict=True))
    return {BESTIARY: re.sub("|".join(MARKS), lambda mark: told[mark[0]], text)}
