"""Sculpting program: smooth-blended volumes evaluated by the Rust kernel (geo.rs)."""
import ctypes, os
import numpy as np

STRIDE, AUX = 24, 13
_dll = None


def kernel():
    global _dll
    if _dll is None:
        _dll = ctypes.CDLL(os.environ["DRAGON_GEO_DLL"])
        _dll.poisson_sample.restype = ctypes.c_size_t
    return _dll


def ptr(a, t=ctypes.c_float):
    return a.ctypes.data_as(ctypes.POINTER(t))


def f32(a):
    return np.ascontiguousarray(a, dtype=np.float32)


def unit(v):
    v = np.asarray(v, float)
    return v / max(np.linalg.norm(v), 1e-12)


def spline(pts, n=8):
    """Centripetal-ish Catmull-Rom through rows of any width, n samples per span."""
    P = np.asarray(pts, float)
    P = np.vstack([2 * P[0] - P[1], P, 2 * P[-1] - P[-2]])
    out = []
    for i in range(1, len(P) - 2):
        a, b, c, d = P[i - 1:i + 3]
        for t in np.linspace(0, 1, n, endpoint=False):
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    out.append(P[-2])
    return np.array(out)


def rot_from(fwd, up=(0, 0, 1)):
    """Rows: right, forward, up."""
    f = unit(fwd)
    r = np.cross(f, up)
    r = unit(r) if np.linalg.norm(r) > 1e-6 else np.array([1.0, 0, 0])
    return np.array([r, f, np.cross(r, f)])


MX = np.array([-1.0, 1, 1])


class Sculpt:
    def __init__(self):
        self.ins, self.aux, self.naux, self.xf = [], [], 0, None
        self.g, self.mirror, self.plain = 0, True, False

    def _pt(self, p):
        p = np.asarray(p, float)
        return self.xf[0] @ p + self.xf[1] if self.xf is not None else p

    def _dir(self, d):
        d = np.asarray(d, float)
        return unit(self.xf[0] @ d) if self.xf is not None else unit(d)

    @property
    def s(self):
        return self.xf[2] if self.xf is not None else 1.0

    def _emit(self, kind, op, k, c, R, params, amp=0, w=0):
        row = np.zeros(STRIDE)
        row[:4] = kind, op, k, self.g
        row[4:7], row[7] = c, R
        row[8:8 + len(params)] = params
        if op == 3:
            row[22], row[23] = amp, w
        self.ins.append(row)

    def _sides(self, both):
        return ((np.ones(3), 1), (MX, -1)) if both else ((np.ones(3), 1),)

    def cone(self, a, b, ra, rb, k=0.05, op=0, amp=0, w=1, both=None):
        both = self.mirror if both is None else both
        a, b, s = self._pt(a), self._pt(b), self.s
        for m, _ in self._sides(both):
            A, B = a * m, b * m
            self._emit(0, op, k * s, (A + B) / 2, np.linalg.norm(A - B) / 2 + max(ra, rb) * s,
                       [*A, *B, ra * s, rb * s], amp * s, w * s)

    def chain(self, pts, k=0.05, n=4, op=0, amp=0, w=1, both=None):
        """Round tube through (x, y, z, r) rows, smoothed by a spline. With op=3 it is a crease or ridge line."""
        both = self.mirror if both is None else both
        P = spline(pts, n)
        s = self.s
        A = np.zeros((len(P), AUX))
        A[:, :3] = [self._pt(p) for p in P[:, :3]]
        A[:, 9] = np.maximum(P[:, 3], 1e-4) * s
        for m, _ in self._sides(both):
            B = A.copy()
            B[:, :3] *= m
            c = B[:, :3].mean(0)
            self._emit(5, op, k * s, c, np.linalg.norm(B[:, :3] - c, axis=1).max() + B[:, 9].max(), [self.naux, len(B)], amp * s, w * s)
            self.aux.append(B)
            self.naux += len(B)

    def ell(self, c, r, fwd=(0, 1, 0), up=(0, 0, 1), k=0.05, op=0, amp=0, w=1, both=None):
        """r = (across, along fwd, up)."""
        both = self.mirror if both is None else both
        c, s = self._pt(c), self.s
        R = rot_from(self._dir(fwd), self._dir(up))
        r = np.asarray(r, float) * s
        for m, _ in self._sides(both):
            self._emit(1, op, k * s, c * m, r.max(), [*(c * m), *r, *(R * m).ravel()], amp * s, w * s)

    def muscle(self, a, b, r, bulge=1.0, flat=1.0, up=(0, 0, 1), k=0.06):
        """Spindle from a to b."""
        a, b = np.asarray(a, float), np.asarray(b, float)
        L = np.linalg.norm(b - a)
        self.ell((a + b) / 2, (r * flat, L / 2 * 1.08, r * bulge), b - a, up, k)

    def sweep(self, rows, k=0.05, n=8, up=(0, 0, 1), op=0, both=False):
        """Elliptic tube: rows of (x, y, z, rx, rtop, rbot)."""
        P = spline(rows, n)
        P[:, 3:] = np.maximum(P[:, 3:], 1e-3)
        s = self.s
        pos = np.array([self._pt(p) for p in P[:, :3]])
        tan = np.gradient(pos, axis=0)
        upw = self._dir(up)
        A = []
        for p, t, r in zip(pos, tan, P[:, 3:] * s):
            R = rot_from(t, upw)
            A.append([*p, *R[0], *R[2], *r, 0])
        A = np.array(A)
        for m, sg in self._sides(both):
            B = A.copy()
            B[:, 0:3] *= m; B[:, 3:6] *= m; B[:, 6:9] *= m
            c = B[:, :3].mean(0)
            self._emit(2, op, k * s, c, np.linalg.norm(B[:, :3] - c, axis=1).max() + B[:, 9:12].max() * 1.05, [self.naux, len(B)])
            self.aux.append(B)
            self.naux += len(B)

    def almond(self, c, u, v, w, hw, up, lo, depth, k=0.01, op=1):
        c, s = self._pt(c), self.s
        U, V, W = self._dir(u), self._dir(v), self._dir(w)
        for m, _ in self._sides(True):
            self._emit(4, op, k * s, c * m, 9.0, [*(c * m), *(U * m), *(V * m), *(W * m), hw * s, up * s, lo * s, depth * s])

    def merge(self, src, k, op=0):
        """Blend group src into the current group."""
        self._emit(3, op, k, np.zeros(3), 1e6, [src])

    def compile(self):
        self.P = f32(np.array(self.ins))
        self.A = f32(np.vstack(self.aux)) if self.aux else f32(np.zeros((1, AUX)))
        return self

    def region(self, root, children=()):
        """Field of one body group on its own (before blending), for labels, masks and skinning."""
        q = Sculpt()
        P = [r.copy() for r in self.P if int(r[3]) in (root, *children) and not (r[0] == 3 and int(r[8]) not in children) and r[1] != 3]
        for r in P:
            if int(r[3]) == root: r[3] = 0
        q.P, q.A = f32(np.array(P)), self.A
        return q

    def eval(self, pts):
        pts = f32(pts)
        out = np.empty(len(pts), np.float32)
        S = ctypes.c_size_t
        kernel().eval_field(ptr(self.P), S(len(self.P)), ptr(self.A), S(len(self.A)), ptr(pts), S(len(pts)), ptr(out))
        return out

    def grad(self, pts, e=1e-3):
        """Tetrahedral differences: four samples instead of six."""
        g = np.zeros((len(pts), 3), np.float32)
        for k in ((1, 1, 1), (1, -1, -1), (-1, 1, -1), (-1, -1, 1)):
            k = np.array(k, np.float32)
            g += self.eval(pts + k * e)[:, None] * k
        return g / (4 * e)

    def project(self, pts, it=4, e=1e-3, maxstep=0.03):
        """Newton-step points onto the zero surface; returns points and normals."""
        p = f32(pts).copy()
        for _ in range(it):
            f, g = self.eval(p), self.grad(p, e)
            st = f / np.maximum((g * g).sum(1), 0.05)
            p -= g * np.clip(st, -maxstep, maxstep)[:, None]
        g = self.grad(p, e)
        return p, g / np.maximum(np.linalg.norm(g, axis=1, keepdims=True), 1e-9)

    def mesh(self, lo, hi, h):
        """Quad mesh of the zero surface via OpenVDB."""
        import openvdb
        lo, hi = np.array(lo, float), np.array(hi, float)
        n = np.ceil((hi - lo) / h).astype(int) + 1
        out = np.empty(tuple(n), np.float32)
        S = ctypes.c_size_t
        kernel().eval_grid(ptr(self.P), S(len(self.P)), ptr(self.A), S(len(self.A)), ptr(f32(lo)), ctypes.c_float(h),
                           S(n[0]), S(n[1]), S(n[2]), ptr(out))
        g = openvdb.FloatGrid(4 * h)
        g.copyFromArray(out)
        v, q = g.convertToQuads()
        return np.asarray(v) * h + lo, np.asarray(q)
