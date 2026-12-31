"""Ears, hooves and horns: closed tubes of rings, with UVs around and along. Left half only; the right one is its mirror."""
import numpy as np
from common import V, unit, spline


def grid(R, name):
    """R: (rings, segments, 3), from the root to the tip. Faces point outwards."""
    n, m = R.shape[:2]; v = R.reshape(-1, 3); i, j = np.meshgrid(np.arange(n - 1), np.arange(m), indexing="ij"); i, j = i.ravel(), j.ravel(); k = (j + 1) % m
    f = np.stack([i * m + j, i * m + k, (i + 1) * m + k, (i + 1) * m + j], 1)
    ln = np.r_[0, np.cumsum(np.linalg.norm(np.diff(R, axis=0), axis=2).mean(1))]; ci = np.linalg.norm(R - np.roll(R, 1, 1), axis=2).sum(1); w = np.maximum(ci, .25 * ci.max())
    uv = np.stack([np.stack([(a / m - .5) * w[b], ln[b]], 1) for a, b in ((j, i), (j + 1, i), (j + 1, i + 1), (j, i + 1))], 1)             # in metres
    t = np.stack([np.stack([a / m, ln[b] / ln[-1]], 1) for a, b in ((j, i), (j + 1, i), (j + 1, i + 1), (j, i + 1))], 1)                     # around, along
    c = R.mean(1)[i]; q = v[f]; out = np.einsum("ij,ij->i", np.cross(q[:, 1] - q[:, 0], q[:, 3] - q[:, 0]), q.mean(1) - c)
    if out.sum() < 0: f, uv, t = f[:, ::-1], uv[:, ::-1], t[:, ::-1]
    return dict(v=v, f=f, uv=uv.reshape(-1, 2), t=t.reshape(-1, 2), name=name, rings=n, seg=m)


def ear(sh, rings=10, seg=12):
    """A leaf, rolled at the root and open towards the front."""
    lamb = sh.form == "Lamb"; L = .60 if lamb else .50; o = sh.bend(V(.150, -.005, .075)); d = unit(V(.95, -.10, -.02 if lamb else .02)); nr = unit(V(.12, .80, -.42)); nr = unit(nr - d * (nr @ d)); w = np.cross(d, nr)
    s = np.linspace(0, 1, rings); W = np.interp(s, [0, .12, .35, .6, .82, .95, 1], [.052, .070, .108, .104, .062, .026, .004]) * (1.12 if lamb else 1); T = np.interp(s, [0, .2, .6, 1], [.040, .017, .013, .003]); C = np.interp(s, [0, .3, .7, 1], [.95, .85, .45, .1])
    droop = -.10 * s ** 2; th = np.arange(seg) * 2 * np.pi / seg; R = []
    for i in range(rings):
        x = np.cos(th); y = np.sin(th) * T[i] * np.sqrt(np.maximum(1 - .75 * x ** 2, .1)) + C[i] * W[i] * (x ** 2 - .45)
        R.append(sh.head_pt(o + d * L * s[i] + V(0, 0, droop[i]) + w * (x * W[i])[:, None] + nr * y[:, None]))
    return grid(np.array(R), "ear")


def claw(sh, leg, side, seg=12):
    """One of the two toes of a hoof: flat below, steep and slightly pointed in front."""
    k = sh.legs if sh.form != "Lamb" else sh.legs * .92; o = leg["hoof"] * V(1, 1, 0); R = []; th = np.arange(seg) * 2 * np.pi / seg
    for z, y, w, l in ((.054, .010, .0085, .0135), (.046, .007, .0118, .0195), (.032, .001, .0132, .0240), (.012, -.006, .0140, .0285), (.002, -.009, .0142, .0300), (.0, -.009, .0128, .0282), (.0005, -.009, .004, .010)):
        a, b = np.cos(th), -np.sin(th); front = np.clip(-b, 0, 1); x = a * w * (1 - .42 * front ** 2) - side * .0035 * front * (z < .04)
        x = np.where(a * side < 0, x * .86, x); R.append(o + k * np.stack([x + side * (.0142 + .05 * (.054 - z) * .5), b * l + y, np.full(seg, z) + .010 * (z > .04) * b * -.6], 1))
    return grid(np.array(R), "hoof")


HORN = [(.075, .120, .110, .096), (.125, .040, .190, .100), (.205, -.090, .205, .098), (.290, -.215, .120, .092), (.350, -.255, -.030, .084), (.390, -.185, -.175, .074), (.420, -.030, -.245, .063), (.455, .130, -.205, .050), (.505, .225, -.090, .036), (.560, .235, .030, .022), (.610, .175, .105, .009), (.632, .130, .125, .0015)]


def horn(sh, rings=26, seg=10):
    """A full curl on the ram. The others keep it, shrunk to a grain inside the skull, so that every form has the same mesh."""
    P = spline(HORN, 14); d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P[:, :3], axis=0), axis=1))]; t = np.linspace(0, 1, rings) ** .92 * d[-1]; Q = np.array([np.interp(t, d, P[:, c]) for c in range(4)]).T
    tan = np.gradient(Q[:, :3], axis=0); th = np.arange(seg) * 2 * np.pi / seg; R = []; axis = V(1, .25, .1)
    for i in range(rings):
        f = unit(tan[i]); a = unit(axis - f * (axis @ f)); b = np.cross(f, a); c, s = np.cos(th), np.sin(th); r = Q[i, 3] * (1 + .10 * np.cos(3 * th + .6)); tw = .5 * i / rings
        c, s = np.cos(th + tw), np.sin(th + tw); R.append(Q[i, :3] + r[:, None] * (c[:, None] * a * .84 + s[:, None] * b * 1.08))
    R = np.array(R)
    if sh.form != "Ram": R = V(.05, .02, .02) + (R - R.mean((0, 1))) * .012
    return grid(sh.head_pt(R), "horn")


def build(sh):
    """name -> part. The order never changes."""
    return {"ear": ear(sh), "claw_f_in": claw(sh, sh.FORE, -1), "claw_f_out": claw(sh, sh.FORE, 1), "claw_h_in": claw(sh, sh.HIND, -1), "claw_h_out": claw(sh, sh.HIND, 1), "horn": horn(sh)}
