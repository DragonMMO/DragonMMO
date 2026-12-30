"""The grown female: the male's anatomy, drawn finer. Same bones, same parts in the same order, so every vertex has its twin.

Hips, spine, legs and wings keep the male's joints. The neck and the tail are a little longer and slimmer, the muzzle is
narrow, the brow smooth, the eyes larger, the horns short and swept low over the nape, the spines a low crest.
Loaded by forms.py."""
import numpy as np
import forms
from field import Sculpt, spline, unit

V = lambda *a: np.array(a, float)
ss = lambda a, b, x: (lambda t: t * t * (3 - 2 * t))(np.clip((x - a) / (b - a), 0, 1))
NECK_AT, TAIL_AT, NECK_K, TAIL_K = 6.6, 11.9, 1.08, 1.07         # trunk rows where neck and tail start, and their length
HEAD_K = .94                                                     # size of the head against the male's
GAIN = {0: .92, 1: .90, 2: .92, 3: .88}                          # thickness of muscles: trunk, fore limb, hind limb, wing arm
WIDE = [.90, .88, .86, .85, .85, .86, .90, .93, .95, .98, 1.04, 1.08, 1.06, 1.0, .95, .92, .90, .88, .88, .88, .88]
HIGH = [.92, .90, .88, .87, .87, .88, .92, .95, .97, .98, 1.0, 1.02, 1.02, .98, .94, .92, .90, .88, .88, .88, .88]
DEEP = [.92, .88, .86, .84, .83, .84, .87, .90, .92, .96, 1.02, 1.04, 1.03, .98, .94, .92, .90, .88, .88, .88, .88]
Z0 = -.045                                                       # height of the closed mouth, in head lengths


def slim(y):
    """Width and height of the head against the male's, along its length."""
    k = ss(.28, .66, y); return .95 - .13 * k + .03 * ss(.80, 1.0, y), 1 - .13 * k


def face(p, jaw=False):
    """The male's closed head -> hers, in head lengths: narrow muzzle, gently dished profile, round forehead."""
    p = np.array(p, float); x, y, z = p[..., 0], p[..., 1], p[..., 2]; kx, kz = slim(y)
    top = ss(.02, .14, z) * (not jaw); p[..., 0] = x * kx
    p[..., 2] = Z0 + (z - Z0) * (kz if not jaw else 1 - .16 * ss(.05, .55, y)) + top * (.012 * np.exp(-((y - .30) / .12) ** 2) - .012 * np.exp(-((y - .62) / .14) ** 2)); return p


class Lean(Sculpt):
    """Runs the male's sculpting program with thinner muscles, and bends everything on the head through `face`."""
    def __init__(self, opened): super().__init__(); self.open = opened

    def _pt(self, p):
        if self.xf is not None and not self.plain: p = self.open(face(self.open(p, -1), True), 1) if self.g == 6 else face(p)
        return super()._pt(p)

    def thick(self, y):
        """(across, up) for a volume at y on the head, or for the current limb."""
        if self.xf is None: return (GAIN.get(self.g, 1.0),) * 2
        return (1.0, 1.0) if self.plain else slim(np.asarray(y, float))

    def cone(self, a, b, ra, rb, **kw): f = [np.sqrt(np.prod(self.thick(p[1]))) for p in (a, b)]; super().cone(a, b, ra * f[0], rb * f[1], **kw)

    def chain(self, pts, k=.05, n=4, op=0, **kw):
        P = np.array(pts, float)
        if op == 0: P[:, 3] *= np.sqrt(np.prod(np.broadcast_arrays(*self.thick(P[:, 1])), axis=0))
        super().chain(P, k=k, n=n, op=op, **kw)

    def ell(self, c, r, *a, **kw):
        w, h = self.thick(c[1]); super().ell(c, (r[0] * w, r[1] * (h if self.xf is None else 1), r[2] * h), *a, **kw)

    def muscle(self, a, b, r, bulge=1.0, flat=1.0, up=(0, 0, 1), k=.06):   # the two big flight muscles keep their size: the wing hangs on them
        a, b = np.asarray(a, float), np.asarray(b, float); f = 1.0 if self.g == 3 and r > .15 else self.thick(0)[0]; super().ell((a + b) / 2, (r * flat * f, np.linalg.norm(b - a) / 2 * 1.08, r * bulge * f), b - a, up, k)

    def sweep(self, rows, **kw):
        P = np.array(rows, float)
        if self.xf is not None: w, h = slim(P[:, 1]); P[:, 3] *= w; P[:, 4:] *= np.reshape(h, (-1, 1))
        super().sweep(P, **kw)


def anatomy(g):
    """Swaps the landmarks in shape.py."""
    T = g["TRUNK"].copy(); a, b = g["trunk"](NECK_AT)[0][1:], g["trunk"](TAIL_AT)[0][1:]; i = np.arange(len(T))[:, None]; c = T[:, :2]
    T[:, :2] = np.where(i < NECK_AT, a + NECK_K * (c - a), np.where(i > TAIL_AT, b + TAIL_K * (c - b), c)); T[:, 2:] *= np.c_[WIDE, HIGH, DEEP]
    lips, jaws, jo, toes, build, A = g["lip_curve"], g["jaw_curve"], g["jaw_open"], g["toe_specs"], g["build"], g["JAW_OPEN"]
    g.update(FORM="Female", TRUNK=T, _TS=spline(T, g["_TN"]), LEAN=.90, BROW=.66, BOSS=.80, LID=(-13, 1.04, .60, .56), STARE=.40,
             HEAD_S=g["HEAD_S"] * HEAD_K, bend=face, HEAD_ORG=V(0, *(a + NECK_K * (g["HEAD_ORG"][1:] - a))), EYE_C=face(g["EYE_C"]) + V(-.002, 0, -.004), EYE_R=.0470,
             lip_curve=lambda: face(lips()), jaw_curve=lambda: face(jaws(), True), toe_specs=lambda: [(n, *q, r * .90) for n, *q, r in toes()],
             build=lambda S=None: build(Lean(lambda p, s: jo(p, A * s))))


# ---- wings and hard parts --------------------------------------------------------------------------------
def wing(g):
    """Finer fingers and a deeper scallop between the same finger joints."""
    g.update(FR=[(a * .88, b * .88) for a, b in g["FR"]], SCALLOP=[.23, .205, .185, .165])


def hard(g):
    """Same names, same order, same grids."""
    shape = g["shape"]; H0, spikes0, teeth0, claws0 = g["HORNS"], g["small_spikes"], g["teeth"], g["claws"]; jo, A = shape.jaw_open, shape.JAW_OPEN
    HORNS = {"horn_main": ([(.103, .080, .216, .045), (.120, -.015, .252, .043), (.149, -.130, .271, .037), (.175, -.250, .271, .029), (.186, -.360, .277, .020), (.179, -.450, .306, .0105), (.166, -.508, .351, .001)], *H0["horn_main"][1:]),
             "horn_side": ([(.154, .022, .099, .027), (.192, -.055, .110, .0245), (.217, -.140, .114, .0170), (.226, -.210, .125, .0090), (.224, -.258, .143, .001)], *H0["horn_side"][1:]),
             "horn_cheek": ([(.161, .022, -.020, .022), (.190, -.035, -.032, .0185), (.206, -.090, -.037, .0105), (.211, -.138, -.031, .001)], *H0["horn_cheek"][1:])}
    size = {"nose": (.72, .74), "jaw": (.52, .74), "chin": (.50, .74)}                                    # length and thickness against the male's
    def small_spikes():
        out = []
        for n, rows, j in spikes0():
            R = np.array(rows, float); P = R[:, :3]
            if n[:4] == "brow":                                  # small shields that lie back along the brow
                L = (.034, .044, .053, .060)[int(n[4])]; r = L * .31; p = face(P[0] + unit(P[1] - P[0]) * R[0, 3] * .7) - V(0, 0, .021); o = unit(V(.20, -.86, .47)); out.append((n, [(*(p - o * r * .5 - V(.4, 0, .9) * r * 1.6), r), (*(p + o * L * .45), r * .68), (*(p + o * L + V(0, -.12, .10) * L), .0006)], j)); continue
            L, r = size[n.rstrip("0123456789")]; P = P[0] + (P - P[0]) * L; P = jo(face(jo(P, -A), True), A) if j else face(P)
            out.append((n, [tuple(q) for q in np.c_[P, R[:, 3] * r]], j))
        return out
    def teeth(): return [(n, [(*(np.array(q[:3]) * .84 + np.array(R[1][:3]) * .16), q[3] * .84) for q in R], j) for n, R, j in teeth0()]
    def spine_rows():
        """A low, even crest of blades that lie back over each other: highest behind the head, nearly gone on the back."""
        S = forms.spines(); at = np.array([shape.trunk(i)[0] for _, i in S]); gap = np.linalg.norm(np.diff(at, axis=0), axis=1); gap = np.r_[gap, gap[-1]]; out = []
        for (name, idx), d in zip(S, gap):
            c, n, (rx, rt, rb), t = shape.trunk(idx); h = np.interp(idx, [0, 1, 2.5, 4.5, 6.5, 8.5, 10.5, 12.5, 15, 18, 20], [.075, .110, .125, .105, .070, .058, .068, .078, .066, .042, .018]); r = max(d * .46, h * .42); p = c + n * rt * 1.0
            out.append((name, [(*(p - n * h * .55), r * 1.05), (*(p + n * h * .05), r), (*(p + n * h * .50 + t * h * .55), r * .66), (*(p + n * h * .82 + t * h * 1.20), r * .30), (*(p + n * h * .98 + t * h * 1.75), .0007)], idx))
        return out
    def claws():
        out = []
        for n, R in claws0():
            b = np.array(R[0][:3]); k = V(.88, .88, 1) if n != "thumb" else V(1, 1, 1); out.append((n, [(*(b + (np.array(q[:3]) - b) * k), q[3] * (.88 if n != "thumb" else .94)) for q in R]))
        return out
    g.update(HORNS=HORNS, small_spikes=small_spikes, teeth=teeth, spine_rows=spine_rows, claws=claws, TONGUE=[(*face(q[:3], True), q[3] * .86) for q in g["TONGUE"]])
