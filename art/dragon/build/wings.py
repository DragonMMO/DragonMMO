"""Wing sheet: one structured double-sided grid per wing. Columns run from the body flank, over the arm membrane and the
four fingers, to the leading edge; rows run from the arm / wrist to the trailing edge. Fingers are swellings of the
sheet, so edge loops follow the bones and the wing can fold."""
import numpy as np
from field import spline, unit
from shape import V, WING, trunk
import shape

RT, EL, WR = WING["root"], WING["elbow"], WING["wrist"]
# finger centre lines, wrist -> tip, ordered from the trailing finger to the leading one
FINGERS = [
    np.array([WR + V(-.02, .07, -.02), (3.22, .95, 3.62), (3.30, 2.25, 3.42), (3.22, 3.45, 2.98)]),
    np.array([WR + V(.03, .055, -.01), (3.95, .80, 3.88), (4.62, 2.05, 3.74), (4.98, 3.32, 3.22)]),
    np.array([WR + V(.06, .02, .0), (4.45, .35, 4.12), (5.62, 1.25, 4.06), (6.42, 2.50, 3.55)]),
    np.array([WR + V(.075, -.03, .01), (4.72, -.52, 4.30), (6.15, .15, 4.36), (7.30, 1.35, 3.92)]),
]
FR = [(.052, .009), (.050, .009), (.052, .009), (.060, .010)]   # radius at the wrist, at the tip
SCALLOP = [.20, .17, .15, .13]
SAG = [.055, .050, .045, .035]
THICK = .0055
HIP = V(.20, 1.70, 1.93)                                         # where the membrane leaves the body


def finger(i, v):
    """Finger i at v in 0..1 with joints that read as three straight-ish bones."""
    P = spline(FINGERS[i], 24)
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; s /= s[-1]
    return np.array([np.interp(v, s, P[:, k]) for k in range(3)]).T


def finger_r(i, v):
    a, b = FR[i]
    r = a + (b - a) * v ** .8
    for j in (.36, .68):                                         # knuckles
        r = r * (1 + .34 * np.exp(-((v - j) / .022) ** 2))
    return r


def arm_line(u):
    """Front edge of the arm membrane: armpit -> elbow -> wrist, kept inside the arm volume."""
    P = np.array([RT + V(-.06, .16, -.03), RT + (EL - RT) * .5 + V(0, .015, -.01), EL + V(-.02, .03, 0), EL + (WR - EL) * .5 + V(0, .01, 0), FINGERS[0][0]])
    P = np.vstack([np.linspace(P[i], P[i + 1], 12, endpoint=False) for i in range(4)] + [P[-1:]])
    for _ in range(3): P[1:-1] = (P[:-2] + 2 * P[1:-1] + P[2:]) / 4
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; s /= s[-1]
    return np.array([np.interp(u, s, P[:, k]) for k in range(3)]).T


def flank_line(v):
    """Membrane root along the body, just inside the skin."""
    P = spline([RT + V(-.06, .16, -.03), (.36, .10, 2.16), (.31, .60, 2.13), (.27, 1.15, 2.08), HIP], 16)
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(P, axis=0), axis=1))]; s /= s[-1]
    return np.array([np.interp(v, s, P[:, k]) for k in range(3)]).T


def sheet(patch, u, v):
    """Centre surface. patch 0 = arm membrane (flank -> finger 0), 1..3 = finger i-1 -> finger i."""
    u, v = np.broadcast_arrays(np.asarray(u, float), np.asarray(v, float))
    u, v = u.ravel(), v.ravel()
    hump = (4 * u * (1 - u))
    if patch == 0:
        w = v * (1 - SCALLOP[0] * 1.25 * hump ** .85 * v ** 1.5)
        top = arm_line(u)
        tip = HIP + (FINGERS[0][-1] - HIP) * u[:, None]
        a, b = flank_line(w), finger(0, w)
        p00, p10 = arm_line(np.zeros(1))[0], arm_line(np.ones(1))[0]
        p01, p11 = HIP, FINGERS[0][-1]
        U, W = u[:, None], w[:, None]
        blend = (p00 * (1 - U) + p10 * U) * (1 - W) + (p01 * (1 - U) + p11 * U) * W
        p = a * (1 - U) + b * U + top * (1 - W) + tip * W - blend
        p[:, 2] -= SAG[0] * 2.6 * hump * np.sin(np.pi * np.clip(w, 0, 1) ** .8)
        return p
    a, b = finger(patch - 1, v * (1 - SCALLOP[patch] * hump ** .85 * v ** 1.5)), finger(patch, v * (1 - SCALLOP[patch] * hump ** .85 * v ** 1.5))
    p = a * (1 - u[:, None]) + b * u[:, None]
    p[:, 2] -= SAG[patch] * np.linalg.norm(b - a, axis=1) * hump
    return p


def columns(hi=1):
    """Column list: (patch, u or None, finger index, offset in finger radii). Loops hug every finger."""
    inner = {0: 13, 1: 7, 2: 7, 3: 7}
    off = np.array([.5, .85, 1.25])
    cols = []
    for p in range(4):
        L = [("lo", o) for o in off] if p else [("u", 0.0)]
        us = np.linspace(0, 1, inner[p] + 2)[1:-1]
        cols += [(p, "f", p - 1, 0.0)] if p else []
        cols += [(p, "lo", p - 1, o) for o in off] if p else [(0, "u", 0, 0.0)]
        cols += [(p, "u", 0, x) for x in us]
        cols += [(p, "hi", p, o) for o in off[::-1]]
    cols.append((3, "f", 3, 0.0))
    cols += [(3, "out", 3, o) for o in (.55, .88, 1.0)]
    return cols


def grid(rows=26, sub=1):
    """Returns centre points C[row, col], half thickness H, normals N and (u-arc, v) sheet coordinates."""
    v = np.linspace(0, 1, rows * sub + 1) ** 1.12
    cols = columns()
    if sub > 1:                                                  # dense columns by linear refinement of the column axis
        pass
    C, H = [], []
    def width(p):
        a = flank_line(v) if p == 0 else finger(p - 1, v)
        return np.maximum(np.linalg.norm(finger(p, v) - a, axis=1), 1e-3)
    W = [width(p) for p in range(4)]
    for (p, kind, f, x) in cols:
        if kind == "out":
            c = finger(3, v); r = finger_r(3, v)
            t = np.gradient(c, axis=0); t /= np.linalg.norm(t, axis=1, keepdims=True)
            inw = finger(2, v) - c; inw -= t * (inw * t).sum(1, keepdims=True); inw /= np.linalg.norm(inw, axis=1, keepdims=True)
            C.append(c - inw * (r * x)[:, None]); H.append(r * np.sqrt(max(0, 1 - x * x)))
            continue
        if kind == "f":
            u = np.zeros_like(v) if f == p - 1 else np.ones_like(v)
            h = finger_r(f, v)
        elif kind == "u":
            edge = 0 if p == 0 else np.minimum(1.6 * finger_r(p - 1, v) / W[p], .28)
            e2 = np.minimum(1.6 * finger_r(p, v) / W[p], .28)
            u = edge + (1 - edge - e2) * x
            h = np.full_like(v, THICK)
            if p == 0: h = h + .05 * np.exp(-((u * W[0]) / .10) ** 2) * (1 - .8 * v)     # flares into the flank
        else:
            r = finger_r(f, v); d = np.minimum(r * x / W[p], .28 * x / 1.6)
            u = d if kind == "lo" else 1 - d
            h = np.maximum(r * np.sqrt(max(0, 1 - (x / 1.12) ** 2)) if x < 1.12 else 0, THICK)
        C.append(sheet(p, u, v)); H.append(np.broadcast_to(h, v.shape).copy())
    C, H = np.array(C).transpose(1, 0, 2), np.array(H).T
    H[-1] = 0; H[-2] *= .8                                       # both skins meet at the trailing edge
    dv, du = np.gradient(C, axis=0), np.gradient(C, axis=1)
    N = np.cross(du, dv); N /= np.maximum(np.linalg.norm(N, axis=2, keepdims=True), 1e-9)
    if N[len(N) // 2, 10, 2] < 0: N = -N
    return C, H, N, v, cols


def build(rows=26):
    """One closed-looking wing (left): top grid, bottom grid, stitched along the leading and trailing edges."""
    C, H, N, v, cols = grid(rows)
    nr, nc = C.shape[:2]
    top = (C + N * H[..., None]).reshape(-1, 3); bot = (C - N * H[..., None]).reshape(-1, 3)
    idx = np.arange(nr * nc).reshape(nr, nc)
    V_ = np.vstack([top, bot]); b = idx + nr * nc
    bmap = b.copy(); bmap[:, -1] = idx[:, -1]; bmap[-1] = idx[-1]  # weld the leading and trailing edges
    F, side = [], []
    q = lambda a, i, j: (a[i, j], a[i, j + 1], a[i + 1, j + 1], a[i + 1, j])
    for i in range(nr - 1):
        for j in range(nc - 1):
            F.append(q(idx, i, j)); side.append(0)
            F.append(q(bmap, i, j)[::-1]); side.append(1)
    F, side = np.array(F), np.array(side)
    c0 = V_[F[0]]; n0 = np.cross(c0[1] - c0[0], c0[3] - c0[0])
    if n0 @ N[0, 0] < 0: F = F[:, ::-1]
    used = np.unique(F); re = np.full(len(V_), -1); re[used] = np.arange(len(used))
    # sheet coordinates: metres along each row (flank = 0) and distance from the arm, for UVs and texture functions
    arc = np.concatenate([np.zeros((nr, 1)), np.cumsum(np.linalg.norm(np.diff(C, axis=1), axis=2), axis=1)], axis=1)
    fr, fc = np.meshgrid(np.arange(nr), np.arange(nc), indexing="ij")
    info = dict(row=np.r_[fr.ravel(), fr.ravel()][used], col=np.r_[fc.ravel(), fc.ravel()][used], v=v[np.r_[fr.ravel(), fr.ravel()][used]], C=C, H=H, N=N, cols=cols, arc=arc)
    return dict(v=V_[used], f=re[F], side=side, info=info)


def tip_claws():
    out = []
    for i in range(4):
        a, b = finger(i, np.array([.965, 1.0])); d = unit(b - a); r = FR[i][1] * 1.7
        out.append((f"wingtip{i}", [(*(b - d * .10), r * .7), (*(b - d * .02), r), (*(b + d * .06 - V(0, 0, .004)), r * .6), (*(b + d * .13 - V(0, 0, .022)), .0006)], i))
    return out


def preview():
    import stage, bpy, parts
    m = stage.clay("mem", (.36, .33, .30), .5)
    w = build()
    for s in (1, -1):
        v = w["v"] * np.array([s, 1, 1]); f = w["f"] if s > 0 else w["f"][:, ::-1]
        ob = stage.mesh("wing", v, f, mat=m)
        mod = ob.modifiers.new("s", "SUBSURF"); mod.levels = mod.render_levels = 2
        for n, rows, i in tip_claws():
            p = parts.loft(rows, 10, 8)
            if s < 0: p = parts.mirror(p)
            stage.mesh(n, p["v"], p["f"], mat=m)
    print("WING", len(w["v"]), len(w["f"]))

import forms  # noqa: E402  the hatchling and the female replace what differs, when DRAGON_FORM says so
forms.swap(globals(), "wing")
