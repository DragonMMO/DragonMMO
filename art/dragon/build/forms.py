"""One dragon, three shapes: the grown male that shape.py, wings.py and parts.py describe, the hatchling (baby.py) and the
grown female (female.py). Every vertex of one has its twin in the others. DRAGON_FORM says which one those modules describe."""
import importlib, os, sys
from types import SimpleNamespace
MODULES = ("shape", "regions", "wings", "parts", "detail", "rig")
SPINES = None                                                    # (name, trunk row) of every spine on the male


def load(form):
    """Fresh copies of the anatomy modules for one shape."""
    old = os.environ.get("DRAGON_FORM"); kept = {m: sys.modules.pop(m, None) for m in MODULES}; os.environ["DRAGON_FORM"] = form
    try: return SimpleNamespace(**{m: importlib.import_module(m) for m in MODULES})
    finally:
        for m in MODULES:
            sys.modules.pop(m, None)
            if kept[m]: sys.modules[m] = kept[m]
        os.environ.pop("DRAGON_FORM")
        if old is not None: os.environ["DRAGON_FORM"] = old


def spines():
    """All shapes grow their spines on the same trunk rows."""
    global SPINES
    if SPINES is None: SPINES = [(n, i) for n, _, i in load("male").parts.spine_rows()]
    return SPINES


def swap(g, what):
    """Called by the anatomy modules at the end of their import. what: anatomy, wing or hard."""
    form = os.environ.get("DRAGON_FORM", "male")
    if form != "male": getattr(importlib.import_module(form), what)(g)
