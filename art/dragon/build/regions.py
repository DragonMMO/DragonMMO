"""Where on the dragon is this point? Shared by UV charts, scale layout, colour and skinning."""
import ctypes
import numpy as np
from field import kernel, ptr, f32
import shape
from shape import TRUNK, head_inv, jaw_open, JAW_OPEN, lip_curve, jaw_curve, _TS, _TN

TOES = [t[0] for t in shape.toe_specs()]


def fields(S):
    f = tuple(10 + i for i, n in enumerate(TOES) if n[0] == "f")
    h = tuple(10 + i for i, n in enumerate(TOES) if n[0] == "h")
    return {"trunk": S.region(0), "fore": S.region(1, f), "hind": S.region(2, h), "wing": S.region(3), "skull": S.region(5), "jaw": S.region(6)}


def region_dist(S, p):
    """(n, 6) distances: trunk, fore, hind, wing arm, skull, jaw."""
    return np.stack([q.eval(p) for q in fields(S).values()], 1)


def trunk_coords(p):
    """Row index along the trunk, angle (0 side, 90 back, -90 belly) and arclength from the skull."""
    c = f32(_TS[:, :2]); q = f32(np.asarray(p)[:, 1:3]); out = np.empty((len(q), 2), np.float32)
    N = ctypes.c_size_t
    kernel().nearest_line(ptr(c), N(len(c)), ptr(q), N(len(q)), ptr(out))
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(c, axis=0), axis=1))]
    return out[:, 0] / _TN, np.degrees(np.arctan2(out[:, 1], np.abs(p[:, 0]))), np.interp(out[:, 0], np.arange(len(c)), s)


def mouth_mask(p, n, part):
    """1 inside the mouth (palate, gums, jaw floor), 0 on the outside skin. part: 4 skull, 5 jaw."""
    R, _, s = shape.head_matrix()
    h = head_inv(p); hn = np.asarray(n) @ (R / s)
    L, J = lip_curve(), jaw_curve()
    c = jaw_open(h, -JAW_OPEN)
    cn = hn.copy(); a = JAW_OPEN
    cn[:, 1] = np.cos(a) * hn[:, 1] - np.sin(a) * hn[:, 2]; cn[:, 2] = np.sin(a) * hn[:, 1] + np.cos(a) * hn[:, 2]
    ss = lambda x, a, b: np.clip((x - a) / (b - a), 0, 1)
    def inner(q, cur):                                          # inside the lip line in plan view
        x = np.interp(q[:, 1], cur[:, 1], cur[:, 0]); x = np.where(q[:, 1] > cur[-1, 1], 0, x)
        tip = cur[:, 1].max()
        edge = np.minimum(x - np.abs(q[:, 0]), tip - q[:, 1])
        return ss(edge, .002, .009)
    lz = np.interp(h[:, 1], L[:, 1], L[:, 2]); jz = np.interp(c[:, 1], J[:, 1], J[:, 2])
    up = inner(h, L) * ss(-hn[:, 2] + .9 * ss(lz + .075 - h[:, 2], 0, .03) - .55, 0, .3) * (h[:, 2] < lz + .075) * (hn[:, 2] < .75)
    lo = inner(c, J) * ss(cn[:, 2] + .9 * ss(c[:, 2] - (jz - .06), 0, .03) - .55, 0, .3) * (c[:, 2] > jz - .065) * (cn[:, 2] > -.75)
    back = (h[:, 1] > .10)
    return np.where(part == 4, up, np.where(part == 5, lo, 0)) * back
