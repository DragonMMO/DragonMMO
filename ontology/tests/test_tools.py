"""The tools around the build: taking numbers over from the tune panel, the release check and the replays."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest
from conftest import Copy, real

from dragon_ontology import cli, knobs, release, replay
from dragon_ontology.cli import ROOT
from dragon_ontology.code import sources
from dragon_ontology.game import DEVELOPER_FILES
from dragon_ontology.model import OntologyError, load


def changes(copy: Copy, *listed: tuple[str, str, object]) -> Path:
    """What the panel would write if nobody has changed the data since."""
    o, path = load(copy.root), copy.root / "tuned.json"

    def now(entry: str, field: str) -> object:
        try:
            return knobs.value_at(o.entry(entry), field)
        except (KeyError, IndexError):
            return 0.0

    path.write_text(
        json.dumps({"changes": [{"entry": e, "field": f, "value": v, "was": now(e, f)} for e, f, v in listed]}), encoding="utf-8"
    )
    return path


def test_every_data_file_is_written_the_way_the_tune_panel_would_write_it() -> None:
    """So that taking over one number changes one line."""
    for path in sorted((ROOT / "ontology/data").rglob("*.jsonld")):
        text = path.read_text(encoding="utf-8")
        assert knobs.written(json.loads(text)) == text, path.name


def test_numbers_get_back_into_the_data(copy: Copy, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(cli, "ROOT", copy.root)
    monkeypatch.setattr(cli, "build", lambda check_only: 0)
    path = changes(
        copy, ("TheDiet", "rawIsWorth", 1.1), ("TheWingbeat", "moments[2].wings.up", -31.0), ("TheFireSpread", "groundBurns.Moss", 0.6)
    )
    assert cli.apply(path) == 0
    o = load(copy.root)
    assert o.entry("TheDiet")["rawIsWorth"] == 1.1
    assert o.entry("TheWingbeat")["moments"][2]["wings"]["up"] == -31.0
    assert o.entry("TheFireSpread")["groundBurns"]["Moss"] == 0.6


@pytest.mark.parametrize(
    ("change", "expected"),
    [
        (("TheDiet", "rawIsWorth", 1.9), "Toasted meat is worth more than raw meat"),
        (("TheDiet", "rawIsWorth", "a lot"), "must be a number"),
        (("TheMoon", "rawIsWorth", 1.0), "changes TheMoon, which there isn't"),
        (("TheWingbeat", "moments[9].wings.up", 1.0), "changes TheWingbeat.moments[9].wings.up, which there isn't"),
    ],
)
def test_numbers_that_break_a_rule_change_nothing(
    copy: Copy, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str], change: tuple[str, str, object], expected: str
) -> None:
    monkeypatch.setattr(cli, "ROOT", copy.root)
    before = {path: path.read_bytes() for path in (copy.root / "ontology/data").rglob("*.jsonld")}
    assert cli.apply(changes(copy, change)) == 1
    said = capsys.readouterr().err
    assert expected in said and "nothing was changed" in said
    assert before == {path: path.read_bytes() for path in (copy.root / "ontology/data").rglob("*.jsonld")}


def noted(path: Path, **was: object) -> Path:
    """Says for some fields what they were when somebody began to change them."""
    listed = json.loads(path.read_text(encoding="utf-8"))
    for one in listed["changes"]:
        one["was"] = was[one["field"].split(".")[-1].split("[")[0]]
    path.write_text(json.dumps(listed), encoding="utf-8")
    return path


def test_numbers_that_somebody_else_changed_meanwhile_stay(
    copy: Copy, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """Somebody changes a number in the game, and another one changes it in the data before that is saved."""
    monkeypatch.setattr(cli, "ROOT", copy.root)
    monkeypatch.setattr(cli, "build", lambda check_only: 0)
    began = load(copy.root).entry("TheDiet")["rawIsWorth"]
    copy.set("TheDiet", rawIsWorth=began + 0.01)
    needs = copy.root / "ontology/data/dragon/needs.jsonld"
    before = needs.read_bytes()
    assert cli.apply(noted(changes(copy, ("TheDiet", "rawIsWorth", 1.1)), rawIsWorth=began)) == 1
    said = capsys.readouterr().err
    assert "TheDiet.rawIsWorth is" in said and "in the data by now" in said and needs.read_bytes() == before
    assert cli.apply(noted(changes(copy, ("TheDiet", "rawIsWorth", 1.1)), rawIsWorth=began + 0.01)) == 0
    assert load(copy.root).entry("TheDiet")["rawIsWorth"] == 1.1


def test_changes_from_an_older_game_are_refused(copy: Copy) -> None:
    """They don't say what the numbers were, so nobody could tell whether somebody else has changed them."""
    path = changes(copy, ("TheDiet", "rawIsWorth", 1.1), ("TheDiet", "fullBellyMinutes", 31.0))
    listed = json.loads(path.read_text(encoding="utf-8"))
    del listed["changes"][1]["was"]
    path.write_text(json.dumps(listed), encoding="utf-8")
    with pytest.raises(OntologyError, match="from an older game"):
        knobs.tuned(load(copy.root), path)


def test_what_the_game_says_a_number_was_need_not_be_exact() -> None:
    """It has most of them with 32 bits, and a value that isn't written has its default."""
    o = real()
    beat = o.entry("TheWingbeat")["moments"][2]["wings"]["up"]
    assert knobs.moved_on(o, {}, "TheWingbeat", "moments[2].wings.up", beat * (1 + 1e-8)) is None
    assert "moments[2].wings.up is" in (knobs.moved_on(o, {}, "TheWingbeat", "moments[2].wings.up", beat + 1.0) or "")
    assert knobs.moved_on(o, {"muteUnfocused": True}, "TheSoundMix", "muteUnfocused", True) is None
    assert knobs.moved_on(o, {"muteUnfocused": True}, "TheSoundMix", "muteUnfocused", False)


def test_a_failed_save_leaves_what_others_wrote(copy: Copy, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(cli, "ROOT", copy.root)
    needs = copy.root / "ontology/data/dragon/needs.jsonld"

    def fails(check_only: bool) -> int:
        needs.write_text(needs.read_text(encoding="utf-8") + "\n", encoding="utf-8")
        return 1

    monkeypatch.setattr(cli, "build", fails)
    assert cli.apply(changes(copy, ("TheDiet", "rawIsWorth", 1.1))) == 1
    said = capsys.readouterr().err
    assert needs.read_text(encoding="utf-8").endswith("\n\n") and "was changed meanwhile" in said and "nothing was changed" not in said


def test_a_build_that_fails_puts_the_numbers_back(copy: Copy, monkeypatch: pytest.MonkeyPatch) -> None:
    """Also when the numbers are fine and the code isn't, or when somebody stops it."""
    monkeypatch.setattr(cli, "ROOT", copy.root)
    needs = copy.root / "ontology/data/dragon/needs.jsonld"
    before = needs.read_bytes()
    seen = []

    def fails(check_only: bool) -> int:
        seen.append(needs.read_bytes() != before)
        return 1

    def stops(check_only: bool) -> int:
        seen.append(needs.read_bytes() != before)
        raise KeyboardInterrupt

    path = changes(copy, ("TheDiet", "rawIsWorth", 1.1))
    monkeypatch.setattr(cli, "build", fails)
    assert cli.apply(path) == 1
    monkeypatch.setattr(cli, "build", stops)
    with pytest.raises(KeyboardInterrupt):
        cli.apply(path)
    assert seen == [True, True] and needs.read_bytes() == before


def test_cargo_builds_in_one_place(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    root = tmp_path.resolve()
    monkeypatch.setattr(cli, "ROOT", root)
    for said, wanted in (("", "target"), ("build/here", "build/here"), ("../beside", "../beside")):
        monkeypatch.setenv("CARGO_TARGET_DIR", said)
        assert cli.target() == (root / wanted).resolve()
    monkeypatch.delenv("CARGO_TARGET_DIR")
    assert cli.target() == root / "target"
    # This PC has its own place for that, and the variable still counts more.
    (root / ".cargo").mkdir()
    (root / ".cargo/local.toml").write_text('[build]\ntarget-dir = "../own"\n', encoding="utf-8")
    assert cli.target() == (root / "../own").resolve()
    monkeypatch.setenv("CARGO_TARGET_DIR", "said")
    assert cli.target() == root / "said"


def test_a_file_that_the_panel_did_not_write_is_refused(copy: Copy) -> None:
    (copy.root / "tuned.json").write_text("[]", encoding="utf-8")
    with pytest.raises(OntologyError, match="is not a file that the tune panel wrote"):
        knobs.tuned(load(copy.root), copy.root / "tuned.json")


def test_the_panel_has_every_number_that_counts_at_once() -> None:
    text = knobs.knobs(real())
    assert '"fullBellyMinutes"' in text and '"moments[5].wings.tail"' in text and '"groundBurns.Earth"' in text
    # These only count after a restart.
    assert "Flock_Meadow" not in text and "Scenery_" not in text


def test_the_panel_knows_the_rules_between_numbers() -> None:
    """All of those in the shapes, also inside of parts, with the words of the shape."""
    o = real()
    flock = next(iter(o.all("SheepLife")))
    listed = list(knobs.rules_between(o, flock))
    assert ("fleeMetres", "noticeMetres", False) in [rule[:3] for rule in listed]
    assert ("climbSlope", "climbSlopeAtMost", True) in [rule[:3] for rule in listed]
    assert all("Sheep walk slower than they trot" in rule[3] for rule in listed)
    text = knobs.knobs(o)
    shown = [entry for entry in o.entries.values() if f'entry: "{entry.name}"' in text]
    wanted = sum(len(list(knobs.rules_between(o, entry))) for entry in shown)
    assert text.count("Between {") == wanted > 30


def test_the_panel_groups_numbers_by_their_file() -> None:
    o = real()
    assert knobs.topic(o, o.entry("TheFireBreath")) == "Dragon, fire" and knobs.topic(o, o.entry("TheSheepLife")) == "Sheep"


def test_a_release_with_tools_for_developers_is_refused(tmp_path: Path) -> None:
    program = tmp_path / "client.exe"
    program.write_bytes(b"\0game\0Messages travel through\0")
    assert "tool for developers" in release.program_problems(program)[0]
    program.write_bytes(b"\0game\0crates/egui/src/context.rs\0")
    assert "egui" in release.program_problems(program)[0]
    program.write_bytes(b"\0game\0")
    assert release.program_problems(program) == []
    assert "there is no" in release.program_problems(tmp_path / "nothing")[0]


def test_the_marks_of_developer_tools_are_in_their_files() -> None:
    """Or the release check would look for words that no build has."""
    folder = ROOT / "crates/client/src"
    files = [folder / "developer.rs", *(folder / "developer").glob("*.rs")]
    text = b"".join(path.read_bytes() for path in files)
    assert all(mark in text for mark in release.MARKS)


def test_no_other_file_has_a_mark_of_developer_tools() -> None:
    """Or the release check would refuse every build. A comment never gets into a program."""
    for source in sources(ROOT, "crates"):
        if "/src/" not in source.path or source.path.startswith((*DEVELOPER_FILES, "crates/render/src/overlay.rs")):
            continue
        said = "".join(" " if comment.strip() else letter for letter, comment in zip(source.text, source.comments, strict=True))
        assert [mark for mark in release.MARKS if mark.decode() in said] == [], source.path


def test_a_release_of_something_that_nobody_has_is_refused(tmp_path: Path) -> None:
    subprocess.run(["git", "init", "-q"], cwd=tmp_path, check=True)
    (tmp_path / "tuned.json").write_text("{}", encoding="utf-8")
    problems = " ".join(release.state_problems(tmp_path))
    assert "aren't committed: tuned.json" in problems and "from the tune panel" in problems and "push it first" in problems


def test_replays_say_what_is_missing(tmp_path: Path) -> None:
    assert replay.compare(tmp_path, tmp_path / "target", "baseline") == (
        False,
        "the island is missing. Get it with: cargo run --release -p tools -- fetch",
    )
    (tmp_path / "assets/island").mkdir(parents=True)
    subprocess.run(["git", "init", "-q"], cwd=tmp_path, check=True)
    assert replay.compare(tmp_path, tmp_path / "target", "baseline") == (False, "git doesn't know baseline")


def test_a_version_from_before_the_recorder_is_named(tmp_path: Path) -> None:
    (tmp_path / "assets/island").mkdir(parents=True)
    said = ["-c", "user.name=a", "-c", "user.email=a@example.com", "commit", "-q", "--allow-empty", "-m", "old"]
    for command in (["init", "-q", "-b", "main"], said):
        subprocess.run(["git", *command], cwd=tmp_path, check=True)
    same, why = replay.compare(tmp_path, tmp_path / "target", "main")
    assert not same and "main is older than the recorder in crates/sim/examples/record" in why
    # The checkout that it made for that is gone again.
    listed = subprocess.run(["git", "worktree", "list"], cwd=tmp_path, check=True, capture_output=True, text=True).stdout
    assert len(listed.splitlines()) == 1


def test_a_replay_compares_with_main() -> None:
    """Everybody has that. A tag may be in one fork only."""
    assert cli.arguments(["replay"]).version == "main"
