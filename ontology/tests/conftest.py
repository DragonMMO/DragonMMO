"""What the tests share: a copy of the repository's ontology and code to break, and the shape of a case that breaks it."""

from __future__ import annotations

import functools
import json
import shutil
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

import pytest

from dragon_ontology.cli import ROOT, find_problems
from dragon_ontology.model import Ontology, load


@functools.cache
def real() -> Ontology:
    """The ontology as it is in the repository, read once. Nothing may change it: use a Copy for that."""
    return load(ROOT)


class Copy:
    """A copy to break."""

    def __init__(self, root: Path) -> None:
        self.root = root
        shutil.copytree(ROOT / "ontology", root / "ontology", ignore=shutil.ignore_patterns(".venv", "tests", "__pycache__", ".*cache"))
        shutil.copytree(ROOT / "crates", root / "crates", ignore=shutil.ignore_patterns("*.wgsl", "*.bin", "target"))

    def _file_with(self, name: str) -> tuple[Path, dict]:
        for path in sorted((self.root / "ontology/data").rglob("*.jsonld")):
            document = json.loads(path.read_text(encoding="utf-8"))
            if any(node["@id"] == f"dragon:{name}" for node in document["@graph"]):
                return path, document
        raise KeyError(name)

    def set(self, name: str, **fields: object) -> None:
        """Changes fields of one entry. None removes a field."""
        path, document = self._file_with(name)
        node = next(node for node in document["@graph"] if node["@id"] == f"dragon:{name}")
        for key, value in fields.items():
            if value is None:
                del node[key]
            else:
                node[key] = value
        path.write_text(json.dumps(document), encoding="utf-8")

    def remove(self, name: str) -> None:
        path, document = self._file_with(name)
        document["@graph"] = [node for node in document["@graph"] if node["@id"] != f"dragon:{name}"]
        path.write_text(json.dumps(document), encoding="utf-8")

    def twin(self, name: str, new: str, **fields: object) -> None:
        """Adds an entry like another one."""
        path, document = self._file_with(name)
        node = next(node for node in document["@graph"] if node["@id"] == f"dragon:{name}")
        document["@graph"].append({**node, "@id": f"dragon:{new}", **fields})
        path.write_text(json.dumps(document), encoding="utf-8")

    def edit(self, where: str, old: str, new: str) -> None:
        """Changes the first place that some text is at, in a file."""
        path = self.root / where
        text = path.read_text(encoding="utf-8")
        assert old in text, f"{where} no longer has {old!r}"
        path.write_text(text.replace(old, new, 1), encoding="utf-8")

    def append(self, where: str, text: str) -> None:
        path = self.root / where
        before = path.read_text(encoding="utf-8") if path.exists() else ""
        path.write_text(before + "\n" + text, encoding="utf-8")

    def bring(self, *files: str) -> None:
        """Files that only a page needs, which aren't in the copy otherwise."""
        for file in files:
            (self.root / file).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / file, self.root / file)

    def problems(self) -> list[str]:
        return find_problems(load(self.root))


@dataclass(frozen=True)
class Case:
    """One way to break it, and what the build must say about that. `holds` names the check or shape that has to say it."""

    break_it: Callable[[Copy], object]
    expected: str
    holds: str | None = None

    def check(self, copy: Copy) -> None:
        self.break_it(copy)
        problems = copy.problems()
        assert any(self.expected in problem for problem in problems), problems


@pytest.fixture
def copy(tmp_path: Path) -> Copy:
    return Copy(tmp_path)
