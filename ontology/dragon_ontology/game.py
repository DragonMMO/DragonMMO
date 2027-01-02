"""Checks of the game's own rules that need several definitions or systems at once."""

from __future__ import annotations

import itertools
import math
import re

from .code import closes, manifest, sources
from .model import Ontology, enforces, text_of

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
    """Each pasture is on the map, has sheep or deer, and is apart from all others."""
    problems = []
    flocks = o.all("Flock")
    for flock in flocks:
        far = max(abs(flock["pastureEast"]), abs(flock["pastureSouth"])) + flock["roamMetres"]
        if far > HALF_MAP:
            problems.append(f"{o.at(flock.name)} grazes {far - HALF_MAP:.0f} m beyond the edge of the map")
        if not flock["rams"] + flock["ewes"] + flock["lambs"] + flock["deer"]:
            problems.append(f"{o.at(flock.name)} has neither sheep nor deer")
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
# The menus are behind this one, so it can't be in them.
OPENS_THE_MENUS = "Overlay"


@enforces("Game 11")
def check_keys(o: Ontology) -> list[str]:
    """No key does two things in one situation, every action has a key or is a developer's tool in a menu, and slots share no key."""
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
    for binding in o.all("KeyBinding"):
        tool = binding["forDevelopers"] and binding["inMenu"]
        if not binding["keys"] and not tool:
            problems.append(f"{o.at(binding.name)} has no key, and only a tool for developers that is in a menu can go without")
        if binding["does"] == OPENS_THE_MENUS and not binding["keys"]:
            problems.append(f"{o.at(binding.name)} has no key, so nobody could get to the menus")
        if binding["forDevelopers"] and binding["does"] not in FOR_DEVELOPERS:
            problems.append(f"{o.at(binding.name)} keeps {binding['does']} from players. A new tool goes into FOR_DEVELOPERS in game.py")
        if bool(binding["inMenu"]) != bool(binding["menuLabel"]):
            problems.append(f"{o.at(binding.name)} needs both inMenu and menuLabel, or neither")
        if binding["forDevelopers"] and not tool and binding["does"] != OPENS_THE_MENUS:
            problems.append(f"{o.at(binding.name)} is a tool for developers, so it needs a place in a menu: say which in inMenu")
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
FOR_DEVELOPERS += ("AnotherLook", "Overlay", "Tune", "Changes")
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
        # Numpad Add is one key, whoever writes it as two words.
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


# What draws the tools for developers, and the one feature of a crate that may bring it in.
OVERLAY = "egui"
BRINGS_IT_IN = {"client": "developer", "render": "overlay"}


@enforces("Release 1")
def check_the_overlay_stays_out(o: Ontology) -> list[str]:
    """Only the features for developers bring in egui, and only the files of `developer` in the client name it."""
    problems = []
    for path in sorted((o.root / "crates").glob("*/Cargo.toml")):
        said, crate = manifest(text_of(path)), path.parent.name
        where, mine = f"crates/{crate}/Cargo.toml", BRINGS_IT_IN.get(crate)
        for table in (said, *said.get("target", {}).values()):
            for name, how in table.get("dependencies", {}).items():
                about = how if isinstance(how, dict) else {}
                if about.get("package", name).startswith(OVERLAY) and not about.get("optional"):
                    problems.append(f"{where} always needs {name}, which is only for developers: make it optional")
                if name == "render" and BRINGS_IT_IN["render"] in about.get("features", ()):
                    problems.append(
                        f"{where} always has render with its overlay: only the feature `developer` of the client may ask for it"
                    )
        for feature, needs in said.get("features", {}).items():
            brings = [
                need for need in needs if re.match(rf"(?:dep:)?{OVERLAY}|render\??/overlay$", need) or crate == "render" and need == mine
            ]
            if brings and feature != mine:
                problems.append(f"{where} brings in {brings[0]} with the feature `{feature}`, but only `{mine or 'developer'}` may do that")
    whole = o.root / "Cargo.toml"
    shared = manifest(text_of(whole)).get("workspace", {}).get("dependencies", {}) if whole.is_file() else {}
    if isinstance(shared.get("render"), dict) and BRINGS_IT_IN["render"] in shared["render"].get("features", ()):
        problems.append("Cargo.toml gives everyone render with its overlay: only the feature `developer` of the client may ask for it")
    for source in sources(o.root, "crates/client/src"):
        if not source.path.startswith(DEVELOPER_FILES) and re.search(rf"\b{OVERLAY}", source.game):
            problems.append(f"{source.path} names {OVERLAY}, which only builds for developers have: that belongs in developer.rs")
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
            check_looks_are_only_looks,
            check_styles,
            check_keys,
            check_abilities,
            check_testing_stays_out,
            check_the_overlay_stays_out,
        ],
    )
]
