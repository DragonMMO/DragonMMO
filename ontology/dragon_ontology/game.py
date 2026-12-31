"""Checks of the game's own rules that need several definitions or systems at once."""

from __future__ import annotations

import itertools
import math
import re

from .code import sources
from .model import Ontology, enforces

# Half of the island's map, in metres. The files of the island have the same size: see TILES in crates/world/src/island.rs.
HALF_MAP = 4096.0
# Which tree or rock has which number, as the last build left it.
TILE_NUMBERS = "ontology/tile-numbers.txt"


@enforces("Game 5")
def check_air_moves_nobody(o: Ontology) -> list[str]:
    """No system that moves dragons knows the weather."""
    movers = [system for system in o.systems() if "Body" in system["writes"]]
    problems = [f"{o.at(s.name)} changes Body and uses Weather, but no wind moves a dragon" for s in movers if "Weather" in s["uses"]]
    return problems if movers else ["no system changes Body, so nothing can be said about what moves dragons"]


@enforces("Game 6")
def check_pastures(o: Ontology) -> list[str]:
    """Each pasture is on the map, has sheep, and is apart from all others."""
    problems = []
    flocks = o.all("Flock")
    for flock in flocks:
        far = max(abs(flock["pastureEast"]), abs(flock["pastureSouth"])) + flock["roamMetres"]
        if far > HALF_MAP:
            problems.append(f"{o.at(flock.name)} grazes {far - HALF_MAP:.0f} m beyond the edge of the map")
        if not flock["rams"] + flock["ewes"] + flock["lambs"]:
            problems.append(f"{o.at(flock.name)} has no sheep")
        if flock["lambs"] and not flock["ewes"]:
            problems.append(f"{o.at(flock.name)} has lambs, but no ewe that they could stay with")
    for one, other in itertools.combinations(flocks, 2):
        apart = math.hypot(one["pastureEast"] - other["pastureEast"], one["pastureSouth"] - other["pastureSouth"])
        if apart < one["roamMetres"] + other["roamMetres"]:
            problems.append(f"{o.at(one.name)} and {other.name} graze on the same land")
    return problems


@enforces("Systems 5")
def check_no_system_knows_the_player(o: Ontology) -> list[str]:
    """No system asks whether a dragon has a player. Only orders and snapshots know that."""
    keys = ("reads", "writes", "onlyWith", "onlyWithout")
    return [f"{o.at(s.name)} {key} Pilot, but dragons are all alike to a system" for s in o.systems() for key in keys if "Pilot" in s[key]]


def tile_numbers(o: Ontology) -> str:
    return "".join(f"{entry['tileNumber']} {entry.name}\n" for entry in o.all("Scenery"))


@enforces("Game 9")
def check_scenery_numbers(o: Ontology) -> list[str]:
    """The numbers of trees and rocks go from nothing on without a gap, and those of the last build stay as they were."""
    entries = o.all("Scenery")
    wrong = [(place, entry) for place, entry in enumerate(entries) if entry["tileNumber"] != place]
    if wrong:
        place, entry = wrong[0]
        return [f"{o.at(entry.name)} has the tileNumber {entry['tileNumber']}, but its place in the list is {place}"]
    path = o.root / TILE_NUMBERS
    if not path.is_file():
        return [f"{TILE_NUMBERS} is missing, and only it says which numbers the island uses: get it back from Git"]
    now = [*tile_numbers(o).splitlines(), *[None] * len(entries)]
    for before, after in zip(path.read_text(encoding="utf-8").splitlines(), now, strict=False):
        if before != after:
            return [
                f"the files of the island know number {before}, but now it is {after or 'nothing'}. New ones go to the end. "
                f"After `tools island` has made all tiles again, delete the lines in {TILE_NUMBERS} that no longer hold"
            ]
    return []


def check_wingbeat(o: Ontology) -> list[str]:
    """The moments of a wingbeat are in the order of time, and the first is the highest point."""
    beat = o.one("Wingbeat")
    times = [moment["at"] for moment in beat["moments"]] if beat else [0.0]
    problems = [
        f"{o.at('TheWingbeat')} goes from {a:g} back to {b:g}: moments are in the order of time"
        for a, b in itertools.pairwise(times)
        if a >= b
    ]
    return problems + ([f"{o.at('TheWingbeat')} must begin at 0, with the highest point"] if times[0] != 0 else [])


ALWAYS = "Anywhere"


@enforces("Game 11")
def check_keys(o: Ontology) -> list[str]:
    """No key does two things in one situation, and every action has a key."""
    problems = []
    seen: list[tuple[str, str, str]] = []
    for binding in o.all("KeyBinding"):
        for key in binding["keys"]:
            for other, situation, name in seen:
                if key == other and (ALWAYS in (situation, binding["situation"]) or situation == binding["situation"]):
                    problems.append(f"{o.at(binding.name)} and {name} both use {key}, in the same situation")
            seen.append((key, binding["situation"], binding.name))
        if (binding["does"] == "Go") != bool(binding["goesTo"]):
            problems.append(f"{o.at(binding.name)} must have goesTo exactly if it does Go")
    done = {binding["does"] for binding in o.all("KeyBinding")}
    actions = o.classes["KeyBinding"].fields["does"].choices if "KeyBinding" in o.classes else ()
    return problems + [f"nothing in the data has a key for {action}" for action in actions if action not in done]


# Actions that change the world at once or look under the hood. Whoever plays could cheat with them, or be confused.
FOR_DEVELOPERS = ("Go", "Later", "Earlier", "Younger", "Older", "Numbers", "Transport", "Reload", "Style")
FOR_DEVELOPERS += ("Tune", "TuneUp", "TuneDown", "TuneLess", "TuneMore", "TuneBefore", "TuneNext", "TuneBack", "TuneExport")
DEVELOPER_FILES = ("crates/client/src/developer.rs", "crates/client/src/developer/")
TEST_ORDERS = ("Move", "SetHour", "SetMass", "SetStyle")
ON_A_KEYBOARD = {"BracketLeft": "[", "BracketRight": "]"}


def caption(key: str) -> str:
    """What is written on a key: KeyT is T, and Digit1 is 1."""
    return ON_A_KEYBOARD.get(key, key.removeprefix("Key").removeprefix("Digit"))


@enforces("Release 1")
def check_testing_stays_out(o: Ontology) -> list[str]:
    """Keys for testing are only in builds for developers, and only the files of that feature send orders that are for testing."""
    problems = []
    for binding in o.all("KeyBinding"):
        if binding["does"] in FOR_DEVELOPERS and not binding["forDevelopers"]:
            problems.append(f"{o.at(binding.name)} does {binding['does']}, so it needs forDevelopers")
    theirs, mine = set(), set()
    for binding in o.all("KeyBinding"):
        (mine if binding["forDevelopers"] else theirs).update(caption(key) for key in binding["keys"])
    testing = mine - theirs
    for line in o.all("HelpLine"):
        told = sorted(testing & set(re.findall(r"[A-Za-z]+\d*|\d|[\[\]]", line["aboutKeys"])))
        if told and not line["helpsDevelopers"]:
            problems.append(f"{o.at(line.name)} tells everyone about {told[0]}, which is only for testing, so it needs helpsDevelopers")
    for source in sources(o.root, "crates/client/src"):
        if source.path.startswith(DEVELOPER_FILES) or source.path.endswith("/tests.rs"):
            continue
        if found := re.search(r"\bCommand::[*{]|\bCommand as \w+", source.game):
            problems.append(f"{source.path} says `{found[0]}`, which hides what it sends: write Command:: and the name each time")
        for order in TEST_ORDERS:
            if re.search(rf"\bCommand::{order}\b", source.game):
                problems.append(f"{source.path} sends Command::{order}, which is only for testing: that belongs in developer.rs")
    main = next((source for source in sources(o.root, "crates/client/src") if source.path.endswith("/main.rs")), None)
    if main is None or '#[cfg(feature = "developer")]\nmod developer;' not in main.text:
        problems.append('crates/client/src/main.rs must have `mod developer` behind #[cfg(feature = "developer")]')
    return problems


CHECKS = [
    (
        "Game",
        [
            check_air_moves_nobody,
            check_pastures,
            check_no_system_knows_the_player,
            check_scenery_numbers,
            check_wingbeat,
            check_keys,
            check_testing_stays_out,
        ],
    )
]
