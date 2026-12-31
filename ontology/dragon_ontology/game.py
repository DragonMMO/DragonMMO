"""Checks of the game's own rules that need several definitions or systems at once."""

from __future__ import annotations

import itertools
import math

from .model import Ontology, enforces

# Half of the island's map, in metres. The files of the island have the same size: see TILES in crates/world/src/island.rs.
HALF_MAP = 4096.0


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


CHECKS = [("Game", [check_air_moves_nobody, check_pastures, check_no_system_knows_the_player])]
