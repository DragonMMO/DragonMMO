"""Where each thing runs: on the server, on a client, or on both. All of it follows from the code, so nobody has to keep it true.

There is no server program yet. The server here is the simulation, `crates/sim`, which one program runs together with a client.
"""

from __future__ import annotations

import functools
import re
from pathlib import Path

from .code import GENERATED, needed, sources
from .model import Class, Ontology, enforces, snake
from .rust import is_built, is_for_tools, plural

SERVER, CLIENT, BOTH, TOOLS, BUILD = "server", "client", "both", "tools", "build"
# What the pages say about each of them, in this order.
MEANS = {
    SERVER: "The simulation in `crates/sim`. It decides what is true, and other players see that too. A server would run it. "
    "There is no such program yet, so for now each game has one inside.",
    CLIENT: "What one player sees, hears and presses. It can't change the world, only ask for that with a command.",
    BOTH: "Each side needs it for itself. For numbers that means that both have to have the same ones, or a player sees something else "
    "than what happens.",
    TOOLS: "Programs for whoever works on the game. No player runs them.",
    BUILD: "Only the ontology's build reads it. Nothing of it is in the game.",
}
# The one file of the client that has a simulation inside. With a server, messages over a network take its place.
DOOR = "crates/client/src/game.rs"
DEVELOPER = ("crates/client/src/developer.rs", "crates/client/src/developer/")


def crates(o: Ontology) -> list[str]:
    return sorted(path.parent.name for path in (o.root / "crates").glob("*/Cargo.toml"))


def reach(o: Ontology, start: str, without: str = "") -> set[str]:
    """A crate and all of ours that it needs."""
    known, found, left = set(crates(o)), set(), [start]
    while left:
        crate = left.pop()
        if crate in found or crate not in known:
            continue
        found.add(crate)
        left += [name.removeprefix("dragon_") for both in needed(o.root, crate) for name in both if name != without]
    return found


def of_crate(o: Ontology, crate: str) -> str:
    # A client has a simulation inside only as long as there is no server.
    server, client = reach(o, "sim"), reach(o, "client", without="sim")
    if crate in server and crate in client:
        return BOTH
    return SERVER if crate in server else CLIENT if crate in client else TOOLS


@functools.lru_cache(maxsize=16)
def reads(root: Path, of: frozenset[str]) -> tuple[frozenset[str], frozenset[str]]:
    """What some crates take from the definitions: types by the name of the crate that has them, and fields of whatever isn't `self`.

    Tests don't count, nor what only developers have, nor what is generated.
    """
    types: set[str] = set()
    fields: set[str] = set()
    for source in (source for crate in sorted(of) for source in sources(root, f"crates/{crate}/src")):
        if source.path in GENERATED or source.path.endswith("tests.rs") or source.path.startswith(DEVELOPER):
            continue
        for several, one in re.findall(r"\bdefs::(?:\{([^}]*)\}|(\w+))", source.game):
            types |= set(re.findall(r"\w+", several or one))
        # A field of the same name in `self` is something of its own.
        fields |= set(re.findall(r"(?<!\bself)\.\s*([a-z_]\w*)", source.game))
    return frozenset(types), frozenset(fields)


def of_definition(o: Ontology, cls: Class) -> str:
    if is_built(o, cls):
        return BUILD
    if is_for_tools(o, cls):
        return TOOLS
    if cls.client:
        return CLIENT
    name = snake(cls.name) if cls.single else plural(o, cls)

    def in_code_of(of: set[str]) -> bool:
        types, fields = reads(o.root, frozenset(of))
        return cls.name in types or name in fields

    # The body of a dragon is in a crate that both have, but only the simulation moves it.
    server = in_code_of({"sim", "flight"})
    client = in_code_of(reach(o, "client", without="sim") - reach(o, "sim"))
    # Whatever only shared code reads, such as the kinds of trees in `world`, both sides read with it.
    return BOTH if server == client else SERVER if server else CLIENT


def of_class(o: Ontology, cls: Class) -> str | None:
    """A part has no side of its own: it is where the definition is that holds it."""
    if cls.root == "Definition":
        return of_definition(o, cls)
    return SERVER if cls.root in ("Component", "WorldState", "System") else None


def of_files(o: Ontology, paths: list[str]) -> dict[str, str]:
    """For files in `crates`. Tests and examples are tools, wherever they are."""
    homes = {crate: of_crate(o, crate) for crate in crates(o)}
    return {path: homes[path.split("/")[1]] if path.split("/")[2] == "src" else TOOLS for path in paths}


@enforces("Systems 7")
def check_one_door(o: Ontology) -> list[str]:
    """Only game.rs in the client and the tools for developers know the simulation. Everything else gets snapshots and sends commands."""
    out = []
    for source in sources(o.root, "crates/client/src"):
        if source.path == DOOR or source.path.startswith(DEVELOPER) or source.path.endswith("tests.rs"):
            continue
        if re.search(r"\bsim\s*::|\buse\s+sim\b|\bextern\s+crate\s+sim\b", source.game):
            out.append(
                f"{source.path} uses the simulation, which would run on a server: take what it needs from a snapshot, or ask game.rs"
            )
    return out


CHECKS = [("Code", [check_one_door])]
