"""Writes docs/site/bestiary.html: every creature with its picture and its numbers, and what it still lacks.

It is for whoever designs the game. The page is `bestiary_template.html` with the creatures in it as plain HTML, so it also
works without scripts. The pictures beside it, in docs/site/creatures, come from `tools creature`.

It never says how many of them live in the world, or where exactly, because that is luck and differs between worlds.
"""

from __future__ import annotations

import json
import re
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
FORMS = ("Male", "Female", "Young")


def about(value: float) -> str:
    """A number for people, with no more digits than they can use."""
    return f"{value:,.0f}" if value >= 10 else f"{value:.1f}".removesuffix(".0")


def words(entry: Entry) -> str:
    """The name of an entry for people, so that Habitat_OpenGrass becomes Open grass."""
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", entry.name.split("_", 1)[-1]).capitalize()


def some(count: int, one: str, more: str) -> str:
    return f"{count} {one if count == 1 else more}"


def span(least: float, most: float) -> str:
    """What luck chooses from."""
    return about(least) if least == most else f"{about(least)} to {about(most)}"


def homes_of(o: Ontology, creature: Entry) -> list[tuple[Entry, Entry]]:
    """The regions that it lives in, each with how dense its herds are there."""
    return [(region, one) for region in o.all("Region") for one in region["residents"] if one["creature"] == creature.name]


def waters_of(o: Ontology, fish: Entry) -> list[tuple[Entry, Entry]]:
    """The same for a fish."""
    return [(region, one) for region in o.all("Region") for one in region["regionShoals"] if one["fishSort"] == fish.name]


def percent(density: float) -> str:
    return f"{about(100 * density)}%"


def dense(homes: list[tuple[Entry, Entry]]) -> tuple[object, str]:
    """How dense its herds are, from the least to the most in any region, and what to sort that by."""
    here = [one["density"] for _, one in homes]
    return max(here, default=0.0), f"{span(100 * min(here), 100 * max(here))}%" if here else "nowhere"


def recipe(o: Ontology, name: str) -> dict[str, Any] | None:
    """How its model is made, from art/<name>/model.json."""
    file = o.root / "art" / name / "model.json"
    return json.loads(file.read_text(encoding="utf-8")) if file.is_file() else None


def has_picture(o: Ontology, name: str) -> bool:
    return (o.root / PICTURES / f"{name}.jpg").is_file()


def lacks(o: Ontology, creature: Entry) -> list[str]:
    """What a creature that is done would have."""
    own = {form["form"]: form for form in creature["forms"]}
    out = [f"{form.lower()} {'ones' if form == 'Young' else 'form'}" for form in FORMS if form not in own]
    silent = [form.lower() for form, one in own.items() if not one["call"]]
    if silent:
        out.append("a voice" if len(silent) == len(own) else f"a voice for the {' and '.join(silent)}")
    borrowed = sorted({one["call"].split("/")[0] for one in own.values() if one["call"]} - {creature["creatureName"]})
    out += [f"a voice of its own, because it has that of the {name}" for name in borrowed]
    out += looks_lack(o, creature["creatureName"])
    if not creature["symbol"]:
        out.append("a symbol")
    if not homes_of(o, creature):
        out.append("a region to live in")
    return out


def looks_lack(o: Ontology, name: str) -> list[str]:
    """What is missing to see it well."""
    made, out = recipe(o, name), []
    if made is None:
        out.append("a model")
    elif not made.get("simpler") and any(len(files) < 2 for files in made["shapes"].values()):
        out.append("simpler shapes for greater distances")
    return out if has_picture(o, name) else [*out, "a picture"]


def fish_lacks(o: Ontology, fish: Entry) -> list[str]:
    """What a fish that is done would have."""
    return looks_lack(o, fish["creatureName"]) + ([] if waters_of(o, fish) else ["a region to live in"])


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
        "gets": [o.entries[one["effect"]] for one in creature["eaterGets"]],
        "life": life,
        "habitat": o.entries[creature["habitat"]],
        "homes": homes,
        "dense": dense(homes),
        "herd": {form["form"]: span(form["fewestTogether"], form["mostTogether"]) for form in creature["forms"]},
        "weights": weights,
        "speeds": speeds,
        "lacks": lacks(o, creature),
    }


def fish_facts(o: Ontology, fish: Entry) -> dict[str, Any]:
    homes = waters_of(o, fish)
    return {
        "name": fish["creatureName"],
        "entry": fish.name,
        "file": o.files[fish.name],
        "summary": fish["summary"],
        "life": o.entries[fish["swims"]],
        "water": o.entries[fish["likesWater"]],
        "homes": homes,
        "dense": dense(homes),
        "shoal": span(fish["fewestTogether"], fish["mostTogether"]),
        "long": span(100 * fish["shortest"], 100 * fish["longest"]),
        "lacks": fish_lacks(o, fish),
    }


def symbol(path: str | None) -> str:
    return f'<svg viewBox="0 0 100 100" aria-hidden="true"><path d="{escape(path)}"/></svg>' if path else ""


def cells(all_of_them: list[tuple[object, str]]) -> str:
    """A line of the table. Each cell says what to sort by."""
    return "<tr>" + "".join(f'<td data-by="{escape(str(by))}">{shown}</td>' for by, shown in all_of_them) + "</tr>"


def missing_cell(one: dict[str, Any]) -> tuple[object, str]:
    return len(one["lacks"]), "nothing" if not one["lacks"] else some(len(one["lacks"]), "thing", "things")


def fish_row(one: dict[str, Any]) -> str:
    """Nobody can catch a fish yet, so it weighs nothing and fills nobody."""
    fast = one["life"]["dartSpeed"]
    return cells(
        [
            (one["name"], f'<a href="#{one["name"]}">{one["name"]}</a>'),
            one["dense"],
            (0, "–"),
            (0, "–"),
            (fast, f"{about(fast)} m/s"),
            missing_cell(one),
        ]
    )


def row(o: Ontology, one: dict[str, Any]) -> str:
    adult = o.entry("DragonAge_Adult")
    heaviest, fastest = max(one["weights"].values()), max(one["speeds"].values())
    return cells(
        [
            (one["name"], f'<a href="#{one["name"]}">{symbol(one["symbol"])}{one["name"]}</a>'),
            one["dense"],
            (heaviest, f"{about(heaviest)} kg"),
            (fills(o, heaviest, adult), f"{fills(o, heaviest, adult):.0%}"),
            (fastest, f"{about(fastest)} m/s"),
            missing_cell(one),
        ]
    )


def framed(o: Ontology, one: dict[str, Any], sign: str, middle: str) -> str:
    """A card: the picture, then what is the same for all of them around what is not."""
    name = one["name"]
    homes = "".join(
        f"<li><b>{words(region)}, {percent(own['density'])}:</b> {escape(region['summary'])}</li>" for region, own in one["homes"]
    )
    missing = "".join(f"<li>{escape(what)}</li>" for what in one["lacks"])
    picture = (
        f'<img src="creatures/{name}.jpg" alt="The {name} in the game" width="800" height="450" loading="lazy">'
        if has_picture(o, name)
        else '<div class="none">No picture yet</div>'
    )
    return f"""<article id="{name}">
{picture}
<div>
<h2>{sign}{name}</h2>
<p class="lead">{escape(one["summary"])}</p>
{middle}
<h3>Where it lives</h3><p>{"Somewhere else in every world, in these regions:" if homes else "Nowhere yet."}</p><ul>{homes}</ul>
<h3>What is missing</h3>{f'<ul class="missing">{missing}</ul>' if missing else "<p>Nothing.</p>"}
<p class="small">Change it in <code>ontology/{one["file"]}</code>.</p>
</div>
</article>"""


def fish_card(o: Ontology, one: dict[str, Any]) -> str:
    life, water = one["life"], one["water"]
    return framed(
        o,
        one,
        "",
        f"""<p>In shoals of {one["shoal"]}, and {one["long"]} cm long.</p>
<h3>How it lives</h3><p>{words(life)}: {escape(life["summary"])}</p>
<h3>What water it likes</h3><p>{words(water)}: {escape(water["summary"])}</p>""",
    )


def good_for(o: Ontology, effects: list[Entry]) -> str:
    """What eating one does for a while."""
    said = "".join(f'<li><a href="effects.html#{one.name}">{words(one)}</a>: {escape(one["summary"])}</li>' for one in effects)
    return f"<h3>What eating it does</h3><ul>{said}</ul>\n" if said else ""


def card(o: Ontology, one: dict[str, Any]) -> str:
    ages = o.all("DragonAge")
    forms = "".join(
        f"<tr><th>{form}</th><td>{one['herd'][form]}</td><td>{about(weighs)} kg</td>"
        + "".join(f"<td>{fills(o, weighs, age):.0%}</td>" for age in (ages[0], ages[-1]))
        + f"<td>{about(one['speeds'][form])} m/s</td></tr>"
        for form, weighs in one["weights"].items()
    )
    filled = "".join(f"<th>Fills {age['age'].lower()}</th>" for age in (ages[0], ages[-1]))
    fastest = max(one["speeds"].values())
    chased = "".join(f"<li><b>{age['age']}:</b> it {chase(fastest, runs(o, age['age']))}</li>" for age in ages)
    life = one["life"]
    return framed(
        o,
        one,
        symbol(one["symbol"]),
        f"""<table><thead><tr><th>Form</th><th>In a herd</th><th>Weighs</th>{filled}<th>Runs</th></tr></thead>
<tbody>{forms}</tbody></table>
<h3>Chased on foot</h3><ul>{chased}</ul>
{good_for(o, one["gets"])}<h3>How it lives</h3><p>{words(life)}: {escape(life["summary"])}</p>
<h3>What ground it likes</h3><p>{words(one["habitat"])}: {escape(one["habitat"]["summary"])}</p>""",
    )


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


def links(all_of_them: list[dict[str, Any]], own: dict[str, str]) -> str:
    return ", ".join(f'<a href="#{one["name"]}">{one["name"]}</a> {own[one["entry"]]}' for one in all_of_them) or "–"


def region(o: Ontology, one: Entry, animals: list[dict[str, Any]], fish: list[dict[str, Any]]) -> str:
    """Its line in the table of regions. An empty field is a gap in the map."""
    own = {resident["creature"]: percent(resident["density"]) for resident in one["residents"]}
    own |= {each["fishSort"]: percent(each["density"]) for each in one["regionShoals"]}
    here = [creature for creature in animals if creature["entry"] in own]
    fields = [links([creature for creature in here if fits(creature)], own) for _, fits in roles(o)]
    fields.append(links([each for each in fish if each["entry"] in own], own))
    return f"<tr><th>{words(one)}</th>{''.join(f'<td>{field}</td>' for field in fields)}</tr>"


def generate(o: Ontology) -> dict[str, str]:
    animals, fish = [facts(o, creature) for creature in o.all("Creature")], [fish_facts(o, each) for each in o.all("Fish")]
    # Of all of them together: the name, the line in the table, and the card.
    pages = [(one["name"], row(o, one), card(o, one)) for one in animals]
    pages += [(one["name"], fish_row(one), fish_card(o, one)) for one in fish]
    pages.sort()
    text = TEMPLATE.read_text(encoding="utf-8")
    parts = (
        some(len(pages), "creature", "creatures"),
        "\n".join(line for _, line, _ in pages),
        "<thead><tr><th>Region</th>"
        + "".join(f"<th>{role}</th>" for role in [*(role for role, _ in roles(o)), "In the water"])
        + "</tr></thead>\n<tbody>\n"
        + "\n".join(region(o, one, animals, fish) for one in o.all("Region"))
        + "\n</tbody>",
        "\n".join(one for _, _, one in pages),
    )
    # All at once, because a mark may also stand in the data.
    told = dict(zip(MARKS, parts, strict=True))
    return {BESTIARY: re.sub("|".join(MARKS), lambda mark: told[mark[0]], text)}
