"""Paths and small helpers. The geometry kernel, the sculpting program and the studio are the dragon's (art/dragon/build)."""
import ctypes, os, sys
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
DRAGON = os.path.normpath(os.path.join(HERE, "..", "..", "dragon", "build"))
for q in (DRAGON, HERE):                                        # modules here win over those of the same name there
    if q in sys.path: sys.path.remove(q)
    sys.path.insert(0, q)
from field import Sculpt, kernel, ptr, f32, unit, spline, rot_from  # noqa: E402,F401

N = ctypes.c_size_t
V = lambda *a: np.array(a, float)
MX = np.array([-1.0, 1, 1])
FORMS = ("Ewe", "Ram", "Lamb")
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
mix = lambda a, b, t: a + (b - a) * t
argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []


def fbm(p, freq, oct=4, gain=.5, seed=0, ridged=False):
    """Fractal noise, roughly -1..1."""
    p = f32(p); out = np.empty(len(p), np.float32)
    kernel().fbm(ptr(p), N(len(p)), ctypes.c_float(freq), N(oct), ctypes.c_float(gain), ctypes.c_uint32(seed), ctypes.c_int32(int(ridged)), ptr(out))
    return out


def sprinkle(p, n, rad, seed=1):
    """Picks points that keep their distance: indices into p."""
    p, n, rad = f32(p), f32(n), f32(np.broadcast_to(rad, len(p))); order = np.random.default_rng(seed).permutation(len(p)).astype(np.uint32); keep = np.empty(len(p), np.uint32)
    m = kernel().poisson_sample(ptr(p), ptr(n), ptr(rad), N(len(p)), ptr(order, ctypes.c_uint32), ptr(keep, ctypes.c_uint32))
    return keep[:m].astype(int)


def cells(p, n, sp, sn, st, sr, sa):
    """Nearest seed of every point: index, distance to it and to the next one in seed radii, and place along and across the seed's direction."""
    p, n, sp, sn, st, sr, sa = map(f32, (p, n, sp, sn, st, sr, sa)); out = np.empty((len(p), 5), np.float32)
    kernel().scale_cells(ptr(p), ptr(n), N(len(p)), ptr(sp), ptr(sn), ptr(st), ptr(sr), ptr(sa), N(len(sp)), ptr(out))
    return out[:, 0].astype(int), out[:, 1], out[:, 2], out[:, 3], out[:, 4]


def edges(F): return np.unique(np.sort(np.stack([F, np.roll(F, -1, 1)], 2).reshape(-1, 2), 1), axis=0)


def spread(x, e, it, k=.5):
    """Laplacian smoothing of any value per vertex."""
    deg = np.maximum(np.bincount(e.ravel(), minlength=len(x)), 1)[:, None]
    for _ in range(it):
        s = np.zeros_like(x); np.add.at(s, e[:, 0], x[e[:, 1]]); np.add.at(s, e[:, 1], x[e[:, 0]]); x = (1 - k) * x + k * s / deg
    return x


def scatter_on(v, F, count, seed=3):
    """Random points and normals on quads, evenly by area."""
    rng = np.random.default_rng(seed); T = np.vstack([F[:, [0, 1, 2]], F[:, [0, 2, 3]]]); a, b, c = (v[T[:, i]].astype(float) for i in range(3))
    x = np.cross(b - a, c - a); ar = np.linalg.norm(x, axis=1); t = rng.choice(len(T), count, p=ar / ar.sum()); u = rng.random((count, 2)); f = u.sum(1) > 1; u[f] = 1 - u[f]
    return a[t] + (b - a)[t] * u[:, [0]] + (c - a)[t] * u[:, [1]], x[t] / np.maximum(ar[t], 1e-12)[:, None]
