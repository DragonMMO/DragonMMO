"""Checks of the game's own rules that need several definitions or systems at once."""

from __future__ import annotations

import itertools
import math
import re

from .code import closes, sources
from .model import ANIMALS, CREATURE_NUMBERS, Ontology, enforces, numbered_before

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
def check_regions(o: Ontology) -> list[str]:
    """Each region is on the map, has room for all its herds, and only animals that there are, with mothers for the young."""
    problems = []
    counts = {"Male": "males", "Female": "females", "Young": "young"}
    for region in o.all("Region"):
        at, room = o.at(region.name), 0.0
        for area in region["areas"]:
            far = max(abs(area["areaEast"]), abs(area["areaSouth"])) + area["areaMetres"]
            if far > HALF_MAP:
                problems.append(f"{at} goes {far - HALF_MAP:.0f} m beyond the edge of the map")
            room += math.pi * area["areaMetres"] ** 2
        if not region["residents"] and not region["regionShoals"]:
            problems.append(f"{at} has nobody who lives there")
        needed = sum(one["shoalsHere"] * math.pi * one["shoalRoam"] ** 2 for one in region["regionShoals"])
        for one in region["residents"]:
            creature = o.entries[one["creature"]]
            needed += one["herdsHere"] * math.pi * one["roamMetres"] ** 2
            if not any(one[count] for count in counts.values()):
                problems.append(f"{at} has herds of {creature['creatureName']} without animals")
            if one["young"] and not one["females"]:
                problems.append(f"{at} has young {creature['creatureName']}, but no female that they could stay with")
            known = {form["form"] for form in creature["forms"]}
            problems += [
                f"{at} has {count} of {creature['creatureName']}, but {creature.name} has no form {form}"
                for form, count in counts.items()
                if one[count] and form not in known
            ]
        # Herds keep apart, and much of the land is too steep, too wet or too thick with trees.
        if needed * 4 > room:
            problems.append(f"{at} is too small: its herds need {needed * 4 / 1e6:.1f} square kilometres, and it has {room / 1e6:.1f}")
    for habitat in o.all("Habitat"):
        for least, most in (("gentlestSlope", "steepestSlope"), ("leastTrees", "mostTrees"), ("lowestGround", "highestGround")):
            if habitat[least] >= habitat[most]:
                problems.append(f"{o.at(habitat.name)} has no ground between {least} {habitat[least]:g} and {most} {habitat[most]:g}")
    for water in o.all("FishWater"):
        for least, most in (("shallowestWater", "deepestWater"), ("slowestWater", "fastestWater")):
            if water[least] >= water[most]:
                problems.append(f"{o.at(water.name)} has no water between {least} {water[least]:g} and {most} {water[most]:g}")
    return problems


def creature_numbers(o: Ontology) -> str:
    return "".join(f"{number} {entry.name}\n" for sort in ANIMALS for number, entry in enumerate(o.all(sort)))


@enforces("Saves 3")
def check_creature_numbers(o: Ontology) -> list[str]:
    """A creature keeps its number. One that is gone would give its number to another one."""
    if not (o.root / CREATURE_NUMBERS).is_file():
        return [f"{CREATURE_NUMBERS} is missing. Without it, a creature could get the number of another one. Get it back from Git"]
    return [
        f"{name} is gone, but saves know it by its number. Take its line out of {CREATURE_NUMBERS} and raise saveVersion"
        for name in numbered_before(o)
        if name not in o.entries
    ]


def check_creatures(o: Ontology) -> list[str]:
    """Each creature has a file called like it and no form twice, runs faster than it walks, and climbs the ground that it likes."""
    problems, names = [], {}
    for entry in (entry for sort in ANIMALS for entry in o.all(sort)):
        name, file = entry["creatureName"], o.files[entry.name]
        if name in names:
            problems.append(f"{o.at(entry.name)} has the same creatureName as {names[name]}")
        names[name] = entry.name
        if file != f"data/creatures/{name}.jsonld":
            problems.append(f"{o.at(entry.name)} belongs into a file of its own, data/creatures/{name}.jsonld")
    for entry in o.all("Creature"):
        forms = [form["form"] for form in entry["forms"]]
        problems += [f"{o.at(entry.name)} has the form {form} twice" for form in sorted({f for f in forms if forms.count(f) > 1})]
        moves = o.entries[entry["temperament"]]["moves"]
        problems += [
            f"{o.at(entry.name)} walks faster than it runs as {form['form']}"
            for form in entry["forms"]
            if moves["walkSpeed"] * form["walksFaster"] >= moves["runSpeed"] * form["runsFaster"]
        ]
        likes, climbs = o.entries[entry["habitat"]]["steepestSlope"], math.degrees(math.atan(moves["climbSlope"]))
        if likes > climbs:
            problems.append(f"{o.at(entry.name)} likes ground of up to {likes:g} degrees, but climbs only {climbs:.0f}")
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


@enforces("Game 15")
def check_looks_are_only_looks(o: Ontology) -> list[str]:
    """No system knows how a dragon looks. The dice for it are for whoever makes a new dragon."""
    keys = {
        "Appearance": ("reads", "writes", "onlyWith", "onlyWithout"),
        "TraitRange": ("uses",),
        "StyleGroup": ("uses",),
        "KnownLook": ("uses",),
    }
    return [
        f"{o.at(s.name)} {key} {name}, but a look is only a look"
        for s in o.systems()
        for name in keys
        for key in keys[name]
        if name in s[key]
    ]


def check_styles(o: Ontology) -> list[str]:
    """What a style or a known look sets is a value that its trait can have, once, and chance can take some style of each group."""
    problems = []
    ranges = {entry["traitName"]: entry for entry in o.all("TraitRange")}
    for entry in [*o.all("StyleGroup"), *o.all("KnownLook")]:
        for part in entry.walk():
            values = part["sets"] if "sets" in part.cls.fields else ()
            names = [value["trait"] for value in values]
            problems += [f"{o.at(part.label)} sets {name} twice" for name in sorted({name for name in names if names.count(name) > 1})]
            for value in values:
                about = ranges[value["trait"]]
                least, most = about["traitLeast"], about["traitMost"]
                for end in (value["valueFrom"], value["valueTo"]):
                    if not least <= end <= most:
                        problems.append(f"{o.at(value.label)} sets {value['trait']} to {end:g}, but that goes from {least:g} to {most:g}")
    for group in o.all("StyleGroup"):
        if not sum(style["often"] for style in group["styles"]):
            problems.append(f"{o.at(group.name)} has no style that chance could take: one of them needs more than nothing in often")
    return problems


ALWAYS = "Anywhere"


@enforces("Game 11")
def check_keys(o: Ontology) -> list[str]:
    """No key does two things in one situation, every action has a key, and the keys of the hotbar do nothing else."""
    problems = []
    seen: list[tuple[str, str, str]] = []
    for binding in o.all("KeyBinding"):
        for key in binding["keys"]:
            for other, situation, name in seen:
                if key == other and (ALWAYS in (situation, binding["situation"]) or situation == binding["situation"]):
                    problems.append(f"{o.at(binding.name)} and {name} both use {key}, in the same situation")
            seen.append((key, binding["situation"], binding.name))
    slots: dict[str, str] = {}
    for slot in o.all("HotbarSlot"):
        others = [name for key, _, name in seen if key == slot["slotKey"]] + [slots[key] for key in slots if key == slot["slotKey"]]
        if others:
            problems.append(f"{o.at(slot.name)} and {others[0]} both use {slot['slotKey']}, and the key of a slot does nothing else")
        slots[slot["slotKey"]] = slot.name
    done = {binding["does"] for binding in o.all("KeyBinding")}
    actions = o.classes["KeyBinding"].fields["does"].choices if "KeyBinding" in o.classes else ()
    return problems + [f"nothing in the data has a key for {action}" for action in actions if action not in done]


@enforces("Game 10")
def check_abilities(o: Ontology) -> list[str]:
    """No ability is in two slots, each one has a slot, and the client does something for it exactly if nothing is planned."""
    problems = []
    slots: dict[str, str] = {}
    for slot in o.all("HotbarSlot"):
        if slot["holds"] and (other := slots.setdefault(slot["holds"], slot.name)) != slot.name:
            problems.append(f"{o.at(slot.name)} and {other} both hold {slot['holds']}")
    main = next((source.game for source in sources(o.root, "crates/client/src") if source.path.endswith("/main.rs")), "")
    # Hints and the help name abilities too. Only this function does something for them.
    starts = re.search(r"\bfn does\b[^{]*\{", main)
    does_it = main[starts.end() : closes(main, starts.end())] if starts else ""
    for ability in o.all("Ability"):
        name = ability["ability"]
        if name not in slots:
            problems.append(f"{o.at(ability.name)} is in no slot, so nobody can use it")
        does = bool(re.search(rf"\bAbilityName::{name}\b[^=;]*=>", does_it))
        if does and ability["planned"]:
            problems.append(f"{o.at(ability.name)} is planned, but crates/client/src/main.rs already does something for it")
        if not does and not ability["planned"]:
            problems.append(f"{o.at(ability.name)} does nothing in the client's main.rs: add it there, or say in planned what is missing")
    return problems


# Actions that change the world at once or look under the hood. Whoever plays could cheat with them, or be confused.
FOR_DEVELOPERS = ("Opponent", "Part", "Later", "Earlier", "Younger", "Older", "Numbers", "Transport", "Reload", "Style")
FOR_DEVELOPERS += ("AnotherLook", "Tune", "TuneUp", "TuneDown", "TuneLess", "TuneMore", "TuneBefore", "TuneNext", "TuneBack", "TuneExport")
DEVELOPER_FILES = ("crates/client/src/developer.rs", "crates/client/src/developer/")
TEST_ORDERS = ("Move", "SetHour", "SetMass", "SetStyle", "SetLook", "Duel", "Auto")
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
        (mine if binding["forDevelopers"] else theirs).update(caption(key).lower() for key in binding["keys"])
    testing = mine - theirs
    for line in o.all("HelpLine"):
        about = line["aboutKeys"].lower()
        words = set(re.findall(r"[a-z]+\d*|\d|[\[\]]", about))
        # Page Up is one key, whoever writes it as two words.
        told = sorted(key for key in testing if key in words or len(key) > 2 and key in re.sub(r"\s", "", about))
        if told and not line["helpsDevelopers"]:
            problems.append(f"{o.at(line.name)} tells everyone about {told[0]}, which is only for testing, so it needs helpsDevelopers")
    for source in sources(o.root, "crates/client/src"):
        if source.path.startswith(DEVELOPER_FILES) or source.path.endswith("/tests.rs"):
            continue
        if found := re.search(r"\bCommand\s*::\s*[*{]|\bCommand\s+as\s+\w+|=\s*(?:\w+\s*::\s*)*Command\s*;", source.game):
            problems.append(f"{source.path} says `{found[0]}`, which hides what it sends: write Command:: and the name each time")
        for order in TEST_ORDERS:
            if re.search(rf"\bCommand\s*::\s*{order}\b", source.game):
                problems.append(f"{source.path} sends Command::{order}, which is only for testing: that belongs in developer.rs")
    main = next((source for source in sources(o.root, "crates/client/src") if source.path.endswith("/main.rs")), None)
    lines = main.text.splitlines() if main else []
    # Not in a comment, and every time that it is there.
    where = [i for i, line in enumerate(main.code.splitlines() if main else []) if re.search(r"\bmod developer\b", line)]
    if not where or any(i == 0 or lines[i - 1].strip() != '#[cfg(feature = "developer")]' for i in where):
        problems.append('crates/client/src/main.rs must have `mod developer` behind #[cfg(feature = "developer")]')
    return problems


CHECKS = [
    (
        "Game",
        [
            check_air_moves_nobody,
            check_regions,
            check_creatures,
            check_creature_numbers,
            check_no_system_knows_the_player,
            check_scenery_numbers,
            check_wingbeat,
            check_looks_are_only_looks,
            check_styles,
            check_keys,
            check_abilities,
            check_testing_stays_out,
        ],
    )
]
