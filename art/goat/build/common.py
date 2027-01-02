"""Paths and small helpers. Most of them are the sheep's (art/sheep/build), and the geometry kernel, the sculpting program and the studio are the dragon's."""
import importlib.util, os, sys

sys.dont_write_bytecode = True                                 # Blender doesn't listen to the setting for it, and the folders of others stay clean

HERE = os.path.dirname(os.path.abspath(__file__)); SHEEP, DRAGON = (os.path.normpath(os.path.join(HERE, "..", "..", n, "build")) for n in ("sheep", "dragon"))


def order():                                                    # modules here win over the sheep's, and those over the dragon's
    for q in (SHEEP, DRAGON, HERE):
        if q in sys.path: sys.path.remove(q)
    sys.path[:0] = [HERE, SHEEP, DRAGON]


def sheep(name):
    """A module of the sheep's. What it imports itself comes from here if we have a module of that name, so load ours first."""
    key = "sheep_" + name
    if key not in sys.modules:
        q = importlib.util.spec_from_file_location(key, os.path.join(SHEEP, name + ".py")); m = importlib.util.module_from_spec(q); sys.modules[key] = m; q.loader.exec_module(m); order()
    return sys.modules[key]


order()
from field import Sculpt, kernel, ptr, f32, unit, spline, rot_from  # noqa: E402,F401
_s = sheep("common")
np, ctypes, N, V, MX, ss, mix, argv, fbm, sprinkle, cells, edges, spread, scatter_on = (getattr(_s, n) for n in "np ctypes N V MX ss mix argv fbm sprinkle cells edges spread scatter_on".split())
FORMS = ("Doe", "Buck", "Kid")                                  # the doe comes first: layout, weights and rest rotations are worked out on her
SIZE = dict(Doe=1.0, Buck=1.205, Kid=.60)                       # rough scale against the doe
unit3 = lambda a: a / np.maximum(np.linalg.norm(a, axis=-1, keepdims=True), 1e-9)
file = lambda form: "Goat" + ("" if form == "Doe" else form)
