"""Checks what the build says about the server and the client: it has to follow from the code."""

from __future__ import annotations

from conftest import Copy, real

from dragon_ontology import sides
from dragon_ontology.model import load


def side(o, name: str) -> str | None:
    return sides.of_class(o, o.classes[name])


def test_crates_are_where_they_are_needed() -> None:
    o = real()
    assert {crate: sides.of_crate(o, crate) for crate in sides.crates(o)} == {
        "client": "client",
        "packs": "client",
        "render": "client",
        "rig": "client",
        "deeds": "server",
        "sim": "server",
        "core": "both",
        "defs": "both",
        "flight": "both",
        "looks": "both",
        "protocol": "both",
        "world": "both",
        "tools": "tools",
        "trainer": "tools",
    }


def test_definitions_are_where_they_are_read() -> None:
    o = real()
    assert [side(o, name) for name in ("Biting", "KeyPose", "Body", "Clock")] == ["server"] * 4
    assert [side(o, name) for name in ("CameraFeel", "Plant", "LookoutDragon")] == ["client"] * 3
    assert [side(o, name) for name in ("Aiming", "Creature", "Scenery", "Weather")] == ["both"] * 4
    assert (side(o, "BalanceTarget"), side(o, "Place")) == ("tools", "build")
    # The client has herds of its own, which are how animals move in the picture.
    assert side(o, "Region") == "server"


def test_a_definition_changes_sides_with_the_code(copy: Copy) -> None:
    assert side(load(copy.root), "Healing") == "server"
    copy.append("crates/client/src/hints.rs", "fn rests(defs: &Definitions) -> f32 {\n    defs.healing.rests_seconds\n}")
    sides.reads.cache_clear()
    assert side(load(copy.root), "Healing") == "both"


def test_a_comment_or_a_test_moves_nothing(copy: Copy) -> None:
    copy.append("crates/client/src/hints.rs", "// defs.healing\n#[cfg(test)]\nmod more {\n    use defs::Healing;\n}")
    sides.reads.cache_clear()
    assert side(load(copy.root), "Healing") == "server"
