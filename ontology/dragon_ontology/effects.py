"""Checks of effects that need more than one entry: that all of them end, fit together, and do something that one notices."""

from __future__ import annotations

import re
from collections import Counter

from .code import GENERATED, sources
from .model import D, Ontology, enforces

# Points of health out of 100. Fire, venom and the like help in a fight, and never win one alone.
MOST_HARM = 60.0
# What somebody can be without an effect.
ALWAYS_KNOWN = {"Beaten"}


def follows(o: Ontology) -> dict[str, list[str]]:
    """The effects that come after each one."""
    return {effect.name: [*effect["whenFull"], *effect["atEnd"]] for effect in o.all("Effect")}


def reached(after: dict[str, list[str]], begins: list[str]) -> set[str]:
    """Those to begin with, and all that come after them."""
    found: set[str] = set()
    left = list(begins)
    while left:
        one = left.pop()
        if one not in found:
            found.add(one)
            left += after.get(one, [])
    return found


def sets_off(o: Ontology) -> dict[str, list[str]]:
    """The effects that come after each one or from one of its reactions."""
    return {
        name: after
        + [one["effect"] for reaction in o.entries[name]["reactions"] for one in (*reaction["selfGets"], *reaction["otherGets"])]
        for name, after in follows(o).items()
    }


def given_by(o: Ontology) -> dict[str, list[str]]:
    """Who gives each effect, apart from other effects."""
    gives: dict[str, list[str]] = {}
    for entry in o.entries.values():
        for part in entry.walk() if entry.cls.name != "Effect" else ():
            if part.cls.name == "Give" and entry.name not in gives.setdefault(part["effect"], []):
                gives[part["effect"]].append(entry.name)
    return gives


@enforces("Game 17")
def check_effects_end(o: Ontology) -> list[str]:
    """Each effect ends, spares whoever gave up, takes only a part of somebody's health, and never comes back by itself."""
    problems = []
    after = follows(o)
    for effect in o.all("Effect"):
        at, most = o.at(effect.name), effect["atMost"]
        if (effect["again"] == "AddsUp") != (most is not None):
            problems.append(f"{at} must say in atMost how much of it there can be, exactly if it adds up")
        if effect["whenFull"] and effect["again"] != "AddsUp":
            problems.append(f"{at} is never full, because it doesn't add up")
        takes = -sum(min(flow["eachSecond"], 0.0) for flow in effect["overTime"] if flow["pool"] == "Health")
        if takes and not any(when["is"] == ("Beaten",) and lone(when, "is") for when in effect["endsWhen"]):
            problems.append(f"{at} takes health, so it must end when somebody is Beaten, whatever else is true")
        whole = takes * effect["lastsSeconds"] * (most or 1.0)
        if whole > MOST_HARM:
            problems.append(f"{at} alone takes {whole:g} points of health, and {MOST_HARM:g} is the most")
        if effect.name in reached(after, after[effect.name]):
            problems.append(f"{at} brings itself back, so it would never end")
    return problems


def lone(when, field: str) -> bool:
    """Whether a condition asks for nothing but that."""
    return not any(when[name] not in (None, ()) for name in when.cls.fields if name != field)


def check_effects_fit_together(o: Ontology) -> list[str]:
    """Each tag that an effect asks for is there, no two effects are both stronger, and none changes something twice."""
    problems = []
    effects = o.all("Effect")
    made = {tag for effect in effects for tag in effect["makes"]}
    for effect in effects:
        at = o.at(effect.name)
        twice = [what for what, times in Counter(change["what"] for change in effect["changes"]).items() if times > 1]
        problems += [f"{at} changes {what} twice" for what in twice]
        problems += [f"{at} is against {tag}, which no effect makes" for tag in (*effect["clears"], *effect["keepsOff"]) if tag not in made]
        for other in effects:
            if other is not effect and set(effect["clears"]) & set(other["makes"]) and set(other["keepsOff"]) & set(effect["makes"]):
                problems.append(f"{at} takes away {other.name}, which keeps it off. Only one of them can be stronger")
    for entry in o.entries.values():
        for when in (part for part in entry.walk() if part.cls.name == "When"):
            asked = [tag for tag in (*when["is"], *when["isNot"]) if tag not in ALWAYS_KNOWN | made]
            problems += [f"{o.at(entry.name)} asks for {tag}, which nothing makes" for tag in asked]
    return problems


def check_effects_are_given_and_seen(o: Ontology) -> list[str]:
    """Something gives each effect, and one can see or hear it."""
    there = reached(sets_off(o), list(given_by(o)))
    looks = Counter(look["looksOf"] for look in o.all("EffectLook"))
    problems = []
    for effect in o.all("Effect"):
        at = o.at(effect.name)
        if effect.name not in there and not effect["keptFor"]:
            problems.append(f"{at} is given by nothing: name it in what gives it, or say in keptFor what will")
        if looks[effect.name] != 1:
            problems.append(f"{at} has {looks[effect.name]} looks. It needs one EffectLook, so that one can see or hear it")
    for look in o.all("EffectLook"):
        if not look["shownAs"] and not look["symbol"]:
            problems.append(f"{o.at(look.name)} shows nothing: it needs shownAs, a symbol, or both")
        if bool(look["symbol"]) != bool(look["caption"]):
            problems.append(f"{o.at(look.name)} needs a caption exactly if it has a symbol")
    return problems


@enforces("Game 19")
def check_reactions(o: Ontology) -> list[str]:
    """Effects react only to what somebody does, and then rest."""
    problems = []
    deeds = {deed.name.removeprefix("Deed_"): deed for deed in o.all("Deed")}
    for effect in o.all("Effect"):
        at = o.at(effect.name)
        if bool(effect["reactions"]) != (effect["reactsAgainSeconds"] is not None):
            problems.append(f"{at} must say in reactsAgainSeconds how long it rests, exactly if it has reactions")
        for one in effect["reactions"]:
            asked = [deeds[name] for name in (*one["whenDoes"], *one["whenSuffers"])]
            if not asked or not (one["selfGets"] or one["otherGets"]):
                problems.append(f"{at} has a reaction that does nothing: it needs a deed, and something that somebody gets")
            problems += [f"{at} reacts to {deed.name}, which an effect can bring about by itself" for deed in asked if deed["byEffects"]]
            with_another = [deeds[name] for name in (*one["whenSuffers"], *(one["whenDoes"] if one["otherGets"] else ()))]
            problems += [
                f"{at} reacts to {deed.name} with another dragon, and nobody does that to one"
                for deed in with_another
                if deed["doneTo"] != "Dragon"
            ]
    return problems


@enforces("Game 18")
def check_effects_are_asked_for(o: Ontology) -> list[str]:
    """A system asks for everything that an effect can change or stop, and none asks for an effect."""
    problems = []
    text = ""
    for source in sources(o.root, "crates/sim/src"):
        if source.path in GENERATED or source.path.endswith(("/effects.rs", "_tests.rs")):
            continue
        text += source.game
        if found := re.search(r"\.\s*which\s*[=!]=|\bEffects\s*\{|\.\s*(?:running|given|sums)\b", source.game):
            problems.append(f"{source.path} looks into Effects with `{found[0]}`: ask with times, stops or is, and give with give or gets")
    for listed, call in (("Changeable", "times"), ("Act", "stops")):
        for name in o.choices(D[listed]):
            if not re.search(rf"\.\s*{call}\(\s*{listed}::{name}\s*\)", text):
                problems.append(f"no system asks for {call}({listed}::{name}), so an effect with it would do nothing")
    return problems


CHECKS = [
    (
        "Effects",
        [check_effects_end, check_effects_fit_together, check_effects_are_given_and_seen, check_reactions, check_effects_are_asked_for],
    )
]
