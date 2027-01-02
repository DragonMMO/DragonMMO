"""Writes docs/site/effects.html: every effect in plain words, with what gives it and what helps against it.

It is for whoever designs the game. All of it is worked out from the data, so nobody has to write it down a second time. The
style and the script are those of the bestiary.
"""

from __future__ import annotations

import re
from html import escape
from pathlib import Path

from .bestiary import TEMPLATE as BESTIARY_TEMPLATE
from .bestiary import about, cells, some, symbol, words
from .effects import given_by
from .model import Entry, Ontology

EFFECTS = "docs/site/effects.html"
TEMPLATE = Path(__file__).with_name("effects_template.html")
MARKS = ("@@STYLE@@", "@@SCRIPT@@", "@@COUNT@@", "@@ROWS@@", "@@LIMITS@@", "@@EFFECTS@@")
# What one can read better than the names in the schema. Others are told by their name.
CHANGES = {
    "HarmTaken": "harm from others",
    "HarmDealt": "harm to others",
    "Weight": "weight",
    "StrengthReturns": "strength that comes back",
    "Healing": "healing",
    "Hunger": "hunger",
    "Thirst": "thirst",
    "FireReturns": "fire that comes back",
    "Noticed": "distance at which animals notice it",
}
STOPS = {"Fire": "breathing fire", "Jaws": "biting", "Claws": "using its claws", "Dodge": "dodging"}
WHERE = {"Ground": "on the ground", "Air": "in the air", "Water": "in water"}
MEASURED = {"Speed": " m/s", "Height": " m above the ground", "Weight": " kg"}


def name(effect: str | Entry) -> str:
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", (effect if isinstance(effect, str) else effect.name).split("_", 1)[-1]).capitalize()


def link(effect: str) -> str:
    return f'<a href="#{effect}">{name(effect)}</a>'


def both(parts: list[str], word: str = "and") -> str:
    return parts[0] if len(parts) == 1 else f"{', '.join(parts[:-1])} {word} {parts[-1]}" if parts else ""


def seconds(much: float) -> str:
    return f"{about(much)} s" if much < 120 else f"{about(much / 60)} minutes"


def changed(what: str) -> str:
    return CHANGES.get(what, words_of(what))


def measured(one: Entry) -> str:
    """Such as: speed below 0.5 m/s, or health above 50%."""

    def much(value: float) -> str:
        return f"{about(value)}{MEASURED[one['of']]}" if one["of"] in MEASURED else f"{value:.0%}"

    if one["of"] == "Speed":
        return both(
            [f"{word} than {much(one[side])}" for side, word in (("above", "faster"), ("below", "slower")) if one[side] is not None]
        )
    ends = [f"{side} {much(one[side])}" for side in ("above", "below") if one[side] is not None]
    return f"{one['of'].lower()} {both(ends)}"


def condition(when: Entry) -> str:
    """One condition in words."""
    parts = [both([WHERE[motion] for motion in when["motion"]], "or")] if when["motion"] else []
    parts += [measured(one) for one in when["measures"]]
    parts += [name(f"_{tag}").lower() for tag in when["is"]] + [f"not {name(f'_{tag}').lower()}" for tag in when["isNot"]]
    hours = [f"{word} {about(when[end])}:00" for word, end in (("from", "hourFrom"), ("until", "hourUntil")) if when[end] is not None]
    return both([*parts, *([" ".join(hours)] if hours else [])])


def conditions(all_of_them: tuple[Entry, ...], word: str) -> str:
    return both([condition(one) for one in all_of_them], word)


def deeds_of(reaction: Entry) -> str:
    """Such as: it roars, or another one bites it."""
    does_ = [f"it {words_of(deed)}" for deed in reaction["whenDoes"]]
    return both(does_ + [f"another one {words_of(deed)} it" for deed in reaction["whenSuffers"]], "or")


def does(effect: Entry) -> list[str]:
    """What it does, one line for each thing."""
    out = []
    most = effect["atMost"] or 1.0
    for flow in effect["overTime"]:
        much, pool = flow["eachSecond"], flow["pool"].lower()
        whole = abs(much) * effect["lastsSeconds"]
        adds = f", and up to {about(whole * most)} when it has added up" if most > 1.0 else ""
        out.append(f"{'Gives' if much > 0 else 'Takes'} {about(abs(much))} of 100 {pool} a second. That is {about(whole)} in all{adds}")
    for change in effect["changes"]:
        out.append(f"{about(100 * change['times'])}% of the usual {changed(change['what'])}")
    if effect["stops"]:
        out.append(f"Stops {both([STOPS.get(act, words_of(act)) for act in effect['stops']])}")
    for one in effect["reactions"]:
        gets = [(one["selfGets"], "it gets"), (one["otherGets"], "the other one gets")]
        said = [f"{who} {both([link(give['effect']) for give in gives])}" for gives, who in gets if gives]
        out.append(f"After {deeds_of(one)}, {both(said)}. Then it rests for {seconds(effect['reactsAgainSeconds'])}")
    if effect["onlyWhile"]:
        out.append(f"All that only while {conditions(effect['onlyWhile'], 'and')}")
    return out


def helps(o: Ontology, effect: Entry) -> list[str]:
    """What ends it sooner. Giving up ends nearly everything, so that isn't told."""
    out = [f"Over at once when {condition(when)}" for when in effect["endsWhen"] if when["is"] != ("Beaten",)]
    out += [f"Over {about(one['faster'])} times as fast while {conditions(one['whenever'], 'and')}" for one in effect["passesFaster"]]
    mine = set(effect["makes"])
    for other in o.all("Effect"):
        if other is not effect and mine & set(other["clears"]):
            out.append(f"{link(other.name)} takes it away")
        if other is not effect and mine & set(other["keepsOff"]):
            out.append(f"{link(other.name)} keeps it off")
    return out


def again(effect: Entry) -> str:
    if effect["again"] == "AddsUp":
        return f"More of it adds up, to {about(effect['atMost'])} times as much, and begins its time anew."
    return "Once more begins its time anew." if effect["again"] == "Renews" else "The stronger one stays, and begins its time anew."


def who_gives(o: Ontology, effect: Entry, gives: dict[str, list[str]]) -> list[str]:
    """Entries of the game, and effects that it follows."""
    out = []
    for giver in gives.get(effect.name, []):
        entry = o.entries[giver]
        creature = entry.cls.name == "Creature"
        said = (
            f'<a href="bestiary.html#{entry["creatureName"]}">Eating a {entry["creatureName"]}</a>'
            if creature
            else what(entry, effect.name)
        )
        out.append(said)
    for other in o.all("Effect"):
        out += [f"{link(other.name)}, when it is full"] if effect.name in other["whenFull"] else []
        out += [f"{link(other.name)}, when it ends"] if effect.name in other["atEnd"] else []
        reacts = any(
            one["effect"] == effect.name for reaction in other["reactions"] for one in (*reaction["selfGets"], *reaction["otherGets"])
        )
        out += [f"{link(other.name)}, as a reaction"] if reacts else []
    return out


def what(entry: Entry, effect: str) -> str:
    """Which part of an entry gives it, such as the claws and the rake of TheClawing."""
    fields = [field for field in entry.cls.fields if any(one["effect"] == effect for one in gifts(entry[field]))]
    parts = [words_of(field).removesuffix(" gives").capitalize() for field in fields]
    return both(parts) or words(entry)


def gifts(value: object) -> list[Entry]:
    return [one for one in value if isinstance(one, Entry) and one.cls.name == "Give"] if isinstance(value, tuple) else []


def words_of(field: str) -> str:
    return re.sub(r"(?<=[a-z])(?=[A-Z])", " ", field).lower()


def shown(look: Entry | None) -> str:
    if look is None:
        return "Nobody can see it."
    parts = [f"{look['shownAs']} on the dragon"] if look["shownAs"] else []
    parts += [f"a symbol above the hotbar that says “{escape(look['caption'])}”"] if look["symbol"] else []
    return f"One sees {both(parts)}."


def listed(title: str, lines: list[str]) -> str:
    return f"<h3>{title}</h3><ul>{''.join(f'<li>{line}</li>' for line in lines)}</ul>" if lines else ""


def row(o: Ontology, effect: Entry, look: Entry | None, gives: dict[str, list[str]]) -> str:
    givers, help_ = who_gives(o, effect, gives), helps(o, effect)
    sign = symbol(look["symbol"] if look else None)
    return cells(
        [
            (effect.name, f'<a href="#{effect.name}">{sign}{name(effect)}</a>'),
            (len(does(effect)), "<br>".join(does(effect)) or "–"),
            (effect["lastsSeconds"], seconds(effect["lastsSeconds"])),
            (len(givers), "<br>".join(givers) or "Nothing yet"),
            (len(help_), "<br>".join(help_) or "Only time"),
        ]
    )


def card(o: Ontology, number: int, effect: Entry, look: Entry | None, gives: dict[str, list[str]]) -> str:
    tags = both([name(f"_{tag}") for tag in effect["makes"]])
    after = [f"{link(one)}, when it has added up" for one in effect["whenFull"]] + [
        f"{link(one)}, when its time is over" for one in effect["atEnd"]
    ]
    return f"""<article id="{effect.name}">
<h2>{symbol(look["symbol"] if look else None)}{name(effect)}</h2>
<p class="lead">{escape(effect["summary"])}</p>
{listed("What it does", does(effect))}
<h3>How long</h3><p>{seconds(effect["lastsSeconds"])}. {again(effect)}</p>
{listed("What gives it", who_gives(o, effect, gives))}
{listed("What helps against it", helps(o, effect))}
{listed("What comes after it", after)}
<h3>How one knows</h3><p>{shown(look)}{f" Others can ask whether somebody is {tags}." if tags else ""}</p>
<p class="small">Number {number}. Change it in <code>ontology/{o.files[effect.name]}</code>.</p>
</article>"""


def limit(one: Entry) -> str:
    least, most = (f"{about(100 * one[end])}%" for end in ("limitLeast", "limitMost"))
    return f"<tr><th>{changed(one['limits']).capitalize()}</th><td>{least}</td><td>{most}</td><td>{escape(one['summary'])}</td></tr>"


def taken(text: str, tag: str) -> str:
    """What is between the first <tag> and its end in the template of the bestiary."""
    return re.search(rf"<{tag}>\n(.*?)</{tag}>", text, re.DOTALL)[1]


def generate(o: Ontology) -> dict[str, str]:
    effects, gives = o.all("Effect"), given_by(o)
    looks = {look["looksOf"]: look for look in o.all("EffectLook")}
    pages = sorted((effect.name, number, effect, looks.get(effect.name)) for number, effect in enumerate(effects))
    bestiary = BESTIARY_TEMPLATE.read_text(encoding="utf-8")
    parts = (
        taken(bestiary, "style"),
        taken(bestiary, "script"),
        some(len(effects), "effect", "effects"),
        "\n".join(row(o, effect, look, gives) for _, _, effect, look in pages),
        "\n".join(limit(one) for one in o.all("ChangeLimit")),
        "\n".join(card(o, number, effect, look, gives) for _, number, effect, look in pages),
    )
    told = dict(zip(MARKS, parts, strict=True))
    return {EFFECTS: re.sub("|".join(MARKS), lambda mark: told[mark[0]], TEMPLATE.read_text(encoding="utf-8"))}
