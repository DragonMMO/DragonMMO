"""Goat anatomy: a doe, a buck and a kid. Metres, facing -Y, feet on z = 0, +X is the goat's left.

Every form gives the same landmarks, so one mesh, one UV layout and one skeleton fit all three. The coat is short, so muscles and
bones are modelled. The long hair under the neck, on the back, on the thighs and at the chin is in parts.py."""
from common import *  # noqa: F403

SKIN, HEAD = 1, 2                                      # groups of the sculpting program
NOSTRIL = [(.022, .992, -.092), (.045, .984, -.060), (.068, .950, -.036), (.083, .905, -.034)]
MOUTH = [(0, .984, -.158), (.044, .964, -.162), (.080, .900, -.156), (.104, .800, -.142), (.116, .710, -.128), (.136, .670, -.112)]


class Goat:
    def __init__(self, form="Doe", fine=True):
        """fine: lids, nostrils and mouth, which the light mesh only gets as a picture."""
        self.form, self.fine, self.size = form, fine, SIZE[form]; buck, kid = form == "Buck", form == "Kid"; z = self.size
        # ---- skeleton landmarks: trunk rows are y, z, half width, up and down radius
        self.TRUNK = np.array([[-.300, .592, .046, .062, .078], [-.250, .594, .072, .112, .140], [-.155, .596, .092, .156, .172], [-.025, .594, .108, .154, .172], [.100, .596, .112, .150, .158],
                               [.210, .606, .104, .144, .132], [.315, .624, .090, .128, .104], [.380, .640, .070, .098, .086], [.418, .652, .046, .060, .062]]) * z
        self.NECK = np.array([[-.205, .640, .082, .116, .140], [-.300, .718, .064, .080, .108], [-.390, .812, .045, .056, .076], [-.456, .897, .040, .049, .062], [-.502, .938, .037, .046, .054], [-.545, .958, .034, .036, .038]]) * z
        self.FORE = {k: V(*p) * z for k, p in dict(shoulder=(.071, -.262, .556), elbow=(.078, -.184, .452), knee=(.068, -.200, .262), fetlock=(.068, -.206, .088), hoof=(.070, -.228, .032)).items()}
        self.HIND = {k: V(*p) * z for k, p in dict(hip=(.064, .305, .640), stifle=(.090, .200, .476), hock=(.066, .402, .292), fetlock=(.069, .384, .088), hoof=(.071, .362, .032)).items()}
        self.TAIL = np.array([[0, .405, .688], [0, .442, .712], [0, .463, .746], [0, .468, .786]]) * z
        self.HEAD_ORG, self.HEAD_S, self.PITCH = V(0, -.512, .970) * z, .250 * z, np.radians(41)
        self.legs, self.eye_r, self.snout, self.wide, self.stout = z * 1.10, .062, 1.0, 1.0, 1.0
        if buck:
            self.TRUNK[:4, 2:] *= [1.10, 1.03, 1.08]; self.TRUNK[4:, 2:] *= 1.02; self.NECK[:, 2:] *= np.array([1.24, 1.24, 1.24, 1.20, 1.10, 1.0])[:, None]; self.legs, self.stout, self.eye_r = z * 1.18, 1.10, .055
        if kid:                                                 # short and round, on long legs, with a large head
            self.TRUNK = np.array([[-.172, .385, .028, .038, .046], [-.145, .385, .044, .066, .078], [-.085, .384, .053, .084, .086], [-.010, .382, .060, .082, .086], [.060, .383, .062, .080, .082],
                                   [.120, .387, .056, .078, .070], [.165, .393, .047, .070, .058], [.205, .400, .036, .052, .044], [.226, .406, .022, .028, .028]])
            self.NECK = np.array([[-.116, .414, .045, .055, .069], [-.155, .453, .038, .045, .056], [-.194, .497, .028, .035, .043], [-.222, .536, .026, .030, .037], [-.240, .544, .024, .029, .034], [-.262, .553, .022, .023, .025]])
            self.FORE = dict(shoulder=V(.041, -.150, .361), elbow=V(.046, -.104, .296), knee=V(.040, -.112, .172), fetlock=V(.040, -.115, .058), hoof=V(.041, -.128, .021))
            self.HIND = dict(hip=V(.037, .160, .402), stifle=V(.052, .100, .308), hock=V(.038, .208, .192), fetlock=V(.040, .197, .058), hoof=V(.041, .184, .021))
            self.TAIL = np.array([[0, .218, .430], [0, .237, .449], [0, .248, .472], [0, .251, .497]])
            self.HEAD_ORG, self.HEAD_S, self.PITCH = V(0, -.240, .564), .168, np.radians(36); self.legs, self.eye_r, self.snout, self.wide, self.stout = .70, .074, .74, 1.07, .9
        self.EYE_C, self.EYE_DIR = self.bend(V(.166, .318, .068)), unit(V(.92, .24, .16))
        self.S = self._build()

    # ---- head-local coordinates: x, forward, up, in head lengths -------------------------------------------------------
    def bend(self, p):
        """Moves a point of the doe's head to this form's: a kid has a shorter muzzle and a rounder skull."""
        p = np.array(p, float); f = p[..., 1].copy(); k = np.clip((f - .35) / .65, 0, 1); p[..., 1] = f - (1 - self.snout) * .65 * k; p[..., 0] *= self.wide; return p

    def along(self, f):
        """Place along the head as on the doe."""
        return np.where(f > .35, .35 + (f - .35) / (.35 + .65 * self.snout - .35) * .65, f)

    def head_rot(self): c, s = np.cos(self.PITCH), np.sin(self.PITCH); return np.array([[1, 0, 0], [0, -c, -s], [0, -s, c]])
    def head_pt(self, p): return np.asarray(p, float) @ self.head_rot().T * self.HEAD_S + self.HEAD_ORG
    def head_inv(self, p): return (np.asarray(p, float) - self.HEAD_ORG) @ self.head_rot() / self.HEAD_S

    # ---- sculpt ----------------------------------------------------------------------------------------------------------
    def _build(self):
        S = Sculpt(); S.g = SKIN; z = self.size
        S.sweep([[0, *r] for r in self.TRUNK], k=0, n=8); self._trunk(S); S.sweep([[0, *r] for r in self.NECK], k=.09 * z, n=8); self._neck(S)
        self._fore(S); self._hind(S); S.chain([(0, self.TAIL[0, 1] - .075 * z, self.TAIL[0, 2] + .012 * z, .030 * z), *[(*p, r * z) for p, r in zip(self.TAIL, (.027, .022, .019, .010))]], k=.060 * z, n=8, both=False); self._head(S); S.g = SKIN; S.merge(HEAD, .036 * z)
        S.g = 0; S.merge(SKIN, 0)
        return S.compile()

    def _trunk(self, S):
        z, T = self.size, self.TRUNK; top = lambda y: np.interp(y, T[:, 0], T[:, 1] + T[:, 3]); at = lambda i, k: np.interp(i, np.arange(len(T)), T[:, k]); H = self.HIND["hip"]; kid = self.form == "Kid"
        y = [at(i, 0) for i in (1.6, 2.2, 3, 4, 5, 6)]; S.chain([(0, a, top(a) - .012 * z + e * z, .018 * z) for a, e in zip(y, (.002, .010, .006, .002, 0, 0))], k=.08 * z, both=False)              # withers and spine
        S.ell(H + V(.008, -.088, .066) * z, (.022 * z, .034 * z, .020 * z), fwd=(.25, 1, -.35), k=.045 * z)                                                                                                     # point of the hip
        S.ell(H + V(-.020, .104, .020) * z, (.022 * z, .026 * z, .026 * z), k=.055 * z)                                                                                                                       # pin bone
        S.ell((0, at(3.4, 0), at(3.4, 1) - .070 * z), (at(3.4, 2) * .98, .20 * z, .098 * z * (.85 if kid else 1)), k=.06 * z, both=False)                                                                            # belly
        S.ell((0, at(1.15, 0), at(1.15, 1) - .105 * z), (.052 * z, .085 * z, .060 * z), fwd=(0, 1, -.35), k=.05 * z, both=False)                                                                                      # brisket

    def _neck(self, S):
        z, Q = self.size, self.NECK; d = unit(np.array([0, *(Q[4, :2] - Q[0, :2])])); u = np.cross(V(1, 0, 0), d); u = u if u[2] > 0 else -u; c = lambda i, x, e: V(x, *[np.interp(i, np.arange(len(Q)), Q[:, k]) for k in (0, 1)]) + u * e; w = self.stout * z
        S.chain([(*(c(4, .034 * w, -.030 * w)), .015 * w), (*(c(3, .034 * w, -.026 * w)), .020 * w), (*(c(2, .038 * w, -.030 * w)), .025 * w), (*(c(1, .050 * w, -.040 * w)), .030 * w), (*(self.FORE["shoulder"] + V(-.012, .010, .055) * z), .034 * w)], k=.035 * z, n=12)     # muscle from the jaw to the shoulder
        S.chain([(*(c(4, 0, -.044 * w)), .018 * w), (*(c(3, 0, -.050 * w)), .020 * w), (*(c(2, 0, -.064 * w)), .022 * w), (*(c(1, 0, -.088 * w)), .026 * w), (*(c(.25, 0, -.120 * w)), .032 * w)], k=.050 * z, n=12, both=False)                                                                  # windpipe

    def _fore(self, S):
        z, k, f = self.size, self.legs, self.FORE; s, e, n, a = (f[i] for i in ("shoulder", "elbow", "knee", "fetlock")); T = V(s[0] * .46, s[1] + .115 * z, s[2] + .160 * z)
        S.muscle(T, s + V(.000, .020, .030) * z, .056 * z, flat=.52, up=(1, 0, -.2), k=.045 * z); S.chain([(*(T + V(.014, 0, -.012) * z), .006 * z), (*((T + s) / 2 + V(.023, .006, .008) * z), .008 * z), (*(s + V(.010, .012, .030) * z), .010 * z)], k=.030 * z)    # shoulder blade and its ridge
        S.ell(s, (.032 * z, .036 * z, .046 * z), k=.055 * z); S.muscle(T + V(.022, .060, -.055) * z, e + V(.004, .014, .018) * z, .054 * z, flat=.50, up=(1, 0, 0), k=.050 * z); S.cone(s, e, .044 * z, .038 * z, k=.060 * z)                                     # point of the shoulder, triceps, upper arm
        S.ell(e + V(.0, .030, .022) * z, (.014 * k, .017 * k, .022 * k), k=.022 * z); S.cone(e, n + V(0, 0, .02) * k, .0345 * k, .0196 * k, k=.030 * z); S.muscle(e + V(.006, -.014, .010) * k, n + V(.004, -.004, .050) * k, .026 * k, flat=.85, up=(1, 0, 0), k=.018 * z)     # elbow, forearm
        S.ell(n + V(0, -.001, 0) * k, (.0200 * k, .0212 * k, .034 * k), k=.022 * z); S.ell(n + V(0, .019, .008) * k, (.0085 * k, .0095 * k, .013 * k), k=.012 * z)                                                                                                         # knee
        self._cannon(S, n, a, f["hoof"], .0128, .0118)

    def _hind(self, S):
        z, k, h = self.size, self.legs, self.HIND; p, t, c, a = (h[i] for i in ("hip", "stifle", "hock", "fetlock")); pin = p + V(-.022, .108, .010) * z
        S.cone(p, t, .078 * z, .050 * z, k=.05 * z); S.muscle(p + V(.008, -.075, .050) * z, t + V(0, .012, .012) * z, .052 * z, flat=.48, up=(1, 0, 0), k=.080 * z)                                                                                       # thigh
        q = lambda i, *o: t + (c - t) * i + V(*o) * z; S.chain([(*(pin + V(.004, -.016, .024) * z), .034 * z), (*((pin + q(.35, .012, .030, .050)) / 2 + V(.006, .010, 0) * z), .050 * z), (*q(.34, .002, .034, .044), .040 * z), (*q(.62, -.002, .030, .026), .020 * z), (*q(.80, -.002, .026, .014), .010 * z)], k=.050 * z, n=14); S.ell((p + t) / 2 + V(.014, .030, .0) * z, (.046 * z, .088 * z, .098 * z), k=.05 * z)                                     # hamstrings
        S.ell(t + V(.0, -.002, .004) * z, (.030 * z, .032 * z, .040 * z), k=.050 * z); S.cone(t, c, .046 * z, .0195 * k, k=.035 * z); S.muscle(t + V(-.002, .050, -.006) * z, t + (c - t) * .78 + V(0, .012, .010) * k, .032 * z, flat=.66, up=(1, 0, 0), k=.025 * z)      # stifle, shank, calf
        heel = c + V(0, .028, .026) * k; S.cone(t + (c - t) * .55 + V(0, .034, .018) * k, heel, .0120 * k, .0100 * k, k=.026 * z); S.ell(heel, (.0125 * k, .0125 * k, .016 * k), k=.018 * z); S.ell(c, (.0190 * k, .0240 * k, .032 * k), k=.018 * z); S.cone(heel, c + V(0, .012, -.035) * k, .010 * k, .009 * k, k=.014 * z)        # heel cord, heel, hock
        S.chain([(*(t + V(-.018, -.020, .020) * z), .018 * z), (*(t + V(-.018, -.060, .046) * z), .014 * z), (*(t + V(-.022, -.110, .044) * z), .012 * z)], k=.060 * z)                                                                                   # fold of the flank
        self._cannon(S, c, a, h["hoof"], .0138, .0126)

    def _cannon(self, S, n, a, hoof, r0, r1):
        z, k = self.size, self.legs; S.cone(n, a, r0 * k, r1 * k, k=.012 * z); S.cone(n + V(0, .012, -.016) * k, a + V(0, .010, .012) * k, .0092 * k, .0092 * k, k=.006 * z)                                                                                   # bone, and the tendon behind it
        S.ell(a, (.0168 * k, .0180 * k, .0185 * k), k=.012 * z); S.cone(a, hoof + V(0, .007, .020) * k, .0138 * k, .0156 * k, k=.010 * z); S.cone(hoof + V(0, .007, .020) * k, hoof + V(0, .004, -.010) * k, .0156 * k, .0110 * k, k=.008 * z)     # pastern, down into the hoof

    def _head(self, S):
        S.g = HEAD; S.xf = (self.head_rot() * self.HEAD_S, self.HEAD_ORG, self.HEAD_S); b = self.bend; kid, buck = self.form == "Kid", self.form == "Buck"
        def rows(R): R = np.array(R, float); R[:, :3] = b(R[:, :3]); return R
        S.sweep(rows([(0, -.06, .005, .125, .095, .125), (0, .10, .020, .168, .136, .186), (0, .25, .020, .184, .158, .206), (0, .40, -.002, .156, .140, .196), (0, .55, -.026, .118, .120, .158),
                      (0, .70, -.048, .106, .104, .136), (0, .83, -.064, .103, .092, .128), (0, .925, -.078, .096, .080, .118), (0, .982, -.088, .072, .060, .090)]) * [1, 1, 1, self.wide, 1, 1], k=0, n=8)
        S.chain(rows([(0, .15, .125, .050), (0, .24, .128, .055), (0, .35, .096, .046), (0, .50, .050, .040), (0, .66, .012, .036), (0, .80, -.020, .032), (0, .90, -.048, .030)]), k=.05, both=False)                                                          # forehead and bridge of the nose
        if kid: S.ell((0, .17, .105), (.150, .175, .095), k=.08, both=False)
        S.ell(b((.106, .190, -.090)), (.066, .170, .122), k=.07); S.chain(rows([(.104, .36, -.080, .050), (.088, .50, -.090, .046), (.076, .64, -.100, .042), (.064, .78, -.110, .038)]), k=.07); S.ell(b((.095, .060, -.050)), (.060, .080, .100), k=.05)                                                                                                                  # cheek
        S.chain(rows([(.086, .03, -.120, .046), (.082, .12, -.200, .044), (.072, .28, -.206, .038), (.058, .46, -.184, .034), (.046, .64, -.166, .032), (.036, .80, -.162, .030)]), k=.04)                                                             # lower jaw
        S.chain(rows([(.128, .15, .092, .034), (.156, .235, .122, .028), (.160, .325, .128, .024), (.140, .405, .104, .020), (.112, .470, .070, .012)]), k=.040)                                                                            # rim above the eye
        S.chain(rows([(.140, .14, -.010, .042), (.156, .28, -.026, .036), (.138, .43, -.040, .030), (.100, .60, -.052, .024)]), k=.050)                                                                                                     # cheekbone
        S.chain(rows([(.160, .435, .030, .001), (.142, .500, .006, .001), (.126, .580, -.014, .001)]), k=0, n=5, op=3, amp=-.008, w=.034)                                                                                                      # hollow in front of the eye
        S.ell(b((.056, .900, -.086)), (.052, .082, .066), k=.035); S.ell(b((.036, .944, -.134)), (.050, .052, .038), k=.028); S.ell(b((0, .872, -.196)), (.062, .088, .042), k=.030, both=False)                                                       # lips and chin
        if self.fine:
            S.chain([(*p, .001) for p in b(np.array(MOUTH))], k=0, n=6, op=3, amp=-.015, w=.0085)
            S.chain([(*p, r) for p, r in zip(b(np.array(NOSTRIL)), (.002, .005, .006, .002))], k=0, n=6, op=3, amp=-.006, w=.0135)
            S.chain(rows([(.060, .982, -.026, .004), (.092, .934, -.006, .004), (.100, .876, -.018, .002)]), k=0, n=5, op=3, amp=.007, w=.018); S.chain(rows([(0, 1.005, -.088, .001), (0, 1.005, -.156, .001)]), k=0, n=5, op=3, amp=-.010, w=.008, both=False)     # wing of the nostril, cleft of the lip
        # eye: a mound, an almond opening, and the ball itself as part of the surface
        c, r, d = self.EYE_C, self.eye_r, self.EYE_DIR; side = unit(np.cross(d, V(0, 0, 1))); up = np.cross(side, d); side = side if side[1] > 0 else -side; a = np.radians(-12); u = side * np.cos(a) + up * np.sin(a); v = np.cross(d, u); v = v if v[2] > 0 else -v; self.eye_axes = u, v
        S.ell(c - d * r * .12, (r * 1.36, r * 1.70, r * (1.26 if self.fine else 1.16)), fwd=side, up=d, k=.060)
        if not self.fine: S.xf = None; return
        S.almond(c + d * r * 1.1, u, v, d, r * .93, r * .60, r * .48, r * .72, k=.008); S.ell(c, (r * .985,) * 3, k=0)
        for off, amp in ((1.36, -.0060), (1.66, -.0035)): S.chain([(*(c + d * r * .72 + (u * np.cos(t) * 1.10 + v * np.sin(t) * .84) * r * off), .001) for t in np.linspace(np.radians(18), np.radians(162), 7)], k=0, n=3, op=3, amp=amp, w=.0075)        # folds of the upper lid
        S.xf = None

    # ---- long hair --------------------------------------------------------------------------------------------------------
    def flow(self, p):
        """Which way the hair lies, before it is laid along the surface."""
        z = self.size; h = self.head_inv(p); T = self.TRUNK; y = np.clip(p[:, 1], T[0, 0], T[-1, 0]); mid, top = np.interp(y, T[:, 0], T[:, 1]), np.interp(y, T[:, 0], T[:, 1] + T[:, 3]); down = np.clip((top - p[:, 2]) / np.maximum(top - mid, 1e-6) / 2, 0, 1)[:, None]
        d = mix(V(0, 1, -.10), V(0, .62, -.78), ss(.1, .9, down)); Q = self.NECK; nk = ss(Q[0, 0] + .10 * z, Q[1, 0], p[:, 1] + .55 * (p[:, 2] - Q[0, 1]) * -1)[:, None]; d = mix(d, V(0, .45, -.89), nk)
        d = mix(d, V(0, .10, -1), ss(self.FORE["elbow"][2] + .06 * z, self.FORE["elbow"][2] - .05 * z, p[:, 2])[:, None]); hd = (ss(-.05, .20, h[:, 1]) * ss(-.60, -.40, h[:, 2]))[:, None]; return unit3(mix(d, self.head_rot() @ V(0, -1, -.15), hd))

    def bounds(self):
        z = self.size * (1.0 if self.form != "Kid" else 1.06); return V(-.24, -.82, -.03) * z, V(.24, .56, 1.12) * z
