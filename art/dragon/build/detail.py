"""Surface detail as pure functions of position: height (metres), colour (sRGB), roughness. Used per texel by bake.py."""
import ctypes
import numpy as np
import shape, regions, wings
from field import kernel, ptr, f32, unit, spline
from shape import V, head_pt, head_inv, jaw_open, on_trunk, ARM, LEG, WING, _TS, _TN

N = ctypes.c_size_t
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
mix = lambda a, b, t: a + (b - a) * t
col = lambda *c: np.array(c, np.float32)
gauss = lambda x, w: np.exp(-(x / w) ** 2)


def fbm(p, freq, oct=4, gain=.5, seed=0, ridged=False):
    p = f32(p); out = np.empty(len(p), np.float32)
    kernel().fbm(ptr(p), N(len(p)), ctypes.c_float(freq), N(oct), ctypes.c_float(gain), ctypes.c_uint32(seed), ctypes.c_int32(int(ridged)), ptr(out))
    return out


# ---- body layout ---------------------------------------------------------------------------------------
def axes():
    a, l, w = ARM, LEG, WING
    return {1: np.array([a["shoulder"], a["elbow"], a["wrist"], a["paw"], a["paw"] + V(0, -.45, -.10)]),
            2: np.array([l["hip"], l["knee"], l["hock"], l["foot"], l["foot"] + V(0, -.5, -.10)]),
            3: np.array([w["root"], w["elbow"], w["wrist"], w["wrist"] + V(.13, -.26, .05)])}


def seg_dir(p, A):
    best = np.full(len(p), 1e9); d = np.zeros((len(p), 3)); s = np.zeros(len(p)); s0 = 0
    for a, b in zip(A[:-1], A[1:]):
        ab = b - a; L = np.linalg.norm(ab); t = np.clip(((p - a) @ ab) / L ** 2, 0, 1)
        e = np.linalg.norm(p - a - t[:, None] * ab, axis=1); m = e < best
        best[m] = e[m]; d[m] = ab / L; s[m] = s0 + t[m] * L; s0 += L
    return d, s


class Body:
    """Per-point layout: which part, flow direction, scale radius and stretch."""
    JOINTS = [(ARM["elbow"], .17), (ARM["wrist"], .10), (LEG["knee"], .20), (LEG["hock"], .13), (V(.36, .62, 1.75), .20), (V(.38, -1.35, 1.75), .17),
              (V(.42, -.45, 1.55), .16), (WING["elbow"], .15), (WING["root"] + V(.05, .25, -.12), .20), (WING["root"] + V(.02, -.30, -.05), .14), (WING["wrist"], .09)]

    def __init__(self, S, p, n):
        self.p, self.n = p, n
        D = regions.region_dist(S, p)
        self.part = D.argmin(1)
        w = np.exp(-(D - D.min(1, keepdims=True)) / .035); self.w = w / w.sum(1, keepdims=True)
        self.i, self.ang, self.s = regions.trunk_coords(p)
        self.h = head_inv(p)
        tan = np.gradient(_TS[:, :2], axis=0); tan /= np.linalg.norm(tan, axis=1, keepdims=True)
        k = np.clip(self.i * _TN, 0, len(tan) - 1).astype(int)
        fl = [np.c_[np.zeros(len(p)), tan[k]]]
        self.limb = np.zeros(len(p))
        for g, A in axes().items():
            d, s = seg_dir(p, A); fl.append(d); self.limb = np.where(self.part == g, s, self.limb)
        R, _, s = shape.head_matrix(); R = R / s
        fl.append(np.tile(R @ V(0, -1, .10), (len(p), 1)))
        fl.append(np.tile(R @ (jaw_open(V(0, -.945, -.045)) - jaw_open(V(0, .055, -.045))), (len(p), 1)))
        f = sum(self.w[:, [j]] * fl[j] for j in range(6))
        f = f - n * (f * n).sum(1, keepdims=True)
        self.flow = f / np.maximum(np.linalg.norm(f, axis=1, keepdims=True), 1e-6)
        self.mouth = regions.mouth_mask(p, n, self.part)
        self.eye = np.linalg.norm(self.h - shape.EYE_C, axis=1) / shape.EYE_R
        self.joint = np.zeros(len(p))
        for c, r in self.JOINTS: self.joint = np.maximum(self.joint, gauss(np.linalg.norm(p - c, axis=1), r))
        # belly plates: trunk underside, faded out around the limbs and under the skull
        lim = np.minimum(D[:, 1], D[:, 2]) - D[:, 0]
        self.belly = ss(-50, -57, self.ang) * ss(.15, .55, self.i) * ss(.01, .06, lim) * (self.w[:, 0] > .3)

    def radius(self):
        i, a = self.i, self.ang
        trunk = np.interp(i, [0, 2, 5, 8, 12, 14, 17, 20], [.0125, .015, .0195, .022, .022, .019, .013, .005])
        trunk = trunk * mix(.85, 1.40, ss(15, 75, a)) * mix(1, .8, ss(-20, -50, a))
        fore = np.interp(self.limb, [0, .35, .7, 1.2, 1.55, 2.0], [.019, .018, .015, .0115, .0105, .010])
        hind = np.interp(self.limb, [0, .4, .8, 1.4, 1.9, 2.5], [.021, .020, .016, .012, .0115, .0105])
        wing = np.interp(self.limb, [0, .8, 1.6, 3.6], [.018, .014, .011, .008])
        hx = self.h
        head = np.interp(hx[:, 1], [-.1, .1, .3, .6, 1.0], [.0125, .0125, .0110, .0095, .0080])
        head = head * mix(1, 1.45, ss(.13, .19, hx[:, 2])) * mix(1, .55, gauss(self.eye - 1.0, 1.1))
        jaw = np.interp(hx[:, 1], [0, .3, .9], [.0125, .0105, .0085])
        r = sum(self.w[:, j] * q for j, q in enumerate((trunk, fore, hind, wing, head, jaw)))
        return r * (1 - .42 * self.joint) * (1 + .16 * fbm(self.p, 4.0, 2, seed=9))


def forced_seeds(S):
    """Hand-placed rows: lip plates, eyelid rings, nasal and brow shields, toe scutes. (position, radius)"""
    P, r = [], []
    s = shape.HEAD_S
    def row(C, step, rad, jaw=False):
        d = np.r_[0, np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1))]
        for t in np.arange(step * .5, d[-1], step):
            q = V(*[np.interp(t, d, C[:, k]) for k in range(3)])
            P.append(head_pt(jaw_open(q) if jaw else q)); r.append(rad * s)
    L, J = shape.lip_curve(), shape.jaw_curve()
    row(L[6:] * [1.04, 1, 1] + [0, 0, .017], .0265, .0150)
    row(L[10:] * [1.06, 1, 1] + [0, 0, .042], .0285, .0145)
    row(J[6:] * [1.04, 1, 1] + [0, 0, -.020], .0255, .0145, True)
    row(np.array([(.026, .43, .20), (.030, .56, .16), (.034, .70, .14), (.030, .82, .13), (.022, .90, .11)]), .040, .0215)
    row(np.array([(.072, .56, .145), (.112, .505, .178), (.142, .43, .20), (.155, .345, .22), (.150, .25, .23)]), .034, .0185)
    c, d = shape.EYE_C, shape.EYE_DIR
    side = unit(np.cross(d, V(0, 0, 1))); up = np.cross(side, d)
    for k, (rr, m, rad) in enumerate(((1.36, 15, .0088), (1.80, 14, .0120))):
        for t in np.linspace(0, 2 * np.pi, m, endpoint=False) + k * .2:
            P.append(head_pt(c + d * shape.EYE_R * .7 + (side * np.cos(t) * 1.12 + up * np.sin(t)) * shape.EYE_R * rr)); r.append(rad * s)
    for name, b, kk, m, t, rad in shape.toe_specs():
        C = spline([b + V(0, 0, rad), kk + V(0, 0, rad * 1.3), m + V(0, 0, rad), t + V(0, 0, rad * .7)], 8)
        dd = np.r_[0, np.cumsum(np.linalg.norm(np.diff(C, axis=0), axis=1))]
        for q in np.arange(.02, dd[-1], rad * .46):
            P.append(V(*[np.interp(q, dd, C[:, k]) for k in range(3)])); r.append(rad * .27)
    p, n = S.project(np.array(P), 6, maxstep=.02)
    ok = np.abs(S.eval(p)) < 1e-3
    return p[ok], n[ok], np.array(r)[ok]


def seeds(S, v, F, count=1600000, rs=1):
    """Scale centres: hand-placed rows first, then variable-density dart throwing relaxed into an even, aligned pattern."""
    rng = np.random.default_rng(rs)
    T = np.vstack([F[:, [0, 1, 2]], F[:, [0, 2, 3]]])
    a, b, c = v[T[:, 0]], v[T[:, 1]], v[T[:, 2]]
    ar = np.linalg.norm(np.cross(b - a, c - a), axis=1) / 2
    cen = (a + b + c) / 3
    nn = np.cross(b - a, c - a); nn /= np.maximum(np.linalg.norm(nn, axis=1, keepdims=True), 1e-12)
    rad = Body(S, cen, nn).radius()
    pr = ar / rad ** 2; t = rng.choice(len(T), count, p=pr / pr.sum())
    u = rng.random((count, 2)); fl = u.sum(1) > 1; u[fl] = 1 - u[fl]
    p, n = S.project(a[t] + (b - a)[t] * u[:, [0]] + (c - a)[t] * u[:, [1]], 2)
    p[:, 0] = np.abs(p[:, 0])
    fp, fn, fr = forced_seeds(S)
    fp[:, 0] = np.abs(fp[:, 0])
    p = f32(np.vstack([fp, p])); n = f32(np.vstack([fn, n]))
    B = Body(S, p, n); r = B.radius(); r[:len(fr)] = fr
    keep = (B.belly < .5) & (B.mouth < .5); keep[:len(fr)] = True
    p, n, r = p[keep], n[keep], f32(r[keep])
    order = np.arange(len(p), dtype=np.uint32); out = np.empty(len(p), np.uint32)
    rp = f32(r * 1.78); rp[:len(fr)] *= .80
    k = kernel().poisson_sample(ptr(p), ptr(n), ptr(rp), N(len(p)), ptr(order, ctypes.c_uint32), ptr(out, ctypes.c_uint32))
    out = out[:k]; nf = int((out < len(fr)).sum())
    sp, sn, sr = p[out], n[out], r[out]
    sub = rng.choice(len(p), min(len(p), 900000), replace=False)
    for it in range(5):                                         # Lloyd relaxation, hand-placed rows stay put
        bs = Body(S, sp, sn)
        q = cells(p[sub], n[sub], sp, sn, bs.flow, sr, stretch(bs))
        ids = q[:, 0].astype(int); ok = ids >= 0
        cnt = np.maximum(np.bincount(ids[ok], minlength=len(sp)), 1)[:, None]
        m = np.stack([np.bincount(ids[ok], p[sub][ok, c], len(sp)) for c in range(3)], 1) / cnt
        m = np.where(cnt > 3, m, sp); m[:nf] = sp[:nf]
        sp, sn = S.project(m, 2); sp[:, 0] = np.abs(sp[:, 0])
        bs = Body(S, sp, sn); nr = f32(bs.radius()); nr[:nf] = sr[:nf]; sr = nr
    bs = Body(S, sp, sn)
    near = sp[:, 0] < .10                                       # mirror neighbours across the midline so cells close there
    M = np.array([-1, 1, 1], np.float32)
    return dict(p=f32(np.vstack([sp, sp[near] * M])), n=f32(np.vstack([sn, sn[near] * M])), t=f32(np.vstack([bs.flow, bs.flow[near] * M])),
                r=f32(np.r_[sr, sr[near]]), a=f32(np.r_[stretch(bs), stretch(bs)[near]]))


def stretch(b):
    s = np.where(b.part == 0, 1.30, np.where(b.part >= 4, 1.08, 1.22))
    return f32(s)


def cells(p, n, sp, sn, st, sr, sa):
    out = np.empty((len(p), 5), np.float32)
    kernel().scale_cells(ptr(f32(p)), ptr(f32(n)), N(len(p)), ptr(f32(sp)), ptr(f32(sn)), ptr(f32(st)), ptr(f32(sr)), ptr(f32(sa)), N(len(sp)), ptr(out))
    return out


PLATE = np.interp(np.arange(len(_TS)) / _TN, [0, 2, 5, 8, 11, 14, 17, 20], [.046, .058, .088, .104, .094, .072, .044, .020])


def plate_phase(i):
    s = np.r_[0, np.cumsum(np.linalg.norm(np.diff(_TS[:, :2], axis=0), axis=1))]
    ph = np.r_[0, np.cumsum(np.diff(s) / ((PLATE[1:] + PLATE[:-1]) / 2))]
    return np.interp(i * _TN, np.arange(len(_TS)), ph), np.interp(i * _TN, np.arange(len(_TS)), PLATE)


# palette (sRGB)
SPINE, FLANK, MOSS, BELLY = col(.050, .092, .062), col(.150, .262, .118), col(.345, .392, .165), col(.60, .545, .365)
OCHRE, TEAL, SKIN = col(.545, .385, .165), col(.070, .205, .165), col(.075, .092, .058)
ADULT = SPINE, FLANK, MOSS, BELLY, OCHRE, TEAL, SKIN
HERS = col(.052, .112, .058), col(.165, .325, .115), col(.385, .475, .165), col(.665, .610, .400), col(.600, .445, .175), col(.072, .240, .140), col(.078, .105, .058)   # female: his greens, brighter, spots instead of bars
HATCH = col(.085, .205, .115), col(.275, .455, .150), col(.560, .620, .205), col(.830, .765, .530), col(.840, .615, .215), col(.105, .360, .250), col(.150, .230, .095)   # hatchling: fresher and paler


PALETTE = {"": ADULT, "Baby": HATCH, "Female": HERS}


def body(S, p, n, sd, form=""):
    """Returns height, rgb, roughness for skin texels. All forms share the scales. The hatchling is soft and bright, with bars and
    spots that fade as it grows. The female has a dark saddle, and rows of rings on her sides where the male has bars."""
    young, fem = form == "Baby", form == "Female"; SPINE, FLANK, MOSS, BELLY, OCHRE, TEAL, SKIN = PALETTE[form]; soft = .30 if young else .75 if fem else 1.0
    B = Body(S, p, n)
    q = cells(p, n, sd["p"], sd["n"], sd["t"], sd["r"], sd["a"])
    ids = np.maximum(q[:, 0].astype(int), 0); f1, f2, u, v = q[:, 1], q[:, 2], q[:, 3], q[:, 4]
    r = sd["r"][ids]; e = np.clip(f2 - f1, 0, 2)
    rnd = np.modf(np.sin(ids * 12.9898) * 43758.5453)[0]; rnd = np.abs(rnd); rn2 = np.abs(np.modf(np.sin(ids * 78.233 + 1.7) * 24634.6345)[0])
    fine, mid = fbm(p, 130, 3, .55, 3), fbm(p, 22, 4, .5, 5)
    back = ss(25, 80, B.ang) * (B.part == 0)
    # ---- height
    dome = ss(.0, .52, e) ** .75
    keel = gauss(v, .15) * ss(.95, .2, np.abs(u)) * (.35 + .65 * back) * (B.part < 4)
    tilt = np.clip(u, -1, 1)
    hs = r * ((.225 + .07 * (rnd - .5)) * dome + (.085 + .06 * (rn2 - .5)) * tilt * dome + .085 * keel * dome + .030 * fine * dome + .018 * np.sin(v * 26 + rnd * 6) * dome * ss(.1, .8, u))
    ph, L = plate_phase(B.i)
    rx = np.interp(B.i, np.arange(len(shape.TRUNK)), shape.TRUNK[:, 2])
    lat = np.clip(np.abs(p[:, 0]) / rx, 0, 1)
    ph = ph + .75 * lat ** 2 + .035 * mid
    fr = ph - np.floor(ph); pid = np.floor(ph)
    lip = ss(1.0, .90, fr)
    hp = L * (.105 * fr ** .8 * lip + .012 * fine + .010 * np.sin(p[:, 0] * 210 + pid) * ss(.05, .5, fr)) * ss(.5, .9, B.belly)
    m = ss(.45, .55, B.belly)
    h = mix(hs, hp, m)
    # skin folds at the joints, looser skin on the throat, uneven flesh everywhere
    along = np.where(B.part == 0, B.s, np.where(B.part >= 4, B.h[:, 1] * 1.3, B.limb))
    wob = fbm(p, 7, 3, .5, 21)
    fold = 1 - np.abs(np.sin((along / .045 + 1.1 * wob) * np.pi)) ** .7
    h = h - soft * (.0062 * fold * ss(.30, .85, B.joint) * (B.part != 3) + .0035 * fold * ss(.4, .9, B.joint) * (B.part == 3))
    throat = ss(-25, -50, B.ang) * ss(6.5, 4.5, B.i) * (1 - m) * (B.part == 0)
    h = h - .004 * soft * throat * (1 - np.abs(np.sin((B.ang / 9 + 1.2 * wob) * np.pi)) ** .6)
    h = h + soft * (.0075 * fbm(p, 3.1, 3, .5, 33) + .0022 * mid)
    # ---- mouth
    M = B.mouth
    hm = .0022 * np.sin(B.h[:, 1] * 120 + 6 * np.abs(B.h[:, 0]) * 9) * ss(.09, .05, np.abs(B.h[:, 0])) + .0012 * mid + .0004 * fine
    h = mix(h, hm, M)
    # ---- colour
    n1, n2, n3 = fbm(p, 1.7, 4, .5, 41), fbm(p, 5.5, 4, .55, 43), fbm(p, 14, 3, .5, 47)
    a = B.ang + 26 * n1 + 12 * n2
    dors = np.where(B.part == 0, ss(18, 72, a), 0)
    out = np.clip(n[:, 0], -1, 1)                               # limbs: dark outside, pale inside
    dors = np.where((B.part == 1) | (B.part == 2), .62 * ss(-.15, .75, out + .5 * n2) * ss(1.7, .3, B.limb) + .25 * ss(.8, 1.8, B.limb), dors)
    dors = np.where(B.part == 3, .55 * ss(-.2, .7, n[:, 2] + .4 * n2), dors)
    hd = np.where(B.part >= 4, ss(.10, .21, B.h[:, 2] + .05 * n2) * .85, 0); dors = np.maximum(dors, hd)
    dors = np.clip(dors, 0, 1)
    moss = np.clip(ss(-.15, .55, n1 + .6 * n3) * (1 - dors), 0, 1)
    c = mix(FLANK, MOSS, (moss * .72)[:, None])
    c = mix(c, TEAL, (.45 * ss(.05, .6, fbm(p, 2.3, 3, .5, 61)) * (1 - moss))[:, None])
    c = mix(c, SPINE, (dors * .92)[:, None])
    # broken bars running down from the spine, and across the limbs
    st = np.where(B.part == 0, B.s / .52 + .55 * np.cos(np.radians(B.ang)) ** 2, B.limb / .30)
    bar = ss(.18, .62, np.sin(2 * np.pi * st + 2.3 * n1 + 1.5 * n2) + .45 * n3)
    bar = bar * np.where(B.part == 0, ss(-28, 12, B.ang), np.where(B.part == 3, .5, np.where(B.part >= 4, 0, ss(-.4, .4, out))))
    c = mix(c, SPINE * 1.05, (bar * (.86 if young else .74 if not fem else .74 * np.where(B.part == 0, ss(14, 18, B.i), .45)))[:, None])   # hers are left on the tail and, faintly, on the limbs
    if young:                                                   # rows of pale spots between the bars
        q = fbm(p, 6.2, 2, .4, 67); spot = ss(.30, .48, q) * (1 - bar) * np.where(B.part == 0, ss(-20, 5, B.ang) * ss(80, 55, B.ang), np.where(B.part >= 4, .75 * ss(.10, .0, B.h[:, 1]) + .06, ss(-.3, .3, out)))
        c = mix(c, mix(MOSS, BELLY, .55), (spot * .80)[:, None])
    if fem:                                                     # dark rings with a pale heart, largest on the flanks
        q = fbm(p, 4.4, 2, .35, 67) + .08 * n3; where = np.where(B.part == 0, ss(-34, -14, B.ang) * ss(66, 44, a) * ss(1.0, 3.0, B.i) * ss(16.5, 13.5, B.i), np.where(B.part >= 4, 0, np.where(B.part == 3, .35, ss(-.2, .4, out) * ss(1.5, .7, B.limb))))
        c = mix(c, SPINE * 1.1, (gauss(q - .06, .095) * where * .85)[:, None]); c = mix(c, mix(MOSS, OCHRE, .38), (ss(.13, .28, q) * where * .64)[:, None])
    # paler underside
    under = np.where(B.part == 0, ss(-22, -52, a), 0)
    under = np.where((B.part == 1) | (B.part == 2), .55 * ss(.05, -.75, out + .35 * n2) * ss(2.0, 1.0, B.limb), under)
    under = np.where(B.part == 5, ss(.02, -.10, jaw_open(B.h, -shape.JAW_OPEN)[:, 2] + .03 * n2) * .75, under)
    c = mix(c, mix(BELLY, MOSS, .42), (under * .85)[:, None])
    # face: ochre lips and cheek flash, dark eye mask
    f = B.h[:, 1]; z = np.interp(f, shape.lip_curve()[:, 1], shape.lip_curve()[:, 2])
    lipz = np.where(B.part == 4, gauss(B.h[:, 2] - z - .012, .042), 0) * ss(.12, .30, f)
    c = mix(c, OCHRE * 1.02, (np.clip(lipz * (.62 + .5 * n2), 0, 1) * .72)[:, None])
    bars = ss(.25, .7, np.sin(f * 62 + 1.5 * n2) + .3 * n3) * np.where(B.part >= 4, gauss(np.where(B.part == 4, B.h[:, 2] - z - .02, jaw_open(B.h, -shape.JAW_OPEN)[:, 2] + .085), .055), 0) * ss(.15, .35, f)
    c = mix(c, SPINE * .9, (bars * (.30 if young else .20 if fem else .62))[:, None])
    streak = gauss(B.h[:, 2] - np.interp(f, [0, .2, .39, .6, .85], [.02, .075, .118, .100, .078]), .020 + .02 * np.abs(n2)) * (B.part == 4) * ss(.95, .75, f)
    c = mix(c, SPINE * .9, (streak * (.45 if young else .85 if fem else .70))[:, None])
    c = mix(c, OCHRE, (.50 * gauss(np.linalg.norm((B.h - V(.17, .17, .02)) * [1, .8, 1.2], axis=1), .085) * ss(-.2, .5, n3 + .2) * (B.part >= 4))[:, None])
    if young: c = mix(c, mix(MOSS, BELLY, .5), (.30 * gauss(B.eye - 2.1, .40) * (B.part >= 4) * ss(-.2, -1.2, (B.h[:, 2] - shape.EYE_C[2]) / shape.EYE_R))[:, None]); c = mix(c, SPINE * .75, (.72 * gauss(np.maximum(B.eye - 1.08, 0), .42) * (B.part >= 4))[:, None])   # a little pale below the eye, dark lids
    else: c = mix(c, SPINE * .8, (.80 * gauss(np.maximum(B.eye - 1.05, 0), .55) * (B.part >= 4))[:, None])
    # scale by scale: value and hue shift, worn pale rims, dark skin between
    k = (1 + (.22 if young else .34) * (rnd - .5) + .10 * n3)[:, None]
    cs = c * k * (1 + (rn2 - .5)[:, None] * col(.22, .02, -.18) * (.6 if young else 1))
    cs = mix(cs, OCHRE * .8, ((rn2 > .980) * .30 * (1 - dors))[:, None])
    rim = ss(.10, .75, u) * ss(.02, .22, e) * ss(.62, .20, e)
    cs = mix(cs, np.clip(cs * 1.5 + .045, 0, 1), (rim * (.16 if young else .50))[:, None])
    cs = mix(cs, cs * 1.18 + .012, (keel * .5)[:, None])
    gap = 1 - ss(.02, .26, e)
    cs = mix(cs, c * .46 if young else SKIN * (.65 + .5 * c / np.maximum(c.max(1, keepdims=True), .05)), (gap * (.72 if young else .86))[:, None])
    bp = np.modf(np.abs(np.sin(pid * 3.7)) * 91.7)[0]
    cb = mix(BELLY, MOSS, (np.clip(.18 + .30 * n1 + .22 * n3 + .25 * lat ** 2, 0, 1))[:, None]) * (.90 + .16 * bp + .10 * mid)[:, None]
    cb = mix(cb, cb * .34 + SKIN * .3, (1 - ss(.0, .13, fr))[:, None]); cb = mix(cb, cb * 1.14, (ss(.55, .85, fr) * lip * .8)[:, None])
    c = mix(cs, cb, m[:, None])
    c = c * (1 - .42 * soft * (fold * ss(.35, .85, B.joint)))[:, None] * (1 + .10 * fine)[:, None]
    # mouth: wet flesh, darker towards the throat
    dep = ss(.55, .12, f)
    cm = mix(mix(col(.60, .30, .27), col(.44, .15, .15), ss(-.3, .5, mid)[:, None]) if not young else mix(col(.80, .47, .43), col(.68, .32, .31), ss(-.3, .5, mid)[:, None]), col(.13, .035, .04), (dep * .9)[:, None])
    c = mix(c, cm, M[:, None])
    lid = gauss(B.eye - 1.0, .10) * (B.part >= 4); c = mix(c, col(.03, .035, .025), (lid * .85)[:, None])
    c = mix(c, col(.085, .075, .050) if young else col(.02, .02, .018), (ss(1.10, .98, B.eye) * (B.part >= 4))[:, None])
    nos = ss(.024, .012, np.linalg.norm((B.h - V(.066, .902, .063)) * [1, .85, 1.25], axis=1)); c = mix(c, col(.03, .025, .02), (nos * .9)[:, None])
    # ---- roughness
    ro = mix(.53 + .16 * gap - .08 * rim + .07 * fine, .50 + .10 * (1 - ss(0, .15, fr)), m) + .05 * n3
    ro = mix(ro, .24 + .10 * mid, M)
    return h, np.clip(c, 0, 1), np.clip(ro, .12, .95)


# ---- wing ----------------------------------------------------------------------------------------------
def wing_layout(p):
    """Distances on the wing: nearest finger (id, distance, position along it), arm, flank, trailing edge."""
    best = np.full(len(p), 1e9); at = np.zeros(len(p)); who = np.zeros(len(p), int); dist = []
    for i in range(4):
        A = wings.finger(i, np.linspace(0, 1, 60)); o = polyline(p, A); dist.append(o)
        m = o[:, 1] < best; best[m] = o[m, 1]; at[m] = o[m, 0]; who[m] = i
    arm = polyline(p, np.array([WING["root"], WING["elbow"], WING["wrist"]]))
    fl = polyline(p, wings.flank_line(np.linspace(0, 1, 40)))
    return who, best, at, dist, arm, fl


def polyline(p, A):
    p, A = f32(p), f32(A); out = np.empty((len(p), 2), np.float32)
    kernel().nearest_line3(ptr(A), N(len(A)), ptr(p), N(len(p)), ptr(out))
    return out


def wing(p, n, uv, v, top, form=""):
    """Height, rgb, roughness, transmission. v: 0 at the arm, 1 at the trailing edge; top: 1 on the upper side."""
    young, fem = form == "Baby", form == "Female"; SPINE, FLANK = PALETTE[form][:2]
    who, d, at, dist, arm, fl = wing_layout(p)
    fr = np.stack([wings.finger_r(i, at) for i in range(4)], 1)[np.arange(len(p)), who]
    bone = ss(1.7, .9, d / fr)
    dw = np.linalg.norm(p - WING["wrist"], axis=1)
    flesh = np.clip(np.maximum(ss(.26, .05, arm[:, 1]), ss(.24, .04, fl[:, 1])), 0, 1)
    n1, n2, n3 = fbm(p, 1.2, 4, .5, 71), fbm(p, 6, 4, .55, 73), fbm(p, 60, 4, .55, 77)
    # veins leave the fingers at an angle and thin out on their way to the free edge; a faint net fills the gaps
    ln = np.array([3.9, 4.3, 4.6, 4.8])[who]; wv = .16 * fbm(p, 1.6, 3, .5, 81) + .035 * fbm(p, 8, 3, .5, 82)
    def vein(slope, gap, w0, sd, far):
        q = (at * ln - slope * d) / gap + wv / gap + sd * who
        return ss(1.0, .25, np.abs(q - np.floor(q) - .5) * gap / (w0 * mix(1, .35, np.clip(d / far, 0, 1)) + 5e-4)) * ss(far, far * .45, d)
    vb = np.maximum(vein(.85, .46, .0105, .37, .95), .8 * vein(-.55, .74, .0070, .61, .60))
    vn = np.maximum(vein(1.5, .17, .0042, .23, .55), vein(.35, .21, .0040, .81, .42))
    vt = ss(.055, .0, np.abs(fbm(p + .03 * np.c_[n2, n1, n2], 13, 2, .5, 95)))
    # stretch wrinkles fan out from wrist and elbow and run along the fingers
    fan = np.arctan2(p[:, 1] - WING["wrist"][1], p[:, 0] - WING["wrist"][0])
    wr = fbm(np.c_[fan * 9, dw * .55, np.zeros(len(p))], 2.6, 4, .55, 97, True)
    lines = fbm(np.c_[np.where(at > 0, d * 26, 0), at * 2.2, who * 7.0], 1.0, 3, .5, 99, True)
    mem = (1 - bone) * (1 - .8 * flesh)
    h = mem * (.0030 * wr * ss(.05, .5, dw) + .0016 * lines * gauss(d, .20) + .0030 * vb + .0014 * vn + .0006 * vt + .0008 * n3)
    # small scales on the fleshy parts and on the finger bones
    sc = np.maximum(flesh, bone * ss(.9, .1, at)); g = np.maximum(fbm(p, 95, 1, .5, 111, True), fbm(p + 3.3, 80, 1, .5, 112, True))
    h = h + sc * .0016 * ss(-.1, .7, g) + bone * .0010 * np.sin(at * 420 + 3 * n2) * ss(1, .2, at)
    # ---- colour: green leather near the bones, amber towards the free edge
    warm = np.clip(ss(.18, .98, v) * .80 + .42 * n1 - .32 * gauss(d, .15) - .7 * flesh, 0, 1)
    c = mix(*(col(.300, .420, .165), col(.760, .560, .270)) if young else (mix(HERS[1], HERS[0], .35), col(.590, .440, .180)) if fem else (col(.130, .185, .095), col(.42, .285, .125)), warm[:, None])
    if not fem: c = mix(c, col(.40, .165, .085) if not young else col(.780, .400, .210), ((.45 if young else .60) * ss(.60, 1.0, v + .16 * n1) * (1 - flesh))[:, None])
    else:                                                        # a golden band, then a dark teal hem
        e = v + .07 * n1 + .025 * n2; c = mix(c, mix(HERS[4], col(.70, .44, .15), .5), (.62 * ss(.50, .78, e) * (1 - flesh))[:, None]); c = mix(c, HERS[0] * 1.05, (.90 * ss(.875, .925, e) * (1 - flesh))[:, None])
    c = mix(c, c * 1.28 + .03, ((1 - top) * .7)[:, None]) if not young else c * 1.12   # both sides alike: a folded wing shows a little of each
    blot = ss(.05, .5, fbm(p, 2.9, 4, .55, 121)) * (.45 if young else 1); c = mix(c, c * .52, (blot * .38 * mem)[:, None])
    c = mix(c, c * .42 + col(.035, .012, .008) if not young else c * .62 + col(.09, .0, .0), (np.clip(vb * .74 + vn * .42 + vt * .22, 0, 1) * mem)[:, None])
    c = mix(c, mix(FLANK, SPINE, (.55 + .3 * n2)[:, None]) * (1 + .25 * (ss(-.1, .7, g) - .5))[:, None], (np.clip(np.maximum(bone * .92, flesh * .95), 0, 1))[:, None])
    c = c * (1 + .10 * n3 + .08 * n2 + .10 * wr * mem)[:, None]
    c = mix(c, c * .45, (ss(.965, 1.0, v) * mem)[:, None])
    tr = mem * (.85 - .45 * vb - .22 * vn - .30 * blot) * mix(.65, 1, ss(.1, .7, v))
    ro = .60 + .07 * n2 - .08 * bone + .08 * vb
    return h, np.clip(c, 0, 1), np.clip(ro, .2, .9), np.clip(tr, 0, 1)


# ---- horns, spines, claws, teeth -----------------------------------------------------------------------
def hard(p, uv, ids, names, mats, form=""):
    young, fem = form == "Baby", form == "Female"; SPINE = PALETTE[form][0]
    th, t = uv[:, 0] * 2 * np.pi, uv[:, 1]
    kind = np.array([{"horn": 0, "spine": 1, "claw": 2, "tooth": 3}[m] for m in mats])[ids]
    size = np.array([1.0 if n.startswith("horn_main") else .62 if n.startswith("horn") else .30 for n in names])[ids]
    rings = np.array([19 if n.startswith("horn_main") else 11 if n.startswith("horn_side") else 7 if n.startswith("horn") else 4 for n in names])[ids]
    sd = ids * 1.37
    cyc = np.stack([np.cos(th), np.sin(th)], 1)
    n1 = fbm(np.c_[cyc * .7, t * 3 + sd], 1.6, 4, .5, 131); n2 = fbm(np.c_[cyc * 2.2, t * 2.2 + sd], 2.4, 4, .55, 133); n3 = fbm(p, 70, 4, .55, 137)
    fib = fbm(np.c_[cyc * 5, t * 1.1 + sd], 2.0, 3, .6, 139)
    w = t * rings + .16 * np.sin(th + sd) + .10 * np.sin(2 * th + 2 * sd) + .28 * n1
    fr = w - np.floor(w); ridge = ss(0, .62, fr) * ss(1.0, .86, fr)
    fade = ss(0, .05, t) * (1 - t) ** .5
    h_h = size * (.0105 * ridge * fade * (.8 + .5 * n2) + .0032 * fib * fade + .0010 * n3)
    h_s = .0030 * fib * (1 - t) + .0016 * ridge * fade + .0008 * n3
    h_c = .0016 * fib * (1 - t) + .0005 * n3 - .002 * gauss(np.abs(np.sin(th)) - .0, .12) * ss(.1, .4, t)
    h_t = .0003 * fib + .00015 * n3
    if young: h_h, h_s = size * (.0022 * ridge * fade + .0010 * fib * fade + .0006 * n3), .0010 * fib * (1 - t)   # buds are smooth: the growth rings come with the years
    if fem: h_h = h_h * .55                                      # finer rings
    h = np.choose(kind, [h_h, h_s, h_c, h_t])
    bone, dark, low = (col(.665, .590, .455), col(.150, .125, .110), col(.400, .335, .250)) if fem else (col(.47, .385, .265), col(.105, .080, .060), col(.215, .165, .115))
    c_h = mix(low, bone, np.clip(.25 + .75 * ridge * (.6 + .6 * n2) - .2, 0, 1)[:, None]); c_h = mix(c_h, dark, ss(.58 if fem else .45, 1.0, t + .12 * n1)[:, None] * .88)
    c_h = mix(c_h, col(.10, .13, .07), (ss(.10, .0, t) * .8)[:, None])
    c_s = mix(mix(SPINE * 1.35, col(.30, .225, .12), ss(.12, .55, t + .15 * n1)[:, None]), dark * .7, ss(.45, .92, t + .10 * n2)[:, None])
    if fem: c_s = mix(mix(SPINE * 1.5, HERS[5] * 1.1, ss(.10, .50, t + .15 * n1)[:, None]), col(.640, .470, .220), ss(.50, .95, t + .10 * n2)[:, None])   # green blades with golden tips
    c_c = mix(col(.235, .185, .125), col(.045, .040, .038), ss(.08, .55, t + .12 * n1)[:, None])
    c_t = mix(col(.50, .37, .19), col(.83, .775, .62), ss(.22, .62, t + .10 * n1)[:, None])
    if young:                                                    # skin-coloured at the root, pale new horn at the tip
        gr, H1, H2 = HATCH[1], col(.545, .440, .290), col(.700, .610, .430)
        c_h = mix(mix(gr * .85, H1, ss(.05, .32, t + .10 * n1)[:, None]), H2, ss(.45, .95, t + .10 * n1)[:, None]) * (1 - .16 * (1 - ridge) * fade)[:, None]
        c_s = mix(mix(HATCH[0] * 1.3, HATCH[5], ss(.1, .5, t)[:, None]), col(.62, .60, .30), ss(.45, .95, t + .10 * n1)[:, None])
        c_c = mix(col(.62, .53, .37), col(.33, .27, .20), ss(.25, .85, t + .12 * n1)[:, None]); c_t = mix(col(.80, .70, .52), col(.93, .90, .80), ss(.2, .6, t)[:, None])
    if fem: c_h = mix(c_h, SPINE * 1.5, (np.where(size > .5, ss(.20, .04, t + .05 * n1), ss(.75, .10, t)) * .92)[:, None])   # roots take on the colour of the skin
    c = np.choose(kind[:, None], [c_h, c_s, c_c, c_t]) * (1 + .22 * fib + .12 * n3)[:, None]
    ro = np.choose(kind, [.46 - .10 * ridge + .10 * n2, .46 + .10 * n2, .30 + .12 * n2, .25 + .08 * n2])
    return h, np.clip(c, 0, 1), np.clip(ro, .1, .9)


def tongue(p, uv, form=""):
    young = form == "Baby"
    th, t = uv[:, 0] * 2 * np.pi, uv[:, 1]
    n1, n3 = fbm(p, 30, 4, .55, 151), fbm(p, 260, 3, .6, 153)
    c = mix(*((col(.70, .30, .31), col(.86, .47, .46)) if young else (col(.42, .13, .14), col(.62, .27, .27))), ss(.1, .9, t)[:, None]) * (1 + .22 * n1 + .16 * n3)[:, None]
    return .0010 * n1 + .0011 * n3, np.clip(c, 0, 1), np.clip(.27 + .08 * n1, .1, .6)


PUPIL = {"Baby": .090}                                           # half width of the pupil, .036 on the adults. grow.py and the game squeeze the pictures by it


def eye(res=1024, form=""):
    """Polar map around the pupil: slit pupil, fibrous amber iris, dark rim. The hatchling's pupil is wider and its iris darker, with a net of brown. Hers is gold and green."""
    young, fem = form == "Baby", form == "Female"
    y, x = np.mgrid[0:res, 0:res]; x = (x + .5) / res * 2 - 1; y = (y + .5) / res * 2 - 1
    r = np.hypot(x, y); a = np.arctan2(y, x); q = np.c_[np.cos(a).ravel() * 3, np.sin(a).ravel() * 3, r.ravel() * 5].astype(np.float32)
    f1, f2, f3 = (fbm(q * [k, k, z], 2.2, 4, .6, s, True).reshape(res, res) for k, z, s in ((3.0, .8, 161), (7.0, 1.2, 163), (1.0, 3.0, 165)))
    I = .345 if young else .285; t = r / I
    sl = np.sqrt((x / (PUPIL.get(form, .036) * (1 + (.02 if young else .1) * f3))) ** 2 + (y / .215) ** 2)
    pup = ss(1.05, .97, sl) if young else ss(1.12, .92, sl); halo = ss(1.45 if young else 3.4, 1.0, sl)
    if young:                                                   # gold near the pupil, brown outside, threads that run outwards and a dark net between them
        f4, f5 = (fbm(q * [k, k, z], 2.2, 3, .55, s, True).reshape(res, res) for k, z, s in ((13.0, 1.6, 167), (4.0, 5.0, 169))); g1, g2, g4, g5 = ((f - .63) / .16 for f in (f1, f2, f4, f5))
        iris = mix(col(.70, .49, .16), col(.52, .33, .10), ss(.35, .95, t + .06 * g1)[..., None])
        iris = mix(iris, col(.20, .12, .05), (.75 * ss(.1, 1.5, .7 * g5 + .5 * g2 + .3 * g1) * ss(.30, .60, t))[..., None])
        iris = iris * np.clip(1 + .13 * g1 + .17 * g2 + .17 * g4, .45, 1.6)[..., None]; iris = mix(iris, col(.72, .56, .26), (halo ** 2 * .45)[..., None])
        iris = mix(iris, col(.09, .06, .03), ss(.78, 1.0, t + .025 * g1 + .015 * g2)[..., None])
    else:
        iris = mix(col(.92, .74, .20), col(.42, .58, .16), ss(.40, 1.0, t)[..., None]) if fem else mix(col(.93, .62, .10), col(.80, .27, .03), ss(.35, 1.0, t)[..., None]); iris = mix(iris, col(.98, .83, .28), (halo * .75)[..., None])
        iris = iris * (.74 + .30 * f1 + .16 * f2)[..., None]; iris = iris * (1 - .80 * ss(.80, 1.0, t))[..., None]
    c = mix(iris, mix(col(.17, .15, .07), col(.32, .12, .08), ss(.35, .9, r)[..., None]) * (1 + .3 * f3)[..., None], ss(.97, 1.03, t)[..., None])
    return np.clip(c * (1 - pup)[..., None] + .004, 0, 1)
