"""Checks `watch`: that good numbers reach the game, and that bad ones never do."""

from __future__ import annotations

from collections.abc import Callable
from pathlib import Path

import pytest
from conftest import Copy

from dragon_ontology import cli, watch

NEEDS = "ontology/data/dragon/needs.jsonld"
GAME = "assets/data/game.ron"


@pytest.fixture
def watcher(copy: Copy) -> watch.Watch:
    return watch.Watch(copy.root, cli.find_problems, cli.for_the_game, cli.for_people, cli.write)


@pytest.fixture
def look(copy: Copy, watcher: watch.Watch) -> Callable[[], tuple[bool, str]]:
    """Looks once, and gives what came of it and what was said. The first look has written everything."""
    for path, text in cli.for_the_game(cli.load(copy.root)).items():
        cli.write(copy.root / path, text)

    def once() -> tuple[bool, str]:
        said: list[str] = []
        return watcher.look(said.append), "\n".join(said)

    assert once()[0]
    return once


def test_a_new_number_reaches_the_game(copy: Copy, look: Callable[[], tuple[bool, str]]) -> None:
    before = (copy.root / GAME).read_text(encoding="utf-8")
    copy.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.1')
    good, said = look()
    assert good and "TheDiet.rawIsWorth: 1.0 -> 1.1" in said and "the game can have the new numbers" in said
    after = (copy.root / GAME).read_text(encoding="utf-8")
    assert "raw_is_worth: 1.1" in after and after != before
    assert "wrote docs/site/index.html" in said


@pytest.mark.parametrize(
    ("old", "new", "expected"),
    [
        ('"rawIsWorth": 1.0', '"rawIsWorth": 1.9', "Toasted meat is worth more than raw meat"),
        ('"rawIsWorth": 1.0', '"rawIsWorth": ', "needs.jsonld"),
        ('"rawIsWorth": 1.0', '"rawIsWort": 1.0', "rawIsWort is not a field of Diet"),
    ],
)
def test_a_bad_number_never_does(copy: Copy, look: Callable[[], tuple[bool, str]], old: str, new: str, expected: str) -> None:
    before = (copy.root / GAME).read_bytes()
    copy.edit(NEEDS, old, new)
    good, said = look()
    assert not good and expected in said and "The game keeps the numbers that it has" in said
    assert (copy.root / GAME).read_bytes() == before
    # And it goes on as soon as that is right again.
    copy.edit(NEEDS, new, old.replace("1.0", "1.2"))
    good, said = look()
    assert good and "TheDiet.rawIsWorth: 1.0 -> 1.2" in said


def test_what_changes_rust_waits_for_a_build(copy: Copy, look: Callable[[], tuple[bool, str]]) -> None:
    before = (copy.root / GAME).read_bytes()
    copy.edit(
        "ontology/shapes/dragon/needs.ttl", "sh:minInclusive 0.1 ; sh:maxInclusive 600.0", "sh:minInclusive 0.2 ; sh:maxInclusive 600.0"
    )
    copy.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.1')
    good, said = look()
    assert not good and "this changes Rust" in said and "dragon-ontology build" in said
    assert (copy.root / GAME).read_bytes() == before


def test_a_file_that_is_locked_is_tried_again(
    copy: Copy, watcher: watch.Watch, look: Callable[[], tuple[bool, str]], monkeypatch: pytest.MonkeyPatch
) -> None:
    before = (copy.root / GAME).read_bytes()
    copy.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.1')

    def locked(path, text: str) -> None:
        raise PermissionError(13, "Permission denied", str(path))

    monkeypatch.setattr(watcher, "write", locked)
    good, said = look()
    assert not good and "Permission denied" in said and "game.ron" in said and "tries again" in said
    assert watcher.blocked and (copy.root / GAME).read_bytes() == before
    assert look() == (False, ""), "it says that once"
    monkeypatch.setattr(watcher, "write", cli.write)
    good, said = look()
    assert good and "TheDiet.rawIsWorth: 1.0 -> 1.1" in said and watcher.blocked is None
    assert "raw_is_worth: 1.1" in (copy.root / GAME).read_text(encoding="utf-8")


def test_a_page_that_is_locked_does_not_keep_the_numbers_from_the_game(
    copy: Copy, watcher: watch.Watch, look: Callable[[], tuple[bool, str]], monkeypatch: pytest.MonkeyPatch
) -> None:
    copy.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.1')

    def locked(path, text: str) -> None:
        if path.suffix == ".html":
            raise PermissionError(13, "Permission denied", str(path))
        cli.write(path, text)

    monkeypatch.setattr(watcher, "write", locked)
    good, said = look()
    assert not good and "the game can have the new numbers" in said and "index.html" in said
    assert "keeps the numbers" not in said and "raw_is_worth: 1.1" in (copy.root / GAME).read_text(encoding="utf-8")
    monkeypatch.setattr(watcher, "write", cli.write)
    good, said = look()
    assert good and "wrote docs/site/index.html" in said


@pytest.mark.parametrize("name", [NEEDS, "ontology/schema/dragon/needs.ttl", "ontology/retired.txt", "crates/sim/src/needs.rs"])
def test_a_file_that_is_no_text_is_told(copy: Copy, look: Callable[[], tuple[bool, str]], name: str) -> None:
    whole = (copy.root / name).read_bytes()
    (copy.root / name).write_bytes(whole + b"\n# caf\xe9\n")
    good, said = look()
    assert not good and "utf-8" in said.lower() and Path(name).name in said and "The game keeps the numbers that it has" in said
    (copy.root / name).write_bytes(whole)
    assert look()[0], "and it goes on"


def test_it_goes_on_until_somebody_ends_it(copy: Copy, watcher: watch.Watch, monkeypatch: pytest.MonkeyPatch) -> None:
    """The loop itself: it looks at the start, after a change, and again while something is locked."""
    looks: list[str] = []
    steps = iter(["", "change", "", "", "locked", "free", "", "end"])

    def look() -> bool:
        looks.append("again" if watcher.blocked else "look")
        return True

    def sleep(_: float) -> None:
        step = next(steps)
        if step == "change":
            copy.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.25')
        elif step == "locked":
            watcher.blocked = "Permission denied"
        elif step == "free":
            watcher.blocked = None
        elif step == "end":
            raise KeyboardInterrupt

    monkeypatch.setattr(watcher, "look", look)
    monkeypatch.setattr(watch.time, "sleep", sleep)
    assert watcher.run() == 0
    assert looks == ["look", "look", "again"]


def test_it_sees_what_was_saved(copy: Copy) -> None:
    before = watch.stamps(copy.root)
    assert copy.root / NEEDS in before and copy.root / "ontology/rules.ttl" in before
    copy.edit(NEEDS, '"rawIsWorth": 1.0', '"rawIsWorth": 1.25')
    after = watch.stamps(copy.root)
    assert [path for path in after if after[path] != before[path]] == [copy.root / NEEDS]
    (copy.root / NEEDS).unlink()
    assert copy.root / NEEDS not in watch.stamps(copy.root)
