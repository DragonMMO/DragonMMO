"""Sheep anatomy: an ewe, a ram and a lamb. Metres, facing -Y, feet on z = 0, +X is the sheep's left.

Every form gives the same landmarks, so one mesh, one UV layout and one skeleton fit all three. Fleece is a volume of its
own around the body: `skin` and `wool` hold the two fields, and `S` is both together."""
import numpy as np
from common import V, Sculpt, unit, spline, sprinkle, MX

SKIN, HEAD, WOOL = 1, 2, 3                                      # groups of the sculpting program


class Sheep:
    def __init__(self, form="Ewe", lumps=True, fine=True):
        """lumps: the clumps of the fleece. fine: lids, nostrils and mouth, which the light mesh only gets as a picture."""
        self.form, self.fine = form, fine; ram, lamb = form == "Ram", form == "Lamb"
        # ---- skeleton landmarks: trunk rows are y, z, half width, up and down radius of the shorn body
        self.TRUNK = np.array([[-.385, .600, .085, .085, .100], [-.30, .590, .130, .120, .160], [-.15, .575, .162, .145, .186], [.02, .568, .182, .145, .188],
                               [.18, .570, .184, .145, .172], [.32, .580, .165, .135, .146], [.42, .590, .130, .115, .125], [.475, .595, .075, .075, .085]])
        self.NECK = np.array([[-.27, .620, .105, .110, .140], [-.35, .690, .085, .090, .115], [-.42, .775, .068, .072, .090], [-.475, .850, .058, .060, .075], [-.505, .893, .050, .050, .060]])
        self.FORE = dict(shoulder=V(.105, -.325, .50), elbow=V(.100, -.215, .43), knee=V(.090, -.240, .245), fetlock=V(.090, -.245, .090), hoof=V(.090, -.272, .034))
        self.HIND = dict(hip=V(.085, .285, .60), stifle=V(.120, .165, .43), hock=V(.095, .400, .285), fetlock=V(.095, .365, .090), hoof=V(.095, .338, .034))
        self.TAIL = np.array([[0, .485, .668], [0, .538, .610], [0, .554, .535], [0, .550, .450]])
        self.HEAD_ORG, self.HEAD_S, self.PITCH = V(0, -.500, .905), .268, np.radians(40)
        self.wool, self.lump, self.legs, self.eye_r, self.snout, self.wide = .046, .044, 1.0, .062, 1.0, 1.0
        if ram:
            self.TRUNK[:, 2:] *= [1.05, 1.04, 1.02]; self.TRUNK[:3, 2:] *= 1.05; self.NECK[:, 2:] *= 1.22; self.HEAD_S = .290; self.legs = 1.12; self.wool = .050; self.wide = 1.06
        if lamb:                                                # half as tall, on long legs, with a big head and little wool
            self.TRUNK = np.array([[-.180, .352, .040, .040, .046], [-.140, .348, .060, .056, .070], [-.070, .342, .070, .064, .082], [.005, .338, .074, .062, .082],
                                   [.075, .338, .073, .062, .076], [.135, .343, .068, .060, .068], [.180, .347, .055, .052, .056], [.206, .348, .034, .036, .040]])
            self.NECK = np.array([[-.125, .360, .050, .052, .062], [-.162, .398, .040, .042, .052], [-.193, .440, .034, .036, .044], [-.218, .478, .031, .032, .038], [-.232, .500, .029, .029, .034]])
            self.FORE = dict(shoulder=V(.050, -.150, .300), elbow=V(.048, -.098, .262), knee=V(.045, -.110, .152), fetlock=V(.045, -.113, .056), hoof=V(.045, -.128, .021))
            self.HIND = dict(hip=V(.042, .122, .352), stifle=V(.056, .068, .262), hock=V(.047, .176, .176), fetlock=V(.047, .160, .056), hoof=V(.047, .146, .021))
            self.TAIL = np.array([[0, .206, .372], [0, .228, .340], [0, .236, .304], [0, .234, .262]])
            self.HEAD_ORG, self.HEAD_S, self.PITCH = V(0, -.230, .503), .166, np.radians(33)
            self.wool, self.lump, self.legs, self.eye_r, self.snout, self.wide = .013, .021, .66, .082, .82, 1.07
        self.size = self.HEAD_S / .268 if not lamb else .53     # rough scale against the ewe, for blends and details
        self.EYE_C, self.EYE_DIR = self.bend(V(.200, .340, .055)), unit(V(.90, .32, .14))
        self.S = self._build(None); self.skin, self.fleece = self.S.region(SKIN, (HEAD,)), self.S.region(WOOL)
        if lumps:
            self.S = self._build(self._tufts()); self.fleece = self.S.region(WOOL)

    # ---- head-local coordinates: x, forward, up, in head lengths -------------------------------------------------------
    def bend(self, p):
        """Moves a point of the ewe's head to this form's: a lamb has a shorter muzzle and a rounder skull."""
        p = np.array(p, float); f = p[..., 1].copy(); k = np.clip((f - .35) / .65, 0, 1); p[..., 1] = f - (1 - self.snout) * .65 * k; p[..., 0] *= self.wide; return p

    def head_rot(self):
        c, s = np.cos(self.PITCH), np.sin(self.PITCH); return np.array([[1, 0, 0], [0, -c, -s], [0, -s, c]])

    def head_pt(self, p): return np.asarray(p, float) @ self.head_rot().T * self.HEAD_S + self.HEAD_ORG
    def head_inv(self, p): return (np.asarray(p, float) - self.HEAD_ORG) @ self.head_rot() / self.HEAD_S

    # ---- sculpt ----------------------------------------------------------------------------------------------------------
    def _build(self, tufts):
        S = Sculpt(); z = self.size; S.g = SKIN; w = self.wool
        S.sweep([[0, *r] for r in self.TRUNK], k=0, n=8); S.sweep([[0, *r] for r in self.NECK], k=.06 * z, n=8)
        self._legs(S); self._head(S); S.g = SKIN; S.merge(HEAD, .030 * z)
        # ---- fleece: trunk, neck up to the ears, shoulders, haunches, upper legs, tail, tuft on the forehead
        S.g = WOOL; F, H = self.FORE, self.HIND
        S.sweep([[0, y, q, a + w, b + w, c + w] for y, q, a, b, c in self.TRUNK], k=0, n=8)
        t = np.linspace(1, .38, len(self.NECK)); S.sweep([[0, y, q, a + w * k, b + w * k, c + w * k] for (y, q, a, b, c), k in zip(self.NECK, t)], k=.07 * z, n=8)
        S.muscle(F["shoulder"] + V(-.02, .05, .14) * z, F["elbow"] + V(0, -.01, .0) * z, .098 * z + w * .5, flat=.80, up=(1, 0, 0), k=.07 * z)
        S.cone(F["shoulder"], F["elbow"], .070 * z + w * .5, .052 * z + w * .55, k=.06 * z); a, b = F["elbow"], F["knee"]
        S.cone(a, a + (b - a) * (.70 if z > .7 else .5), .050 * z + w * .5, .033 * z + w * .42, k=.05 * z)
        S.muscle(H["hip"] + V(0, .06, .07) * z, H["stifle"] + V(.0, .05, .0) * z, .130 * z + w * .5, flat=.72, up=(1, 0, 0), k=.07 * z)
        S.cone(H["hip"], H["stifle"], .10 * z + w * .4, .068 * z + w * .5, k=.06 * z); a, b = H["stifle"], H["hock"]
        S.muscle(H["hip"] + V(.0, .11, -.02) * z, a + (b - a) * .55, .060 * z + w * .5, flat=.8, up=(1, 0, 0), k=.06 * z)
        S.cone(a, a + (b - a) * (.62 if z > .7 else .5), .062 * z + w * .5, .038 * z + w * .36, k=.05 * z)
        r = (.028, .036, .037, .024); S.chain([(*p, q * z * (1 if z > .7 else .8) + w * .12) for p, q in zip(self.TAIL, r)], k=.03 * z, both=False)
        S.xf = (self.head_rot() * self.HEAD_S, self.HEAD_ORG, self.HEAD_S)
        full = 1 if z > .7 else .72
        S.ell((0, -.02, .135), (.175 * full, .165, .115 * full), k=.10, both=False); S.ell((0, .125, .165), (.105 * full, .105 * full, .062 * full), k=.07, both=False)   # tuft
        S.chain([(.125, -.10, .03, .100 * full), (.130, -.12, -.10, .105 * full), (.09, -.10, -.21, .10 * full), (0, -.08, -.25, .10 * full)], k=.10)                          # ruff behind the cheeks
        S.xf = None
        if tufts is not None:
            for c, n, r, spin in zip(*tufts):
                a = unit(np.cross(n, V(.3, .2, 1))); b = np.cross(n, a); d = a * np.cos(spin) + b * np.sin(spin)
                S.ell(c, (r * .17, r * .30, r * .17), fwd=d, up=n, op=3, amp=r * (.25 if z > .7 else .20), w=r * .26, both=c[0] > 0)
        S.g = 0; S.merge(SKIN, 0); S.merge(WOOL, .006 * z)
        return S.compile()

    def _tufts(self):
        """Centres of the clumps that the fleece falls into: left half, mirrored by the sculpt."""
        lo, hi = self.bounds(); v, _ = self.fleece.mesh(lo, hi, .008 * self.size); p, n = self.fleece.project(v, 3); ok = (p[:, 0] >= 0) & (self.skin.eval(p) > -.004); p, n = p[ok], n[ok]
        h = self.head_inv(p); near = np.clip((np.linalg.norm(h - [0, 0, 0], axis=1) - .25) / .5, 0, 1)
        thin = np.minimum(1, .50 + .50 * near) * np.where(p[:, 2] < self.FORE["elbow"][2] - .02, .72, 1.0)                                                                  # finer on the head and legs
        r = self.lump * thin * (1 + .22 * np.sin(p[:, 1] * 37 / self.size + 5 * p[:, 2] / self.size)); x = p[:, 0] / r; p, n, r = (q[(x < .12) | (x > .5)] for q in (p, n, r)); m = p[:, 0] < .12 * r; p[m, 0] = 0; n[m, 0] = 0; i = sprinkle(p, n, r, 11); rng = np.random.default_rng(5)
        return p[i], n[i], r[i] * rng.uniform(.85, 1.2, len(i)), rng.uniform(0, np.pi, len(i))

    def _legs(self, S):
        z, k = self.size, self.legs if self.form != "Lamb" else self.legs * .92; f, h = self.FORE, self.HIND
        S.cone(f["shoulder"], f["elbow"], .075 * z, .050 * z, k=.05 * z)
        S.cone(f["elbow"], f["knee"], .040 * k, .0235 * k, k=.03 * z); S.ell(f["knee"], (.0265 * k, .0275 * k, .036 * k), k=.02 * z)
        S.cone(f["knee"], f["fetlock"], .0190 * k, .0165 * k, k=.014 * z); S.cone(f["knee"] + V(0, .012, -.02) * k, f["fetlock"] + V(0, .011, .01) * k, .0125 * k, .0125 * k, k=.012 * z)    # cannon bone and tendon
        S.cone(h["hip"], h["stifle"], .11 * z, .070 * z, k=.05 * z)
        S.cone(h["stifle"], h["hock"], .060 * k, .025 * k, k=.03 * z); S.ell(h["hock"], (.0245 * k, .031 * k, .036 * k), k=.02 * z)
        S.cone(h["hock"] + V(0, .024, .022) * k, h["hock"] + V(0, -.05, .10) * k, .0135 * k, .012 * k, k=.02 * z)                                                                               # heel cord
        S.cone(h["hock"], h["fetlock"], .0200 * k, .0170 * k, k=.014 * z); S.cone(h["hock"] + V(0, .020, -.01) * k, h["fetlock"] + V(0, .011, .01) * k, .0135 * k, .0125 * k, k=.012 * z)
        for j in (f, h):
            a, b = j["fetlock"], j["hoof"]; S.ell(a, (.0215 * k, .0225 * k, .0225 * k), k=.014 * z); S.cone(a, b + V(0, .006, .014) * k, .0185 * k, .0215 * k, k=.012 * z)
            for s in (-1, 1): S.cone(a + V(.010 * s, .019, -.004) * k, a + V(.012 * s, .027, -.013) * k, .0070 * k, .0050 * k, k=.006 * z)                                                            # dew claws

    def _head(self, S):
        S.g = HEAD; S.xf = (self.head_rot() * self.HEAD_S, self.HEAD_ORG, self.HEAD_S); b = self.bend; lamb, ram = self.form == "Lamb", self.form == "Ram"
        def rows(R): R = np.array(R, float); q = b(R[:, :3]); R[:, :3] = q; return R
        S.sweep(rows([(0, -.06, .02, .150, .120, .14), (0, .10, .03, .200, .165, .20), (0, .25, .02, .212, .165, .240), (0, .40, -.005, .192, .152, .230), (0, .55, -.030, .164, .142, .196),
                      (0, .70, -.050, .142, .130, .160), (0, .83, -.068, .132, .114, .136), (0, .925, -.085, .114, .092, .108), (0, .975, -.096, .074, .062, .074)]) * [1, 1, 1, self.wide, 1, 1], k=0, n=8)
        bump = .3 if lamb else 1.5 if ram else 1.0
        S.chain(rows([(0, .30, .150, .030), (0, .46, .105 + .016 * bump, .045), (0, .62, .052 + .020 * bump, .046), (0, .78, .000 + .012 * bump, .040), (0, .90, -.050, .036)]), k=.05, both=False)       # curved bridge of the nose
        if lamb: S.ell((0, .20, .115), (.165, .175, .095), k=.08, both=False)                                                                                                                           # round forehead
        S.ell(b((.125, .165, -.095)), (.078, .150, .125), k=.06)                                                                                                                                           # jaw muscle
        S.chain(rows([(.105, .02, -.13, .055), (.100, .12, -.215, .054), (.088, .28, -.222, .050), (.072, .46, -.200, .046), (.060, .64, -.182, .042), (.050, .80, -.176, .038)]), k=.05)                 # lower jaw
        S.chain(rows([(.168, .13, .080, .040), (.200, .245, .118, .030), (.198, .345, .124, .026), (.170, .44, .092, .026), (.140, .54, .045, .024)]), k=.035)                                         # rim above the eye
        S.chain(rows([(.165, .16, -.005, .045), (.182, .30, -.030, .035), (.160, .44, -.040, .030), (.125, .58, -.050, .028)]), k=.04)                                                                  # cheekbone
        S.chain(rows([(.205, .455, .020, .001), (.180, .520, .000, .001), (.160, .590, -.020, .001)]), k=0, n=5, op=3, amp=-.016, w=.030)                                                                       # hollow in front of the eye
        S.ell(b((.072, .890, -.095)), (.060, .085, .066), k=.04); S.ell(b((.045, .930, -.142)), (.055, .055, .036), k=.03)                                                                               # upper lip
        S.ell(b((0, .872, -.196)), (.074, .085, .040), k=.03, both=False)                                                                                                                              # chin
        if self.fine:
            S.chain(rows([(0, .990, -.166, .001), (.055, .968, -.170, .001), (.100, .900, -.164, .001), (.130, .800, -.148, .001), (.142, .700, -.130, .001), (.148, .630, -.112, .001)]), k=0, n=6, op=3, amp=-.017, w=.0095)   # mouth
            S.chain(rows([(.028, 1.000, -.098, .002), (.056, .985, -.068, .005), (.084, .945, -.044, .006), (.098, .900, -.040, .002)]), k=0, n=6, op=3, amp=-.006, w=.0150)                                    # nostril
            S.chain(rows([(.072, .985, -.034, .004), (.108, .930, -.010, .004), (.116, .870, -.024, .002)]), k=0, n=5, op=3, amp=.007, w=.020)                                                                # its wing
            S.chain(rows([(0, 1.01, -.095, .001), (0, 1.01, -.164, .001)]), k=0, n=5, op=3, amp=-.010, w=.008, both=False)
        # eye: a mound, an almond opening, and the ball itself as part of the surface
        c, r, d = self.EYE_C, self.eye_r, self.EYE_DIR; side = unit(np.cross(d, V(0, 0, 1))); up = np.cross(side, d); side = side if side[1] > 0 else -side; a = np.radians(-14); u = side * np.cos(a) + up * np.sin(a); v = np.cross(d, u); v = v if v[2] > 0 else -v
        self.eye_axes = u, v
        S.ell(c - d * r * .10, (r * 1.30, r * 1.62, r * (1.24 if self.fine else 1.14)), fwd=side, up=d, k=.035)
        if not self.fine: S.xf = None; return
        S.almond(c + d * r * 1.1, u, v, d, r * .93, r * .60, r * .48, r * .72, k=.008)            # no deeper than the ball, or the light mesh would fall in behind it
        S.ell(c, (r * .985,) * 3, k=0)
        for off, amp in ((1.36, -.0060), (1.66, -.0035)):                                                                                                                                              # folds of the upper lid
            S.chain([(*(c + d * r * .72 + (u * np.cos(t) * 1.10 + v * np.sin(t) * .84) * r * off), .001) for t in np.linspace(np.radians(18), np.radians(162), 7)], k=0, n=3, op=3, amp=amp, w=.0075)
        S.xf = None

    def bounds(self):
        z = 1.12 if self.form == "Ram" else self.size * 1.04 if self.form == "Lamb" else 1.0; return V(-.34, -.86, -.03) * z, V(.34, .66, 1.07) * z
